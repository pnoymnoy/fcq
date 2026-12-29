//! F-List JSON API, one shared ticket and rate limit per account.
//! Tickets last 30 min and a new one kills all older ones, so every tab on an account shares one
//! `Account`.
//! Limits: 1 request/s, under 200 character-data requests/hour.

use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

pub const SITE: &str = "https://www.f-list.net/";
const TICKET_ERRORS: [&str; 2] =
    ["Invalid ticket.", "Your login ticket has expired (five minutes) or no ticket requested."];
const PROFILE_BUDGET: usize = 190;

#[derive(Debug, Clone, PartialEq)]
pub enum ApiError {
    Network(String),
    Api(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ApiError::Network(e) => write!(f, "network error: {e}"),
            ApiError::Api(e) => f.write_str(e),
        }
    }
}

impl From<reqwest::Error> for ApiError {
    fn from(e: reqwest::Error) -> Self {
        ApiError::Network(crate::net::with_cause(&e))
    }
}

pub struct Account {
    pub name: String,
    password: String,
    site: String,
    http: reqwest::Client,
    ticket: Mutex<Option<Arc<str>>>,
    next_slot: Mutex<tokio::time::Instant>,
    profile_calls: Mutex<VecDeque<tokio::time::Instant>>,
    ids: std::sync::Mutex<HashMap<String, u64>>,
}

#[derive(Default)]
pub struct Accounts(std::sync::Mutex<HashMap<String, Arc<Account>>>);

impl Accounts {
    pub async fn log_in(&self, new: Arc<Account>) -> Result<(Arc<Account>, Vec<String>, Option<String>), ApiError> {
        let key = new.name.to_lowercase();
        let known = self.0.lock().unwrap().get(&key).filter(|a| a.password == new.password).cloned();
        let account = known.unwrap_or(new);
        let (characters, default_character) = account.characters().await?;
        let mut map = self.0.lock().unwrap();
        // Another tab may have logged in meanwhile.
        let shared = map.entry(key).or_insert_with(|| account.clone());
        if shared.password != account.password {
            *shared = account;
        }
        Ok((shared.clone(), characters, default_character))
    }
}

/// F-List answers maintenance in plain text.
async fn json(r: reqwest::Response) -> Result<Value, ApiError> {
    let status = r.status();
    let body = r.text().await?;
    serde_json::from_str(&body).map_err(|_| {
        let text = body.trim();
        ApiError::Network(if text.is_empty() || text.starts_with('<') { format!("F-List sent an unexpected response (HTTP {}).", status.as_u16()) } else { text.chars().take(200).collect() })
    })
}

fn check(v: Value) -> Result<Value, ApiError> {
    match v["error"].as_str() {
        None | Some("") => Ok(v),
        Some(e) => Err(ApiError::Api(e.to_string())),
    }
}

impl Account {
    pub(crate) fn new(http: reqwest::Client, site: &str, name: &str, password: &str) -> Self {
        Account {
            name: name.into(),
            password: password.into(),
            site: site.into(),
            http,
            ticket: Mutex::new(None),
            next_slot: Mutex::new(tokio::time::Instant::now()),
            profile_calls: Mutex::new(VecDeque::new()),
            ids: Default::default(),
        }
    }

    pub fn create(http: reqwest::Client, name: &str, password: &str) -> Arc<Account> {
        let site = dev_env!("FCQ_SITE").unwrap_or_else(|| SITE.into());
        Arc::new(Account::new(http, &site, name, password))
    }

    pub async fn characters(&self) -> Result<(Vec<String>, Option<String>), ApiError> {
        let v = self
            .ticket_request(&[("new_character_list", "true"), ("no_friends", "true"), ("no_bookmarks", "true")])
            .await?;
        let ticket = v["ticket"].as_str().ok_or_else(|| ApiError::Api("no ticket in response".into()))?;
        *self.ticket.lock().await = Some(ticket.into());
        let chars = v["characters"].as_object().cloned().unwrap_or_default();
        *self.ids.lock().unwrap() = chars.iter().filter_map(|(n, id)| Some((n.to_lowercase(), id.as_u64()?))).collect();
        let default_character = chars.iter().find(|(_, id)| **id == v["default_character"]).map(|(n, _)| n.clone());
        let mut characters: Vec<String> = chars.into_iter().map(|(n, _)| n).collect();
        characters.sort_by_key(|n| n.to_lowercase());
        Ok((characters, default_character))
    }

    pub fn character_id(&self, name: &str) -> Option<u64> {
        self.ids.lock().unwrap().get(&name.to_lowercase()).copied()
    }

    pub async fn mapping_list(&self) -> Result<Value, ApiError> {
        self.throttle().await;
        check(json(self.http.get(format!("{}json/api/mapping-list.php", self.site)).send().await?).await?)
    }

    async fn throttle(&self) {
        let wait = {
            let mut next = self.next_slot.lock().await;
            let now = tokio::time::Instant::now();
            let at = (*next).max(now);
            *next = at + Duration::from_secs(1);
            at - now
        };
        tokio::time::sleep(wait).await;
    }

    async fn ticket_request(&self, extra: &[(&str, &str)]) -> Result<Value, ApiError> {
        self.throttle().await;
        let mut form = vec![("account", self.name.as_str()), ("password", self.password.as_str())];
        form.extend_from_slice(extra);
        let url = format!("{}json/getApiTicket.php", self.site);
        check(json(self.http.post(url).form(&form).send().await?).await?)
    }

    async fn fetch_ticket(&self) -> Result<String, ApiError> {
        let v = self.ticket_request(&[("no_friends", "true"), ("no_bookmarks", "true"), ("no_characters", "true")]).await?;
        v["ticket"].as_str().map(str::to_string).ok_or_else(|| ApiError::Api("no ticket in response".into()))
    }

    pub async fn login_ticket(&self) -> Result<Arc<str>, ApiError> {
        let mut slot = self.ticket.lock().await;
        if let Some(t) = &*slot
            && Arc::strong_count(t) > 1
        {
            return Ok(t.clone());
        }
        let t: Arc<str> = self.fetch_ticket().await?.into();
        *slot = Some(t.clone());
        Ok(t)
    }

    async fn current_ticket(&self) -> Result<String, ApiError> {
        let mut slot = self.ticket.lock().await;
        if let Some(t) = &*slot {
            return Ok(t.to_string());
        }
        let t = self.fetch_ticket().await?;
        *slot = Some(t.as_str().into());
        Ok(t)
    }

    /// Single-flight: replaces `stale` unless someone already did.
    async fn replace_ticket(&self, stale: &str) -> Result<String, ApiError> {
        let mut slot = self.ticket.lock().await;
        if let Some(t) = &*slot
            && **t != *stale
        {
            return Ok(t.to_string());
        }
        let t = self.fetch_ticket().await?;
        *slot = Some(t.as_str().into());
        Ok(t)
    }

    async fn profile_budget(&self) {
        let wait = {
            let mut calls = self.profile_calls.lock().await;
            while calls.front().is_some_and(|t| t.elapsed() > Duration::from_secs(3600)) {
                calls.pop_front();
            }
            let wait = if calls.len() >= PROFILE_BUDGET {
                (calls[calls.len() - PROFILE_BUDGET] + Duration::from_secs(3600)).saturating_duration_since(tokio::time::Instant::now())
            } else {
                Duration::ZERO
            };
            calls.push_back(tokio::time::Instant::now() + wait);
            wait
        };
        tokio::time::sleep(wait).await;
    }

    /// `None` while a request is being counted.
    pub fn profile_calls_left(&self) -> Option<usize> {
        let calls = self.profile_calls.try_lock().ok()?;
        Some(PROFILE_BUDGET.saturating_sub(calls.iter().filter(|t| t.elapsed() < Duration::from_secs(3600)).count()))
    }

    pub async fn call<T: DeserializeOwned>(&self, endpoint: &str, params: &[(&str, &str)]) -> Result<T, ApiError> {
        if endpoint == "character-data.php" {
            self.profile_budget().await;
        }
        let mut ticket = self.current_ticket().await?;
        let url = format!("{}json/api/{endpoint}", self.site);
        for retry in [true, false] {
            self.throttle().await;
            let mut form = vec![("account", self.name.as_str()), ("ticket", ticket.as_str())];
            form.extend_from_slice(params);
            let v = json(self.http.post(&url).form(&form).send().await?).await?;
            match check(v) {
                Ok(v) => return serde_json::from_value(v).map_err(|e| ApiError::Api(format!("{endpoint}: {e}"))),
                Err(ApiError::Api(e)) if retry && TICKET_ERRORS.contains(&e.as_str()) => {
                    ticket = self.replace_ticket(&ticket).await?;
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::serve;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test(start_paused = true)]
    async fn throttle_spaces_requests_one_second_apart() {
        let a = Account::new(reqwest::Client::new(), SITE, "a", "p");
        let start = tokio::time::Instant::now();
        for _ in 0..3 {
            a.throttle().await;
        }
        assert_eq!(start.elapsed().as_secs(), 2);
    }

    #[tokio::test]
    async fn login_lists_characters_and_refreshes_rejected_ticket_once() {
        let issued = Arc::new(AtomicUsize::new(0));
        let n = issued.clone();
        let site = serve(move |path, body| {
            if path.ends_with("getApiTicket.php") {
                let i = n.fetch_add(1, Ordering::SeqCst);
                return format!(
                    r#"{{"error":"","ticket":"t{i}","characters":{{"bob":2,"Alice":1}},"default_character":2}}"#
                );
            }
            let newest = format!("ticket=t{}", n.load(Ordering::SeqCst) - 1);
            if body.contains(&newest) {
                r#"{"error":"","characters":["X"]}"#.into()
            } else {
                r#"{"error":"Invalid ticket."}"#.into()
            }
        })
        .await;

        let account = Account::new(reqwest::Client::new(), &site, "acc", "pw");
        let (characters, default_character) = account.characters().await.unwrap();
        assert_eq!(characters, ["Alice", "bob"]);
        assert_eq!(default_character.as_deref(), Some("bob"));

        issued.fetch_add(1, Ordering::SeqCst);
        let v: Value = account.call("bookmark-list.php", &[]).await.unwrap();
        assert_eq!(v["characters"][0], "X");
        assert_eq!(issued.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn only_a_password_that_works_changes_the_shared_account() {
        let valid = Arc::new(std::sync::Mutex::new("right"));
        let v = valid.clone();
        let site = serve(move |_, body| {
            if body.contains(&format!("password={}&", v.lock().unwrap())) {
                r#"{"error":"","ticket":"t","characters":{"Alice":1},"default_character":1}"#.into()
            } else {
                r#"{"error":"Login failed."}"#.into()
            }
        })
        .await;
        let accounts = Accounts::default();
        let log_in = |password| accounts.log_in(Arc::new(Account::new(reqwest::Client::new(), &site, "Acc", password)));

        let (first, second) = tokio::join!(log_in("right"), log_in("right"));
        let first = first.unwrap().0;
        assert!(Arc::ptr_eq(&first, &second.unwrap().0));

        assert!(log_in("wrong").await.is_err());
        assert!(Arc::ptr_eq(&first, &log_in("right").await.unwrap().0));

        *valid.lock().unwrap() = "changed";
        let changed = log_in("changed").await.unwrap().0;
        assert!(!Arc::ptr_eq(&first, &changed));
        assert!(Arc::ptr_eq(&changed, &log_in("changed").await.unwrap().0));
    }
}
