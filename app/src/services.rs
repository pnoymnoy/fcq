
use crate::client::Locked;
use fcq_core::eicons::Store;
use fcq_core::logdb::{Backend, LogDb, db_path};
use fcq_core::logs::{LogStore, Logs, Record};
use fcq_core::state::Sound;
use std::sync::{Mutex, OnceLock, mpsc};

pub fn rt() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

/// Logs get their own job queue
pub fn log_job(job: impl FnOnce() + Send + 'static) {
    static JOBS: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    JOBS.get_or_init(|| tokio::runtime::Builder::new_current_thread().max_blocking_threads(4).build().expect("tokio runtime")).spawn_blocking(job);
}

pub struct LogWrite {
    pub backend: Backend,
    pub character: String,
    pub key: String,
    pub name: String,
    pub record: Record,
}

/// One writer thread keeps file writes in order without blocking the UI.
struct Writer {
    tx: Option<mpsc::Sender<Box<dyn FnOnce() + Send>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn writer() -> &'static Mutex<Writer> {
    static W: OnceLock<Mutex<Writer>> = OnceLock::new();
    W.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
        let thread = std::thread::spawn(move || rx.into_iter().for_each(|job| drop(std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)))));
        Mutex::new(Writer { tx: Some(tx), thread: Some(thread) })
    })
}

thread_local! {
    static STORE: std::cell::RefCell<Option<LogDb>> = const { std::cell::RefCell::new(None) };
}

pub static STORE_PROBLEM: OnceLock<String> = OnceLock::new();

pub fn log_backend() -> Backend {
    let g = crate::client::global();
    if g.wants_folder() || STORE_PROBLEM.get().is_some() { Backend::Folder(g.log_root()) } else { Backend::Store }
}

pub fn logs_missing(place: &std::path::Path) -> String {
    crate::qapp::args(&crate::qapp::translate("Client", "Couldn't find the logs at %1, so new ones start there."), &[&place.display().to_string()])
}

pub fn log(w: LogWrite) {
    write_later(move || {
        let result = match &w.backend {
            Backend::Folder(root) => LogStore::new(root).append(&w.character, &w.key, &w.name, &w.record),
            Backend::Store => STORE.with_borrow_mut(|db| {
                // SQLite goes on writing into a deleted file without an error.
                #[cfg(unix)]
                if db.take_if(|db| db.moved()).is_some() {
                    crate::client::report(&Default::default(), Err(logs_missing(&db_path())));
                }
                if db.is_none() {
                    *db = Some(LogDb::open(&db_path())?);
                }
                db.as_ref().unwrap().append(&w.character, &w.key, &w.name, &w.record)
            }),
        };
        static FAILING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        crate::client::report(&FAILING, result.map_err(|e| crate::qapp::args(&crate::qapp::translate("Client", "Couldn't write the logs of %1 (%2). Messages aren't saved until this works."), &[&w.key, &e.to_string()])));
    });
}

pub fn write_later(job: impl FnOnce() + Send + 'static) {
    if let Some(tx) = &writer().locked().tx {
        let _ = tx.send(Box::new(job));
    }
}

/// For a file about to be read back (a character logging in again, its last save maybe still
/// queued).
pub fn flush() {
    let (tx, rx) = mpsc::channel();
    write_later(move || { let _ = tx.send(()); });
    let _ = rx.recv();
}

static RESTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn request_restart() {
    RESTART.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn restart_requested() -> bool {
    RESTART.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn shutdown() {
    let mut w = writer().locked();
    drop(w.tx.take());
    if let Some(t) = w.thread.take() {
        let _ = t.join();
    }
}

pub fn sound_file(sound: Sound) -> Option<String> {
    let name = match sound {
        Sound::Attention => "attention",
        Sound::Login => "login",
        Sound::Logout => "logout",
        Sound::ModAlert => "modalert",
        Sound::NewNote(_) => "newnote",
        Sound::Silence => return None,
    };
    Some(format!("qrc:/qt/qml/fcq/sounds/{name}.oga"))
}

pub struct Eicons {
    pub store: Store,
    pub updating: bool,
    pub error: String,
}

pub fn eicons() -> std::sync::MutexGuard<'static, Eicons> {
    static E: OnceLock<Mutex<Eicons>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(Eicons { store: Store::load(&eicon_file()), updating: false, error: String::new() })).locked()
}

fn eicon_file() -> std::path::PathBuf {
    fcq_core::settings::cache_dir().join("eicons.json")
}

pub fn refresh_eicons(max_age: u64, done: impl FnOnce() + Send + 'static) -> bool {
    let now = fcq_core::settings::now_secs();
    let current = {
        let mut e = eicons();
        if e.updating || (!e.store.names.is_empty() && now.saturating_sub(e.store.checked) < max_age) {
            return false;
        }
        e.updating = true;
        Store { names: e.store.names.clone(), as_of: e.store.as_of, checked: e.store.checked }
    };
    rt().spawn(async move {
        let result = current.refreshed(&fcq_core::net::client(), now).await;
        {
            let mut e = eicons();
            e.updating = false;
            match result {
                Ok(store) => {
                    if let Err(err) = store.save(&eicon_file()) {
                        eprintln!("saving eicon list: {err}");
                    }
                    e.store = store;
                    e.error.clear();
                }
                Err(err) => e.error = err,
            }
        }
        done();
    });
    true
}

#[cfg(feature = "dev")]
pub fn preview_log(entry: &str) {
    static SEEN: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    if !SEEN.get_or_init(Default::default).locked().insert(entry.to_string()) {
        return;
    }
    eprintln!("{entry}");
    let dir = fcq_core::settings::cache_dir();
    if fcq_core::settings::ensure_private_dir(&dir).is_err() {
        return;
    }
    let path = dir.join("previews.log");
    if let Ok(meta) = std::fs::metadata(&path)
        && meta.len() > 512 * 1024
        && let Ok(old) = std::fs::read(&path)
    {
        let keep = &old[old.len() / 2..];
        let from = keep.iter().position(|&b| b == b'\n').map_or(0, |i| i + 1);
        let _ = std::fs::write(&path, &keep[from..]);
    }
    let mut open = std::fs::OpenOptions::new();
    open.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    if let Ok(mut f) = open.open(&path) {
        use std::io::Write;
        let now = fcq_core::settings::now_secs();
        let _ = writeln!(f, "[{}] {entry}", fcq_core::profile::local_datetime(now as i64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn stuck_log_jobs_leave_name_lookups_alone() {
        let stuck = Arc::new(Mutex::new(()));
        let hold = stuck.lock().unwrap();
        for _ in 0..8 {
            let stuck = stuck.clone();
            log_job(move || drop(stuck.lock()));
        }
        let lookup = rt().block_on(async { tokio::time::timeout(std::time::Duration::from_secs(5), rt().spawn_blocking(|| ())).await });
        drop(hold);
        assert!(lookup.is_ok());
    }
}
