//! BBCode: 3.0's parser (bbcode/parser.ts, chat and profile tag sets) plus Rising's additions,
//! rendered to Qt rich text.

use crate::fancy;
use regex::Regex;
use serde::Serialize;
use std::cell::Cell;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tag {
    B,
    I,
    U,
    S,
    Noparse,
    Sub,
    Sup,
    Big,
    Small,
    Color,
    Url,
    Spoiler,
    User,
    Icon,
    Eicon,
    Session,
    Channel,
    Hr,
    Quote,
    Left,
    Right,
    Center,
    Justify,
    Indent,
    Heading,
    Collapse,
    Img,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Set {
    Chat,
    Profile,
}

/// Equal to every other span, so comparing nodes compares structure only.
#[derive(Clone, Copy, Debug, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl PartialEq for Span {
    fn eq(&self, _: &Span) -> bool {
        true
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Node {
    Text(String, Span),
    /// The closing span is empty at the end of the input when unclosed.
    Tag(Tag, String, Vec<Node>, Span, Span),
    Leaf(Tag, String, String, Span),
}

const fn bit(t: Tag) -> u64 {
    1 << t as u32
}
const fn mask(tags: &[Tag]) -> u64 {
    let mut m = 0;
    let mut i = 0;
    while i < tags.len() {
        m |= bit(tags[i]);
        i += 1;
    }
    m
}
const ALL: u64 = u64::MAX;
use Tag::*;
const INLINE: u64 = mask(&[B, I, U, S, Color]);
const INLINE_URL: u64 = mask(&[Url, I, U, B, Color, S]);
const HEADING: u64 = mask(&[Collapse, Justify, Center, Left, Right, Url, I, U, B, Color, S, Big, Sub]);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Element,
    Single,
    Text,
}

fn inner(tag: Tag) -> u64 {
    match tag {
        Sup | Sub | Big => INLINE,
        Noparse | Url | User | Icon | Eicon | Session | Channel => 0,
        _ => ALL,
    }
}

fn lookup(set: Set, name: &str) -> Option<(Tag, Kind, u64)> {
    use Kind::*;
    let chat = set == Set::Chat;
    Some(match name {
        "b" => (B, Element, ALL),
        "i" => (I, Element, ALL),
        "u" => (U, Element, ALL),
        "s" => (S, Element, ALL),
        "noparse" => (Noparse, Element, 0),
        "sup" => (Sup, Element, INLINE),
        "sub" => (Sub, Element, if chat { INLINE } else { INLINE_URL }),
        "color" => (Color, Element, ALL),
        "url" => (Url, Text, 0),
        "user" => (User, Text, 0),
        "icon" => (Icon, Text, 0),
        "eicon" => (Eicon, Text, 0),
        "spoiler" if chat => (Spoiler, Element, ALL),
        "session" if chat => (Session, Text, 0),
        "channel" if chat => (Channel, Text, 0),
        _ if chat => return None,
        "big" => (Big, Element, INLINE_URL),
        "small" => (Small, Element, INLINE_URL),
        "hr" => (Hr, Single, 0),
        "quote" => (Quote, Element, ALL),
        "left" => (Left, Element, ALL),
        "right" => (Right, Element, ALL),
        "center" => (Center, Element, ALL),
        "justify" => (Justify, Element, ALL),
        "indent" => (Indent, Element, ALL),
        "heading" => (Heading, Element, HEADING),
        "collapse" => (Collapse, Element, ALL),
        "img" => (Img, Text, 0),
        _ => return None,
    })
}

pub const COLORS: [(&str, u32); 12] = [
    ("red", 0xff0000),
    ("orange", 0xff6600),
    ("yellow", 0xffff00),
    ("green", 0x00ff00),
    ("cyan", 0x00ffff),
    ("blue", 0x0000ff),
    ("purple", 0x9933ff),
    ("pink", 0xff99cc),
    ("black", 0x000000),
    ("brown", 0x8a6d3b),
    ("white", 0xffffff),
    ("gray", 0xcccccc),
];

pub fn gender_rgb(gender: &str) -> u32 {
    match gender.to_lowercase().as_str() {
        "female" => 0xFF6699,
        "male" => 0x6699FF,
        "herm" => 0x9B30FF,
        "male-herm" => 0x007FFF,
        "shemale" => 0xCC66FF,
        "cunt-boy" => 0x00CC66,
        "transgender" => 0xEE8822,
        "" => 0x555555,
        _ => 0xFFFFBB,
    }
}

fn luminance(rgb: u32) -> f64 {
    let linear = |c: u32| {
        let c = f64::from(c & 0xff) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(rgb >> 16) + 0.7152 * linear(rgb >> 8) + 0.0722 * linear(rgb)
}

fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// 3:1: WCAG's large-text minimum.
pub fn readable(color: u32, background: u32) -> u32 {
    const MIN: f64 = 3.0;
    let toward = if contrast(0xffffff, background) > contrast(0x000000, background) { 0xffffff } else { 0x000000 };
    let mix = |t: f64| {
        let channel = |shift: u32| {
            let (c, e) = (f64::from((color >> shift) & 0xff), f64::from((toward >> shift) & 0xff));
            ((c + (e - c) * t).round() as u32) << shift
        };
        channel(16) | channel(8) | channel(0)
    };
    (0..=20).map(|step| mix(f64::from(step) / 20.0)).find(|&c| contrast(c, background) >= MIN).unwrap_or(toward)
}

fn is_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c.is_whitespace())
}

const URL_FORMAT: &str = r#"((?:https?|ftps?|irc)://[^\s/$.?#"']+\.[^\s"]+)"#;
pub fn is_url(text: &str) -> bool {
    URL_RE.is_match(text)
}
static URL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^{URL_FORMAT}$")).unwrap());
pub(crate) static FIND_URL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)(\[url[=\]]\s*)?{URL_FORMAT}")).unwrap());
static NESTED_URL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\[url=?\](.+)\[/url\]$").unwrap());
static DOMAIN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:(?:https?|ftps?|irc):)?//(?:www\.)?([^/]+)").unwrap());

pub(crate) fn analyze_url(param: &str, content: &str) -> Option<(String, String)> {
    let (url, text) = if !param.is_empty() {
        (param.trim(), if content.is_empty() { param } else { content })
    } else if !content.is_empty() {
        (NESTED_URL_RE.captures(content).map_or(content, |c| c.get(1).unwrap().as_str()), content)
    } else {
        return None;
    };
    let mut url = url.replace(' ', "%20");
    if url.starts_with("www.") {
        url.insert_str(0, "https://");
    }
    URL_RE.is_match(&url).then(|| (url, text.to_string()))
}

static CHARACTER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^https?://(?:www\.)?f-list\.net/(?:c/([^/?#]+)/?|character\.php\?(?:[^#]*&)?c=([^&#]+))").unwrap()
});

fn character_link(url: &str) -> Option<String> {
    let c = CHARACTER_RE.captures(url)?;
    let name = c.get(1).or(c.get(2))?.as_str().replace('+', " ").replace("%20", " ");
    is_name(&name).then_some(name)
}

pub fn domain(url: &str) -> &str {
    DOMAIN_RE.captures(url).map_or("", |c| c.get(1).unwrap().as_str())
}

fn valid_leaf(tag: Tag, param: &str, content: &str, has_inline: &dyn Fn(&str) -> bool) -> bool {
    match tag {
        Url => analyze_url(param, content).is_some(),
        User | Icon | Eicon => is_name(content),
        Img => !param.is_empty() && param.bytes().all(|b| b.is_ascii_digit()) && has_inline(param),
        _ => true,
    }
}

fn range(s: &str, a: isize, b: isize) -> Span {
    let clamp = |x: isize| x.clamp(0, s.len() as isize) as usize;
    let (a, b) = (clamp(a), clamp(b));
    Span { start: a.min(b), end: a.max(b) }
}

fn substring(s: &str, a: isize, b: isize) -> &str {
    let r = range(s, a, b);
    &s[r.start..r.end]
}

/// 3.0's `i + 1` steps one UTF-16 unit: here the whole character, so slices stay on boundaries.
fn after(s: &str, i: usize) -> usize {
    i + s.get(i..).and_then(|r| r.chars().next()).map_or(1, char::len_utf8)
}

fn last_open(s: &str, from: usize) -> isize {
    s.as_bytes()[..(from + 1).min(s.len())].iter().rposition(|&c| c == b'[').map_or(-1, |p| p as isize)
}

fn push_text(out: &mut Vec<Node>, s: &str, at: Span) {
    if at.start >= at.end {
        return;
    }
    if let Some(Node::Text(t, span)) = out.last_mut()
        && span.end == at.start
    {
        t.push_str(&s[at.start..at.end]);
        span.end = at.end;
    } else {
        out.push(Node::Text(s[at.start..at.end].to_string(), at));
    }
}

/// Qt takes minutes for a long text once no width is left.
const INDENT_MAX: usize = 320;
/// Far above real text, far below where Qt gets slow or hangs.
const RUN_MAX: usize = 1_000;
const WORD_MAX: usize = 10_000;

fn margins(tag: Tag) -> usize {
    match tag {
        Indent => 40,
        Quote => 80,
        _ => 0,
    }
}

struct Parser<'a> {
    s: &'a str,
    set: Set,
    has_inline: &'a dyn Fn(&str) -> bool,
    disabled: u64,
    /// Bytes left to read more than once.
    budget: Cell<usize>,
    indent: Cell<usize>,
}

impl Parser<'_> {
    /// `out` is None while only skipping over a text tag.
    fn parse(&self, start: usize, this: Option<(Tag, u64)>, mut out: Option<&mut Vec<Node>>, allowed: u64, depth: usize) -> (usize, bool) {
        let s = self.s;
        let b = s.as_bytes();
        let self_allowed = this.is_none_or(|(t, _)| allowed & bit(t) != 0);
        let allowed = this.map_or(allowed, |(_, inner)| allowed & inner);
        let (mut tag_start, mut param_start): (isize, isize) = (-1, -1);
        let mut mark = start;
        let mut in_collapse_param = false;
        let mut i = start;
        while i < b.len() {
            if out.is_none() || !self_allowed {
                if self.budget.get() == 0 {
                    if let Some(out) = out {
                        push_text(out, s, Span { start: mark, end: b.len() });
                    }
                    return (b.len(), false);
                }
                self.budget.set(self.budget.get() - 1);
            }
            let c = b[i];
            if c == b'[' && !in_collapse_param {
                tag_start = i as isize;
                param_start = -1;
            } else if c == b'=' && tag_start != -1 && param_start == -1 {
                param_start = i as isize;
                if self.set == Set::Profile && substring(s, tag_start + 1, i as isize).trim().eq_ignore_ascii_case("collapse") {
                    in_collapse_param = true;
                }
            } else if c == b']' && tag_start != -1 {
                let param_index = if param_start == -1 { i as isize } else { param_start };
                let key = substring(s, tag_start + 1, param_index).trim().to_lowercase();
                if key.is_empty() {
                    tag_start = -1;
                    i += 1;
                    continue;
                }
                let param = if param_start > tag_start { substring(s, param_start + 1, i as isize).trim() } else { "" };
                let (close, key) = match key.strip_prefix('/') {
                    Some(k) => (true, k.trim()),
                    None => (false, key.as_str()),
                };
                let Some((tag, kind, inner)) = lookup(self.set, key).filter(|(t, ..)| self.disabled & bit(*t) == 0) else {
                    tag_start = -1;
                    i += 1;
                    continue;
                };
                if in_collapse_param && i >= 3 && b[i - 3..=i].eq_ignore_ascii_case(b"[hr]") {
                    i += 1;
                    continue;
                }
                in_collapse_param = false;
                if !close && depth > 100 {
                    // 3.0 flattens tags this deep but keeps recursing. Hostile nesting would
                    // overflow our stack, so they stay text.
                    tag_start = -1;
                    i += 1;
                    continue;
                }
                if !close {
                    // 3.0 keeps these: a later "]" (":]") reopened the tag and repeated text.
                    let tag_start = std::mem::replace(&mut tag_start, -1);
                    param_start = -1;
                    let tag_allowed = allowed & bit(tag) != 0;
                    if let Some(out) = out.as_deref_mut() {
                        push_text(out, s, range(s, mark as isize, if tag_allowed { tag_start } else { i as isize + 1 }));
                        mark = i + 1;
                    }
                    if !tag_allowed || out.is_none() {
                        (i, _) = self.parse(i + 1, Some((tag, inner)), out.as_deref_mut(), allowed, depth + 1);
                        mark = after(s, i);
                        i = mark;
                        continue;
                    }
                    let out = out.as_deref_mut().unwrap();
                    let open = range(s, tag_start, i as isize + 1);
                    match kind {
                        Kind::Text => {
                            let (end, _) = self.parse(i + 1, Some((tag, inner)), None, allowed, depth + 1);
                            if self.budget.get() == 0 {
                                push_text(out, s, Span { start: open.start, end: b.len() });
                                return (b.len(), false);
                            }
                            let content = substring(s, mark as isize, last_open(s, end));
                            mark = after(s, end);
                            if valid_leaf(tag, param, content, self.has_inline) {
                                out.push(Node::Leaf(tag, param.to_string(), content.to_string(), Span { start: open.start, end: mark.min(b.len()) }));
                            } else {
                                push_text(out, s, range(s, tag_start, mark as isize));
                            }
                            i = mark;
                            continue;
                        }
                        Kind::Single => out.push(Node::Tag(tag, param.to_string(), Vec::new(), open, Span { start: open.end, end: open.end })),
                        Kind::Element if self.indent.get() + margins(tag) > INDENT_MAX => {
                            (i, _) = self.parse(i + 1, Some((tag, inner)), Some(&mut *out), allowed, depth + 1);
                        }
                        Kind::Element if tag != Color || COLORS.iter().any(|(n, ..)| *n == param) => {
                            let mut children = Vec::new();
                            let closed;
                            self.indent.update(|n| n + margins(tag));
                            (i, closed) = self.parse(i + 1, Some((tag, inner)), Some(&mut children), allowed, depth + 1);
                            self.indent.update(|n| n - margins(tag));
                            let close = if closed { Span { start: s[..i].rfind('[').unwrap_or(i), end: i + 1 } } else { Span { start: b.len(), end: b.len() } };
                            out.push(Node::Tag(tag, param.to_string(), children, open, close));
                        }
                        Kind::Element => {
                            push_text(out, s, open);
                            let closed;
                            (i, closed) = self.parse(i + 1, Some((tag, inner)), Some(&mut *out), allowed, depth + 1);
                            if closed {
                                push_text(out, s, Span { start: s[..i].rfind('[').unwrap_or(i), end: i + 1 });
                            }
                        }
                    }
                    mark = i + 1;
                } else if let Some((t, _)) = this {
                    if t == tag {
                        if let Some(out) = out {
                            push_text(out, s, range(s, mark as isize, if self_allowed { tag_start } else { i as isize + 1 }));
                        }
                        return (i, true);
                    }
                    if !self_allowed {
                        return (mark - 1, false);
                    }
                }
            }
            i += 1;
        }
        if mark < b.len()
            && let Some(out) = out
        {
            push_text(out, s, Span { start: mark, end: b.len() });
            mark = b.len();
        }
        (mark, false)
    }
}

pub fn parse(input: &str, set: Set, has_inline: &dyn Fn(&str) -> bool, disabled: u64) -> Vec<Node> {
    let mut out = Vec::new();
    let budget = Cell::new(16 * input.len() + 4096);
    Parser { s: input, set, has_inline, disabled, budget, indent: Cell::new(0) }.parse(0, None, Some(&mut out), ALL, 0);
    out
}

pub fn tag_mask(names: &[String]) -> u64 {
    let find = |n: &str| lookup(Set::Profile, n).or_else(|| lookup(Set::Chat, n));
    names.iter().filter_map(|n| find(&n.trim().to_lowercase())).fold(0, |m, (t, ..)| m | bit(t))
}


#[derive(Clone, Debug, Default, serde::Deserialize)]
pub struct Inline {
    pub hash: String,
    pub extension: String,
    #[serde(default)]
    pub nsfw: bool,
}

pub const STATIC: &str = "https://static.f-list.net/images/";
/// Eicon placeholder
const PLACEHOLDER: &str = "<span style=\"font-family:'FCQ Square';font-size:50px;font-weight:400;font-style:normal;text-decoration:none;vertical-align:baseline\">\u{faff}</span>";

/// Room above a `<sup>`: Qt raises superscript without making the line taller, so it ran into the
/// line above. U+FEFF in a larger font makes the line taller (dropped when text is copied).
const SUP_ROOM: &str = "<span style=\"font-size:x-large\">\u{feff}</span>";

pub fn eicon_url(name: &str, animated: bool) -> String {
    format!("{STATIC}eicon/{}.{}", name.to_lowercase().replace(' ', "%20"), if animated { "gif" } else { "png" })
}

pub fn avatar_url(name: &str) -> String {
    format!("{STATIC}avatar/{}.png", name.to_lowercase().replace(' ', "%20"))
}

#[derive(Clone)]
pub struct Context<'a> {
    pub background: u32,
    pub animate: bool,
    pub revealed: &'a [usize],
    pub user_color: &'a dyn Fn(&str) -> Option<String>,
    pub channel_title: &'a dyn Fn(&str) -> Option<String>,
    pub channel_members: &'a dyn Fn(&str) -> Option<usize>,
    pub inlines: &'a dyn Fn(&str) -> Option<Inline>,
    pub hide_inline: &'a dyn Fn(&Inline) -> bool,
    pub disabled: u64,
    pub fancy: bool,
    pub pieces: bool,
}

impl Default for Context<'_> {
    fn default() -> Self {
        Context {
            background: 0x000000,
            animate: true,
            revealed: &[],
            user_color: &|_| None,
            channel_title: &|_| None,
            channel_members: &|_| None,
            inlines: &|_| None,
            hide_inline: &|_| false,
            disabled: 0,
            fancy: false,
            pieces: false,
        }
    }
}

/// `doc` counts UTF-16 units of the rendered text (Qt's positions, an image is one), `src` is a
/// byte range of the input. Atomic pieces (links, images, spoiler placeholders) stand for their
/// whole source.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub doc: std::ops::Range<usize>,
    pub src: std::ops::Range<usize>,
    pub atomic: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Rendered {
    pub html: String,
    /// Per `<img>` in document order: the image drawn over it (shared decoded eicons and icons).
    pub overlays: Vec<String>,
    pub pieces: Vec<Piece>,
    pub long_word: bool,
}

#[derive(Debug, PartialEq)]
pub enum Block {
    Text(Rendered),
    Collapse { n: usize, title: Vec<String>, indent: usize, align: String, body: Vec<Block> },
    Image { src: String, align: String, indent: usize, nsfw: bool, hidden: bool },
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\r' => {}
            // Placeholders are paired with overlays by order (BBText): a typed one would take an
            // eicon's place.
            '\u{faff}' | '\u{fffc}' => out.push('\u{fffd}'),
            _ => out.push(c),
        }
    }
    out
}

pub fn clip(mut text: String) -> String {
    if let Some((end, _)) = text.char_indices().nth(WORD_MAX) {
        text.truncate(end);
        text.push('…');
    }
    text
}

fn units(text: &str) -> usize {
    text.chars().filter(|&c| c != '\r').map(char::len_utf16).sum()
}

struct Renderer<'a> {
    cx: &'a Context<'a>,
    set: Set,
    out: Rendered,
    spoilers: usize,
    collapses: usize,
    pos: usize,
    blanks: usize,
    after_image: bool,
    word: usize,
    work: usize,
    extras: usize,
    atom: Option<Span>,
    wraps: Vec<(Tag, String)>,
    open: Vec<Tag>,
}

const WRAPPERS: [Tag; 14] = [B, I, U, S, Sup, Sub, Small, Big, Color, Left, Right, Center, Justify, Indent];

fn has_block(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| matches!(n, Node::Leaf(Img, ..)) || matches!(n, Node::Tag(tag, _, kids, ..) if *tag == Collapse || has_block(kids)))
}

impl Renderer<'_> {
    fn piece(&mut self, p: Piece) {
        if self.cx.pieces {
            self.out.pieces.push(p);
        }
    }

    /// Extra character added for strikethrough line height on raised text
    fn extra(&mut self, html: &str) {
        if self.extras < RUN_MAX {
            self.extras += 1;
            self.out.html.push_str(html);
            self.pos += 1;
        }
    }

    fn visible(&mut self, text: &str, src: Span) {
        // Qt makes an empty line as tall as the character before it.
        if std::mem::take(&mut self.after_image) && text.starts_with('\n') {
            self.out.html.push('\u{feff}');
            self.pos += 1;
        }
        // Qt hangs on a very long run of blanks.
        let fits = |c: &char| {
            self.blanks = if c.is_whitespace() && *c != '\n' { self.blanks + 1 } else { 0 };
            let joins = matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}');
            self.word = if c.is_whitespace() && !joins { 0 } else { self.word + 1 };
            self.work += self.word;
            self.out.long_word |= self.word > RUN_MAX && self.work > WORD_MAX * WORD_MAX / 2;
            self.blanks <= RUN_MAX
        };
        let text = &text.chars().filter(fits).collect::<String>();
        if self.struck_script() {
            let struck: String = text.chars().flat_map(|c| [Some(c), (!c.is_control()).then_some('\u{336}')]).flatten().collect();
            let n = units(&struck);
            if n > 0 {
                self.piece(Piece { doc: self.pos..self.pos + n, src: self.atom.unwrap_or(src).start..self.atom.unwrap_or(src).end, atomic: true });
                self.pos += n;
            }
            return self.out.html.push_str(&escape(&struck));
        }
        let n = units(text);
        if n > 0 {
            let (src, atomic) = self.atom.map_or((src, false), |a| (a, true));
            self.piece(Piece { doc: self.pos..self.pos + n, src: src.start..src.end, atomic });
            self.pos += n;
        }
        self.out.html.push_str(&escape(text));
    }

    fn inside(&self, tag: Tag) -> bool {
        self.open.contains(&tag) || self.wraps.iter().any(|(t, _)| *t == tag)
    }

    fn raised(&self) -> bool {
        self.inside(Sup) || (self.set == Set::Chat && self.inside(Sub))
    }

    /// Struck raised/lowered text: Qt Quick draws a line's strikeouts and underlines at one height
    /// (that of the text the next line starts with, or the last line's end), so the stroke is
    /// U+0336 characters and the strikeout is off.
    fn struck_script(&self) -> bool {
        self.inside(S) && self.raised()
    }

    fn atomic(&mut self, span: Span, f: impl FnOnce(&mut Self)) {
        let outer = self.atom;
        self.atom = outer.or(Some(span));
        f(self);
        self.atom = outer;
    }

    fn img(&mut self, overlay: String, at: Span) {
        self.out.html.push_str(PLACEHOLDER);
        self.after_image = true;
        let at = self.atom.unwrap_or(at);
        self.piece(Piece { doc: self.pos..self.pos + 1, src: at.start..at.end, atomic: true });
        self.pos += 1;
        self.out.overlays.push(overlay);
    }

    fn link(&mut self, href: &str, text: &str, style: &str, src: Span) {
        let style = if style.is_empty() { String::new() } else { format!(" style=\"{style}\"") };
        self.out.html.push_str(&format!("<a href=\"{}\"{style}>", escape(href)));
        self.visible(text, src);
        self.out.html.push_str("</a>");
    }

    fn shown(&mut self, text: &str, src: Span) {
        if !self.raised() {
            return self.shown_part(text, src);
        }
        let mut start = 0;
        for (i, c) in text.char_indices().filter(|(_, c)| matches!(c, ' ' | '\n')) {
            let end = if c == ' ' { i + 1 } else { i };
            self.shown_part(&text[start..end], Span { start: src.start + start, end: src.start + end });
            start = end;
            // Normal text where a line may start or a paragraph end (see struck_script).
            self.extra("<span style=\"vertical-align:baseline\">\u{feff}</span>");
        }
        self.shown_part(&text[start..], Span { start: src.start + start, end: src.end });
    }

    fn shown_part(&mut self, text: &str, src: Span) {
        if self.cx.fancy { self.visible(&fancy::plain(text), src) } else { self.visible(text, src) }
    }

    fn text(&mut self, text: &str, at: usize, linkify: bool) {
        let span = |a: usize, b: usize| Span { start: at + a, end: at + b };
        if !linkify {
            return self.shown(text, span(0, text.len()));
        }
        let mut last = 0;
        for m in FIND_URL_RE.captures_iter(text) {
            if m.get(1).is_some() {
                continue;
            }
            let url = m.get(2).unwrap();
            self.shown(&text[last..url.start()], span(last, url.start()));
            let whole = span(url.start(), url.end());
            self.atomic(whole, |r| r.url(url.as_str(), url.as_str(), whole));
            last = url.end();
        }
        self.shown(&text[last..], span(last, text.len()));
    }

    fn url(&mut self, url: &str, text: &str, src: Span) {
        // A character page link acts as [user]. The address follows a '#' (names have none), for
        // the status line.
        let href = character_link(url).map_or_else(|| url.to_string(), |name| format!("user:{name}#{url}"));
        self.link(&href, text, "", src);
        self.out.html.push_str(&format!("<span style=\"color:#{:06x}\">", readable(0x808080, self.cx.background)));
        self.visible(&format!(" [{}]", domain(url)), src);
        self.out.html.push_str("</span>");
    }

    fn nodes(&mut self, nodes: &[Node], linkify: bool) {
        for n in nodes {
            self.node(n, linkify);
        }
    }

    fn wrap(&mut self, open: &str, children: &[Node], close: &str, linkify: bool) {
        self.out.html.push_str(open);
        self.nodes(children, linkify);
        self.out.html.push_str(close);
    }

    fn node(&mut self, node: &Node, linkify: bool) {
        match node {
            Node::Text(t, span) => self.text(t, span.start, linkify),
            Node::Tag(tag, param, children, open, close) => {
                self.tag(*tag, param, children, linkify, Span { start: open.start, end: close.end })
            }
            Node::Leaf(tag, param, content, span) => self.atomic(*span, |r| r.leaf(*tag, param, content, *span)),
        }
    }

    fn wrapper(&self, tag: Tag, param: &str) -> (String, &'static str) {
        match tag {
            B => ("<b>".into(), "</b>"),
            I => ("<i>".into(), "</i>"),
            U => ("<u>".into(), "</u>"),
            S => ("<s>".into(), "</s>"),
            Sup => ("<sup>".into(), "</sup>"),
            Sub if self.set == Set::Chat => ("<sub>".into(), "</sub>"),
            Sub | Small => ("<small>".into(), "</small>"),
            Big => ("<big>".into(), "</big>"),
            Color => {
                let color = COLORS.iter().find(|(n, _)| *n == param).map_or(0, |(_, c)| *c);
                (format!("<span style=\"color:#{:06x}\">", readable(color, self.cx.background)), "</span>")
            }
            Indent => ("<div style=\"margin-left:40px\">".into(), "</div>"),
            Quote => ("<blockquote>".into(), "</blockquote>"),
            Heading => ("<h2>".into(), "</h2>"),
            _ => (format!("<div align=\"{}\">", format!("{tag:?}").to_lowercase()), "</div>"),
        }
    }

    fn tag(&mut self, tag: Tag, param: &str, children: &[Node], linkify: bool, whole: Span) {
        if tag == Sup {
            self.extra(SUP_ROOM);
        }
        if WRAPPERS.contains(&tag) {
            let (mut open, mut close) = self.wrapper(tag, param);
            self.open.push(tag);
            let raised = tag == Sup || (tag == Sub && self.set == Set::Chat);
            if self.struck_script() && (tag == S || raised) {
                (open, close) = if tag == S { (String::new(), "") } else { (open + "<span style=\"text-decoration:none\">", if tag == Sup { "</span></sup>" } else { "</span></sub>" }) };
            }
            self.wrap(&open, children, close, linkify);
            if raised {
                // Normal text after it, so a line ending here doesn't take the earlier strikeouts
                // and underlines to its height (see struck_script).
                self.extra("\u{feff}");
            }
            self.open.pop();
            return;
        }
        match tag {
            Noparse => self.nodes(children, false),
            Spoiler => {
                let n = self.spoilers;
                self.spoilers += 1;
                if self.cx.revealed.contains(&n) {
                    self.nodes(children, linkify);
                } else {
                    self.atomic(whole, |r| r.link(&format!("spoiler:{n}"), "[click to show spoiler]", "", whole));
                }
            }
            Hr => self.out.html.push_str("<hr>"),
            Quote => self.wrap("<blockquote><b>Quote:</b><br>", children, "</blockquote>", linkify),
            Heading => self.wrap("<h2>", children, "</h2>", linkify),
            _ => self.nodes(children, linkify),
        }
    }

    fn document(&mut self, nodes: &[Node]) -> Rendered {
        let outer = std::mem::take(&mut self.out);
        (self.pos, self.word, self.extras) = (0, 0, 0);
        let wraps: Vec<_> = self.wraps.iter().map(|(tag, param)| self.wrapper(*tag, param)).collect();
        self.out.html.push_str("<span style=\"white-space:pre-wrap\">");
        wraps.iter().for_each(|(open, _)| self.out.html.push_str(open));
        self.nodes(nodes, true);
        wraps.iter().rev().for_each(|(_, close)| self.out.html.push_str(close));
        self.out.html.push_str("</span>");
        std::mem::replace(&mut self.out, outer)
    }

    fn blocks(&mut self, nodes: &[Node]) -> Vec<Block> {
        let mut out = Vec::new();
        let mut text: Vec<Node> = Vec::new();
        let mut after_box = true;
        for node in nodes {
            match node {
                Node::Tag(Collapse, title, kids, ..) => {
                    self.text_block(&mut text, &mut out);
                    let n = self.collapses;
                    self.collapses += 1;
                    let title = clip(title.clone()).split("[hr]").map(|t| if self.cx.fancy { fancy::plain(t).into_owned() } else { t.to_string() }).collect();
                    let indent = self.indent();
                    let align = self.wraps.iter().rev().find(|(tag, _)| matches!(tag, Left | Right | Center | Justify));
                    let align = align.map_or(String::new(), |(tag, _)| format!("{tag:?}").to_lowercase());
                    let outer = self.wraps.clone();
                    self.wraps.retain(|(tag, _)| !matches!(tag, Indent | Quote));
                    let body = self.blocks(kids);
                    self.wraps = outer;
                    out.push(Block::Collapse { n, title, indent, align, body });
                    after_box = true;
                    continue;
                }
                Node::Leaf(Img, param, ..) => {
                    self.text_block(&mut text, &mut out);
                    let valid = |i: &Inline| i.hash.len() >= 4 && i.hash.bytes().all(|b| b.is_ascii_alphanumeric()) && i.extension.bytes().all(|b| b.is_ascii_alphanumeric());
                    if let Some(inline) = (self.cx.inlines)(param).filter(valid) {
                        let (h, ext) = (&inline.hash, &inline.extension);
                        let src = format!("{STATIC}charinline/{}/{}/{h}.{ext}", &h[..2], &h[2..4]);
                        let align = self.wraps.iter().rev().find(|(tag, _)| matches!(tag, Left | Right | Center));
                        let align = align.map_or(String::new(), |(tag, _)| format!("{tag:?}").to_lowercase());
                        out.push(Block::Image { src, align, indent: self.indent(), nsfw: inline.nsfw, hidden: (self.cx.hide_inline)(&inline) });
                    }
                    after_box = true;
                    continue;
                }
                Node::Tag(tag, param, kids, open, _) if has_block(kids) => {
                    self.text_block(&mut text, &mut out);
                    self.wraps.push((*tag, param.clone()));
                    let header = [Node::Tag(B, String::new(), vec![Node::Text("Quote:".into(), *open)], *open, *open), Node::Text("\n".into(), *open)];
                    let kids: Vec<Node> = if *tag == Quote { header.into_iter().chain(kids.iter().cloned()).collect() } else { kids.clone() };
                    let inner = self.blocks(&kids);
                    out.extend(inner);
                    self.wraps.pop();
                    after_box = true;
                    continue;
                }
                Node::Text(t, span) if after_box && t.starts_with('\n') => text.push(Node::Text(t[1..].to_string(), Span { start: span.start + 1, end: span.end })),
                _ => text.push(node.clone()),
            }
            after_box = false;
        }
        self.text_block(&mut text, &mut out);
        out
    }

    fn indent(&self) -> usize {
        40 * self.wraps.iter().filter(|(tag, _)| matches!(tag, Indent | Quote)).count()
    }

    fn text_block(&mut self, text: &mut Vec<Node>, out: &mut Vec<Block>) {
        if let Some(Node::Text(t, span)) = text.last_mut() && t.ends_with('\n') {
            t.pop();
            span.end -= 1;
        }
        if text.iter().any(|n| !matches!(n, Node::Text(t, _) if t.trim().is_empty())) {
            out.push(Block::Text(self.document(text)));
        }
        text.clear();
    }

    fn leaf(&mut self, tag: Tag, param: &str, content: &str, span: Span) {
        match tag {
            Url => {
                if let Some((url, text)) = analyze_url(param, content) {
                    self.url(&url, &text, span);
                }
            }
            User => {
                let color = (self.cx.user_color)(content).map_or(String::new(), |c| format!("color:{c};"));
                let bold = if self.set == Set::Chat { "font-weight:bold;" } else { "" };
                self.link(&format!("user:{content}"), content, &format!("{color}{bold}text-decoration:none"), span);
            }
            Icon | Eicon => {
                let (href, image) = if tag == Icon { ("user", avatar_url(content)) } else { ("eicon", eicon_url(content, self.cx.animate)) };
                self.out.html.push_str(&format!("<a href=\"{href}:{}\" style=\"text-decoration:none\">", escape(content)));
                self.img(image, span);
                self.out.html.push_str("</a>");
            }
            Session | Channel => {
                let title = (self.cx.channel_title)(content).unwrap_or_else(|| if param.is_empty() { content.to_string() } else { param.to_string() });
                let members = (self.cx.channel_members)(content).map_or(String::new(), |n| format!(" ({n})"));
                self.link(&format!("channel:{content}"), &format!("#{title}{members}"), "", span);
            }
            _ => {}
        }
    }
}

fn render(nodes: &[Node], set: Set, cx: &Context) -> Rendered {
    Renderer { cx, set, out: Rendered::default(), spoilers: 0, collapses: 0, pos: 0, blanks: 0, after_image: false, word: 0, work: 0, extras: 0, atom: None, wraps: Vec::new(), open: Vec::new() }.document(nodes)
}

pub fn blocks(nodes: &[Node], cx: &Context) -> Vec<Block> {
    Renderer { cx, set: Set::Profile, out: Rendered::default(), spoilers: 0, collapses: 0, pos: 0, blanks: 0, after_image: false, word: 0, work: 0, extras: 0, atom: None, wraps: Vec::new(), open: Vec::new() }.blocks(nodes)
}

pub fn chat(text: &str, cx: &Context) -> Rendered {
    render(&parse(text, Set::Chat, &|_| false, cx.disabled), Set::Chat, cx)
}

pub fn plain(text: &str) -> String {
    fn walk(nodes: &[Node], out: &mut String) {
        for n in nodes {
            match n {
                Node::Text(t, _) => out.push_str(t),
                Node::Tag(Spoiler, ..) => out.push_str("(spoiler)"),
                Node::Tag(_, _, children, ..) => walk(children, out),
                Node::Leaf(Url, param, content, _) => out.push_str(&analyze_url(param, content).map_or_else(|| content.clone(), |(_, text)| text)),
                Node::Leaf(Eicon, _, name, _) => *out += &format!(":{name}:"),
                Node::Leaf(Session | Channel, param, content, _) => *out += &format!("#{}", if param.is_empty() { content } else { param }),
                Node::Leaf(Img, ..) => {}
                Node::Leaf(_, _, content, _) => out.push_str(content),
            }
        }
    }
    let mut out = String::new();
    walk(&parse(text, Set::Chat, &|_| false, 0), &mut out);
    out
}

/// Tags open at the selection's start are reopened, those open at its end closed. Links, images and
/// spoiler placeholders are copied whole.
pub fn chat_source(text: &str, cx: &Context, from: usize, to: usize) -> String {
    let nodes = parse(text, Set::Chat, &|_| false, cx.disabled);
    source(text, &nodes, &render(&nodes, Set::Chat, &Context { pieces: true, ..cx.clone() }).pieces, cx.fancy, from, to)
}

pub fn source(input: &str, nodes: &[Node], pieces: &[Piece], fancy: bool, from: usize, to: usize) -> String {
    let byte_at = |p: &Piece, unit: usize| {
        let mut n = p.doc.start;
        for (i, c) in input[p.src.clone()].char_indices() {
            if n >= unit {
                return p.src.start + i;
            }
            if c != '\r' {
                n += if fancy { fancy::plain(c.encode_utf8(&mut [0; 4])).encode_utf16().count() } else { c.len_utf16() };
            }
        }
        p.src.end
    };
    let (Some(first), Some(last)) = (pieces.iter().find(|p| p.doc.end > from), pieces.iter().rev().find(|p| p.doc.start < to)) else {
        return String::new();
    };
    let start = if first.atomic || from <= first.doc.start { first.src.start } else { byte_at(first, from) };
    let end = if last.atomic || to >= last.doc.end { last.src.end } else { byte_at(last, to) };
    if start >= end {
        return String::new();
    }
    let (mut reopen, mut close) = (String::new(), Vec::new());
    around(input, nodes, start, end, &mut reopen, &mut close);
    close.reverse();
    reopen + &input[start..end] + &close.concat()
}

fn around(input: &str, nodes: &[Node], start: usize, end: usize, reopen: &mut String, close: &mut Vec<String>) {
    for n in nodes {
        let Node::Tag(_, _, children, open, shut) = n else { continue };
        if shut.end <= start || open.start >= end {
            continue;
        }
        if open.end <= start {
            reopen.push_str(&input[open.start..open.end]);
        }
        if shut.start >= end && shut.start < shut.end {
            close.push(input[shut.start..shut.end].to_string());
        }
        around(input, children, start, end, reopen, close);
    }
}


#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub big: bool,
    pub color: String,
    pub link: String,
    pub spoiler: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Run {
    pub at: std::ops::Range<usize>,
    pub style: Style,
}

/// Its tags (`markup`) hide while the cursor is away from it; an eicon or icon shows `image`
/// instead. UTF-16 units.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Element {
    pub whole: std::ops::Range<usize>,
    pub markup: Vec<std::ops::Range<usize>>,
    pub image: String,
    pub spoiler: bool,
    /// 1 a superscript, -1 a subscript (a superscript's line may need room).
    pub script: i8,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Marks {
    pub runs: Vec<Run>,
    pub elements: Vec<Element>,
}

fn utf16_offsets(s: &str) -> Vec<usize> {
    let mut out = vec![0; s.len() + 1];
    let mut n = 0;
    for (i, c) in s.char_indices() {
        out[i] = n;
        n += c.len_utf16();
    }
    out[s.len()] = n;
    out
}

struct Marker<'a> {
    s: &'a str,
    cx: &'a Context<'a>,
    u: &'a [usize],
    out: Marks,
    command: usize,
}

impl Marker<'_> {
    fn r(&self, a: usize, b: usize) -> std::ops::Range<usize> {
        self.u[a]..self.u[b]
    }

    fn run(&mut self, a: usize, b: usize, style: &Style) {
        let plain = self.command.min(b);
        if a < plain {
            self.run_of(a, plain, &Style { italic: false, ..style.clone() });
        }
        self.run_of(a.max(plain), b, style);
    }

    fn run_of(&mut self, a: usize, b: usize, style: &Style) {
        if a < b && *style != Style::default() {
            self.out.runs.push(Run { at: self.r(a, b), style: style.clone() });
        }
    }

    fn element(&mut self, whole: Span, markup: &[(usize, usize)]) {
        let markup = markup.iter().filter(|(a, b)| a < b).map(|&(a, b)| self.r(a, b)).collect();
        self.out.elements.push(Element { whole: self.r(whole.start, whole.end), markup, image: String::new(), spoiler: false, script: 0 });
    }

    fn param_shown(&mut self, whole: Span, open_end: usize, param: &str, style: &Style) {
        let eq = whole.start + self.s[whole.start..open_end].find('=').map_or(0, |i| i + 1);
        let p = eq + self.s[eq..open_end].find(param).unwrap_or(0);
        self.element(whole, &[(whole.start, p), (p + param.len(), whole.end)]);
        self.run(p, p + param.len(), style);
    }

    fn text(&mut self, text: &str, at: usize, style: &Style, linkify: bool) {
        let mut last = 0;
        if linkify {
            for m in FIND_URL_RE.captures_iter(text) {
                if m.get(1).is_some() {
                    continue;
                }
                let url = m.get(2).unwrap();
                self.run(at + last, at + url.start(), style);
                self.run(at + url.start(), at + url.end(), &Style { link: url.as_str().into(), underline: true, ..style.clone() });
                last = url.end();
            }
        }
        self.run(at + last, at + text.len(), style);
    }

    fn nodes(&mut self, nodes: &[Node], style: &Style, linkify: bool) {
        for n in nodes {
            match n {
                Node::Text(t, at) => self.text(t, at.start, style, linkify),
                Node::Tag(tag, param, children, open, close) => {
                    if shows_something(children) {
                        self.element(Span { start: open.start, end: close.end }, &[(open.start, open.end), (close.start, close.end)]);
                        self.out.elements.last_mut().unwrap().script = match tag { Sup => 1, Sub => -1, _ => 0 };
                    }
                    let mut inner = style.clone();
                    match tag {
                        B => inner.bold = true,
                        I => inner.italic = self.command == 0,
                        U => inner.underline = true,
                        S => inner.strike = true,
                        Big => inner.big = true,
                        Color => {
                            let color = COLORS.iter().find(|(n, _)| n == param).map_or(0, |(_, c)| *c);
                            inner.color = format!("#{:06x}", readable(color, self.cx.background));
                        }
                        Spoiler => inner.spoiler = true,
                        _ => {}
                    }
                    self.nodes(children, &inner, linkify && *tag != Noparse);
                }
                Node::Leaf(tag, param, content, whole) => self.leaf(*tag, param, content, *whole, style),
            }
        }
    }

    fn leaf(&mut self, tag: Tag, param: &str, content: &str, whole: Span, style: &Style) {
        let open_end = whole.start + self.s[whole.start..whole.end].find(']').map_or(0, |i| i + 1);
        let close_start = whole.start + self.s[whole.start..whole.end].rfind('[').unwrap_or(0);
        let (a, b) = (open_end, close_start);
        match tag {
            Icon | Eicon => {
                let image = if tag == Icon { avatar_url(content) } else { eicon_url(content, self.cx.animate) };
                self.element(whole, &[(whole.start, whole.end)]);
                let e = self.out.elements.last_mut().unwrap();
                (e.image, e.spoiler) = (image, style.spoiler);
            }
            Url => {
                let Some((url, _)) = analyze_url(param, content) else { return };
                let link = character_link(&url).map_or_else(|| url.clone(), |name| format!("user:{name}#{url}"));
                let style = Style { link, underline: true, ..style.clone() };
                if content.is_empty() {
                    self.param_shown(whole, a, param, &style);
                } else {
                    self.element(whole, &[(whole.start, a), (b, whole.end)]);
                    self.run(a, b, &style);
                }
            }
            User => {
                let color = (self.cx.user_color)(content).unwrap_or_else(|| style.color.clone());
                self.element(whole, &[(whole.start, a), (b, whole.end)]);
                self.run(a, b, &Style { bold: true, color, link: format!("user:{content}"), ..style.clone() });
            }
            Session | Channel => {
                let style = Style { link: format!("channel:{content}"), underline: true, ..style.clone() };
                if !content.is_empty() {
                    self.element(whole, &[(whole.start, a), (b, whole.end)]);
                    self.run(a, b, &style);
                } else if !param.is_empty() {
                    self.param_shown(whole, a, param, &style);
                }
            }
            _ => {}
        }
    }
}

fn shows_something(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| match n {
        Node::Text(t, _) => !t.is_empty(),
        Node::Tag(_, _, children, ..) => shows_something(children),
        Node::Leaf(..) => true,
    })
}

fn marks(text: &str, nodes: &[Node], u: &[usize], cx: &Context) -> Marks {
    let action = crate::state::starts_with_word(text, "/me");
    let mut m = Marker { s: text, cx, u, out: Marks::default(), command: if action { 3 } else { 0 } };
    m.nodes(nodes, &Style { italic: action, ..Style::default() }, true);
    m.out
}

pub const CHAT_TAGS: [&str; 15] = ["b", "i", "u", "s", "sup", "sub", "color", "url", "spoiler", "user", "icon", "eicon", "noparse", "session", "channel"];

static CHAT_TAG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)\[(/?)({})(?:=[^\]]*)?\]", CHAT_TAGS.join("|"))).unwrap());

fn open_tags(text: &str, u: &[usize]) -> Vec<(String, usize)> {
    let mut stack: Vec<(String, usize)> = Vec::new();
    let mut at = 0;
    while let Some(c) = CHAT_TAG_RE.captures_at(text, at) {
        let whole = c.get(0).unwrap();
        at = whole.end();
        let name = c[2].to_lowercase();
        if !c[1].is_empty() {
            if let Some(i) = stack.iter().rposition(|(n, _)| *n == name) {
                stack.truncate(i);
            }
            continue;
        }
        if name == "noparse" {
            at += text[at..].find("[/noparse]").unwrap_or(0);
        }
        stack.push((name, u[whole.end()]));
    }
    stack
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Analysis {
    pub marks: Marks,
    pub fix: Option<(usize, usize, String, String)>,
    pub open: Vec<(String, usize)>,
}

pub fn analyze(text: &str, typed: Option<(usize, usize)>, cx: &Context) -> Analysis {
    let u = utf16_offsets(text);
    let nodes = parse(text, Set::Chat, &|_| false, cx.disabled);
    let fix = typed.and_then(|(from, to)| break_out(text, &nodes, &u, from, to, cx.disabled)).map(|(at, close, open)| (at.start, at.end, close, open));
    Analysis { marks: marks(text, &nodes, &u, cx), fix, open: open_tags(text, &u) }
}

/// A text tag overlapping UTF-16 range `from..to` (just typed or pasted) that chat would show as
/// typed because its surrounding elements don't take it (`[sub]` and `[sup]` take only
/// b/i/u/s/color). Gives where it is, the closing tags to put before it and the opening tags after
/// it. Nothing inside `[noparse]`.
fn break_out(text: &str, nodes: &[Node], u: &[usize], from: usize, to: usize, disabled: u64) -> Option<(std::ops::Range<usize>, String, String)> {
    let byte = |at: usize| (0..=text.len()).find(|&i| text.is_char_boundary(i) && u[i] >= at).unwrap_or(text.len());
    let (from, to) = (byte(from), byte(to));
    let (leaf, around) = misplaced(nodes, &mut Vec::new(), from, to, disabled)?;
    let first = around.iter().position(|(t, _)| inner(*t) & bit(leaf.0) == 0)?;
    let around = &around[first..];
    let name = |o: &Span| text[o.start + 1..o.end - 1].split('=').next().unwrap_or("").trim().to_string();
    let close = around.iter().rev().map(|(_, o)| format!("[/{}]", name(o))).collect();
    let open = around.iter().map(|(_, o)| text[o.start..o.end].to_string()).collect();
    Some((u[leaf.1.start]..u[leaf.1.end], close, open))
}

fn misplaced(nodes: &[Node], around: &mut Vec<(Tag, Span)>, from: usize, to: usize, disabled: u64) -> Option<((Tag, Span), Vec<(Tag, Span)>)> {
    for n in nodes {
        match n {
            Node::Tag(Noparse, ..) => {}
            Node::Tag(t, _, children, open, _) => {
                around.push((*t, *open));
                let found = misplaced(children, around, from, to, disabled);
                around.pop();
                if found.is_some() {
                    return found;
                }
            }
            Node::Text(t, at) if !around.is_empty() => {
                for n in parse(t, Set::Chat, &|_| false, disabled) {
                    let Node::Leaf(tag, _, _, l) = n else { continue };
                    let l = Span { start: at.start + l.start, end: at.start + l.end };
                    if l.start < to && l.end > from && around.iter().any(|(a, _)| inner(*a) & bit(tag) == 0) {
                        return Some(((tag, l), around.clone()));
                    }
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks(text: &str, cx: &Context) -> Marks {
        analyze(text, None, cx).marks
    }

    fn break_out(text: &str, from: usize, to: usize, disabled: u64) -> Option<(std::ops::Range<usize>, String, String)> {
        super::break_out(text, &parse(text, Set::Chat, &|_| false, disabled), &utf16_offsets(text), from, to, disabled)
    }

    fn p(s: &str) -> Vec<Node> {
        parse(s, Set::Chat, &|_| false, 0)
    }
    fn t(s: &str) -> Node {
        Node::Text(s.into(), Span::default())
    }
    fn tag(tag: Tag, param: &str, children: Vec<Node>) -> Node {
        Node::Tag(tag, param.into(), children, Span::default(), Span::default())
    }
    fn leaf(tag: Tag, param: &str, content: &str) -> Node {
        Node::Leaf(tag, param.into(), content.into(), Span::default())
    }
    fn html(s: &str) -> String {
        let r = chat(s, &Context::default()).html;
        r.strip_prefix("<span style=\"white-space:pre-wrap\">").unwrap().strip_suffix("</span>").unwrap().to_string()
    }

    #[test]
    fn character_links_are_names() {
        for (url, name) in [
            ("https://www.f-list.net/c/Some%20One", "Some One"), ("http://f-list.net/c/some+one/", "some one"),
            ("https://WWW.F-List.net/c/Bo", "Bo"), ("https://www.f-list.net/character.php?c=Some%20One", "Some One"),
            ("https://f-list.net/character.php?x=1&c=Bo+B", "Bo B"), ("https://www.f-list.net/c/Bo/?a=1", "Bo"),
        ] {
            assert_eq!(character_link(url).as_deref(), Some(name), "{url}");
        }
        for url in ["https://www.f-list.net/", "https://wiki.f-list.net/c/Bo", "https://www.f-list.net/c/Bo%3Cx", "https://x.com/c/Bo"] {
            assert_eq!(character_link(url), None, "{url}");
        }
        assert!(html("[url]https://www.f-list.net/c/Bo%20B[/url]").starts_with("<a href=\"user:Bo B#https://www.f-list.net/c/Bo%20B\">https://www.f-list.net/c/Bo%20B</a>"));
    }

    #[test]
    fn typed_object_characters_dont_pair_with_eicons() {
        let r = chat("\u{fffc}\u{faff}[eicon]heart[/eicon]", &Context::default());
        assert_eq!((r.html.matches(['\u{fffc}', '\u{faff}']).count(), r.overlays.len()), (1, 1), "{}", r.html);
    }

    #[test]
    fn empty_lines_after_eicons_stay_low() {
        let text = "[b][eicon]a[/eicon][/b]\n\nx [eicon]b[/eicon] y\n";
        let nodes = parse(text, Set::Chat, &|_| false, 0);
        let r = render(&nodes, Set::Chat, &Context { pieces: true, ..Context::default() });
        assert!(r.html.contains("</b>\u{feff}\n\nx ") && r.html.matches('\u{feff}').count() == 1, "{}", r.html);
        assert_eq!(source(text, &nodes, &r.pieces, false, 4, 7), "x [eicon]b[/eicon]");
    }

    #[test]
    fn basic_and_unknown_tags() {
        assert_eq!(p("[b]bold[/b] x"), vec![tag(B, "", vec![t("bold")]), t(" x")]);
        assert_eq!(p("[B]x[/b]"), vec![tag(B, "", vec![t("x")])]);
        assert_eq!(p("[foo]x[/foo]"), vec![t("[foo]x[/foo]")]);
        assert_eq!(p("[]x[ ]"), vec![t("[]x[ ]")]);
        assert_eq!(p("[center]x[/center]"), vec![t("[center]x[/center]")]);
    }

    #[test]
    fn unclosed_and_stray_tags() {
        assert_eq!(p("[b]x"), vec![tag(B, "", vec![t("x")])]);
        assert_eq!(p("[/b]x"), vec![t("[/b]x")]);
        assert_eq!(p("[b][i]x[/b][/i]"), vec![tag(B, "", vec![tag(I, "", vec![t("x[/b]")])])]);
        assert_eq!(p("[url]http://x.com"), vec![t("[url]http://x.com")]);
        assert_eq!(p("a [eicon]x"), vec![t("a [eicon]x")]);
        assert_eq!(p("[url][b]x"), vec![t("[url][b]x")]);
        assert_eq!(p("[b]x [icon]Bob"), vec![tag(B, "", vec![t("x [icon]Bob")])]);
        assert_eq!(p("[url=http://x.com]site"), vec![leaf(Url, "http://x.com", "[url=http://x.com]"), t("ite")]);
        assert_eq!(p("[session=Room]adh-123"), vec![leaf(Session, "Room", "[session=Room]"), t("dh-123")]);
        assert_eq!(p("[url=http://x.com]äb"), vec![leaf(Url, "http://x.com", "[url=http://x.com]"), t("b")]);
        assert_eq!(p("[collapse=t][b]x[/b]"), vec![t("[collapse=t]"), tag(B, "", vec![t("x")])]);
        assert_eq!(p("[color=red]hello[/color] :]"), vec![tag(Color, "red", vec![t("hello")]), t(" :]")]);
        assert_eq!(p("[color=magenta]x"), vec![t("[color=magenta]x")]);
    }

    #[test]
    fn noparse_and_allowed_children() {
        assert_eq!(p("[noparse][b]x[/b][/noparse]"), vec![tag(Noparse, "", vec![t("[b]x[/b]")])]);
        assert_eq!(p("[noparse][/b][/noparse]"), vec![tag(Noparse, "", vec![t("[/b]")])]);
        assert_eq!(p("[sub][sup]x[/sup][/sub]"), vec![tag(Sub, "", vec![t("[sup]x[/sup]")])]);
        assert_eq!(p("[sup][b]x[/b][/sup]"), vec![tag(Sup, "", vec![tag(B, "", vec![t("x")])])]);
        assert_eq!(p("[sup][url]x[/sup]y"), vec![tag(Sup, "", vec![t("[url]x")]), t("y")]);
    }

    #[test]
    fn colors_and_leaves() {
        assert_eq!(p("[color=red]x[/color]"), vec![tag(Color, "red", vec![t("x")])]);
        assert_eq!(p("[color=magenta]x[/color]"), vec![t("[color=magenta]x[/color]")]);
        assert_eq!(p("[color=magenta][b]x[/b][/color]"), vec![t("[color=magenta]"), tag(B, "", vec![t("x")]), t("[/color]")]);
        assert_eq!(p("[eicon]Cat Face[/eicon]"), vec![leaf(Eicon, "", "Cat Face")]);
        assert_eq!(p("[eicon]a/b[/eicon]"), vec![t("[eicon]a/b[/eicon]")]);
        assert_eq!(p("[url=https://a.com]site[/url]"), vec![leaf(Url, "https://a.com", "site")]);
        assert_eq!(p("[url=javascript:x]site[/url]"), vec![t("[url=javascript:x]site[/url]")]);
        assert_eq!(p("[url=https://a.com][b]x[/b][/url]"), vec![leaf(Url, "https://a.com", "[b]x[/b]")]);
        assert_eq!(p("[session=Room]adh-123[/session]"), vec![leaf(Session, "Room", "adh-123")]);
    }

    #[test]
    fn profile_tags() {
        let pr = |s| parse(s, Set::Profile, &|id| id == "7", 0);
        assert_eq!(pr("a[hr]b"), vec![t("a"), tag(Hr, "", vec![]), t("b")]);
        assert_eq!(pr("[collapse=A[hr]B]body[/collapse]"), vec![tag(Collapse, "A[hr]B", vec![t("body")])]);
        assert_eq!(pr("[img=7]pic[/img][img=8]x[/img]"), vec![leaf(Img, "7", "pic"), t("[img=8]x[/img]")]);
        assert_eq!(pr("[heading][center]x[/center][/heading]"), vec![tag(Heading, "", vec![tag(Center, "", vec![t("x")])])]);
        assert_eq!(pr("[heading][quote]x[/quote][/heading]"), vec![tag(Heading, "", vec![t("[quote]x[/quote]")])]);
    }

    #[test]
    fn deep_nesting_and_unicode() {
        let deep = "[b]".repeat(500) + "x";
        assert!(!p(&deep).is_empty());
        let hostile = "[b][sup]".repeat(40_000) + "x" + &"[/sup][/b]".repeat(40_000);
        let r = render(&parse(&hostile, Set::Profile, &|_| false, 0), Set::Profile, &Context::default());
        assert!(r.html.contains('x'));
        assert_eq!(p("[b]ä😀[/b]=]"), vec![tag(B, "", vec![t("ä😀")]), t("=]")]);
        assert_eq!(p("😀[eicon]o[/eicon]"), vec![t("😀"), leaf(Eicon, "", "o")]);
        assert_eq!(p("[eicon]ö[/eicon]"), vec![t("[eicon]ö[/eicon]")]);
    }

    #[test]
    fn unclosed_text_tags_are_bounded() {
        for piece in ["[icon]a", "[url=http://x.co]a[/b]", "[user]]"] {
            let text = piece.repeat(50_000 / piece.len());
            let at = std::time::Instant::now();
            let nodes = p(&text);
            assert!(at.elapsed() < std::time::Duration::from_secs(2), "{piece}: {:?}", at.elapsed());
            if piece == "[icon]a" {
                assert_eq!(nodes, vec![t(&text)]);
            }
        }
        let swallowed = "[url]a [icon]b ".repeat(8) + "[icon]x[/icon]";
        assert_eq!(p(&swallowed), vec![t(&swallowed)]);
    }

    #[test]
    fn own_themes_read() {
        for (name, file) in [("dark", include_str!("../../app/colors/dark.colors")), ("light", include_str!("../../app/colors/light.colors")), ("blue", include_str!("../../app/colors/blue.colors"))] {
            for group in file.split("\n[").filter(|g| g.contains("BackgroundNormal=")) {
                let rgb = |v: &str| v.split(',').fold(0u32, |a, c| a << 8 | c.trim().parse::<u32>().unwrap());
                let values: Vec<(&str, u32)> = group.lines().filter_map(|l| l.split_once('=')).filter(|(_, v)| v.split(',').count() == 3).map(|(k, v)| (k, rgb(v))).collect();
                let backgrounds: Vec<u32> = values.iter().filter(|(k, _)| k.starts_with("Background")).map(|&(_, c)| c).collect();
                for &(key, color) in values.iter().filter(|(k, _)| k.starts_with("Foreground")) {
                    for &b in &backgrounds {
                        assert!(contrast(color, b) >= 3.0, "{name} [{} {key}: {:.2}", group.lines().next().unwrap(), contrast(color, b));
                    }
                }
            }
        }
    }

    #[test]
    fn renders_escaped_rich_text() {
        assert_eq!(html("<img src=x> & [b]\"hi\"[/b]"), "&lt;img src=x&gt; &amp; <b>&quot;hi&quot;</b>");
        assert_eq!(html("see http://x.com/a now"), "see <a href=\"http://x.com/a\">http://x.com/a</a><span style=\"color:#808080\"> [x.com]</span> now");
        assert_eq!(html("[noparse]http://x.com[/noparse]"), "http://x.com");
        let orange = Context { background: 0xe08020, ..Context::default() };
        assert!(!chat("http://x.com", &orange).html.contains("#808080"));
        assert_eq!(html("[b]http://x.com[/b]"), "<b><a href=\"http://x.com\">http://x.com</a><span style=\"color:#808080\"> [x.com]</span></b>");
        assert_eq!(html("[url=https://a.com/\"x]t[/url]"), "[url=https://a.com/&quot;x]t[/url]");
        assert_eq!(html("[url=https://a.com/'x]t[/url]"), "<a href=\"https://a.com/&#39;x\">t</a><span style=\"color:#808080\"> [a.com]</span>");
        assert_eq!(html("[spoiler]boo[/spoiler]"), "<a href=\"spoiler:0\">[click to show spoiler]</a>");
        let shown = chat("[spoiler]boo[/spoiler]", &Context { revealed: &[0], ..Context::default() });
        assert!(shown.html.contains("boo"));
    }

    #[test]
    fn notifications_get_the_visible_text() {
        assert_eq!(
            plain("[b]hi[/b] [color=red]there[/color] [url=https://x.org/a]site[/url] [url]https://x.org/b[/url] [eicon]wave[/eicon] [user]Bestie[/user] [spoiler]secret[/spoiler] [noparse][b][/noparse] [session=Room]ADH-1[/session] [x]"),
            "hi there site https://x.org/b :wave: Bestie (spoiler) [b] #Room [x]"
        );
    }

    #[test]
    fn user_names_bold_in_chat_plain_in_profiles() {
        let cx = Context { user_color: &|_| Some("#6699FF".into()), ..Context::default() };
        assert!(chat("[user]Bo[/user]", &cx).html.contains("<a href=\"user:Bo\" style=\"color:#6699FF;font-weight:bold;text-decoration:none\">Bo</a>"));
        let profile = render(&parse("[user]Bo[/user]", Set::Profile, &|_| false, 0), Set::Profile, &cx).html;
        assert!(profile.contains("<a href=\"user:Bo\" style=\"color:#6699FF;text-decoration:none\">Bo</a>"));
    }

    #[test]
    fn channel_links_show_known_member_counts() {
        let cx = Context { channel_members: &|id| (id == "Frontpage").then_some(42), ..Context::default() };
        assert!(chat("[channel]Frontpage[/channel]", &cx).html.contains(">#Frontpage (42)</a>"));
        assert!(chat("[channel]Other[/channel]", &cx).html.contains(">#Other</a>"));
    }

    #[test]
    fn eicons_and_icons_are_overlays() {
        let r = chat("a [eicon]Wave[/eicon] [icon]Bo B[/icon]", &Context::default());
        assert_eq!(r.overlays, ["https://static.f-list.net/images/eicon/wave.gif", "https://static.f-list.net/images/avatar/bo%20b.png"]);
        assert!(r.html.contains(PLACEHOLDER) && !r.html.contains("avatar/") && r.html.contains("href=\"user:Bo B\""));
        let r = chat("[eicon]Wave[/eicon]", &Context { animate: false, ..Context::default() });
        assert_eq!(r.overlays, ["https://static.f-list.net/images/eicon/wave.png"]);
    }

    #[test]
    fn disallowed_tags_are_text() {
        let off = tag_mask(&["Eicon".into(), " color".into(), "nope".into()]);
        assert_eq!(parse("[eicon]x[/eicon][b]y[/b]", Set::Chat, &|_| false, off), vec![t("[eicon]x[/eicon]"), tag(B, "", vec![t("y")])]);
        assert_eq!(off.count_ones(), 2);
    }

    #[test]
    fn spans_point_into_the_input() {
        let input = "a [b]bo[i]ld[/i][/b] [eicon]x[/eicon]";
        let nodes = p(input);
        let Node::Tag(_, _, kids, open, close) = &nodes[1] else { panic!() };
        assert_eq!((&input[open.start..open.end], &input[close.start..close.end]), ("[b]", "[/b]"));
        let Node::Text(t, at) = &kids[0] else { panic!() };
        assert_eq!(&input[at.start..at.end], t.as_str());
        let Node::Leaf(_, _, _, whole) = &nodes[3] else { panic!() };
        assert_eq!(&input[whole.start..whole.end], "[eicon]x[/eicon]");
    }

    #[test]
    fn fancy_letters_show_plain_but_copy_as_typed() {
        let cx = Context { fancy: true, ..Context::default() };
        let input = "𝐇𝐢 [icon]𝐍𝐚𝐦𝐞[/icon] https://a.b/𝐱 ｗｏｒｌｄ";
        let r = chat(input, &cx);
        assert!(r.html.contains("Hi ") && r.html.contains("https://a.b/𝐱") && r.html.contains("world"), "{}", r.html);
        assert!(chat(input, &Context::default()).html.contains("𝐇𝐢"));
        assert_eq!(chat_source("𝐇𝐢 x", &cx, 1, 2), "𝐢");
        let nodes = parse("[collapse=𝕋𝕚𝕥𝕝𝕖[hr]ｔｗｏ]x[/collapse]", Set::Profile, &|_| false, 0);
        let title = |cx| match blocks(&nodes, cx).remove(0) {
            Block::Collapse { title, .. } => title,
            b => panic!("{b:#?}"),
        };
        assert_eq!((title(&cx), title(&Context::default())), (vec!["Title".into(), "two".into()], vec!["𝕋𝕚𝕥𝕝𝕖".into(), "ｔｗｏ".into()]));
    }

    #[test]
    fn copies_selections_as_source() {
        let src = |input: &str, from, to| chat_source(input, &Context::default(), from, to);
        let input = "a [b]bold[/b] c";
        assert_eq!(src(input, 0, 8), input);
        assert_eq!(src(input, 3, 5), "[b]ol[/b]");
        assert_eq!(src(input, 0, 4), "a [b]bo[/b]");
        assert_eq!(src(input, 4, 8), "[b]ld[/b] c");
        assert_eq!(src(input, 3, 3), "");
        assert_eq!(src("[B][color=red]x[/color][/B]", 0, 1), "[B][color=red]x[/color][/B]");
        let input = "hi [eicon]Cat Wave[/eicon]! see http://x.com/a [spoiler]boo[/spoiler]";
        let shown = chat(input, &Context { pieces: true, ..Context::default() });
        assert_eq!(shown.pieces.iter().map(|p| p.doc.end).max(), Some(3 + 1 + 6 + 14 + 8 + 1 + 23));
        assert_eq!(src(input, 3, 4), "[eicon]Cat Wave[/eicon]");
        assert_eq!(src(input, 12, 14), "http://x.com/a");
        assert_eq!(src(input, 36, 40), "[spoiler]boo[/spoiler]");
        assert_eq!(src("x[sup]2[/sup]y", 0, 5), "x[sup]2[/sup]y");
        assert_eq!(src("x[sup]2[/sup]y", 4, 5), "y");
        assert_eq!(src("x[sup]2[/sup]y", 2, 3), "[sup]2[/sup]");
        // a, U+FEFF (room), b, space, U+FEFF, c, space, U+FEFF, d, U+FEFF
        assert_eq!(src("a[sup]b c d[/sup]", 5, 6), "[sup]c[/sup]");
        assert_eq!(src("a[sup]b\nc[/sup]", 4, 6), "[sup]\nc[/sup]");
        assert_eq!(src("a[sup]b c d[/sup]", 8, 9), "[sup]d[/sup]");
        assert_eq!(src("😀[i]é[/i]", 2, 3), "[i]é[/i]");
        assert_eq!(src("😀[i]é[/i]", 0, 2), "😀");
        assert_eq!(src("[b]open", 1, 3), "[b]pe");
        assert_eq!(src("[noparse][b][/noparse]", 0, 2), "[noparse][b[/noparse]");
    }

    #[test]
    fn colors_read_on_their_background() {
        for background in [0x000000, 0x232629, 0x777777, 0xeff0f1, 0xffffff] {
            for (name, color) in COLORS {
                let shown = readable(color, background);
                assert!(contrast(shown, background) >= 3.0, "{name} on {background:06x}");
                if contrast(color, background) >= 3.0 {
                    assert_eq!(shown, color, "{name} reads already on {background:06x}");
                }
            }
        }
        let on = |text: &str, background: u32| chat(text, &Context { background, ..Context::default() }).html;
        assert!(on("[color=red]x[/color]", 0x232629).contains("#ff0000") && on("[color=red]x[/color]", 0xeff0f1).contains("#ff0000"));
        assert!(!on("[color=black]x[/color]", 0x232629).contains("#000000"));
        assert!(!on("[color=yellow]x[/color]", 0xeff0f1).contains("#ffff00"));
    }

    #[test]
    fn open_tags_are_the_chat_ones_nothing_closes() {
        let names = |text: &str| open_tags(text, &utf16_offsets(text)).into_iter().map(|(n, at)| format!("{n}{at}")).collect::<Vec<_>>();
        assert_eq!(names("[b][i]x[/i]"), ["b3"]);
        assert_eq!(names("😀[B][color=red][u]x[/b]y[i]"), ["i28"]);
        assert_eq!(names("[noparse][b][/noparse][i]"), ["i25"]);
        assert_eq!(names("[small][collapse=x]"), Vec::<String>::new());
        for t in CHAT_TAGS {
            assert!(lookup(Set::Chat, t).is_some(), "{t}");
        }
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn input_marks_style_text_and_hide_tags() {
        let cx = Context { user_color: &|_| Some("#6699ff".into()), ..Context::default() };
        let m = marks("a [b]b[i]c[/i][/b] [user]Bo[/user]", &cx);
        let runs: Vec<_> = m.runs.iter().map(|r| (r.at.clone(), r.style.bold, r.style.italic, r.style.link.as_str())).collect();
        assert_eq!(runs, [(5..6, true, false, ""), (9..10, true, true, ""), (25..27, true, false, "user:Bo")]);
        assert_eq!(m.runs[2].style.color, "#6699ff");
        let tags: Vec<_> = m.elements.iter().map(|e| (e.whole.clone(), e.markup.clone())).collect();
        assert_eq!(tags, [(2..18, vec![2..5, 14..18]), (6..14, vec![6..9, 10..14]), (19..34, vec![19..25, 27..34])]);
        let m = marks("/me [b]waves", &cx);
        assert_eq!(m.runs.iter().map(|r| (r.at.clone(), r.style.italic, r.style.bold)).collect::<Vec<_>>(), [(3..4, true, false), (7..12, true, true)]);
        assert!(marks("/men x", &cx).runs.is_empty() && marks("/me's x", &cx).runs[0].style.italic);
        let italic = |text: &str| marks(text, &cx).runs.iter().map(|r| (r.at.clone(), r.style.italic)).collect::<Vec<_>>();
        assert_eq!(italic("/me a [i]b[/i] [i][i]c[/i][/i]"), [(3..6, true), (14..15, true)]);
        assert_eq!(italic("/me [b][i]b"), [(3..4, true), (10..11, false)]);
        assert_eq!(italic("a [i]b[/i]"), [(5..6, true)]);
        assert_eq!(marks("[s]x", &cx).elements[0].markup, [0..3]);
        assert!(marks("[s]x", &cx).runs[0].style.strike);
        let m = marks("😀[eicon]Wave[/eicon][noparse][b]x http://a.com[/noparse]", &cx);
        assert_eq!(m.elements[0].whole, 2..21);
        assert_eq!(m.elements[0].markup, [2..21]);
        assert!(m.elements[0].image.ends_with("eicon/wave.gif"));
        assert!(m.runs.is_empty());
        let m = marks("http://a.com [url=http://b.com]B[/url] [url=http://c.com][/url]", &cx);
        let links: Vec<_> = m.runs.iter().map(|r| (r.at.clone(), r.style.link.as_str())).collect();
        assert_eq!(links, [(0..12, "http://a.com"), (31..32, "http://b.com"), (44..56, "http://c.com")]);
        assert_eq!(m.elements[1].markup, [39..44, 56..63]);
        let m = marks("[color=black][spoiler]x[/spoiler][/color]", &Context { background: 0x232629, ..Context::default() });
        assert!(m.runs[0].style.spoiler && m.runs[0].style.color != "#000000");
        assert_eq!(marks("[b][/b] [color=red][i][/i][/color] [spoiler][/spoiler]", &cx).elements, []);
        let m = marks("[session=Cozy][/session] [channel][/channel]", &cx);
        assert_eq!((m.elements.len(), m.elements[0].markup.clone(), m.runs[0].at.clone()), (1, vec![0..9, 13..24], 9..13));
        let m = marks("[eicon]a[/eicon][spoiler]x[eicon]b[/eicon][/spoiler]", &cx);
        assert_eq!(m.elements.iter().filter(|e| !e.image.is_empty()).map(|e| e.spoiler).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn links_break_out_of_tags_that_dont_take_them() {
        let fix = |text: &str, what: &str| {
            let at = text.find(what).unwrap();
            break_out(text, at, at + what.len(), 0)
        };
        let text = "[b][sup][i]x [url=http://a.com][/url] y[/i][/sup][/b]";
        assert_eq!(fix(text, "[url=http://a.com][/url]"), Some((13..37, "[/i][/sup]".into(), "[sup][i]".into())));
        assert_eq!(fix("[SUB]x\n[eicon]a[/eicon]", "]"), None);
        assert_eq!(break_out("[SUB]x\n[eicon]a[/eicon]", 22, 23, 0), Some((7..23, "[/SUB]".into(), "[SUB]".into())));
        assert_eq!(fix("[sup]a\nb [url=http://a.com]x[/url]\nc[/sup]", "[url"), Some((9..34, "[/sup]".into(), "[sup]".into())));
        assert_eq!(fix("[sup][eicon]a[/eicon] b[/sup]", " b"), None);
        assert_eq!(fix("[b]x[url=http://a.com][/url][/b]", "[url"), None);
        assert_eq!(fix("[noparse][sup]x[url=http://a.com][/url][/sup][/noparse]", "[url"), None);
        assert_eq!(fix("[color=red][sub]😀[url=http://a.com][/url]", "[url"), Some((18..42, "[/sub]".into(), "[sub]".into())));
    }

    #[test]
    fn profile_blocks() {
        let text = "Top [color=black]dark[/color]\n[collapse=A[hr]B]\nin A [spoiler]s0[/spoiler]\n[collapse=C]c[/collapse]\n[/collapse]\n\n\
            [collapse=D]d[/collapse]\nend [spoiler]s1[/spoiler] [quote][collapse=E][collapse=F]f[/collapse][/collapse][/quote]\
            [center][b]x\n[indent][collapse=G]g[/collapse][/indent][/b][/center]";
        let b = blocks(&parse(text, Set::Profile, &|_| false, 0), &Context::default());
        let [Block::Text(top), Block::Collapse { n: 0, title, body, .. }, Block::Collapse { n: 2, .. }, Block::Text(end), Block::Text(quote), Block::Collapse { n: 3, indent: 40, body: e, .. }, Block::Text(x), Block::Collapse { n: 5, indent: 40, align, body: g, .. }] = &b[..] else {
            panic!("{b:#?}")
        };
        assert!(top.html.ends_with("dark</span></span>"));
        assert_eq!(title, &["A", "B"]);
        let [Block::Text(a), Block::Collapse { n: 1, .. }] = &body[..] else { panic!("{body:#?}") };
        assert!(a.html.ends_with(">in A [spoiler]s0[/spoiler]</span>"));
        assert!(end.html.starts_with("<span style=\"white-space:pre-wrap\">end [spoiler]s1[/spoiler] "));
        assert_eq!(quote.html, "<span style=\"white-space:pre-wrap\"><blockquote><b>Quote:</b></blockquote></span>");
        assert!(matches!(&e[..], [Block::Collapse { n: 4, indent: 0, .. }]), "{e:#?}");
        assert_eq!(x.html, "<span style=\"white-space:pre-wrap\"><div align=\"center\"><b>x</b></div></span>");
        assert_eq!(align, "center");
        let [Block::Text(g)] = &g[..] else { panic!("{g:#?}") };
        assert_eq!(g.html, "<span style=\"white-space:pre-wrap\"><div align=\"center\"><b>g</b></div></span>");
        let b = blocks(&parse("[color=black][collapse=Z]z[/collapse][/color]", Set::Profile, &|_| false, 0), &Context::default());
        let [Block::Collapse { body, .. }] = &b[..] else { panic!("{b:#?}") };
        assert!(matches!(&body[..], [Block::Text(z)] if z.html.contains("<span style=\"color:#") && z.html.contains(">z</span>")));
        let deep = format!("[quote][heading]{}x", "[collapse=a][b]".repeat(40));
        let b = blocks(&parse(&deep, Set::Profile, &|_| false, 0), &Context::default());
        assert!(!format!("{b:?}").contains("<table"));
        let (mut level, mut depth) = (&b[..], 0);
        while let Some(Block::Collapse { body, .. }) = level.iter().find(|b| matches!(b, Block::Collapse { .. })) {
            (level, depth) = (&body[..], depth + 1);
        }
        assert_eq!(depth, 40);
    }

    #[test]
    fn profile_set_is_apart_from_chat() {
        let text = "[heading]H[/heading][hr][quote]q[/quote][center]c[/center][row][col=1]a[/col][/row][small]s[/small]";
        let profile = render(&parse(text, Set::Profile, &|_| false, 0), Set::Profile, &Context::default()).html;
        for want in ["<h2>", "<hr>", "<blockquote>", "<div align=\"center\">", "[row][col=1]a[/col][/row]", "<small>"] {
            assert!(profile.contains(want), "{want} in {profile}");
        }
        assert!(render(&parse("[spoiler]x[/spoiler]", Set::Profile, &|_| false, 0), Set::Profile, &Context::default()).html.contains("[spoiler]x[/spoiler]"));
        let chat = chat(text, &Context::default()).html;
        assert!(chat.contains("[heading]H[/heading][hr][quote]q[/quote]") && !chat.contains("<h2>") && !chat.contains("<table"));
        let sub = |set| render(&parse("[sub]x[/sub][user]Bo[/user]", set, &|_| false, 0), set, &Context::default()).html;
        assert!(sub(Set::Profile).contains("<small>x") && !sub(Set::Profile).contains("bold"));
        let shown = render(&parse("a[sup][s]bc[/s][/sup][s]d[sup]e[/sup][/s]", Set::Chat, &|_| false, 0), Set::Chat, &Context::default());
        assert!(shown.html.contains("<sup>b\u{336}c\u{336}</sup>\u{feff}<s>d"), "{}", shown.html);
        assert!(shown.html.contains("<sup><span style=\"text-decoration:none\">e\u{336}</span></sup>\u{feff}</s>"), "{}", shown.html);
        let starts_lines = |text: &str, set| render(&parse(text, set, &|_| false, 0), set, &Context::default()).html.matches("vertical-align:baseline\">\u{feff}<").count();
        assert_eq!(starts_lines("[s]a b[/s] [sup]c d\ne[/sup] f g", Set::Chat), 2);
        assert_eq!((starts_lines("[sub]a b[/sub]", Set::Chat), starts_lines("[sub]a b[/sub]", Set::Profile)), (1, 0));
        let nodes = parse("a[sup][s]bc[/s][/sup]", Set::Chat, &|_| false, 0);
        assert_eq!(source("a[sup][s]bc[/s][/sup]", &nodes, &render(&nodes, Set::Chat, &Context { pieces: true, ..Context::default() }).pieces, false, 3, 4), "[sup][s]bc[/s][/sup]");
        assert!(sub(Set::Chat).contains("<sub>x") && sub(Set::Chat).contains("bold"));
    }

    #[test]
    fn struck_raised_text_leaves_control_characters_alone() {
        for tag in ["sup", "sub"] {
            let html = chat(&format!("[s][{tag}]a\u{b}\tb\n[/{tag}][/s]"), &Context::default()).html;
            assert_eq!(html.matches('\u{336}').count(), 2, "{html}");
            assert!(html.contains("a\u{336}\u{b}\tb\u{336}"), "{html}");
        }
    }

    #[test]
    fn indents_leave_room_for_text() {
        let render = |text: &str| blocks(&parse(text, Set::Profile, &|_| false, 0), &Context::default());
        let html = |text: &str| match &render(text)[..] {
            [Block::Text(t)] => t.html.clone(),
            b => panic!("{b:#?}"),
        };
        let deep = html(&("[indent]".repeat(30) + "x[b]y[/b]" + &"[/indent]".repeat(30) + "z"));
        assert_eq!(deep.matches("margin-left").count(), 8);
        assert!(deep.contains(">x<b>y</b><") && deep.ends_with("</div>z</span>"), "{deep}");
        assert_eq!(html(&("[quote]".repeat(30) + "x")).matches("<blockquote>").count(), 4);
        assert_eq!(html(&"[indent]a[/indent]".repeat(30)).matches("margin-left").count(), 30);
        let boxes = render(&("[indent][indent][indent][collapse=a]".repeat(5) + "x"));
        let (mut level, mut left) = (&boxes[..], Vec::new());
        while let [Block::Collapse { indent, body, .. }] = level {
            left.push(*indent);
            level = body;
        }
        assert_eq!(left, [120, 120, 80, 0, 0]);
    }

    #[test]
    fn raised_text_adds_only_so_much() {
        let tag = regex::Regex::new("<[^>]*>").unwrap();
        for text in [format!("[s][sup]{}[/sup][/s]", "a ".repeat(3000)), "[sup]a[/sup]".repeat(3000), "[sub]a[/sub] ".repeat(3000)] {
            let shown = chat(&text, &Context { pieces: true, ..Context::default() });
            assert_eq!(shown.html.matches('\u{feff}').count(), RUN_MAX);
            let visible = tag.replace_all(&shown.html, "").to_string();
            assert_eq!(shown.pieces.last().unwrap().doc.end, units(visible.trim_end_matches('\u{feff}')), "positions match the text");
            assert_eq!(chat_source(&text, &Context::default(), 0, usize::MAX), text);
        }
    }

    #[test]
    fn collapse_titles_are_clipped() {
        let title = |len: usize| match blocks(&parse(&format!("[collapse=A[hr]{}]x[/collapse]", "é".repeat(len)), Set::Profile, &|_| false, 0), &Context::default()).remove(0) {
            Block::Collapse { title, .. } => title,
            b => panic!("{b:#?}"),
        };
        assert_eq!(title(9000), ["A".to_string(), "é".repeat(9000)]);
        assert_eq!(title(20_000), ["A".to_string(), "é".repeat(WORD_MAX - "A[hr]".len()) + "…"]);
    }

    #[test]
    fn long_words_are_noticed() {
        let long = |text: &str| {
            let blocks = blocks(&parse(text, Set::Profile, &|_| true, 0), &Context { inlines: &|_| None, ..Context::default() });
            blocks.iter().map(|b| matches!(b, Block::Text(t) if t.long_word)).collect::<Vec<_>>()
        };
        assert_eq!(long(&"a".repeat(6000)), [false], "one pasted code");
        assert_eq!(long(&"a".repeat(WORD_MAX + 1)), [true]);
        assert_eq!(long(&"[b]a[/b][i]a[/i]".repeat(5001)), [true]);
        assert_eq!(long(&"a\u{a0}".repeat(5001)), [true]);
        assert_eq!(long(&("a".repeat(5000) + "\n").repeat(5)), [true], "many add up");
        assert_eq!(long(&("a".repeat(4900) + "[img=1]x[/img]").repeat(5)), [false, false, false, false, true]);
        assert_eq!(long(&("a".repeat(WORD_MAX + 1) + "[img=1]x[/img]" + &"some words ".repeat(1000))), [true, false]);
        assert_eq!(long(&"some words ".repeat(100_000)), [false]);
    }

    #[test]
    fn long_runs_of_blanks_are_cut() {
        let profile = |text: &str| match &blocks(&parse(text, Set::Profile, &|_| false, 0), &Context::default())[..] {
            [Block::Text(t)] => t.html.clone(),
            b => panic!("{b:#?}"),
        };
        for blank in [' ', '\u{b}', '\u{2003}'] {
            let half = String::from(blank).repeat(40_000);
            let text = format!("a[b]{half}[/b][i]{half}[/i]b");
            assert_eq!(profile(&text).matches(blank).count() - profile("a[b]x[/b][i]x[/i]b").matches(blank).count(), RUN_MAX);
            assert_eq!(chat_source(&text, &Context::default(), 0, usize::MAX), text, "copied whole");
        }
        let art = format!("{}\n", " ".repeat(80)).repeat(50) + "x";
        assert!(profile(&art).contains(&art));
    }

    #[test]
    fn profile_inline_images_are_blocks() {
        let ins = |id: &str| (id != "9").then(|| Inline { hash: "abcd1234".into(), extension: "png".into(), nsfw: id == "7" });
        let hide = |i: &Inline| i.nsfw;
        let cx = Context { inlines: &ins, hide_inline: &hide, ..Context::default() };
        let b = blocks(&parse("a\n[img=7]x[/img]\nb[img=8]y[/img][img=9]z[/img]", Set::Profile, &|id| id != "9", 0), &cx);
        let [Block::Text(a), Block::Image { src, nsfw: true, hidden: true, .. }, Block::Text(rest), Block::Image { nsfw: false, hidden: false, .. }, Block::Text(z)] = &b[..] else { panic!("{b:#?}") };
        assert_eq!(src, "https://static.f-list.net/images/charinline/ab/cd/abcd1234.png");
        assert!(a.html.ends_with(">a</span>") && rest.html.ends_with(">b</span>") && z.html.contains("[img=9]z[/img]"));
        let align = |text: &str| match &blocks(&parse(text, Set::Profile, &|_| true, 0), &cx)[..] {
            [.., Block::Image { align, indent, .. }] => (align.clone(), *indent),
            b => panic!("{b:#?}"),
        };
        assert_eq!(align("[center][justify]w [img=1]x[/img][/justify][/center]"), ("center".into(), 0));
        assert_eq!(align("[justify][img=1]x[/img][/justify]"), (String::new(), 0));
        assert_eq!(align("[right][quote][b][img=1]x[/img][/b][/quote][/right]"), ("right".into(), 40));
        assert!(chat("[img=7]x[/img]", &Context::default()).html.contains("[img=7]x[/img]"));
    }
}
