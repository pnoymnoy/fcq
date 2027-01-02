//! Disk work runs off the UI thread; results arriving after the user moved on are dropped.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("fcq/src/rows.cxxqt.h");
        type RowModel = crate::rows::qobject::RowModel;
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, root)]
        #[qproperty(bool, folder)]
        #[qproperty(QStringList, characters)]
        #[qproperty(QString, character)]
        #[qproperty(QString, conversation_filter, cxx_name = "conversationFilter")]
        #[qproperty(QString, conversation)]
        #[qproperty(QString, conversation_name, cxx_name = "conversationName")]
        #[qproperty(i32, conversation_index, cxx_name = "conversationIndex")]
        #[qproperty(i32, day)]
        #[qproperty(i32, day_index, cxx_name = "dayIndex")]
        #[qproperty(bool, all_days, cxx_name = "allDays")]
        #[qproperty(i32, sort)]
        #[qproperty(QString, query)]
        #[qproperty(i32, scope)]
        #[qproperty(bool, searching)]
        #[qproperty(i32, found)]
        #[qproperty(bool, more)]
        #[qproperty(bool, reading)]
        #[qproperty(bool, busy)]
        #[qproperty(QString, error)]
        #[qproperty(QString, notice)]
        #[qproperty(QString, saved)]
        #[qproperty(bool, exporting)]
        #[qproperty(QString, progress)]
        type LogBrowser = super::LogBrowserRust;

        #[qsignal]
        fn refreshed(self: Pin<&mut Self>);
        #[qsignal]
        fn show_row(self: Pin<&mut Self>, row: i32);
        /// Qt's ListView stays at its top when rows come in above. This keeps what it showed.
        #[qsignal]
        fn prepended(self: Pin<&mut Self>, rows: i32);

        #[qinvokable]
        fn export_logs(self: Pin<&mut Self>, scope: &QString, format: &QString, directory: &QString);
        #[qinvokable]
        fn cancel_export(self: &Self);
        #[qinvokable]
        fn fix_logs(self: Pin<&mut Self>);
        #[qinvokable]
        fn export_format(self: &Self) -> QString;
        #[qinvokable]
        fn remember_export(self: &Self, format: &QString);

        #[qinvokable]
        unsafe fn bind(self: Pin<&mut Self>, conversations: *mut RowModel, days: *mut RowModel, messages: *mut RowModel);
        #[qinvokable]
        fn refresh(self: Pin<&mut Self>);
        #[qinvokable]
        fn open_character(self: Pin<&mut Self>, name: &QString);
        #[qinvokable]
        fn open_conversation(self: Pin<&mut Self>, id: &QString);
        #[qinvokable]
        fn open_day(self: Pin<&mut Self>, day: i32);
        #[qinvokable]
        fn step_conversation(self: Pin<&mut Self>, delta: i32);
        #[qinvokable]
        fn step_day(self: Pin<&mut Self>, delta: i32);
        #[qinvokable]
        fn go_to(self: Pin<&mut Self>, row: i32);
        #[qinvokable]
        fn show_results(self: Pin<&mut Self>);
        #[qinvokable]
        fn read_on(self: Pin<&mut Self>, direction: i32);
        #[qinvokable]
        fn day_in_view(self: Pin<&mut Self>, seq: i64);
        #[qinvokable]
        fn use_directory(self: Pin<&mut Self>, directory: &QString);
        #[qinvokable]
        fn render_again(self: Pin<&mut Self>);
        #[qinvokable]
        fn bbcode(self: &Self, text: &QString, revealed: &QList_i32, message_in: &QString) -> QMap_QString_QVariant;
        #[qinvokable]
        fn bbcode_source(self: &Self, text: &QString, revealed: &QList_i32, from: i32, to: i32) -> QString;
    }

    impl cxx_qt::Threading for LogBrowser {}
    impl cxx_qt::Initialize for LogBrowser {}
}

use crate::client::{QueueGuarded, background, gender_color, render_plain, rendered_map, revealed, source_plain};
use crate::qapp::{args, translate};
use crate::row;
use crate::rows::{Row, model, qobject::RowModel};
use crate::services::log_job;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QMap, QMapPair_QString_QVariant, QString, QStringList};
use fcq_core::export::{Directory, Names};
use fcq_core::logdb::{self, Backend};
use fcq_core::logs::{self, LogStore, Logs, Record};
use fcq_core::{logsearch, settings};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const MAX_FOUND: usize = 1000;

#[derive(Clone, Default, PartialEq)]
struct Place {
    owner: String,
    key: String,
    name: String,
}

impl Place {
    fn id(&self) -> String {
        format!("{}/{}", self.owner, self.key)
    }
}

#[derive(Clone, Copy)]
struct Day {
    day: u16,
    size: u64,
    posts: u32,
}

type Hit = (u16, usize, Record);

#[derive(Clone, Copy)]
enum Target {
    Start,
    End,
    Line(usize),
}

#[derive(Default)]
pub struct LogBrowserRust {
    root: QString,
    folder: bool,
    characters: QStringList,
    character: QString,
    conversation_filter: QString,
    conversation: QString,
    conversation_name: QString,
    conversation_index: i32,
    day: i32,
    day_index: i32,
    all_days: bool,
    sort: i32,
    query: QString,
    scope: i32,
    searching: bool,
    found: i32,
    more: bool,
    reading: bool,
    busy: bool,
    error: QString,
    notice: QString,
    saved: QString,

    backend: Backend,
    directory: Arc<Directory>,
    conversations: Option<NonNull<RowModel>>,
    days: Option<NonNull<RowModel>>,
    messages: Option<NonNull<RowModel>>,
    all: Vec<Place>,
    shown: Vec<Place>,
    open: Option<Place>,
    days_of: Vec<Day>,
    day_list: Vec<i32>,
    span: Option<(usize, usize)>,
    reading_on: bool,
    results: Vec<(Place, Vec<Hit>)>,
    stop: Arc<AtomicBool>,
    exporting: bool,
    progress: QString,
    cancel: Arc<AtomicBool>,
    running: u32,
    refreshes: u32,
}

fn page_labels() -> serde_json::Value {
    serde_json::json!({
        //: The page's language, for browsers and screen readers: its code (BCP 47), "de" for German.
        "lang": translate("WebExport", "en"),
        "unsupported": translate("WebExport", "This page needs a newer browser."),
        "noscript": translate("WebExport", "This page needs JavaScript."),
        "all": translate("LogBrowser", "All"),
        "search": translate("WebExport", "Search"),
        "sorts": [translate("LogViewer", "Newest first"), translate("LogViewer", "Biggest first"), translate("LogViewer", "Most long posts first")],
        "sortLabel": translate("WebExport", "Order of the days"),
        "longTip": translate("LogViewer", "Long posts: messages of 300 characters or more."),
        //: Shown beside any count: no plural forms here.
        "found": translate("WebExport", "%n found"),
        "none": translate("WebExport", "Nothing found"),
        "days": translate("WebExport", "Days"),
        "results": translate("LogViewer", "Back to Results"),
        "expand": translate("WebExport", "Show the whole ad"),
        "ranks": {
            "gem": translate("Colors", "Chat operator"),
            "key": translate("Colors", "Channel owner"),
            "star": translate("Colors", "Channel operator"),
            "shield-halved": translate("Colors", "Room operator"),
        },
        "filter": translate("WebExport", "Filter"),
        "privates": translate("WebExport", "Private Messages"),
        "channels": translate("WebExport", "Channels"),
    })
}

pub(crate) fn human_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..0x10_0000 => format!("{:.1} KiB", bytes as f64 / 1024.0),
        0x10_0000..0x4000_0000 => format!("{:.1} MiB", bytes as f64 / 1048576.0),
        _ => format!("{:.1} GiB", bytes as f64 / 1073741824.0),
    }
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

/// `seq` holds the day too (`day << 20 | line`), so the list can tell which day a row is from.
pub(crate) const CONVERSATION_ROLES: [&str; 4] = ["place", "name", "kind", "hits"];
pub(crate) const DAY_ROLES: [&str; 3] = ["day", "label", "hits"];

fn damage(days: &[(String, u16)]) -> Option<String> {
    let list: Vec<String> = days.iter().map(|(name, day)| format!("{name} ({})", logs::day_label(*day))).collect();
    (!list.is_empty()).then(|| args(&translate("LogBrowser", "Some lines are damaged and can't be read: %1"), &[&list.join(", ")]))
}

fn message_row(r: &Record, day: u16, line: usize, me: &str, marked: bool, names: &Names) -> Row {
    let shown = render_plain(&r.text, &[], Some(names));
    row![
        ((day as i64) << 20) | line as i64,
        r.kind as i32,
        qs(&r.sender),
        qs(&shown.html),
        r.time as i64,
        marked,
        qs(&gender_color(names.gender(&r.sender), background())),
        r.sender.eq_ignore_ascii_case(me),
        qs(&r.text),
        qs(&shown.overlays.join("\n")),
        qs(names.rank(&r.sender)),
        false,
        qs(&logs::day_label(day)),
    ]
}

impl cxx_qt::Initialize for qobject::LogBrowser {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().set_day(-1);
        self.as_mut().set_day_index(-1);
        self.as_mut().set_conversation_index(-1);
        self.as_mut().set_reading(true);
        self.as_mut().on_sort_changed(|obj| obj.show_days()).release();
        self.as_mut().on_conversation_filter_changed(|obj| obj.show_conversations()).release();
        self.as_mut().on_query_changed(|obj| obj.start_search()).release();
        self.as_mut().on_scope_changed(|obj| if !obj.query.is_empty() { obj.start_search() }).release();
        self.refresh();
    }
}

impl qobject::LogBrowser {
    fn with_names<R>(&self, f: impl FnOnce(&str, &Names) -> R) -> R {
        let me = self.me();
        let names = Names::new(&self.directory, &crate::client::profiles::gender, &me, self.open.as_ref().map_or("", |p| &p.key));
        f(&me, &names)
    }

    fn use_directory(mut self: Pin<&mut Self>, directory: &QString) {
        self.as_mut().rust_mut().directory = Arc::new(serde_json::from_str(&directory.to_string()).unwrap_or_default());
    }

    fn render_again(self: Pin<&mut Self>) {
        let Some(mut m) = model(self.messages) else { return };
        let rows: Vec<Row> = self.with_names(|me, names| {
            m.rows()
                .iter()
                .map(|row| {
                    let (seq, text) = (row[0].value::<i64>().unwrap_or_default(), row[8].value::<QString>().unwrap_or_default().to_string());
                    let sender = row[2].value::<QString>().unwrap_or_default().to_string();
                    let r = Record { time: row[4].value::<i64>().unwrap_or_default() as u32, kind: row[1].value::<i32>().unwrap_or_default() as u8, sender, text };
                    message_row(&r, (seq >> 20) as u16, (seq & 0xf_ffff) as usize, me, row[5].value::<bool>().unwrap_or_default(), names)
                })
                .collect()
        });
        for (i, row) in rows.into_iter().enumerate() {
            if m.rows()[i] != row {
                m.as_mut().update(i, row);
            }
        }
    }

    fn bbcode(&self, text: &QString, spoilers: &QList<i32>, _message_in: &QString) -> QMap<QMapPair_QString_QVariant> {
        self.with_names(|_, names| rendered_map(render_plain(&text.to_string(), &revealed(spoilers), Some(names))))
    }

    fn bbcode_source(&self, text: &QString, spoilers: &QList<i32>, from: i32, to: i32) -> QString {
        source_plain(&text.to_string(), &revealed(spoilers), from, to)
    }

    unsafe fn bind(mut self: Pin<&mut Self>, conversations: *mut RowModel, days: *mut RowModel, messages: *mut RowModel) {
        let mut r = self.as_mut().rust_mut();
        r.conversations = NonNull::new(conversations);
        r.days = NonNull::new(days);
        r.messages = NonNull::new(messages);
    }

    fn refresh(mut self: Pin<&mut Self>) {
        let backend = crate::services::log_backend();
        let place = match &backend {
            Backend::Folder(dir) => dir.clone(),
            Backend::Store => logdb::db_path(),
        };
        self.as_mut().set_root(qs(&place.to_string_lossy()));
        self.as_mut().set_folder(matches!(backend, Backend::Folder(_)));
        self.as_mut().rust_mut().backend = backend.clone();
        self.as_mut().rust_mut().refreshes += 1;
        let (wanted, thread) = (self.refreshes, self.qt_thread());
        log_job(move || {
            let result = backend.open().and_then(|logs| logs.characters());
            let _ = thread.queue_guarded(move |mut obj| {
                if obj.refreshes != wanted {
                    return;
                }
                let mut names = result.unwrap_or_else(|e| {
                    obj.as_mut().set_error(qs(&args(&translate("LogBrowser", "Cannot read %1: %2"), &[&place.to_string_lossy(), &e.to_string()])));
                    Vec::new()
                });
                names.sort_by_key(|n| n.to_lowercase());
                obj.as_mut().set_characters(names.iter().map(|n| qs(n)).collect());
                obj.refreshed();
            });
        });
    }

    fn background<T: Send + 'static>(
        mut self: Pin<&mut Self>,
        work: impl FnOnce(Box<dyn Logs>) -> std::io::Result<T> + Send + 'static,
        still_wanted: impl FnOnce(&qobject::LogBrowser) -> bool + Send + 'static,
        done: impl FnOnce(Pin<&mut qobject::LogBrowser>, T) + Send + 'static,
    ) {
        self.as_mut().rust_mut().running += 1;
        self.as_mut().set_busy(true);
        self.as_mut().set_error(QString::default());
        let backend = self.backend.clone();
        let thread = self.qt_thread();
        log_job(move || {
            let result = backend.open().and_then(work);
            let _ = thread.queue_guarded(move |mut obj| {
                obj.as_mut().rust_mut().running -= 1;
                let idle = obj.running == 0;
                obj.as_mut().set_busy(!idle);
                if !still_wanted(&obj) {
                    return;
                }
                match result {
                    Ok(v) => done(obj, v),
                    Err(e) => {
                        obj.as_mut().rust_mut().reading_on = false;
                        obj.set_error(qs(&e.to_string()));
                    }
                }
            });
        });
    }

    fn load<T: Send + 'static>(
        self: Pin<&mut Self>,
        work: impl FnOnce(&dyn Logs) -> std::io::Result<T> + Send + 'static,
        still_wanted: impl FnOnce(&qobject::LogBrowser) -> bool + Send + 'static,
        done: impl FnOnce(Pin<&mut qobject::LogBrowser>, T) + Send + 'static,
    ) {
        self.background(
            move |store| Ok((work(&*store)?, store.damaged())),
            still_wanted,
            |mut obj, (found, damaged)| {
                done(obj.as_mut(), found);
                if let Some(text) = damage(&damaged) {
                    obj.set_error(qs(&text));
                }
            },
        );
    }

    fn scope_of(&self, scope: &QString) -> Option<(String, fcq_core::export::Scope)> {
        use fcq_core::export::Scope;
        let scope = scope.to_string();
        let open = self.open.clone().unwrap_or_default();
        let key = open.key;
        let character = if scope == "character" || open.owner.is_empty() { self.character.to_string() } else { open.owner };
        let scope = match scope.as_str() {
            "day" if !key.is_empty() && self.day >= 0 => Scope::Day(key, self.day as u16),
            "conversation" if !key.is_empty() => Scope::Conversation(key),
            "character" if !character.is_empty() => Scope::Character,
            _ => return None,
        };
        Some((character, scope))
    }

    fn exported(mut self: Pin<&mut Self>, path: &std::path::Path, damaged: &[(String, u16)]) {
        let dir = path.parent().map_or_else(String::new, |d| d.to_string_lossy().into_owned());
        let file = path.file_name().map_or_else(String::new, |f| f.to_string_lossy().into_owned());
        let saved = args(&translate("LogBrowser", "Saved %1 to %2"), &[&file, &dir]);
        self.as_mut().set_notice(qs(&[Some(saved), damage(damaged)].into_iter().flatten().collect::<Vec<_>>().join("\n")));
        self.set_saved(qs(&path.to_string_lossy()));
    }

    fn export_logs(mut self: Pin<&mut Self>, scope: &QString, format: &QString, directory: &QString) {
        use fcq_core::export::{self, fchat::Format};
        if format.to_string() == "fcq" {
            return self.export_pages(scope, directory);
        }
        let Some(format) = Format::parse(&format.to_string()) else { return };
        let Some((character, scope)) = self.scope_of(scope) else { return };
        let directory: fcq_core::export::Directory = serde_json::from_str(&directory.to_string()).unwrap_or_default();
        let out = settings::expand_dir(&crate::client::global().settings.log_export_dir).unwrap_or_else(settings::downloads_dir);
        self.as_mut().set_notice(QString::default());
        self.as_mut().background(
            move |store| Ok((export::fchat::export(&*store, &character, &scope, format, &directory, &out)?, store.damaged())),
            |_| true,
            |obj, (path, damaged)| obj.exported(&path, &damaged),
        );
    }

    fn export_pages(mut self: Pin<&mut Self>, scope: &QString, directory: &QString) {
        use fcq_core::export::Directory;
        if self.exporting {
            return;
        }
        let Some((character, scope)) = self.scope_of(scope) else { return };
        let mut dir: Directory = serde_json::from_str(&directory.to_string()).unwrap_or_default();
        let g = crate::client::global();
        let s = &g.settings;
        if dir.characters.is_empty() {
            dir.disabled_tags = s.disallowed_tags.clone();
            dir.fancy = s.standardize_fancy_chat;
        }
        let (clock, animate, avatars) = (s.clock.clone(), s.animated_eicons, s.show_avatars && s.show_avatar_in_message);
        let out = settings::expand_dir(&s.log_export_dir).unwrap_or_else(settings::downloads_dir);
        drop(g);
        let labels = page_labels();
        let cancel = Arc::new(AtomicBool::new(false));
        self.as_mut().rust_mut().cancel = cancel.clone();
        self.as_mut().set_notice(QString::default());
        self.as_mut().set_error(QString::default());
        self.as_mut().set_exporting(true);
        self.as_mut().set_progress(qs(&translate("LogBrowser", "Exporting…")));
        let backend = self.backend.clone();
        let thread = self.qt_thread();
        log_job(move || {
            use fcq_core::export::fcq::{self, Job, Look};
            let ranks: Vec<(&str, &str)> = ["gem", "key", "star", "shield-halved"].into_iter().filter_map(|r| Some((r, crate::qapp::own_svg(r)?))).collect();
            let look = Look {
                dir: &dir,
                labels: &labels,
                clock: &|t| crate::qapp::ffi::clock(i64::from(t), &clock),
                size: &|b| human_size(b),
                long_posts: &|n| crate::qapp::translate_n("WebExport", "%n long post(s)", "", n as i32),
                lookup: &|name| crate::client::profiles::gender(name),
                rank_icons: &ranks,
                avatars,
                animate,
            };
            let shown = std::sync::Mutex::new(std::time::Instant::now() - std::time::Duration::from_secs(1));
            let progress = |done: usize, total: usize| {
                let mut last = shown.lock().unwrap_or_else(|e| e.into_inner());
                if done < total && last.elapsed() < std::time::Duration::from_millis(200) {
                    return;
                }
                *last = std::time::Instant::now();
                let text = args(&translate("LogBrowser", "Exporting: (e)icons %1 of %2"), &[&done.to_string(), &total.to_string()]);
                let _ = thread.queue_guarded(move |obj| obj.set_progress(qs(&text)));
            };
            let job = Job {
                fetch: &|url, download| Some(Vec::<u8>::from(&crate::qapp::ffi::export_image(url, download))).filter(|bytes| !bytes.is_empty()),
                progress: &progress,
                cancelled: &|| cancel.load(Relaxed),
            };
            let result = backend.open().and_then(|store| Ok((fcq::export(&*store, &character, &scope, &look, &job, &out)?, store.damaged())));
            // `exporting` ending is the sign it's done.
            let _ = thread.queue_guarded(move |mut obj| {
                obj.as_mut().set_progress(QString::default());
                match result {
                    Ok((path, damaged)) => obj.as_mut().exported(&path, &damaged),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => obj.as_mut().set_notice(qs(&translate("LogBrowser", "Export cancelled"))),
                    Err(e) => obj.as_mut().set_error(qs(&e.to_string())),
                }
                obj.set_exporting(false);
            });
        });
    }

    fn cancel_export(&self) {
        self.cancel.store(true, Relaxed);
    }

    fn export_format(&self) -> QString {
        qs(&crate::client::global().settings.log_export_format)
    }

    fn remember_export(&self, format: &QString) {
        let mut g = crate::client::global();
        g.settings.log_export_format = format.to_string();
        crate::client::save_global(&g);
    }

    fn fix_logs(mut self: Pin<&mut Self>) {
        let character = self.character.to_string();
        let Backend::Folder(root) = self.backend.clone() else { return };
        if character.is_empty() {
            return;
        }
        self.as_mut().set_notice(QString::default());
        if crate::client::is_open(&character) {
            return self.set_error(qs(&args(&translate("LogBrowser", "%1 is online. Log out before fixing logs."), &[&character])));
        }
        let name = character.clone();
        self.as_mut().background(
            move |_| {
                crate::services::flush();
                LogStore::new(root).fix(&name)
            },
            |_| true,
            move |obj, backup| {
                let done = args(&translate("LogBrowser", "Fixed the logs of %1."), &[&character]);
                let kept = backup.map(|b| args(&translate("LogBrowser", "The originals of the files it changed are in %1."), &[&b.to_string_lossy()]));
                obj.set_notice(qs(&kept.map_or(done.clone(), |k| format!("{done} {k}"))));
            },
        );
    }

    fn open_character(mut self: Pin<&mut Self>, name: &QString) {
        self.as_mut().set_character(name.clone());
        if !(self.scope == 2 && !self.query.is_empty()) {
            self.as_mut().clear_conversation();
        }
        self.as_mut().rust_mut().all.clear();
        self.as_mut().show_conversations();
        if self.scope == 1 && !self.query.is_empty() {
            self.as_mut().start_search();
        }
        self.load_all(name.to_string());
    }

    fn load_all(self: Pin<&mut Self>, name: String) {
        let wanted = name.clone();
        self.background(
            move |store| store.conversations(&name),
            move |obj| obj.character.to_string() == wanted,
            move |mut obj, mut list| {
                list.sort_by_key(|(_, n)| n.to_lowercase());
                let owner = obj.character.to_string();
                obj.as_mut().rust_mut().all = list.into_iter().map(|(key, name)| Place { owner: owner.clone(), key, name }).collect();
                obj.show_conversations();
            },
        );
    }

    fn listing(&self) -> bool {
        self.scope >= 1 && !self.query.is_empty()
    }

    fn show_conversations(mut self: Pin<&mut Self>) {
        let needle = self.conversation_filter.to_string().to_lowercase();
        let listing = self.listing();
        let everywhere = listing && self.scope == 2;
        let me = self.character.to_string();
        let listed: Vec<(Place, i32)> = if listing {
            self.results.iter().map(|(p, hits)| (p.clone(), hits.len() as i32)).collect()
        } else {
            self.all.iter().map(|p| (p.clone(), -1)).collect()
        };
        let label = |p: &Place| {
            if everywhere && !p.owner.is_empty() && (p.owner != me || !p.key.starts_with('#')) {
                args(&translate("LogBrowser", "%1 (as %2)"), &[&p.name, &p.owner])
            } else {
                p.name.clone()
            }
        };
        let mut listed: Vec<(Place, i32)> = listed.into_iter().filter(|(p, _)| label(p).to_lowercase().contains(&needle)).collect();
        if listing {
            listed.sort_by_cached_key(|(p, _)| label(p).to_lowercase());
        }
        let (shown, rows): (Vec<Place>, Vec<Row>) = listed
            .into_iter()
            .map(|(p, hits)| {
                let kind = if p.key == logs::CONSOLE_KEY { "console" } else if p.key.starts_with('#') { "channel" } else { "private" };
                let row = row![qs(&p.id()), qs(&label(&p)), qs(kind), hits];
                (p, row)
            })
            .unzip();
        let current = self.conversation.to_string();
        let index = shown.iter().position(|p| p.id() == current).map_or(-1, |i| i as i32);
        // Store first: the change notifies QML synchronously, which may call back into us. Synced,
        // so narrowing the filter removes rows instead of rebuilding.
        self.as_mut().rust_mut().shown = shown;
        if let Some(m) = model(self.conversations) {
            m.sync(rows);
        }
        self.set_conversation_index(index);
    }

    fn clear_conversation(mut self: Pin<&mut Self>) {
        self.as_mut().set_conversation(QString::default());
        self.as_mut().set_conversation_name(QString::default());
        self.as_mut().set_conversation_index(-1);
        self.as_mut().set_day(-1);
        self.as_mut().set_day_index(-1);
        let mut r = self.as_mut().rust_mut();
        r.open = None;
        r.days_of.clear();
        r.day_list.clear();
        r.span = None;
        for m in [self.days, self.messages] {
            if let Some(m) = model(m) {
                m.reset(Vec::new());
            }
        }
    }

    fn open_conversation(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        let Some(index) = self.shown.iter().position(|p| p.id() == id) else { return };
        let place = self.shown[index].clone();
        if !place.owner.is_empty() && place.owner != self.character.to_string() {
            self.as_mut().set_character(qs(&place.owner));
            self.as_mut().load_all(place.owner.clone());
        }
        self.as_mut().clear_conversation();
        self.as_mut().set_conversation(qs(&id));
        self.as_mut().set_conversation_name(qs(&place.name));
        self.as_mut().set_conversation_index(index as i32);
        self.as_mut().rust_mut().open = Some(place.clone());
        self.load(
            move |store| {
                let sizes = store.day_sizes(&place.owner, &place.key)?;
                let posts = store.day_posts(&place.owner, &place.key)?;
                Ok(sizes.into_iter().zip(posts).map(|((day, size), (_, posts))| Day { day, size, posts }).collect::<Vec<_>>())
            },
            move |obj| obj.conversation.to_string() == id,
            |mut obj, mut days| {
                days.sort_by_key(|d| d.day);
                obj.as_mut().rust_mut().days_of = days;
                if obj.query.is_empty() {
                    obj.as_mut().show_days();
                    obj.open_day(-1);
                } else if obj.scope >= 1 {
                    obj.as_mut().show_days();
                    obj.list_results();
                } else {
                    obj.start_search();
                }
            },
        );
    }

    fn show_days(mut self: Pin<&mut Self>) {
        let hits = self.hits_by_day();
        let mut days: Vec<Day> = self.days_of.iter().filter(|d| self.query.is_empty() || hits.contains_key(&d.day)).copied().collect();
        match self.sort {
            1 => days.sort_unstable_by(|a, b| b.size.cmp(&a.size).then(b.day.cmp(&a.day))),
            2 => days.sort_unstable_by(|a, b| b.posts.cmp(&a.posts).then(b.size.cmp(&a.size)).then(b.day.cmp(&a.day))),
            _ => days.sort_unstable_by_key(|d| std::cmp::Reverse(d.day)),
        }
        let searching = !self.query.is_empty();
        let all = if searching { self.open_hits().len() as i32 } else { -1 };
        let mut rows = vec![row![-1, qs(&translate("LogBrowser", "All")), all]];
        rows.extend(days.iter().map(|d| row![d.day as i32, qs(&logs::day_label(d.day)), hits.get(&d.day).map_or(-1, |&n| n as i32)]));
        let list: Vec<i32> = std::iter::once(-1).chain(days.iter().map(|d| d.day as i32)).collect();
        let index = if self.all_days { 0 } else { list.iter().position(|&d| d == self.day).map_or(-1, |i| i as i32) };
        self.as_mut().rust_mut().day_list = list;
        if let Some(m) = model(self.days) {
            m.reset(rows);
        }
        self.set_day_index(index);
    }

    fn open_hits(&self) -> &[Hit] {
        let open = self.open.as_ref();
        self.results.iter().find(|(p, _)| Some(p) == open).map_or(&[], |(_, h)| h)
    }

    fn hits_by_day(&self) -> std::collections::HashMap<u16, usize> {
        let mut by_day = std::collections::HashMap::new();
        for (day, _, _) in self.open_hits() {
            *by_day.entry(*day).or_default() += 1;
        }
        by_day
    }

    fn me(&self) -> String {
        match &self.open {
            Some(p) if !p.owner.is_empty() => p.owner.clone(),
            _ => self.character.to_string(),
        }
    }

    fn read(mut self: Pin<&mut Self>, day: u16, target: Target, all: bool) {
        let Some(place) = self.open.clone() else { return };
        let Some(at) = self.days_of.iter().position(|d| d.day == day) else { return };
        let index = if all { 0 } else { self.day_list.iter().position(|&d| d == day as i32).map_or(-1, |i| i as i32) };
        self.as_mut().set_reading(true);
        self.as_mut().set_all_days(all);
        self.as_mut().set_day(day as i32);
        self.as_mut().set_day_index(index);
        let mut r = self.as_mut().rust_mut();
        r.span = Some((at, at));
        r.reading_on = false;
        let id = place.id();
        self.load(
            move |store| store.read_day(&place.owner, &place.key, day),
            move |obj| obj.conversation.to_string() == id && obj.reading && obj.span == Some((at, at)),
            move |mut obj, records| {
                if all && records.is_empty() && at > 0 {
                    let before = obj.days_of[at - 1].day;
                    return obj.read(before, target, true);
                }
                let marked = match target {
                    Target::Line(i) => Some(i),
                    _ => None,
                };
                let rows = obj.with_names(|me, names| records.iter().enumerate().map(|(i, r)| message_row(r, day, i, me, marked == Some(i), names)).collect());
                obj.as_mut().rust_mut().reading_on = true;
                if let Some(m) = model(obj.messages) {
                    m.reset(rows);
                }
                obj.as_mut().show_row(match target {
                    Target::Start => 0,
                    Target::End => -1,
                    Target::Line(i) => i as i32,
                });
                obj.as_mut().rust_mut().reading_on = false;
            },
        );
    }

    fn open_day(self: Pin<&mut Self>, day: i32) {
        if day < 0 {
            if !self.query.is_empty() {
                self.list_results();
            } else if let Some(d) = self.days_of.last().map(|d| d.day) {
                self.read(d, Target::End, true);
            }
            return;
        }
        let Ok(day) = u16::try_from(day) else { return };
        let first = self.open_hits().iter().filter(|h| h.0 == day).map(|h| h.1).min();
        self.read(day, first.map_or(Target::Start, Target::Line), false);
    }

    fn read_on(mut self: Pin<&mut Self>, direction: i32) {
        let Some((first, last)) = self.span else { return };
        if !self.reading || !self.all_days || self.reading_on {
            return;
        }
        let next = if direction < 0 { first.checked_sub(1) } else { Some(last + 1).filter(|&i| i < self.days_of.len()) };
        let (Some(next), Some(place)) = (next, self.open.clone()) else { return };
        let day = self.days_of[next].day;
        self.as_mut().rust_mut().reading_on = true;
        let id = place.id();
        self.load(
            move |store| store.read_day(&place.owner, &place.key, day),
            move |obj| obj.conversation.to_string() == id && obj.reading && obj.span == Some((first, last)),
            move |mut obj, records| {
                let rows: Vec<Row> = obj.with_names(|me, names| records.iter().enumerate().map(|(i, r)| message_row(r, day, i, me, false, names)).collect());
                let n = rows.len() as i32;
                let at = if direction < 0 { 0 } else { model(obj.messages).map_or(0, |m| m.rows().len()) };
                {
                    let mut r = obj.as_mut().rust_mut();
                    r.span = Some(if direction < 0 { (next, last) } else { (first, next) });
                    r.reading_on = false;
                }
                if let Some(m) = model(obj.messages) {
                    m.insert(at, rows);
                }
                if n == 0 {
                    obj.read_on(direction);
                } else if direction < 0 {
                    obj.prepended(n);
                }
            },
        );
    }

    fn day_in_view(self: Pin<&mut Self>, seq: i64) {
        let day = (seq >> 20) as i32;
        if self.reading && self.all_days && day != self.day {
            self.set_day(day);
        }
    }

    fn step_conversation(self: Pin<&mut Self>, delta: i32) {
        let n = self.shown.len() as i32;
        if n == 0 {
            return;
        }
        let next = (self.conversation_index + delta).clamp(0, n - 1);
        if next != self.conversation_index {
            let id = qs(&self.shown[next as usize].id());
            self.open_conversation(&id);
        }
    }

    fn step_day(self: Pin<&mut Self>, delta: i32) {
        let n = self.day_list.len() as i32;
        if n == 0 {
            return;
        }
        let next = (self.day_index + delta).clamp(0, n - 1);
        if next != self.day_index {
            let day = self.day_list[next as usize];
            self.open_day(day);
        }
    }

    fn start_search(mut self: Pin<&mut Self>) {
        self.stop.store(true, Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        let needle = self.query.to_string();
        let listing = self.listing();
        let (everywhere, character) = (self.scope == 2, self.character.to_string());
        {
            let mut r = self.as_mut().rust_mut();
            r.stop = stop.clone();
            r.results.clear();
        }
        self.as_mut().set_found(0);
        self.as_mut().set_more(false);
        self.as_mut().set_searching(false);
        if needle.is_empty() {
            self.as_mut().show_conversations();
            if let Some(p) = self.open.clone().filter(|p| p.owner.is_empty()) {
                let id = format!("{character}/{}", p.key);
                if self.shown.iter().any(|s| s.id() == id) {
                    self.open_conversation(&qs(&id));
                    return;
                }
            }
            self.as_mut().show_days();
            self.open_day(-1);
            return;
        }
        self.as_mut().set_reading(false);
        self.as_mut().set_all_days(true);
        self.as_mut().set_day_index(0);
        if let Some(m) = model(self.messages) {
            m.reset(Vec::new());
        }
        let place = self.open.clone();
        if listing {
            self.as_mut().clear_conversation();
            self.as_mut().show_conversations();
        } else if place.is_none() {
            return;
        } else {
            self.as_mut().show_days();
        }
        self.as_mut().set_searching(true);
        let backend = self.backend.clone();
        let thread = self.qt_thread();
        log_job(move || {
            let total = std::cell::Cell::new(0);
            let send = |place: Place, day: u16, mut hits: logsearch::Hits| {
                hits.truncate(MAX_FOUND - total.get());
                total.set(total.get() + hits.len());
                if !hits.is_empty() {
                    let (stop, more) = (stop.clone(), total.get() == MAX_FOUND);
                    let _ = thread.queue_guarded(move |obj| obj.add_hits(&stop, place, day, hits, more));
                }
                total.get() < MAX_FOUND && !stop.load(Relaxed)
            };
            let result = if listing {
                let places = backend.open().and_then(|logs| match everywhere {
                    true => logs.places(),
                    false => Ok(logs.conversations(&character)?.into_iter().map(|(key, name)| (character.clone(), key, name)).collect()),
                });
                places.and_then(|places| {
                    logsearch::search_all(&|| backend.open(), &places, &needle, MAX_FOUND, &stop, |(owner, key, name), day, hits| {
                        send(Place { owner: owner.clone(), key: key.clone(), name: name.clone() }, day, hits)
                    })
                })
            } else {
                backend.open().and_then(|logs| {
                    let place = place.unwrap_or_default();
                    logsearch::search(&*logs, &place.owner, &place.key, &needle, MAX_FOUND, |day, hits| send(place.clone(), day, hits))?;
                    Ok(logs.damaged())
                })
            };
            let error = result.map_or_else(|e| Some(e.to_string()), |damaged| damage(&damaged));
            let _ = thread.queue_guarded(move |mut obj| {
                if Arc::ptr_eq(&obj.stop, &stop) {
                    obj.as_mut().set_searching(false);
                    if let Some(e) = error {
                        obj.set_error(qs(&e));
                    }
                }
            });
        });
    }

    fn add_hits(mut self: Pin<&mut Self>, stop: &Arc<AtomicBool>, place: Place, day: u16, hits: logsearch::Hits, more: bool) {
        if !Arc::ptr_eq(&self.stop, stop) {
            return;
        }
        self.as_mut().set_more(more);
        let n = hits.len() as i32;
        let found = self.found;
        self.as_mut().set_found(found + n);
        let hits: Vec<Hit> = hits.into_iter().map(|(at, r)| (day, at, r)).collect();
        let open = self.open.as_ref() == Some(&place);
        let rows: Vec<Row> = if open && !self.reading {
            self.with_names(|me, names| hits.iter().map(|(day, at, r)| message_row(r, *day, *at, me, false, names)).collect())
        } else {
            Vec::new()
        };
        {
            let mut r = self.as_mut().rust_mut();
            match r.results.iter_mut().find(|(p, _)| *p == place) {
                Some((_, list)) => list.extend(hits),
                None => r.results.push((place.clone(), hits)),
            }
        }
        if self.listing() {
            self.as_mut().show_conversations();
            if self.open.is_none() && (place.owner.is_empty() || place.owner == self.character.to_string()) {
                self.as_mut().open_conversation(&qs(&place.id()));
                return;
            }
        }
        if open {
            self.as_mut().show_days();
            if let Some(m) = model(self.messages) {
                let at = m.rows().len();
                m.insert(at, rows);
            }
        }
    }

    fn list_results(mut self: Pin<&mut Self>) {
        let rows = self.with_names(|me, names| self.open_hits().iter().map(|(day, at, r)| message_row(r, *day, *at, me, false, names)).collect());
        self.as_mut().set_reading(false);
        self.as_mut().set_all_days(true);
        self.as_mut().set_day_index(0);
        self.as_mut().rust_mut().span = None;
        if let Some(m) = model(self.messages) {
            m.reset(rows);
        }
        self.show_row(0);
    }

    fn show_results(self: Pin<&mut Self>) {
        if !self.query.is_empty() {
            self.list_results();
        }
    }

    fn go_to(self: Pin<&mut Self>, row: i32) {
        let Some(&(day, at, _)) = usize::try_from(row).ok().and_then(|i| self.open_hits().get(i)) else { return };
        self.read(day, Target::Line(at), false);
    }
}
