//! Bringing logs and settings over from F-Chat's folders and back, for the QML dialogs. A plan runs
//! on its own thread; QML polls `status`.
//! A plan is JSON: `{kind: "import"|"export"|"folder", folder, logs: "keep"|"copy"|"", choice:
//! {pins, ads, recent, eicons, hidden, status}, backup, backupDir}`. `logs` "keep" makes `folder`
//! where logs live; "copy" copies them into the store and, once finished (not cancelled), keeps
//! them there. "export" writes the store's logs into `folder`; "folder" does that, then keeps logs
//! there.

use crate::client::{Locked, global, save_global};
use crate::logview::human_size;
use crate::qapp::{args, translate, translate_n};
use fcq_core::branding::DISPLAY_NAME;
use fcq_core::logdb::{self, Backend, LogDb};
use fcq_core::logmove::{self, Progress, Source};
use fcq_core::settings::{self, ImportChoice};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

static START: OnceLock<&str> = OnceLock::new();
static PLAN: Mutex<Option<Value>> = Mutex::new(None);

pub fn prepare() {
    let (want_store, root, chosen) = {
        let mut g = global();
        let chosen = !g.log_backend.is_empty();
        // First start: someone with logs in F-Chat's folder keeps logging there, so answering
        // "Not now" doesn't leave them on an empty store. Saved, so it can't switch on its own.
        if !chosen {
            if logdb::db_path().exists() {
                g.use_store();
                g.bring_over_asked = true;
            } else if settings::portable().is_none() && logmove::survey(&g.log_root()).is_some_and(|s| s.bytes > 0) {
                let root = g.log_root();
                g.use_folder(&root);
            } else {
                g.use_store();
            }
            save_global(&g);
        }
        (!g.wants_folder(), g.log_root(), chosen)
    };
    let place = if want_store { logdb::db_path() } else { root.clone() };
    let missing = chosen && !place.exists();
    if let (_, Some(e)) = logdb::choose(want_store, &root, &logdb::db_path()) {
        let _ = crate::services::STORE_PROBLEM.set(e.to_string());
        let _ = START.set("");
        return;
    }
    if missing {
        settings::add_start_note(crate::services::logs_missing(&place));
    }
    let pending = {
        let mut g = global();
        let pending = std::mem::take(&mut g.pending_bring_over);
        if !pending.is_empty() {
            // Cleared before it runs: a plan that crashes FCQ mustn't rerun at every start.
            save_global(&g);
        }
        serde_json::from_str::<Value>(&pending).ok()
    };
    let start = if pending.is_some() {
        "run"
    } else if !global().bring_over_asked && sources().iter().any(|s| s.1.is_some()) {
        "ask"
    } else {
        ""
    };
    *PLAN.locked() = pending;
    let _ = START.set(start);
}

pub fn start_kind() -> String {
    START.get().copied().unwrap_or_default().to_string()
}

pub fn place_json() -> String {
    match crate::services::log_backend() {
        Backend::Folder(dir) => json!({ "backend": "folder", "path": dir.to_string_lossy() }),
        Backend::Store => json!({ "backend": "store", "path": logdb::db_path().to_string_lossy() }),
    }
    .to_string()
}

pub fn store_problem() -> String {
    crate::services::STORE_PROBLEM.get().cloned().unwrap_or_default()
}

fn source_json(id: &str, path: &Path, found: Option<&Source>) -> Value {
    json!({
        "id": id, "path": path.to_string_lossy(), "found": found.is_some(),
        "characters": found.map_or(0, |s| s.characters), "bytes": found.map_or(0, |s| s.bytes), "newest": found.map_or(0, |s| s.newest),
    })
}

fn sources() -> Vec<(&'static str, Option<Source>, PathBuf)> {
    [("fchat", settings::default_log_root()), ("horizon", settings::horizon_log_root())].into_iter().map(|(id, path)| (id, logmove::survey(&path), path)).collect()
}

pub fn sources_json() -> String {
    Value::from(sources().iter().map(|(id, found, path)| source_json(id, path, found.as_ref())).collect::<Vec<_>>()).to_string()
}

pub fn survey_json(path: &str) -> String {
    let path = PathBuf::from(path);
    source_json("other", &path, logmove::survey(&path).as_ref()).to_string()
}

pub fn counts_json(path: &str) -> String {
    let all = ImportChoice { pins: true, ads: true, recent: true, eicons: true, hidden: true, status: true };
    let b = crate::client::bring_over_settings(Path::new(path), all, false);
    json!({ "pins": b.pins, "ads": b.ads, "status": b.status, "eicons": b.eicons, "hidden": b.hidden }).to_string()
}

pub fn free_space(path: &str) -> f64 {
    let mut dir = Path::new(path);
    while !dir.exists() {
        let Some(parent) = dir.parent() else { break };
        dir = parent;
    }
    crate::qapp::ffi::free_space(&dir.to_string_lossy()) as f64
}

#[derive(Default)]
struct Guess {
    progress: Progress,
    result: Mutex<Option<std::io::Result<logmove::Estimate>>>,
}

static GUESS: Mutex<Option<Arc<Guess>>> = Mutex::new(None);

pub fn estimate(path: &str) {
    estimate_cancel();
    let (guess, root) = (Arc::new(Guess::default()), PathBuf::from(path));
    *GUESS.locked() = Some(guess.clone());
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| logmove::estimate(&root, &guess.progress)))
            .unwrap_or_else(|_| Err(std::io::Error::other("internal error")));
        *guess.result.locked() = Some(r);
    });
}

pub fn estimate_cancel() {
    if let Some(g) = GUESS.locked().take() {
        g.progress.cancel.store(true, Relaxed);
    }
}

pub fn estimate_json() -> String {
    let Some(g) = GUESS.locked().clone() else { return json!({ "done": false }).to_string() };
    match &*g.result.locked() {
        None => json!({ "done": false }),
        Some(Ok(e)) => json!({ "done": true, "store": e.store, "zip": e.zip }),
        Some(Err(_)) => json!({ "done": true, "failed": true }),
    }
    .to_string()
}

pub fn decline() {
    let mut g = global();
    g.bring_over_asked = true;
    save_global(&g);
}

pub fn defer(plan: &str) {
    let mut g = global();
    g.pending_bring_over = plan.to_string();
    save_global(&g);
}

#[derive(Default)]
struct Job {
    progress: Progress,
    step: Mutex<(&'static str, Option<Instant>)>,
    end: Mutex<Option<End>>,
}

#[derive(Clone)]
struct End(String, String, bool);

static JOB: Mutex<Option<Arc<Job>>> = Mutex::new(None);

pub fn run(plan: &str) {
    if JOB.locked().as_ref().is_some_and(|j| j.end.locked().is_none()) {
        return;
    }
    let plan = if plan.is_empty() { PLAN.locked().take() } else { serde_json::from_str(plan).ok() };
    let Some(plan) = plan else { return };
    let job = Arc::new(Job::default());
    *JOB.locked() = Some(job.clone());
    std::thread::spawn(move || {
        let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match plan["kind"].as_str() {
            Some("export") => export(&plan, &job, false),
            Some("folder") => export(&plan, &job, true),
            _ => import(&plan, &job),
        }))
        .unwrap_or_else(|_| End(translate("LogMove", "An internal error stopped this. The logs may be partly copied; the backup, if one was made, is untouched."), String::new(), true));
        *job.end.locked() = Some(end);
    });
}

pub fn cancel() {
    if let Some(job) = &*JOB.locked() {
        job.progress.cancel.store(true, Relaxed);
    }
}

pub fn status() -> String {
    let Some(job) = JOB.locked().clone() else { return "{}".into() };
    let (step, began) = *job.step.locked();
    let end = job.end.locked().clone();
    json!({
        "step": step, "done": job.progress.done.load(Relaxed), "total": job.progress.total.load(Relaxed),
        "ms": began.map_or(0, |t| t.elapsed().as_millis() as u64),
        "finished": end.is_some(),
        "text": end.as_ref().map_or("", |e| &e.0), "folder": end.as_ref().map_or("", |e| &e.1), "error": end.as_ref().is_some_and(|e| e.2),
    })
    .to_string()
}

impl Job {
    fn step(&self, name: &'static str) {
        self.progress.step(0);
        *self.step.locked() = (name, Some(Instant::now()));
    }
}

fn dir(plan: &Value, key: &str) -> PathBuf {
    PathBuf::from(plan[key].as_str().unwrap_or_default())
}

fn zip_name(dir: &Path, what: &str) -> PathBuf {
    let stamp = fcq_core::profile::local_datetime(settings::now_secs() as i64).replace(' ', "-").replace(':', "");
    (0..).map(|n| dir.join(if n == 0 { format!("{what}-{stamp}.zip") } else { format!("{what}-{stamp}-{n}.zip") })).find(|p| !p.exists()).unwrap()
}

fn keep_logs(change: impl FnOnce(&mut fcq_core::settings::Global)) {
    let mut g = global();
    change(&mut g);
    save_global(&g);
}

fn backup(plan: &Value, job: &Job, what: &str, make: impl FnOnce(&Path, &Progress) -> std::io::Result<()>) -> Result<Option<PathBuf>, End> {
    if plan["backup"] != true {
        return Ok(None);
    }
    job.step("backup");
    let out = zip_name(&dir(plan, "backupDir"), what);
    match make(&out, &job.progress) {
        Ok(()) => Ok(Some(out)),
        Err(e) if logmove::is_cancelled(&e) => Err(End(translate("LogMove", "Cancelled: the backup was deleted, and nothing was brought over."), String::new(), false)),
        Err(e) => Err(End(args(&translate("LogMove", "The backup failed, so nothing was done: %1"), &[&e.to_string()]), String::new(), true)),
    }
}

fn failures(r: &logmove::Report) -> Option<String> {
    (r.failed > 0).then(|| args(&translate_n("LogMove", "%n file(s) couldn't be copied: %1", "", r.failed as i32), &[&r.errors.join("; ")]))
}

fn import(plan: &Value, job: &Job) -> End {
    let root = dir(plan, "folder");
    let mode = plan["logs"].as_str().unwrap_or_default();
    let was_folder = global().wants_folder();
    decline();
    let backed = match backup(plan, job, "fchat-logs", |out, p| logmove::backup_folder(&root, out, p)) {
        Ok(b) => b,
        Err(end) => return end,
    };
    let (mut text, mut error, mut copied) = (Vec::new(), false, None);
    if mode == "keep" {
        keep_logs(|g| g.use_folder(&root));
        text.push(args(&translate("LogMove", "Logs are kept in %1 from now on, shared with the other F-Chat clients."), &[&root.to_string_lossy()]));
    }
    if mode == "copy" {
        job.step("import");
        match logmove::import(&root, &logdb::db_path(), &job.progress) {
            Ok(r) => {
                let switched = r.switch_to_store(&mut global());
                if switched {
                    save_global(&global());
                    let _ = LogDb::open(&logdb::db_path()).and_then(|db| db.close_old());
                }
                text.push(if r.cancelled && was_folder {
                    translate("LogMove", "Cancelled. Copied files were not deleted, the transfer can be continued.")
                } else if r.cancelled {
                    translate("LogMove", "Cancelled. Progress is kept; Settings → Logs → Import from F-Chat… continues the transfer.")
                } else {
                    args(&translate("LogMove", "Copied %1 of logs into %3's store, which takes %2."), &[&human_size(r.folder_size), &human_size(r.store_size), DISPLAY_NAME])
                });
                if switched && was_folder {
                    text.push(args(&translate("LogMove", "Logs are kept in %1's store from now on."), &[DISPLAY_NAME]));
                }
                if r.skipped > 0 {
                    text.push(args(&translate("LogMove", "%1 of damaged logs couldn't be read and were skipped."), &[&human_size(r.skipped)]));
                }
                if let Some(f) = failures(&r) {
                    error = true;
                    text.push(f);
                }
                if was_folder && !switched {
                    text.push(translate("LogMove", "Logs stay in F-Chat's folder."));
                }
                copied = switched.then_some(r.folder_size);
            }
            Err(e) => {
                error = true;
                text.push(args(&translate("LogMove", "The logs couldn't be copied: %1"), &[&e.to_string()]));
            }
        }
    }
    if !job.progress.cancel.load(Relaxed) {
        job.step("settings");
        let choice: ImportChoice = serde_json::from_value(plan["choice"].clone()).unwrap_or_default();
        let b = crate::client::bring_over_settings(&root, choice, true);
        let parts: Vec<String> = [
            (b.pins, translate_n("LogMove", "%n pinned or recent conversation(s)", "", b.pins as i32)),
            (b.ads, translate_n("LogMove", "%n ad(s)", "", b.ads as i32)),
            (b.status, translate_n("LogMove", "%n status(es) in the history", "", b.status as i32)),
            (b.eicons, translate_n("LogMove", "%n favorite eicon(s)", "", b.eicons as i32)),
            (b.hidden, translate_n("LogMove", "%n hidden user(s), for all characters", "", b.hidden as i32)),
        ]
        .into_iter()
        .filter(|p| p.0 > 0)
        .map(|p| p.1)
        .collect();
        if !parts.is_empty() {
            text.push(args(&translate("LogMove", "Settings brought over: %1."), &[&parts.join(", ")]));
        }
    }
    if let Some(b) = backed {
        text.push(args(&translate("LogMove", "Backup of the old logs: %1"), &[&b.to_string_lossy()]));
    }
    if let Some(size) = copied {
        text.push(args(&translate("LogMove", "The old logs are still in %1 and take %2. To reclaim that space, delete them yourself."), &[&root.to_string_lossy(), &human_size(size)]));
    }
    End(text.join("\n\n"), root.to_string_lossy().into_owned(), error)
}

fn export(plan: &Value, job: &Job, keep: bool) -> End {
    let target = dir(plan, "folder");
    let backed = match backup(plan, job, "fcq-log-store", |out, p| logmove::backup_store(&logdb::db_path(), out, p)) {
        Ok(b) => b,
        Err(end) => return end,
    };
    job.step("export");
    let (mut text, mut error) = (Vec::new(), false);
    match logmove::export(&logdb::db_path(), &target, &job.progress, keep || target == global().log_root()) {
        Ok(r) => {
            let what = args(&translate("LogMove", "%1 from %2"), &[&translate_n("LogMove", "%n line(s)", "", r.records as i32), &translate_n("LogMove", "%n conversation(s)", "", r.files as i32)]);
            let line = if r.cancelled { translate("LogMove", "Cancelled. Copies not deleted: %1 were transferred to %2.") } else { translate("LogMove", "Wrote %1 into %2.") };
            text.push(args(&line, &[&what, &target.to_string_lossy()]));
            if let Some(f) = failures(&r) {
                error = true;
                text.push(f);
            }
            if keep && r.switch_to_folder(&mut global(), &target) {
                save_global(&global());
                text.push(args(&translate("LogMove", "Logs are kept in %1 from now on, shared with the other F-Chat clients."), &[&target.to_string_lossy()]));
            } else if keep {
                text.push(args(&translate("LogMove", "Logs stay in %1's store."), &[DISPLAY_NAME]));
            }
        }
        Err(e) => {
            error = true;
            text.push(args(&translate("LogMove", "The logs couldn't be written: %1"), &[&e.to_string()]));
        }
    }
    if let Some(b) = backed {
        text.push(args(&translate("LogMove", "Backup of %1's store: %2"), &[DISPLAY_NAME, &b.to_string_lossy()]));
    }
    End(text.join("\n\n"), target.to_string_lossy().into_owned(), error)
}
