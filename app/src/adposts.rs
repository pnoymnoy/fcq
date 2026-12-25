//! A one-second tick per session drives the state.

use super::{now_ms, qobject, qs};
use core::pin::Pin;
use cxx_qt_lib::QString;
use fcq_core::ads::{self, Ad};
use fcq_core::state::{Effect, Key};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

/// For the 7.5 s spacing across tabs (all tabs run on the Qt thread).
static LAST_AUTO_AD: AtomicU64 = AtomicU64::new(0);

impl qobject::ChatClient {
    pub(super) fn ads(&self) -> QString {
        let ads = self.state.as_ref().map_or(&[][..], |s| &s.data.ads[..]);
        qs(&serde_json::to_string(ads).unwrap_or_default())
    }

    pub(super) fn set_ads(self: Pin<&mut Self>, json: &QString) {
        let Ok(list) = serde_json::from_str::<Vec<Ad>>(&json.to_string()) else { return };
        self.with_state(|s| {
            s.data.ads = ads::clean(list);
            vec![Effect::Save]
        });
    }

    pub(super) fn ad_max(&self) -> i32 {
        self.state.as_ref().and_then(|s| s.max_length(&Key::Channel(String::new()), true)).unwrap_or(50_000) as i32
    }

    pub(super) fn ad_channels(&self) -> QString {
        let Some(state) = self.state.as_ref() else { return qs("[]") };
        let rows: Vec<Value> = state.channels.iter().filter(|c| c.joined && c.mode != "chat").map(|c| json!({ "id": c.id, "name": c.conv.name })).collect();
        qs(&Value::from(rows).to_string())
    }

    pub(super) fn ad_campaigns(&self) -> QString {
        let Some(state) = self.state.as_ref() else { return qs("[]") };
        let rows: Vec<Value> = state
            .channels
            .iter()
            .filter_map(|ch| {
                let c = ch.campaign.as_ref()?;
                let coming: String = c.next_ad().unwrap_or_default().chars().take(100).collect();
                Some(json!({ "id": ch.id, "key": format!("#{}", ch.id), "name": ch.conv.name, "next": c.next_post_ms, "expires": c.expires_ms, "started": c.started, "coming": coming }))
            })
            .collect();
        qs(&Value::from(rows).to_string())
    }

    pub(super) fn start_ads(self: Pin<&mut Self>, json: &QString) {
        let Ok(v) = serde_json::from_str::<Value>(&json.to_string()) else { return };
        let strings = |k: &str| v[k].as_array().map_or_else(Vec::new, |a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>());
        let (tags, channels) = (strings("tags"), strings("channels"));
        let random = v["random"].as_bool().unwrap_or(true);
        let minutes = v["minutes"].as_u64().filter(|m| ads::DURATIONS.contains(m)).unwrap_or(180);
        self.with_state(|s| {
            let matching = ads::matching(&s.data.ads, &tags);
            s.start_campaigns(&channels, &matching, random, minutes, now_ms(), &mut fastrand::Rng::new())
        });
    }

    pub(super) fn campaign_action(self: Pin<&mut Self>, key: &QString, action: &QString) {
        let Key::Channel(id) = fcq_core::state::Key::parse(&key.to_string()) else { return };
        let action = action.to_string();
        self.with_state(|s| s.campaign_action(&id, &action, now_ms()));
    }

    pub(super) fn ad_tick(self: Pin<&mut Self>) {
        if !self.state.as_ref().is_some_and(|s| s.campaigns_running()) {
            return;
        }
        let mut last = LAST_AUTO_AD.load(Ordering::Relaxed);
        self.with_state(|s| s.ad_tick(now_ms(), &mut last, &mut fastrand::Rng::new()));
        LAST_AUTO_AD.store(last, Ordering::Relaxed);
    }
}
