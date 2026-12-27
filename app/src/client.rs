//! Owns the core `State` on the Qt thread and carries out its effects.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("fcq/src/rows.cxxqt.h");
        type RowModel = crate::rows::qobject::RowModel;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// `login`, `logging-in`, `characters`, `connecting`, `connected`, `reconnecting`,
        /// `closed`, `stopped` (gave up, `reconnect` retries).
        #[qproperty(QString, phase)]
        #[qproperty(QString, error)]
        #[qproperty(QString, account)]
        #[qproperty(QStringList, characters)]
        #[qproperty(QString, default_character, cxx_name = "defaultCharacter")]
        #[qproperty(QString, character)]
        #[qproperty(QString, selected)]
        #[qproperty(QString, own_status, cxx_name = "ownStatus")]
        #[qproperty(QString, own_status_message, cxx_name = "ownStatusMessage")]
        #[qproperty(i64, own_status_reset_at, cxx_name = "ownStatusResetAt")]
        #[qproperty(QString, own_name_color, cxx_name = "ownNameColor")]
        #[qproperty(bool, mentions)]
        #[qproperty(bool, unread)]
        /// Character's own values over the global ones, plus `_overrides` and `_hidden_users`.
        #[qproperty(QMap_QString_QVariant, settings)]
        #[qproperty(QMap_QString_QVariant, global_settings, cxx_name = "globalSettings")]
        #[qproperty(QMap_QString_QVariant, startup_settings, cxx_name = "startupSettings")]
        #[qproperty(i32, conversation_revision, cxx_name = "conversationRevision")]
        #[qproperty(i32, running_campaigns, cxx_name = "runningCampaigns")]
        #[qproperty(i32, colors_revision, cxx_name = "colorsRevision")]
        type ChatClient = super::ChatClientRust;

        #[qinvokable]
        fn login(self: Pin<&mut Self>, account: &QString, password: &QString, remember: bool);
        /// Off the Qt thread: the keyring may ask to be unlocked first. `saved_password_loaded`
        /// follows ("" for none).
        #[qinvokable]
        fn load_saved_password(self: &Self, account: &QString);
        #[qinvokable]
        fn auto_login(self: &Self) -> bool;
        #[qinvokable]
        fn set_auto_login(self: &Self, on: bool);
        #[qinvokable]
        fn remember_password(self: &Self) -> bool;
        #[qinvokable]
        fn set_remember_password(self: &Self, on: bool);
        #[qinvokable]
        fn dialog_size(self: &Self, name: &QString) -> QString;
        #[qinvokable]
        fn set_dialog_size(self: &Self, name: &QString, width: i32, height: i32);
        #[qinvokable]
        fn back_to_login(self: Pin<&mut Self>);
        #[qinvokable]
        fn connect_as(self: Pin<&mut Self>, character: &QString);
        #[qinvokable]
        fn disconnect(self: Pin<&mut Self>);
        #[qinvokable]
        fn reconnect(self: &Self);

        #[qinvokable]
        unsafe fn bind(self: Pin<&mut Self>, conversations: *mut RowModel, channels: *mut RowModel, friends: *mut RowModel);
        #[qinvokable]
        unsafe fn bind_conversation(self: Pin<&mut Self>, key: &QString, messages: *mut RowModel, members: *mut RowModel);
        #[qinvokable]
        fn unbind_conversation(self: Pin<&mut Self>, key: &QString);
        #[qinvokable]
        fn set_message_filter(self: Pin<&mut Self>, key: &QString, text: &QString);
        #[qinvokable]
        fn set_member_view(self: Pin<&mut Self>, key: &QString, filter: &QString, by_status: bool);
        /// JSON `{mine, shared, overridden}`: for a channel, `shared` is its settings for every
        /// character and `overridden` the ones this character has its own of.
        #[qinvokable]
        fn conversation_settings(self: &Self, key: &QString) -> QString;
        #[qinvokable]
        fn set_conversation_setting(self: Pin<&mut Self>, key: &QString, name: &QString, value: &QVariant, mine: bool);
        #[qinvokable]
        fn clear_conversation_override(self: Pin<&mut Self>, key: &QString, name: &QString);
        #[qinvokable]
        fn conversation_info(self: &Self, key: &QString) -> QMap_QString_QVariant;
        #[qinvokable]
        fn select(self: Pin<&mut Self>, key: &QString);
        #[qinvokable]
        fn open_private(self: Pin<&mut Self>, name: &QString);
        #[qinvokable]
        fn close(self: Pin<&mut Self>, key: &QString);
        #[qinvokable]
        fn set_pinned(self: Pin<&mut Self>, key: &QString, pinned: bool);
        #[qinvokable]
        fn dismiss_info(self: Pin<&mut Self>, key: &QString);
        #[qinvokable]
        fn move_conversation(self: Pin<&mut Self>, key: &QString, to: &QString);
        /// Returns an error message or "".
        #[qinvokable]
        fn send(self: Pin<&mut Self>, key: &QString, text: &QString, ad: bool) -> QString;
        #[qinvokable]
        fn typed(self: Pin<&mut Self>, key: &QString, text: &QString);
        #[qinvokable]
        fn draft(self: &Self, key: &QString) -> QString;
        #[qinvokable]
        fn set_draft(self: Pin<&mut Self>, key: &QString, text: &QString);
        #[qinvokable]
        /// `minutes`: 0 never, negative keeps the running timer.
        fn set_status(self: Pin<&mut Self>, status: &QString, message: &QString, minutes: i32);
        /// JSON `{private: [{name, gender, status}], channels: [{id, name}]}`.
        #[qinvokable]
        fn recent_conversations(self: &Self) -> QString;
        #[qinvokable]
        fn status_history(self: &Self) -> QStringList;
        #[qinvokable]
        fn join(self: Pin<&mut Self>, channel: &QString);
        #[qinvokable]
        fn open_channel(self: Pin<&mut Self>, channel: &QString);
        #[qinvokable]
        fn set_view(self: Pin<&mut Self>, key: &QString, mode: &QString);
        #[qinvokable]
        fn set_focused(self: Pin<&mut Self>, focused: bool);
        #[qinvokable]
        fn set_idle(self: Pin<&mut Self>, idle: bool);
        #[qinvokable]
        fn request_channels(self: Pin<&mut Self>);
        #[qinvokable]
        fn set_channel_filter(self: Pin<&mut Self>, filter: &QString, rooms: bool);

        #[qinvokable]
        fn set_setting(self: &Self, name: &QString, value: &QVariant);
        #[qinvokable]
        fn setting_problem(self: &Self, name: &QString, value: &QString) -> QString;
        #[qinvokable]
        fn set_override(self: Pin<&mut Self>, name: &QString, value: &QVariant);
        #[qinvokable]
        fn clear_override(self: Pin<&mut Self>, name: &QString);
        #[qinvokable]
        fn settings_schema(self: &Self) -> QString;
        #[qinvokable]
        fn restore_defaults(self: &Self, characters: bool);
        #[qinvokable]
        fn pending_restart(self: &Self) -> QString;
        #[qinvokable]
        fn request_restart(self: &Self);
        #[qinvokable]
        fn check_updates(self: Pin<&mut Self>);
        #[qinvokable]
        fn update_tools(self: &Self);

        #[qinvokable]
        fn user(self: &Self, name: &QString, key: &QString) -> QMap_QString_QVariant;
        #[qinvokable]
        fn toggle_ignore(self: Pin<&mut Self>, name: &QString);
        #[qinvokable]
        fn toggle_hidden(self: &Self, name: &QString);
        #[qinvokable]
        fn unhide_all(self: &Self);
        #[qinvokable]
        fn toggle_watch(self: Pin<&mut Self>, name: &QString, key: &QString);
        /// JSON `[{channel, time, raw, html, overlays}]`.
        #[qinvokable]
        fn ad_log(self: &Self, name: &QString) -> QString;
        #[qinvokable]
        fn shared_channels(self: &Self, name: &QString) -> QString;

        /// `message_in`: the conversation key if the text is a message there, else "".
        #[qinvokable]
        fn bbcode(self: &Self, text: &QString, revealed: &QList_i32, message_in: &QString) -> QMap_QString_QVariant;
        #[qinvokable]
        fn bbcode_source(self: &Self, text: &QString, revealed: &QList_i32, from: i32, to: i32) -> QString;
        #[qinvokable]
        fn bbcode_syntax(self: &Self) -> QString;
        #[qinvokable]
        fn is_url(self: &Self, text: &QString) -> bool;
        /// JSON of `bbcode::Analysis`; `from..to` is what was just typed or pasted (`from` < 0:
        /// none).
        #[qinvokable]
        fn input_analysis(self: &Self, key: &QString, text: &QString, from: i32, to: i32) -> QString;
        #[qinvokable]
        fn set_background(self: Pin<&mut Self>, color: &QString);

        #[qinvokable]
        fn eicon_search(self: &Self, query: &QString) -> QStringList;
        #[qinvokable]
        fn eicon_favorites(self: &Self) -> QStringList;
        #[qinvokable]
        fn recent_eicons(self: &Self) -> QStringList;
        #[qinvokable]
        fn note_eicon(self: Pin<&mut Self>, name: &QString);
        #[qinvokable]
        fn eicon_status(self: &Self) -> QString;
        #[qinvokable]
        fn refresh_eicons(self: Pin<&mut Self>, max_age: i32);
        #[qinvokable]
        fn favorite_eicon(self: &Self, name: &QString) -> i32;
        #[qinvokable]
        fn set_favorite_eicon(self: Pin<&mut Self>, name: &QString, level: i32);
        #[qinvokable]
        fn slash_help(self: &Self, key: &QString) -> QString;
        #[qinvokable]
        fn snippets(self: &Self) -> QString;
        /// `index` -1: a new one. Kept in place when it stays at its level.
        #[qinvokable]
        fn save_snippet(self: Pin<&mut Self>, all: bool, index: i32, text: &QString, to_all: bool);

        #[qinvokable]
        fn open_profile(self: &Self, name: &QString, refresh: bool);
        #[qinvokable]
        fn hover_name(self: Pin<&mut Self>, name: &QString);
        #[qinvokable]
        fn prefetch_name(self: &Self, name: &QString);
        #[qinvokable]
        fn profile_url(self: &Self, name: &QString) -> QString;
        #[qinvokable]
        fn profile_view(self: &Self, name: &QString, compare: &QString) -> QString;
        #[qinvokable]
        fn profile_description(self: &Self, name: &QString) -> QString;
        #[qinvokable]
        fn guestbook_bbcode(self: &Self, text: &QString) -> QString;
        #[qinvokable]
        fn profile_part(self: &Self, name: &QString, part: &QString, page: i32, id: i32);
        #[qinvokable]
        fn set_bookmark(self: &Self, name: &QString, on: bool);
        #[qinvokable]
        fn cached_memo(self: &Self, name: &QString) -> QString;
        #[qinvokable]
        fn save_memo(self: &Self, name: &QString, memo: &QString);
        #[qinvokable]
        fn friend_action(self: &Self, name: &QString, action: &QString, a: &QString, b: &QString, request: i32);
        #[qinvokable]
        fn report(self: Pin<&mut Self>, key: &QString, name: &QString, text: &QString, request: i32);

        #[qinvokable]
        fn preview_resolve(self: &Self, url: &QString, fresh: bool, request: i32);
        #[qinvokable]
        fn can_preview(self: &Self, url: &QString) -> bool;
        #[cfg(feature = "dev")]
        #[qinvokable]
        fn preview_playback_failed(self: &Self, link: &QString, media: &QString, error: &QString);

        #[qinvokable]
        fn ads(self: &Self) -> QString;
        #[qinvokable]
        fn set_ads(self: Pin<&mut Self>, json: &QString);
        #[qinvokable]
        fn ad_max(self: &Self) -> i32;
        #[qinvokable]
        fn ad_channels(self: &Self) -> QString;
        #[qinvokable]
        fn ad_campaigns(self: &Self) -> QString;
        #[qinvokable]
        fn start_ads(self: Pin<&mut Self>, json: &QString);
        #[qinvokable]
        fn campaign_action(self: Pin<&mut Self>, key: &QString, action: &QString);

        #[qinvokable]
        fn export_directory(self: &Self) -> QString;

        #[qinvokable]
        fn load_search(self: &Self);
        #[qinvokable]
        fn search(self: Pin<&mut Self>, query: &QString);
        #[qinvokable]
        fn search_history(self: &Self) -> QString;

        #[cfg(feature = "dev")]
        #[qinvokable]
        fn dev_grab(self: &Self, path: &QString) -> bool;
        #[cfg(feature = "dev")]
        #[qinvokable]
        fn dev_members_match(self: &Self, key: &QString) -> bool;
        #[cfg(feature = "dev")]
        #[qinvokable]
        fn dev_key(self: &Self, key: i32, modifiers: i32);
        #[cfg(feature = "dev")]
        #[qinvokable]
        fn dev_mouse(self: &Self, what: i32, x: f64, y: f64);

        #[qsignal]
        fn notified(self: Pin<&mut Self>, title: QString, body: QString, key: QString, avatar: QString);
        #[qsignal]
        fn saved_password_loaded(self: Pin<&mut Self>, account: QString, password: QString);
        #[qsignal]
        fn unsent(self: Pin<&mut Self>, key: QString, text: QString, ad: bool);
        #[qsignal]
        fn profile_loaded(self: Pin<&mut Self>, name: QString, error: QString);
        #[qsignal]
        fn bookmark_changed(self: Pin<&mut Self>, name: QString, on: bool);
        #[qsignal]
        fn memo_saved(self: Pin<&mut Self>, name: QString, memo: QString);
        #[qsignal]
        fn profile_part_loaded(self: Pin<&mut Self>, name: QString, part: QString, json: QString);
        #[qsignal]
        fn preview_resolved(self: Pin<&mut Self>, url: QString, media: QString);
        #[qsignal]
        fn reported(self: Pin<&mut Self>, request: i32, error: QString);
        #[qsignal]
        fn newer_release(self: Pin<&mut Self>, version: QString, page: QString);
        #[qsignal]
        fn sound_requested(self: Pin<&mut Self>, file: QString, volume: i32);
        #[qsignal]
        fn logging_out(self: Pin<&mut Self>);
        #[qsignal]
        fn eicons_changed(self: Pin<&mut Self>);
        #[qsignal]
        fn search_ready(self: Pin<&mut Self>, json: QString);
        #[qsignal]
        fn search_results(self: Pin<&mut Self>, json: QString);
        #[qsignal]
        fn search_failed(self: Pin<&mut Self>, error: QString);
    }

    impl cxx_qt::Threading for ChatClient {}
    impl cxx_qt::Initialize for ChatClient {}
}

#[path = "previews.rs"]
mod previews;
#[path = "profiles.rs"]
pub(crate) mod profiles;
#[path = "searches.rs"]
mod searches;
#[path = "adposts.rs"]
mod adposts;

use crate::rows::{Row, model, qobject::RowModel};
use crate::qapp::{args, translate, translate_n};
use crate::row;
use crate::services::{self, LogWrite, rt};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QMap, QMapPair_QString_QVariant, QString, QStringList, QVariant};
use serde_json::{Map, Value, json};
use fcq_core::api::Account;
use fcq_core::bbcode::{self, Rendered};
use fcq_core::export::Names;
use fcq_core::logs;
use fcq_core::proto::Client;
use fcq_core::session::{self, Command, Event, Timing};
use fcq_core::settings::{self, CharacterData, Global, Settings, Shared};
use fcq_core::slash::{self, Action};
use fcq_core::state::{Change, Effect, Key, State};
use std::collections::{HashMap, HashSet};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

const KEYRING_SERVICE: &str = fcq_core::branding::ID;

/// Until the keyring service answers, each use asks again.
fn keyring_entry(user: &str) -> keyring_core::Result<keyring_core::Entry> {
    static READY: Mutex<bool> = Mutex::new(false);
    let mut ready = READY.locked();
    if !*ready {
        #[cfg(windows)]
        keyring_core::set_default_store(windows_native_keyring_store::Store::new().map_err(|_| keyring_core::Error::NoDefaultStore)?);
        #[cfg(target_os = "linux")]
        keyring_core::set_default_store(dbus_secret_service_keyring_store::Store::new().map_err(|_| keyring_core::Error::NoDefaultStore)?);
        *ready = true;
    }
    drop(ready);
    keyring_core::Entry::new(KEYRING_SERVICE, user)
}
const BACKLOG: usize = 20;

fn accounts() -> &'static Mutex<HashMap<String, Arc<Account>>> {
    static A: OnceLock<Mutex<HashMap<String, Arc<Account>>>> = OnceLock::new();
    A.get_or_init(Default::default)
}

/// One copy shared by all tabs, so a tab can't write back a stale one.
pub(crate) fn global() -> std::sync::MutexGuard<'static, Global> {
    static G: OnceLock<Mutex<Global>> = OnceLock::new();
    G.get_or_init(|| Mutex::new(settings::load(&global_file()))).locked()
}

pub(crate) fn startup_global() -> &'static Global {
    static S: OnceLock<Global> = OnceLock::new();
    S.get_or_init(|| global().clone())
}

fn global_file() -> std::path::PathBuf {
    settings::config_dir().join("settings.json")
}

/// Text size applies once, at start: controls take a font at creation only.
pub(crate) fn apply_look(s: &Settings) {
    crate::qapp::ffi::apply_look(&s.theme, if s.custom_font_size { s.font_size as f64 } else { 0.0 }, &settings::cache_dir().to_string_lossy());
}

pub(crate) fn save_global(g: &Global) {
    saved(&global_file(), settings::save_changed(&global_file(), g));
}

static NO_LISTEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn single_instance_failed() {
    NO_LISTEN.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Says so in every console once per run of failures, not at each save.
pub(crate) fn report(failing: &std::sync::atomic::AtomicBool, result: Result<(), String>) {
    use std::sync::atomic::Ordering::Relaxed;
    let Err(text) = result else { return failing.store(false, Relaxed) };
    eprintln!("{text}");
    if !failing.swap(true, Relaxed) {
        clients().locked().retain(|t| {
            let text = text.clone();
            t.queue_guarded(move |obj| obj.with_state(|s| s.problem(&text, now()))).is_ok()
        });
    }
}

fn saved(path: &std::path::Path, result: std::io::Result<()>) {
    static FAILING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    report(&FAILING, result.map_err(|e| args(&translate("Client", "Couldn't save settings to %1: %2"), &[&path.display().to_string(), &e.to_string()])));
}

pub(crate) fn shared() -> std::sync::MutexGuard<'static, Shared> {
    static S: OnceLock<Mutex<Shared>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(settings::load(&shared_file()))).locked()
}

fn shared_file() -> std::path::PathBuf {
    settings::config_dir().join("shared.json")
}

pub(crate) fn bring_over_settings(root: &std::path::Path, want: settings::ImportChoice, store: bool) -> settings::Brought {
    let mut all = shared();
    if !store {
        return settings::bring_over(root, &characters_dir(), want, false, &mut all.clone());
    }
    let brought = settings::bring_over(root, &characters_dir(), want, true, &mut all);
    save_shared(&all);
    every_client(qobject::ChatClient::reload_settings);
    brought
}

fn characters_dir() -> std::path::PathBuf {
    settings::config_dir().join("characters")
}

fn save_shared(s: &Shared) {
    saved(&shared_file(), settings::save(&shared_file(), s));
}

fn ad_log() -> &'static Arc<Mutex<fcq_core::state::AdLog>> {
    static L: OnceLock<Arc<Mutex<fcq_core::state::AdLog>>> = OnceLock::new();
    L.get_or_init(Default::default)
}

fn clients() -> &'static Mutex<Vec<cxx_qt::CxxQtThread<qobject::ChatClient>>> {
    static C: OnceLock<Mutex<Vec<cxx_qt::CxxQtThread<qobject::ChatClient>>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

fn every_client(f: fn(Pin<&mut qobject::ChatClient>)) {
    clients().locked().retain(|t| t.queue_guarded(f).is_ok());
}

/// Folders that aren't absolute (they'd land wherever FCQ was started) and proxies that aren't
/// [user:password@]host:port.
fn refusal(name: &str, value: &Value) -> Option<&'static str> {
    let v = value.as_str().map(str::trim).filter(|v| !v.is_empty())?;
    match name {
        "log_export_dir" => settings::expand_dir(v).is_none().then_some("folder"),
        "proxy_address" => fcq_core::net::parse_address(v).is_none().then_some("address"),
        _ => None,
    }
}

fn clear_saved_overrides() {
    services::flush();
    let open = open_characters().locked().clone();
    let Ok(dir) = std::fs::read_dir(characters_dir()) else { return };
    for path in dir.flatten().map(|e| fcq_core::logs::past_devices(e.path())) {
        let Some(name) = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json")) else { continue };
        if open.contains(&name.to_lowercase()) {
            continue;
        }
        let Some(mut data) = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<CharacterData>(&t).ok()) else { continue };
        if data.overrides.is_empty() {
            continue;
        }
        data.overrides.clear();
        saved(&path, settings::save(&path, &data));
    }
}

/// The same character can't be opened twice.
fn open_characters() -> &'static Mutex<std::collections::HashSet<String>> {
    static C: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

pub(crate) fn is_open(character: &str) -> bool {
    open_characters().locked().contains(&character.to_lowercase())
}

fn http() -> reqwest::Client {
    static H: OnceLock<reqwest::Client> = OnceLock::new();
    H.get_or_init(fcq_core::net::client).clone()
}

fn api_http() -> reqwest::Client {
    static H: OnceLock<reqwest::Client> = OnceLock::new();
    H.get_or_init(fcq_core::net::api_client).clone()
}

/// A panic can't unwind through Qt: it would abort the process.
fn guarded<T>(what: &str, fallback: T, f: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| {
        eprintln!("{}: recovered from an internal error while handling {what}; please report the message above", fcq_core::branding::DISPLAY_NAME);
        fallback
    })
}

fn first_sight(recent: &mut Vec<String>, item: &str) -> bool {
    if recent.iter().any(|r| r == item) {
        return false;
    }
    if recent.len() == 2 {
        recent.remove(0);
    }
    recent.push(item.to_string());
    true
}

pub(crate) trait Locked<T> {
    fn locked(&self) -> std::sync::MutexGuard<'_, T>;
}

impl<T> Locked<T> for Mutex<T> {
    fn locked(&self) -> std::sync::MutexGuard<'_, T> {
        self.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

pub(crate) trait QueueGuarded<T: cxx_qt::Threading> {
    fn queue_guarded(&self, f: impl FnOnce(Pin<&mut T>) + Send + 'static) -> Result<(), cxx_qt::ThreadingQueueError>;
}

impl<T: cxx_qt::Threading> QueueGuarded<T> for cxx_qt::CxxQtThread<T> {
    fn queue_guarded(&self, f: impl FnOnce(Pin<&mut T>) + Send + 'static) -> Result<(), cxx_qt::ThreadingQueueError> {
        self.queue(move |obj| guarded("a background task", (), || f(obj)))
    }
}

fn now() -> u32 {
    settings::now_secs() as u32
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

static BACKGROUND: AtomicU32 = AtomicU32::new(0);

/// F-Chat 1.0's gender colors (and gray for unknown)
pub fn gender_color(gender: &str, background: u32) -> String {
    let rgb = bbcode::readable(bbcode::gender_rgb(gender), background);
    format!("#{rgb:06x}")
}

fn name_color(state: &State, name: &str, green: bool) -> Option<String> {
    if green && state.settings.color_bookmarks && (state.is_friend(name) || state.is_bookmarked(name)) {
        return Some(format!("#{:06x}", bbcode::readable(0x66cc33, background())));
    }
    Some(gender_color(state.character(name).map_or("", |c| &c.gender), background()))
}

/// For bookmarks in channels/search results
fn green_in(key: &Key) -> bool {
    matches!(key, Key::Channel(_))
}

fn with_context<R>(state: &State, revealed: &[usize], green: bool, f: impl FnOnce(&bbcode::Context) -> R) -> R {
    let s = &state.settings;
    let channel_title = |id: &str| {
        state.channel_index(&id.to_lowercase()).map(|i| state.channels[i].conv.name.clone()).or_else(|| {
            state.official.iter().chain(&state.rooms).find(|l| l.id.eq_ignore_ascii_case(id)).map(|l| l.name.clone())
        })
    };
    let channel_members = |id: &str| {
        let id = id.to_lowercase();
        state.channel_index(&id).map(|i| state.channels[i].members.len()).filter(|&n| n > 0).or_else(|| {
            state.official.iter().chain(&state.rooms).find(|l| l.id == id).map(|l| l.members as usize)
        })
    };
    let cx = bbcode::Context {
        background: background(),
        animate: s.animated_eicons,
        revealed,
        user_color: &|n| name_color(state, n, green),
        channel_title: &channel_title,
        channel_members: &channel_members,
        disabled: bbcode::tag_mask(&s.disallowed_tags),
        fancy: s.standardize_fancy_chat,
        ..Default::default()
    };
    f(&cx)
}

fn render(state: &State, text: &str, revealed: &[usize], green: bool) -> Rendered {
    with_context(state, revealed, green, |cx| bbcode::chat(text, cx))
}

fn render_bbcode_profile(state: Option<&State>, data: &Value, text: &str) -> Vec<bbcode::Block> {
    let inlines = fcq_core::profile::inlines(data);
    let user_color = |n: &str| state.and_then(|s| name_color(s, n, false));
    let disabled = state.map_or(0, |s| bbcode::tag_mask(&s.settings.disallowed_tags));
    let cx = bbcode::Context {
        background: background(),
        animate: state.is_none_or(|s| s.settings.animated_eicons),
        user_color: &user_color,
        inlines: &|id| inlines.get(id).cloned(),
        hide_inline: &|i| fcq_core::profile::hides_inline(data, i),
        disabled,
        fancy: state.is_some_and(|s| s.settings.standardize_fancy_profiles),
        ..Default::default()
    };
    bbcode::blocks(&bbcode::parse(text, bbcode::Set::Profile, &|id| inlines.contains_key(id), disabled), &cx)
}

fn plain_settings() -> (bool, u64, bool) {
    let s = &global().settings;
    (s.animated_eicons, bbcode::tag_mask(&s.disallowed_tags), s.standardize_fancy_chat)
}

pub(crate) fn background() -> u32 {
    BACKGROUND.load(Ordering::Relaxed)
}

pub(crate) fn render_plain(text: &str, revealed: &[usize], names: Option<&Names>) -> Rendered {
    let (animate, disabled, fancy) = plain_settings();
    let background = background();
    let user_color = |n: &str| names.map(|w| gender_color(w.gender(n), background));
    bbcode::chat(text, &bbcode::Context { background, animate, revealed, user_color: &user_color, disabled, fancy, ..Default::default() })
}

pub(crate) fn source_plain(text: &str, revealed: &[usize], from: i32, to: i32) -> QString {
    let (_, disabled, fancy) = plain_settings();
    let cx = bbcode::Context { revealed, disabled, fancy, ..Default::default() };
    qs(&bbcode::chat_source(text, &cx, from.max(0) as usize, to.max(0) as usize))
}

pub(crate) const MESSAGE_ROLES: [&str; 12] =
    ["seq", "kind", "sender", "html", "time", "highlight", "nameColor", "own", "raw", "overlays", "rank", "pending"];

pub(crate) fn rendered_map(r: Rendered) -> QMap<QMapPair_QString_QVariant> {
    let mut m = QMap::default();
    let overlays: QStringList = r.overlays.iter().map(|o| qs(o)).collect();
    m.insert(qs("html"), QVariant::from(&qs(&r.html)));
    m.insert(qs("overlays"), QVariant::from(&overlays));
    m
}

pub(crate) fn revealed(list: &QList<i32>) -> Vec<usize> {
    list.iter().filter_map(|&i| usize::try_from(i).ok()).collect()
}

struct View {
    messages: Option<NonNull<RowModel>>,
    members: Option<NonNull<RowModel>>,
    shown: Vec<u64>,
    filter: String,
    member_filter: String,
    by_status: bool,
    member_names: Vec<String>,
}

#[derive(Default)]
pub struct ChatClientRust {
    phase: QString,
    error: QString,
    account: QString,
    characters: QStringList,
    default_character: QString,
    character: QString,
    selected: QString,
    own_status: QString,
    own_status_message: QString,
    own_status_reset_at: i64,
    own_name_color: QString,
    mentions: bool,
    unread: bool,
    settings: QMap<QMapPair_QString_QVariant>,
    global_settings: QMap<QMapPair_QString_QVariant>,
    startup_settings: QMap<QMapPair_QString_QVariant>,
    conversation_revision: i32,
    running_campaigns: i32,
    shown_info: Option<(QMap<QMapPair_QString_QVariant>, QMap<QMapPair_QString_QVariant>)>,
    colors_revision: i32,
    background: u32,

    acct: Option<Arc<Account>>,
    registered: Option<String>,
    state: Option<State>,
    cmd: Option<mpsc::UnboundedSender<Command>>,
    conversations: Option<NonNull<RowModel>>,
    channels: Option<NonNull<RowModel>>,
    friends: Option<NonNull<RowModel>>,
    views: HashMap<Key, View>,
    own_typing: HashMap<String, (&'static str, u64)>,
    channel_filter: (String, bool),
    show_on_join: Option<String>,
    joined_ids: Vec<String>,
    hovered: String,
    preview: Mutex<Option<tokio::task::AbortHandle>>,
    relations: u64,
    /// Events from an older session are dropped.
    session: u64,
    connection: Arc<std::sync::atomic::AtomicU64>,
}

impl cxx_qt::Initialize for qobject::ChatClient {
    fn initialize(mut self: Pin<&mut Self>) {
        clients().locked().push(self.qt_thread());
        let account = global().account.clone();
        self.as_mut().set_account(qs(&account));
        self.as_mut().set_startup_settings(to_map(&serde_json::to_value(startup_global()).unwrap_or_default()));
        self.as_mut().refill_settings();
        self.as_mut().set_phase(qs("login"));
        // `dev`: FCQ_DEV_LOGIN=account:password:character logs in. With `character,character,...`
        // tabs take them in turn (`--dev-tabs`).
        #[cfg(feature = "dev")]
        if let Ok(v) = std::env::var("FCQ_DEV_LOGIN") {
            static TABS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let mut parts = v.splitn(3, ':').map(str::to_string);
            let (a, p, c) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), parts.next());
            let tab = TABS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let c = c.and_then(|c| c.split(',').nth(tab).or(c.split(',').next_back()).map(str::to_string));
            if let Some(c) = c {
                let done = std::cell::Cell::new(false);
                self.as_mut().on_phase_changed(move |obj| {
                    // Only the first time: logging out must stay on character select.
                    if obj.phase.to_string() == "characters" && !done.replace(true) {
                        obj.connect_as(&qs(&c));
                    }
                }).release();
            }
            self.login_inner(a, p, None);
        }
    }
}

impl Drop for ChatClientRust {
    fn drop(&mut self) {
        if let Some(c) = self.registered.take() {
            open_characters().locked().remove(&c);
        }
    }
}

impl qobject::ChatClient {
    fn login(self: Pin<&mut Self>, account: &QString, password: &QString, remember: bool) {
        self.login_inner(account.to_string(), password.to_string(), Some(remember));
    }

    fn login_inner(mut self: Pin<&mut Self>, name: String, password: String, remember: Option<bool>) {
        if self.phase.to_string() == "logging-in" {
            return;
        }
        let name = name.trim().to_string();
        self.as_mut().set_phase(qs("logging-in"));
        self.as_mut().set_error(QString::default());
        let thread = self.qt_thread();
        rt().spawn(async move {
            let acct = {
                let mut map = accounts().locked();
                let slot = map.entry(name.to_lowercase()).or_insert_with(|| Account::create(api_http(), &name, &password));
                if !slot.password_matches(&password) {
                    *slot = Account::create(api_http(), &name, &password);
                }
                slot.clone()
            };
            let result = acct.characters().await;
            let mut keyring_error = None;
            if let (Ok(_), Some(remember)) = (&result, remember) {
                let (n, p) = (name.to_lowercase(), password.clone());
                keyring_error = tokio::task::spawn_blocking(move || {
                    match keyring_entry(&n).and_then(|e| if remember { e.set_password(&p) } else { e.delete_credential() }) {
                        Err(keyring_core::Error::NoEntry | keyring_core::Error::NoDefaultStore) if !remember => Ok(()),
                        r => r,
                    }
                })
                .await
                .ok()
                .and_then(Result::err);
            }
            let _ = thread.queue_guarded(move |mut obj| match result {
                Ok((chars, default)) => {
                    {
                        let mut g = global();
                        g.account = name.clone();
                        save_global(&g);
                    }
                    if let Some(e) = keyring_error {
                        let why = if matches!(e, keyring_core::Error::NoDefaultStore) { translate("Client", "no keyring service is running") } else { e.to_string() };
                        obj.as_mut().set_error(qs(&args(&translate("Client", "Your password wasn't saved: %1"), &[&why])));
                    }
                    let mut r = obj.as_mut().rust_mut();
                    r.session += 1;
                    r.acct = Some(acct);
                    obj.as_mut().set_characters(chars.iter().map(|c| qs(c)).collect());
                    obj.as_mut().set_default_character(qs(default.as_deref().unwrap_or_default()));
                    obj.as_mut().set_account(qs(&name));
                    obj.set_phase(qs("characters"));
                }
                Err(e) => {
                    obj.as_mut().set_error(qs(&e.to_string()));
                    obj.set_phase(qs("login"));
                }
            });
        });
    }

    fn auto_login(&self) -> bool {
        global().auto_login
    }

    fn set_auto_login(&self, on: bool) {
        let mut g = global();
        g.auto_login = on;
        save_global(&g);
    }

    fn remember_password(&self) -> bool {
        global().remember_password
    }

    fn set_remember_password(&self, on: bool) {
        let mut g = global();
        g.remember_password = on;
        save_global(&g);
    }

    fn dialog_size(&self, name: &QString) -> QString {
        global().dialog_sizes.get(&name.to_string()).map_or_else(QString::default, |(w, h)| qs(&format!("{w},{h}")))
    }

    fn set_dialog_size(&self, name: &QString, width: i32, height: i32) {
        let mut g = global();
        g.dialog_sizes.insert(name.to_string(), (width.max(0) as u32, height.max(0) as u32));
        save_global(&g);
    }

    fn back_to_login(mut self: Pin<&mut Self>) {
        let mut r = self.as_mut().rust_mut();
        r.session += 1;
        r.acct = None;
        self.set_phase(qs("login"));
    }

    fn load_saved_password(&self, account: &QString) {
        let (name, thread) = (account.to_string(), self.qt_thread());
        rt().spawn(async move {
            let n = name.trim().to_lowercase();
            let password = tokio::task::spawn_blocking(move || keyring_entry(&n).and_then(|e| e.get_password()).unwrap_or_default())
                .await
                .unwrap_or_default();
            let _ = thread.queue_guarded(move |obj| obj.saved_password_loaded(qs(&name), qs(&password)));
        });
    }

    /// Apart from settings.json and shared.json, which a character could be named
    /// (case-insensitively, on Windows and macOS). `None` for names unsafe as a file name.
    fn character_file(name: &str) -> Option<std::path::PathBuf> {
        if !fcq_core::logs::safe_component(name) {
            return None;
        }
        Some(fcq_core::logs::past_devices(characters_dir().join(format!("{name}.json"))))
    }

    fn connect_as(mut self: Pin<&mut Self>, character: &QString) {
        let Some(acct) = self.acct.clone() else { return };
        let name = character.to_string();
        self.as_mut().set_error(QString::default());
        let Some(file) = Self::character_file(&name) else {
            return self.set_error(qs(&args(&translate("Client", "%1 is not a valid character"), &[&format!("{name:?}")])));
        };
        if !open_characters().locked().insert(name.to_lowercase()) {
            return self.set_error(qs(&args(&translate("Client", "%1 is already connected in another tab."), &[&name])));
        }
        self.as_mut().rust_mut().registered = Some(name.to_lowercase());
        services::flush();
        let data: CharacterData = settings::load(&file);
        let (ctx, crx) = mpsc::unbounded_channel();
        let (etx, mut erx) = mpsc::unbounded_channel();
        #[cfg(feature = "dev")]
        let host = std::env::var("FCQ_HOST").unwrap_or_else(|_| global().host.clone());
        #[cfg(not(feature = "dev"))]
        let host = global().host.clone();
        rt().spawn(session::run(acct, name.clone(), host, Timing::default(), crx, etx));
        self.as_mut().rust_mut().session += 1;
        let session_id = self.session;
        let thread = self.qt_thread();
        rt().spawn(async move {
            while let Some(ev) = erx.recv().await {
                let handled = thread.queue_guarded(move |mut obj| {
                    if obj.session != session_id {
                        return;
                    }
                    let ok = guarded("a server message", false, || {
                        obj.as_mut().on_event(ev);
                        true
                    });
                    if !ok && let Some(state) = obj.as_mut().rust_mut().get_mut().state.as_mut() {
                        state.discard_effects();
                    }
                });
                if handled.is_err() {
                    break;
                }
            }
        });
        let alive = ctx.downgrade();
        let thread = self.qt_thread();
        rt().spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            loop {
                tick.tick().await;
                if alive.upgrade().is_none() {
                    break;
                }
                let queued = thread.queue_guarded(move |mut obj| {
                    if obj.session == session_id {
                        obj.as_mut().ad_tick();
                        obj.status_tick();
                    }
                });
                if queued.is_err() {
                    break;
                }
            }
        });
        let mut r = self.as_mut().rust_mut();
        let mut state = State::new(&name, data);
        state.ad_log = ad_log().clone();
        r.state = Some(state);
        r.cmd = Some(ctx);
        self.as_mut().reload_settings();
        self.as_mut().set_character(qs(&name));
        self.as_mut().set_phase(qs("connecting"));
        self.as_mut().refresh_eicons(24 * 3600);
        self.sync_all();
    }

    fn status_tick(mut self: Pin<&mut Self>) {
        let at = self.own_status_reset_at;
        if at > 0 && now_ms() as i64 >= at {
            self.as_mut().set_own_status_reset_at(0);
            self.as_mut().with_state(State::status_timer_expired);
        }
        self.with_state(|s| s.idle_tick(now_ms()));
    }

    fn disconnect(mut self: Pin<&mut Self>) {
        self.as_mut().set_own_status_reset_at(0);
        if let Some(cmd) = self.as_mut().rust_mut().cmd.take() {
            let _ = cmd.send(Command::Close);
        }
        if let Some(c) = self.as_mut().rust_mut().registered.take() {
            open_characters().locked().remove(&c);
        }
        self.as_mut().rust_mut().session += 1;
        self.as_mut().logging_out();
        for m in [self.conversations, self.channels] {
            if let Some(m) = model(m) {
                m.reset(Vec::new());
            }
        }
        let mut r = self.as_mut().rust_mut();
        r.state = None;
        r.shown_info = None;
        r.views.clear();
        r.own_typing.clear();
        r.show_on_join = None;
        r.joined_ids.clear();
        let left = self.character.clone();
        if !left.is_empty() {
            self.as_mut().set_default_character(left);
        }
        self.as_mut().refill_settings();
        self.as_mut().set_character(QString::default());
        self.as_mut().set_selected(QString::default());
        self.as_mut().set_error(QString::default());
        let phase = if self.acct.is_some() { "characters" } else { "login" };
        self.set_phase(qs(phase));
    }

    unsafe fn bind(mut self: Pin<&mut Self>, conversations: *mut RowModel, channels: *mut RowModel, friends: *mut RowModel) {
        let mut r = self.as_mut().rust_mut();
        r.conversations = NonNull::new(conversations);
        r.channels = NonNull::new(channels);
        r.friends = NonNull::new(friends);
        self.sync_all();
    }

    fn set_message_filter(mut self: Pin<&mut Self>, key: &QString, text: &QString) {
        guarded("set_message_filter", (), move || {
            let key = Key::parse(&key.to_string());
            let filter = text.to_string().trim().to_lowercase();
            let mut r = self.as_mut().rust_mut();
            let Some(view) = r.views.get_mut(&key) else { return };
            view.filter = filter;
            self.sync_messages(&key);
        })
    }

    fn set_member_view(mut self: Pin<&mut Self>, key: &QString, filter: &QString, by_status: bool) {
        let key = Key::parse(&key.to_string());
        let filter = filter.to_string().trim().to_lowercase();
        let mut r = self.as_mut().rust_mut();
        let Some(view) = r.views.get_mut(&key) else { return };
        view.member_filter = filter;
        view.by_status = by_status;
        self.sync_members(&key);
    }

    fn conversation_settings(&self, key: &QString) -> QString {
        let Some(state) = self.state.as_ref() else { return QString::default() };
        let key = Key::parse(&key.to_string());
        let mine = state.conv_settings(&key);
        let (shared, overridden) = match &key {
            Key::Channel(id) => (
                state.shared.channels.get(id).cloned().unwrap_or_default(),
                state.data.channel_overrides.get(id).map(|o| o.keys().cloned().collect()).unwrap_or_default(),
            ),
            _ => (mine.clone(), Vec::new()),
        };
        qs(&json!({ "mine": mine, "shared": shared, "overridden": overridden }).to_string())
    }

    fn set_conversation_setting(self: Pin<&mut Self>, key: &QString, name: &QString, value: &QVariant, mine: bool) {
        let (key, name) = (Key::parse(&key.to_string()), name.to_string());
        let Some(state) = self.state.as_ref() else { return };
        let current = serde_json::to_value(state.conv_settings(&key)).unwrap_or_default();
        let Some(value) = from_qvariant(&current[name.as_str()], value) else { return };
        self.set_conversation_value(&key, name, value, mine);
    }

    fn set_conversation_value(mut self: Pin<&mut Self>, key: &Key, name: String, value: Value, mine: bool) {
        let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() else { return };
        let one = Map::from_iter([(name.clone(), value.clone())]);
        match key {
            Key::Private(partner) => {
                let s = state.data.pm_settings.entry(partner.clone()).or_default();
                *s = s.with_overrides(&one);
            }
            Key::Channel(id) if mine => {
                state.data.channel_overrides.entry(id.clone()).or_default().insert(name, value);
            }
            Key::Channel(id) => {
                let mut all = shared();
                let s = all.channels.entry(id.clone()).or_default();
                *s = s.with_overrides(&one);
                save_shared(&all);
                return every_client(Self::reload_settings);
            }
            Key::Console => return,
        }
        self.run(vec![Effect::Save]);
    }

    fn clear_conversation_override(mut self: Pin<&mut Self>, key: &QString, name: &QString) {
        let Key::Channel(id) = Key::parse(&key.to_string()) else { return };
        let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() else { return };
        let Some(own) = state.data.channel_overrides.get_mut(&id) else { return };
        own.remove(&name.to_string());
        if own.is_empty() {
            state.data.channel_overrides.remove(&id);
        }
        self.run(vec![Effect::Save]);
    }

    unsafe fn bind_conversation(mut self: Pin<&mut Self>, key: &QString, messages: *mut RowModel, members: *mut RowModel) {
        guarded("bind_conversation", (), move || {
            let key = Key::parse(&key.to_string());
            let view = View { messages: NonNull::new(messages), members: NonNull::new(members), shown: Vec::new(), filter: String::new(), member_filter: String::new(), by_status: false, member_names: Vec::new() };
            self.as_mut().rust_mut().views.insert(key.clone(), view);
            self.as_mut().sync_messages(&key);
            self.sync_members(&key);
        })
    }

    fn unbind_conversation(mut self: Pin<&mut Self>, key: &QString) {
        let key = Key::parse(&key.to_string());
        self.as_mut().rust_mut().views.remove(&key);
    }


    fn on_event(mut self: Pin<&mut Self>, ev: Event) {
        if let Event::Unsent(posts) = ev {
            return self.unsent_posts(posts);
        }
        let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() else { return };
        let fx = match ev {
            Event::Connecting { reconnect } => {
                let mut fx = state.connecting();
                if NO_LISTEN.swap(false, std::sync::atomic::Ordering::Relaxed) {
                    let text = args(&translate("Client", "%1 couldn't create its socket. Starting %1 again will make a second copy of the program."), &[fcq_core::branding::DISPLAY_NAME]);
                    fx.extend(state.problem(&text, now()));
                }
                for text in settings::set_aside_notes() {
                    fx.extend(state.problem(&text, now()));
                }
                self.connection.fetch_add(1, Ordering::Relaxed);
                self.as_mut().set_phase(qs(if reconnect { "reconnecting" } else { "connecting" }));
                fx
            }
            Event::Connected { reconnect } => {
                let fx = state.connected(reconnect, now_ms());
                self.as_mut().set_phase(qs("connected"));
                self.as_mut().fetch_relations();
                if !reconnect {
                    let name = self.character.to_string();
                    {
                        let mut g = global();
                        g.recent_characters.retain(|n| *n != name);
                        g.recent_characters.insert(0, name);
                        save_global(&g);
                    }
                    every_client(Self::refill_settings);
                }
                if reconnect {
                    // Rejoins are spaced 100 ms apart. Anything not back after 30 s failed.
                    let (thread, id, attempt) = (self.qt_thread(), self.session, self.connection.load(Ordering::Relaxed));
                    rt().spawn(async move {
                        tokio::time::sleep(Duration::from_secs(30)).await;
                        let _ = thread.queue_guarded(move |obj| {
                            if obj.session == id && obj.connection.load(Ordering::Relaxed) == attempt {
                                obj.with_state(|s| s.rejoin_timed_out());
                            }
                        });
                    });
                }
                fx
            }
            Event::Server(msg) => state.apply(msg, now()),
            Event::Posted(c) => state.posted(&c, now()),
            Event::Unsent(_) => unreachable!("handled above"),
            Event::BadFrame(e) => return eprintln!("bad frame: {e}"),
            Event::Closed { reconnecting, reason } => {
                let fx = state.disconnected();
                if !reconnecting {
                    self.as_mut().set_phase(qs("closed"));
                    self.as_mut().set_error(qs(reason.as_deref().unwrap_or_default()));
                }
                fx
            }
            Event::Stopped { reason } => {
                let fx = state.disconnected();
                self.as_mut().set_phase(qs("stopped"));
                self.as_mut().set_error(qs(&reason));
                fx
            }
        };
        self.run(fx);
    }

    fn unsent_posts(mut self: Pin<&mut Self>, posts: Vec<Client>) {
        self.as_mut().with_state(|s| s.unsent());
        for c in posts {
            let (key, text, ad) = match c {
                Client::Pri { recipient, message } => (Key::Private(recipient.to_lowercase()), message, false),
                Client::Msg { channel, message } => (Key::Channel(channel.to_lowercase()), message, false),
                Client::Lrp { channel, message } => {
                    if let Some(fx) = self.as_mut().rust_mut().get_mut().state.as_mut().and_then(|s| s.unsent_auto_ad(&channel, &message, now())) {
                        self.as_mut().run(fx);
                        continue;
                    }
                    (Key::Channel(channel.to_lowercase()), message, true)
                }
                _ => continue,
            };
            if self.views.contains_key(&key) {
                self.as_mut().unsent(qs(&key.to_string()), qs(&text), ad);
            } else {
                self.as_mut().with_state(|s| {
                    let draft = s.draft(&key);
                    let text = if draft.is_empty() { text } else { format!("{draft}\n{text}") };
                    s.set_draft(&key, &text)
                });
            }
        }
    }

    fn fetch_relations(self: Pin<&mut Self>) {
        let Some(acct) = self.acct.clone() else { return };
        let (thread, id) = (self.qt_thread(), self.session);
        rt().spawn(async move {
            let names = |v: &serde_json::Value, list: &str, field: Option<&str>| -> Vec<String> {
                v[list]
                    .as_array()
                    .map(|a| a.iter().filter_map(|x| field.map_or(x, |f| &x[f]).as_str().map(str::to_string)).collect())
                    .unwrap_or_default()
            };
            let bookmarks = acct.call::<serde_json::Value>("bookmark-list.php", &[]).await;
            let friends = acct.call::<serde_json::Value>("friend-list.php", &[]).await;
            let _ = thread.queue_guarded(move |mut obj| {
                if obj.session != id {
                    return;
                }
                let Some(state) = obj.as_mut().rust_mut().get_mut().state.as_mut() else { return };
                let mut fx = Vec::new();
                for e in [&friends, &bookmarks].into_iter().filter_map(|r| r.as_ref().err()) {
                    fx.extend(state.problem(&e.to_string(), now()));
                }
                let bookmarks = bookmarks.ok().map(|v| names(&v, "characters", None));
                let friends = friends.ok().map(|v| names(&v, "friends", Some("dest")));
                fx.extend(state.set_relations(friends, bookmarks));
                obj.run(fx);
            });
        });
    }

    fn run(mut self: Pin<&mut Self>, fx: Vec<Effect>) {
        let mut queue = std::collections::VecDeque::from(fx);
        while let Some(e) = queue.pop_front() {
            match e {
                Effect::Send(c) => self.send_cmd(Command::Send(c)),
                Effect::JoinQueue(ids) => {
                    if let Some(tx) = self.cmd.clone() {
                        let (connection, attempt) = (self.connection.clone(), self.connection.load(Ordering::Relaxed));
                        rt().spawn(async move {
                            for channel in ids {
                                if connection.load(Ordering::Relaxed) != attempt {
                                    break;
                                }
                                let _ = tx.send(Command::Send(Client::Jch { channel }));
                                tokio::time::sleep(Duration::from_millis(100)).await;
                            }
                        });
                    }
                }
                Effect::Log { key, name, record } => {
                    services::log(LogWrite { backend: services::log_backend(), character: self.character.to_string(), key, name, record })
                }
                Effect::Prefetch(name) => self.prefetch_profile(&name),
                Effect::Opened(key) => {
                    let character = self.character.to_string();
                    let Some(log_key) = self.state.as_ref().and_then(|s| s.conversation(&key).map(|c| c.log_key.clone())) else { continue };
                    let (thread, id) = (self.qt_thread(), self.session);
                    rt().spawn_blocking(move || {
                        let records = services::log_backend().open().and_then(|logs| logs.backlog(&character, &log_key, BACKLOG)).unwrap_or_else(|e| {
                            eprintln!("backlog {log_key}: {e}");
                            Vec::new()
                        });
                        let _ = thread.queue_guarded(move |mut obj| {
                            if obj.session != id {
                                return;
                            }
                            let Some(state) = obj.as_mut().rust_mut().get_mut().state.as_mut() else { return };
                            let fx = state.prepend_backlog(&key, records);
                            obj.run(fx);
                        });
                    });
                }
                Effect::Notify { key, title, body, avatar, sound } => {
                    // A note reaches every character logged in on the account. Store note
                    // ids so we don't notify for each character.
                    static RECENT_NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());
                    if sound == fcq_core::state::Sound::NewNote && !first_sight(&mut RECENT_NOTES.locked(), &body) {
                        continue;
                    }
                    let s = &self.state.as_ref().unwrap().settings;
                    let (play, volume, show) = (s.play_sound, s.sound_volume, s.notifications);
                    if play && let Some(file) = services::sound_file(sound) {
                        self.as_mut().sound_requested(qs(&file), volume as i32);
                    }
                    if show {
                        // Other clients send `&#39;`, which the server encodes again: decoded here
                        // as chat does. Plain text: the tray escapes it where the body is markup.
                        let (title, body) = (fcq_core::state::decode_html(&title), fcq_core::state::decode_html(&body));
                        self.as_mut().notified(qs(&title), qs(&body), qs(&key.to_string()), qs(&avatar.unwrap_or_default()));
                    }
                }
                Effect::SearchResults(names) => {
                    let json = self.search_rows(names);
                    self.as_mut().search_results(qs(&json));
                }
                Effect::Sound(sound) => {
                    let s = &self.state.as_ref().unwrap().settings;
                    if s.play_sound
                        && let Some(file) = services::sound_file(sound)
                    {
                        let volume = s.sound_volume as i32;
                        self.as_mut().sound_requested(qs(&file), volume);
                    }
                }
                Effect::SearchFailed(error) => self.as_mut().search_failed(qs(&error)),
                Effect::Save => {
                    let state = self.state.as_ref().unwrap();
                    if let Some(file) = Self::character_file(&state.me) {
                        let data = state.data.clone();
                        services::write_later(move || {
                            saved(&file, settings::save(&file, &data));
                        });
                    }
                }
                Effect::Changed(change) => match change {
                    Change::Conversations | Change::Friends => {
                        if matches!(change, Change::Friends) {
                            self.as_mut().relations_changed();
                        }
                        self.as_mut().sync_conversations();
                        self.as_mut().sync_friends();
                        let joined: Vec<String> = self.state.as_ref().map_or_else(Vec::new, |s| s.channels.iter().map(|c| c.id.clone()).collect());
                        if joined != self.joined_ids {
                            self.as_mut().rust_mut().joined_ids = joined;
                            self.as_mut().sync_channels();
                        }
                        if let Some(id) = self.show_on_join.clone()
                            && self.state.as_ref().is_some_and(|s| s.channel_index(&id).is_some())
                        {
                            self.as_mut().rust_mut().show_on_join = None;
                            queue.extend(self.as_mut().rust_mut().get_mut().state.as_mut().map_or_else(Vec::new, |s| s.select(Key::Channel(id))));
                        }
                    }
                    Change::Characters => {
                        self.as_mut().sync_conversations();
                        self.as_mut().sync_friends();
                        let keys: Vec<Key> = self.views.keys().cloned().collect();
                        for k in keys {
                            self.as_mut().sync_members(&k);
                        }
                    }
                    Change::Character(name) => self.as_mut().status_changed(&name),
                    Change::Messages(k) => self.as_mut().sync_messages(&k),
                    Change::Message(k, seq) => self.as_mut().sync_messages_with(&k, &|m| m.seq == seq),
                    Change::Members(id) => self.as_mut().sync_members(&Key::Channel(id)),
                    Change::Member(id, name) => self.as_mut().member_changed(&id, &name),
                    Change::ChannelList => {
                        self.as_mut().sync_channels();
                        self.as_mut().render_again_if(&|t| t.to_lowercase().contains("[session") || t.to_lowercase().contains("[channel"));
                    }
                    Change::Info(_) => self.as_mut().sync_conversations(),
                },
            }
        }
        self.sync_globals();
    }

    fn reconnect(&self) {
        self.send_cmd(Command::Reconnect);
    }

    fn send_cmd(&self, c: Command) {
        if let Some(tx) = &self.cmd {
            let _ = tx.send(c);
        }
    }


    fn sync_all(mut self: Pin<&mut Self>) {
        if self.state.is_none() {
            return;
        }
        self.as_mut().sync_conversations();
        self.as_mut().sync_channels();
        self.as_mut().sync_friends();
        let keys: Vec<Key> = self.views.keys().cloned().collect();
        for k in keys {
            self.as_mut().sync_messages(&k);
            self.as_mut().sync_members(&k);
        }
        self.sync_globals();
    }

    fn sync_conversations(mut self: Pin<&mut Self>) {
        let Some(state) = self.state.as_ref() else { return };
        let campaigns = state.channels.iter().filter(|c| c.campaign.is_some()).count() as i32;
        if let Some(m) = model(self.conversations) {
            m.sync(conversation_rows(state));
        }
        self.as_mut().set_running_campaigns(campaigns);
        self.bump_conversations();
    }

    /// Runs on every message anywhere, so it bumps only on a change.
    fn bump_conversations(mut self: Pin<&mut Self>) {
        let key = self.selected.clone();
        let info = self.conversation_info(&key);
        let partner = match Key::parse(&key.to_string()) {
            Key::Private(_) => info.get(&qs("name")).and_then(|n| n.value::<QString>()).map(|n| self.user(&n, &key)).unwrap_or_default(),
            _ => QMap::default(),
        };
        let shown = Some((info, partner));
        if self.shown_info == shown {
            return;
        }
        self.as_mut().rust_mut().shown_info = shown;
        let rev = self.conversation_revision + 1;
        self.as_mut().set_conversation_revision(rev);
    }

    fn sync_friends(self: Pin<&mut Self>) {
        let Some(state) = self.state.as_ref() else { return };
        if let Some(m) = model(self.friends) {
            m.sync(friend_rows(state));
        }
    }

    fn sync_channels(self: Pin<&mut Self>) {
        let Some(state) = self.state.as_ref() else { return };
        if let Some(m) = model(self.channels) {
            m.sync(channel_rows(state, &self.channel_filter.0, self.channel_filter.1));
        }
    }

    fn sync_globals(mut self: Pin<&mut Self>) {
        let Some(state) = self.state.as_ref() else { return };
        let me = state.character(&state.me);
        let selected = qs(&state.selected.to_string());
        let status = qs(me.map_or("online", |c| c.status.as_str()));
        let message = qs(me.map_or("", |c| c.status_msg.as_str()));
        let color = qs(&name_color(state, &state.me, false).unwrap_or_default());
        let mentions = state.has_mentions();
        let unread = state.has_unread_private();
        self.as_mut().set_selected(selected);
        self.as_mut().set_own_status(status);
        self.as_mut().set_own_status_message(message);
        self.as_mut().set_own_name_color(color);
        self.as_mut().set_mentions(mentions);
        self.set_unread(unread);
    }

    fn status_changed(mut self: Pin<&mut Self>, name: &str) {
        let Some(state) = self.state.as_ref() else { return };
        if state.private_index(name).is_some() {
            self.as_mut().sync_conversations();
        }
        let channels: Vec<Key> = self.views.keys().filter(|k| matches!(k, Key::Channel(_))).cloned().collect();
        for key in channels {
            let (Some(state), Some(view)) = (self.state.as_ref(), self.views.get(&key)) else { return };
            let Key::Channel(id) = &key else { continue };
            let Some(ch) = state.channel_index(id).map(|i| &state.channels[i]) else { continue };
            if view.by_status {
                if ch.members.iter().any(|m| m.name.eq_ignore_ascii_case(name)) {
                    let id = id.clone();
                    self.as_mut().member_changed(&id, name);
                }
                continue;
            }
            let found = shown_members(ch, &view.member_filter).enumerate().find(|(_, m)| m.name.eq_ignore_ascii_case(name));
            if let (Some((at, m)), Some(model)) = (found, model(view.members)) {
                model.update(at, member_row(state, ch, m));
            }
        }
    }

    fn sync_members(mut self: Pin<&mut Self>, key: &Key) {
        let (Some(state), Some(view)) = (self.state.as_ref(), self.views.get(key)) else { return };
        let Some(m) = model(view.members) else { return };
        let (names, rows) = member_rows(state, key, &view.member_filter, view.by_status);
        m.sync(rows);
        if let Some(view) = self.as_mut().rust_mut().get_mut().views.get_mut(key) {
            view.member_names = names;
        }
    }

    fn member_changed(mut self: Pin<&mut Self>, id: &str, name: &str) {
        let key = Key::Channel(id.into());
        let (Some(state), Some(view)) = (self.state.as_ref(), self.views.get(&key)) else { return };
        let Some(mut model) = model(view.members) else { return };
        let have = view.member_names.iter().position(|n| n.eq_ignore_ascii_case(name));
        let ch = state.channel_index(id).map(|i| &state.channels[i]);
        let want = ch.and_then(|ch| {
            let m = shown_members(ch, &view.member_filter).find(|m| m.name.eq_ignore_ascii_case(name))?;
            let at = if view.by_status {
                shown_members(ch, &view.member_filter).filter(|o| status_cmp(state, &o.name, &m.name).is_lt()).count()
            } else {
                shown_members(ch, &view.member_filter).take_while(|o| !std::ptr::eq(*o, m)).count()
            };
            Some((at, member_row(state, ch, m), m.name.clone()))
        });
        match (have, want) {
            (Some(from), Some((to, row, _))) if from == to => model.as_mut().update(to, row),
            (have, want) => {
                let view = self.as_mut().rust_mut().get_mut().views.get_mut(&key).expect("view checked above");
                if let Some(from) = have {
                    model.as_mut().remove(from, 1);
                    view.member_names.remove(from);
                }
                if let Some((to, row, name)) = want {
                    model.as_mut().insert(to, vec![row]);
                    view.member_names.insert(to, name);
                }
            }
        }
    }

    /// Inserts and removes rows where possible so the view keeps its place.
    fn sync_messages(self: Pin<&mut Self>, key: &Key) {
        self.sync_messages_with(key, &|_| false);
    }

    fn sync_messages_with(mut self: Pin<&mut Self>, key: &Key, again: &dyn Fn(&fcq_core::state::Message) -> bool) {
        let (Some(state), Some(view)) = (self.state.as_ref(), self.views.get(key)) else { return };
        let Some(m) = model(view.messages) else { return };
        let me = state.me.clone();
        let green = green_in(key);
        let mut msgs = state.messages(key);
        if !view.filter.is_empty() {
            msgs.retain(|m| m.text.to_lowercase().contains(&view.filter));
        }
        let seqs: Vec<u64> = msgs.iter().map(|m| m.seq).collect();
        let to_row = |msg: &fcq_core::state::Message| -> Row {
            let color = name_color(state, &msg.sender, green).unwrap_or_default();
            let rank = match key {
                Key::Channel(id) => state.channel_index(id).map_or("", |i| rank_icon(state, &state.channels[i], &msg.sender)),
                _ => "",
            };
            let r = render(state, &msg.text, &[], green);
            row![
                msg.seq as i64,
                msg.kind as i32,
                qs(&msg.sender),
                qs(&r.html),
                msg.time as i64,
                msg.highlight,
                qs(&color),
                msg.sender.eq_ignore_ascii_case(&me),
                qs(&msg.text),
                qs(&r.overlays.join("\n")),
                qs(rank),
                msg.pending,
            ]
        };
        let mut m = m;
        match plan(&view.shown, &seqs) {
            Plan::Keep => {}
            Plan::Edit { remove, insert } => {
                for &(at, n) in remove.iter().rev() {
                    m.as_mut().remove(at, n);
                }
                for &(at, n) in &insert {
                    m.as_mut().insert(at, msgs[at..at + n].iter().map(|m| to_row(m)).collect());
                }
            }
            Plan::Reset => m.as_mut().reset(msgs.iter().map(|m| to_row(m)).collect()),
        }
        for (i, msg) in msgs.iter().enumerate().filter(|(_, m)| again(m)) {
            m.as_mut().update(i, to_row(msg));
        }
        if let Some(view) = self.as_mut().rust_mut().views.get_mut(key) {
            view.shown = seqs;
        }
    }

    fn conversation_info(&self, key: &QString) -> QMap<QMapPair_QString_QVariant> {
        let mut m = QMap::default();
        let Some(state) = self.state.as_ref() else { return m };
        let key = Key::parse(&key.to_string());
        let Some(conv) = state.conversation(&key) else { return m };
        let mut put = |k: &str, v: QVariant| m.insert(qs(k), v);
        let s = |v: &str| QVariant::from(&qs(v));
        put("name", s(&if key == Key::Console { translate("Client", "Console") } else { conv.name.clone() }));
        put("logKey", s(&conv.log_key));
        put("info", s(&conv.info));
        put("error", s(&conv.error));
        put("chatMax", QVariant::from(&(state.max_length(&key, false).unwrap_or(0) as i32)));
        put("adMax", QVariant::from(&(state.max_length(&key, true).unwrap_or(0) as i32)));
        put("lastRead", QVariant::from(&(conv.last_read as i64)));
        if let Key::Channel(id) = &key
            && let Some(c) = state.channel_index(id).and_then(|i| state.channels[i].campaign.as_ref())
        {
            put("adsNext", QVariant::from(&(c.next_post_ms as i64)));
            put("adsExpires", QVariant::from(&(c.expires_ms as i64)));
            put("adsStarted", QVariant::from(&c.started));
        }
        match &key {
            Key::Console => {}
            Key::Private(n) => {
                put("typing", s(&state.private_index(n).map_or_else(String::new, |i| state.privates[i].typing.clone())));
            }
            Key::Channel(id) => {
                if let Some(ch) = state.channel_index(id).map(|i| &state.channels[i]) {
                    put("description", s(&ch.description));
                    put("viewMode", s(&state.view_mode(ch)));
                    put("serverMode", s(&ch.mode));
                    put("nextAd", QVariant::from(&(ch.next_ad_ms as i64)));
                }
            }
        }
        m
    }


    fn with_state(mut self: Pin<&mut Self>, f: impl FnOnce(&mut State) -> Vec<Effect>) {
        let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() else { return };
        let fx = f(state);
        self.run(fx);
    }

    fn select(self: Pin<&mut Self>, key: &QString) {
        let k = Key::parse(&key.to_string());
        self.with_state(|s| s.select(k));
    }

    fn open_private(self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        self.with_state(|s| s.open_private(&name));
    }

    fn close(mut self: Pin<&mut Self>, key: &QString) {
        let k = Key::parse(&key.to_string());
        if let Key::Private(n) = &k {
            self.as_mut().rust_mut().own_typing.remove(n);
        }
        self.with_state(|s| s.close(&k));
    }

    fn set_pinned(self: Pin<&mut Self>, key: &QString, pinned: bool) {
        let k = Key::parse(&key.to_string());
        self.with_state(|s| s.set_pinned(&k, pinned));
    }

    fn dismiss_info(self: Pin<&mut Self>, key: &QString) {
        let k = Key::parse(&key.to_string());
        self.with_state(|s| s.dismiss_info(&k));
    }

    fn send(self: Pin<&mut Self>, key: &QString, text: &QString, ad: bool) -> QString {
        let (key, text) = (Key::parse(&key.to_string()), text.to_string());
        guarded("sending", qs(&translate("Client", "Internal error.")), move || self.send_inner(key, text, ad))
    }

    fn send_inner(mut self: Pin<&mut Self>, key: Key, text: String, ad: bool) -> QString {
        let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() else { return qs(&translate("Client", "Not connected.")) };
        if !slash::is_command(&text) {
            return match state.send(&key, &text, ad, now_ms()) {
                Ok(fx) => {
                    self.run(fx);
                    QString::default()
                }
                Err(e) => qs(&e),
            };
        }
        if key == Key::Console && state.max_length(&key, false).is_some_and(|max| text.trim().len() as u64 > max) {
            return qs(&translate("Client", "That command is too long."));
        }
        let connected = state.connected;
        match slash::parse(state, &key, text.trim()) {
            Ok(Action::Send(Client::Sta { status, statusmsg })) => {
                self.as_mut().set_own_status_reset_at(0);
                self.as_mut().with_state(|s| s.want_status(status, statusmsg))
            }
            Ok(Action::Send(_)) if !connected => return qs(&translate("Client", "Not connected.")),
            Ok(Action::Send(c)) => self.send_cmd(Command::Send(c)),
            Ok(Action::Close) => self.close(&qs(&key.to_string())),
            Ok(Action::Open(name)) => self.open_private(&qs(&name)),
            Ok(Action::Clear) => self.with_state(|s| s.clear(&key)),
            Ok(Action::Info(t)) => self.with_state(|s| s.info(&key, &t)),
            Ok(Action::Copy(text, info)) => {
                crate::qapp::ffi::set_clipboard(&text);
                self.with_state(|s| s.info(&key, &info));
            }
            Err(e) => return qs(&e),
        }
        QString::default()
    }

    fn typed(mut self: Pin<&mut Self>, key: &QString, text: &QString) {
        let Key::Private(lc) = Key::parse(&key.to_string()) else { return };
        let Some(partner) = self.state.as_ref().and_then(|s| s.private_index(&lc).map(|i| s.privates[i].character.clone())) else {
            return;
        };
        let status = if text.is_empty() { "clear" } else { "typing" };
        let (old, generation) = self.own_typing.get(&lc).map_or(("clear", 0), |&(s, g)| (s, g + 1));
        self.as_mut().rust_mut().own_typing.insert(lc.clone(), (status, generation));
        if status != old {
            self.send_cmd(Command::Send(Client::Tpn { character: partner.clone(), status }));
        }
        if status == "typing" {
            let (thread, id) = (self.qt_thread(), self.session);
            rt().spawn(async move {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let _ = thread.queue_guarded(move |mut obj| {
                    if obj.session == id && obj.own_typing.get(&lc) == Some(&("typing", generation)) {
                        obj.as_mut().rust_mut().own_typing.insert(lc, ("paused", generation));
                        obj.send_cmd(Command::Send(Client::Tpn { character: partner, status: "paused" }));
                    }
                });
            });
        }
    }

    fn draft(&self, key: &QString) -> QString {
        self.state.as_ref().map_or_else(QString::default, |s| qs(&s.draft(&Key::parse(&key.to_string()))))
    }

    fn set_draft(self: Pin<&mut Self>, key: &QString, text: &QString) {
        let (key, text) = (Key::parse(&key.to_string()), text.to_string());
        self.with_state(|s| s.set_draft(&key, &text));
    }

    fn recent_conversations(&self) -> QString {
        let Some(state) = self.state.as_ref() else { return QString::default() };
        let private: Vec<_> = state
            .data
            .recent_private
            .iter()
            .map(|name| {
                let c = state.character(name);
                serde_json::json!({ "name": name, "gender": c.map_or_else(String::new, |c| c.gender.to_lowercase()), "status": c.map_or("offline", |c| c.status.as_str()) })
            })
            .collect();
        let channels: Vec<_> = state.data.recent_channels.iter().map(|(id, name)| serde_json::json!({ "id": id, "name": name })).collect();
        qs(&serde_json::json!({ "private": private, "channels": channels }).to_string())
    }

    fn status_history(&self) -> QStringList {
        self.state.as_ref().map_or(&[][..], |s| &s.data.status_history[..]).iter().map(|s| qs(s)).collect()
    }

    fn move_conversation(self: Pin<&mut Self>, key: &QString, to: &QString) {
        let (key, to) = (Key::parse(&key.to_string()), Key::parse(&to.to_string()));
        self.with_state(|s| s.move_conversation(&key, &to));
    }

    fn set_status(mut self: Pin<&mut Self>, status: &QString, message: &QString, minutes: i32) {
        if minutes >= 0 {
            let at = if minutes > 0 { now_ms() as i64 + minutes as i64 * 60_000 } else { 0 };
            self.as_mut().set_own_status_reset_at(at);
        }
        let (status, message) = (status.to_string(), message.to_string());
        if self.state.as_ref().is_some_and(|s| s.own_status_is(&status, &message)) {
            return;
        }
        self.with_state(|s| s.want_status(status, message));
    }

    fn join(self: Pin<&mut Self>, channel: &QString) {
        self.send_cmd(Command::Send(Client::Jch { channel: channel.to_string() }));
    }

    fn open_channel(mut self: Pin<&mut Self>, channel: &QString) {
        let id = channel.to_string().to_lowercase();
        if self.state.as_ref().is_some_and(|s| s.channel_index(&id).is_some()) {
            return self.select(&qs(&format!("#{id}")));
        }
        self.as_mut().rust_mut().show_on_join = Some(id);
        self.join(channel);
    }

    fn set_view(self: Pin<&mut Self>, key: &QString, mode: &QString) {
        let Key::Channel(id) = Key::parse(&key.to_string()) else { return };
        let mode = mode.to_string();
        self.with_state(|s| s.set_view_mode(&id, &mode));
    }

    fn set_focused(self: Pin<&mut Self>, focused: bool) {
        self.with_state(|s| s.set_focused(focused));
    }

    fn set_idle(mut self: Pin<&mut Self>, idle: bool) {
        if idle {
            let timer = self.own_status_reset_at > 0;
            self.with_state(|s| s.go_idle(timer, now_ms()));
        } else if let Some(s) = self.as_mut().rust_mut().get_mut().state.as_mut() {
            s.back_from_idle();
        }
    }

    fn request_channels(self: Pin<&mut Self>) {
        self.send_cmd(Command::Send(Client::Cha));
        self.send_cmd(Command::Send(Client::Ors));
    }

    fn set_channel_filter(mut self: Pin<&mut Self>, filter: &QString, rooms: bool) {
        self.as_mut().rust_mut().channel_filter = (filter.to_string().trim().to_lowercase(), rooms);
        self.sync_channels();
    }
}

impl qobject::ChatClient {
    fn pending_restart(&self) -> QString {
        let started = startup_global();
        QString::from(&global().restart_changes(started).join(" "))
    }

    fn request_restart(&self) {
        crate::services::request_restart();
    }

    fn set_setting(&self, name: &QString, value: &QVariant) {
        let name = name.to_string();
        let look = {
            let mut g = global();
            let Ok(mut v) = serde_json::to_value(&*g) else { return };
            let Some(new) = from_qvariant(&v[name.as_str()], value) else { return };
            if refusal(&name, &new).is_some() {
                return;
            }
            v[name.as_str()] = new;
            let Ok(updated) = serde_json::from_value::<Global>(v) else { return };
            *g = updated;
            save_global(&g);
            (name == "theme").then(|| g.settings.clone())
        };
        if let Some(s) = look {
            apply_look(&s);
        }
        every_client(Self::reload_settings);
    }

    fn setting_problem(&self, name: &QString, value: &QString) -> QString {
        qs(refusal(&name.to_string(), &Value::String(value.to_string())).unwrap_or(""))
    }

    fn set_override(mut self: Pin<&mut Self>, name: &QString, value: &QVariant) {
        let name = name.to_string();
        let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() else { return };
        let Some(current) = state.settings.get(&name).filter(|_| settings::overridable(&name)) else { return };
        let Some(new) = from_qvariant(&current, value) else { return };
        state.data.overrides.insert(name, new);
        self.as_mut().run(vec![Effect::Save]);
        self.reload_settings();
    }

    fn clear_override(mut self: Pin<&mut Self>, name: &QString) {
        let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() else { return };
        if state.data.overrides.remove(&name.to_string()).is_some() {
            self.as_mut().run(vec![Effect::Save]);
            self.reload_settings();
        }
    }

    fn settings_schema(&self) -> QString {
        let checks = fcq_core::update::source().is_some();
        let tools = fcq_core::preview::has_bundled_tools();
        let spell = crate::qapp::ffi::spell_supported();
        let shown: Vec<_> = settings::SCHEMA
            .iter()
            .filter(|e| (checks || e.key != "check_updates") && (tools || e.key != "update_gallery_dl") && (spell || !e.key.starts_with("spellcheck"))
                && (cfg!(feature = "typing-opens-pm") || e.key != "typing_opens_tab"))
            .collect();
        qs(&json!({ "pages": settings::PAGES, "settings": shown }).to_string())
    }

    fn update_tools(&self) {
        let gallery_dl = global().settings.gallery_dl_program.clone();
        rt().spawn(async move { fcq_core::preview::update_tool(&gallery_dl).await });
    }

    fn check_updates(self: Pin<&mut Self>) {
        let Some(url) = fcq_core::update::source() else { return };
        let thread = self.qt_thread();
        rt().spawn(async move {
            let Some((version, page)) = fcq_core::update::newer(&http(), &url, env!("CARGO_PKG_VERSION")).await else { return };
            let _ = thread.queue_guarded(move |obj| obj.newer_release(qs(&version), qs(&page)));
        });
    }

    fn restore_defaults(&self, characters: bool) {
        let look = {
            let mut g = global();
            g.settings = Settings::default();
            save_global(&g);
            g.settings.clone()
        };
        apply_look(&look);
        if characters {
            clear_saved_overrides();
            every_client(Self::forget_overrides);
        } else {
            every_client(Self::reload_settings);
        }
    }

    fn forget_overrides(mut self: Pin<&mut Self>) {
        if let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() {
            state.data.overrides.clear();
            self.as_mut().run(vec![Effect::Save]);
        }
        self.reload_settings();
    }

    fn reload_settings(mut self: Pin<&mut Self>) {
        if let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() {
            let before = std::mem::replace(&mut state.settings, global().settings.with_overrides(&state.data.overrides));
            state.shared = shared().clone();
            let s = &state.settings;
            if (s.animated_eicons, &s.disallowed_tags, s.color_bookmarks, s.standardize_fancy_chat) != (before.animated_eicons, &before.disallowed_tags, before.color_bookmarks, before.standardize_fancy_chat) {
                self.as_mut().render_messages_again();
            }
        }
        self.refill_settings();
    }

    fn refill_settings(mut self: Pin<&mut Self>) {
        let global = serde_json::to_value(&*global()).unwrap_or_default();
        let mut mine = global.clone();
        if let (Some(m), Some(state)) = (mine.as_object_mut(), self.state.as_ref()) {
            if let Ok(Value::Object(s)) = serde_json::to_value(&state.settings) {
                m.extend(s);
            }
            m.insert("_overrides".into(), json!(state.data.overrides.keys().collect::<Vec<_>>()));
        }
        if let Some(m) = mine.as_object_mut() {
            m.insert("_hidden_users".into(), json!(shared().hidden_users));
        }
        self.as_mut().set_settings(to_map(&mine));
        self.as_mut().set_global_settings(to_map(&global));
    }

    fn render_messages_again(self: Pin<&mut Self>) {
        self.render_again_if(&|_| true);
    }

    fn render_again_if(mut self: Pin<&mut Self>, again: &dyn Fn(&str) -> bool) {
        let keys: Vec<Key> = self.views.keys().cloned().collect();
        for k in keys {
            self.as_mut().sync_messages_with(&k, &|m| again(&m.text));
        }
    }

    fn relations_changed(mut self: Pin<&mut Self>) {
        use std::hash::{Hash, Hasher};
        let Some(state) = self.state.as_ref() else { return };
        let mut names: Vec<&String> = state.friends.iter().chain(&state.bookmarks).collect();
        names.sort();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        names.hash(&mut h);
        let (lists, green) = (h.finish(), state.settings.color_bookmarks);
        if std::mem::replace(&mut self.as_mut().rust_mut().relations, lists) != lists && green {
            self.render_messages_again();
        }
    }

    fn user(&self, name: &QString, key: &QString) -> QMap<QMapPair_QString_QVariant> {
        let mut m = QMap::default();
        let Some(state) = self.state.as_ref() else { return m };
        let name = name.to_string();
        let c = state.character(&name);
        let channel = match Key::parse(&key.to_string()) {
            Key::Channel(id) => Some(id),
            _ => None,
        };
        let mut put = |k: &str, v: QVariant| m.insert(qs(k), v);
        put("name", QVariant::from(&qs(c.map_or(name.as_str(), |c| c.name.as_str()))));
        put("gender", QVariant::from(&qs(&c.map_or_else(String::new, |c| c.gender.to_lowercase()))));
        put("status", QVariant::from(&qs(c.map_or("offline", |c| c.status.as_str()))));
        put("statusMessage", QVariant::from(&qs(c.map_or("", |c| c.status_msg.as_str()))));
        put("ignored", QVariant::from(&state.is_ignored(&name)));
        put("hidden", QVariant::from(&state.is_hidden(&name)));
        put("bookmarked", QVariant::from(&state.is_bookmarked(&name)));
        put("inChannel", QVariant::from(&channel.is_some()));
        put("watched", QVariant::from(&channel.is_some_and(|ch| state.is_watched(&ch, &name))));
        put("self", QVariant::from(&name.eq_ignore_ascii_case(&state.me)));
        put("ads", QVariant::from(&(state.ad_log.locked().get(&name).map_or(0, |l| l.len()) as i32)));
        m
    }

    fn ad_log(&self, name: &QString) -> QString {
        let Some(state) = self.state.as_ref() else { return QString::default() };
        let ads = state.ad_log.locked();
        let rows: Vec<_> = ads
            .get(&name.to_string())
            .into_iter()
            .flatten()
            .rev()
            .map(|ad| {
                let r = render(state, &ad.text, &[], false);
                serde_json::json!({ "channel": ad.channel, "time": ad.time, "raw": &*ad.text, "html": r.html, "overlays": r.overlays })
            })
            .collect();
        qs(&serde_json::Value::from(rows).to_string())
    }

    fn shared_channels(&self, name: &QString) -> QString {
        let Some(state) = self.state.as_ref() else { return QString::default() };
        let rows: Vec<_> = state.shared_channels(&name.to_string()).iter().map(|c| serde_json::json!({ "key": Key::Channel(c.id.clone()).to_string(), "name": c.conv.name })).collect();
        qs(&serde_json::Value::from(rows).to_string())
    }

    fn bbcode(&self, text: &QString, revealed_spoilers: &QList<i32>, message_in: &QString) -> QMap<QMapPair_QString_QVariant> {
        guarded("bbcode", QMap::default(), || {
            let (text, shown) = (text.to_string(), revealed(revealed_spoilers));
            let green = !message_in.is_empty() && green_in(&Key::parse(&message_in.to_string()));
            rendered_map(match self.state.as_ref() {
                Some(state) => render(state, &text, &shown, green),
                None => render_plain(&text, &shown, None),
            })
        })
    }

    fn bbcode_source(&self, text: &QString, revealed_spoilers: &QList<i32>, from: i32, to: i32) -> QString {
        let (text, shown) = (text.to_string(), revealed(revealed_spoilers));
        match self.state.as_ref() {
            Some(state) => qs(&with_context(state, &shown, false, |cx| bbcode::chat_source(&text, cx, from.max(0) as usize, to.max(0) as usize))),
            None => source_plain(&text, &shown, from, to),
        }
    }

    fn bbcode_syntax(&self) -> QString {
        let colors: serde_json::Map<_, _> = bbcode::COLORS.iter().map(|(n, c)| (n.to_string(), json!(format!("#{c:06x}")))).collect();
        qs(&json!({ "colors": colors, "tags": bbcode::CHAT_TAGS }).to_string())
    }

    fn is_url(&self, text: &QString) -> bool {
        bbcode::is_url(&text.to_string())
    }

    fn input_analysis(&self, key: &QString, text: &QString, from: i32, to: i32) -> QString {
        guarded("input_analysis", QString::default(), || {
            let (text, typed) = (text.to_string(), (from >= 0 && to > from).then_some((from as usize, to as usize)));
            let found = match self.state.as_ref() {
                Some(state) => with_context(state, &[], green_in(&Key::parse(&key.to_string())), |cx| bbcode::analyze(&text, typed, cx)),
                None => bbcode::analyze(&text, typed, &bbcode::Context { background: background(), ..Default::default() }),
            };
            qs(&serde_json::to_string(&found).unwrap_or_default())
        })
    }

    fn eicon_search(&self, query: &QString) -> QStringList {
        services::eicons().store.search(&query.to_string()).iter().map(|n| qs(n)).collect()
    }

    fn eicon_favorites(&self) -> QStringList {
        self.eicon_favorites_vec().iter().map(|n| qs(n)).collect()
    }

    fn recent_eicons(&self) -> QStringList {
        self.state.iter().flat_map(|s| &s.data.recent_eicons).map(|n| qs(n)).collect()
    }

    fn note_eicon(mut self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string().to_lowercase();
        let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() else { return };
        let recent = &mut state.data.recent_eicons;
        recent.retain(|r| *r != name);
        recent.insert(0, name);
        recent.truncate(24);
        self.as_mut().run(vec![Effect::Save]);
    }

    fn eicon_status(&self) -> QString {
        let e = services::eicons();
        qs(&if e.updating {
            translate("Client", "Updating the eicon list…")
        } else if !e.error.is_empty() {
            e.error.clone()
        } else {
            translate_n("Client", "%n eicon(s)", "", e.store.names.len() as i32)
        })
    }

    fn refresh_eicons(mut self: Pin<&mut Self>, max_age: i32) {
        let thread = self.qt_thread();
        if services::refresh_eicons(max_age.max(0) as u64, move || {
            let _ = thread.queue_guarded(|obj| obj.eicons_changed());
        }) {
            self.as_mut().eicons_changed();
        }
    }

    fn eicon_favorites_vec(&self) -> Vec<String> {
        let mut names: Vec<String> = self.state.iter().flat_map(|s| s.data.favorite_eicons.clone()).collect();
        let all: Vec<String> = shared().favorite_eicons.iter().filter(|n| !names.contains(n)).cloned().collect();
        names.extend(all);
        names
    }

    fn favorite_eicon(&self, name: &QString) -> i32 {
        let name = name.to_string().to_lowercase();
        if self.state.as_ref().is_some_and(|s| s.data.favorite_eicons.contains(&name)) {
            1
        } else if shared().favorite_eicons.contains(&name) {
            2
        } else {
            0
        }
    }

    fn set_favorite_eicon(mut self: Pin<&mut Self>, name: &QString, level: i32) {
        let name = name.to_string().to_lowercase();
        let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() else { return };
        state.data.favorite_eicons.retain(|f| *f != name);
        if level == 1 {
            state.data.favorite_eicons.insert(0, name.clone());
        }
        {
            let mut all = shared();
            let before = all.favorite_eicons.clone();
            all.favorite_eicons.retain(|f| *f != name);
            if level == 2 {
                all.favorite_eicons.insert(0, name);
            }
            if all.favorite_eicons != before {
                save_shared(&all);
            }
        }
        self.as_mut().run(vec![Effect::Save]);
        self.eicons_changed();
    }

    fn slash_help(&self, key: &QString) -> QString {
        self.state.as_ref().map_or_else(QString::default, |s| qs(&slash::help(s, &Key::parse(&key.to_string()))))
    }

    fn snippets(&self) -> QString {
        let own = self.state.as_ref().map(|s| s.data.snippets.clone()).unwrap_or_default();
        let item = |all: bool| move |(index, text): (usize, &String)| serde_json::json!({ "text": text, "all": all, "index": index });
        let mut list: Vec<_> = own.iter().enumerate().map(item(false)).collect();
        list.extend(shared().snippets.iter().enumerate().map(item(true)));
        qs(&serde_json::to_string(&list).unwrap_or_default())
    }

    fn save_snippet(mut self: Pin<&mut Self>, all: bool, index: i32, text: &QString, to_all: bool) {
        let text = text.to_string();
        let Some(state) = self.as_mut().rust_mut().get_mut().state.as_mut() else { return };
        let mut everyone = shared();
        let before = everyone.snippets.clone();
        let own = &mut state.data.snippets;
        let mut placed = false;
        if let Ok(i) = usize::try_from(index) {
            let old = if all { &mut everyone.snippets } else { &mut *own };
            if i < old.len() {
                if all == to_all && !text.is_empty() {
                    old[i] = text.clone();
                    placed = true;
                } else {
                    old.remove(i);
                }
            }
        }
        if !placed && !text.is_empty() {
            if to_all { everyone.snippets.push(text) } else { own.push(text) }
        }
        if everyone.snippets != before {
            save_shared(&everyone);
        }
        drop(everyone);
        self.as_mut().run(vec![Effect::Save]);
    }

    fn set_background(mut self: Pin<&mut Self>, color: &QString) {
        guarded("set_background", (), move || {
            if let Ok(rgb) = u32::from_str_radix(color.to_string().trim_start_matches('#'), 16) {
                BACKGROUND.store(rgb & 0xff_ffff, Ordering::Relaxed);
                if self.background != rgb & 0xff_ffff {
                    self.as_mut().rust_mut().get_mut().background = rgb & 0xff_ffff;
                    self.as_mut().render_messages_again();
                    self.as_mut().sync_globals();
                    let rev = self.colors_revision + 1;
                    self.as_mut().set_colors_revision(rev);
                }
            }
        })
    }

    #[cfg(feature = "dev")]
    fn dev_mouse(&self, what: i32, x: f64, y: f64) {
        crate::qapp::ffi::dev_mouse(what, x, y);
    }

    #[cfg(feature = "dev")]
    fn dev_members_match(&self, key: &QString) -> bool {
        let key = Key::parse(&key.to_string());
        let (Some(state), Some(view)) = (self.state.as_ref(), self.views.get(&key)) else { return false };
        let Some(model) = model(view.members) else { return false };
        let (names, rows) = member_rows(state, &key, &view.member_filter, view.by_status);
        names == view.member_names && model.rows() == rows.as_slice()
    }

    #[cfg(feature = "dev")]
    fn dev_key(&self, key: i32, modifiers: i32) {
        crate::qapp::ffi::send_key(key, modifiers);
    }

    #[cfg(feature = "dev")]
    fn dev_grab(&self, path: &QString) -> bool {
        crate::qapp::ffi::grab_window(&path.to_string())
    }

    fn toggle_ignore(self: Pin<&mut Self>, name: &QString) {
        let Some(state) = self.state.as_ref() else { return };
        let name = name.to_string();
        let action = if state.is_ignored(&name) { "delete" } else { "add" };
        self.send_cmd(Command::Send(Client::Ign { action, character: name }));
    }

    fn toggle_hidden(&self, name: &QString) {
        let name = name.to_string();
        {
            let mut all = shared();
            let hidden = &mut all.hidden_users;
            if hidden.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                hidden.retain(|n| !n.eq_ignore_ascii_case(&name));
            } else {
                hidden.push(name);
            }
            save_shared(&all);
        }
        every_client(Self::reload_settings);
    }

    fn unhide_all(&self) {
        {
            let mut all = shared();
            all.hidden_users.clear();
            save_shared(&all);
        }
        every_client(Self::reload_settings);
    }

    fn toggle_watch(self: Pin<&mut Self>, name: &QString, key: &QString) {
        let Key::Channel(id) = Key::parse(&key.to_string()) else { return };
        let name = name.to_string();
        let Some(state) = self.state.as_ref() else { return };
        let key = Key::Channel(id.clone());
        let mut watched = state.conv_settings(&key).highlight_usernames;
        if watched.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            watched.retain(|n| !n.eq_ignore_ascii_case(&name));
        } else {
            watched.push(name);
        }
        let mine = state.data.channel_overrides.get(&id).is_some_and(|o| o.contains_key("highlight_usernames"));
        self.set_conversation_value(&key, "highlight_usernames".into(), json!(watched), mine);
    }
}

fn to_qvariant(v: &Value) -> QVariant {
    match v {
        Value::Bool(b) => QVariant::from(b),
        Value::Number(n) => n.as_i64().map_or_else(|| QVariant::from(&n.as_f64().unwrap_or_default()), |i| QVariant::from(&(i as i32))),
        Value::String(s) => QVariant::from(&qs(s)),
        Value::Array(a) => QVariant::from(&QList::from_iter(a.iter().map(to_qvariant))),
        Value::Object(_) => QVariant::from(&to_map(v)),
        Value::Null => QVariant::default(),
    }
}

/// Null members stay out, so they read `undefined`.
fn to_map(v: &Value) -> QMap<QMapPair_QString_QVariant> {
    v.as_object().into_iter().flatten().filter(|(_, x)| !x.is_null()).map(|(k, x)| (qs(k), to_qvariant(x))).collect()
}

fn from_qvariant(current: &Value, q: &QVariant) -> Option<Value> {
    Some(match current {
        Value::Bool(_) => Value::Bool(q.value::<bool>()?),
        Value::Number(n) if n.is_f64() => Value::from(q.value::<f64>()?),
        Value::Number(_) => Value::from(q.value::<f64>()?.round() as i64),
        Value::String(_) => Value::String(q.value::<QString>()?.to_string()),
        Value::Array(_) => Value::Array(q.value::<QStringList>()?.iter().map(|s| Value::String(s.to_string())).collect()),
        _ => return None,
    })
}

#[derive(Debug, PartialEq)]
enum Plan {
    Keep,
    Edit { remove: Vec<(usize, usize)>, insert: Vec<(usize, usize)> },
    Reset,
}

fn runs(seqs: &[u64], pick: impl Fn(&u64) -> bool) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, _) in seqs.iter().enumerate().filter(|(_, s)| pick(s)) {
        match out.last_mut() {
            Some((at, n)) if *at + *n == i => *n += 1,
            _ => out.push((i, 1)),
        }
    }
    out
}

fn plan(old: &[u64], new: &[u64]) -> Plan {
    if old == new {
        return Plan::Keep;
    }
    let (old_set, new_set): (HashSet<u64>, HashSet<u64>) = (old.iter().copied().collect(), new.iter().copied().collect());
    let common: Vec<u64> = old.iter().copied().filter(|s| new_set.contains(s)).collect();
    if common.is_empty() || !new.iter().filter(|s| old_set.contains(s)).eq(common.iter()) {
        return Plan::Reset;
    }
    let (remove, insert) = (runs(old, |s| !new_set.contains(s)), runs(new, |s| !old_set.contains(s)));
    if remove.len() + insert.len() > 16 {
        return Plan::Reset;
    }
    Plan::Edit { remove, insert }
}

pub(crate) const CONVERSATION_ROLES: [&str; 9] = ["key", "name", "kind", "unread", "pinned", "typing", "status", "awaiting", "campaign"];

fn conversation_rows(state: &State) -> Vec<Row> {
    let pinned_ch = |id: &str| state.data.pinned.channels.iter().any(|p| p == id);
    let pinned_pm = |n: &str| state.data.pinned.private.iter().any(|p| p.eq_ignore_ascii_case(n));
    let mut rows = vec![row![qs("_"), qs(&translate("Client", "Console")), qs("console"), state.console.unread as i32, false, qs(""), qs(""), false, false]];
    for p in &state.privates {
        let c = state.character(&p.character);
        rows.push(row![
            qs(&Key::Private(p.character.to_lowercase()).to_string()),
            qs(&p.character),
            qs("private"),
            p.conv.unread as i32,
            pinned_pm(&p.character),
            qs(&p.typing),
            qs(c.map_or("offline", |c| c.status.as_str())),
            p.conv.messages.iter().rev().find(|m| m.kind != logs::kind::EVENT && m.kind != logs::kind::BCAST).is_some_and(|m| !m.sender.eq_ignore_ascii_case(&state.me)),
            false,
        ]);
    }
    for ch in &state.channels {
        rows.push(row![
            qs(&Key::Channel(ch.id.clone()).to_string()),
            qs(&ch.conv.name),
            qs("channel"),
            ch.conv.unread as i32,
            pinned_ch(&ch.id),
            qs(""),
            qs(if ch.joined { "" } else { "rejoining" }),
            false,
            ch.campaign.is_some(),
        ]);
    }
    rows
}

fn status_rank(status: &str) -> u8 {
    match status {
        "crown" => 0,
        "looking" => 1,
        "online" => 2,
        "idle" => 3,
        "away" => 4,
        "busy" => 5,
        "dnd" => 6,
        _ => 7,
    }
}

fn member_rows(state: &State, key: &Key, filter: &str, by_status: bool) -> (Vec<String>, Vec<Row>) {
    let Key::Channel(id) = key else { return Default::default() };
    let Some(ch) = state.channel_index(id).map(|i| &state.channels[i]) else { return Default::default() };
    let mut members: Vec<_> = shown_members(ch, filter).collect();
    if by_status {
        members.sort_by(|a, b| status_cmp(state, &a.name, &b.name));
    }
    members.into_iter().map(|m| (m.name.clone(), member_row(state, ch, m))).unzip()
}

fn status_cmp(state: &State, a: &str, b: &str) -> std::cmp::Ordering {
    let rank = |name: &str| status_rank(state.character(name).map_or("online", |c| c.status.as_str()));
    rank(a).cmp(&rank(b)).then_with(|| a.bytes().map(|b| b.to_ascii_lowercase()).cmp(b.bytes().map(|b| b.to_ascii_lowercase())))
}

fn shown_members<'a>(ch: &'a fcq_core::state::Channel, filter: &'a str) -> impl Iterator<Item = &'a fcq_core::state::Member> {
    ch.members.iter().filter(move |m| filter.is_empty() || fcq_core::state::lower(&m.name, |n| n.contains(filter)))
}

fn rank_icon(state: &State, ch: &fcq_core::state::Channel, name: &str) -> &'static str {
    if state.is_chat_op(name) {
        "gem"
    } else if ch.owner.eq_ignore_ascii_case(name) {
        "key"
    } else if ch.ops.iter().any(|o| o.eq_ignore_ascii_case(name)) {
        if ch.id.starts_with("adh-") { "shield-halved" } else { "star" }
    } else {
        ""
    }
}

pub(crate) const MEMBER_ROLES: [&str; 4] = ["name", "rank", "gender", "status"];

fn member_row(state: &State, ch: &fcq_core::state::Channel, m: &fcq_core::state::Member) -> Row {
    let c = state.character(&m.name);
    row![
        qs(&m.name),
        qs(rank_icon(state, ch, &m.name)),
        qs(&c.map_or_else(String::new, |c| c.gender.to_lowercase())),
        qs(c.map_or("online", |c| c.status.as_str())),
    ]
}

pub(crate) const FRIEND_ROLES: [&str; 4] = ["name", "gender", "status", "group"];

fn friend_rows(state: &State) -> Vec<Row> {
    let mut people: Vec<(bool, &fcq_core::state::Character)> = state
        .friends
        .iter()
        .map(|n| (false, n))
        .chain(state.bookmarks.iter().filter(|n| !state.friends.contains(*n)).map(|n| (true, n)))
        .filter_map(|(bookmark, n)| state.characters.get(n).filter(|c| c.status != "offline").map(|c| (bookmark, c)))
        .collect();
    people.sort_by_key(|(bookmark, c)| (*bookmark, c.name.to_lowercase()));
    people
        .into_iter()
        .map(|(bookmark, c)| row![qs(&c.name), qs(&c.gender.to_lowercase()), qs(&c.status), qs(&if bookmark { translate("Client", "Bookmarks") } else { translate("Client", "Friends") })])
        .collect()
}

pub(crate) const CHANNEL_ROLES: [&str; 4] = ["id", "name", "members", "joined"];

fn channel_rows(state: &State, filter: &str, rooms: bool) -> Vec<Row> {
    let joined = |id: &str| state.channels.iter().any(|c| c.id == id);
    let list = if rooms { &state.rooms } else { &state.official };
    let mut items: Vec<_> = list.iter().filter(|l| l.name.to_lowercase().contains(filter)).collect();
    items.sort_by_key(|l| std::cmp::Reverse(l.members));
    items.into_iter().map(|l| row![qs(&l.id), qs(&l.name), l.members as i32, joined(&l.id)]).collect()
}

#[cfg(test)]
mod tests {
    use super::{Plan, channel_rows, first_sight, friend_rows, gender_color, member_rows, plan};
    use cxx_qt_lib::QString;
    use fcq_core::proto::Server;
    use fcq_core::settings::CharacterData;
    use fcq_core::state::{Key, State};

    #[test]
    fn a_note_alerts_once_across_tabs_even_interleaved() {
        let mut recent = Vec::new();
        let seen: Vec<bool> = ["A", "B", "A", "B"].iter().map(|n| first_sight(&mut recent, n)).collect();
        assert_eq!(seen, [true, true, false, false]);
        assert!(first_sight(&mut recent, "C"));
        assert!(first_sight(&mut recent, "A"), "only the last 2 are kept");
    }

    #[test]
    fn no_gender_is_pale_yellow_that_reads_on_the_background() {
        assert_eq!(gender_color("None", 0x232323), "#ffffbb");
        assert_ne!(gender_color("", 0x232323), gender_color("None", 0x232323), "unknown isn't None");
        assert_ne!(gender_color("None", 0xffffff), "#ffffbb", "darkened on a light background");
        assert_eq!(gender_color("Female", 0x232323), "#ff6699", "F-List's own where it reads");
        assert_ne!(gender_color("Female", 0xffffff), "#ff6699", "darkened on white (2.8:1)");
    }

    #[test]
    fn user_list_rows() {
        let mut s = State::new("Me", CharacterData::default());
        s.connecting();
        for (name, status) in [("Me", "online"), ("Zed", "online"), ("Amy", "looking"), ("Bea", "dnd"), ("Cal", "busy")] {
            s.apply(Server::parse(&format!(r#"NLN {{"identity":"{name}","gender":"Female","status":"online"}}"#)).unwrap(), 1);
            s.apply(Server::parse(&format!(r#"STA {{"character":"{name}","status":"{status}","statusmsg":""}}"#)).unwrap(), 1);
        }
        s.connected(false, 0);
        s.apply(Server::parse(r#"JCH {"channel":"Frontpage","character":{"identity":"Me"},"title":"Frontpage"}"#).unwrap(), 1);
        s.apply(Server::parse(r#"ICH {"users":[{"identity":"Zed"},{"identity":"Amy"},{"identity":"Bea"},{"identity":"Cal"}],"channel":"Frontpage","mode":"both"}"#).unwrap(), 1);
        s.set_relations(Some(vec!["Zed".into()]), Some(vec!["Bea".into(), "Zed".into(), "Gone".into()]));
        let names = |rows: Vec<super::Row>| rows.iter().map(|r| r[0].value::<QString>().unwrap().to_string()).collect::<Vec<_>>();
        let key = Key::Channel("frontpage".into());
        assert_eq!(names(member_rows(&s, &key, "a", false).1), ["Bea", "Amy", "Cal"]);
        assert_eq!(names(member_rows(&s, &key, "", true).1), ["Amy", "Zed", "Cal", "Bea"]);
        let friends = friend_rows(&s);
        assert_eq!(names(friends.clone()), ["Zed", "Bea"]);
        assert_eq!(friends[1][3].value::<QString>().unwrap().to_string(), "Bookmarks");
    }

    #[test]
    fn channel_browser_rows_are_only_those_shown() {
        let mut s = State::new("Me", CharacterData::default());
        s.apply(Server::parse(r#"CHA {"channels":[{"name":"Frontpage","mode":"both","characters":5},{"name":"Story Driven","mode":"chat","characters":9}]}"#).unwrap(), 1);
        s.apply(Server::parse(r#"ORS {"channels":[{"name":"ADH-1","title":"Quiet Story","characters":2}]}"#).unwrap(), 1);
        let ids = |rows: Vec<super::Row>| rows.iter().map(|r| r[0].value::<QString>().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(ids(channel_rows(&s, "", false)), ["story driven", "frontpage"], "official ones, most members first");
        assert_eq!(ids(channel_rows(&s, "story", false)), ["story driven"]);
        assert_eq!(ids(channel_rows(&s, "story", true)), ["adh-1"], "private rooms by title");
    }

    #[test]
    fn message_model_plans() {
        assert_eq!(plan(&[], &[]), Plan::Keep);
        assert_eq!(plan(&[1, 2], &[1, 2]), Plan::Keep);
        assert_eq!(plan(&[1, 2], &[1, 2, 3]), Plan::Edit { remove: vec![], insert: vec![(2, 1)] });
        assert_eq!(plan(&[1, 2, 3], &[2, 3, 4]), Plan::Edit { remove: vec![(0, 1)], insert: vec![(2, 1)] });
        assert_eq!(plan(&[], &[7]), Plan::Reset);
        assert_eq!(plan(&[1, 2], &[]), Plan::Reset);
        assert_eq!(plan(&[5, 6], &[1, 2, 5, 6]), Plan::Edit { remove: vec![], insert: vec![(0, 2)] });
        assert_eq!(plan(&[1, 3, 4, 6], &[1, 2, 3, 6, 7]), Plan::Edit { remove: vec![(2, 1)], insert: vec![(1, 1), (4, 1)] });
        assert_eq!(plan(&[1, 2], &[2, 1]), Plan::Reset);
    }
}
