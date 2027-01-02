//! Our settings files, in `config_dir()`: `settings.json` (all characters), `shared.json` (lists
//! for every character), `characters/<Character>.json` (overrides and per-character data).

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use crate::logs::{past_devices, safe_component};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tri {
    #[default]
    Default,
    True,
    False,
}

impl Tri {
    pub fn resolve(self, global: bool) -> bool {
        match self {
            Tri::Default => global,
            Tri::True => true,
            Tri::False => false,
        }
    }
}

/// `Default` (conversation level only) defers to the character-wide value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chooser {
    #[default]
    Default,
    NoOne,
    Bookmarks,
    Friends,
    Both,
}

impl Chooser {
    pub fn resolve(self, global: Chooser) -> Chooser {
        if self == Chooser::Default { global } else { self }
    }
    pub fn friends(self) -> bool {
        matches!(self, Chooser::Friends | Chooser::Both)
    }
    pub fn bookmarks(self) -> bool {
        matches!(self, Chooser::Bookmarks | Chooser::Both)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Global,
    Character,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[allow(unpredictable_function_pointer_comparisons)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    Switch,
    Number { min: u32, max: u32 },
    Text { hint: &'static str },
    Words { hint: &'static str },
    Choice { options: &'static [(&'static str, &'static str)] },
    Folder {
        #[serde(serialize_with = "default_path")]
        default: fn() -> PathBuf,
    },
    File {
        #[serde(serialize_with = "default_path")]
        default: fn() -> PathBuf,
    },
    Custom { component: &'static str },
}
use Kind::{Choice, Custom, File, Folder, Number, Switch, Text, Words};

fn default_path<S: serde::Serializer>(f: &fn() -> PathBuf, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&f().to_string_lossy())
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Entry {
    pub key: &'static str,
    pub page: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub description: &'static str,
    pub scope: Scope,
    pub restart: bool,
}

pub const PAGES: [&str; 10] = ["General", "Appearance", "Conversations", "Input", "Notifications", "Previews", "Hidden", "Logs", "Advanced", "About"];

const WHO: &[(&str, &str)] = &[("noone", "No one"), ("bookmarks", "Bookmarks"), ("friends", "Friends"), ("both", "Both")];

/// `#[about = ...]` is the description Settings shows.
macro_rules! settings {
    (@restart restart) => { true };
    (@restart) => { false };
    (@about $about:literal) => { $about };
    (@about) => { "" };
    ($($(#[doc = $doc:literal])* $(#[about = $about:literal])? $key:ident: $ty:ty = $default:expr; $page:literal, $scope:ident, $kind:expr, $label:literal $(, $restart:ident)?;)*) => {
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Settings {
            $($(#[doc = $doc])* pub $key: $ty,)*
        }

        impl Default for Settings {
            fn default() -> Self {
                Settings { $($key: $default,)* }
            }
        }

        pub const SCHEMA: &[Entry] = &[$(Entry {
            key: stringify!($key),
            page: $page,
            label: $label,
            kind: $kind,
            description: settings!(@about $($about)?),
            scope: Scope::$scope,
            restart: settings!(@restart $($restart)?),
        },)*];
    };
}

settings! {
    close_action: String = "ask".into();
        "General", Global, Choice { options: &[("ask", "Ask"), ("tray", "Keep running in the tray"), ("quit", "Quit")] },
        "Closing the window while connected";
    separate_windows: bool = true;
        "General", Global, Switch, "Open profiles, logs, settings and other dialogs in their own windows", restart;
    #[about = "Once a day, %1 checks for its latest release. If one is available, a button will be shown to navigate to the download page."]
    check_updates: bool = true;
        "General", Global, Switch, "Notify me when an update is available";
    #[about = "Your status becomes Idle when you haven't been using the computer (not just %1) for this long, and comes back when you return. Not while on Do Not Disturb."]
    idle_minutes: u16 = 0;
        "General", Character, Number { min: 0, max: 1440 }, "Go idle after (minutes, 0 for never)";
    idle_with_timer: bool = false;
        "General", Character, Switch, "Allow idle while a status has a reset timer";

    theme: String = "system".into();
        "Appearance", Global, Choice { options: &[("system", "System"), ("dark", "Dark"), ("light", "Light"), ("blue", "Blue")] }, "Theme";
    clock: String = "system".into();
        "Appearance", Global, Choice { options: &[("system", "System"), ("24", "24-hour"), ("12", "12-hour")] }, "Clock";
    custom_font_size: bool = false;
        "Appearance", Global, Switch, "Use a custom text size", restart;
    font_size: u8 = 11;
        "Appearance", Global, Number { min: 6, max: 32 }, "Text size (pt)", restart;
    show_avatars: bool = true;
        "Appearance", Global, Switch, "Show avatars";
    show_avatar_in_message: bool = true;
        "Appearance", Global, Switch, "Avatar next to each message";
    show_avatar_near_input: bool = true;
        "Appearance", Global, Switch, "My avatar next to the input box";
    animated_eicons: bool = true;
        "Appearance", Global, Switch, "Animate eicons";
    color_bookmarks: bool = true;
        "Appearance", Global, Switch, "Show friends' and bookmarks' names in green in messages";
    #[about = "Shows decorative Unicode letters (𝓯𝓪𝓷𝓬𝔂, ｗｉｄｅ, ⓒⓘⓡⓒⓛⓔⓓ, ꜱᴍᴀʟʟ ᴄᴀᴘꜱ) as plain letters in messages, ads, status messages and search results."]
    standardize_fancy_chat: bool = false;
        "Appearance", Global, Switch, "Standardize fancy fonts in chat";
    #[about = "Shows decorative Unicode letters (𝓯𝓪𝓷𝓬𝔂, ｗｉｄｅ, ⓒⓘⓡⓒⓛⓔⓓ, ꜱᴍᴀʟʟ ᴄᴀᴘꜱ) as plain letters in profiles."]
    standardize_fancy_profiles: bool = false;
        "Appearance", Global, Switch, "Standardize fancy fonts in profiles";
    auto_expand_custom_kinks: bool = true;
        "Appearance", Global, Switch, "Expand custom kinks on profiles";

    #[about = "Events always show in the console."]
    event_messages: bool = false;
        "Conversations", Character, Switch, "Show events (logins, status changes…) in the open conversation too";
    join_messages: bool = false;
        "Conversations", Character, Switch, "Show channel join/leave messages";
    #[about = "Off: they also show in every open channel and private conversation."]
    broadcasts_console_only: bool = false;
        "Conversations", Character, Switch, "Only show staff broadcasts in the console";
    #[about = "Messages show these tags as typed instead of formatting them."]
    disallowed_tags: Vec<String> = Vec::new();
        "Conversations", Global, Words { hint: "eicon, color, big" }, "BBCode tags to show as plain text";
    show_awaiting: bool = true;
        "Conversations", Character, Switch, "Mark conversations awaiting my reply";
    #[about = "Pinned conversations open again each time you log in."]
    auto_pin_pms: bool = false;
        "Conversations", Character, Switch, "Pin new private conversations automatically";
    typing_opens_tab: bool = true;
        "Conversations", Character, Switch, "Open a private conversation when someone starts typing to me";
    click_opens_message: bool = false;
        "Conversations", Global, Switch, "Clicking a name opens a private conversation instead of the profile";

    send_key: String = "enter".into();
        "Input", Global, Choice { options: &[("enter", "Enter (Shift+Enter for a new line)"), ("shift", "Shift+Enter (Enter for a new line)"), ("ctrl", "Ctrl+Enter (Enter for a new line)")] },
        "Send messages with";
    spellcheck: bool = true;
        "Input", Global, Switch, "Check spelling";
    /// Empty = the dictionary for the system language.
    spellcheck_language: String = String::new();
        "Input", Global, Custom { component: "SpellLanguage" }, "Spell check language";
    input_preview: bool = true;
        "Input", Global, Switch, "Show formatting while typing";
    #[about = "Closes and reopens tags around links and eicons where chat wouldn't show them, moves the cursor when color names are completed in tags. Allows Tab navigating between BBCode tags."]
    input_fixes: bool = true;
        "Input", Global, Switch, "Assisted BBCode input";
    #[about = "Allows manual resizing when off."]
    input_grows: bool = true;
        "Input", Global, Switch, "Input box resizes automatically";

    notifications: bool = true;
        "Notifications", Character, Switch, "Desktop notifications";
    play_sound: bool = true;
        "Notifications", Character, Switch, "Play sounds";
    sound_volume: u8 = 100;
        "Notifications", Character, Number { min: 0, max: 100 }, "Sound volume";
    always_notify: bool = false;
        "Notifications", Character, Switch, "Notify even when the conversation is open";
    notify_friend_sign_in: Chooser = Chooser::NoOne;
        "Notifications", Character, Choice { options: WHO }, "Notify when these log in";
    notify_on_friend_message: Chooser = Chooser::NoOne;
        "Notifications", Character, Choice { options: WHO }, "Notify on channel messages from";
    highlight: bool = true;
        "Notifications", Character, Switch, "Highlight messages mentioning my name";
    highlight_words: Vec<String> = Vec::new();
        "Notifications", Character, Words { hint: "comma, separated, words" }, "Also highlight these words (all channels)";

    #[about = "This will contact the link's site."]
    link_preview: bool = true;
        "Previews", Global, Switch, "Preview links when resting the pointer on them";
    link_preview_volume: u8 = 0;
        "Previews", Global, Number { min: 0, max: 100 }, "Preview volume (0 means muted)";
    #[about = "By default, %1 uses the gallery-dl that comes with it, if any, else the one found via PATH. "]
    gallery_dl_program: String = String::new();
        "Previews", Global, File { default: crate::preview::default_gallery_dl }, "Custom gallery-dl executable", restart;
    #[about = "Once a day, the gallery-dl that comes with %1 will update itself to its latest daily build by the gallery-dl team. This helps with previews for sites that change layouts."]
    update_gallery_dl: bool = false;
        "Previews", Global, Switch, "Keep the included gallery-dl up to date";

    /// Still in the advertiser's ad log.
    #[about = "Friends' and bookmarks' ads still show."]
    hidden_ad_genders: Vec<String> = Vec::new();
        "Hidden", Character, Custom { component: "GenderList" }, "Hide ads from these genders";

    log_private: bool = true;
        "Logs", Character, Switch, "Log private messages and the console";
    log_channels: bool = true;
        "Logs", Character, Switch, "Log channel messages";
    log_ads: bool = false;
        "Logs", Character, Switch, "Log ads";
    log_export_format: String = String::new();
        "Logs", Global, Choice { options: &[("", "Ask each time"), ("fcq", "HTML (%1)"), ("html", "HTML (F-Chat 3.0)"), ("txt", "Plain text")] },
        "Export format";
    log_export_dir: String = String::new();
        "Logs", Global, Folder { default: downloads_dir }, "Export logs to";

    proxy_mode: String = "system".into();
        "Advanced", Global, Choice { options: &[("system", "Follow system"), ("none", "No proxy"), ("manual", "Manual (SOCKS5)")] }, "Proxy", restart;
    /// Names are resolved here, not by the proxy.
    #[about = "A SOCKS5 proxy, with its login if it needs one (user:password@host:port)."]
    proxy_address: String = String::new();
        "Advanced", Global, Text { hint: "host:port" }, "Proxy address", restart;
    image_cache_mb: u32 = 1024;
        "Advanced", Global, Number { min: 50, max: 16384 }, "Image cache size in MB", restart;
}

fn overlay<T: Serialize + DeserializeOwned + Clone>(base: &T, overrides: &Map<String, Value>, allowed: impl Fn(&str) -> bool) -> T {
    let Ok(mut v) = serde_json::to_value(base) else { return base.clone() };
    for (key, value) in overrides {
        if !allowed(key) || v.get(key.as_str()).is_none() {
            continue;
        }
        let old = std::mem::replace(&mut v[key], value.clone());
        if serde_json::from_value::<T>(v.clone()).is_err() {
            v[key] = old;
        }
    }
    serde_json::from_value(v).unwrap_or_else(|_| base.clone())
}

impl Settings {
    pub fn with_overrides(&self, overrides: &Map<String, Value>) -> Settings {
        overlay(self, overrides, overridable)
    }

    pub fn get(&self, key: &str) -> Option<Value> {
        serde_json::to_value(self).ok()?.get(key).cloned()
    }
}

pub fn overridable(key: &str) -> bool {
    SCHEMA.iter().any(|e| e.key == key && e.scope == Scope::Character)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Global {
    pub account: String,
    pub host: String,
    pub auto_login: bool,
    pub remember_password: bool,
    pub input_height: u32,
    pub sidebar_width: u32,
    pub user_list_width: u32,
    /// By name. `main` is the main window (not maximized).
    pub dialog_sizes: HashMap<String, (u32, u32)>,
    pub window_maximized: bool,
    pub bring_over_asked: bool,
    /// Newest first.
    pub recent_characters: Vec<String>,
    /// `folder` or `store`; "" until the first start picks one (`logmove::prepare`).
    pub log_backend: String,
    pub log_directory: String,
    /// JSON, see the app's `logmove`. "" for none.
    pub pending_bring_over: String,
    #[serde(flatten)]
    pub settings: Settings,
}

impl Default for Global {
    fn default() -> Self {
        Global {
            account: String::new(),
            host: crate::session::HOST.into(),
            auto_login: false,
            remember_password: true,
            input_height: 140,
            sidebar_width: 250,
            user_list_width: 200,
            dialog_sizes: HashMap::new(),
            window_maximized: false,
            bring_over_asked: false,
            recent_characters: Vec::new(),
            pending_bring_over: String::new(),
            log_backend: String::new(),
            log_directory: String::new(),
            settings: Settings::default(),
        }
    }
}

impl Global {
    pub fn log_root(&self) -> PathBuf {
        let dir = &self.log_directory;
        if dir.trim().is_empty() {
            return default_log_root();
        }
        expand_dir(dir).unwrap_or_else(|| {
            eprintln!("{}: ignoring log directory {dir:?}: not an absolute path", crate::branding::DISPLAY_NAME);
            default_log_root()
        })
    }

    pub fn wants_folder(&self) -> bool {
        self.log_backend == "folder"
    }

    pub fn use_folder(&mut self, folder: &Path) {
        self.log_backend = "folder".into();
        self.log_directory = if folder == default_log_root() { String::new() } else { folder.to_string_lossy().into_owned() };
    }

    pub fn use_store(&mut self) {
        self.log_backend = "store".into();
    }

    pub fn restart_changes(&self, started: &Global) -> Vec<String> {
        let (now, then) = (&self.settings, &started.settings);
        SCHEMA.iter().filter(|e| e.restart && now.get(e.key) != then.get(e.key)).map(|e| format!("{}={}", e.key, now.get(e.key).unwrap_or_default())).collect()
    }
}

pub fn expand_dir(s: &str) -> Option<PathBuf> {
    let s = s.trim();
    let p = match s.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => std::env::home_dir()?.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(s),
    };
    (!s.is_empty() && p.is_absolute()).then_some(p)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConversationSettings {
    pub notify: Tri,
    pub notify_on_friend_message: Chooser,
    pub highlight: Tri,
    pub highlight_words: Vec<String>,
    /// Any message from them highlights.
    pub highlight_usernames: Vec<String>,
    pub join_messages: Tri,
    pub default_highlights: bool,
}

impl Default for ConversationSettings {
    fn default() -> Self {
        ConversationSettings {
            notify: Tri::Default,
            notify_on_friend_message: Chooser::Default,
            highlight: Tri::Default,
            highlight_words: Vec::new(),
            highlight_usernames: Vec::new(),
            join_messages: Tri::Default,
            default_highlights: true,
        }
    }
}

impl ConversationSettings {
    pub fn with_overrides(&self, overrides: &Map<String, Value>) -> ConversationSettings {
        overlay(self, overrides, |_| true)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shared {
    pub hidden_users: Vec<String>,
    pub favorite_eicons: Vec<String>,
    pub snippets: Vec<String>,
    pub channels: HashMap<String, ConversationSettings>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pinned {
    pub channels: Vec<String>,
    pub private: Vec<String>,
}

/// Each part is only what we don't have yet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ForeignImport {
    pub channels: Vec<(String, String)>,
    pub private: Vec<String>,
    pub ads: Vec<crate::ads::Ad>,
    pub recent: Vec<String>,
    pub recent_channels: Vec<(String, String)>,
    pub eicons: Vec<String>,
    pub hidden: Vec<String>,
    pub status: Vec<String>,
}

impl ForeignImport {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Pins are only recorded: opening and joining them is the caller's.
    pub fn apply(&self, data: &mut CharacterData, want: ImportChoice) {
        if want.pins {
            data.pinned.private.extend(self.private.iter().cloned());
            data.pinned.channels.extend(self.channels.iter().map(|c| c.0.clone()));
        }
        if want.ads {
            data.ads.extend(self.ads.iter().cloned());
        }
        if want.recent {
            data.recent_private.extend(self.recent.iter().cloned());
            data.recent_private.truncate(crate::state::MAX_RECENT);
            data.recent_channels.extend(self.recent_channels.iter().cloned());
            data.recent_channels.truncate(crate::state::MAX_RECENT);
        }
        if want.eicons {
            data.favorite_eicons.extend(self.eicons.iter().cloned());
        }
        if want.status {
            data.status_history.extend(self.status.iter().cloned());
            data.status_history.truncate(10);
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Brought {
    pub pins: usize,
    pub ads: usize,
    pub status: usize,
    pub eicons: usize,
    pub hidden: usize,
}

pub fn folder_characters(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != "_" && !n.starts_with('.') && safe_component(n) && ["logs", "settings"].iter().any(|d| past_devices(root.join(n).join(d)).is_dir()))
        .collect();
    out.sort();
    out
}

/// `store` adds to the character's file (`<name>.json` in `characters`, made if missing, an
/// unreadable one is left alone) and to `shared`. Without `store`, `shared` is still added to so
/// hidden users common to characters count once: pass a copy.
pub fn bring_over(root: &Path, characters: &Path, want: ImportChoice, store: bool, shared: &mut Shared) -> Brought {
    let mut total = Brought::default();
    for name in folder_characters(root) {
        let file = past_devices(characters.join(format!("{name}.json")));
        let mut data = match fs::read(&file) {
            Ok(b) => match serde_json::from_slice::<CharacterData>(&b) {
                Ok(d) => d,
                Err(_) => continue,
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => CharacterData::default(),
            Err(_) => continue,
        };
        let found = foreign_import(root, &name, &data, shared);
        if want.hidden {
            total.hidden += found.hidden.len();
            shared.hidden_users.extend(found.hidden.iter().cloned());
        }
        found.apply(&mut data, want);
        if store && !found.is_empty() && let Err(e) = ensure_private_dir(file.parent().unwrap()).and_then(|()| save(&file, &data)) {
            eprintln!("saving {name}'s settings: {e}");
            continue;
        }
        total.pins += usize::from(want.pins) * (found.channels.len() + found.private.len()) + usize::from(want.recent) * (found.recent.len() + found.recent_channels.len());
        total.ads += usize::from(want.ads) * found.ads.len();
        total.status += usize::from(want.status) * found.status.len();
        total.eicons += usize::from(want.eicons) * found.eicons.len();
    }
    total
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ImportChoice {
    pub pins: bool,
    pub ads: bool,
    pub recent: bool,
    pub eicons: bool,
    pub hidden: bool,
    pub status: bool,
}

/// Horizon's default data folder: Electron's `userData` (`<config base>/Horizon` everywhere) +
/// `data`. Portable copies keep theirs beside the program.
pub fn horizon_log_root() -> PathBuf {
    config_base().join("Horizon").join("data")
}

/// Horizon keeps its pinned channels in `channelGroups` and copies them into `pinned`: both are read.
pub fn foreign_import(root: &Path, character: &str, have: &CharacterData, shared: &Shared) -> ForeignImport {
    #[derive(Deserialize)]
    struct Recent {
        channel: String,
        name: String,
    }
    #[derive(Deserialize)]
    struct RecentPm {
        character: String,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Groups {
        groups: Vec<Pinned>,
    }
    fn read<T: DeserializeOwned + Default>(dir: &Path, key: &str) -> T {
        fs::read_to_string(dir.join(key)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    fn add(out: &mut Vec<String>, have: &[String], name: String) {
        if !name.trim().is_empty() && !have.iter().chain(out.iter()).any(|h| h.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
    }
    let mut out = ForeignImport::default();
    let dir = past_devices(root.join(character).join("settings"));
    let pinned: Pinned = read(&dir, "pinned");
    let groups: Groups = read(&dir, "channelGroups");
    let recent: Vec<Recent> = read(&dir, "recentChannels");
    for id in pinned.channels.into_iter().chain(groups.groups.into_iter().flat_map(|g| g.channels)) {
        let lc = id.to_lowercase();
        if !have.pinned.channels.contains(&lc) && !out.channels.iter().any(|(c, _)| *c == lc) {
            let title = recent.iter().find(|r| r.channel.eq_ignore_ascii_case(&id)).map_or(id, |r| r.name.clone());
            out.channels.push((lc, title));
        }
    }
    for name in pinned.private {
        add(&mut out.private, &have.pinned.private, name);
    }
    let ads: Vec<crate::ads::Ad> = crate::ads::clean(read(&dir, "ads"));
    for a in ads {
        if !have.ads.iter().chain(&out.ads).any(|h| h.content == a.content) {
            out.ads.push(a);
        }
    }
    for r in read::<Vec<RecentPm>>(&dir, "recent") {
        add(&mut out.recent, &have.recent_private, r.character);
    }
    for r in recent {
        if !have.recent_channels.iter().chain(&out.recent_channels).any(|(c, _)| c.eq_ignore_ascii_case(&r.channel)) {
            out.recent_channels.push((r.channel, r.name));
        }
    }
    // serde_json sorts the map: by name, not the file's (recency) order.
    for name in read::<serde_json::Map<String, Value>>(&dir, "favoriteEIcons").into_iter().filter(|(_, v)| v.as_bool() == Some(true)).map(|e| e.0) {
        add(&mut out.eicons, &have.favorite_eicons, name);
    }
    for name in read::<Vec<String>>(&dir, "hiddenUsers") {
        add(&mut out.hidden, &shared.hidden_users, name);
    }
    for s in read::<Vec<String>>(&dir, "statusPins").into_iter().chain(read::<Vec<String>>(&dir, "statusHistory")) {
        add(&mut out.status, &have.status_history, s);
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterData {
    /// Kept until reset, even where they equal the global value.
    pub overrides: Map<String, Value>,
    pub pm_settings: HashMap<String, ConversationSettings>,
    pub channel_overrides: HashMap<String, Map<String, Value>>,
    pub pinned: Pinned,
    pub recent_private: Vec<String>,
    pub recent_channels: Vec<(String, String)>,
    pub channel_modes: HashMap<String, String>,
    pub favorite_eicons: Vec<String>,
    pub recent_eicons: Vec<String>,
    pub snippets: Vec<String>,
    pub status_history: Vec<String>,
    pub ads: Vec<crate::ads::Ad>,
    pub search_history: Vec<crate::search::Query>,
    /// Keys: `_`, `#channel-id`, `@character`.
    pub drafts: HashMap<String, String>,
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// Where Electron (so 3.0 and Rising) keeps `fchat/`.
fn config_base() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    if cfg!(windows) {
        env_dir("APPDATA").unwrap_or(home)
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        env_dir("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"))
    }
}

fn cache_base() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    if cfg!(windows) {
        env_dir("LOCALAPPDATA").unwrap_or(home)
    } else if cfg!(target_os = "macos") {
        home.join("Library/Caches")
    } else {
        env_dir("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache"))
    }
}

fn data_base() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    if cfg!(windows) {
        env_dir("LOCALAPPDATA").unwrap_or(home)
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        env_dir("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"))
    }
}

fn portable_dir(program: &Path) -> Option<PathBuf> {
    let dir = program.parent()?;
    dir.join("portable.txt").is_file().then(|| dir.join("data"))
}

pub fn portable() -> Option<&'static Path> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| portable_dir(&std::env::current_exe().ok()?)).as_deref()
}

pub fn config_dir() -> PathBuf {
    portable().map_or_else(|| config_base().join(crate::branding::ID), |d| d.join("config"))
}

pub fn cache_dir() -> PathBuf {
    let installed = || if cfg!(windows) { cache_base().join(crate::branding::ID).join("cache") } else { cache_base().join(crate::branding::ID) };
    portable().map_or_else(installed, |d| d.join("cache"))
}

pub fn data_dir() -> PathBuf {
    portable().map_or_else(|| data_base().join(crate::branding::ID), Path::to_path_buf)
}

pub fn downloads_dir() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let configured = env_dir("XDG_DOWNLOAD_DIR").or_else(|| {
        let dirs = fs::read_to_string(config_base().join("user-dirs.dirs")).ok()?;
        let value = dirs.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))?.trim().trim_matches('"').to_string();
        let path = PathBuf::from(value.replace("$HOME", &home.to_string_lossy()));
        path.is_absolute().then_some(path)
    });
    configured.filter(|p| p.is_dir()).unwrap_or_else(|| Some(home.join("Downloads")).filter(|p| p.is_dir()).unwrap_or(home))
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn default_log_root() -> PathBuf {
    config_base().join("fchat").join("data")
}

/// A file that doesn't parse keeps what still fits, field by field, and is moved aside to
/// `<name>.json.bad-<seconds>` instead of being overwritten by the next save.
pub fn load<T: DeserializeOwned + Serialize + Default + Clone>(path: &Path) -> T {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return T::default(),
        Err(e) => {
            set_aside(path, &format!("couldn't read it ({e}), so the defaults apply"));
            return T::default();
        }
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        set_aside(path, &format!("{e}; kept what could be read"));
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(Value::Object(fields)) => overlay(&T::default(), &fields, |_| true),
            _ => T::default(),
        }
    })
}

static START_NOTES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn set_aside(path: &Path, what: &str) {
    let secs = now_secs();
    let name = |n: u32| path.with_extension(if n == 0 { format!("json.bad-{secs}") } else { format!("json.bad-{secs}-{n}") });
    let aside = (0..).map(name).find(|p| !p.exists()).unwrap_or_else(|| name(0));
    let note = match fs::rename(path, &aside) {
        Ok(()) => format!("{}: {what}; the file as it was is {}", path.display(), aside.display()),
        Err(moved) => format!("{}: {what}; couldn't move the file aside ({moved}), so the next save replaces it", path.display()),
    };
    add_start_note(note);
}

pub fn add_start_note(note: String) {
    eprintln!("{note}");
    START_NOTES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(note);
}

pub fn start_notes() -> Vec<String> {
    std::mem::take(&mut *START_NOTES.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

pub(crate) fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
}

/// Tightens it if an earlier build made it 0755 (file names in it are character names).
pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    create_private_dir(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(dir)?.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}

pub(crate) fn private_file(o: &mut fs::OpenOptions) -> &mut fs::OpenOptions {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(o, 0o600);
    o
}

/// Files hold private text (drafts, highlight words), so the directory is 0700.
pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        ensure_private_dir(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    let mut f = private_file(fs::OpenOptions::new().write(true).create(true).truncate(true)).open(&tmp)?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, path)
}

pub fn save_changed<T: Serialize + Default>(path: &Path, value: &T) -> io::Result<()> {
    let mut v = serde_json::to_value(value).map_err(io::Error::other)?;
    if let (Some(o), Value::Object(d)) = (v.as_object_mut(), serde_json::to_value(T::default()).map_err(io::Error::other)?) {
        o.retain(|k, x| d.get(k) != Some(x));
    }
    save(path, &v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_differs_from_the_defaults_is_saved() {
        let dir = std::env::temp_dir().join(format!("fcq-settings-changed-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut g = Global::default();
        g.settings.font_size = 17;
        g.account = "me".into();
        save_changed(&path, &g).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved, serde_json::json!({ "account": "me", "font_size": 17 }));
        assert_eq!(load::<Global>(&path), g);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn restart_changes() {
        let started = Global::default();
        let mut now = started.clone();
        now.settings.spellcheck = false; // takes effect at once
        assert!(now.restart_changes(&started).is_empty());
        now.settings.separate_windows = false;
        now.settings.image_cache_mb = 500;
        assert_eq!(now.restart_changes(&started), ["separate_windows=false", "image_cache_mb=500"]);
    }

    #[test]
    fn the_table_describes_every_setting_once() {
        let fields = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(fields.as_object().unwrap().len(), SCHEMA.len());
        for e in SCHEMA {
            assert!(fields.get(e.key).is_some() && PAGES.contains(&e.page), "{}", e.key);
            assert_eq!(SCHEMA.iter().filter(|o| o.key == e.key).count(), 1, "{}", e.key);
        }
        let global = serde_json::to_value(Global::default()).unwrap();
        assert!(global.get("font_size").is_some() && global.get("account").is_some());
    }

    #[test]
    fn character_overrides_apply_to_overridable_settings_only() {
        let global = Settings { notifications: true, font_size: 12, ..Default::default() };
        let overrides = serde_json::json!({ "notifications": false, "font_size": 20, "log_ads": "yes", "nonsense": 1 });
        let mine = global.with_overrides(overrides.as_object().unwrap());
        assert!(!mine.notifications, "notifications are a character's");
        assert_eq!(mine.font_size, 12, "font size is for all characters");
        assert!(!mine.log_ads, "a value of the wrong type is ignored");
    }

    #[test]
    fn channel_overrides_apply_over_shared_settings() {
        let shared = ConversationSettings { highlight_words: vec!["cake".into()], notify: Tri::True, ..Default::default() };
        let overrides = serde_json::json!({ "notify": "false" });
        let mine = shared.with_overrides(overrides.as_object().unwrap());
        assert_eq!(mine.notify, Tri::False);
        assert_eq!(mine.highlight_words, ["cake"]);
    }

    #[test]
    fn partial_files_fill_defaults_and_bad_files_are_kept() {
        let dir = std::env::temp_dir().join(format!("fcq-settings-{}", std::process::id()));
        let path = dir.join("Me.json");
        save(&path, &serde_json::json!({"log_ads": true, "account": "me"})).unwrap();
        let g: Global = load(&path);
        assert!(g.settings.log_ads && g.settings.log_private && g.settings.font_size == 11 && g.account == "me");

        fs::write(&path, "{not json").unwrap();
        let d: CharacterData = load(&path);
        assert_eq!(d, CharacterData::default());
        assert!(bad_copies(&dir) == 1 && !path.exists());

        save(&path, &serde_json::json!({"account": "me", "log_ads": "sometimes", "font_size": 14})).unwrap();
        let g: Global = load(&path);
        assert!(g.account == "me" && g.settings.font_size == 14 && g.settings.log_ads == Global::default().settings.log_ads);
        assert_eq!(bad_copies(&dir), 2, "an earlier bad copy stays");
        fs::remove_dir_all(dir).unwrap();
    }

    fn bad_copies(dir: &Path) -> usize {
        fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".json.bad-")).count()
    }

    fn none() -> (CharacterData, Shared) {
        Default::default()
    }

    #[test]
    fn other_clients_files_are_read_minus_ours() {
        let root = std::env::temp_dir().join(format!("fcq-foreign-import-{}", std::process::id()));
        let dir = root.join("Me").join("settings");
        fs::create_dir_all(&dir).unwrap();
        let (data, shared) = none();
        assert!(foreign_import(&root, "Me", &data, &shared).is_empty(), "no files: nothing");
        fs::write(dir.join("pinned"), r#"{"channels": ["Frontpage", "ADH-abc", "Sex Driven LFRP"], "private": ["Pal", "Old Friend"]}"#).unwrap();
        fs::write(dir.join("recentChannels"), r#"[{"channel": "ADH-abc", "name": "Our Room"}, {"channel": "Other", "name": "Other"}]"#).unwrap();
        fs::write(dir.join("recent"), r#"[{"character": "Pal"}, {"character": "Zed"}]"#).unwrap();
        fs::write(dir.join("ads"), r#"[{"content": " Hello ", "tags": [], "disabled": true}, {"content": "  ", "tags": ["x"], "disabled": false}, {"content": "Mine", "tags": ["x"], "disabled": false}]"#).unwrap();
        fs::write(dir.join("favoriteEIcons"), r#"{"heart": true, "Star": true, "off": false}"#).unwrap();
        fs::write(dir.join("hiddenUsers"), r#"["Troll", "known"]"#).unwrap();
        fs::write(dir.join("statusHistory"), r#"["Busy", "away"]"#).unwrap();
        fs::write(dir.join("statusPins"), r#"["Pinned", "BUSY"]"#).unwrap();
        let ours = CharacterData {
            pinned: Pinned { channels: vec!["sex driven lfrp".into()], private: vec!["pal".into()] },
            ads: vec![crate::ads::Ad { content: "Mine".into(), ..Default::default() }],
            recent_private: vec!["zed".into()],
            recent_channels: vec![("Other".into(), "Other".into())],
            favorite_eicons: vec!["HEART".into()],
            status_history: vec!["away".into()],
            ..Default::default()
        };
        let theirs = Shared { hidden_users: vec!["Known".into()], ..Default::default() };
        let p = foreign_import(&root, "Me", &ours, &theirs);
        assert_eq!(p.channels, [("frontpage".into(), "Frontpage".into()), ("adh-abc".into(), "Our Room".into())]);
        assert_eq!(p.private, ["Old Friend"]);
        assert_eq!(p.ads, [crate::ads::Ad { content: "Hello".into(), tags: vec!["default".into()], disabled: true }]);
        assert_eq!((p.recent, p.recent_channels), (vec!["Pal".to_string()], vec![("ADH-abc".to_string(), "Our Room".to_string())]));
        assert_eq!((p.eicons, p.hidden, p.status), (vec!["Star".to_string()], vec!["Troll".to_string()], vec!["Pinned".to_string(), "BUSY".to_string()]));

        fs::write(dir.join("channelGroups"), r#"{"groups": [{"id": "g", "name": "RP", "collapsed": false, "order": 0, "channels": ["ADH-abc", "Writing"]}]}"#).unwrap();
        let (data, shared) = none();
        let p = foreign_import(&root, "Me", &data, &shared);
        assert_eq!(p.channels.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["frontpage", "adh-abc", "sex driven lfrp", "writing"]);

        fs::write(dir.join("pinned"), "{broken").unwrap();
        assert_eq!(foreign_import(&root, "Me", &data, &shared).private, [] as [String; 0], "a broken file reads as none");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn horizons_own_files_are_read_too() {
        let base = std::env::temp_dir().join(format!("fcq-horizon-{}", std::process::id()));
        let root = base.join("Horizon/data");
        fs::create_dir_all(root.join("Me/settings")).unwrap();
        let (data, shared) = none();
        assert!(foreign_import(&root, "Me", &data, &shared).is_empty(), "nothing there");
        fs::write(root.join("Me/settings/pinned"), r#"{"channels": ["frontpage"], "private": ["pal"]}"#).unwrap();
        fs::write(root.join("Me/settings/channelGroups"), r#"{"groups": [{"id": "g", "name": "Mine", "collapsed": false, "order": 0, "channels": ["Writing", "Frontpage"]}]}"#).unwrap();
        fs::write(root.join("Me/settings/statusPins"), r#"["Away"]"#).unwrap();
        let p = foreign_import(&root, "Me", &data, &shared);
        assert_eq!((p.channels.len(), p.private, p.status), (2, vec!["pal".to_string()], vec!["Away".to_string()]), "a group's channels are pins too, without duplicates");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn settings_come_over_for_every_character_counting_only_what_is_missing() {
        let base = std::env::temp_dir().join(format!("fcq-bring-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (root, mine) = (base.join("fchat/data"), base.join("characters"));
        for c in ["Me", "Alt"] {
            fs::create_dir_all(root.join(c).join("settings")).unwrap();
        }
        fs::create_dir_all(root.join("_")).unwrap();
        fs::create_dir_all(root.join("Logs Only/logs")).unwrap();
        let put = |c: &str, key: &str, text: &str| fs::write(root.join(c).join("settings").join(key), text).unwrap();
        put("Me", "pinned", r#"{"channels": ["Frontpage"], "private": ["Pal"]}"#);
        put("Me", "hiddenUsers", r#"["Pest", "Troll"]"#);
        put("Me", "statusHistory", r#"["Busy"]"#);
        put("Alt", "pinned", r#"{"channels": [], "private": ["Pal", "Zed"]}"#);
        put("Alt", "hiddenUsers", r#"["pest"]"#);
        put("Alt", "favoriteEIcons", r#"{"star": true, "moon": false}"#);
        fs::create_dir_all(&mine).unwrap();
        let have = CharacterData { pinned: Pinned { channels: vec!["frontpage".into()], private: vec![] }, ..Default::default() };
        save(&mine.join("Me.json"), &have).unwrap();
        assert_eq!(folder_characters(&root), ["Alt", "Logs Only", "Me"], "the console's and hidden folders aren't characters");

        let want = ImportChoice { pins: true, ads: true, recent: true, eicons: true, hidden: true, status: true };
        let mut shared = Shared::default();
        let counted = bring_over(&root, &mine, want, false, &mut shared.clone());
        assert_eq!(counted, Brought { pins: 3, ads: 0, status: 1, eicons: 1, hidden: 2 }, "Pal twice (a name per character), Pest once (shared)");
        assert!(!mine.join("Alt.json").exists(), "counting writes nothing");
        assert_eq!(bring_over(&root, &mine, ImportChoice { eicons: true, ..Default::default() }, false, &mut shared.clone()), Brought { eicons: 1, ..Default::default() }, "only what's ticked");

        assert_eq!(bring_over(&root, &mine, want, true, &mut shared), counted);
        let (me, alt): (CharacterData, CharacterData) = (load(&mine.join("Me.json")), load(&mine.join("Alt.json")));
        assert_eq!((me.pinned.private, me.pinned.channels, me.status_history), (vec!["Pal".to_string()], vec!["frontpage".to_string()], vec!["Busy".to_string()]));
        assert_eq!((alt.pinned.private, alt.favorite_eicons), (vec!["Pal".to_string(), "Zed".to_string()], vec!["star".to_string()]));
        assert_eq!(shared.hidden_users, ["pest", "Troll"], "Alt comes first; Me's Pest is the same name");
        assert_eq!(bring_over(&root, &mine, want, true, &mut shared), Brought::default());
        fs::write(mine.join("Alt.json"), "not json").unwrap();
        put("Alt", "statusHistory", r#"["Away"]"#);
        bring_over(&root, &mine, want, true, &mut shared);
        assert_eq!(fs::read_to_string(mine.join("Alt.json")).unwrap(), "not json");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = base.join("locked");
            fs::create_dir_all(&locked).unwrap();
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
            let b = bring_over(&root, &locked, want, true, &mut Shared::default());
            assert_eq!((b.pins, b.status, b.eicons), (0, 0, 0), "nothing counted that wasn't saved");
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_file_is_set_aside_not_replaced() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("fcq-unreadable-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, r#"{"account": "me"}"#).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&path).is_err() {
            assert_eq!(load::<Global>(&path), Global::default());
            assert!(!path.exists(), "moved aside, so a save can't replace it");
            assert!(start_notes().iter().any(|n| n.contains("couldn't read it")));
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_portable_copy_keeps_its_data_beside_the_program() {
        let dir = std::env::temp_dir().join(format!("fcq-portable-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let program = dir.join("fcq.exe");
        assert_eq!(portable_dir(&program), None);
        fs::write(dir.join("portable.txt"), "").unwrap();
        assert_eq!(portable_dir(&program), Some(dir.join("data")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folders_expand_home_and_refuse_relative_paths() {
        let home = std::env::home_dir().unwrap();
        assert_eq!(expand_dir("~/logs"), Some(home.join("logs")));
        assert_eq!(expand_dir("~"), Some(home.clone()));
        let abs = std::env::temp_dir().join("logs");
        assert_eq!(expand_dir(abs.to_str().unwrap()), Some(abs));
        assert_eq!(expand_dir("logs"), None);
        assert_eq!(expand_dir("~bob/logs"), None);
    }

    #[test]
    fn unreadable_files_are_moved_aside_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("fcq-settings-bin-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Me.json");
        fs::write(&path, [0xff, 0xfe, 0x00]).unwrap(); // not UTF-8
        let d: CharacterData = load(&path);
        assert_eq!(d, CharacterData::default());
        assert!(bad_copies(&dir) == 1 && !path.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn saved_files_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("fcq-settings-perm-{}", std::process::id()));
        let path = dir.join("Me.json");
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(&path, "{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        save(&path, &CharacterData::default()).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0, "existing files get tightened");
        assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o077, 0, "and their directory");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn conversation_overrides_resolve() {
        assert!(Tri::Default.resolve(true) && !Tri::False.resolve(true));
        assert_eq!(Chooser::NoOne.resolve(Chooser::Both), Chooser::NoOne);
        assert!(Chooser::Default.resolve(Chooser::Both).friends());
    }
}
