
#![allow(clippy::type_complexity)]

/// Test-harness env overrides, `dev` builds only. A macro so release builds don't carry the
/// variable names.
#[cfg(feature = "dev")]
macro_rules! dev_env {
    ($name:literal) => {
        std::env::var($name).ok()
    };
}

#[cfg(not(feature = "dev"))]
macro_rules! dev_env {
    ($name:literal) => {
        None::<String>
    };
}

pub mod ads;
pub mod api;
pub mod bbcode;
pub mod branding;
pub mod egress;
pub mod eicons;
pub mod fancy;
pub mod export;
pub mod logdb;
pub mod logmove;
pub mod logs;
pub mod logsearch;
pub mod matching;
pub mod net;
pub mod preview;
pub mod profile;
pub mod search;
pub mod proxy;
pub mod proto;
pub mod session;
pub mod settings;
pub mod slash;
pub mod state;
pub mod update;

/// `handle` runs on this thread; false from it stops the workers and sets their `stop`.
pub fn pool<'a, J: Sync, S, M: Send>(
    jobs: &'a [J],
    threads: usize,
    init: impl Fn() -> S + Sync,
    work: impl Fn(&mut S, &'a J, &std::sync::mpsc::SyncSender<M>, &std::sync::atomic::AtomicBool) + Sync,
    mut handle: impl FnMut(M) -> bool,
) {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
    let (tx, rx) = std::sync::mpsc::sync_channel(16);
    let (next, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
    std::thread::scope(|s| {
        for _ in 0..threads.min(jobs.len()) {
            let (tx, init, work, next, stop) = (tx.clone(), &init, &work, &next, &stop);
            s.spawn(move || {
                let mut state = init();
                while let Some(job) = jobs.get(next.fetch_add(1, Relaxed)).filter(|_| !stop.load(Relaxed)) {
                    work(&mut state, job, &tx, stop);
                }
            });
        }
        drop(tx);
        for m in rx {
            if !handle(m) {
                stop.store(true, Relaxed);
                break;
            }
        }
    });
}

#[cfg(test)]
mod testutil;

