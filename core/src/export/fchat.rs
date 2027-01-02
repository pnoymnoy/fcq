//! Log export in 3.0's formats (`Logs.vue` `getLogs`): same lines, same HTML with 3.0's stylesheet.
//! Our fixes: no stray `<div>` in plain text, sub/superscript don't stretch the line, spoilers
//! work.

use super::{Directory, Scope, commit, date, sanitize, title, unique};
use crate::bbcode::{self, FIND_URL_RE, Node, Set, Tag};
use crate::logs::{Logs, Record, kind};
use crate::profile::local_datetime;
use chrono::{Datelike, Local, TimeZone, Timelike};
use std::collections::HashSet;
use std::io::{self, Seek, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Text,
    Html,
}

/// 3.0's elements and classes so its theme styles them. Unlike 3.0, an invalid `[url]` stays
/// literal and spoilers reveal on click.
pub fn html(text: &str, dir: &Directory) -> String {
    let mut out = String::new();
    nodes(&bbcode::parse(text, Set::Chat, &|_| false, 0), true, dir, &mut out);
    out
}

fn link(url: &str, text: &str, title: &str, out: &mut String) {
    let e = bbcode::escape;
    out.push_str(&format!(
        "<span><i class=\"fa fa-link\"></i><a href=\"{0}\" rel=\"nofollow noreferrer noopener\" target=\"_blank\" class=\"user-link\" title=\"{1}\">{2}</a><span class=\"link-domain bbcode-pseudo\"> [{3}]</span></span>",
        e(url),
        e(title),
        e(text),
        e(bbcode::domain(url))
    ));
}

fn nodes(list: &[Node], linkify: bool, dir: &Directory, out: &mut String) {
    for n in list {
        match n {
            Node::Text(t, _) if linkify => {
                let mut last = 0;
                for m in FIND_URL_RE.captures_iter(t).filter(|m| m.get(1).is_none()) {
                    let url = m.get(2).unwrap();
                    out.push_str(&bbcode::escape(&t[last..url.start()]));
                    link(url.as_str(), url.as_str(), url.as_str(), out);
                    last = url.end();
                }
                out.push_str(&bbcode::escape(&t[last..]));
            }
            Node::Text(t, _) => out.push_str(&bbcode::escape(t)),
            Node::Tag(tag, param, kids, ..) => {
                let (open, close) = match tag {
                    Tag::B => ("<strong>".to_string(), "</strong>"),
                    Tag::I => ("<em>".into(), "</em>"),
                    Tag::U => ("<u>".into(), "</u>"),
                    Tag::S => ("<del>".into(), "</del>"),
                    Tag::Sub => ("<sub>".into(), "</sub>"),
                    Tag::Sup => ("<sup>".into(), "</sup>"),
                    Tag::Big => ("<span class=\"bigText\">".into(), "</span>"),
                    Tag::Color => (format!("<span class=\"{param}Text\">"), "</span>"),
                    Tag::Spoiler => ("<a href=\"#\" onclick=\"this.nextSibling.removeAttribute('hidden');this.remove();return false\">[click to show spoiler]</a><span hidden=\"\">".into(), "</span>"),
                    _ => ("<span>".into(), "</span>"),
                };
                out.push_str(&open);
                nodes(kids, linkify && *tag != Tag::Noparse, dir, out);
                out.push_str(close);
            }
            Node::Leaf(tag, param, content, _) => leaf(*tag, param, content, dir, out),
        }
    }
}

fn leaf(tag: Tag, param: &str, content: &str, dir: &Directory, out: &mut String) {
    let e = bbcode::escape;
    let key = content.to_lowercase();
    match tag {
        Tag::Url => {
            if let Some((url, text)) = bbcode::analyze_url(param, content) {
                link(&url, &text, &url, out);
            }
        }
        Tag::User => {
            let person = dir.characters.get(&key);
            let (crown, op) = person.map_or((false, false), |p| (p.crown, p.chat_op));
            out.push_str(&format!("<span class=\"user-view gender-{}{}\">", bbcode::escape(&dir.gender(content)), if person.is_some_and(|p| p.bookmark) { " user-bookmark" } else { "" }));
            out.push_str(if crown { "<span class=\"fa-fw fa fa-birthday-cake\"></span>" } else { "" });
            out.push_str(if op { "<span class=\"far fa-gem\"></span>" } else { "" });
            out.push_str(&format!("{}</span>", e(person.map_or(content, |p| &p.name))));
        }
        Tag::Icon | Tag::Eicon => {
            let src = if tag == Tag::Icon { bbcode::avatar_url(content) } else { bbcode::eicon_url(content, !dir.png_eicons) };
            out.push_str(&format!("<img src=\"{}\" alt=\"{1}\" title=\"{1}\" class=\"character-avatar icon\">", e(&src), e(content)));
        }
        Tag::Session | Tag::Channel => {
            let room = dir.channels.get(&key);
            let attrs = if room.is_some_and(|r| r.joined) { " disabled=\"disabled\"" } else { "" };
            let shown = if tag == Tag::Session { param } else { content };
            let (name, count) = room.map_or((shown.to_string(), String::new()), |r| (r.name.clone(), format!("<span class=\"bbcode-pseudo\"> ({})</span>", r.members)));
            out.push_str(&format!("<span><a href=\"#\"{attrs}><span class=\"fa fa-hashtag\"></span>{}{count}</a></span>", e(&name)));
        }
        _ => out.push_str(&e(content)),
    }
}

// The spoiler's inline handler is the only script; styles are inline, images F-List's or data:.
const CSP: &str = "default-src 'none'; img-src data: https://static.f-list.net; style-src 'unsafe-inline'; script-src 'unsafe-hashes' 'sha256-XvLuHMM5yWe8oeGomX74BVa1Dz5fr5n7blUO/DgshHI='; base-uri 'none'; form-action 'none'";

const THEME: &str = include_str!("../../assets/fchat3-default.css");

impl Format {
    pub fn parse(name: &str) -> Option<Format> {
        match name {
            "txt" => Some(Format::Text),
            "html" => Some(Format::Html),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Text => "txt",
            Format::Html => "html",
        }
    }

    pub fn document(self, records: &[Record], dir: &Directory) -> String {
        let html = self == Format::Html;
        let mut out = String::new();
        if html {
            out.push_str(&format!("<meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\"><div class=\"messages bbcode\"><style>body {{ padding: 10px; }} .messages sub, .messages sup {{ line-height: inherit }} "));
            out.push_str(THEME);
            out.push_str("</style>");
        }
        for r in records {
            out.push_str(&line(r, html.then_some(dir)));
        }
        if html {
            out.push_str("</div>");
        }
        out
    }
}

/// 3.0's `messageToString`, including the extra space it leaves before an action's text.
fn line(r: &Record, dir: Option<&Directory>) -> String {
    let mut out = format!("[{}] ", local_datetime(r.time as i64));
    if r.kind != kind::EVENT {
        if r.kind == kind::ACTION {
            out.push('*');
        }
        match dir {
            Some(dir) => out.push_str(&format!("<span class=\"user-view gender-{}\">{}</span>", bbcode::escape(&dir.gender(&r.sender)), bbcode::escape(&r.sender))),
            None => out.push_str(&r.sender),
        }
        if r.kind == kind::MESSAGE {
            out.push(':');
        }
    }
    let text = match dir {
        Some(dir) => html(&r.text, dir),
        None => r.text.clone(),
    };
    out.push_str(&format!(" {text}\r\n"));
    out
}

/// Replaces an earlier export of the same name, whatever its format.
pub fn export(store: &dyn Logs, character: &str, scope: &Scope, format: Format, dir: &Directory, out: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(out)?;
    let ext = format.extension();
    let name_of = |key: &str| store.name(character, key);
    let never = || false;
    match scope {
        Scope::Day(key, day) => {
            let records = store.read_day(character, key, *day)?;
            let path = out.join(format!("{} - {}.{ext}", sanitize(&title(character, key, &name_of(key)?, false)), date(*day)));
            commit(&path, &never, |f| f.write_all(format.document(&records, dir).as_bytes()))?;
            Ok(path)
        }
        Scope::Conversation(key) => {
            let folder = sanitize(&title(character, key, &name_of(key)?, false));
            let path = out.join(format!("{folder}.zip"));
            commit(&path, &never, |f| {
                let mut zip = zip::ZipWriter::new(f);
                add_days(&mut zip, store, character, key, &folder, format, dir)?;
                zip.finish().map(drop).map_err(io::Error::other)
            })?;
            Ok(path)
        }
        Scope::Character => {
            let path = out.join(format!("{}.zip", sanitize(character)));
            commit(&path, &never, |f| {
                let mut zip = zip::ZipWriter::new(f);
                let mut taken = HashSet::new();
                for (key, name) in store.conversations(character)? {
                    let folder = unique(&mut taken, &sanitize(&title(character, &key, &name, true)));
                    add_days(&mut zip, store, character, &key, &folder, format, dir)?;
                }
                zip.finish().map(drop).map_err(io::Error::other)
            })?;
            Ok(path)
        }
    }
}

fn add_days<W: Write + Seek>(zip: &mut zip::ZipWriter<W>, store: &dyn Logs, character: &str, key: &str, folder: &str, format: Format, dir: &Directory) -> io::Result<()> {
    for (day, _) in store.day_sizes(character, key)? {
        let records = store.read_day(character, key, day)?;
        if records.is_empty() {
            continue;
        }
        let mut options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        if let Some(t) = records.last().and_then(|r| Local.timestamp_opt(r.time as i64, 0).single())
            && let Ok(t) = zip::DateTime::from_date_and_time(t.year() as u16, t.month() as u8, t.day() as u8, t.hour() as u8, t.minute() as u8, t.second() as u8)
        {
            options = options.last_modified_time(t);
        }
        zip.start_file(format!("{folder}/{}.{}", date(day), format.extension()), options).map_err(io::Error::other)?;
        zip.write_all(format.document(&records, dir).as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{Person, Room};
    use std::fs::File;
    use crate::logdb::LogDb;
    use crate::logs::Record;
    use std::time::Duration;

    fn rec(time: u32, kind: u8, sender: &str, text: &str) -> Record {
        Record { time, kind, sender: sender.into(), text: text.into() }
    }

    fn h(text: &str) -> String {
        html(text, &Directory::default())
    }

    #[test]
    fn nesting_is_bounded() {
        let at = std::time::Instant::now();
        let out = h(&("[b]".repeat(16_000) + "x"));
        assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
        assert!(out.starts_with("<strong>") && out.contains("[b]") && out.contains("x</strong></strong>"));
        assert!(out.matches("<strong>").count() < 200);
    }

    #[test]
    fn writes_3_0_markup() {
        assert_eq!(h(""), "");
        assert_eq!(h("a < b & [b]bold[/b] [i]it[/i] [u]u[/u] [s]s[/s]"), "a &lt; b &amp; <strong>bold</strong> <em>it</em> <u>u</u> <del>s</del>");
        assert_eq!(h("[color=red]red[/color] [color=nope]x[/color]"), "<span class=\"redText\">red</span> [color=nope]x[/color]");
        assert_eq!(h("[sup][b]b[/b][url=http://x.co]l[/url][/sup]"), "<sup><strong>b</strong>[url=http://x.co]l[/url]</sup>");
        assert_eq!(h("[noparse][b]x[/b] http://x.co/a[/noparse] [big]B[i]i[/i][/big]"), "<span>[b]x[/b] http://x.co/a</span> [big]B<em>i</em>[/big]");
        assert_eq!(
            h("see https://example.com/a?b=1"),
            "see <span><i class=\"fa fa-link\"></i><a href=\"https://example.com/a?b=1\" rel=\"nofollow noreferrer noopener\" target=\"_blank\" class=\"user-link\" title=\"https://example.com/a?b=1\">https://example.com/a?b=1</a><span class=\"link-domain bbcode-pseudo\"> [example.com]</span></span>"
        );
        assert_eq!(h("[url=www.x.co/a b]named[/url]").matches("href=\"https://www.x.co/a%20b\"").count(), 1);
        assert_eq!(h("[url]notaurl[/url]"), "[url]notaurl[/url]");
        assert_eq!(
            h("[spoiler]secret [b]x[/b][/spoiler]!"),
            "<a href=\"#\" onclick=\"this.nextSibling.removeAttribute('hidden');this.remove();return false\">[click to show spoiler]</a><span hidden=\"\">secret <strong>x</strong></span>!"
        );
        assert_eq!(
            h("[eicon]Wave[/eicon][icon]Bob[/icon]"),
            "<img src=\"https://static.f-list.net/images/eicon/wave.gif\" alt=\"Wave\" title=\"Wave\" class=\"character-avatar icon\"><img src=\"https://static.f-list.net/images/avatar/bob.png\" alt=\"Bob\" title=\"Bob\" class=\"character-avatar icon\">"
        );
        assert_eq!(h("[eicon]bad!name[/eicon]"), "[eicon]bad!name[/eicon]");
        assert_eq!(h("[user]bob[/user]"), "<span class=\"user-view gender-none\">bob</span>");
        assert_eq!(h("[session=Cozy]adh-1[/session]"), "<span><a href=\"#\"><span class=\"fa fa-hashtag\"></span>Cozy</a></span>");
    }

    #[test]
    fn uses_what_the_session_knows() {
        let mut dir = Directory::default();
        dir.characters.insert("bob".into(), Person { name: "Bob".into(), gender: "Male".into(), chat_op: true, crown: false, bookmark: true });
        dir.channels.insert("frontpage".into(), Room { name: "Frontpage".into(), members: 42, joined: true });
        assert_eq!(html("[user]bob[/user]", &dir), "<span class=\"user-view gender-male user-bookmark\"><span class=\"far fa-gem\"></span>Bob</span>");
        assert_eq!(
            html("[channel]Frontpage[/channel]", &dir),
            "<span><a href=\"#\" disabled=\"disabled\"><span class=\"fa fa-hashtag\"></span>Frontpage<span class=\"bbcode-pseudo\"> (42)</span></a></span>"
        );
        assert_eq!(dir.gender("BOB"), "male");
        assert_eq!(dir.gender("nobody"), "none");
    }

    #[test]
    fn documents_are_3_0s_with_fixes() {
        let t = Local.with_ymd_and_hms(2026, 11, 9, 14, 5, 0).unwrap().timestamp() as u32;
        let records = [
            rec(t, kind::MESSAGE, "Bob", "hi [b]there[/b]"),
            rec(t, kind::ACTION, "Bob", " waves"),
            rec(t, kind::AD, "Bob", "an ad"),
            rec(t, kind::EVENT, "", "[user]Al[/user] is now away."),
        ];
        let none = Directory::default();
        assert_eq!(
            Format::Text.document(&records, &none),
            "[2026-11-09 14:05] Bob: hi [b]there[/b]\r\n[2026-11-09 14:05] *Bob  waves\r\n[2026-11-09 14:05] Bob an ad\r\n[2026-11-09 14:05]  [user]Al[/user] is now away.\r\n"
        );
        let mut dir = Directory::default();
        dir.characters.insert("bob".into(), Person { name: "Bob".into(), gender: "Male".into(), ..Default::default() });
        let html = Format::Html.document(&records[..1], &dir);
        assert!(html.starts_with("<meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\""), "{}", &html[..80]);
        assert!(html.contains("<style>body { padding: 10px; } .messages sub"));
        let hostile = Format::Html.document(&[rec(t, kind::MESSAGE, "<img src=x onerror=alert(1)>", "x")], &dir);
        assert!(hostile.contains("&lt;img src=x onerror=alert(1)&gt;") && !hostile.contains("<img src=x"), "escaped");
        let plain = Format::Text.document(&[rec(t, kind::MESSAGE, "<b>", "x")], &dir);
        assert!(plain.contains("<b>:"), "text stays as it is");
        assert!(html.contains(".purpleText{"), "3.0's theme is pasted in");
        assert!(html.ends_with("</style>[2026-11-09 14:05] <span class=\"user-view gender-male\">Bob</span>: hi <strong>there</strong>\r\n</div>"), "{}", &html[html.len() - 150..]);
    }

    #[test]
    fn exports_replace_earlier_ones() {
        let root = std::env::temp_dir().join(format!("fcq-export-{}", std::process::id()));
        let out = root.join("out/new");
        let _ = std::fs::remove_dir_all(&root);
        let store = LogDb::open(&root.join("logs.sqlite3")).unwrap();
        let day1 = Local.with_ymd_and_hms(2026, 11, 8, 12, 0, 0).unwrap().timestamp() as u32;
        let day2 = Local.with_ymd_and_hms(2026, 11, 9, 21, 30, 10).unwrap().timestamp() as u32;
        store.append("Me", "#frontpage", "Front/page", &rec(day1, kind::MESSAGE, "Bob", "one")).unwrap();
        store.append("Me", "#frontpage", "Front/page", &rec(day2, kind::MESSAGE, "Bob", "two")).unwrap();
        store.append("Me", "bob", "Bob", &rec(day2 - 60, kind::MESSAGE, "Bob", "pm")).unwrap();
        let none = Directory::default();
        let index = store.day_sizes("Me", "#frontpage").unwrap();
        let fresh = |p: &Path| std::fs::metadata(p).unwrap().modified().unwrap().elapsed().is_ok_and(|e| e < Duration::from_secs(60));

        let day = export(&store, "Me", &Scope::Day("#frontpage".into(), index[1].0), Format::Text, &none, &out).unwrap();
        assert_eq!(day.file_name().unwrap(), "Front_page - 2026-11-09.txt");
        assert!(std::fs::read_to_string(&day).unwrap().ends_with("Bob: two\r\n"));
        assert!(fresh(&day));
        let pm = export(&store, "Me", &Scope::Day("bob".into(), index[1].0), Format::Text, &none, &out).unwrap();
        assert_eq!(pm.file_name().unwrap(), "Me and Bob - 2026-11-09.txt");
        export(&store, "Me", &Scope::Day("bob".into(), index[1].0), Format::Text, &none, &out).unwrap();
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2, "replaced, not numbered");
        store.append("Me", "adh-1", r"..\..\x/y", &rec(day2, kind::MESSAGE, "Bob", "planted")).unwrap();
        let room = export(&store, "Me", &Scope::Day("adh-1".into(), store.day_sizes("Me", "adh-1").unwrap()[0].0), Format::Text, &none, &out).unwrap();
        assert_eq!(room.parent(), Some(out.as_path()));
        assert_eq!(room.file_name().unwrap(), "Me and .._.._x_y - 2026-11-09.txt");
        std::fs::remove_file(room).unwrap();

        let entries = |p: &Path| {
            let mut z = zip::ZipArchive::new(File::open(p).unwrap()).unwrap();
            let mut names = Vec::new();
            for i in 0..z.len() {
                let mut f = z.by_index(i).unwrap();
                assert_eq!(f.compression(), zip::CompressionMethod::Deflated);
                let mut text = String::new();
                io::Read::read_to_string(&mut f, &mut text).unwrap();
                let t = f.last_modified().unwrap();
                names.push(format!("{} {:02}:{:02}", f.name().unwrap(), t.hour(), t.minute()));
            }
            names.sort();
            names
        };
        let conv = export(&store, "Me", &Scope::Conversation("#frontpage".into()), Format::Html, &none, &out).unwrap();
        assert_eq!(conv.file_name().unwrap(), "Front_page.zip");
        assert_eq!(entries(&conv), ["Front_page/2026-11-08.html 12:00", "Front_page/2026-11-09.html 21:30"]);
        assert!(fresh(&conv));
        let all = export(&store, "Me", &Scope::Character, Format::Text, &none, &out).unwrap();
        assert_eq!(all.file_name().unwrap(), "Me.zip");
        assert_eq!(entries(&all), ["Me - Front_page/2026-11-08.txt 12:00", "Me - Front_page/2026-11-09.txt 21:30", "Me and .._.._x_y/2026-11-09.txt 21:30", "Me and Bob/2026-11-09.txt 21:29"]);
        store.append("Me", "#x1", "Twin", &rec(day2, kind::MESSAGE, "Bob", "one")).unwrap();
        store.append("Me", "#x2", "Twin", &rec(day2, kind::MESSAGE, "Bob", "two")).unwrap();
        let twins = entries(&export(&store, "Me", &Scope::Character, Format::Text, &none, &out).unwrap());
        let folders: std::collections::BTreeSet<_> = twins.iter().filter(|e| e.contains("Twin")).map(|e| e.split('/').next().unwrap().to_string()).collect();
        assert_eq!(folders.len(), 2, "{twins:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn names(p: &Path) -> Vec<String> {
        let mut z = zip::ZipArchive::new(File::open(p).unwrap()).unwrap();
        (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect()
    }

    #[test]
    fn dotdot_room_and_twins_stay_inside() {
        let root = std::env::temp_dir().join(format!("fcq-export-dots-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let out = root.join("out");
        let store = LogDb::open(&root.join("logs.sqlite3")).unwrap();
        let t = Local.with_ymd_and_hms(2026, 11, 9, 12, 0, 0).unwrap().timestamp() as u32;
        let none = Directory::default();
        for (key, name) in [("#adh-1", ".."), ("#adh-2", "Twin"), ("#adh-3", "twin"), ("#adh-4", "TWIN")] {
            store.append("Me", key, name, &rec(t, kind::MESSAGE, "Bob", "x")).unwrap();
        }
        let conv = export(&store, "Me", &Scope::Conversation("#adh-1".into()), Format::Text, &none, &out).unwrap();
        assert_eq!(conv.parent(), Some(out.as_path()));
        assert_eq!(names(&conv), ["_/2026-11-09.txt"]);
        let day = export(&store, "Me", &Scope::Day("#adh-1".into(), store.day_sizes("Me", "#adh-1").unwrap()[0].0), Format::Text, &none, &out).unwrap();
        assert_eq!(day.parent(), Some(out.as_path()));
        let all = export(&store, "Me", &Scope::Character, Format::Html, &none, &out).unwrap();
        let n = names(&all);
        assert!(n.iter().all(|e| !e.contains("..") && e.matches('/').count() == 1), "{n:?}");
        let folders: HashSet<_> = n.iter().map(|e| e.split('/').next().unwrap().to_lowercase()).collect();
        assert_eq!(folders.len(), 4, "{n:?}");
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 3, "no temp files left");
        let _ = std::fs::remove_dir_all(&root);
    }

}
