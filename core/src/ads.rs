//! After Rising's `ad-manager.ts`.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub const START_VARIANCE_MS: u64 = 3 * 60_000;
pub const POST_VARIANCE_MS: u64 = 8 * 60_000;
pub const POST_DELAY_MS: u64 = 90_000;
pub const RENEW_MS: u64 = 3 * 60 * 60_000;
pub const SPACING_MS: u64 = 7_500;
pub const AFTER_OWN_POST_MS: u64 = 5_000;
pub const DURATIONS: [u64; 4] = [30, 60, 120, 180];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ad {
    pub content: String,
    pub tags: Vec<String>,
    pub disabled: bool,
}

pub fn clean(ads: Vec<Ad>) -> Vec<Ad> {
    ads.into_iter()
        .filter(|a| !a.content.trim().is_empty())
        .map(|a| {
            let tags: Vec<String> = a.tags.iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
            Ad { content: a.content.trim().to_string(), tags: if tags.is_empty() { vec!["default".into()] } else { tags }, disabled: a.disabled }
        })
        .collect()
}

pub fn matching(ads: &[Ad], tags: &[String]) -> Vec<String> {
    ads.iter().filter(|a| !a.disabled && a.tags.iter().any(|t| tags.contains(t))).map(|a| a.content.clone()).collect()
}

static CHANNEL_RULE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\s*ads:\s*([0-9.]+)\s*(m|mins?|minutes?|h|hrs?|hours?|s|secs?|seconds?)\.?\s*]").unwrap());

pub fn channel_delay_ms(description: &str, now_ms: u64, next_ad_ms: u64) -> u64 {
    let description = description.to_lowercase();
    let Some(c) = CHANNEL_RULE.captures(&description) else { return POST_DELAY_MS };
    let n: f64 = c[1].parse().unwrap_or(0.0);
    let unit = match &c[2][..1] {
        "h" => 3_600_000.0,
        "m" => 60_000.0,
        _ => 1_000.0,
    };
    ((n * unit) as u64).min(24 * 3_600_000).saturating_sub(now_ms.saturating_sub(next_ad_ms)).max(POST_DELAY_MS)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Campaign {
    pub ads: Vec<String>,
    pub index: usize,
    pub next_post_ms: u64,
    pub expires_ms: u64,
    pub started: bool,
}

impl Campaign {
    pub fn new(mut ads: Vec<String>, random: bool, minutes: u64, now_ms: u64, next_ad_ms: u64, rng: &mut fastrand::Rng) -> Campaign {
        if random {
            rng.shuffle(&mut ads);
        }
        let first = ((rng.f64() * START_VARIANCE_MS as f64) as u64).max(next_ad_ms.saturating_sub(now_ms) * 11 / 10);
        Campaign { ads, index: 0, next_post_ms: now_ms + first, expires_ms: now_ms + minutes * 60_000, started: false }
    }

    pub fn next_ad(&self) -> Option<&str> {
        self.ads.get(self.index % self.ads.len().max(1)).map(String::as_str)
    }

    pub fn posted(&mut self, now_ms: u64, next_ad_ms: u64, description: &str, rng: &mut fastrand::Rng) {
        let wait = next_ad_ms.saturating_sub(now_ms) + channel_delay_ms(description, now_ms, next_ad_ms) + (rng.f64() * POST_VARIANCE_MS as f64) as u64;
        self.index += 1;
        self.started = true;
        self.next_post_ms = (now_ms + wait).max(next_ad_ms);
    }

    pub fn skip(&mut self) {
        self.index += 1;
    }

    pub fn renew(&mut self, now_ms: u64) {
        self.expires_ms = now_ms + RENEW_MS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ad(content: &str, tags: &[&str], disabled: bool) -> Ad {
        Ad { content: content.into(), tags: tags.iter().map(|t| t.to_string()).collect(), disabled }
    }

    #[test]
    fn library_cleaning_and_matching() {
        let ads = clean(vec![ad("  one ", &[" lfg ", ""], false), ad("   ", &["x"], false), ad("two", &[], false), ad("off", &["lfg"], true)]);
        assert_eq!(ads, vec![ad("one", &["lfg"], false), ad("two", &["default"], false), ad("off", &["lfg"], true)]);
        assert_eq!(matching(&ads, &["lfg".into()]), ["one"]);
        assert_eq!(matching(&ads, &["lfg".into(), "default".into()]), ["one", "two"]);
    }

    #[test]
    fn timing_follows_rising() {
        assert_eq!(channel_delay_ms("no rule here", 0, 0), POST_DELAY_MS);
        assert_eq!(channel_delay_ms("Please [ADS: 20 minutes] thanks", 0, 0), 20 * 60_000);
        assert_eq!(channel_delay_ms("[ads: 1h]", 0, 0), 3_600_000);
        assert_eq!(channel_delay_ms("[ads: 20 min]", 600_000, 0), 10 * 60_000);
        assert_eq!(channel_delay_ms("[ads: 30s]", 0, 0), POST_DELAY_MS);
        let mut c = Campaign::new(vec!["a".into()], false, 60, 1_000, 0, &mut fastrand::Rng::with_seed(1));
        c.posted(1_000, 0, "[ads: 99999999999999999999 hours]", &mut fastrand::Rng::with_seed(1));
        assert!(c.next_post_ms > c.expires_ms, "an absurd rule means no more posts, not an overflow");

        let mut rng = fastrand::Rng::with_seed(7);
        let now = 1_000_000;
        let c = Campaign::new(vec!["a".into(), "b".into()], false, 60, now, 0, &mut rng);
        assert!(c.next_post_ms >= now && c.next_post_ms <= now + START_VARIANCE_MS);
        assert_eq!(c.expires_ms, now + 3_600_000);
        let c = Campaign::new(vec!["a".into()], false, 30, now, now + 600_000, &mut rng);
        assert!(c.next_post_ms >= now + 660_000);

        let mut c = Campaign::new(vec!["a".into(), "b".into()], false, 60, now, 0, &mut rng);
        assert_eq!(c.next_ad(), Some("a"));
        c.posted(now, now + 600_000, "", &mut rng);
        assert!(c.started && c.next_ad() == Some("b"));
        assert!(c.next_post_ms >= now + 690_000 && c.next_post_ms <= now + 690_000 + POST_VARIANCE_MS);
        c.skip();
        assert_eq!(c.next_ad(), Some("a"), "the order wraps around");
        c.renew(now + 5);
        assert_eq!(c.expires_ms, now + 5 + RENEW_MS);

        let ads: Vec<String> = ('a'..='t').map(String::from).collect();
        let mut shuffled = Campaign::new(ads.clone(), true, 60, now, 0, &mut rng).ads;
        assert_ne!(shuffled, ads);
        shuffled.sort();
        assert_eq!(shuffled, ads);
    }
}
