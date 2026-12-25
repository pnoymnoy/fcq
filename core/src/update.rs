//! Update notice only (no updater): is GitHub's latest release newer than this build?

use crate::branding::RELEASES;

/// None where we don't announce updates: no `RELEASES`, or Linux outside an AppImage.
/// `FCQ_RELEASES` (`dev`) overrides for tests.
pub fn source() -> Option<String> {
    if let Some(url) = dev_env!("FCQ_RELEASES") {
        return Some(url);
    }
    let ours = cfg!(any(windows, target_os = "macos")) || std::env::var_os("APPIMAGE").is_some();
    (ours && !RELEASES.is_empty()).then(|| format!("https://api.github.com/repos/{RELEASES}/releases/latest"))
}

pub async fn newer(http: &reqwest::Client, url: &str, current: &str) -> Option<(String, String)> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
        html_url: String,
    }
    // GitHub's API refuses requests without a User-Agent.
    let r: Release = http.get(url).header("user-agent", crate::preview::HONEST_AGENT.as_str()).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
    let version = r.tag_name.trim_start_matches('v');
    is_newer(version, current).then(|| (version.to_string(), r.html_url))
}

// Semver precedence: numeric parts first, then a release outranks its prereleases, whose dotted
// identifiers compare one by one (numbers below words, shorter below longer).
fn is_newer(version: &str, current: &str) -> bool {
    let split = |s: &str| {
        let (n, pre) = s.split_once('-').unwrap_or((s, ""));
        (n.split('.').map(|n| n.parse::<u64>().ok()).collect::<Option<Vec<_>>>(), pre.to_string())
    };
    let ((Some(a), pa), (Some(b), pb)) = (split(version), split(current)) else { return false };
    let id = |s: &str| s.parse::<u64>().map_or((true, 0, s.to_string()), |n| (false, n, String::new()));
    a.cmp(&b).then_with(|| match (pa.is_empty(), pb.is_empty()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        (false, false) => pa.split('.').map(id).cmp(pb.split('.').map(id)),
    }) == std::cmp::Ordering::Greater
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn versions() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.0"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(is_newer("0.1.0.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(is_newer("0.2.0-beta", "0.1.0"));
        assert!(!is_newer("0.1.0-rc1", "0.1.0"));
        assert!(is_newer("0.1.0", "0.1.0-rc1"));
        assert!(is_newer("0.1.0-rc2", "0.1.0-rc1"));
        assert!(is_newer("0.1.0-rc.10", "0.1.0-rc.9"));
        assert!(is_newer("0.1.0-rc.1", "0.1.0-rc"));
        assert!(is_newer("0.1.0-rc", "0.1.0-2"));
        assert!(!is_newer("0.1.0-rc1", "0.1.0-rc1"));
        assert!(!is_newer("junk", "0.1.0"));
    }
}
