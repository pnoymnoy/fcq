use crate::client::{Locked, QueueGuarded};
use super::{guarded, qobject, qs, render_bbcode_profile};
use crate::qapp::translate;
use crate::services::rt;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use fcq_core::api::Account;
use fcq_core::bbcode::Block;
use fcq_core::profile::{self, Cache, Mapping};
use fcq_core::settings;
use serde_json::{Value, json};
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};

fn profiles() -> Cache {
    Cache { dir: settings::cache_dir().join("profiles") }
}

fn mapping_slot() -> &'static Mutex<Option<Arc<Mapping>>> {
    static M: OnceLock<Mutex<Option<Arc<Mapping>>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

pub(super) fn mapping() -> Option<Arc<Mapping>> {
    mapping_slot().locked().clone()
}

pub(crate) fn gender(name: &str) -> Option<String> {
    let m = mapping().or_else(|| {
        let (data, at) = Cache { dir: settings::cache_dir() }.get("mapping")?;
        let m = Arc::new(Mapping::from_json(&data));
        if settings::now_secs().saturating_sub(at) < profile::TTL {
            *mapping_slot().locked() = Some(m.clone());
        }
        Some(m)
    })?;
    profiles().get(name).and_then(|(data, _)| m.infotag_value(3, &data["infotags"]["3"])).map(|(_, value)| value)
}

pub(super) async fn ensure_mapping(acct: &Account) -> Result<Arc<Mapping>, String> {
    if let Some(m) = mapping() {
        return Ok(m);
    }
    let cache = Cache { dir: settings::cache_dir() };
    let cached = cache.get("mapping");
    let data = match cached {
        Some((data, at)) if settings::now_secs().saturating_sub(at) < profile::TTL => data,
        stale => match acct.mapping_list().await {
            Ok(data) => {
                if let Err(e) = cache.put("mapping", &data, settings::now_secs()) {
                    eprintln!("saving the mapping list: {e}");
                }
                data
            }
            Err(e) => stale.map(|(d, _)| d).ok_or_else(|| e.to_string())?,
        },
    };
    let m = Arc::new(Mapping::from_json(&data));
    *mapping_slot().locked() = Some(m.clone());
    Ok(m)
}

async fn load(acct: &Account, name: &str, refresh: bool) -> Result<(), String> {
    ensure_mapping(acct).await?;
    let cache = profiles();
    let me = acct.name.to_lowercase();
    let old = cache.get(name);
    if !refresh && old.as_ref().is_some_and(|(d, at)| fresh(*at) && d[BY_ACCOUNT].get(&me).is_some()) {
        return Ok(());
    }
    let mut data: Value = acct.call("character-data.php", &[("name", name)]).await.map_err(|e| e.to_string())?;
    let mine = profile::take_private(&mut data);
    data[BY_ACCOUNT] = old.map_or(Value::Null, |(mut d, _)| d[BY_ACCOUNT].take());
    data[BY_ACCOUNT][me] = mine;
    cache.put(name, &data, settings::now_secs()).map_err(|e| e.to_string())?;
    cache.trim(profile::CACHE_MAX);
    Ok(())
}

/// Preemptive fetches ahead leave this many of the hour's requests for profiles user opens.
const RESERVE: usize = 50;

fn fresh(fetched: u64) -> bool {
    settings::now_secs().saturating_sub(fetched) < profile::TTL
}

/// In a cached profile: per account, what it says about the viewer (memo, is_self).
const BY_ACCOUNT: &str = "fcq_by_account";

type Key = (String, String);

fn load_key(acct: &Account, name: &str) -> Key {
    (acct.name.to_lowercase(), name.to_lowercase())
}

type Waiter = (cxx_qt::CxxQtThread<qobject::ChatClient>, u64);

fn loading() -> &'static Mutex<std::collections::HashMap<Key, Vec<Waiter>>> {
    static L: OnceLock<Mutex<std::collections::HashMap<Key, Vec<Waiter>>>> = OnceLock::new();
    L.get_or_init(Default::default)
}

fn cached(acct: &Account, name: &str) -> Option<(Value, u64)> {
    let (mut data, at) = profiles().get(name)?;
    if let Some(Value::Object(mine)) = data.as_object_mut()?.remove(BY_ACCOUNT).map(|mut all| all[acct.name.to_lowercase()].take()) {
        for (k, v) in mine {
            data[k] = v;
        }
    }
    Some((data, at))
}

fn id_of(name: &str) -> Option<String> {
    profiles().get(name).map(|(d, _)| d).and_then(|d| d["id"].as_u64().map(|i| i.to_string()).or_else(|| d["id"].as_str().map(str::to_string)))
}

impl qobject::ChatClient {
    pub(super) fn api(&self) -> Option<Arc<Account>> {
        self.acct.clone()
    }

    pub(super) fn open_profile(&self, name: &QString, refresh: bool) {
        let (Some(acct), name) = (self.api(), name.to_string()) else { return };
        let key = load_key(&acct, &name);
        let first = {
            let mut map = loading().locked();
            let waiters = map.entry(key.clone()).or_default();
            waiters.push((self.qt_thread(), self.session));
            waiters.len() == 1
        };
        if !first {
            return;
        }
        rt().spawn(async move {
            let error = load(&acct, &name, refresh).await.err().unwrap_or_default();
            let waiters = loading().locked().remove(&key).unwrap_or_default();
            for (thread, id) in waiters {
                let (name, error) = (name.clone(), error.clone());
                let _ = thread.queue_guarded(move |obj| {
                    if obj.session == id {
                        obj.profile_loaded(qs(&name), qs(&error));
                    }
                });
            }
        });
    }

    pub(super) fn prefetch_profile(&self, name: &str) {
        let Some(acct) = self.api() else { return };
        if profiles().get(name).is_some_and(|(_, at)| fresh(at)) || acct.profile_calls_left().is_none_or(|left| left < RESERVE) {
            return;
        }
        self.open_profile(&qs(name), false);
    }

    pub(super) fn prefetch_name(&self, name: &QString) {
        self.prefetch_profile(&name.to_string());
    }

    pub(super) fn hover_name(mut self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        self.as_mut().rust_mut().hovered = name.clone();
        if name.is_empty() || self.state.as_ref().is_none_or(|s| s.settings.click_opens_message) {
            return;
        }
        let thread = self.qt_thread();
        rt().spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let _ = thread.queue_guarded(move |obj| {
                if obj.hovered == name {
                    obj.prefetch_profile(&name);
                }
            });
        });
    }

    pub(super) fn profile_url(&self, name: &QString) -> QString {
        qs(&profile::url(&name.to_string()))
    }

    pub(super) fn profile_view(&self, name: &QString, compare: &QString) -> QString {
        guarded("profile_view", QString::default(), || {
            let (name, compare) = (name.to_string(), compare.to_string());
            let (Some(acct), Some(m)) = (self.api(), mapping()) else { return QString::default() };
            let Some((data, fetched)) = cached(&acct, &name) else { return QString::default() };
            let own = (!compare.is_empty() && !compare.eq_ignore_ascii_case(&name)).then(|| cached(&acct, &compare)).flatten().map(|(d, _)| d);
            if !compare.is_empty() && own.is_none() && !compare.eq_ignore_ascii_case(&name) {
                self.open_profile(&qs(&compare), false);
            }
            let mut v = profile::view(&data, &m, own.as_ref());
            let state = self.state.as_ref();
            v["bookmarked"] = json!(state.is_some_and(|s| s.is_bookmarked(&name)));
            v["friend"] = json!(state.is_some_and(|s| s.is_friend(&name)));
            if state.is_some_and(|s| s.settings.standardize_fancy_profiles) {
                profile::standardize(&mut v);
            }
            v["fetched"] = json!(fetched);
            qs(&v.to_string())
        })
    }

    pub(super) fn profile_description(&self, name: &QString) -> QString {
        guarded("profile_description", QString::default(), || {
            let Some((data, _)) = self.api().and_then(|a| cached(&a, &name.to_string())) else { return QString::default() };
            let text = data["description"].as_str().unwrap_or_default();
            qs(&blocks_json(&render_bbcode_profile(self.state.as_ref(), &data, text)).to_string())
        })
    }

    pub(super) fn guestbook_bbcode(&self, text: &QString) -> QString {
        guarded("guestbook_bbcode", QString::default(), || {
            qs(&blocks_json(&render_bbcode_profile(self.state.as_ref(), &Value::Null, &text.to_string())).to_string())
        })
    }

    /// `request` comes back as `id` in the answer, so a caller can tell a late one from an older request.
    pub(super) fn profile_part(&self, name: &QString, part: &QString, page: i32, request: i32) {
        let (Some(acct), name, part) = (self.api(), name.to_string(), part.to_string()) else { return };
        let Some(id) = id_of(&name) else { return };
        let (thread, session) = (self.qt_thread(), self.session);
        rt().spawn(async move {
            let page = page.max(0).to_string();
            let result: Result<Value, String> = match part.as_str() {
                "guestbook" => acct.call::<Value>("character-guestbook.php", &[("id", &id), ("page", &page)]).await.map(|v| {
                    let posts: Vec<Value> = v["posts"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|p| {
                            json!({
                                "name": p["character"]["name"],
                                "time": p["postedAt"],
                                "private": p["private"] == true,
                                "message": p["message"].as_str().unwrap_or_default(),
                                "reply": p["reply"],
                            })
                        })
                        .collect();
                    json!({ "posts": posts, "next": v["nextPage"] == true })
                }),
                "friends" => acct.call::<Value>("character-friends.php", &[("id", &id)]).await,
                "friendlist" => acct.call::<Value>("character-friend-list.php", &[("id", &id)]).await,
                _ => return,
            }
            .map_err(|e| e.to_string());
            let mut json = result.unwrap_or_else(|e| json!({ "error": e }));
            if let Some(o) = json.as_object_mut() {
                o.insert("id".into(), json!(request));
            }
            let json = json.to_string();
            let _ = thread.queue_guarded(move |obj| {
                if obj.session == session {
                    obj.profile_part_loaded(qs(&name), qs(&part), qs(&json));
                }
            });
        });
    }

    pub(super) fn set_bookmark(&self, name: &QString, on: bool) {
        let (Some(acct), name) = (self.api(), name.to_string()) else { return };
        let (thread, id) = (self.qt_thread(), self.session);
        rt().spawn(async move {
            let endpoint = if on { "bookmark-add.php" } else { "bookmark-remove.php" };
            let result = acct.call::<Value>(endpoint, &[("name", &name)]).await;
            let _ = thread.queue_guarded(move |mut obj| match result {
                _ if obj.session != id => {}
                Ok(_) => {
                    obj.as_mut().with_state(|s| s.set_bookmarked(&name, on));
                    obj.bookmark_changed(qs(&name), on);
                }
                Err(e) => obj.profile_loaded(qs(&name), qs(&e.to_string())),
            });
        });
    }

    pub(super) fn cached_memo(&self, name: &QString) -> QString {
        let memo = self.api().and_then(|a| cached(&a, &name.to_string())?.0["memo"]["memo"].as_str().map(str::to_string));
        qs(&memo.unwrap_or_default())
    }

    pub(super) fn save_memo(&self, name: &QString, memo: &QString) {
        let (Some(acct), name, memo) = (self.api(), name.to_string(), memo.to_string()) else { return };
        let Some(id) = id_of(&name) else { return };
        let (thread, session) = (self.qt_thread(), self.session);
        rt().spawn(async move {
            let result = acct.call::<Value>("character-memo-save.php", &[("target", &id), ("note", &memo)]).await;
            if result.is_ok()
                && let Some((mut data, at)) = profiles().get(&name)
                && let Some(mine) = data[BY_ACCOUNT].get_mut(acct.name.to_lowercase())
            {
                mine["memo"] = json!({ "id": id, "memo": memo });
                let _ = profiles().put(&name, &data, at);
            }
            let _ = thread.queue_guarded(move |obj| match result {
                _ if obj.session != session => {}
                Ok(_) => obj.memo_saved(qs(&name), qs(&memo)),
                Err(e) => obj.profile_loaded(qs(&name), qs(&e.to_string())),
            });
        });
    }

    pub(super) fn friend_action(&self, name: &QString, action: &QString, a: &QString, b: &QString, request: i32) {
        let (Some(acct), name, action, a, b) = (self.api(), name.to_string(), action.to_string(), a.to_string(), b.to_string()) else { return };
        let Some(id) = id_of(&name) else { return };
        let (thread, session) = (self.qt_thread(), self.session);
        rt().spawn(async move {
            let result = match action.as_str() {
                "request" => match acct.character_id(&a) {
                    Some(own) => acct.call::<Value>("request-send2.php", &[("source_id", &own.to_string()), ("target_id", &id)]).await,
                    None => Ok(json!({ "error": translate("Profiles", "Unknown character.") })),
                },
                "accept" | "cancel" | "deny" => acct.call::<Value>(&format!("request-{action}.php"), &[("request_id", &a)]).await,
                "remove" => acct.call::<Value>("friend-remove.php", &[("source_id", &a), ("dest_id", &b)]).await,
                _ => return,
            };
            let mut list = match result {
                Ok(_) => acct.call::<Value>("character-friend-list.php", &[("id", &id)]).await.unwrap_or_else(|e| json!({ "error": e.to_string() })),
                Err(e) => json!({ "error": e.to_string() }),
            };
            list["id"] = json!(request);
            let _ = thread.queue_guarded(move |obj| {
                if obj.session == session {
                    obj.profile_part_loaded(qs(&name), qs("friendlist"), qs(&list.to_string()));
                }
            });
        });
    }

    /// 3.0's chat report: the last 500 lines go to F-List (`report-submit.php`), then the
    /// moderators are alerted with `SFC`.
    pub(super) fn report(self: Pin<&mut Self>, key: &QString, name: &QString, text: &QString, request: i32) {
        let (Some(acct), Some(state)) = (self.api(), self.state.as_ref()) else { return };
        let (key_s, name, text) = (key.to_string(), name.to_string(), text.to_string());
        let (log, tab, conv_name): (Vec<String>, String, String) = if key_s.is_empty() {
            (Vec::new(), "No conversation".into(), String::new())
        } else {
            let key = fcq_core::state::Key::parse(&key_s);
            let Some(conv) = state.conversation(&key) else { return };
            let msgs: Vec<&fcq_core::state::Message> = match &key {
                fcq_core::state::Key::Channel(id) => state.channel_index(id).map(|i| state.channels[i].both.iter().collect()).unwrap_or_default(),
                _ => conv.messages.iter().collect(),
            };
            let log = msgs[msgs.len().saturating_sub(500)..]
                .iter()
                .map(|m| {
                    let t = profile::local_datetime(m.time as i64);
                    match m.kind {
                        1 => format!("[{t}] *{}{}\r\n", m.sender, m.text),
                        0 => format!("[{t}] {}: {}\r\n", m.sender, m.text.trim()),
                        _ => format!("[{t}] {} {}\r\n", m.sender, m.text.trim()),
                    }
                })
                .collect();
            // For F-List's moderators: English, not translated.
            let tab = match &key {
                fcq_core::state::Key::Channel(id) => format!("{} ({})", conv.name, id),
                fcq_core::state::Key::Private(_) => format!("Conversation with {}", conv.name),
                fcq_core::state::Key::Console => "Console".to_string(),
            };
            (log, tab, conv.name.clone())
        };
        let me = state.me.clone();
        let report = if name.is_empty() { text.clone() } else { format!("Reporting user: [user]{name}[/user] | {text}") };
        let (thread, id) = (self.qt_thread(), self.session);
        rt().spawn(async move {
            let log = serde_json::to_string(&log).unwrap_or_default();
            let mut form = vec![("character", me.as_str()), ("reportText", text.as_str()), ("log", log.as_str()), ("channel", tab.as_str()), ("text", "true")];
            if !name.is_empty() {
                form.push(("reportUser", name.as_str()));
            }
            let result = acct.call::<Value>("report-submit.php", &form).await;
            let _ = thread.queue_guarded(move |mut obj| {
                let error = match result.map(|v| v["log_id"].clone()) {
                    Ok(_) if obj.session != id || obj.cmd.is_none() || !obj.state.as_ref().is_some_and(|s| s.connected) => translate("Profiles", "The connection changed before the report was sent. Please report again."),
                    Ok(log_id) if !log_id.is_null() => {
                        let sfc = json!({ "action": "report", "logid": log_id, "report": report, "tab": conv_name });
                        obj.send_cmd(super::Command::Send(fcq_core::proto::Client::Raw("SFC".into(), Some(sfc))));
                        String::new()
                    }
                    Ok(_) => translate("Profiles", "F-List didn't accept the report."),
                    Err(e) => e.to_string(),
                };
                obj.as_mut().reported(request, qs(&error));
            });
        });
    }
}

fn blocks_json(blocks: &[Block]) -> Value {
    blocks
        .iter()
        .map(|b| match b {
            Block::Text(r) => json!({ "html": r.html, "overlays": r.overlays, "longWord": r.long_word }),
            Block::Collapse { n, title, indent, align, body } => json!({ "collapse": n, "title": title, "indent": indent, "align": align, "body": blocks_json(body) }),
            Block::Image { src, align, indent, nsfw, hidden } => json!({ "image": src, "align": align, "indent": indent, "nsfw": nsfw, "hidden": hidden }),
        })
        .collect()
}
