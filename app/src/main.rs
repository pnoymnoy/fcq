// Windows: no console window in release builds (debug keeps it for output).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod client;
mod logmove;
mod logview;
mod qapp;
mod rows;
mod services;
#[cfg(feature = "dev")]
mod stats;

use cxx_qt::casting::Upcast;
use cxx_qt_lib::{QQmlApplicationEngine, QQmlEngine, QUrl};
use fcq_core::{branding, settings};

/// glibc keeps freed memory: its mmap threshold climbs after big frees, and it makes up to 8 arenas
/// per core.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn tune_malloc() {
    unsafe extern "C" {
        fn mallopt(param: i32, value: i32) -> i32;
        fn malloc_trim(pad: usize) -> i32;
    }
    const M_MMAP_THRESHOLD: i32 = -3;
    const M_ARENA_MAX: i32 = -8;
    // SAFETY: plain glibc calls, before any other thread starts (main sets the environment first).
    unsafe {
        mallopt(M_MMAP_THRESHOLD, 128 * 1024);
        mallopt(M_ARENA_MAX, 4);
    }
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(300));
            // SAFETY: a plain glibc call. It locks each allocator arena briefly while it works.
            unsafe { malloc_trim(0) };
        }
    });
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn tune_malloc() {}

fn main() {
    // Environment first, while this is the only thread: setting a variable while another reads one
    // (Qt's, the trim thread's) is UB.
    // Our proxy (http) and qrc sounds, which Qt copies to a temp file (file): FFmpeg may open
    // nothing else (data:, concat:, pipe:...).
    if std::env::var_os("QT_FFMPEG_PROTOCOL_WHITELIST").is_none() {
        // SAFETY: no other threads exist yet.
        unsafe { std::env::set_var("QT_FFMPEG_PROTOCOL_WHITELIST", "file,http,tcp") };
    }
    let proxy = client::global().settings.proxy_mode.clone();
    let address = client::global().settings.proxy_address.clone();
    fcq_core::net::init(&proxy, &address);
    tune_malloc();
    let mut app = qapp::ffi::new_application(&std::env::args().collect(), branding::ID, branding::APP_ID, branding::DISPLAY_NAME, env!("CARGO_PKG_VERSION"));
    if let Some(app) = app.as_mut() {
        match qapp::ffi::single_instance(app, &settings::config_dir().to_string_lossy()) {
            0 => return,
            2 => client::single_instance_failed(),
            _ => {}
        }
    }
    #[cfg(feature = "dev")]
    stats::start();
    logmove::prepare();
    let global = client::startup_global();
    fcq_core::preview::use_program(&global.settings.gallery_dl_program);
    client::apply_look(&global.settings);
    let m = fcq_core::net::manual().unwrap_or_default();
    qapp::ffi::set_proxy(&global.settings.proxy_mode, &m.host, m.port, &m.user, &m.password);
    let mut engine = QQmlApplicationEngine::new();
    if let Some(mut engine) = engine.as_mut() {
        let dir = settings::cache_dir();
        let images = match settings::ensure_private_dir(&dir) {
            Ok(()) => dir.join("images").to_string_lossy().into_owned(),
            Err(e) => {
                eprintln!("cache directory: {e}; images aren't cached on disk");
                String::new()
            }
        };
        let base: std::pin::Pin<&mut QQmlEngine> = engine.as_mut().upcast_pin();
        qapp::ffi::install_network_cache(base, &images, global.settings.image_cache_mb as i64 * 1024 * 1024);
        engine.load(&QUrl::from("qrc:/qt/qml/fcq/qml/Main.qml"));
    }
    #[cfg(feature = "dev")]
    stats::count_frames();
    if let Some(app) = app.as_mut() {
        qapp::ffi::exec(app);
    }
    // UI first (open conversations save drafts), then finish queued logs.
    drop(engine);
    services::shutdown();
    if services::restart_requested() {
        drop(app);
        restart();
    }
}

fn restart() {
    let Some(program) = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).or_else(|| std::env::current_exe().ok()) else { return };
    let mut command = std::process::Command::new(program);
    command.args(std::env::args_os().skip(1));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        eprintln!("restart: {}", command.exec());
    }
    #[cfg(not(unix))]
    if let Err(e) = command.spawn() {
        eprintln!("restart: {e}");
    }
}
