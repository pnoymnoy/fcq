//! "HTML (FCQ)" export, drawn by `assets/page.js`. Days get gzipped and unpack only when shown or
//! searched; the CSP allows only the page's own script, style and images (embedded, or F-List's).
//! Names end in " (FCQ)" so they never replace 3.0's files.

use crate::bbcode::{self, COLORS, FIND_URL_RE, Node, Set, Tag};
use super::{Directory, Names, Scope, commit, date, sanitize, title, unique};
use crate::logs::{Logs, Record, day_label, is_long_post, kind};
use base64::Engine;
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct Look<'a> {
    pub dir: &'a Directory,
    pub labels: &'a Value,
    pub clock: &'a (dyn Fn(u32) -> String + Sync),
    pub size: &'a (dyn Fn(u64) -> String + Sync),
    pub long_posts: &'a (dyn Fn(usize) -> String + Sync),
    pub lookup: &'a (dyn Fn(&str) -> Option<String> + Sync),
    pub rank_icons: &'a [(&'a str, &'a str)],
    pub avatars: bool,
    pub animate: bool,
}

pub struct Job<'a> {
    pub fetch: &'a (dyn Fn(&str, bool) -> Option<Vec<u8>> + Sync),
    pub progress: &'a (dyn Fn(usize, usize) + Sync),
    pub cancelled: &'a (dyn Fn() -> bool + Sync),
}

const FETCHERS: usize = 6;
const DOWNLOADS: usize = 100;

struct Images {
    data: HashMap<String, String>,
    link_eicons: bool,
}

const SCRIPT: &str = include_str!("../../assets/page.js");
const STYLE: &str = include_str!("../../assets/page.css");

fn image_url(key: &str, animate: bool) -> Option<String> {
    match key.split_once(':')? {
        ("e", name) => Some(bbcode::eicon_url(name, animate)),
        ("a", name) => Some(bbcode::avatar_url(name)),
        _ => None,
    }
}

fn data_url(bytes: &[u8]) -> Option<String> {
    let mime = if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

const GENDERS: [&str; 9] = ["", "none", "male", "female", "herm", "male-herm", "shemale", "cunt-boy", "transgender"];

/// `g-unknown` for none known, `g-none` for any other, as the chat colors them.
fn gender_class(gender: &str) -> String {
    let g = gender.to_lowercase();
    match g.as_str() {
        "" => "g-unknown".into(),
        g if GENDERS.contains(&g) => format!("g-{g}"),
        _ => "g-none".into(),
    }
}

struct Who<'a> {
    look: &'a Look<'a>,
    names: Names<'a>,
    highlight: Option<regex::Regex>,
    watched: Vec<String>,
}

impl<'a> Who<'a> {
    fn new(look: &'a Look<'a>, character: &str, key: &str) -> Who<'a> {
        let dir = look.dir;
        let channel = key.starts_with('#');
        let h = dir.highlights.get(key).unwrap_or(&dir.default_highlight);
        Who {
            look,
            names: Names::new(dir, look.lookup, character, key),
            highlight: (channel && !h.words.is_empty()).then(|| crate::state::highlight_regex(&h.words)).flatten(),
            watched: if channel { h.watched.iter().map(|n| n.to_lowercase()).collect() } else { Vec::new() },
        }
    }

    fn gender(&self, name: &str) -> String {
        gender_class(self.names.gender(name))
    }

    fn rank(&self, name: &str) -> &str {
        self.names.rank(name)
    }

    fn mentions(&self, r: &Record) -> bool {
        matches!(r.kind, kind::MESSAGE | kind::ACTION)
            && (self.watched.contains(&r.sender.to_lowercase()) || self.highlight.as_ref().is_some_and(|re| re.is_match(&r.text)))
    }
}

fn profile(name: &str) -> String {
    crate::profile::url(name)
}

struct Html<'a, 'b> {
    who: &'b Who<'a>,
    out: String,
    used: &'b mut BTreeSet<String>,
}

impl Html<'_, '_> {
    fn nodes(&mut self, list: &[Node], linkify: bool) {
        for n in list {
            match n {
                Node::Text(t, _) => self.text(t, linkify),
                Node::Tag(tag, param, kids, ..) => self.tag(*tag, param, kids, linkify),
                Node::Leaf(tag, param, content, _) => self.leaf(*tag, param, content),
            }
        }
    }

    fn text(&mut self, text: &str, linkify: bool) {
        let text = if self.who.look.dir.fancy { crate::fancy::plain(text) } else { Cow::Borrowed(text) };
        let mut last = 0;
        if linkify {
            for m in FIND_URL_RE.captures_iter(&text).filter(|m| m.get(1).is_none()) {
                let url = m.get(2).unwrap();
                self.out.push_str(&bbcode::escape(&text[last..url.start()]));
                self.link(url.as_str(), url.as_str());
                last = url.end();
            }
        }
        self.out.push_str(&bbcode::escape(&text[last..]));
    }

    fn link(&mut self, url: &str, text: &str) {
        let e = bbcode::escape;
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return self.out.push_str(&e(text));
        }
        self.out.push_str(&format!(
            "<a href=\"{}\" target=\"_blank\" rel=\"nofollow noreferrer noopener\">{}</a><span class=\"dom\"> [{}]</span>",
            e(url),
            e(text),
            e(bbcode::domain(url))
        ));
    }

    fn tag(&mut self, tag: Tag, param: &str, kids: &[Node], linkify: bool) {
        let (open, close): (Cow<str>, &str) = match tag {
            Tag::B => ("<b>".into(), "</b>"),
            Tag::I => ("<i>".into(), "</i>"),
            Tag::U => ("<u>".into(), "</u>"),
            Tag::S => ("<s>".into(), "</s>"),
            Tag::Sub => ("<sub>".into(), "</sub>"),
            Tag::Sup => ("<sup>".into(), "</sup>"),
            Tag::Big => ("<big>".into(), "</big>"),
            Tag::Color if COLORS.iter().any(|(n, _)| *n == param) => (format!("<span class=\"c-{param}\">").into(), "</span>"),
            Tag::Spoiler => ("<button class=\"sp\">[click to show spoiler]</button><span class=\"spc\" hidden>".into(), "</span>"),
            _ => ("".into(), ""),
        };
        self.out.push_str(&open);
        self.nodes(kids, linkify && tag != Tag::Noparse);
        self.out.push_str(close);
    }

    fn leaf(&mut self, tag: Tag, param: &str, content: &str) {
        let e = bbcode::escape;
        match tag {
            Tag::Url => {
                if let Some((url, text)) = bbcode::analyze_url(param, content) {
                    self.link(&url, &text);
                }
            }
            Tag::User => self.out.push_str(&format!(
                "<a class=\"u {}\" href=\"{}\" target=\"_blank\" rel=\"noreferrer noopener\">{}</a>",
                self.who.gender(content),
                e(&profile(content)),
                e(content)
            )),
            Tag::Icon => {
                let key = format!("a:{}", content.to_lowercase());
                self.out.push_str(&format!(
                    "<a href=\"{}\" target=\"_blank\" rel=\"noreferrer noopener\"><img class=\"ic\" data-k=\"{}\" alt=\"[icon:{2}]\" title=\"{2}\"></a>",
                    e(&profile(content)),
                    e(&key),
                    e(content)
                ));
                self.used.insert(key);
            }
            Tag::Eicon => {
                let key = format!("e:{}", content.to_lowercase());
                self.out.push_str(&format!("<img class=\"ei\" data-k=\"{}\" alt=\"[eicon:{1}]\" title=\"{1}\">", e(&key), e(content)));
                self.used.insert(key);
            }
            Tag::Session | Tag::Channel => {
                let room = self.who.look.dir.channels.get(&content.to_lowercase());
                let name = room.map_or(if param.is_empty() { content } else { param }, |r| r.name.as_str());
                let members = room.filter(|r| r.members > 0).map_or(String::new(), |r| format!(" ({})", r.members));
                self.out.push_str(&format!("<span class=\"ch\">#{}{members}</span>", e(name)));
            }
            _ => self.out.push_str(&e(content)),
        }
    }
}

fn message_html(text: &str, who: &Who, used: &mut BTreeSet<String>) -> String {
    let nodes = bbcode::parse(text, Set::Chat, &|_| false, bbcode::tag_mask(&who.look.dir.disabled_tags));
    let mut h = Html { who, out: String::new(), used };
    h.nodes(&nodes, true);
    h.out
}

fn images_of(records: &[Record], who: &Who, keys: &mut BTreeSet<String>) {
    for r in records {
        message_html(&r.text, who, keys);
        if who.look.avatars && r.kind != kind::EVENT && !r.sender.is_empty() {
            keys.insert(format!("a:{}", r.sender.to_lowercase()));
        }
    }
}

fn fetch_all(keys: &BTreeSet<String>, look: &Look, job: &Job, download: impl Fn(&str) -> bool + Sync) -> io::Result<HashMap<String, String>> {
    let keys: Vec<&String> = keys.iter().collect();
    let (mut found, mut done) = (HashMap::new(), 0);
    (job.progress)(0, keys.len());
    crate::pool(
        &keys,
        FETCHERS,
        || (),
        |_, key, tx, _| {
            if !(job.cancelled)() {
                let _ = tx.send((*key, image_url(key, look.animate).and_then(|url| (job.fetch)(&url, download(key))).and_then(|b| data_url(&b))));
            }
        },
        |(key, got)| {
            found.extend(got.map(|url| (key.clone(), url)));
            done += 1;
            (job.progress)(done, keys.len());
            true
        },
    );
    if (job.cancelled)() {
        return Err(cancelled());
    }
    Ok(found)
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelled")
}

/// Colors we pick, contrast-checked against each theme's background like the chat does. The rest is
/// `assets/page.css`.
fn theme_css(look: &Look) -> String {
    let mut css = String::new();
    for (theme, bg) in [("light", 0xe5e5e5), ("dark", 0x000000)] {
        let hex = |c: u32| format!("#{:06x}", bbcode::readable(c, bg));
        let mut vars = Vec::new();
        for g in GENDERS {
            vars.push(format!("--{}:{}", gender_class(g), hex(bbcode::gender_rgb(g))));
        }
        for (name, c) in COLORS {
            vars.push(format!("--c-{name}:{}", hex(c)));
        }
        vars.push(format!("--dom:{}", hex(0x808080)));
        vars.push(format!("--gem:{}", hex(0x3daee9)));
        vars.push(format!("--gold:{}", hex(0xc9a227)));
        let vars = format!(":root{{{}}}", vars.join(";"));
        css.push_str(&if theme == "dark" { format!("@media (prefers-color-scheme:dark){{{vars}}}") } else { vars });
    }
    for g in GENDERS {
        let c = gender_class(g);
        css.push_str(&format!(".{c}{{color:var(--{c})}}"));
    }
    for (name, _) in COLORS {
        css.push_str(&format!(".c-{name}{{color:var(--c-{name})}}"));
    }
    for (name, svg) in look.rank_icons {
        let url = format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg));
        let color = if *name == "gem" { "gem" } else { "gold" };
        css.push_str(&format!(".r-{name}{{-webkit-mask-image:url({url});mask-image:url({url});background:var(--{color})}}"));
    }
    css
}

fn nonce() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).unwrap();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn frame(look: &Look, page_title: &str, script: &str, embedded: bool) -> (String, String) {
    let e = bbcode::escape;
    let n = nonce();
    let images = if embedded { "data:" } else { "data: https://static.f-list.net" };
    let label = |k: &str| e(look.labels[k].as_str().unwrap_or(""));
    let head = format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\" data-unsupported=\"{unsupported}\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"color-scheme\" content=\"light dark\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src {images}; style-src 'nonce-{n}'; script-src 'nonce-{n}'; base-uri 'none'; form-action 'none'\">\n\
<meta name=\"referrer\" content=\"no-referrer\">\n<meta name=\"generator\" content=\"FCQ {version}\">\n<title>{title}</title>\n<style nonce=\"{n}\">{style}{theme}</style>\n</head>\n<body>\n\
<noscript><p class=\"noscript\">{noscript}</p></noscript>\n",
        version = env!("CARGO_PKG_VERSION"),
        lang = label("lang"),
        unsupported = label("unsupported"),
        title = e(page_title),
        style = STYLE,
        theme = theme_css(look),
        noscript = label("noscript"),
    );
    (head, format!("\n<script nonce=\"{n}\">{script}</script>\n</body>\n</html>\n"))
}

/// Each day packed on its own, so neither FCQ nor the browser holds a big conversation at once.
#[allow(clippy::too_many_arguments)]
fn conversation_page(store: &dyn Logs, character: &str, key: &str, days: Option<u16>, look: &Look, images: &Images, job: &Job, out: &mut dyn Write) -> io::Result<()> {
    let who = Who::new(look, character, key);
    let name = store.name(character, key)?;
    let page_title = title(character, key, &name, false);
    let channel = key.starts_with('#');
    let (head, tail) = frame(look, &page_title, SCRIPT, !channel && !images.link_eicons);
    out.write_all(head.as_bytes())?;
    out.write_all(b"<div id=\"app\"></div>\n")?;
    let mut used = BTreeSet::new();
    let mut people: HashMap<String, Value> = HashMap::new();
    let mut index = Vec::new();
    let sizes = store.day_sizes(character, key)?;
    for (day, size) in sizes.into_iter().filter(|(d, _)| days.is_none_or(|one| one == *d)) {
        if (job.cancelled)() {
            return Err(cancelled());
        }
        let records = store.read_day(character, key, day)?;
        if records.is_empty() {
            continue;
        }
        let mut messages = Vec::with_capacity(records.len());
        for r in &records {
            let lower = r.sender.to_lowercase();
            if !r.sender.is_empty() && !people.contains_key(&lower) {
                let avatar = look.avatars.then(|| format!("a:{lower}"));
                if let Some(a) = &avatar {
                    used.insert(a.clone());
                }
                people.insert(lower.clone(), json!([r.sender, who.gender(&r.sender), who.rank(&r.sender), profile(&r.sender), avatar]));
            }
            let flags = u8::from(r.sender.eq_ignore_ascii_case(character)) | (u8::from(who.mentions(r)) << 1);
            messages.push(json!([(look.clock)(r.time), r.kind, lower, message_html(&r.text, &who, &mut used), flags]));
        }
        packed(out, "class=\"day\"", &messages)?;
        let long = records.iter().filter(|r| is_long_post(r)).count();
        index.push(json!({ "label": day_label(day), "date": date(day), "size": size, "sizeText": (look.size)(size), "long": long, "longText": (look.long_posts)(long) }));
    }
    let img: serde_json::Map<String, Value> = used
        .iter()
        .filter_map(|k| {
            let src = if channel && k.starts_with("a:") { image_url(k, look.animate) } else { images.data.get(k).cloned().or_else(|| image_url(k, look.animate).filter(|_| images.link_eicons && k.starts_with("e:"))) };
            src.map(|src| (k.clone(), Value::from(src)))
        })
        .collect();
    packed(out, "id=\"data\"", &json!({ "title": page_title, "single": days.is_some(), "labels": look.labels, "people": people, "img": img, "days": index }))?;
    out.write_all(tail.as_bytes())
}

fn packed(out: &mut dyn Write, attr: &str, value: &impl serde::Serialize) -> io::Result<()> {
    write!(out, "<script {attr} type=\"application/octet-stream\">")?;
    let mut gz = flate2::write::GzEncoder::new(base64::write::EncoderWriter::new(&mut *out, &base64::engine::general_purpose::STANDARD), flate2::Compression::default());
    serde_json::to_writer(&mut gz, value)?;
    gz.finish()?.finish()?;
    out.write_all(b"</script>\n")
}

fn index_page(character: &str, entries: &[(String, String, bool, u16)], look: &Look) -> String {
    let e = bbcode::escape;
    let label = |k: &str| e(look.labels[k].as_str().unwrap_or(""));
    let mut body = format!("<div class=\"index\">\n<h1>{}</h1>\n<input type=\"search\" id=\"filter\" placeholder=\"{}\" aria-label=\"{1}\">\n", e(character), label("filter"));
    for (channels, heading) in [(false, "privates"), (true, "channels")] {
        let mut rows: Vec<_> = entries.iter().filter(|(.., ch, _)| *ch == channels).collect();
        if rows.is_empty() {
            continue;
        }
        rows.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        body.push_str(&format!("<h2>{}</h2>\n<ul>\n", label(heading)));
        for (name, file, _, last) in rows {
            let href: String = file.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~ ()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
            body.push_str(&format!("<li><a href=\"{}\">{}</a> <span class=\"t\">{}</span></li>\n", href.replace(' ', "%20"), e(name), date(*last)));
        }
        body.push_str("</ul>\n");
    }
    body.push_str("</div>");
    let script = "\"use strict\";(()=>{const f=document.getElementById(\"filter\");f.addEventListener(\"input\",()=>{const q=f.value.toLowerCase();\
for(const li of document.querySelectorAll(\".index li\"))li.hidden=!li.firstChild.textContent.toLowerCase().includes(q)})})();";
    let (head, tail) = frame(look, character, script, true);
    head + &body + &tail
}

/// A cancelled or failed export leaves any earlier file as it was.
pub fn export(store: &dyn Logs, character: &str, scope: &Scope, look: &Look, job: &Job, out: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(out)?;
    let conversations: Vec<(String, String)> = match scope {
        Scope::Day(key, _) | Scope::Conversation(key) => vec![(key.clone(), store.name(character, key)?)],
        Scope::Character => store.conversations(character)?,
    };
    let one_day = match scope {
        Scope::Day(_, day) => Some(*day),
        _ => None,
    };
    let mut keys = BTreeSet::new();
    for (key, _) in &conversations {
        let who = Who::new(look, character, key);
        let mut found = BTreeSet::new();
        for (day, _) in store.day_sizes(character, key)?.into_iter().filter(|(d, _)| one_day.is_none_or(|one| one == *d)) {
            if (job.cancelled)() {
                return Err(cancelled());
            }
            images_of(&store.read_day(character, key, day)?, &who, &mut found);
        }
        keys.extend(found.into_iter().filter(|k| !(key.starts_with('#') && k.starts_with("a:"))));
    }
    let mut data = fetch_all(&keys, look, job, |k| k.starts_with("a:"))?;
    let missing: BTreeSet<String> = keys.into_iter().filter(|k| k.starts_with("e:") && !data.contains_key(k)).collect();
    let link_eicons = missing.len() >= DOWNLOADS;
    if !link_eicons {
        data.extend(fetch_all(&missing, look, job, |_| true)?);
    }
    let images = Images { data, link_eicons };
    let page = |f: &mut File, days| {
        let mut w = io::BufWriter::new(f);
        conversation_page(store, character, &conversations[0].0, days, look, &images, job, &mut w)?;
        w.flush()
    };
    let (name, write): (String, Box<dyn Fn(&mut File) -> io::Result<()> + '_>) = match scope {
        Scope::Day(key, day) => {
            let name = format!("{} - {} (FCQ).html", sanitize(&title(character, key, &conversations[0].1, false)), date(*day));
            (name, Box::new(move |f: &mut File| page(f, one_day)))
        }
        Scope::Conversation(key) => {
            let name = format!("{} (FCQ).html", sanitize(&title(character, key, &conversations[0].1, false)));
            (name, Box::new(move |f: &mut File| page(f, None)))
        }
        Scope::Character => (
            format!("{} (FCQ).zip", sanitize(character)),
            Box::new(|f: &mut File| {
                let mut zip = zip::ZipWriter::new(f);
                let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
                let mut taken = HashSet::new();
                let mut entries = Vec::new();
                for (key, name) in &conversations {
                    let last = store.day_sizes(character, key)?.last().map_or(0, |(d, _)| *d);
                    if (job.cancelled)() {
                        return Err(cancelled());
                    }
                    let file = unique(&mut taken, &sanitize(&title(character, key, name, true)));
                    let file = format!("{file}.html");
                    zip.start_file(file.as_str(), options).map_err(io::Error::other)?;
                    conversation_page(store, character, key, None, look, &images, job, &mut zip)?;
                    entries.push((title(character, key, name, true), file, key.starts_with('#'), last));
                }
                zip.start_file("index.html", options).map_err(io::Error::other)?;
                zip.write_all(index_page(character, &entries, look).as_bytes())?;
                zip.finish().map_err(io::Error::other)?;
                Ok(())
            }),
        ),
    };
    let path = out.join(&name);
    commit(&path, job.cancelled, |f| write(f)).map(|_| path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{Highlight, Person, Room};
    use crate::logdb::LogDb;
    use chrono::{Local, TimeZone};
    use std::io::Read;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn rec(time: u32, kind: u8, sender: &str, text: &str) -> Record {
        Record { time, kind, sender: sender.into(), text: text.into() }
    }

    fn look<'a>(dir: &'a Directory, labels: &'a Value) -> Look<'a> {
        Look {
            dir,
            labels,
            clock: &|t| format!("t{}", t % 60),
            size: &|b| format!("{b} B"),
            long_posts: &|n| format!("{n} long"),
            lookup: &|n| n.eq_ignore_ascii_case("bob").then(|| "Female".to_string()),
            rank_icons: &[("star", "<svg/>")],
            avatars: true,
            animate: true,
        }
    }

    /// The index with each day's messages put back in as "m".
    fn data(page: &str) -> Value {
        let unpack = |b64: &str| {
            let gz = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
            let mut text = String::new();
            flate2::read::GzDecoder::new(&gz[..]).read_to_string(&mut text).unwrap();
            serde_json::from_str::<Value>(&text).unwrap()
        };
        let blocks = |attr: &str| -> Vec<Value> {
            page.split(&format!("<script {attr} type=\"application/octet-stream\">")).skip(1).map(|s| unpack(s.split("</script>").next().unwrap())).collect()
        };
        let mut d = blocks("id=\"data\"").remove(0);
        let days = blocks("class=\"day\"");
        assert_eq!(days.len(), d["days"].as_array().unwrap().len());
        for (i, m) in days.into_iter().enumerate() {
            d["days"][i]["m"] = m;
        }
        d
    }

    #[test]
    fn renders_fcq_markup() {
        let mut dir = Directory::default();
        dir.characters.insert("al".into(), Person { name: "Al".into(), gender: "Male".into(), ..Default::default() });
        dir.channels.insert("adh-1".into(), Room { name: "Cozy".into(), members: 3, joined: true });
        let labels = json!({});
        let l = look(&dir, &labels);
        let who = Who::new(&l, "Me", "bob");
        let mut used = BTreeSet::new();
        let h = |t: &str, used: &mut BTreeSet<String>| message_html(t, &who, used);
        assert_eq!(h("a < b [b]x[/b] [color=red]r[/color] [color=nope]n[/color]", &mut used), "a &lt; b <b>x</b> <span class=\"c-red\">r</span> [color=nope]n[/color]");
        assert_eq!(
            h("see https://example.com/a", &mut used),
            "see <a href=\"https://example.com/a\" target=\"_blank\" rel=\"nofollow noreferrer noopener\">https://example.com/a</a><span class=\"dom\"> [example.com]</span>"
        );
        assert_eq!(h("[user]Al[/user] [user]Bob[/user] [user]Cy[/user]", &mut used).matches("class=\"u g-").count(), 3);
        assert!(h("[user]Al[/user]", &mut used).contains("u g-male\" href=\"https://www.f-list.net/c/Al\""));
        assert!(h("[user]Bob[/user]", &mut used).contains("g-female"), "a partner not online is looked up");
        assert!(h("[user]Cy[/user]", &mut used).contains("g-unknown"));
        assert_eq!(h("[eicon]Wave[/eicon]", &mut used), "<img class=\"ei\" data-k=\"e:wave\" alt=\"[eicon:Wave]\" title=\"Wave\">");
        assert!(h("[icon]Bob[/icon]", &mut used).contains("<img class=\"ic\" data-k=\"a:bob\""));
        assert_eq!(used.iter().cloned().collect::<Vec<_>>(), ["a:bob", "e:wave"]);
        assert_eq!(h("[spoiler]s[/spoiler]", &mut used), "<button class=\"sp\">[click to show spoiler]</button><span class=\"spc\" hidden>s</span>");
        assert_eq!(h("[session=x]adh-1[/session] [channel]Nope[/channel]", &mut used), "<span class=\"ch\">#Cozy (3)</span> <span class=\"ch\">#Nope</span>");
        assert_eq!(h("[noparse][b]x[/b] http://x.co[/noparse]", &mut used), "[b]x[/b] http://x.co");
        dir.disabled_tags = vec!["b".into()];
        let l = look(&dir, &labels);
        let who = Who::new(&l, "Me", "bob");
        assert_eq!(message_html("[b]x[/b]", &who, &mut used), "[b]x[/b]");
    }

    #[test]
    fn marks_ranks_mentions_and_own() {
        let mut dir = Directory { chat_ops: vec!["boss".into()], ..Default::default() };
        dir.ranks.insert("#room".into(), HashMap::from([("op".into(), "star".into())]));
        dir.highlights.insert("#room".into(), Highlight { words: "picnic|Me".into(), watched: vec!["Watched".into()] });
        let labels = json!({});
        let l = look(&dir, &labels);
        let who = Who::new(&l, "Me", "#room");
        assert_eq!((who.rank("Boss"), who.rank("OP"), who.rank("x")), ("gem", "star", ""));
        assert!(who.mentions(&rec(0, kind::MESSAGE, "x", "a PICNIC!")));
        assert!(who.mentions(&rec(0, kind::ACTION, "x", "waves at me")));
        assert!(!who.mentions(&rec(0, kind::MESSAGE, "x", "picnics")), "whole words");
        assert!(who.mentions(&rec(0, kind::MESSAGE, "watched", "hi")));
        assert!(!who.mentions(&rec(0, kind::AD, "x", "picnic")));
        let pm = Who::new(&l, "Me", "bob");
        assert!(!pm.mentions(&rec(0, kind::MESSAGE, "bob", "picnic")), "private conversations have no mentions");
    }

    #[test]
    fn exports_pages_images_and_index() {
        let root = std::env::temp_dir().join(format!("fcq-html-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let out = root.join("out");
        let store = LogDb::open(&root.join("logs.sqlite3")).unwrap();
        let day1 = Local.with_ymd_and_hms(2026, 11, 8, 12, 0, 0).unwrap().timestamp() as u32;
        let day2 = Local.with_ymd_and_hms(2026, 11, 9, 21, 30, 0).unwrap().timestamp() as u32;
        store.append("Me", "bob", "Bob", &rec(day1, kind::MESSAGE, "Bob", "hi [eicon]wave[/eicon]")).unwrap();
        store.append("Me", "bob", "Bob", &rec(day2, kind::ACTION, "Me", " waves [eicon]gone[/eicon]")).unwrap();
        store.append("Me", "#room", "Front/page", &rec(day2, kind::MESSAGE, "Bob", &"long ".repeat(70))).unwrap();
        let dir = Directory::default();
        let labels = json!({ "lang": "en", "filter": "Filter", "privates": "Private messages", "channels": "Channels", "noscript": "Needs scripts" });
        let fetched = Mutex::new(Vec::new());
        let progress = Mutex::new(Vec::new());
        let fetch = |url: &str, download: bool| {
            fetched.lock().unwrap().push((url.to_string(), download));
            (download && !url.contains("gone") || url.contains("cached")).then(|| b"GIF89a-image".to_vec())
        };
        let downloads = || fetched.lock().unwrap().iter().filter(|f| f.1).count();
        let job = Job { fetch: &fetch, progress: &|d, t| progress.lock().unwrap().push((d, t)), cancelled: &|| false };

        let l = look(&dir, &labels);
        let page = export(&store, "Me", &Scope::Conversation("bob".into()), &l, &job, &out).unwrap();
        assert_eq!(page.file_name().unwrap(), "Me and Bob (FCQ).html");
        let html = std::fs::read_to_string(&page).unwrap();
        assert!(html.contains("img-src data:;"), "embedded: no address to load from");
        assert!(html.contains("<title>Me and Bob</title>") && html.contains("Needs scripts"));
        let d = data(&html);
        assert_eq!(d["days"].as_array().unwrap().len(), 2);
        assert_eq!(d["days"][0]["m"][0], json!(["t0", 0, "bob", "hi <img class=\"ei\" data-k=\"e:wave\" alt=\"[eicon:wave]\" title=\"wave\">", 0]));
        assert_eq!(d["days"][1]["m"][0][4], 1, "own message");
        assert_eq!(d["people"]["bob"], json!(["Bob", "g-female", "", "https://www.f-list.net/c/Bob", "a:bob"]));
        let img = d["img"].as_object().unwrap();
        assert_eq!(img.keys().collect::<Vec<_>>(), ["a:bob", "a:me", "e:wave"], "e:gone couldn't be had");
        assert!(img["e:wave"].as_str().unwrap().starts_with("data:image/gif;base64,"));
        assert_eq!(downloads(), 4, "avatars, then the eicons not cached");
        assert_eq!(*progress.lock().unwrap().last().unwrap(), (2, 2));

        let l = look(&dir, &labels);
        let index = store.day_sizes("Me", "bob").unwrap();
        let day = export(&store, "Me", &Scope::Day("bob".into(), index[1].0), &l, &job, &out).unwrap();
        assert_eq!(day.file_name().unwrap(), "Me and Bob - 2026-11-09 (FCQ).html");
        let html = std::fs::read_to_string(&day).unwrap();
        assert!(html.contains("img-src data:;"));
        let d = data(&html);
        assert_eq!((d["single"].as_bool(), d["days"].as_array().unwrap().len()), (Some(true), 1));
        assert!(d["img"].get("e:gone").is_none());

        let all = export(&store, "Me", &Scope::Character, &l, &job, &out).unwrap();
        assert_eq!(all.file_name().unwrap(), "Me (FCQ).zip");
        let mut zip = zip::ZipArchive::new(File::open(&all).unwrap()).unwrap();
        let mut names: Vec<_> = (0..zip.len()).map(|i| zip.by_index(i).unwrap().name().unwrap().to_string()).collect();
        names.sort();
        assert_eq!(names, ["Me - Front_page.html", "Me and Bob.html", "index.html"]);
        let mut index = String::new();
        zip.by_name("index.html").unwrap().read_to_string(&mut index).unwrap();
        assert!(index.contains("<h2>Private messages</h2>") && index.contains("href=\"Me%20and%20Bob.html\""), "{index}");
        let mut room = String::new();
        zip.by_name("Me - Front_page.html").unwrap().read_to_string(&mut room).unwrap();
        assert_eq!(data(&room)["days"][0]["long"], 1);
        assert_eq!(data(&room)["img"]["a:bob"], "https://static.f-list.net/images/avatar/bob.png", "a channel links avatars");
        assert!(room.contains("img-src data: https://static.f-list.net;"));
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 3);

        let many: String = (0..DOWNLOADS).map(|i| format!("[eicon]e{i}[/eicon]")).collect();
        store.append("Me", "cy", "Cy", &rec(day1, kind::MESSAGE, "Cy", &format!("{many}[eicon]cached[/eicon]"))).unwrap();
        let before = downloads();
        let html = std::fs::read_to_string(export(&store, "Me", &Scope::Conversation("cy".into()), &l, &job, &out).unwrap()).unwrap();
        let d = data(&html);
        assert_eq!(downloads() - before, 1, "too many eicons: only the avatar downloaded");
        assert!(d["img"]["e:cached"].as_str().unwrap().starts_with("data:"));
        assert_eq!(d["img"]["e:e0"], "https://static.f-list.net/images/eicon/e0.gif");
        assert!(html.contains("img-src data: https://static.f-list.net;"));

        let job = Job { fetch: &fetch, progress: &|_, _| {}, cancelled: &|| true };
        let l = look(&dir, &labels);
        assert_eq!(export(&store, "Me", &Scope::Character, &l, &job, &root.join("cancelled")).unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(std::fs::read_dir(root.join("cancelled")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dotdot_room_and_cancel_before_commit() {
        let root = std::env::temp_dir().join(format!("fcq-html-dots-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let out = root.join("out");
        let store = LogDb::open(&root.join("logs.sqlite3")).unwrap();
        let t = Local.with_ymd_and_hms(2026, 11, 9, 12, 0, 0).unwrap().timestamp() as u32;
        for (key, name) in [("#adh-1", ".."), ("#adh-2", "Twin"), ("#adh-3", "twin"), ("#adh-4", "TWIN")] {
            store.append("Me", key, name, &rec(t, kind::MESSAGE, "Bob", "x")).unwrap();
        }
        let dir = Directory::default();
        let labels = json!({ "lang": "en" });
        let l = look(&dir, &labels);
        let fetch = |_: &str, _| None;
        let job = Job { fetch: &fetch, progress: &|_, _| {}, cancelled: &|| false };
        let page = export(&store, "Me", &Scope::Conversation("#adh-1".into()), &l, &job, &out).unwrap();
        assert_eq!(page.parent(), Some(out.as_path()));
        let day = export(&store, "Me", &Scope::Day("#adh-1".into(), store.day_sizes("Me", "#adh-1").unwrap()[0].0), &l, &job, &out).unwrap();
        assert_eq!(day.parent(), Some(out.as_path()));
        let all = export(&store, "Me", &Scope::Character, &l, &job, &out).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(&all).unwrap()).unwrap();
        let mut n: Vec<_> = (0..zip.len()).map(|i| zip.by_index(i).unwrap().name().unwrap().to_lowercase()).collect();
        n.sort();
        assert_eq!(n, ["index.html", "me - twin (2).html", "me - twin (3).html", "me - twin.html", "me -.html"]);
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 3);

        let before = std::fs::read(&all).unwrap();
        let polls = AtomicUsize::new(0);
        let late = || polls.fetch_add(1, Ordering::SeqCst) >= 5;
        let job = Job { fetch: &fetch, progress: &|_, _| {}, cancelled: &late };
        assert_eq!(export(&store, "Me", &Scope::Character, &l, &job, &out).unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(std::fs::read(&all).unwrap(), before, "the earlier export stays");
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 3);
        let _ = std::fs::remove_dir_all(&root);
    }
}
