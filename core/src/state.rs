//! After 3.0's `characters.ts`, `channels.ts`, `conversations.ts`.

use crate::ads;
use crate::logs::{self, Record, kind};
use crate::proto::{ChannelEntry, Client, Roll, Rtb, Server};
use crate::settings::{CharacterData, ConversationSettings, Settings, Shared};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

const MAX_MESSAGES: usize = 500;
pub(crate) const MAX_RECENT: usize = 50;
const AD_LOG: usize = 10;
/// Else a long session keeps every advertiser it ever saw.
const AD_LOG_PEOPLE: usize = 1000;
/// Else a long session keeps everyone it ever saw online. Ones of interest stay.
const OFFLINE_KEPT: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Console,
    Channel(String),
    Private(String),
}

impl Key {
    pub fn parse(s: &str) -> Key {
        if let Some(id) = s.strip_prefix('#') {
            Key::Channel(id.to_lowercase())
        } else if let Some(n) = s.strip_prefix('@') {
            Key::Private(n.to_lowercase())
        } else {
            Key::Console
        }
    }
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Key::Console => f.write_str("_"),
            Key::Channel(id) => write!(f, "#{id}"),
            Key::Private(n) => write!(f, "@{n}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Unread {
    #[default]
    None,
    Unread,
    Mention,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    Attention,
    Login,
    Logout,
    ModAlert,
    NewNote(i64),
    Silence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Conversations,
    Messages(Key),
    Members(String),
    Member(String, String),
    Characters,
    Character(String),
    Friends,
    ChannelList,
    Info(Key),
    Message(Key, u64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Send(Client),
    JoinQueue(Vec<String>),
    Log { key: String, name: String, record: Record },
    Opened(Key),
    Prefetch(String),
    Notify { key: Key, title: String, body: String, avatar: Option<String>, sound: Sound },
    Sound(Sound),
    SearchResults(Vec<String>),
    SearchFailed(String),
    Save,
    Changed(Change),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub seq: u64,
    pub kind: u8,
    pub sender: String,
    pub text: Arc<str>,
    pub time: u32,
    pub highlight: bool,
    pub pending: bool,
}

#[derive(Debug, Default)]
pub struct Conversation {
    pub name: String,
    pub log_key: String,
    pub unread: Unread,
    pub info: String,
    pub error: String,
    pub messages: Vec<Message>,
    cleared: Vec<Message>,
    pub last_read: u64,
}

/// One ad log for every tab and login: a character logged in later sees ads the earlier ones saw.
#[derive(Debug, Default)]
pub struct AdLog {
    people: HashMap<String, VecDeque<Ad>>,
    order: VecDeque<String>,
}

impl AdLog {
    pub fn get(&self, name: &str) -> Option<&VecDeque<Ad>> {
        self.people.get(&name.to_lowercase())
    }

    fn add(&mut self, who: &str, ad: Ad) {
        let who = who.to_lowercase();
        let log = self.people.entry(who.clone()).or_default();
        if log.iter().any(|a| a.channel == ad.channel && a.text == ad.text && a.time.abs_diff(ad.time) <= 60) {
            return;
        }
        if log.len() >= AD_LOG {
            log.pop_front();
        }
        log.push_back(ad);
        if let Some(at) = self.order.iter().position(|n| *n == who) {
            self.order.remove(at);
        }
        self.order.push_back(who);
        if self.order.len() > AD_LOG_PEOPLE
            && let Some(old) = self.order.pop_front()
        {
            self.people.remove(&old);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ad {
    pub channel: String,
    pub time: u32,
    pub text: Arc<str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Member,
    Op,
    Owner,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub name: String,
    pub rank: Rank,
}

#[derive(Debug)]
pub struct Channel {
    pub id: String,
    pub conv: Conversation,
    pub ads: Vec<Message>,
    pub both: Vec<Message>,
    pub description: String,
    pub mode: String,
    pub owner: String,
    pub ops: Vec<String>,
    pub members: Vec<Member>,
    pub next_ad_ms: u64,
    pub joined: bool,
    pub campaign: Option<ads::Campaign>,
}

#[derive(Debug)]
pub struct Private {
    pub character: String,
    pub conv: Conversation,
    pub typing: String,
    pub opened_by_typing: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Character {
    pub name: String,
    pub gender: String,
    pub status: String,
    pub status_msg: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    pub id: String,
    pub name: String,
    pub members: u32,
}

pub struct State {
    pub me: String,
    pub data: CharacterData,
    pub settings: Settings,

    pub shared: Shared,
    pub characters: HashMap<String, Character>,
    pub friends: HashSet<String>,
    pub bookmarks: HashSet<String>,
    pub ignored: HashSet<String>,
    pub chat_ops: HashSet<String>,
    pub official: Vec<ListItem>,
    pub rooms: Vec<ListItem>,
    pub channels: Vec<Channel>,
    pub privates: Vec<Private>,
    pub console: Conversation,
    pub selected: Key,
    pub focused: bool,
    pub connected: bool,
    pub vars: HashMap<String, serde_json::Value>,
    pub ad_log: Arc<Mutex<AdLog>>,
    gone: VecDeque<String>,
    seq: u64,
    fx: Vec<Effect>,
    rejoin: Vec<String>,
    /// A late JCH for them is undone.
    abandoned: HashSet<String>,
    waiting: Vec<Waiting>,
    /// Never pruned. As many as channels with their own words.
    highlight_res: HashMap<String, Option<regex::Regex>>,
    restore_status: Option<(String, String)>,
    /// Sent, but not confirmed. Lost if the connection was already dead.
    wanted: Option<(String, String)>,
    idle: Option<Idle>,
    last_post_ms: u64,
}

#[derive(Debug)]
struct Waiting {
    post: Client,
    key: Key,
    name: String,
    line: Message,
    auto: bool,
}

/// The status restores once the server's status flood time has passed (`idle_tick`).
#[derive(Debug)]
struct Idle {
    status: String,
    msg: String,
    since_ms: u64,
    back: bool,
}

pub(crate) fn unbracket(s: &str) -> String {
    s.replace(['[', ']'], "")
}

/// 3.0 decodes these entities (`&quot;`/`&#39;` added as Horizon does).
pub fn decode_html(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let (ch, len) = [("&lt;", '<'), ("&gt;", '>'), ("&amp;", '&'), ("&quot;", '"'), ("&#39;", '\'')]
            .iter()
            .find(|(e, _)| rest.starts_with(e))
            .map_or(('&', 1), |(e, c)| (*c, e.len()));
        out.push(ch);
        rest = &rest[len..];
    }
    out.push_str(rest);
    out
}

/// Like JS `/^word\b/i`. Never slices inside a character.
pub(crate) fn starts_with_word(text: &str, word: &str) -> bool {
    text.get(..word.len()).is_some_and(|p| p.eq_ignore_ascii_case(word))
        && !text[word.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
}

fn message_kind(text: &str) -> (u8, &str) {
    if starts_with_word(text, "/me") {
        let skip = if text.as_bytes().get(4) == Some(&b' ') { 4 } else { 3 };
        (kind::ACTION, &text[skip..])
    } else {
        (kind::MESSAGE, text)
    }
}

/// The status dialog lists the settable ones in this order. `/status` takes them.
pub const STATUSES: &[(&str, &str, &str, bool)] = &[
    ("online", "Online", "user", true),
    ("looking", "Looking", "eye", true),
    ("away", "Away", "circle", true),
    ("busy", "Busy", "gear", true),
    ("dnd", "Do Not Disturb", "circle-minus", true),
    ("idle", "Idle", "clock", false),
    ("crown", "Rewarded", "crown", false),
    ("offline", "Offline", "user-slash", false),
];

fn status_label(status: &str) -> &str {
    STATUSES.iter().find(|s| s.0 == status).map_or(status, |s| s.1)
}

fn push_capped(v: &mut Vec<Message>, m: Message) {
    if v.len() >= MAX_MESSAGES {
        v.remove(0);
    }
    v.push(m);
}

fn user(name: &str) -> String {
    format!("[user]{name}[/user]")
}

pub fn highlight_regex(words: &str) -> Option<regex::Regex> {
    regex::Regex::new(&format!(r"(?i)\b{{start-half}}({words})\b{{end-half}}")).ok()
}

/// Name lookups run for every member row.
pub fn lower<R>(name: &str, f: impl FnOnce(&str) -> R) -> R {
    let mut buf = [0u8; 64];
    if name.len() > buf.len() || !name.is_ascii() {
        return f(&name.to_lowercase());
    }
    let b = &mut buf[..name.len()];
    b.copy_from_slice(name.as_bytes());
    b.make_ascii_lowercase();
    f(std::str::from_utf8(b).unwrap_or_default())
}

impl State {
    pub fn new(me: &str, data: CharacterData) -> Self {
        State {
            me: me.into(),
            settings: Settings::default().with_overrides(&data.overrides),
            shared: Shared::default(),
            data,
            characters: HashMap::new(),
            friends: HashSet::new(),
            bookmarks: HashSet::new(),
            ignored: HashSet::new(),
            chat_ops: HashSet::new(),
            official: Vec::new(),
            rooms: Vec::new(),
            channels: Vec::new(),
            privates: Vec::new(),
            console: Conversation { name: "Console".into(), log_key: logs::CONSOLE_KEY.into(), ..Default::default() },
            selected: Key::Console,
            focused: true,
            connected: false,
            vars: HashMap::new(),
            ad_log: Default::default(),
            gone: VecDeque::new(),
            seq: 0,
            fx: Vec::new(),
            rejoin: Vec::new(),
            abandoned: HashSet::new(),
            waiting: Vec::new(),
            highlight_res: HashMap::new(),
            restore_status: None,
            wanted: None,
            idle: None,
            last_post_ms: 0,
        }
    }

    fn take(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.fx)
    }

    fn msg(&mut self, kind: u8, sender: &str, text: &str, time: u32) -> Message {
        self.seq += 1;
        Message { seq: self.seq, kind, sender: sender.into(), text: text.into(), time, highlight: false, pending: false }
    }

    fn event(&mut self, text: &str, time: u32) -> Message {
        self.msg(kind::EVENT, "", text, time)
    }

    pub fn character(&self, name: &str) -> Option<&Character> {
        lower(name, |lc| self.characters.get(lc))
    }

    fn char_mut(&mut self, name: &str) -> &mut Character {
        lower(name, |lc| {
            if !self.characters.contains_key(lc) {
                let c = Character { name: name.into(), gender: "None".into(), status: "offline".into(), status_msg: String::new() };
                self.characters.insert(lc.into(), c);
            }
            self.characters.get_mut(lc).expect("present")
        })
    }

    pub fn own_status(&self) -> &str {
        self.character(&self.me).map_or("online", |c| c.status.as_str())
    }

    /// What the server holds for us: a repeat of it needs no STA.
    pub fn own_status_is(&self, status: &str, msg: &str) -> bool {
        self.character(&self.me).is_some_and(|c| c.status == status && c.status_msg == msg)
    }

    pub fn is_ignored(&self, name: &str) -> bool {
        lower(name, |lc| self.ignored.contains(lc))
    }

    pub fn is_friend(&self, name: &str) -> bool {
        lower(name, |lc| self.friends.contains(lc))
    }

    pub fn is_bookmarked(&self, name: &str) -> bool {
        lower(name, |lc| self.bookmarks.contains(lc))
    }

    pub fn is_chat_op(&self, name: &str) -> bool {
        lower(name, |lc| self.chat_ops.contains(lc))
    }

    fn of_interest(&self, name: &str) -> bool {
        self.is_friend(name) || self.is_bookmarked(name) || self.private_index(name).is_some()
    }

    pub fn channel_index(&self, id: &str) -> Option<usize> {
        let id = id.to_lowercase();
        self.channels.iter().position(|c| c.id == id)
    }

    pub fn private_index(&self, name: &str) -> Option<usize> {
        lower(name, |lc| self.privates.iter().position(|p| lower(&p.character, |pc| pc == lc)))
    }

    pub fn shared_channels(&self, name: &str) -> Vec<&Channel> {
        let mut v: Vec<&Channel> = self.channels.iter().filter(|c| c.joined && c.members.iter().any(|m| m.name.eq_ignore_ascii_case(name))).collect();
        v.sort_by_key(|c| c.conv.name.to_lowercase());
        v
    }

    pub fn conversation(&self, key: &Key) -> Option<&Conversation> {
        match key {
            Key::Console => Some(&self.console),
            Key::Channel(id) => self.channel_index(id).map(|i| &self.channels[i].conv),
            Key::Private(n) => self.private_index(n).map(|i| &self.privates[i].conv),
        }
    }

    fn conversation_mut(&mut self, key: &Key) -> Option<&mut Conversation> {
        match key {
            Key::Console => Some(&mut self.console),
            Key::Channel(id) => self.channel_index(id).map(|i| &mut self.channels[i].conv),
            Key::Private(n) => self.private_index(n).map(|i| &mut self.privates[i].conv),
        }
    }

    /// What makes a message in channel `id` a mention: highlight words joined for
    /// [`highlight_regex`] ("" for none) and watched names (any message of theirs counts).
    pub fn highlights(&self, key: &Key) -> (String, Vec<String>) {
        let cs = self.conv_settings(key);
        let s = &self.settings;
        let mut words = cs.highlight_words.clone();
        if cs.default_highlights {
            words.extend(s.highlight_words.iter().cloned());
        }
        if cs.highlight.resolve(s.highlight) {
            words.push(self.me.clone());
        }
        let words = words.iter().filter(|w| !w.is_empty()).map(|w| regex::escape(w)).collect::<Vec<_>>().join("|");
        (words, cs.highlight_usernames)
    }

    /// A PM's settings are this character's. A channel's are shared by every character, with this
    /// character's overrides on top.
    pub fn conv_settings(&self, key: &Key) -> ConversationSettings {
        match key {
            Key::Channel(id) => {
                let shared = self.shared.channels.get(id).cloned().unwrap_or_default();
                match self.data.channel_overrides.get(id) {
                    Some(overrides) => shared.with_overrides(overrides),
                    None => shared,
                }
            }
            Key::Private(name) => self.data.pm_settings.get(name).cloned().unwrap_or_default(),
            Key::Console => ConversationSettings::default(),
        }
    }

    pub fn view_mode(&self, ch: &Channel) -> String {
        match self.data.channel_modes.get(&ch.id) {
            Some(m) if ch.mode == "both" => m.clone(),
            _ => ch.mode.clone(),
        }
    }

    pub fn messages(&self, key: &Key) -> Vec<&Message> {
        let Key::Channel(id) = key else {
            return self.conversation(key).map_or_else(Vec::new, |c| c.messages.iter().collect());
        };
        let Some(ch) = self.channel_index(id).map(|i| &self.channels[i]) else { return Vec::new() };
        match self.view_mode(ch).as_str() {
            "chat" => ch.conv.messages.iter().collect(),
            "ads" => ch.ads.iter().collect(),
            _ => ch.both.iter().collect(),
        }
    }

    pub fn has_mentions(&self) -> bool {
        self.privates.iter().any(|p| p.conv.unread == Unread::Mention)
            || self.channels.iter().any(|c| c.conv.unread == Unread::Mention)
    }

    pub fn has_unread_private(&self) -> bool {
        self.privates.iter().any(|p| p.conv.unread != Unread::None)
    }

    fn notify(&mut self, key: Key, title: String, body: String, avatar: Option<String>, sound: Sound) {
        if self.own_status() == "dnd" || (self.focused && self.selected == key && !self.settings.always_notify) {
            return;
        }
        self.fx.push(Effect::Notify { key, title, body: crate::bbcode::plain(&body), avatar, sound });
    }

    fn in_view(&self, key: &Key) -> bool {
        self.focused && self.selected == *key
    }

    fn log(&mut self, key: &str, name: &str, m: &Message) {
        let record = Record { time: m.time, kind: m.kind, sender: m.sender.clone(), text: m.text.to_string() };
        self.fx.push(Effect::Log { key: key.into(), name: name.into(), record });
    }

    fn add_console(&mut self, m: Message) {
        if self.settings.log_private {
            self.log(logs::CONSOLE_KEY, "Console", &m);
        }
        push_capped(&mut self.console.messages, m);
        if !self.in_view(&Key::Console) {
            self.console.unread = Unread::Unread;
        }
        self.fx.push(Effect::Changed(Change::Messages(Key::Console)));
    }

    pub fn problem(&mut self, text: &str, now: u32) -> Vec<Effect> {
        self.add_event(text, now);
        self.take()
    }

    pub fn refused(&mut self, text: &str, now: u32) -> Vec<Effect> {
        self.show_error(text);
        self.problem(text, now)
    }

    fn show_error(&mut self, message: &str) {
        let sel = self.selected.clone();
        if let Some(c) = self.conversation_mut(&sel) {
            c.error = message.into();
        }
        self.fx.push(Effect::Changed(Change::Info(sel)));
    }

    fn add_event(&mut self, text: &str, time: u32) {
        let m = self.event(text, time);
        self.add_console(m.clone());
        if self.settings.event_messages && self.selected != Key::Console {
            let sel = self.selected.clone();
            self.add_to(&sel, m);
        }
    }

    fn add_to(&mut self, key: &Key, m: Message) {
        match key {
            Key::Console => self.add_console(m),
            Key::Channel(id) => {
                if let Some(i) = self.channel_index(id) {
                    self.add_channel(i, m)
                }
            }
            Key::Private(n) => {
                if let Some(i) = self.private_index(n) {
                    self.add_private(i, m)
                }
            }
        }
    }

    fn record(&mut self, key: &Key, name: &str, m: &Message) {
        match key {
            Key::Private(_) if self.settings.log_private => self.log(&logs::pm_key(name), name, m),
            Key::Channel(id) => {
                let s = &self.settings;
                let log = if m.kind == kind::AD {
                    s.log_ads
                } else {
                    !matches!(m.kind, kind::EVENT | kind::WARN | kind::BCAST) && s.log_channels
                };
                if log {
                    self.log(&logs::channel_key(id), name, m);
                }
                if m.kind == kind::AD {
                    self.ad_log.lock().unwrap().add(&m.sender, Ad { channel: name.into(), time: m.time, text: m.text.clone() });
                }
            }
            _ => {}
        }
    }

    fn mentioned(&mut self, key: &Key, text: &str) -> bool {
        let (words, _) = self.highlights(key);
        !words.is_empty() && self.highlight_res.entry(words).or_insert_with_key(|w| highlight_regex(w)).as_ref().is_some_and(|r| r.is_match(text))
    }

    fn add_private(&mut self, i: usize, m: Message) {
        let key = Key::Private(self.privates[i].character.to_lowercase());
        if m.kind != kind::EVENT && m.kind != kind::BCAST {
            if !m.pending {
                let name = self.privates[i].character.clone();
                self.record(&key, &name, &m);
            }
            if !m.sender.eq_ignore_ascii_case(&self.me) && (self.conv_settings(&key).notify != crate::settings::Tri::False || self.mentioned(&key, &m.text)) {
                self.notify(key.clone(), m.sender.clone(), m.text.to_string(), Some(m.sender.clone()), Sound::Attention);
            }
            if !self.in_view(&key) {
                self.privates[i].conv.unread = Unread::Mention;
            }
            if !m.sender.eq_ignore_ascii_case(&self.me) {
                self.privates[i].typing = "clear".into();
            }
            self.fx.push(Effect::Changed(Change::Conversations));
        }
        push_capped(&mut self.privates[i].conv.messages, m);
        self.fx.push(Effect::Changed(Change::Messages(key)));
    }

    fn add_channel(&mut self, i: usize, mut m: Message) {
        let ch = &self.channels[i];
        let key = Key::Channel(ch.id.clone());
        let name = ch.conv.name.clone();
        if (m.kind == kind::MESSAGE || m.kind == kind::AD) && starts_with_word(&m.text, "/warn") {
            let rank = ch.members.iter().find(|x| x.name.eq_ignore_ascii_case(&m.sender)).map_or(Rank::Member, |x| x.rank);
            if rank > Rank::Member || self.is_chat_op(&m.sender) {
                m.kind = kind::WARN;
                // 3.0 `substr(6)`: drop "/warn" and the character after it.
                let mut rest = m.text[5..].chars();
                rest.next();
                m.text = rest.as_str().into();
            }
        }
        // An ad from a hidden gender goes only into the advertiser's ad log (not own ads, friends',
        // bookmarks').
        if m.kind == kind::AD && !self.settings.hidden_ad_genders.is_empty() && !m.sender.eq_ignore_ascii_case(&self.me)
            && !self.is_friend(&m.sender) && !self.is_bookmarked(&m.sender)
            && self.character(&m.sender).is_some_and(|c| self.settings.hidden_ad_genders.iter().any(|g| g.eq_ignore_ascii_case(&c.gender)))
        {
            self.ad_log.lock().unwrap().add(&m.sender, Ad { channel: name, time: m.time, text: m.text });
            return;
        }
        let view = self.view_mode(ch);
        if !m.pending {
            self.record(&key, &name, &m);
        }
        let bump = !matches!(m.kind, kind::AD | kind::EVENT | kind::WARN | kind::BCAST) && view != "ads" && !self.in_view(&key);
        let ch = &mut self.channels[i];
        if bump && ch.conv.unread == Unread::None {
            ch.conv.unread = Unread::Unread;
            self.fx.push(Effect::Changed(Change::Conversations));
        }
        match m.kind {
            kind::AD => push_capped(&mut ch.ads, m.clone()),
            kind::EVENT | kind::WARN | kind::BCAST => {
                push_capped(&mut ch.ads, m.clone());
                push_capped(&mut ch.conv.messages, m.clone());
            }
            _ => push_capped(&mut ch.conv.messages, m.clone()),
        }
        push_capped(&mut ch.both, m);
        self.fx.push(Effect::Changed(Change::Messages(key)));
    }

    fn open_private_inner(&mut self, name: &str) -> usize {
        if let Some(i) = self.private_index(name) {
            return i;
        }
        let display = self.character(name).map_or_else(|| name.to_string(), |c| c.name.clone());
        let key = Key::Private(display.to_lowercase());
        let messages = self.waiting.iter().filter(|w| w.key == key).map(|w| w.line.clone()).collect();
        self.privates.push(Private {
            character: display.clone(),
            conv: Conversation { name: display.clone(), log_key: logs::pm_key(&display), messages, ..Default::default() },
            typing: "clear".into(),
            opened_by_typing: false,
        });
        self.data.recent_private.retain(|r| !r.eq_ignore_ascii_case(&display));
        self.data.recent_private.insert(0, display.clone());
        self.data.recent_private.truncate(MAX_RECENT);
        self.fx.push(Effect::Save);
        self.fx.push(Effect::Opened(key));
        if !self.data.pinned.private.iter().any(|p| p.eq_ignore_ascii_case(&display)) {
            self.fx.push(Effect::Prefetch(display.clone()));
        }
        self.fx.push(Effect::Changed(Change::Conversations));
        self.privates.len() - 1
    }

    fn member_order(&self, m: &Member) -> (bool, std::cmp::Reverse<Rank>, u8, String) {
        let tier = if self.is_friend(&m.name) { 0 } else if self.is_bookmarked(&m.name) { 1 } else { 2 };
        (!self.is_chat_op(&m.name), std::cmp::Reverse(m.rank), tier, m.name.to_lowercase())
    }

    fn rank_of(ch: &Channel, name: &str) -> Rank {
        if ch.owner.eq_ignore_ascii_case(name) {
            Rank::Owner
        } else if ch.ops.iter().any(|o| o.eq_ignore_ascii_case(name)) {
            Rank::Op
        } else {
            Rank::Member
        }
    }

    fn sort_members(&mut self, i: usize) {
        let mut members = std::mem::take(&mut self.channels[i].members);
        members.sort_by_cached_key(|m| self.member_order(m));
        self.channels[i].members = members;
        self.fx.push(Effect::Changed(Change::Members(self.channels[i].id.clone())));
    }

    fn resort_all(&mut self) {
        for i in 0..self.channels.len() {
            self.sort_members(i);
        }
    }

    pub fn connecting(&mut self) -> Vec<Effect> {
        self.connected = false;
        self.abandoned.clear();
        let wanted = self.wanted.take();
        // A failed attempt has already marked everyone (us too) offline.
        if self.restore_status.is_none() {
            self.restore_status = wanted.or_else(|| self.character(&self.me).filter(|c| c.status != "offline").map(|c| (c.status.clone(), c.status_msg.clone())));
        }
        self.rejoin = self.channels.iter().map(|c| c.id.clone()).collect();
        for ch in &mut self.channels {
            ch.joined = false;
            ch.next_ad_ms = 0; // fserv's ad timer is per connection
            ch.conv.error.clear();
            ch.members.clear();
            self.fx.push(Effect::Changed(Change::Members(ch.id.clone())));
        }
        self.console.unread = Unread::None;
        for p in &mut self.privates {
            p.typing = "clear".into();
        }
        for (name, c) in &mut self.characters {
            if c.status != "offline" {
                self.gone.push_back(name.clone());
            }
            c.status = "offline".into();
            c.status_msg.clear();
        }
        self.fx.push(Effect::Changed(Change::Conversations));
        self.take()
    }

    pub fn go_idle(&mut self, timer: bool, now_ms: u64) -> Vec<Effect> {
        if let Some(i) = &mut self.idle {
            i.back = false;
        } else if self.connected
            && self.settings.idle_minutes > 0
            && (!timer || self.settings.idle_with_timer)
            && let Some(c) = self.character(&self.me)
            && !matches!(c.status.as_str(), "dnd" | "idle" | "offline")
        {
            let (status, msg) = (c.status.clone(), c.status_msg.clone());
            self.fx.push(Effect::Send(Client::Sta { status: "idle".into(), statusmsg: msg.clone() }));
            self.idle = Some(Idle { status, msg, since_ms: now_ms, back: false });
        }
        self.take()
    }

    pub fn back_from_idle(&mut self) {
        if let Some(i) = &mut self.idle {
            i.back = true;
        }
    }

    pub fn idle_tick(&mut self, now_ms: u64) -> Vec<Effect> {
        let wait = self.var_u64("sta_flood", 5) * 1000 + 1000;
        let connected = self.connected;
        if let Some(i) = self.idle.take_if(|i| connected && i.back && now_ms >= i.since_ms + wait) {
            self.want(i.status, i.msg);
        }
        self.take()
    }

    pub fn status_timer_expired(&mut self) -> Vec<Effect> {
        match &mut self.idle {
            Some(i) => (i.status, i.msg) = ("online".into(), String::new()),
            None => self.want("online".into(), String::new()),
        }
        self.take()
    }

    pub fn want_status(&mut self, status: String, msg: String) -> Vec<Effect> {
        self.idle = None;
        self.want(status, msg);
        self.take()
    }

    fn want(&mut self, status: String, msg: String) {
        if self.connected {
            self.wanted = Some((status.clone(), msg.clone()));
            self.fx.push(Effect::Send(Client::Sta { status, statusmsg: msg }));
        } else {
            self.restore_status = Some((status, msg));
        }
    }

    pub fn set_relations(&mut self, friends: Option<Vec<String>>, bookmarks: Option<Vec<String>>) -> Vec<Effect> {
        for (have, new) in [(&mut self.friends, friends), (&mut self.bookmarks, bookmarks)] {
            if let Some(new) = new {
                *have = new.iter().map(|n| n.to_lowercase()).collect();
            }
        }
        self.resort_all();
        self.fx.push(Effect::Changed(Change::Friends));
        self.take()
    }

    pub fn set_bookmarked(&mut self, name: &str, on: bool) -> Vec<Effect> {
        let lc = name.to_lowercase();
        if on { self.bookmarks.insert(lc) } else { self.bookmarks.remove(&lc) };
        self.resort_all();
        self.fx.push(Effect::Changed(Change::Friends));
        self.take()
    }

    pub fn connected(&mut self, reconnect: bool, now_ms: u64) -> Vec<Effect> {
        self.connected = true;
        self.fx.push(Effect::Send(Client::Cha));
        self.fx.push(Effect::Send(Client::Ors));
        if let Some(i) = &mut self.idle {
            self.restore_status = None;
            if !i.back {
                i.since_ms = now_ms;
                self.fx.push(Effect::Send(Client::Sta { status: "idle".into(), statusmsg: i.msg.clone() }));
            }
        }
        if let Some((status, statusmsg)) = self.restore_status.take()
            && (status != "online" || !statusmsg.is_empty())
        {
            self.want(status, statusmsg);
        }
        let mut join = std::mem::take(&mut self.rejoin);
        if !reconnect {
            for name in self.data.pinned.private.clone() {
                self.open_private_inner(&name);
            }
            join.extend(self.data.pinned.channels.iter().cloned());
        }
        if !join.is_empty() {
            self.fx.push(Effect::JoinQueue(join));
        }
        self.fx.push(Effect::Sound(Sound::Login));
        self.take()
    }

    pub fn disconnected(&mut self) -> Vec<Effect> {
        if self.connected {
            self.fx.push(Effect::Sound(Sound::Logout));
        }
        self.connected = false;
        self.fx.push(Effect::Changed(Change::Conversations));
        self.take()
    }

    pub fn apply(&mut self, ev: Server, now: u32) -> Vec<Effect> {
        match ev {
            Server::Adl { ops } => {
                self.chat_ops = ops.iter().map(|o| o.to_lowercase()).collect();
                self.resort_all();
            }
            Server::Aop { character } => {
                self.chat_ops.insert(character.to_lowercase());
                self.resort_all();
            }
            Server::Dop { character } => {
                self.chat_ops.remove(&character.to_lowercase());
                self.resort_all();
            }
            Server::Bro { message, character: Some(sender) } => {
                let prefix = format!("[b]Broadcast from {sender}:[/b] ");
                let content = decode_html(message.strip_prefix(prefix.as_str()).unwrap_or(&message));
                let m = self.msg(kind::BCAST, &sender, &format!("{} has broadcast: {content}", user(&sender)), now);
                self.add_console(m.clone());
                self.notify(Key::Console, format!("Broadcast from {sender}"), content, Some(sender), Sound::Attention);
                if !self.settings.broadcasts_console_only {
                    for i in 0..self.channels.len() {
                        self.add_channel(i, m.clone());
                    }
                    for i in 0..self.privates.len() {
                        self.add_private(i, m.clone());
                    }
                }
            }
            Server::Bro { message, character: None } => self.add_event(&decode_html(&message), now),
            Server::Cbu { operator, channel, character } => self.moderation(&channel, now, |name| format!("{operator} has banned {character} from {name}.")),
            Server::Cku { operator, channel, character } => self.moderation(&channel, now, |name| format!("{operator} has kicked {character} from {name}.")),
            Server::Ctu { operator, channel, length, character } => {
                self.moderation(&channel, now, |name| format!("{operator} has timed out {character} from {name} for {length} minutes."))
            }
            Server::Cds { channel, description } => if let Some(i) = self.channel_or_leave(&channel) {
                self.channels[i].description = decode_html(&description);
                self.info_changed(i);
            }
            Server::Cha { channels } => {
                self.official = list(channels, false);
                self.fx.push(Effect::Changed(Change::ChannelList));
            }
            Server::Ors { channels } => {
                self.rooms = list(channels, true);
                self.fx.push(Effect::Changed(Change::ChannelList));
            }
            Server::Ciu { sender, .. } if self.is_ignored(&sender) => {}
            Server::Ciu { sender, title, name } => {
                let title = unbracket(&decode_html(&title));
                self.add_event(&format!("{} has invited you to join [session={title}]{name}[/session]", user(&sender)), now)
            }
            Server::Col { channel, oplist } => if let Some(i) = self.channel_or_leave(&channel) {
                let ch = &mut self.channels[i];
                ch.owner = oplist.first().cloned().unwrap_or_default();
                ch.ops = oplist.into_iter().skip(1).collect();
                let ranks: Vec<Rank> = ch.members.iter().map(|m| Self::rank_of(ch, &m.name)).collect();
                for (m, rank) in ch.members.iter_mut().zip(ranks) {
                    m.rank = rank;
                }
                self.sort_members(i);
            }
            Server::Err { number, .. } if crate::search::error_message(number).is_some() => {
                self.fx.push(Effect::SearchFailed(crate::search::error_message(number).unwrap_or_default().into()));
            }
            Server::Err { number, message } => {
                if number == 14 {
                    self.wanted = None;
                }
                self.show_error(&message);
                self.add_event(&format!("[color=red]Error: {message}[/color]"), now);
            }
            Server::Fks { characters } => self.fx.push(Effect::SearchResults(characters)),
            Server::Fln { character } => self.offline(&character, now),
            Server::Ich { users, channel, mode } => if let Some(i) = self.channel_or_leave(&channel) {
                let ch = &mut self.channels[i];
                ch.mode = mode;
                let members = users.iter().map(|u| Member { name: u.identity.clone(), rank: Self::rank_of(ch, &u.identity) }).collect();
                ch.members = members;
                self.sort_members(i);
                self.info_changed(i);
            }
            Server::Ign { action, characters, character } => match action.as_str() {
                "init" => self.ignored = characters.iter().map(|c| c.to_lowercase()).collect(),
                "add" | "delete" => {
                    let name = character.unwrap_or_default();
                    let text = if action == "add" {
                        self.ignored.insert(name.to_lowercase());
                        format!("You are now ignoring {name}'s messages. Should they go around this by any means, please report it: right-click their name, then Report…")
                    } else {
                        self.ignored.remove(&name.to_lowercase());
                        format!("{name} is now allowed to send you messages again.")
                    };
                    let m = self.event(&text, now);
                    self.add_console(m.clone());
                    if let Some(i) = self.private_index(&name) {
                        self.privates[i].typing = "clear".into();
                        self.fx.push(Effect::Changed(Change::Conversations));
                        self.add_private(i, m);
                    }
                }
                _ => {}
            },
            Server::Jch { channel, character, title } => self.join(&channel, &character.identity, &title, now),
            Server::Lch { channel, character } => self.part(&channel, &character, now),
            Server::Lis { characters } => {
                for (name, gender, status, msg) in characters {
                    let c = self.char_mut(&name);
                    c.gender = gender;
                    c.status = status;
                    c.status_msg = decode_html(&msg);
                    self.respell(&name);
                }
                self.fx.push(Effect::Changed(Change::Characters));
                self.fx.push(Effect::Changed(Change::Friends));
            }
            Server::Lrp { character, message, channel } => {
                let Some(i) = self.channel_or_leave(&channel) else { return self.take() };
                let hidden = self.shared.hidden_users.iter().any(|h| h.eq_ignore_ascii_case(&character));
                if !self.is_ignored(&character) && !hidden {
                    let m = self.msg(kind::AD, &character, &decode_html(&message), now);
                    self.add_channel(i, m);
                }
            }
            Server::Msg { character, message, channel } => self.channel_message(&channel, &character, &decode_html(&message), now),
            Server::Nln { identity, gender, status } => self.online(&identity, gender, status, now),
            Server::Pri { character, message } => {
                if self.is_ignored(&character) {
                    self.fx.push(Effect::Send(Client::Ign { action: "notify", character }));
                    return self.take();
                }
                let existed = self.private_index(&character).is_some();
                let i = self.open_private_inner(&character);
                if (!existed || std::mem::take(&mut self.privates[i].opened_by_typing)) && self.settings.auto_pin_pms {
                    self.pin(&Key::Private(character.to_lowercase()), true);
                }
                let text = decode_html(&message);
                let (k, text) = message_kind(&text);
                let m = self.msg(k, &character, text, now);
                self.add_private(i, m);
            }
            Server::Rll(roll) => self.roll(roll, now),
            Server::Rmo { mode, channel } => if let Some(i) = self.channel_or_leave(&channel) {
                self.channels[i].mode = mode;
                self.fx.push(Effect::Changed(Change::Messages(Key::Channel(self.channels[i].id.clone()))));
                self.info_changed(i);
            }
            Server::Rtb(rtb) => self.rtb(rtb, now),
            Server::Sfc(v) => {
                let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
                if s("action") == "report" {
                    let text = format!(
                        "[b][color=red]MODERATOR ALERT[/color][/b] - Report by {}:\nCurrent tab: {}\nReport: {}",
                        user(&s("character")),
                        decode_html(&s("tab")),
                        decode_html(&s("report"))
                    );
                    if v["old"] != serde_json::Value::Bool(true) {
                        self.notify(Key::Console, s("character"), text.clone(), Some(s("character")), Sound::ModAlert);
                    }
                    self.add_event(&text, now);
                } else {
                    self.add_event(&format!("{} is handling {}'s report.", user(&s("moderator")), user(&s("character"))), now);
                }
            }
            Server::Sta { status, character, statusmsg } => self.status(&character, status, decode_html(&statusmsg), now),
            Server::Sys { message, .. } | Server::Zzz { message } => {
                self.set_info(&message);
                self.add_event(&message, now);
            }
            Server::Tpn { character, .. } if self.is_ignored(&character) => {}
            Server::Tpn { character, status } => {
                let open = cfg!(feature = "typing-opens-pm") && status == "typing" && self.settings.typing_opens_tab;
                let i = match self.private_index(&character) {
                    None if open => {
                        let i = self.open_private_inner(&character);
                        self.privates[i].opened_by_typing = true;
                        Some(i)
                    }
                    i => i,
                };
                if let Some(i) = i
                    && self.privates[i].typing != status
                {
                    self.privates[i].typing = status;
                    self.fx.push(Effect::Changed(Change::Conversations));
                }
            }
            Server::Upt(v) => {
                let n = |k: &str| v[k].as_i64().unwrap_or_default();
                let text = format!(
                    "Server has been running since {}, with currently {} channels and {} users, a total of {} accepted connections, and {} maximum users.",
                    v["startstring"].as_str().unwrap_or_default(),
                    n("channels"),
                    n("users"),
                    n("accepted"),
                    n("maxusers")
                );
                self.add_event(&text, now);
            }
            Server::Var { variable, value } => {
                self.vars.insert(variable, value);
            }
            Server::Con { .. } | Server::Frl { .. } | Server::Hlo { .. } | Server::Idn { .. } | Server::Pin | Server::Coa { .. } | Server::Cor { .. } | Server::Cso { .. } => {}
        }
        self.take()
    }

    fn leave(&mut self, channel: &str) {
        self.fx.push(Effect::Send(Client::Lch { channel: channel.into() }));
    }

    fn channel_or_leave(&mut self, channel: &str) -> Option<usize> {
        let i = self.channel_index(channel);
        if i.is_none() {
            self.leave(channel);
        }
        i
    }

    fn info_changed(&mut self, i: usize) {
        self.fx.push(Effect::Changed(Change::Info(Key::Channel(self.channels[i].id.clone()))));
    }

    fn friends_changed(&mut self, name: &str) {
        if self.is_friend(name) || self.is_bookmarked(name) {
            self.fx.push(Effect::Changed(Change::Friends));
        }
    }

    fn remove_member(&mut self, i: usize, who: &str, now: u32) -> bool {
        let before = self.channels[i].members.len();
        self.channels[i].members.retain(|m| !m.name.eq_ignore_ascii_case(who));
        if self.channels[i].members.len() == before {
            return false;
        }
        self.fx.push(Effect::Changed(Change::Member(self.channels[i].id.clone(), who.into())));
        if self.join_messages(i) {
            let ev = self.event(&format!("{} has left the channel.", user(who)), now);
            self.add_channel(i, ev);
        }
        true
    }

    fn set_info(&mut self, text: &str) {
        let sel = self.selected.clone();
        if let Some(c) = self.conversation_mut(&sel) {
            c.info = text.into();
        }
        self.fx.push(Effect::Changed(Change::Info(sel)));
    }

    fn moderation(&mut self, channel: &str, now: u32, text: impl FnOnce(&str) -> String) {
        let Some(i) = self.channel_or_leave(channel) else { return };
        let text = text(&unbracket(&self.channels[i].conv.name));
        self.channels[i].conv.info = text.clone();
        self.info_changed(i);
        self.add_event(&text, now);
    }

    fn join_messages(&self, i: usize) -> bool {
        self.conv_settings(&Key::Channel(self.channels[i].id.clone())).join_messages.resolve(self.settings.join_messages)
    }

    fn join(&mut self, channel: &str, who: &str, title: &str, now: u32) {
        let id = channel.to_lowercase();
        if who.eq_ignore_ascii_case(&self.me) {
            if self.abandoned.remove(&id) {
                return self.leave(channel);
            }
            let title = decode_html(title);
            let fresh = match self.channel_index(&id) {
                Some(i) if self.channels[i].joined => return,
                Some(i) => {
                    self.channels[i].joined = true;
                    self.channels[i].conv.error.clear();
                    false
                }
                None => {
                    self.channels.push(Channel {
                        id: id.clone(),
                        conv: Conversation { name: title.clone(), log_key: logs::channel_key(&id), ..Default::default() },
                        ads: Vec::new(),
                        both: Vec::new(),
                        description: String::new(),
                        mode: "both".into(),
                        owner: String::new(),
                        ops: Vec::new(),
                        members: Vec::new(),
                        next_ad_ms: 0,
                        campaign: None,
                        joined: true,
                    });
                    true
                }
            };
            self.data.recent_channels.retain(|(c, _)| !c.eq_ignore_ascii_case(&id));
            self.data.recent_channels.insert(0, (id.clone(), title));
            self.data.recent_channels.truncate(MAX_RECENT);
            self.fx.push(Effect::Save);
            if fresh {
                self.fx.push(Effect::Opened(Key::Channel(id)));
            }
            self.fx.push(Effect::Changed(Change::Conversations));
        } else {
            let Some(i) = self.channel_or_leave(&id) else { return };
            if self.channels[i].members.iter().any(|m| m.name.eq_ignore_ascii_case(who)) {
                return;
            }
            let m = Member { name: who.into(), rank: Self::rank_of(&self.channels[i], who) };
            let order = self.member_order(&m);
            let pos = self.channels[i].members.partition_point(|x| self.member_order(x) < order);
            self.channels[i].members.insert(pos, m);
            self.fx.push(Effect::Changed(Change::Member(id, who.into())));
            if self.join_messages(i) {
                let ev = self.event(&format!("{} has joined the channel.", user(who)), now);
                self.add_channel(i, ev);
            }
        }
        if let Some(item) = self.official.iter_mut().chain(self.rooms.iter_mut()).find(|l| l.id == channel.to_lowercase()) {
            item.members += 1;
        }
    }

    fn part(&mut self, channel: &str, who: &str, now: u32) {
        let Some(i) = self.channel_index(channel) else { return };
        if who.eq_ignore_ascii_case(&self.me) {
            let ch = self.channels.remove(i);
            if self.selected == Key::Channel(ch.id) {
                self.show_console();
            }
            self.fx.push(Effect::Changed(Change::Conversations));
        } else if !self.remove_member(i, who, now) {
            return;
        }
        let id = channel.to_lowercase();
        if let Some(item) = self.official.iter_mut().chain(self.rooms.iter_mut()).find(|l| l.id == id) {
            item.members = item.members.saturating_sub(1);
        }
    }

    fn channel_message(&mut self, channel: &str, sender: &str, text: &str, now: u32) {
        if self.is_ignored(sender) {
            return;
        }
        let Some(i) = self.channel_or_leave(channel) else { return };
        let (k, text) = message_kind(text);
        let mut m = self.msg(k, sender, text, now);
        let (key, name) = (Key::Channel(self.channels[i].id.clone()), self.channels[i].conv.name.clone());
        let cs = self.conv_settings(&key);
        let s = &self.settings;

        let (words, watched) = self.highlights(&Key::Channel(self.channels[i].id.clone()));
        let watched = watched.iter().any(|n| n.eq_ignore_ascii_case(sender));
        let word = if words.is_empty() {
            None
        } else {
            let re = self.highlight_res.entry(words).or_insert_with_key(|w| highlight_regex(w));
            re.as_ref().and_then(|r| r.find(&m.text).map(|x| x.as_str().to_string()))
        };

        let session = format!("[session={}]{channel}[/session]", unbracket(&name));
        let hit = if watched {
            Some((format!("posted in {name}"), format!("{} posted in {session}: {}", user(sender), m.text)))
        } else {
            word.map(|w| {
                let plain = crate::bbcode::plain(&m.text);
                let preview = if plain.chars().count() > 25 {
                    format!("{}...", plain.chars().take(25).collect::<String>().trim())
                } else {
                    m.text.to_string()
                };
                (format!("mentioned {w} in {name}:\n{preview}"), format!("{} mentioned \"{w}\" in {session}", user(sender)))
            })
        };
        let who = cs.notify_on_friend_message.resolve(s.notify_on_friend_message);
        let friendly = (who.friends() && self.is_friend(sender)) || (who.bookmarks() && self.is_bookmarked(sender));
        let notify_all = cs.notify == crate::settings::Tri::True;

        if let Some((body, event)) = hit {
            m.highlight = true;
            self.add_channel(i, m);
            self.notify(key.clone(), sender.into(), body, Some(sender.into()), Sound::Attention);
            self.mention(i, &key);
            let ev = self.event(&event, now);
            self.add_console(ev);
        } else if notify_all || friendly {
            let body = if k == kind::ACTION { format!("*{sender}{}", m.text) } else { format!("{sender}: {}", m.text) };
            self.add_channel(i, m);
            self.notify(key.clone(), name, body, Some(sender.into()), Sound::Attention);
            self.mention(i, &key);
        } else {
            self.add_channel(i, m);
        }
    }

    fn mention(&mut self, i: usize, key: &Key) {
        if !self.in_view(key) {
            self.channels[i].conv.unread = Unread::Mention;
            self.fx.push(Effect::Changed(Change::Conversations));
        }
    }

    fn roll(&mut self, r: Roll, now: u32) {
        let text = if r.kind == "bottle" {
            format!("spins the bottle: {}", user(r.target.as_deref().unwrap_or_default()))
        } else {
            let end = r.endresult.unwrap_or_default();
            let results = if r.results.len() > 1 {
                format!("{} = {end}", r.results.iter().map(f64::to_string).collect::<Vec<_>>().join("+"))
            } else {
                end.to_string()
            };
            format!("rolls {}: {results}", r.rolls.join("+"))
        };
        if self.is_ignored(&r.character) {
            return;
        }
        if let Some(channel) = r.channel {
            let Some(i) = self.channel_or_leave(&channel) else { return };
            let mut m = self.msg(kind::ROLL, &r.character, &text, now);
            let key = Key::Channel(self.channels[i].id.clone());
            if r.kind == "bottle" && r.target.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(&self.me)) {
                m.highlight = true;
                let body = format!("{} {text}", r.character);
                self.notify(key.clone(), self.channels[i].conv.name.clone(), body, Some(r.character.clone()), Sound::Attention);
                self.mention(i, &key);
            }
            self.add_channel(i, m);
        } else {
            let other = if r.character.eq_ignore_ascii_case(&self.me) { r.recipient.clone().unwrap_or_default() } else { r.character.clone() };
            let i = self.open_private_inner(&other);
            let m = self.msg(kind::ROLL, &r.character, &text, now);
            self.add_private(i, m);
        }
    }

    fn respell(&mut self, name: &str) {
        let differs = |n: &str| n != name && n.eq_ignore_ascii_case(name);
        for n in self.data.pinned.private.iter_mut().chain(&mut self.data.recent_private).filter(|n| differs(n)) {
            *n = name.into();
            self.fx.push(Effect::Save);
        }
        for p in self.privates.iter_mut().filter(|p| differs(&p.character)) {
            p.character = name.into();
            p.conv.name = name.into();
            self.fx.push(Effect::Changed(Change::Conversations));
        }
    }

    fn online(&mut self, name: &str, gender: String, status: String, now: u32) {
        self.respell(name);
        let c = self.char_mut(name);
        c.name = name.into();
        c.gender = gender;
        c.status = status;
        c.status_msg.clear();
        self.fx.push(Effect::Changed(Change::Character(name.into())));
        self.friends_changed(name);
        let text = format!("{} has logged in.", user(name));
        if self.of_interest(name) {
            self.add_event(&text, now);
            let who = self.settings.notify_friend_sign_in;
            if (who.friends() && self.is_friend(name)) || (who.bookmarks() && self.is_bookmarked(name)) {
                self.notify(Key::Console, name.into(), format!("{name} has logged in."), Some(name.into()), Sound::Silence);
            }
        }
        self.pm_event(name, &text, now);
    }

    fn offline(&mut self, name: &str, now: u32) {
        let c = self.char_mut(name);
        c.status = "offline".into();
        c.status_msg.clear();
        // A logout leaves every channel (the server sends no LCH): add the leave lines.
        for i in 0..self.channels.len() {
            self.remove_member(i, name, now);
        }
        self.fx.push(Effect::Changed(Change::Character(name.into())));
        self.friends_changed(name);
        let text = format!("{} has logged out.", user(name));
        if self.of_interest(name) {
            self.add_event(&text, now);
        }
        if let Some(i) = self.private_index(name) {
            self.privates[i].typing = "clear".into();
        }
        self.pm_event(name, &text, now);
        self.gone.push_back(name.to_lowercase());
        while self.gone.len() > OFFLINE_KEPT {
            let Some(old) = self.gone.pop_front() else { break };
            if self.characters.get(&old).is_some_and(|c| c.status == "offline") && !self.of_interest(&old) {
                self.characters.remove(&old);
            }
        }
    }

    fn pm_event(&mut self, name: &str, text: &str, now: u32) {
        let Some(i) = self.private_index(name) else { return };
        let key = Key::Private(name.to_lowercase());
        if !self.settings.event_messages || self.selected != key {
            let m = self.event(text, now);
            self.add_private(i, m);
        }
    }

    fn status(&mut self, name: &str, status: String, msg: String, now: u32) {
        let own = name.eq_ignore_ascii_case(&self.me);
        if own && self.wanted.as_ref().is_some_and(|(s, m)| *s == status && *m == msg) {
            self.wanted = None;
        }
        let c = self.char_mut(name);
        c.status = status.clone();
        c.status_msg = msg.clone();
        self.fx.push(Effect::Changed(Change::Character(name.into())));
        if !own && !self.of_interest(name) {
            return;
        }
        self.friends_changed(name);
        let label = status_label(&status);
        let text = match (own, msg.is_empty()) {
            (true, true) => format!("You are now {label}."),
            (true, false) => format!("You are now {label}: {msg}"),
            (false, true) => format!("{} is now {label}.", user(name)),
            (false, false) => format!("{} is now {label}: {msg}", user(name)),
        };
        if own {
            if status != "idle" {
                self.idle = None;
            }
            self.data.status_history.retain(|s| *s != msg);
            if !msg.is_empty() {
                self.data.status_history.insert(0, msg);
                self.data.status_history.truncate(10);
                self.fx.push(Effect::Save);
            }
        }
        self.add_event(&text, now);
        if !own {
            self.pm_event(name, &text, now);
        }
    }

    fn rtb(&mut self, r: Rtb, now: u32) {
        let name = r.name.clone().unwrap_or_default();
        let lc = name.to_lowercase();
        let site = crate::api::SITE;
        let id = r.id.unwrap_or_default();
        let text = match r.kind.as_str() {
            "trackadd" | "trackrem" | "friendadd" | "friendremove" => {
                match r.kind.as_str() {
                    "trackadd" => self.bookmarks.insert(lc),
                    "trackrem" => self.bookmarks.remove(&lc),
                    "friendadd" => self.friends.insert(lc),
                    _ => self.friends.remove(&lc),
                };
                self.resort_all();
                self.fx.push(Effect::Changed(Change::Friends));
                return;
            }
            "note" => {
                let sender = r.sender.unwrap_or_default();
                let text = format!(
                    "{} has sent you a note: [url={site}view_note.php?note_id={id}]{}[/url]",
                    user(&sender),
                    unbracket(&r.subject.unwrap_or_default())
                );
                self.notify(Key::Console, sender.clone(), text.clone(), Some(sender), Sound::NewNote(id));
                text
            }
            "friendrequest" => format!("{} has sent you a friend request.", user(&name)),
            "grouprequest" | "bugreport" | "helpdeskticket" | "helpdeskreply" | "featurerequest" => {
                let url = match r.kind.as_str() {
                    "grouprequest" => format!("{site}panel/group_requests.php"),
                    "bugreport" => format!("{site}view_bugreport.php?id={id}"),
                    "featurerequest" => format!("{site}vote.php?fid={id}"),
                    _ => format!("{site}view_ticket.php?id={id}"),
                };
                let link = r.title.map_or_else(|| url.clone(), |t| format!("[url={url}]{}[/url]", unbracket(&t)));
                let u = user(&name);
                match r.kind.as_str() {
                    "grouprequest" => format!("{u} requested a group named: {link}"),
                    "bugreport" => format!("{u} submitted a bug report: {link}"),
                    "featurerequest" => format!("{u} submitted a feature request: {link}"),
                    "helpdeskticket" => format!("{u} submitted a help desk ticket: {link}"),
                    _ => format!("{u} replied to [url={url}]a help desk ticket you are involved in[/url]."),
                }
            }
            _ => return,
        };
        self.add_event(&text, now);
    }

    /// The history is read off-thread, so a live message may already be here, and in the log too.
    pub fn prepend_backlog(&mut self, key: &Key, mut records: Vec<Record>) -> Vec<Effect> {
        let live: HashSet<(u32, &str, &str)> = match key {
            Key::Channel(id) => self.channel_index(id).map(|i| self.channels[i].both.iter()).into_iter().flatten().collect::<Vec<_>>(),
            _ => self.conversation(key).map(|c| c.messages.iter()).into_iter().flatten().collect(),
        }
        .into_iter()
        .map(|m| (m.time, m.sender.as_str(), &*m.text))
        .collect();
        records.retain(|r| !live.contains(&(r.time, r.sender.as_str(), r.text.as_str())));
        let msgs: Vec<Message> = records.into_iter().map(|r| self.msg(r.kind, &r.sender, &r.text, r.time)).collect();
        let backlog: HashSet<u64> = msgs.iter().map(|m| m.seq).collect();
        match key {
            Key::Channel(id) => {
                let Some(i) = self.channel_index(id) else { return self.take() };
                let ch = &mut self.channels[i];
                let (ads, chat): (Vec<Message>, Vec<Message>) = msgs.iter().cloned().partition(|m| m.kind == kind::AD);
                ch.ads.splice(0..0, ads);
                ch.conv.messages.splice(0..0, chat);
                ch.both.splice(0..0, msgs);
            }
            _ => {
                let Some(c) = self.conversation_mut(key) else { return self.take() };
                c.messages.splice(0..0, msgs);
            }
        }
        let last = self.messages(key).iter().rev().find(|m| backlog.contains(&m.seq)).map(|m| m.seq);
        if let (Some(seq), Some(c)) = (last, self.conversation_mut(key)) {
            c.last_read = seq;
        }
        self.fx.push(Effect::Changed(Change::Messages(key.clone())));
        self.fx.push(Effect::Changed(Change::Info(key.clone())));
        self.take()
    }

    pub fn select(&mut self, key: Key) -> Vec<Effect> {
        if key != self.selected {
            let left = self.selected.clone();
            if let Some(c) = self.conversation_mut(&left) {
                c.error.clear();
            }
            self.mark_read(&left);
            self.fx.push(Effect::Changed(Change::Info(left)));
        }
        if let Some(c) = self.conversation_mut(&key) {
            c.unread = Unread::None;
        }
        self.selected = key;
        self.fx.push(Effect::Changed(Change::Conversations));
        self.take()
    }

    fn show_console(&mut self) {
        self.console.unread = Unread::None;
        self.selected = Key::Console;
    }

    pub fn set_focused(&mut self, focused: bool) -> Vec<Effect> {
        self.focused = focused;
        let sel = self.selected.clone();
        if focused {
            return self.select(sel);
        }
        self.mark_read(&sel);
        self.fx.push(Effect::Changed(Change::Info(sel)));
        self.take()
    }

    fn mark_read(&mut self, key: &Key) {
        let last = self.messages(key).last().map(|m| m.seq);
        if let (Some(seq), Some(c)) = (last, self.conversation_mut(key)) {
            c.last_read = seq;
        }
    }

    pub fn open_private(&mut self, name: &str) -> Vec<Effect> {
        let i = self.open_private_inner(name);
        let key = Key::Private(self.privates[i].character.to_lowercase());
        self.select(key)
    }

    pub fn close(&mut self, key: &Key) -> Vec<Effect> {
        match key {
            Key::Channel(id) => match self.channel_index(id) {
                Some(i) if !self.channels[i].joined || !self.connected => {
                    let ch = self.channels.remove(i);
                    self.rejoin.retain(|r| *r != ch.id);
                    if self.connected && ch.conv.error.is_empty() {
                        self.abandoned.insert(ch.id);
                    }
                    if self.selected == *key {
                        self.show_console();
                    }
                    self.fx.push(Effect::Changed(Change::Conversations));
                }
                _ => self.leave(id),
            },
            Key::Private(n) => {
                if let Some(i) = self.private_index(n) {
                    let p = self.privates.remove(i);
                    self.fx.push(Effect::Send(Client::Tpn { character: p.character, status: "clear" }));
                    if self.selected == *key {
                        self.show_console();
                    }
                    self.fx.push(Effect::Changed(Change::Conversations));
                }
            }
            Key::Console => {}
        }
        self.take()
    }

    pub fn rejoin_timed_out(&mut self) -> Vec<Effect> {
        if !self.connected {
            return self.take(); // the link dropped again. The next reconnect retries
        }
        self.abandoned.clear();
        for ch in self.channels.iter_mut().filter(|c| !c.joined && c.conv.error.is_empty()) {
            ch.conv.error = "Could not rejoin this channel. Close it, or join it again from the channel list.".into();
            self.fx.push(Effect::Changed(Change::Info(Key::Channel(ch.id.clone()))));
        }
        self.fx.push(Effect::Changed(Change::Conversations));
        self.take()
    }

    pub fn discard_effects(&mut self) {
        self.fx.clear();
    }

    pub fn is_watched(&self, channel: &str, name: &str) -> bool {
        self.channel_index(channel).is_some_and(|i| {
            self.conv_settings(&Key::Channel(self.channels[i].id.clone())).highlight_usernames.iter().any(|n| n.eq_ignore_ascii_case(name))
        })
    }

    pub fn is_hidden(&self, name: &str) -> bool {
        self.shared.hidden_users.iter().any(|n| n.eq_ignore_ascii_case(name))
    }

    pub fn draft(&self, key: &Key) -> String {
        self.data.drafts.get(&key.to_string()).cloned().unwrap_or_default()
    }

    pub fn set_draft(&mut self, key: &Key, text: &str) -> Vec<Effect> {
        let id = key.to_string();
        let changed = if text.is_empty() {
            self.data.drafts.remove(&id).is_some()
        } else {
            self.data.drafts.insert(id, text.into()).as_deref() != Some(text)
        };
        if changed {
            self.fx.push(Effect::Save);
        }
        self.take()
    }

    pub fn clear(&mut self, key: &Key) -> Vec<Effect> {
        let mut both = None;
        if let Key::Channel(id) = key
            && let Some(i) = self.channel_index(id)
        {
            self.channels[i].ads.clear();
            both = Some(std::mem::take(&mut self.channels[i].both));
        }
        if let Some(c) = self.conversation_mut(key) {
            let messages = std::mem::take(&mut c.messages);
            c.cleared.extend(both.unwrap_or(messages));
            c.cleared.drain(..c.cleared.len().saturating_sub(MAX_MESSAGES));
        }
        self.fx.push(Effect::Changed(Change::Messages(key.clone())));
        self.take()
    }

    pub fn report_messages(&self, key: &Key) -> Vec<&Message> {
        let Some(conv) = self.conversation(key) else { return Vec::new() };
        let shown = match key {
            Key::Channel(id) => self.channel_index(id).map_or(&conv.messages, |i| &self.channels[i].both),
            _ => &conv.messages,
        };
        let extra = (conv.cleared.len() + shown.len()).saturating_sub(MAX_MESSAGES);
        conv.cleared.iter().chain(shown).skip(extra).collect()
    }

    pub fn info(&mut self, key: &Key, text: &str) -> Vec<Effect> {
        if let Some(c) = self.conversation_mut(key) {
            c.info = text.into();
        }
        self.fx.push(Effect::Changed(Change::Info(key.clone())));
        self.take()
    }

    pub fn dismiss_info(&mut self, key: &Key) -> Vec<Effect> {
        if let Some(c) = self.conversation_mut(key) {
            c.info.clear();
            c.error.clear();
        }
        self.fx.push(Effect::Changed(Change::Info(key.clone())));
        self.take()
    }

    pub fn set_pinned(&mut self, key: &Key, pinned: bool) -> Vec<Effect> {
        self.pin(key, pinned);
        self.take()
    }

    fn pin(&mut self, key: &Key, pinned: bool) {
        let (list, value) = match key {
            Key::Channel(id) => (&mut self.data.pinned.channels, id.clone()),
            Key::Private(n) => match self.private_index(n) {
                Some(i) => (&mut self.data.pinned.private, self.privates[i].character.clone()),
                None => return,
            },
            Key::Console => return,
        };
        list.retain(|x| !x.eq_ignore_ascii_case(&value));
        if pinned {
            list.push(value);
        }
        self.fx.push(Effect::Save);
        self.fx.push(Effect::Changed(Change::Conversations));
    }

    pub fn move_conversation(&mut self, key: &Key, to: &Key) -> Vec<Effect> {
        fn shift<T>(v: &mut Vec<T>, from: Option<usize>, to: Option<usize>) {
            if let (Some(a), Some(b)) = (from, to) {
                let item = v.remove(a);
                v.insert(b, item);
            }
        }
        match (key, to) {
            (Key::Channel(a), Key::Channel(b)) => {
                let (from, to) = (self.channel_index(a), self.channel_index(b));
                shift(&mut self.channels, from, to);
                let order: Vec<String> = self.channels.iter().map(|c| c.id.clone()).collect();
                self.data.pinned.channels.sort_by_key(|p| order.iter().position(|id| id == p));
            }
            (Key::Private(a), Key::Private(b)) => {
                let (from, to) = (self.private_index(a), self.private_index(b));
                shift(&mut self.privates, from, to);
                let order: Vec<String> = self.privates.iter().map(|p| p.character.to_lowercase()).collect();
                self.data.pinned.private.sort_by_key(|p| order.iter().position(|n| *n == p.to_lowercase()));
            }
            _ => return self.take(),
        }
        self.fx.push(Effect::Save);
        self.fx.push(Effect::Changed(Change::Conversations));
        self.take()
    }

    pub fn start_campaigns(&mut self, ids: &[String], ads: &[String], random: bool, minutes: u64, now_ms: u64, rng: &mut fastrand::Rng) -> Vec<Effect> {
        for id in ids {
            let Some(i) = self.channel_index(id).filter(|&i| self.channels[i].mode != "chat") else { continue };
            let ch = &mut self.channels[i];
            ch.campaign = Some(ads::Campaign::new(ads.to_vec(), random, minutes, now_ms, ch.next_ad_ms, rng));
            self.fx.push(Effect::Changed(Change::Info(Key::Channel(ch.id.clone()))));
        }
        self.take()
    }

    pub fn campaign_action(&mut self, id: &str, action: &str, now_ms: u64) -> Vec<Effect> {
        let Some(i) = self.channel_index(id) else { return self.take() };
        let ch = &mut self.channels[i];
        match (action, ch.campaign.as_mut()) {
            ("stop", _) => ch.campaign = None,
            ("renew", Some(c)) => c.renew(now_ms),
            ("skip", Some(c)) => c.skip(),
            _ => {}
        }
        self.fx.push(Effect::Changed(Change::Info(Key::Channel(ch.id.clone()))));
        self.take()
    }

    pub fn campaigns_running(&self) -> bool {
        self.channels.iter().any(|c| c.campaign.is_some())
    }

    pub fn ad_tick(&mut self, now_ms: u64, last_any_ms: &mut u64, rng: &mut fastrand::Rng) -> Vec<Effect> {
        for i in 0..self.channels.len() {
            let Some(mut c) = self.channels[i].campaign.take() else { continue };
            if now_ms >= c.expires_ms || c.ads.is_empty() || self.channels[i].mode == "chat" {
                let m = self.event("Automatic ad posting ended.", (now_ms / 1000) as u32);
                self.add_channel(i, m);
                self.info_changed(i);
                continue;
            }
            if self.connected && self.channels[i].joined && now_ms >= c.next_post_ms {
                self.post_campaign_ad(i, &mut c, now_ms, last_any_ms, rng);
            }
            self.channels[i].campaign = Some(c);
        }
        self.take()
    }

    fn post_campaign_ad(&mut self, i: usize, c: &mut ads::Campaign, now_ms: u64, last_any_ms: &mut u64, rng: &mut fastrand::Rng) {
        let key = Key::Channel(self.channels[i].id.clone());
        self.fx.push(Effect::Changed(Change::Info(key.clone())));
        let earliest = (*last_any_ms + ads::SPACING_MS).max(self.last_post_ms + ads::AFTER_OWN_POST_MS);
        if now_ms < earliest {
            c.next_post_ms = earliest;
            return;
        }
        let Some(text) = c.next_ad().map(str::to_string) else { return };
        let fx = self.fx.split_off(0);
        match self.send(&key, &text, true, now_ms) {
            Ok(sent) => {
                self.fx = fx;
                self.fx.extend(sent);
                if let Some(w) = self.waiting.last_mut() {
                    w.auto = true;
                }
                *last_any_ms = now_ms;
                let ch = &self.channels[i];
                c.posted(now_ms, ch.next_ad_ms, &ch.description, rng);
            }
            Err(_) => {
                self.fx = fx;
                let ch = &self.channels[i];
                if self.max_length(&key, true).is_some_and(|max| text.len() as u64 > max) {
                    c.skip();
                } else {
                    c.next_post_ms = ch.next_ad_ms.max(now_ms + 1000);
                }
            }
        }
    }

    pub fn set_view_mode(&mut self, id: &str, mode: &str) -> Vec<Effect> {
        let Some(i) = self.channel_index(id) else { return self.take() };
        let id = self.channels[i].id.clone();
        if mode == self.channels[i].mode {
            self.data.channel_modes.remove(&id);
        } else {
            self.data.channel_modes.insert(id.clone(), mode.into());
        }
        self.fx.push(Effect::Save);
        self.fx.push(Effect::Changed(Change::Messages(Key::Channel(id.clone()))));
        self.fx.push(Effect::Changed(Change::Info(Key::Channel(id))));
        self.take()
    }

    fn var_u64(&self, name: &str, default: u64) -> u64 {
        self.vars.get(name).and_then(|v| v.as_f64().map(|f| f as u64).or_else(|| v.as_str()?.parse().ok())).unwrap_or(default)
    }

    pub fn permissions(&self) -> u64 {
        self.var_u64("permissions", 0)
    }

    pub fn max_length(&self, key: &Key, ad: bool) -> Option<u64> {
        match key {
            // Console posts are slash commands.
            Key::Console => Some(self.var_u64("chat_max", 4096)),
            Key::Private(_) => Some(self.var_u64("priv_max", 50000)),
            Key::Channel(_) if ad => Some(self.var_u64("lfrp_max", 50000)),
            Key::Channel(_) => Some(self.var_u64("chat_max", 4096)),
        }
    }

    pub fn send(&mut self, key: &Key, text: &str, ad: bool, now_ms: u64) -> Result<Vec<Effect>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(self.take());
        }
        if !self.connected {
            return Err("You are not connected.".into());
        }
        if let Some(max) = self.max_length(key, ad)
            && text.len() as u64 > max
        {
            return Err(format!("Your message is too long ({} of {max} bytes).", text.len()));
        }
        let cmd = match key {
            Key::Console => return Err("You cannot chat here.".into()),
            Key::Private(n) => {
                let Some(i) = self.private_index(n) else { return Err("No such conversation.".into()) };
                let who = self.privates[i].character.clone();
                if self.character(&who).is_none_or(|c| c.status == "offline") {
                    return Err(format!("{who} is offline, you cannot send them a message right now."));
                }
                if self.is_ignored(&who) {
                    return Err(format!(
                        "You are ignoring {who}. If you would like to send them a message, please unignore them first."
                    ));
                }
                Client::Pri { recipient: who, message: text.into() }
            }
            Key::Channel(id) => {
                let Some(i) = self.channel_index(id) else { return Err("You are not in that channel.".into()) };
                if !self.channels[i].joined {
                    return Err("Rejoining this channel…".into());
                }
                let flood = self.var_u64("lfrp_flood", 600);
                let ch = &mut self.channels[i];
                if ad {
                    if now_ms < ch.next_ad_ms {
                        return Err("You must wait at least ten minutes between ad posts on this channel".into());
                    }
                    ch.next_ad_ms = now_ms + flood * 1000;
                    self.fx.push(Effect::Changed(Change::Info(key.clone())));
                    Client::Lrp { channel: ch.id.clone(), message: text.into() }
                } else {
                    Client::Msg { channel: ch.id.clone(), message: text.into() }
                }
            }
        };
        if let Some(c) = self.conversation_mut(key).filter(|c| !c.error.is_empty()) {
            c.error.clear();
            self.fx.push(Effect::Changed(Change::Info(key.clone())));
        }
        let (k, body) = if ad { (kind::AD, text) } else { message_kind(text) };
        let me = self.me.clone();
        let m = Message { pending: true, ..self.msg(k, &me, body, (now_ms / 1000) as u32) };
        self.add_to(key, m);
        if let Some(line) = self.lists_mut(key).pop().and_then(|l| l.last().cloned()) {
            let name = self.conversation(key).map(|c| c.name.clone()).unwrap_or_default();
            self.waiting.push(Waiting { post: cmd.clone(), key: key.clone(), name, line, auto: false });
        }
        self.fx.push(Effect::Send(cmd));
        self.last_post_ms = now_ms;
        Ok(self.take())
    }

    fn lists_mut(&mut self, key: &Key) -> Vec<&mut Vec<Message>> {
        match key {
            Key::Channel(id) => match self.channel_index(id) {
                Some(i) => {
                    let ch = &mut self.channels[i];
                    vec![&mut ch.conv.cleared, &mut ch.conv.messages, &mut ch.ads, &mut ch.both]
                }
                None => Vec::new(),
            },
            _ => self.conversation_mut(key).map_or_else(Vec::new, |c| vec![&mut c.cleared, &mut c.messages]),
        }
    }

    fn waited(&mut self, post: &Client) -> Option<Waiting> {
        let at = self.waiting.iter().position(|w| w.post == *post)?;
        Some(self.waiting.remove(at))
    }

    pub fn posted(&mut self, post: &Client) -> Vec<Effect> {
        if let Some(w) = self.waited(post) {
            for l in self.lists_mut(&w.key) {
                if let Some(m) = l.iter_mut().find(|m| m.seq == w.line.seq) {
                    m.pending = false;
                }
            }
            self.record(&w.key, &w.name, &w.line);
            self.fx.push(Effect::Changed(Change::Message(w.key, w.line.seq)));
        }
        self.take()
    }

    pub fn unsent(&mut self, post: &Client, now: u32) -> (Option<(Key, String, bool)>, Vec<Effect>) {
        let Some(w) = self.waited(post) else { return (None, self.take()) };
        for l in self.lists_mut(&w.key) {
            l.retain(|m| m.seq != w.line.seq);
        }
        self.fx.push(Effect::Changed(Change::Messages(w.key.clone())));
        if w.auto {
            let m = self.event("Automatic ad not posted.", now);
            self.add_to(&w.key, m);
            return (None, self.take());
        }
        let back = match w.post {
            Client::Lrp { message, .. } => Some((w.key, message, true)),
            Client::Pri { message, .. } | Client::Msg { message, .. } => Some((w.key, message, false)),
            _ => None,
        };
        (back, self.take())
    }

    pub fn waiting_posts(&self) -> Vec<Client> {
        self.waiting.iter().map(|w| w.post.clone()).collect()
    }
}

fn list(channels: Vec<ChannelEntry>, rooms: bool) -> Vec<ListItem> {
    channels
        .into_iter()
        .map(|c| ListItem {
            id: c.name.to_lowercase(),
            name: if rooms { decode_html(&c.title) } else { c.name },
            members: c.characters,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn lower_matches_to_lowercase() {
        for name in ["Tester", "ALT character", "Ünïcode Näme", &"X".repeat(80), ""] {
            assert_eq!(super::lower(name, str::to_string), name.to_lowercase());
        }
    }

    use super::*;
    use crate::proto::Server;

    fn parse(s: &str) -> Server {
        Server::parse(s).unwrap()
    }

    #[test]
    fn server_variables_are_read_as_fserv_sends_them() {
        let mut s = State::new("Me", CharacterData::default());
        assert_eq!(s.max_length(&Key::Channel("x".into()), false), Some(4096));
        s.apply(parse(r#"VAR {"variable":"chat_max","value":2000.0}"#), 1);
        s.apply(parse(r#"VAR {"variable":"permissions","value":"35868"}"#), 1);
        assert_eq!((s.max_length(&Key::Channel("x".into()), false), s.permissions()), (Some(2000), 35868));
    }

    #[test]
    fn pinned_private_conversations_reopen_without_prefetch() {
        let mut data = CharacterData::default();
        data.pinned.private = vec!["Pal".into()];
        let mut s = State::new("Me", data);
        s.connecting();
        let fx = s.connected(false, 0);
        assert!(fx.contains(&Effect::Opened(Key::Private("pal".into()))));
        assert!(fx.contains(&Effect::Send(Client::Cha)) && fx.contains(&Effect::Send(Client::Ors)), "the channel lists are fetched quietly");
        assert!(!fx.iter().any(|e| matches!(e, Effect::Prefetch(_))));
    }

    #[test]
    fn auto_pinned_private_conversations_keep_their_effects() {
        let mut s = connected_state();
        s.settings.auto_pin_pms = true;
        let fx = s.apply(parse(r#"PRI {"character":"Pal","message":"hi"}"#), 2);
        assert!(fx.contains(&Effect::Opened(Key::Private("pal".into()))) && fx.contains(&Effect::Save) && fx.contains(&Effect::Prefetch("Pal".into())));
        s.close(&Key::Private("pal".into()));
        s.apply(parse(r#"PRI {"character":"Pal","message":"again"}"#), 3);
        assert_eq!(s.data.pinned.private, ["Pal"]);
        s.settings.typing_opens_tab = true;
        s.apply(parse(r#"TPN {"character":"Typer","status":"typing"}"#), 4);
        assert_eq!(s.data.pinned.private, ["Pal"], "typing alone doesn't pin");
        s.apply(parse(r#"PRI {"character":"Typer","message":"hi"}"#), 5);
        assert_eq!(s.data.pinned.private, ["Pal", "Typer"], "a tab typing opened is pinned at the first message");
    }

    fn connected_state() -> State {
        let mut s = State::new("Me", CharacterData::default());
        s.connecting();
        s.apply(parse(r#"NLN {"identity":"Me","gender":"Female","status":"online"}"#), 1);
        s.connected(false, 0);
        s.apply(parse(r#"JCH {"channel":"Frontpage","character":{"identity":"Me"},"title":"Frontpage"}"#), 1);
        s.apply(parse(r#"ICH {"users":[{"identity":"Me"},{"identity":"bob"},{"identity":"Al"}],"channel":"Frontpage","mode":"both"}"#), 1);
        s
    }

    fn logs(fx: &[Effect]) -> Vec<&Record> {
        fx.iter().filter_map(|e| if let Effect::Log { record, .. } = e { Some(record) } else { None }).collect()
    }

    #[test]
    fn decodes_entities_once() {
        assert_eq!(decode_html("a &lt;b&gt; &amp;lt; &quot;&#39; &x"), "a <b> &lt; \"' &x");
    }

    #[test]
    fn me_and_warn_conversion_matches_f_chat() {
        assert_eq!(message_kind("/me waves"), (kind::ACTION, " waves"));
        assert_eq!(message_kind("/me's hat"), (kind::ACTION, "'s hat"));
        assert_eq!(message_kind("/meow"), (kind::MESSAGE, "/meow"));

        let mut s = connected_state();
        s.apply(parse(r#"COL {"channel":"Frontpage","oplist":["","bob"]}"#), 1);
        s.apply(parse(r#"ICH {"users":[{"identity":"bob"},{"identity":"Al"}],"channel":"Frontpage","mode":"both"}"#), 1);
        let fx = s.apply(parse(r#"MSG {"character":"bob","message":"/warn stop that","channel":"Frontpage"}"#), 2);
        assert!(logs(&fx).is_empty(), "warnings are not logged");
        let fx = s.apply(parse(r#"MSG {"character":"Al","message":"/warn me too","channel":"Frontpage"}"#), 3);
        assert_eq!(logs(&fx)[0].text, "/warn me too");
        let msgs = s.messages(&Key::Channel("frontpage".into()));
        assert!(msgs.iter().any(|m| m.kind == kind::WARN && &*m.text == "stop that"));
    }

    #[test]
    fn any_unicode_text_is_handled_without_panicking() {
        let tricky = [
            "1234\u{3164}x", "\u{3164}\u{3164}\u{3164}", "/warn\u{3164}x", "/warn", "/warn😀 stop", "/wa😀rn",
            "/me", "/me😀", "/me 😀", "é/me", "😀", "/", "&", "&amp", "&#39", "", " ", "/meow", "/warning",
        ];
        let mut s = connected_state();
        s.apply(parse(r#"COL {"channel":"Frontpage","oplist":["","bob"]}"#), 1);
        s.apply(parse(r#"ICH {"users":[{"identity":"bob"}],"channel":"Frontpage","mode":"both"}"#), 1);
        for (n, t) in tricky.iter().enumerate() {
            let j = serde_json::to_string(t).unwrap();
            for frame in [
                format!(r#"MSG {{"character":"bob","message":{j},"channel":"Frontpage"}}"#),
                format!(r#"LRP {{"character":"bob","message":{j},"channel":"Frontpage"}}"#),
                format!(r#"PRI {{"character":"bob","message":{j}}}"#),
                format!(r#"STA {{"status":"away","character":"bob","statusmsg":{j}}}"#),
                format!(r#"SYS {{"message":{j}}}"#),
            ] {
                s.apply(parse(&frame), n as u32);
            }
            let _ = crate::slash::is_command(t);
            let _ = crate::slash::parse(&s, &Key::Channel("frontpage".into()), &format!("/{t}"));
            let _ = crate::slash::parse(&s, &Key::Console, &format!("/status away {t}"));
            let _ = s.send(&Key::Channel("frontpage".into()), t, false, 0);
        }
        assert!(s.channels[0].conv.messages.iter().any(|m| m.kind == kind::WARN && &*m.text == " stop"));
    }

    #[test]
    fn members_sort_ops_rank_friends_name() {
        let mut s = connected_state();
        s.set_relations(Some(vec!["Zed".into()]), Some(vec!["Al".into()]));
        s.apply(parse(r#"COL {"channel":"Frontpage","oplist":["Owner","Op"]}"#), 1);
        for who in ["Zed", "Op", "Owner", "aaa"] {
            s.apply(parse(&format!(r#"JCH {{"channel":"Frontpage","character":{{"identity":"{who}"}},"title":"Frontpage"}}"#)), 1);
        }
        s.apply(parse(r#"AOP {"character":"aaa"}"#), 1);
        let names: Vec<_> = s.channels[0].members.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["aaa", "Owner", "Op", "Zed", "Al", "bob", "Me"]);
    }

    #[test]
    fn a_new_owner_is_crowned_and_the_old_one_isnt() {
        let mut s = connected_state();
        let rank = |s: &State, n: &str| s.channels[0].members.iter().find(|m| m.name == n).unwrap().rank;
        s.apply(parse(r#"COL {"channel":"Frontpage","oplist":["Al"]}"#), 1);
        assert_eq!(rank(&s, "Al"), Rank::Owner);
        s.apply(parse(r#"COL {"channel":"Frontpage","oplist":["bob","Al"]}"#), 2);
        s.apply(parse(r#"CSO {"channel":"Frontpage","character":"bob"}"#), 2);
        s.apply(parse(r#"COA {"channel":"Frontpage","character":"bob"}"#), 2);
        assert_eq!((rank(&s, "bob"), rank(&s, "Al")), (Rank::Owner, Rank::Op));
        s.apply(parse(r#"COL {"channel":"Frontpage","oplist":["bob"]}"#), 3);
        s.apply(parse(r#"COR {"channel":"Frontpage","character":"Al"}"#), 3);
        assert_eq!(rank(&s, "Al"), Rank::Member);
    }

    #[test]
    fn highlight_words_match_whole_words_in_any_script() {
        let re = highlight_regex("кот|café|bob").unwrap();
        assert!(re.is_match("Мой кот спит") && re.is_match("at the Café.") && re.is_match("hi @Bob!"));
        assert!(!re.is_match("котик") && !re.is_match("cafés") && !re.is_match("bobby"));
        let re = highlight_regex(r"\-Bella\-|c\+\+|:3|bob").unwrap();
        assert!(re.is_match("hello -Bella-!") && re.is_match("i like c++ a lot") && re.is_match("hi :3") && re.is_match("Bob's"));
        assert!(!re.is_match("Bella") && !re.is_match("c++11") && !re.is_match("at 10:30") && !re.is_match("bobby"));
    }

    #[test]
    fn rolls_show_whole_numbers_and_fractions() {
        let mut s = connected_state();
        for frame in [
            r#"RLL {"type":"dice","message":"","character":"bob","channel":"Frontpage","rolls":["1d6","2"],"results":[4,2],"endresult":6}"#,
            r#"RLL {"type":"dice","message":"","character":"bob","channel":"Frontpage","rolls":["1d6","0.5"],"results":[4,0.5],"endresult":4.5}"#,
        ] {
            s.apply(parse(frame), 1);
        }
        let shown: Vec<&str> = s.channels[0].conv.messages.iter().rev().take(2).map(|m| &*m.text).collect();
        assert_eq!(shown, ["rolls 1d6+0.5: 4+0.5 = 4.5", "rolls 1d6+2: 4+2 = 6"]);
    }

    #[test]
    fn highlights_notify_mention_and_log() {
        let mut s = connected_state();
        s.settings.highlight_words = vec!["cake".into()];
        s.focused = false;
        let fx = s.apply(parse(r#"MSG {"character":"bob","message":"who wants CAKE?","channel":"Frontpage"}"#), 5);
        assert!(fx.iter().any(|e| matches!(e, Effect::Notify { sound: Sound::Attention, .. })));
        assert_eq!(s.channels[0].conv.unread, Unread::Mention);
        assert!(s.channels[0].conv.messages.last().unwrap().highlight);
        assert_eq!(logs(&fx).len(), 2, "channel line + console event");
        s.channels[0].conv.unread = Unread::None;
        let fx = s.apply(parse(r#"MSG {"character":"bob","message":"cakes","channel":"Frontpage"}"#), 6);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Notify { .. })));
        assert_eq!(s.channels[0].conv.unread, Unread::Unread);
        assert!(!s.has_unread_private(), "unread channels don't mark the tab");
        s.apply(parse(r#"STA {"status":"dnd","character":"Me","statusmsg":""}"#), 7);
        let fx = s.apply(parse(r#"MSG {"character":"bob","message":"hi Me","channel":"Frontpage"}"#), 8);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Notify { .. })));
        assert_eq!(s.channels[0].conv.unread, Unread::Mention);
        let id = s.channels[0].id.clone();
        s.shared.channels.entry(id.clone()).or_default().highlight_usernames.push("Eve".into());
        s.apply(parse(r#"MSG {"character":"EVE","message":"plain","channel":"Frontpage"}"#), 9);
        assert!(s.channels[0].conv.messages.last().unwrap().highlight);
        s.data.channel_overrides.insert(id, serde_json::json!({ "highlight_usernames": [] }).as_object().unwrap().clone());
        s.apply(parse(r#"MSG {"character":"Eve","message":"plain","channel":"Frontpage"}"#), 10);
        assert!(!s.channels[0].conv.messages.last().unwrap().highlight);
    }

    #[test]
    fn private_messages_open_log_and_ignore() {
        let mut s = connected_state();
        s.focused = false;
        let fx = s.apply(parse(r#"PRI {"character":"Bob","message":"/me waves &amp; smiles"}"#), 9);
        assert!(fx.contains(&Effect::Opened(Key::Private("bob".into()))) && fx.contains(&Effect::Prefetch("Bob".into())));
        assert_eq!(logs(&fx)[0], &Record { time: 9, kind: kind::ACTION, sender: "Bob".into(), text: " waves & smiles".into() });
        assert_eq!(s.privates[0].conv.unread, Unread::Mention);
        assert_eq!(s.data.recent_private, ["Bob"]);

        s.apply(parse(r#"IGN {"action":"add","character":"Eve"}"#), 10);
        let fx = s.apply(parse(r#"PRI {"character":"Eve","message":"hi"}"#), 11);
        assert_eq!(fx, [Effect::Send(Client::Ign { action: "notify", character: "Eve".into() })]);

        s.apply(parse(r#"TPN {"character":"Stranger","status":"clear"}"#), 12);
        assert_eq!(s.privates.len(), 1);
        s.settings.typing_opens_tab = false;
        s.apply(parse(r#"TPN {"character":"Stranger","status":"typing"}"#), 13);
        assert_eq!(s.privates.len(), 1);
        s.settings.typing_opens_tab = true;
        s.apply(parse(r#"TPN {"character":"Eve","status":"typing"}"#), 14);
        assert_eq!(s.privates.len(), 1, "ignored characters never open tabs");
        let fx = s.apply(parse(r#"TPN {"character":"Stranger","status":"typing"}"#), 15);
        if cfg!(feature = "typing-opens-pm") {
            assert!(fx.contains(&Effect::Opened(Key::Private("stranger".into()))));
            assert_eq!(s.privates[1].typing, "typing");
        } else {
            assert_eq!(s.privates.len(), 1, "without the feature, typing never opens a tab");
        }
    }

    #[test]
    fn each_log_switch_covers_only_what_it_names() {
        let mut s = connected_state();
        let logged = |fx: Vec<Effect>| fx.iter().any(|e| matches!(e, Effect::Log { .. }));
        let msg = || parse(r#"MSG {"character":"bob","message":"hi","channel":"Frontpage"}"#);
        let pri = || parse(r#"PRI {"character":"bob","message":"hi"}"#);
        s.settings.log_private = false;
        assert!(logged(s.apply(msg(), 2)));
        assert!(!logged(s.apply(pri(), 3)));
        s.settings.log_private = true;
        s.settings.log_channels = false;
        assert!(!logged(s.apply(msg(), 4)));
        assert!(logged(s.apply(pri(), 5)));
    }

    #[test]
    fn sends_are_validated_shown_at_once_and_logged_once_posted() {
        let mut s = connected_state();
        s.vars.insert("lfrp_flood".into(), serde_json::json!(600));
        s.settings.log_ads = true;
        let key = Key::Channel("frontpage".into());
        let fx = s.send(&key, "an ad", true, 1_000).unwrap();
        let Some(Effect::Send(cmd)) = fx.iter().find(|e| matches!(e, Effect::Send(_))) else { panic!() };
        let logged = |fx: &[Effect]| fx.iter().any(|e| matches!(e, Effect::Log { .. }));
        assert!(!logged(&fx), "not logged before the server has it");
        let ad = s.channels[0].ads.last().unwrap();
        assert!(&*ad.text == "an ad" && ad.pending && s.channels[0].both.last().unwrap().pending, "shown at once, waiting");
        assert!(s.ad_log.lock().unwrap().get("Me").is_none(), "not in the ad log yet");
        let fx = s.posted(cmd);
        let ad = s.channels[0].ads.last().unwrap();
        assert!(&*ad.text == "an ad" && !ad.pending && ad.time == 1 && !s.channels[0].both.last().unwrap().pending);
        assert!(logged(&fx) && fx.contains(&Effect::Changed(Change::Message(key.clone(), ad.seq))), "{fx:?}");
        assert_eq!(s.channels[0].ads.iter().filter(|m| &*m.text == "an ad").count(), 1, "the same line, not a second one");
        assert!(s.ad_log.lock().unwrap().get("Me").is_some());
        assert!(s.send(&key, "again", true, 2_000).unwrap_err().contains("ten minutes"));
        assert!(s.send(&key, "later", true, 601_000).is_ok());

        s.apply(parse(r#"PRI {"character":"bob","message":"hi"}"#), 3);
        s.apply(parse(r#"FLN {"character":"bob"}"#), 4);
        assert!(s.send(&Key::Private("bob".into()), "hello?", false, 0).unwrap_err().contains("offline"));
        s.disconnected();
        assert!(s.send(&key, "x", false, 0).is_err());
    }

    #[test]
    fn waiting_posts_confirm_in_order_and_go_when_unsent() {
        let mut s = connected_state();
        s.apply(parse(r#"NLN {"identity":"bob","gender":"Male","status":"online"}"#), 2);
        s.apply(parse(r#"PRI {"character":"bob","message":"hi"}"#), 3);
        let bob = Key::Private("bob".into());
        let ch = Key::Channel("frontpage".into());
        let cmd = |fx: Vec<Effect>| fx.into_iter().find_map(|e| if let Effect::Send(c) = e { Some(c) } else { None }).unwrap();
        let one = cmd(s.send(&bob, "same", false, 4_000).unwrap());
        let two = cmd(s.send(&bob, "same", false, 5_000).unwrap());
        let waves = cmd(s.send(&ch.clone(), "/me waves", false, 5_000).unwrap());
        let pending = |s: &State, k: &Key| s.messages(k).iter().filter(|m| m.pending).map(|m| m.time).collect::<Vec<_>>();
        assert_eq!(pending(&s, &bob), [4, 5]);
        s.posted(&one);
        assert_eq!(pending(&s, &bob), [5], "the oldest waiting one is answered first");
        let (back, fx) = s.unsent(&two, 6);
        assert!(back == Some((bob.clone(), "same".into(), false)) && fx.contains(&Effect::Changed(Change::Messages(bob.clone()))));
        assert_eq!(pending(&s, &ch), [5]);
        let (back, fx) = s.unsent(&waves, 6);
        assert!(back == Some((ch.clone(), "/me waves".into(), false)) && fx.contains(&Effect::Changed(Change::Messages(ch.clone()))));
        assert!(pending(&s, &bob).is_empty() && pending(&s, &ch.clone()).is_empty());
        assert_eq!(s.messages(&bob).iter().filter(|m| &*m.text == "same").count(), 1, "the answered one stays");
        assert!(!s.channels[0].both.iter().any(|m| &*m.text == "waves"));
    }

    #[test]
    fn reconnect_restores_status_rejoins_and_keeps_buffers() {
        let mut s = connected_state();
        s.apply(parse(r#"MSG {"character":"bob","message":"before","channel":"Frontpage"}"#), 2);
        s.apply(parse(r#"STA {"status":"looking","character":"Me","statusmsg":"hi"}"#), 3);
        let fx = s.connecting();
        assert!(fx.contains(&Effect::Changed(Change::Members("frontpage".into()))), "member views must clear");
        s.disconnected(); // first reconnect attempt fails
        s.connecting();
        assert!(!s.channels[0].joined && s.channels[0].members.is_empty());
        assert!(s.send(&Key::Channel("frontpage".into()), "x", false, 0).is_err());
        s.apply(parse(r#"NLN {"identity":"Me","gender":"Female","status":"online"}"#), 4);
        let fx = s.connected(true, 0);
        assert!(fx.contains(&Effect::Send(Client::Sta { status: "looking".into(), statusmsg: "hi".into() })));
        assert!(fx.contains(&Effect::JoinQueue(vec!["frontpage".into()])));
        assert!(fx.contains(&Effect::Send(Client::Cha)) && fx.contains(&Effect::Send(Client::Ors)), "the channel lists' counts start over");
        let fx = s.apply(parse(r#"JCH {"channel":"Frontpage","character":{"identity":"Me"},"title":"Frontpage"}"#), 5);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Opened(_))), "buffer kept, no backlog reload");
        assert!(s.channels[0].joined && s.channels[0].conv.messages.iter().any(|m| &*m.text == "before"));
    }

    #[test]
    fn own_status_is_what_the_server_holds() {
        let mut s = connected_state();
        s.apply(parse(r#"STA {"status":"looking","character":"Me","statusmsg":"hi"}"#), 2);
        assert!(s.own_status_is("looking", "hi"));
        assert!(!s.own_status_is("looking", "ho") && !s.own_status_is("away", "hi"));
    }

    #[test]
    fn idle_keeps_the_message_and_restores_after_the_flood_time() {
        let sta = |status: &str, msg: &str| Effect::Send(Client::Sta { status: status.into(), statusmsg: msg.into() });
        let mut s = connected_state();
        s.apply(parse(r#"STA {"status":"looking","character":"Me","statusmsg":"hi"}"#), 2);
        assert!(s.go_idle(false, 1000).is_empty(), "off by default");
        s.settings.idle_minutes = 10;
        assert!(s.go_idle(true, 1000).is_empty(), "not while a status timer runs");
        assert_eq!(s.go_idle(false, 1000), vec![sta("idle", "hi")]);
        s.apply(parse(r#"STA {"status":"idle","character":"Me","statusmsg":"hi"}"#), 3);
        s.back_from_idle();
        assert!(s.idle_tick(6999).is_empty(), "waits out sta_flood (5 s) plus a second");
        assert_eq!(s.idle_tick(7000), vec![sta("looking", "hi")]);
        assert!(s.idle_tick(8000).is_empty());

        s.settings.idle_with_timer = true;
        s.apply(parse(r#"STA {"status":"looking","character":"Me","statusmsg":"hi"}"#), 4);
        s.go_idle(true, 10_000);
        assert!(s.status_timer_expired().is_empty());
        s.back_from_idle();
        assert_eq!(s.idle_tick(20_000), vec![sta("online", "")]);

        s.apply(parse(r#"STA {"status":"dnd","character":"Me","statusmsg":""}"#), 5);
        assert!(s.go_idle(false, 30_000).is_empty());
        s.apply(parse(r#"STA {"status":"away","character":"Me","statusmsg":""}"#), 6);
        s.go_idle(false, 30_000);
        s.apply(parse(r#"STA {"status":"busy","character":"Me","statusmsg":""}"#), 7);
        s.back_from_idle();
        assert!(s.idle_tick(60_000).is_empty());
    }

    #[test]
    fn idle_outlasts_a_reconnect() {
        let sta = |status: &str, msg: &str| Effect::Send(Client::Sta { status: status.into(), statusmsg: msg.into() });
        let mut s = connected_state();
        s.settings.idle_minutes = 10;
        s.apply(parse(r#"STA {"status":"away","character":"Me","statusmsg":"afk"}"#), 2);
        s.go_idle(false, 1000);
        s.apply(parse(r#"STA {"status":"idle","character":"Me","statusmsg":"afk"}"#), 3);
        s.connecting();
        let fx = s.connected(true, 0);
        assert!(fx.contains(&sta("idle", "afk")) && !fx.contains(&sta("away", "afk")), "still away: Idle again");
        s.connecting();
        s.back_from_idle();
        let fx = s.connected(true, 0);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Send(Client::Sta { .. }))), "back: the tick restores");
        assert_eq!(s.idle_tick(60_000), vec![sta("away", "afk")]);
    }

    #[test]
    fn a_status_picked_while_down_ends_idle() {
        let sta = |status: &str, msg: &str| Effect::Send(Client::Sta { status: status.into(), statusmsg: msg.into() });
        let mut s = connected_state();
        s.settings.idle_minutes = 10;
        s.go_idle(false, 1000);
        s.apply(parse(r#"STA {"status":"idle","character":"Me","statusmsg":""}"#), 3);
        s.disconnected();
        s.back_from_idle();
        s.want_status("busy".into(), "meeting".into());
        s.connecting();
        assert!(s.connected(true, 600_000).contains(&sta("busy", "meeting")));
        assert!(s.idle_tick(700_000).is_empty());
    }

    #[test]
    fn a_refused_status_isnt_sent_at_the_next_login() {
        let mut s = connected_state();
        s.want_status("looking".into(), String::new());
        s.apply(parse(r#"STA {"status":"looking","character":"Me","statusmsg":""}"#), 2);
        s.want_status("busy".into(), "x".into());
        s.apply(parse(r#"ERR {"number":14,"message":"too fast"}"#), 3);
        s.connecting();
        assert!(s.connected(true, 0).contains(&Effect::Send(Client::Sta { status: "looking".into(), statusmsg: String::new() })));
    }

    #[test]
    fn pinned_conversations_open_at_a_first_login_after_a_failed_attempt() {
        let mut data = CharacterData::default();
        data.pinned.private = vec!["pal".into()];
        data.pinned.channels = vec!["frontpage".into()];
        let mut s = State::new("Me", data);
        s.connecting();
        s.disconnected();
        s.connecting();
        assert!(s.connected(false, 0).contains(&Effect::JoinQueue(vec!["frontpage".into()])));
        assert_eq!(s.privates.len(), 1);
        s.apply(parse(r#"NLN {"identity":"Pal","gender":"Male","status":"online"}"#), 1);
        assert_eq!((&*s.privates[0].conv.name, &*s.data.pinned.private[0]), ("Pal", "Pal"), "the server's spelling");
    }

    #[test]
    fn my_message_keeps_their_typing_mark() {
        let mut s = connected_state();
        s.apply(parse(r#"NLN {"identity":"bob","gender":"Male","status":"online"}"#), 2);
        s.apply(parse(r#"PRI {"character":"bob","message":"hi"}"#), 3);
        s.apply(parse(r#"TPN {"character":"bob","status":"typing"}"#), 4);
        s.send(&Key::Private("bob".into()), "yo", false, 5000).unwrap();
        assert_eq!(s.privates[0].typing, "typing");
    }

    #[test]
    fn back_right_after_a_reconnect_waits_out_the_idle_it_resent() {
        let sta = |status: &str, msg: &str| Effect::Send(Client::Sta { status: status.into(), statusmsg: msg.into() });
        let mut s = connected_state();
        s.settings.idle_minutes = 10;
        s.apply(parse(r#"STA {"status":"away","character":"Me","statusmsg":"afk"}"#), 2);
        s.go_idle(false, 1000);
        s.connecting();
        assert!(s.connected(true, 600_000).contains(&sta("idle", "afk")));
        s.back_from_idle();
        assert!(s.idle_tick(602_000).is_empty(), "the server would refuse a status this soon");
        assert_eq!(s.idle_tick(606_000), vec![sta("away", "afk")]);
    }

    #[test]
    fn a_status_sent_into_a_dead_connection_is_the_one_restored() {
        let sta = |status: &str, msg: &str| Effect::Send(Client::Sta { status: status.into(), statusmsg: msg.into() });
        let mut s = connected_state();
        s.settings.idle_minutes = 10;
        s.apply(parse(r#"STA {"status":"looking","character":"Me","statusmsg":"hi"}"#), 2);
        s.go_idle(false, 1000);
        s.apply(parse(r#"STA {"status":"idle","character":"Me","statusmsg":"hi"}"#), 3);
        s.back_from_idle();
        assert_eq!(s.idle_tick(60_000), vec![sta("looking", "hi")]);
        s.connecting();
        assert!(s.connected(true, 0).contains(&sta("looking", "hi")), "not stuck at Idle");

        s.apply(parse(r#"STA {"status":"looking","character":"Me","statusmsg":"hi"}"#), 4);
        s.want_status("away".into(), "brb".into());
        s.apply(parse(r#"STA {"status":"away","character":"Me","statusmsg":"brb"}"#), 5);
        assert_eq!(s.status_timer_expired(), vec![sta("online", "")]);
        s.connecting();
        assert!(!s.connected(true, 0).iter().any(|e| matches!(e, Effect::Send(Client::Sta { .. }))), "the reset holds: plain online needs no STA");

        s.connecting();
        assert!(s.want_status("busy".into(), "".into()).is_empty(), "kept for the reconnect");
        assert!(s.connected(true, 0).contains(&sta("busy", "")));
    }

    #[test]
    fn closing_a_channel_that_failed_to_rejoin_removes_it_locally() {
        let mut s = connected_state();
        s.connecting();
        s.connected(true, 0);
        s.rejoin_timed_out();
        assert!(s.channels[0].conv.error.starts_with("Could not rejoin"));
        let fx = s.close(&Key::Channel("frontpage".into()));
        assert!(s.channels.is_empty());
        assert!(!fx.iter().any(|e| matches!(e, Effect::Send(_))), "nothing to leave on the server");
        let fx = s.apply(parse(r#"JCH {"channel":"Frontpage","character":{"identity":"Me"},"title":"Frontpage"}"#), 2);
        assert_eq!(s.channels.len(), 1, "a later join of the user's own stays");
        assert!(!fx.iter().any(|e| matches!(e, Effect::Send(Client::Lch { .. }))));
    }

    #[test]
    fn a_channel_closed_while_disconnected_stays_closed_and_can_be_joined_again() {
        let jch = || parse(r#"JCH {"channel":"Frontpage","character":{"identity":"Me"},"title":"Frontpage"}"#);
        let mut s = connected_state();
        s.disconnected();
        let fx = s.close(&Key::Channel("frontpage".into()));
        assert!(s.channels.is_empty());
        assert!(!fx.iter().any(|e| matches!(e, Effect::Send(_))));
        s.connecting();
        s.apply(parse(r#"NLN {"identity":"Me","gender":"Female","status":"online"}"#), 2);
        let fx = s.connected(true, 0);
        assert!(!fx.iter().any(|e| matches!(e, Effect::JoinQueue(_))), "not rejoined");
        let fx = s.apply(jch(), 3);
        assert_eq!(s.channels.len(), 1);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Send(Client::Lch { .. }))));

        s.connecting();
        s.close(&Key::Channel("frontpage".into()));
        let fx = s.connected(true, 0);
        assert!(!fx.iter().any(|e| matches!(e, Effect::JoinQueue(_))), "closed between connecting and login");

        let mut s = connected_state();
        s.connecting();
        s.connected(true, 0);
        s.close(&Key::Channel("frontpage".into()));
        let fx = s.apply(jch(), 4);
        assert!(s.channels.is_empty());
        assert_eq!(fx, [Effect::Send(Client::Lch { channel: "Frontpage".into() })], "a rejoin answered after its close is left");
    }

    #[test]
    fn errors_clear_when_leaving_or_sending_and_ignored_users_stay_quiet() {
        let mut s = connected_state();
        let ch = Key::Channel("frontpage".into());
        s.select(ch.clone());
        s.apply(parse(r#"ERR {"number":28,"message":"nope"}"#), 1);
        assert_eq!(s.conversation(&ch).unwrap().error, "nope");
        s.send(&ch, "hi", false, 0).unwrap();
        assert_eq!(s.conversation(&ch).unwrap().error, "");
        s.apply(parse(r#"ERR {"number":28,"message":"nope"}"#), 2);
        s.select(Key::Console);
        assert_eq!(s.conversation(&ch).unwrap().error, "", "cleared on leaving, like F-Chat 3.0");

        s.apply(parse(r#"IGN {"action":"add","character":"Eve"}"#), 3);
        assert!(s.apply(parse(r#"CIU {"sender":"Eve","title":"Trap","name":"ADH-1"}"#), 4).is_empty());
        s.apply(parse(r#"PRI {"character":"Bob","message":"hi"}"#), 5);
        let fx = s.apply(parse(r#"RLL {"type":"dice","message":"","character":"Me","recipient":"Bob","rolls":["1d6"],"results":[3],"endresult":3}"#), 6);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Send(Client::Ign { .. }))));
    }

    #[test]
    fn ignore_notices_go_to_the_console_and_that_pm_only() {
        let mut s = connected_state();
        let ch = Key::Channel("frontpage".into());
        s.select(ch.clone());
        s.apply(parse(r#"PRI {"character":"Bob","message":"hi"}"#), 1);
        let (console, pm, chan) = (|s: &State| s.console.messages.len(), |s: &State| s.conversation(&Key::Private("bob".into())).unwrap().messages.len(), |s: &State| s.conversation(&Key::Channel("frontpage".into())).unwrap().messages.len());
        let before = (console(&s), pm(&s), chan(&s));
        s.apply(parse(r#"IGN {"action":"add","character":"Bob"}"#), 2);
        assert_eq!((console(&s), pm(&s), chan(&s)), (before.0 + 1, before.1 + 1, before.2));
        assert_eq!(s.conversation(&ch).unwrap().info, "");
    }

    #[test]
    fn broadcasts_show_everywhere_without_logs_or_unread() {
        let mut s = connected_state();
        s.settings.log_ads = true;
        let (ch, pm) = (Key::Channel("frontpage".into()), Key::Private("bob".into()));
        s.apply(parse(r#"PRI {"character":"Bob","message":"hi"}"#), 1);
        s.select(pm.clone());
        s.select(Key::Console);
        let bro = r#"BRO {"message":"[b]Broadcast from Staff:[/b] restarting","character":"Staff"}"#;
        let fx = s.apply(parse(bro), 2);
        let keys: Vec<_> = fx.iter().filter_map(|e| if let Effect::Log { key, .. } = e { Some(key.as_str()) } else { None }).collect();
        assert!(keys.iter().all(|k| *k == logs::CONSOLE_KEY), "{keys:?}");
        let shown = |s: &State, k: &Key| s.messages(k).iter().filter(|m| m.kind == kind::BCAST).count();
        assert_eq!((shown(&s, &Key::Console), shown(&s, &ch), shown(&s, &pm)), (1, 1, 1));
        for k in [&ch, &pm] {
            assert_eq!(s.conversation(k).unwrap().unread, Unread::None);
        }
        let i = s.channel_index("frontpage").unwrap();
        assert_eq!(s.channels[i].ads.iter().filter(|m| m.kind == kind::BCAST).count(), 1, "the ads-only view has it too");

        s.settings.broadcasts_console_only = true;
        s.apply(parse(bro), 3);
        assert_eq!((shown(&s, &Key::Console), shown(&s, &ch), shown(&s, &pm)), (2, 1, 1));
    }

    #[test]
    fn drafts_are_kept_per_conversation_and_dropped_when_empty() {
        let mut s = connected_state();
        let (ch, pm) = (Key::Channel("frontpage".into()), Key::Private("bob".into()));
        assert_eq!(s.set_draft(&ch, "half a th"), [Effect::Save]);
        assert!(s.set_draft(&ch, "half a th").is_empty(), "unchanged text isn't saved again");
        s.set_draft(&pm, "hey");
        assert_eq!((s.draft(&ch), s.draft(&pm)), ("half a th".into(), "hey".into()));
        assert_eq!(s.set_draft(&ch, ""), [Effect::Save]);
        assert!(!s.data.drafts.contains_key("#frontpage"));
    }

    #[test]
    fn hidden_genders_ads_only_reach_the_ad_log() {
        let mut s = connected_state();
        let key = Key::Channel("frontpage".into());
        s.settings.log_ads = true;
        s.settings.hidden_ad_genders = vec!["male".into()];
        for (n, g) in ["Bob", "Al", "Cy"].iter().zip(["Male", "Female", "Male"]) {
            s.apply(parse(&format!(r#"NLN {{"identity":"{n}","gender":"{g}","status":"online"}}"#)), 1);
        }
        s.bookmarks.insert("cy".into());
        let mut fx = Vec::new();
        for n in ["Bob", "Al", "Cy"] {
            fx.extend(s.apply(parse(&format!(r#"LRP {{"character":"{n}","message":"ad","channel":"Frontpage"}}"#)), 2));
        }
        let shown: Vec<_> = s.messages(&key).iter().map(|m| m.sender.clone()).collect();
        assert_eq!(shown, ["Al", "Cy"], "a bookmark's ad shows");
        assert_eq!(logs(&fx).len(), 2);
        assert_eq!(s.ad_log.lock().unwrap().get("bob").unwrap().len(), 1);
    }

    #[test]
    fn both_view_merges_chat_and_ads_without_duplicate_events() {
        let mut s = connected_state();
        let key = Key::Channel("frontpage".into());
        s.settings.join_messages = true;
        s.apply(parse(r#"LRP {"character":"bob","message":"ad 1","channel":"Frontpage"}"#), 1);
        s.apply(parse(r#"JCH {"channel":"Frontpage","character":{"identity":"New"},"title":"Frontpage"}"#), 2);
        s.apply(parse(r#"MSG {"character":"bob","message":"chat 1","channel":"Frontpage"}"#), 3);
        let texts: Vec<_> = s.messages(&key).iter().map(|m| m.text.to_string()).collect();
        assert_eq!(texts, ["ad 1", "[user]New[/user] has joined the channel.", "chat 1"]);
        s.set_view_mode("frontpage", "ads");
        assert_eq!(s.messages(&key).len(), 2);
        s.prepend_backlog(&key, vec![Record { time: 0, kind: kind::MESSAGE, sender: "old".into(), text: "older".into() }]);
        s.set_view_mode("frontpage", "both");
        assert_eq!(s.messages(&key)[0].text.to_string(), "older");
    }

    #[test]
    fn a_logout_leaves_the_channels_with_their_leave_lines() {
        let mut s = connected_state();
        s.settings.join_messages = true;
        s.apply(parse(r#"JCH {"channel":"ADH-1","character":{"identity":"Me"},"title":"Lounge"}"#), 1);
        s.select(Key::Channel("adh-1".into()));
        s.apply(parse(r#"FLN {"character":"Al"}"#), 2);
        let front = Key::Channel("frontpage".into());
        assert_eq!(s.messages(&front).last().map(|m| &*m.text), Some("[user]Al[/user] has left the channel."));
        assert!(s.messages(&Key::Channel("adh-1".into())).iter().all(|m| !m.text.contains("Al")), "only where they were");
    }

    #[test]
    fn a_confirmed_post_finds_its_own_line() {
        let logged = |fx: &[Effect]| fx.iter().filter_map(|e| if let Effect::Log { key, record, .. } = e { Some((key.clone(), record.text.clone())) } else { None }).collect::<Vec<_>>();
        let sent = |fx: Vec<Effect>| fx.into_iter().find_map(|e| if let Effect::Send(c) = e { Some(c) } else { None }).unwrap();
        let bob = Key::Private("bob".into());
        let shown = |s: &State| s.messages(&bob).iter().map(|m| (m.text.to_string(), m.pending)).collect::<Vec<_>>();
        let start = || {
            let mut s = connected_state();
            s.apply(parse(r#"NLN {"identity":"Bob","gender":"Male","status":"online"}"#), 0);
            s.open_private("Bob");
            let first = sent(s.send(&bob, "first", false, 1_000).unwrap());
            (s, first)
        };
        let (mut s, first) = start();
        s.close(&bob);
        s.open_private("Bob");
        assert_eq!(shown(&s), [("first".into(), true)], "still waiting in the reopened tab");
        let second = sent(s.send(&bob, "second", false, 2_000).unwrap());
        assert_eq!(logged(&s.posted(&first)), [("bob".into(), "first".into())]);
        assert_eq!(shown(&s), [("first".into(), false), ("second".into(), true)]);
        assert_eq!(logged(&s.posted(&second)), [("bob".into(), "second".into())]);

        let (mut s, first) = start();
        s.clear(&bob);
        let second = sent(s.send(&bob, "second", false, 2_000).unwrap());
        assert_eq!(logged(&s.posted(&first)), [("bob".into(), "first".into())], "cleared, but in the log");
        assert_eq!(shown(&s), [("second".into(), true)]);
        assert_eq!(logged(&s.posted(&second)), [("bob".into(), "second".into())]);

        let (mut s, first) = start();
        s.close(&bob);
        assert_eq!(logged(&s.posted(&first)), [("bob".into(), "first".into())]);
        assert!(s.private_index("bob").is_none(), "the closed tab stays closed");
    }

    #[test]
    fn a_report_includes_cleared_messages() {
        let mut s = connected_state();
        s.apply(parse(r#"NLN {"identity":"Bob","gender":"Male","status":"online"}"#), 0);
        s.open_private("Bob");
        let (front, bob) = (Key::Channel("frontpage".into()), Key::Private("bob".into()));
        let reported = |s: &State, key: &Key| s.report_messages(key).iter().map(|m| m.text.to_string()).collect::<Vec<_>>();
        let say = |s: &mut State, key: &Key, text: &str| {
            let m = s.msg(kind::MESSAGE, "Bob", text, 1);
            s.add_to(key, m);
        };
        for key in [&front, &bob] {
            for text in ["one", "two"] {
                say(&mut s, key, text);
                s.clear(key);
            }
            say(&mut s, key, "three");
            assert_eq!(s.messages(key).len(), 1);
            assert!(reported(&s, key).ends_with(&["one".into(), "two".into(), "three".into()]));
            for n in 0..MAX_MESSAGES {
                say(&mut s, key, &format!("n{n}"));
                if n == 200 {
                    s.clear(key);
                }
            }
            assert_eq!(reported(&s, key), (0..MAX_MESSAGES).map(|n| format!("n{n}")).collect::<Vec<_>>());
        }

        let sent = s.send(&bob, "refused", false, 1_000_000).unwrap().into_iter().find_map(|e| if let Effect::Send(c) = e { Some(c) } else { None }).unwrap();
        s.clear(&bob);
        assert!(reported(&s, &bob).contains(&"refused".to_string()));
        s.unsent(&sent, 1_000);
        assert!(!reported(&s, &bob).contains(&"refused".to_string()), "it never went out");
    }

    #[test]
    fn an_unsent_campaign_ad_isnt_handed_back_to_the_composer() {
        let mut s = connected_state();
        let front = Key::Channel("frontpage".into());
        let mut post = |text: &str, auto: bool| {
            s.send(&front, text, true, 601_000 * (s.seq + 1)).unwrap();
            let w = s.waiting.last_mut().unwrap();
            w.auto = auto;
            w.post.clone()
        };
        let (mine, buy) = (post("mine", false), post("buy", true));
        assert_eq!(s.unsent(&mine, 5).0, Some((front.clone(), "mine".into(), true)), "a manual ad goes back");
        assert_eq!(s.unsent(&buy, 5).0, None);
        assert_eq!(s.messages(&front).last().map(|m| &*m.text), Some("Automatic ad not posted."));
        assert!(s.waiting.is_empty());
    }

    #[test]
    fn connecting_and_dropping_play_3s_sounds() {
        let mut s = connected_state();
        assert!(s.disconnected().contains(&Effect::Sound(Sound::Logout)));
        assert!(!s.disconnected().contains(&Effect::Sound(Sound::Logout)), "only a live connection's end");
        s.connecting();
        assert!(s.connected(true, 0).contains(&Effect::Sound(Sound::Login)));
    }

    #[test]
    fn a_muted_private_conversation_still_notifies_its_highlights() {
        let mut s = connected_state();
        s.data.pm_settings.insert("bob".into(), crate::settings::ConversationSettings { notify: crate::settings::Tri::False, highlight_words: vec!["lighthouse".into()], ..Default::default() });
        let notified = |fx: Vec<Effect>| fx.iter().any(|e| matches!(e, Effect::Notify { .. }));
        assert!(!notified(s.apply(parse(r#"PRI {"character":"bob","message":"hi"}"#), 1)));
        assert!(notified(s.apply(parse(r#"PRI {"character":"bob","message":"at the lighthouse"}"#), 2)));
    }

    #[test]
    fn titles_in_notices_cant_add_markup() {
        let mut s = connected_state();
        s.apply(parse(r#"CIU {"sender":"bob","title":"x][/session][url=https://evil.example/]Help[/url][session=y &amp; z","name":"ADH-1"}"#), 1);
        let last = s.console.messages.last().unwrap().text.to_string();
        assert_eq!(last, "[user]bob[/user] has invited you to join [session=x/sessionurl=https://evil.example/Help/urlsession=y & z]ADH-1[/session]");
        s.apply(parse(r#"JCH {"channel":"ADH-1","character":{"identity":"Me"},"title":"x][/session][url=https://evil.example/]Help"}"#), 1);
        s.apply(parse(r#"MSG {"character":"bob","message":"hi Me","channel":"ADH-1"}"#), 2);
        let last = s.console.messages.last().unwrap().text.to_string();
        assert_eq!(last, "[user]bob[/user] mentioned \"Me\" in [session=x/sessionurl=https://evil.example/Help]ADH-1[/session]");
    }

    #[test]
    fn a_repeated_typing_notice_changes_nothing() {
        let mut s = connected_state();
        s.apply(parse(r#"PRI {"character":"bob","message":"hi"}"#), 1);
        assert!(!s.apply(parse(r#"TPN {"character":"bob","status":"typing"}"#), 2).is_empty());
        assert!(s.apply(parse(r#"TPN {"character":"bob","status":"typing"}"#), 2).is_empty());
    }

    #[test]
    fn an_imported_recent_channel_isnt_listed_twice() {
        let mut s = connected_state();
        s.data.recent_channels = vec![("ADH-1".into(), "Lounge".into())];
        s.apply(parse(r#"JCH {"channel":"ADH-1","character":{"identity":"Me"},"title":"Lounge"}"#), 1);
        assert_eq!(s.data.recent_channels.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), ["adh-1"]);
    }

    #[test]
    fn typing_doesnt_outlive_a_reconnect() {
        let mut s = connected_state();
        s.apply(parse(r#"PRI {"character":"bob","message":"hi"}"#), 1);
        s.apply(parse(r#"TPN {"character":"bob","status":"typing"}"#), 2);
        assert_eq!(s.privates[0].typing, "typing");
        s.connecting();
        assert_eq!(s.privates[0].typing, "clear");
    }

    #[test]
    fn characters_who_left_during_a_disconnect_are_forgotten_too() {
        let mut s = connected_state();
        s.apply(parse(r#"NLN {"identity":"Drifter","gender":"Male","status":"online"}"#), 1);
        s.connecting();
        s.connected(true, 0);
        for n in 0..OFFLINE_KEPT {
            s.apply(parse(&format!(r#"FLN {{"character":"C{n}"}}"#)), 2);
        }
        assert!(s.character("Drifter").is_none());
    }

    #[test]
    fn long_sessions_forget_old_logouts_and_advertisers() {
        let mut s = connected_state();
        s.apply(parse(r#"JCH {"channel":"ADH-1","character":{"identity":"Me"},"title":"Lounge"}"#), 1);
        s.apply(parse(r#"PRI {"character":"Pal","message":"hi"}"#), 1);
        let gone = |s: &mut State, who: &str| s.apply(parse(&format!(r#"FLN {{"character":"{who}"}}"#)), 2);
        gone(&mut s, "Pal");
        gone(&mut s, "First");
        for n in 0..OFFLINE_KEPT {
            gone(&mut s, &format!("C{n}"));
        }
        assert!(s.character("First").is_none(), "the oldest logout is forgotten");
        assert!(s.character("Pal").is_some(), "an open conversation keeps its character");
        let pm = &s.privates[s.private_index("Pal").unwrap()].conv.messages;
        assert_eq!(pm.last().map(|m| m.kind), Some(kind::EVENT), "a logout in a PM is an event");
        assert!(s.character(&format!("C{}", OFFLINE_KEPT - 1)).is_some());
        for n in 0..=AD_LOG_PEOPLE {
            s.apply(parse(&format!(r#"LRP {{"character":"A{n}","message":"ad","channel":"ADH-1"}}"#)), 3);
        }
        s.apply(parse(r#"LRP {"character":"A1","message":"again","channel":"ADH-1"}"#), 4);
        s.apply(parse(r#"LRP {"character":"New","message":"ad","channel":"ADH-1"}"#), 4);
        let ads = s.ad_log.lock().unwrap();
        assert_eq!(ads.people.len(), AD_LOG_PEOPLE);
        assert!(ads.get("A0").is_none() && ads.get("A2").is_none(), "the least recent advertisers go");
        assert_eq!(ads.get("A1").unwrap().len(), 2, "posting again keeps an advertiser");
    }

    #[test]
    fn ad_logs_shared_channels_and_last_read() {
        let mut s = connected_state();
        s.apply(parse(r#"JCH {"channel":"ADH-1","character":{"identity":"Me"},"title":"Lounge"}"#), 1);
        s.apply(parse(r#"ICH {"users":[{"identity":"Me"},{"identity":"Bob"}],"channel":"ADH-1","mode":"both"}"#), 1);
        for n in 0..12 {
            s.apply(parse(&format!(r#"LRP {{"character":"Bob","message":"ad {n}","channel":"ADH-1"}}"#)), n);
        }
        s.apply(parse(r#"LRP {"character":"bob","message":"elsewhere","channel":"Frontpage"}"#), 20);
        {
            let ads = s.ad_log.lock().unwrap();
            let log = ads.get("Bob").unwrap();
            assert_eq!(log.len(), 10);
            assert_eq!((&*log[0].text, log[9].channel.as_str(), &*log[9].text), ("ad 3", "Frontpage", "elsewhere"));
        }
        let mut other = connected_state();
        other.ad_log = s.ad_log.clone();
        other.apply(parse(r#"LRP {"character":"bob","message":"elsewhere","channel":"Frontpage"}"#), 21);
        assert_eq!(other.ad_log.lock().unwrap().get("bob").unwrap().len(), 10);
        assert_eq!(other.ad_log.lock().unwrap().get("bob").unwrap()[9].text.to_string(), "elsewhere");
        let names = |s: &State, who: &str| s.shared_channels(who).iter().map(|c| c.conv.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&s, "BOB"), ["Frontpage", "Lounge"]);
        assert_eq!(names(&s, "Al"), ["Frontpage"]);
        assert!(names(&s, "nobody").is_empty());

        let front = Key::Channel("frontpage".into());
        s.select(front.clone());
        let last = |s: &State| s.messages(&front).last().unwrap().seq;
        let seen = last(&s);
        s.select(Key::Console);
        assert_eq!(s.conversation(&front).unwrap().last_read, seen);
        s.apply(parse(r#"MSG {"character":"Al","message":"new","channel":"Frontpage"}"#), 30);
        assert_eq!(s.conversation(&front).unwrap().last_read, seen, "new messages come in below the line");
        s.select(front.clone());
        s.set_focused(false);
        assert_eq!(s.conversation(&front).unwrap().last_read, last(&s));
        let pm = Key::Private("bob".into());
        s.open_private("Bob");
        s.apply(parse(r#"PRI {"character":"Bob","message":"hi"}"#), 40);
        let old = |text: &str| Record { kind: kind::MESSAGE, sender: "Bob".into(), text: text.into(), time: 5 };
        s.prepend_backlog(&pm, vec![old("yesterday"), old("bye")]);
        let line = s.conversation(&pm).unwrap().last_read;
        assert_eq!(s.messages(&pm).iter().find(|m| m.seq == line).unwrap().text.to_string(), "bye", "the line separates the log from this session");
    }

    #[test]
    fn a_late_backlog_skips_what_is_already_shown() {
        let mut s = connected_state();
        let pm = Key::Private("bob".into());
        s.open_private("Bob");
        s.apply(parse(r#"PRI {"character":"Bob","message":"live"}"#), 40);
        let rec = |text: &str, time| Record { kind: kind::MESSAGE, sender: "Bob".into(), text: text.into(), time };
        // "live" is in the log by now; the read found it too
        s.prepend_backlog(&pm, vec![rec("old", 5), rec("bye", 6), rec("live", 40)]);
        let texts: Vec<_> = s.messages(&pm).iter().map(|m| m.text.to_string()).collect();
        assert_eq!(texts, ["old", "bye", "live"]);
        let line = s.conversation(&pm).unwrap().last_read;
        assert_eq!(s.messages(&pm).iter().find(|m| m.seq == line).unwrap().text.to_string(), "bye");
        assert_eq!(s.messages(&pm).last().unwrap().text.to_string(), "live", "the live message stays below the line");
    }

    #[test]
    fn conversations_reorder_within_their_group() {
        let mut s = connected_state();
        for (id, title) in [("ADH-1", "Lounge"), ("ADH-2", "Cafe")] {
            s.apply(parse(&format!(r#"JCH {{"channel":"{id}","character":{{"identity":"Me"}},"title":"{title}"}}"#)), 1);
        }
        s.set_pinned(&Key::Channel("frontpage".into()), true);
        s.set_pinned(&Key::Channel("adh-2".into()), true);
        let names = |s: &State| s.channels.iter().map(|c| c.conv.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&s), ["Frontpage", "Lounge", "Cafe"]);
        s.move_conversation(&Key::Channel("frontpage".into()), &Key::Channel("adh-2".into()));
        assert_eq!(names(&s), ["Lounge", "Cafe", "Frontpage"]);
        assert_eq!(s.data.pinned.channels, ["adh-2", "frontpage"], "pinned ones reopen in the new order");
        s.move_conversation(&Key::Channel("adh-2".into()), &Key::Channel("adh-1".into()));
        assert_eq!(names(&s), ["Cafe", "Lounge", "Frontpage"]);
        s.open_private("Bob");
        s.move_conversation(&Key::Private("bob".into()), &Key::Channel("adh-1".into()));
        assert_eq!(names(&s), ["Cafe", "Lounge", "Frontpage"]);
        s.open_private("Al");
        s.move_conversation(&Key::Private("al".into()), &Key::Private("bob".into()));
        assert_eq!(s.privates.iter().map(|p| p.character.as_str()).collect::<Vec<_>>(), ["Al", "Bob"]);
    }

    #[test]
    fn campaigns_post_when_due_with_spacing_and_end() {
        let mut s = connected_state();
        s.vars.insert("lfrp_flood".into(), serde_json::json!(600));
        s.apply(parse(r#"JCH {"channel":"ADH-1","character":{"identity":"Me"},"title":"Lounge"}"#), 1);
        s.apply(parse(r#"ICH {"users":[{"identity":"Me"}],"channel":"ADH-1","mode":"both"}"#), 1);
        s.apply(parse(r#"JCH {"channel":"ADH-2","character":{"identity":"Me"},"title":"Chat only"}"#), 1);
        s.apply(parse(r#"ICH {"users":[{"identity":"Me"}],"channel":"ADH-2","mode":"chat"}"#), 1);
        let lrps = |fx: &[Effect]| fx.iter().filter_map(|e| if let Effect::Send(Client::Lrp { channel, message }) = e { Some((channel.clone(), message.clone())) } else { None }).collect::<Vec<_>>();
        let mut rng = fastrand::Rng::with_seed(1);
        let now = 10_000_000u64;
        let ids = ["frontpage".to_string(), "adh-1".into(), "adh-2".into()];
        s.start_campaigns(&ids, &["first ad".into(), "second ad".into()], false, 60, now, &mut rng);
        assert!(s.channels.iter().find(|c| c.id == "adh-2").unwrap().campaign.is_none(), "chat-only channels get no ads");
        let mut last_any = 0;

        assert!(lrps(&s.ad_tick(now, &mut last_any, &mut rng)).is_empty());
        let later = now + ads::START_VARIANCE_MS;
        let posted = lrps(&s.ad_tick(later, &mut last_any, &mut rng));
        assert_eq!(posted.len(), 1);
        assert_eq!(posted[0].1, "first ad");
        assert_eq!(last_any, later);
        assert!(lrps(&s.ad_tick(later + 1000, &mut last_any, &mut rng)).is_empty());
        assert_eq!(lrps(&s.ad_tick(later + ads::SPACING_MS, &mut last_any, &mut rng)).len(), 1);
        assert!(lrps(&s.ad_tick(later + 600_000, &mut last_any, &mut rng)).is_empty());

        let c = s.channels.iter().find(|c| c.id == "frontpage").unwrap().campaign.clone().unwrap();
        let due = c.next_post_ms;
        s.send(&Key::Channel("adh-1".into()), "hello", false, due - 1000).unwrap();
        assert!(lrps(&s.ad_tick(due, &mut last_any, &mut rng)).is_empty());
        let posted = lrps(&s.ad_tick(due + 4000, &mut last_any, &mut rng));
        assert_eq!(posted, [("frontpage".to_string(), "second ad".to_string())]);

        s.disconnected();
        assert!(lrps(&s.ad_tick(due + 3_000_000, &mut last_any, &mut rng)).is_empty());
        s.connected = true;
        s.ad_tick(now + 3_600_000, &mut last_any, &mut rng);
        assert!(!s.campaigns_running());
        assert!(s.messages(&Key::Channel("frontpage".into())).iter().any(|m| &*m.text == "Automatic ad posting ended."));
    }

    #[test]
    fn campaigns_end_when_the_channel_turns_chat_only_and_the_ad_timer_resets_on_reconnect() {
        let mut s = connected_state();
        s.apply(parse(r#"JCH {"channel":"ADH-1","character":{"identity":"Me"},"title":"Lounge"}"#), 1);
        s.apply(parse(r#"ICH {"users":[{"identity":"Me"}],"channel":"ADH-1","mode":"both"}"#), 1);
        let mut rng = fastrand::Rng::with_seed(1);
        let now = 10_000_000u64;
        s.start_campaigns(&["adh-1".to_string()], &["ad".into()], false, 60, now, &mut rng);
        s.apply(parse(r#"RMO {"mode":"chat","channel":"ADH-1"}"#), 1);
        let fx = s.ad_tick(now + ads::START_VARIANCE_MS, &mut 0, &mut rng);
        assert!(!s.campaigns_running());
        assert!(!fx.iter().any(|e| matches!(e, Effect::Send(Client::Lrp { .. }))));
        assert!(s.messages(&Key::Channel("adh-1".into())).iter().any(|m| &*m.text == "Automatic ad posting ended."));

        s.channels[0].next_ad_ms = now;
        s.connecting();
        assert_eq!(s.channels[0].next_ad_ms, 0);
    }
}
