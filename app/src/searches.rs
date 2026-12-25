use crate::client::QueueGuarded;
use super::{name_color, qobject, qs, render};
use crate::services::rt;
use core::pin::Pin;
use cxx_qt::Threading;
use cxx_qt_lib::QString;
use fcq_core::search::{self, Query};
use fcq_core::session::Command;
use fcq_core::state::Effect;
use serde_json::{Value, json};

impl qobject::ChatClient {
    pub(super) fn load_search(&self) {
        let Some(acct) = self.api() else { return };
        let thread = self.qt_thread();
        rt().spawn(async move {
            let json = match super::profiles::ensure_mapping(&acct).await {
                Ok(m) => search::options(&m).to_string(),
                Err(e) => json!({ "error": e }).to_string(),
            };
            let _ = thread.queue_guarded(move |obj| obj.search_ready(qs(&json)));
        });
    }

    pub(super) fn search(self: Pin<&mut Self>, query: &QString) {
        let Ok(query) = serde_json::from_str::<Query>(&query.to_string()) else { return };
        if !self.state.as_ref().is_some_and(|s| s.connected) {
            return self.search_failed(qs(&crate::qapp::translate("Client", "Not connected.")));
        }
        self.send_cmd(Command::Send(query.command()));
        self.with_state(|s| {
            search::remember(&mut s.data.search_history, query);
            vec![Effect::Save]
        });
    }

    pub(super) fn search_history(&self) -> QString {
        let Some(state) = self.state.as_ref() else { return QString::default() };
        let mapping = super::profiles::mapping().unwrap_or_default();
        let rows: Vec<Value> = state.data.search_history.iter().map(|q| json!({ "query": q, "label": q.describe(&mapping) })).collect();
        qs(&Value::from(rows).to_string())
    }

    pub(super) fn export_directory(&self) -> QString {
        let Some(state) = self.state.as_ref().filter(|s| s.connected) else { return qs("{}") };
        let characters: serde_json::Map<String, Value> = state
            .characters
            .values()
            .map(|c| {
                (c.name.to_lowercase(), json!({ "name": c.name, "gender": c.gender, "chat_op": state.is_chat_op(&c.name), "crown": c.status == "crown" }))
            })
            .collect();
        let channels: serde_json::Map<String, Value> = state
            .official
            .iter()
            .chain(&state.rooms)
            .map(|l| {
                let joined = state.channel_index(&l.id.to_lowercase()).is_some_and(|i| state.channels[i].joined);
                (l.id.to_lowercase(), json!({ "name": l.name, "members": l.members, "joined": joined }))
            })
            .collect();
        let ranks: serde_json::Map<String, Value> = state
            .channels
            .iter()
            .map(|ch| {
                let mut r = serde_json::Map::new();
                for op in &ch.ops {
                    r.insert(op.to_lowercase(), json!(if ch.id.starts_with("adh-") { "shield-halved" } else { "star" }));
                }
                if !ch.owner.is_empty() {
                    r.insert(ch.owner.to_lowercase(), json!("key"));
                }
                (fcq_core::logs::channel_key(&ch.id), Value::Object(r))
            })
            .collect();
        let ids: std::collections::BTreeSet<&String> = state.shared.channels.keys().chain(state.data.channel_overrides.keys()).chain(state.channels.iter().map(|c| &c.id)).collect();
        let highlight = |id: &str| {
            let (words, watched) = state.highlights(&fcq_core::state::Key::Channel(id.to_string()));
            json!({ "words": words, "watched": watched })
        };
        let highlights: serde_json::Map<String, Value> = ids.into_iter().map(|id| (fcq_core::logs::channel_key(id), highlight(id))).collect();
        qs(&json!({
            "characters": characters,
            "channels": channels,
            "png_eicons": !state.settings.animated_eicons,
            "chat_ops": state.chat_ops.iter().collect::<Vec<_>>(),
            "ranks": ranks,
            "highlights": highlights,
            "default_highlight": highlight(""),
            "disabled_tags": state.settings.disallowed_tags,
            "fancy": state.settings.standardize_fancy_chat,
        })
        .to_string())
    }

    pub(super) fn search_rows(&self, names: Vec<String>) -> String {
        let Some(state) = self.state.as_ref() else { return "[]".into() };
        let mut found: Vec<(String, String)> = names
            .into_iter()
            .filter(|n| !state.is_hidden(n) && !state.is_ignored(n))
            .map(|n| {
                let status = state.character(&n).map_or_else(|| "online".to_string(), |c| c.status.clone());
                (n, status)
            })
            .collect();
        search::sort_results(&mut found);
        let rows: Vec<Value> = found
            .iter()
            .map(|(name, status)| {
                let c = state.character(name);
                let message = c.filter(|_| status == "looking").map_or("", |c| c.status_msg.as_str());
                let r = render(state, message, &[], false);
                json!({
                    "name": name,
                    "nameColor": name_color(state, name, true).unwrap_or_default(),
                    "status": status,
                    "html": r.html,
                    "overlays": r.overlays,
                    "raw": message,
                })
            })
            .collect();
        Value::from(rows).to_string()
    }
}
