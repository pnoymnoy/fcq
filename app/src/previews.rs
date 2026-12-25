use crate::client::{Locked, QueueGuarded};
use super::{qobject, qs};
use crate::services::rt;
use cxx_qt::Threading;
use cxx_qt_lib::QString;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const ERROR_TTL: Duration = Duration::from_secs(300);
const FOUND_TTL: Duration = Duration::from_secs(3600);

fn found() -> &'static Mutex<HashMap<String, (Instant, Value)>> {
    static F: OnceLock<Mutex<HashMap<String, (Instant, Value)>>> = OnceLock::new();
    F.get_or_init(Default::default)
}

fn http() -> reqwest::Client {
    static H: OnceLock<reqwest::Client> = OnceLock::new();
    H.get_or_init(fcq_core::preview::client).clone()
}

/// Qt Multimedia can't send headers itself.
async fn proxy() -> Option<&'static fcq_core::proxy::Proxy> {
    static P: tokio::sync::OnceCell<Option<fcq_core::proxy::Proxy>> = tokio::sync::OnceCell::const_new();
    P.get_or_init(|| async { fcq_core::proxy::Proxy::start(http()).await.map_err(|e| eprintln!("preview proxy: {e}")).ok() }).await.as_ref()
}

fn remember(url: &str, v: &Value, at: Instant) {
    let mut f = found().locked();
    if f.len() >= 500 {
        f.retain(|_, (at, _)| at.elapsed() < FOUND_TTL);
        if f.len() >= 500 {
            f.clear();
        }
    }
    f.insert(url.to_string(), (at, v.clone()));
}

/// `request` comes back as `id`, so a late answer can be told from the current one.
fn with_id(mut v: Value, request: i32) -> String {
    v["id"] = json!(request);
    v.to_string()
}

impl qobject::ChatClient {
    /// Qt's errors rarely say why, so log what the media's host answers.
    #[cfg(feature = "dev")]
    pub(super) fn preview_playback_failed(&self, link: &QString, media: &QString, error: &QString) {
        let (link, media, error) = (link.to_string(), media.to_string(), error.to_string());
        let found = found().locked().get(&link).and_then(|(_, v)| serde_json::from_value::<fcq_core::preview::Media>(v.clone()).ok());
        rt().spawn(async move {
            let host = match found {
                Some(m) => format!("\n    host: {}", fcq_core::preview::check(&http(), &m).await),
                None => String::new(),
            };
            crate::services::preview_log(&format!("preview: couldn't show {link}\n    media: {media}\n    tried: {error}{host}"));
        });
    }

    pub(super) fn can_preview(&self, url: &QString) -> bool {
        let url = url.to_string();
        fcq_core::preview::previewable(&url)
    }

    pub(super) fn preview_resolve(&self, url: &QString, fresh: bool, request: i32) {
        let url = url.to_string();
        let thread = self.qt_thread();
        let cached = found().locked().get(&url).filter(|(at, v)| at.elapsed() < if v["error"].is_string() { ERROR_TTL } else { FOUND_TTL }).map(|(at, v)| (*at, v.clone()));
        if !fresh && let Some((at, mut v)) = cached {
            rt().spawn(async move {
                if let Ok(media) = serde_json::from_value::<fcq_core::preview::Media>(v.clone()) {
                    let play = proxy().await.map_or_else(String::new, |p| p.register(&media));
                    if !play.is_empty() {
                        crate::qapp::ffi::allow_preview(&play);
                    }
                    v["play"] = json!(play);
                    remember(&url, &v, at);
                }
                let _ = thread.queue_guarded(move |obj| obj.preview_resolved(qs(&url), qs(&with_id(v, request))));
            });
            return;
        }
        let task = rt().spawn(async move {
            static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
            let _slot = SLOTS.acquire().await;
            let mut trace = fcq_core::preview::Trace::default();
            let result = tokio::time::timeout(std::time::Duration::from_secs(45), fcq_core::preview::resolve(&http(), &url, &mut trace))
                .await
                .unwrap_or_else(|_| Err("no answer within 45 s".into()));
            #[cfg(feature = "dev")]
            let steps = trace.0.join("\n    ");
            let v = match result {
                Ok(media) => {
                    // Either can be the fallback for the other. QML may load exactly that address.
                    let play = proxy().await.map_or_else(String::new, |p| p.register(&media));
                    if !play.is_empty() {
                        crate::qapp::ffi::allow_preview(&play);
                    }
                    #[cfg(feature = "dev")]
                    if fcq_core::preview::verbose() {
                        crate::services::preview_log(&format!("preview found {} for {url}\n    {steps}", media.url));
                    }
                    let mut v = serde_json::to_value(media).unwrap_or_default();
                    v["play"] = json!(play);
                    v["landed"] = json!(trace.1);
                    v
                }
                Err(e) => {
                    #[cfg(feature = "dev")]
                    crate::services::preview_log(&format!("preview: nothing found for {url}\n    {steps}"));
                    json!({ "error": e })
                }
            };
            remember(&url, &v, Instant::now());
            let _ = thread.queue_guarded(move |obj| obj.preview_resolved(qs(&url), qs(&with_id(v, request))));
        });
        static LATEST: Mutex<Option<tokio::task::AbortHandle>> = Mutex::new(None);
        if let Some(old) = LATEST.locked().replace(task.abort_handle()) {
            old.abort();
        }
    }
}
