//! The eicon list from xariah.net (full list once, then deltas) and our search over it.

use serde::{Deserialize, Serialize};
use std::path::Path;

const FULL: &str = "https://xariah.net/eicons/Home/EiconsDataBase/base.doc";
const DELTA: &str = "https://xariah.net/eicons/Home/EiconsDataDeltaSince/";
pub const INITIAL: usize = 64;
pub const MAX_RESULTS: usize = 1000;

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Store {
    pub names: Vec<String>,
    pub as_of: u64,
    #[serde(default)]
    pub checked: u64,
}

fn as_of(text: &str) -> Option<u64> {
    text.lines().find_map(|l| l.strip_prefix("# As Of: ")).and_then(|t| t.trim().parse().ok())
}

impl Store {
    pub fn parse_full(text: &str) -> Option<Store> {
        let names: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split('\t').next())
            .map(str::to_lowercase)
            .collect();
        Some(Store { as_of: as_of(text)?, names, checked: 0 }).filter(|s| !s.names.is_empty())
    }

    pub fn apply_delta(&mut self, text: &str) -> bool {
        let Some(t) = as_of(text) else { return false };
        let mut ops = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            match line.split_once('\t') {
                Some((op @ ("+" | "-"), name)) if !name.trim().is_empty() => ops.push((op == "+", name.trim().to_lowercase())),
                _ => return false,
            }
        }
        let mut set: std::collections::HashSet<String> = self.names.drain(..).collect();
        for (add, name) in ops {
            if add { set.insert(name) } else { set.remove(&name) };
        }
        self.names = set.into_iter().collect();
        self.names.sort_unstable();
        self.as_of = t;
        true
    }

    pub fn search(&self, query: &str) -> Vec<String> {
        let q = query.to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        let Some(first) = words.first().copied() else { return self.random(INITIAL) };
        let rank = |n: &str| -> Option<u8> {
            if !words.iter().all(|w| n.contains(w)) {
                return None;
            }
            Some(if n == first {
                0
            } else if n.starts_with(first) {
                1
            } else if n.match_indices(first).any(|(i, _)| n[..i].ends_with(|c: char| c == '_' || c == '-' || c.is_ascii_digit())) {
                2
            } else {
                3
            })
        };
        let mut found: Vec<(u8, &String)> = self.names.iter().filter_map(|n| Some((rank(n)?, n))).collect();
        found.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.len().cmp(&b.1.len())).then_with(|| a.1.cmp(b.1)));
        found.into_iter().take(MAX_RESULTS).map(|(_, n)| n.clone()).collect()
    }

    pub fn random(&self, n: usize) -> Vec<String> {
        if self.names.is_empty() {
            return Vec::new();
        }
        let mut picked = std::collections::HashSet::new();
        while picked.len() < n.min(self.names.len()) {
            picked.insert(fastrand::usize(..self.names.len()));
        }
        picked.into_iter().map(|i| self.names[i].clone()).collect()
    }

    pub fn load(path: &Path) -> Store {
        crate::settings::load(path)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::settings::save(path, self)
    }

    /// Delta since `as_of`, or the full list when empty. `dev`: `FCQ_EICONS` replaces the base URL.
    pub async fn refreshed(&self, http: &reqwest::Client, now: u64) -> Result<Store, String> {
        let dev = dev_env!("FCQ_EICONS");
        let get = |url: String| async move {
            let r = http.get(&url).send().await.map_err(|e| e.to_string())?;
            if !r.status().is_success() {
                return Err(format!("eicon list: HTTP {}", r.status()));
            }
            r.text().await.map_err(|e| e.to_string())
        };
        let mut store = if self.names.is_empty() || self.as_of == 0 {
            let url = dev.as_ref().map_or(FULL.to_string(), |b| format!("{b}base.doc"));
            Store::parse_full(&get(url).await?).ok_or("eicon list: unexpected data")?
        } else {
            let url = dev.as_ref().map_or_else(|| format!("{DELTA}{}", self.as_of), |b| format!("{b}delta/{}", self.as_of));
            let text = get(url).await?;
            let mut s = Store { names: self.names.clone(), as_of: self.as_of, checked: 0 };
            if !s.apply_delta(&text) {
                return Err("eicon list: update without a timestamp".into());
            }
            s
        };
        store.checked = now;
        Ok(store)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_list_delta_and_search() {
        let mut s = Store::parse_full("# Eicons\n# As Of: 100\nCatWave\tx\ndance\ty\nwavy\tz\n\n").unwrap();
        assert_eq!(s.as_of, 100);
        assert_eq!(s.names, vec!["catwave", "dance", "wavy"]);
        assert!(s.apply_delta("# As Of: 200\n+\tWaveHello\n-\tdance\n"));
        assert_eq!(s.as_of, 200);
        assert_eq!(s.search("wave"), vec!["wavehello", "catwave"]);
        assert_eq!(s.search("WAV"), vec!["wavy", "wavehello", "catwave"]);
        assert!(!s.apply_delta("+\tnope\n"));
        assert!(!s.names.contains(&"nope".to_string()));
        assert_eq!(s.search("").len(), 3);
        let before = (s.as_of, s.names.clone());
        assert!(!s.apply_delta("# As Of: 300\n+\tgood\nsurprise\n"));
        assert_eq!((s.as_of, s.names.clone()), before);
        assert!(Store::parse_full("no timestamp\n").is_none());
    }

    #[test]
    fn search_ranks_and_caps() {
        let names = ["wave", "waves", "big_wave", "bigwave", "wave2", "2wave", "waving", "dance"];
        let s = Store { names: names.iter().map(|n| n.to_string()).collect(), as_of: 1, checked: 0 };
        assert_eq!(s.search("wave"), ["wave", "wave2", "waves", "2wave", "big_wave", "bigwave"]);
        assert_eq!(s.search("big wave"), ["bigwave", "big_wave"]);
        assert!(s.search("zzz").is_empty());
        let many = Store { names: (0..3000).map(|i| format!("a{i}")).collect(), as_of: 1, checked: 0 };
        assert_eq!(many.search("a").len(), MAX_RESULTS);
        assert_eq!(many.search("").len(), INITIAL);
    }
}
