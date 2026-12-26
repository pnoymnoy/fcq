use crate::bbcode::{Inline, clip};
use crate::state::decode_html;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

pub const TTL: u64 = 7 * 24 * 3600;
/// Least recently used go first when over this size: refetching a profile costs hourly request
/// budget.
pub const CACHE_MAX: u64 = 50 << 20;

pub fn url(name: &str) -> String {
    let mut url = reqwest::Url::parse(crate::api::SITE).expect("site URL");
    url.path_segments_mut().expect("site URL").push("c").push(name);
    url.into()
}
const QUICK: [u32; 7] = [1, 3, 2, 9, 29, 15, 41];
const QUICK_RP: [u32; 3] = [24, 25, 49];
const SWAPS: [(u32, u32); 6] = [(137, 157), (163, 16), (229, 340), (513, 515), (141, 158), (512, 514)];
pub const CHOICES: [&str; 4] = ["fave", "yes", "maybe", "no"];

fn swap(id: u32) -> u32 {
    SWAPS.iter().find_map(|&(a, b)| if a == id { Some(b) } else if b == id { Some(a) } else { None }).unwrap_or(id)
}

/// F-List ids arrive as strings or numbers.
fn num(v: &Value) -> Option<u32> {
    v.as_u64().map(|n| n as u32).or_else(|| v.as_str()?.trim().parse().ok())
}

fn text(v: &Value) -> String {
    // F-List's strings can be HTML-encoded twice.
    clip(decode_html(&decode_html(v.as_str().unwrap_or_default())))
}

/// Arrays, or objects keyed by id (older API responses).
fn entries(v: &Value) -> Box<dyn Iterator<Item = &Value> + '_> {
    match v {
        Value::Array(a) => Box::new(a.iter()),
        Value::Object(o) => Box::new(o.values()),
        _ => Box::new(std::iter::empty()),
    }
}

#[derive(Default)]
pub struct Mapping {
    pub kinks: HashMap<u32, (String, String, u32)>,
    pub kink_groups: HashMap<u32, String>,
    pub infotags: HashMap<u32, (String, String, u32)>,
    pub infotag_groups: HashMap<u32, String>,
    pub list_items: HashMap<u32, String>,
    pub list_values: Vec<(String, String)>,
}

impl Mapping {
    pub fn from_json(v: &Value) -> Mapping {
        let mut m = Mapping::default();
        for k in entries(&v["kinks"]) {
            if let Some(id) = num(&k["id"]) {
                m.kinks.insert(id, (text(&k["name"]), text(&k["description"]), num(&k["group_id"]).unwrap_or(0)));
            }
        }
        for g in entries(&v["kink_groups"]) {
            if let Some(id) = num(&g["id"]) {
                m.kink_groups.insert(id, text(&g["name"]));
            }
        }
        for t in entries(&v["infotags"]) {
            if let Some(id) = num(&t["id"]) {
                m.infotags.insert(id, (text(&t["name"]), t["type"].as_str().unwrap_or("text").to_string(), num(&t["group_id"]).unwrap_or(0)));
            }
        }
        for g in entries(&v["infotag_groups"]) {
            if let Some(id) = num(&g["id"]) {
                m.infotag_groups.insert(id, text(&g["name"]));
            }
        }
        for l in entries(&v["listitems"]) {
            if let Some(id) = num(&l["id"]) {
                m.list_items.insert(id, text(&l["value"]));
            }
            m.list_values.push((text(&l["name"]), text(&l["value"])));
        }
        m
    }

    pub fn infotag_value(&self, id: u32, raw: &Value) -> Option<(String, String)> {
        let (name, kind, _) = self.infotags.get(&id)?;
        let value = if kind == "list" { self.list_items.get(&num(raw)?)?.clone() } else { text(raw) };
        Some((name.clone(), value)).filter(|(_, v)| !v.is_empty())
    }
}

static LAST: Mutex<Option<(PathBuf, Value, u64)>> = Mutex::new(None);

pub struct Cache {
    pub dir: PathBuf,
}

impl Cache {
    fn file(&self, key: &str) -> Option<PathBuf> {
        let key = key.to_lowercase();
        crate::logs::safe_component(&key).then(|| crate::logs::past_devices(self.dir.join(format!("{key}.json"))))
    }

    /// Counts as a use ([`Cache::trim`]). The last read stays in memory: opening a profile reads
    /// several times in a row.
    pub fn get(&self, key: &str) -> Option<(Value, u64)> {
        let file = self.file(key)?;
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, data, at)) = last.as_ref().filter(|(f, ..)| *f == file) {
            return Some((data.clone(), *at));
        }
        let mut v: Value = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
        let _ = std::fs::File::options().append(true).open(&file).and_then(|f| f.set_modified(std::time::SystemTime::now()));
        let (data, at) = (v["data"].take(), v["fetched"].as_u64()?);
        *last = Some((file, data.clone(), at));
        Some((data, at))
    }

    pub fn trim(&self, max: u64) {
        let Ok(dir) = std::fs::read_dir(&self.dir) else { return };
        let mut entries: Vec<_> = dir
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| e.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len(), crate::logs::past_devices(e.path())))))
            .collect();
        let mut total: u64 = entries.iter().map(|(_, len, _)| len).sum();
        if total <= max {
            return;
        }
        entries.sort();
        for (_, len, path) in entries {
            if total <= max / 10 * 9 {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total -= len;
            }
        }
    }

    pub fn put(&self, key: &str, data: &Value, now: u64) -> std::io::Result<()> {
        let file = self.file(key).ok_or_else(|| std::io::Error::other("unsafe cache key"))?;
        let saved = crate::settings::save(&file, &json!({ "fetched": now, "data": data }));
        *LAST.lock().unwrap_or_else(PoisonError::into_inner) = None;
        saved
    }
}

/// What character-data.php says about the viewer's account, not the character: kept out of the
/// shared cache.
pub fn take_private(data: &mut Value) -> Value {
    let mut mine = json!({});
    for k in ["memo", "is_self", "current_user"] {
        if let Some(v) = data.as_object_mut().and_then(|o| o.remove(k)) {
            mine[k] = v;
        }
    }
    mine
}

pub fn choices(data: &Value) -> HashMap<u32, String> {
    let mut out: HashMap<u32, String> = HashMap::new();
    if let Some(kinks) = data["kinks"].as_object() {
        for (id, choice) in kinks {
            if let (Ok(id), Some(c)) = (id.parse(), choice.as_str()) {
                out.insert(id, c.to_string());
            }
        }
    }
    if let Some(customs) = data["custom_kinks"].as_object() {
        for c in customs.values() {
            let Some(choice) = c["choice"].as_str() else { continue };
            for child in c["children"].as_array().into_iter().flatten().filter_map(num) {
                out.insert(child, choice.to_string());
            }
        }
    }
    out
}

pub fn inlines(data: &Value) -> HashMap<String, Inline> {
    data["inlines"]
        .as_object()
        .map(|o| o.iter().filter_map(|(id, v)| Some((id.clone(), serde_json::from_value(v.clone()).ok()?))).collect())
        .unwrap_or_default()
}

/// 0 all shown, 1 SFW only, 2 none.
pub fn hides_inline(data: &Value, inline: &Inline) -> bool {
    match data["current_user"]["inline_mode"].as_u64().unwrap_or(0) {
        0 => false,
        1 => inline.nsfw,
        _ => true,
    }
}

fn secs(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok()).filter(|s| *s > 0)
}

pub fn local_datetime(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0).map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
}

fn badge(name: &str) -> String {
    match name {
        "admin" => "Administrator",
        "global" => "Global Moderator",
        "chatop" => "Chat Moderator",
        "chanop" => "Channel Moderator",
        "helpdesk" => "Helpdesk",
        "developer" => "Developer",
        "subscription.lifetime" => "Lifetime Subscriber",
        "subscription.other" => "Subscriber",
        other => other,
    }
    .to_string()
}

fn image_urls(img: &Value) -> Option<(String, String)> {
    let id = num(&img["image_id"]).or_else(|| num(&img["id"]))?;
    let ext = img["extension"].as_str().filter(|e| !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric()))?;
    let base = crate::bbcode::STATIC;
    Some((format!("{base}charthumb/{id}.{ext}"), format!("{base}charimage/{id}.{ext}")))
}

pub fn view(data: &Value, m: &Mapping, own: Option<&Value>) -> Value {
    let compare = own.map(choices);
    let compare = compare.as_ref();
    let quick = |ids: &[u32]| -> Vec<Value> {
        ids.iter()
            .filter_map(|id| m.infotag_value(*id, &data["infotags"][id.to_string()]).map(|(label, value)| json!({ "id": id, "label": label, "value": value })))
            .collect()
    };
    let mut stats = Vec::new();
    for (label, key) in [("Created", "created_at"), ("Updated", "updated_at"), ("Last online", "last_online_at")] {
        if let Some(d) = secs(&data[key]) {
            stats.push(json!({ "label": label, "date": d }));
        }
    }
    if let Some(v) = data["views"].as_u64().or_else(|| data["views"].as_str()?.parse().ok()) {
        stats.push(json!({ "label": "Views", "value": v.to_string() }));
    }
    if let Some(tz) = data["timezone"].as_i64().filter(|_| data["settings"]["hide_timezone"] != true) {
        stats.push(json!({ "label": "Timezone", "value": if tz == 0 { "UTC".to_string() } else { format!("UTC{tz:+}") } }));
    }

    let mut info_ids: Vec<u32> = data["infotags"].as_object().map(|o| o.keys().filter_map(|k| k.parse().ok()).collect()).unwrap_or_default();
    info_ids.sort_unstable();
    let mut group_ids: Vec<u32> = m.infotag_groups.keys().copied().collect();
    group_ids.sort_unstable();
    let info: Vec<Value> = group_ids
        .iter()
        .filter_map(|g| {
            let items: Vec<Value> = info_ids
                .iter()
                .filter(|id| m.infotags.get(id).is_some_and(|t| t.2 == *g))
                .filter_map(|id| m.infotag_value(*id, &data["infotags"][id.to_string()]).map(|(label, value)| {
                    let link = (value.starts_with("https://") || value.starts_with("http://")) && !value.contains(char::is_whitespace);
                    json!({ "id": id, "label": label, "link": if link { value.as_str() } else { "" }, "value": value })
                }))
                .collect();
            (!items.is_empty()).then(|| json!({ "group": m.infotag_groups[g], "items": items }))
        })
        .collect();

    let images: Vec<Value> = data["images"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|img| image_urls(img).map(|(thumb, full)| json!({ "thumb": thumb, "full": full, "description": text(&img["description"]) })))
        .collect();

    let mut groups: Vec<(&u32, &String)> = m.kink_groups.iter().collect();
    groups.sort_by(|a, b| a.1.cmp(b.1));
    let groups: Vec<Value> = groups.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect();

    json!({
        "id": num(&data["id"]).unwrap_or(0),
        "name": data["name"].as_str().unwrap_or_default(),
        "title": text(&data["custom_title"]),
        "self": data["is_self"] == true,
        "memo": data["memo"]["memo"].as_str().unwrap_or_default(),
        "badges": data["badges"].as_array().into_iter().flatten().filter_map(Value::as_str).map(badge).collect::<Vec<_>>(),
        "quick": quick(&QUICK),
        "quickRp": quick(&QUICK_RP),
        "stats": stats,
        "characters": data["character_list"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str()).collect::<Vec<_>>(),
        "kinks": kinks(data, m, compare),
        "groups": groups,
        "info": info,
        "match": own.map_or_else(|| json!({}), |own| crate::matching::rows(own, data, &choices(own), &choices(data))),
        "images": images,
        "guestbook": data["settings"]["guestbook"] == true,
        // Only a public friends list, also for the user's own characters (F-List shows the owner
        // theirs).
        "showFriends": data["settings"]["show_friends"] == true,
        "preventBookmarks": data["settings"]["prevent_bookmarks"] == true,
    })
}

pub fn standardize(v: &mut Value) {
    fn plain(v: &mut Value) {
        if let Some(s) = v.as_str()
            && let std::borrow::Cow::Owned(p) = crate::fancy::plain(s)
        {
            *v = Value::String(p);
        }
    }
    fn each(v: &mut Value) -> impl Iterator<Item = &mut Value> {
        v.as_array_mut().into_iter().flatten()
    }
    plain(&mut v["title"]);
    for key in ["quick", "quickRp"] {
        each(&mut v[key]).for_each(|i| plain(&mut i["value"]));
    }
    for g in each(&mut v["info"]) {
        each(&mut g["items"]).filter(|i| i["link"].as_str().is_none_or(str::is_empty)).for_each(|i| plain(&mut i["value"]));
    }
    each(&mut v["images"]).for_each(|i| plain(&mut i["description"]));
    for col in v["kinks"].as_object_mut().into_iter().flat_map(|o| o.values_mut()) {
        for k in each(col).filter(|k| k["custom"] == true) {
            plain(&mut k["name"]);
            plain(&mut k["description"]);
        }
    }
}

/// Custom kinks can hold the stock kinks listed as their children.
fn kinks(data: &Value, m: &Mapping, compare: Option<&HashMap<u32, String>>) -> Value {
    let stock = |id: u32| -> Option<Value> {
        let (name, description, group) = m.kinks.get(&id)?;
        let theirs = compare.and_then(|c| c.get(&swap(id))).map_or("", String::as_str);
        Some(json!({ "id": id, "name": name, "description": description, "group": group, "custom": false, "compare": theirs, "subkinks": [] }))
    };
    let by_name = |a: &Value, b: &Value| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase());
    let mut children: std::collections::HashSet<u32> = std::collections::HashSet::new();
    let mut columns: HashMap<&str, Vec<Value>> = CHOICES.iter().map(|c| (*c, Vec::new())).collect();
    if let Some(customs) = data["custom_kinks"].as_object() {
        for c in customs.values() {
            let Some(col) = c["choice"].as_str().and_then(|ch| columns.get_mut(ch)) else { continue };
            let mut subs: Vec<Value> = c["children"].as_array().into_iter().flatten().filter_map(num).filter_map(|id| {
                children.insert(id);
                stock(id)
            }).collect();
            subs.sort_by(by_name);
            col.push(json!({ "id": 0, "name": text(&c["name"]), "description": text(&c["description"]), "group": -1, "custom": true, "compare": "", "subkinks": subs }));
        }
    }
    if let Some(kinks) = data["kinks"].as_object() {
        for (id, choice) in kinks {
            let Ok(id) = id.parse::<u32>() else { continue };
            if children.contains(&id) {
                continue;
            }
            if let (Some(col), Some(k)) = (choice.as_str().and_then(|c| columns.get_mut(c)), stock(id)) {
                col.push(k);
            }
        }
    }
    let customs_first = data["settings"]["customs_first"] == true;
    let mut out = serde_json::Map::new();
    for c in CHOICES {
        let mut col = columns.remove(c).unwrap_or_default();
        col.sort_by(|a, b| if customs_first { b["custom"].as_bool().cmp(&a["custom"].as_bool()).then_with(|| by_name(a, b)) } else { by_name(a, b) });
        out.insert(c.to_string(), Value::Array(col));
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_fields_leave_the_data() {
        let mut d = json!({"id": 1, "memo": {"memo": "x"}, "is_self": true, "current_user": {"inline_mode": 1}, "name": "A"});
        let mine = take_private(&mut d);
        assert_eq!(d, json!({"id": 1, "name": "A"}));
        assert_eq!(mine["memo"]["memo"], "x");
        assert_eq!(mine["current_user"]["inline_mode"], 1);
    }

    #[test]
    fn standardizes_the_owners_text() {
        let mut v = json!({
            "title": "𝓣𝓲𝓽𝓵𝓮", "quick": [{"value": "ｆｏｘ"}], "info": [{"items": [{"value": "𝐀𝐠𝐞", "link": ""}, {"value": "ｈｔｔｐ", "link": "x"}]}],
            "images": [{"description": "ᴄᴀᴘ"}], "kinks": {"fave": [{"custom": true, "name": "𝕊𝕠𝕗𝕥", "description": "ⓓ"}, {"custom": false, "name": "𝕊"}]},
        });
        standardize(&mut v);
        assert_eq!(v["title"], "Title");
        assert_eq!(v["quick"][0]["value"], "fox");
        assert_eq!(v["info"][0]["items"][0]["value"], "Age");
        assert_eq!(v["info"][0]["items"][1]["value"], "ｈｔｔｐ");
        assert_eq!(v["images"][0]["description"], "cap");
        assert_eq!((v["kinks"]["fave"][0]["name"].as_str(), v["kinks"]["fave"][0]["description"].as_str()), (Some("Soft"), Some("d")));
        assert_eq!(v["kinks"]["fave"][1]["name"], "𝕊");
    }

    #[test]
    fn profile_url() {
        assert_eq!(url("Some One"), "https://www.f-list.net/c/Some%20One");
    }

    #[test]
    fn cache_keeps_the_recently_used() {
        let cache = Cache { dir: std::env::temp_dir().join(format!("fcq-profiles-{}", std::process::id())) };
        let big = json!("x".repeat(1000));
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        for (i, name) in ["a", "b", "c"].iter().enumerate() {
            cache.put(name, &big, 1).unwrap();
            let file = std::fs::File::options().append(true).open(cache.dir.join(format!("{name}.json"))).unwrap();
            file.set_modified(old + std::time::Duration::from_secs(i as u64)).unwrap();
        }
        cache.get("a"); // used just now: kept, though written first
        cache.trim(2500);
        assert!(cache.get("a").is_some() && cache.get("b").is_none() && cache.get("c").is_some());
        std::fs::remove_dir_all(&cache.dir).unwrap();
    }

    fn mapping() -> Mapping {
        Mapping::from_json(&json!({
            "kinks": [
                {"id": "137", "name": "Anal sex (giving)", "description": "d", "group_id": "1"},
                {"id": "157", "name": "Anal sex (receiving)", "description": "d", "group_id": "1"},
                {"id": "5", "name": "Cuddling", "description": "Hugs &amp;amp; more", "group_id": "2"},
                {"id": "6", "name": "Biting", "description": "", "group_id": "2"},
            ],
            "kink_groups": {"1": {"id": "1", "name": "Sex"}, "2": {"id": "2", "name": "Soft"}},
            "infotags": [
                {"id": "1", "name": "Age", "type": "text", "list": "", "group_id": "1"},
                {"id": "3", "name": "Gender", "type": "list", "list": "gender", "group_id": "1"},
                {"id": "24", "name": "Post Length", "type": "list", "list": "postlength", "group_id": "2"},
            ],
            "infotag_groups": [{"id": "1", "name": "General details"}, {"id": "2", "name": "RPing preferences"}],
            "listitems": [{"id": "10", "name": "gender", "value": "Female"}, {"id": "20", "name": "postlength", "value": "Semi-paragraph"}],
        }))
    }

    fn profile() -> Value {
        json!({
            "id": 42, "name": "Test Subject", "custom_title": "The &amp;amp; Tester", "views": "17",
            "created_at": 1600000000, "updated_at": 0, "timezone": -5, "is_self": true,
            "kinks": {"137": "fave", "5": "yes", "6": "no"},
            "custom_kinks": {"900": {"name": "Soft things", "description": "x", "choice": "yes", "children": [6]}},
            "infotags": {"1": "25", "3": "10", "24": "20", "999": "unknown tag"},
            "settings": {"customs_first": true, "guestbook": true, "show_friends": false},
            "badges": ["chatop"], "memo": {"id": 42, "memo": "met in #frontpage"},
            "images": [{"image_id": "7", "extension": "png", "description": "pic"}, {"image_id": "8", "extension": "../x"}],
            "inlines": {"3": {"hash": "abcdef", "extension": "jpg", "nsfw": true}},
            "current_user": {"inline_mode": 1},
        })
    }

    #[test]
    fn builds_the_view() {
        let v = view(&profile(), &mapping(), None);
        assert_eq!(v["title"], "The & Tester");
        assert_eq!(v["quick"], json!([{"id": 1, "label": "Age", "value": "25"}, {"id": 3, "label": "Gender", "value": "Female"}]));
        assert_eq!(v["quickRp"], json!([{"id": 24, "label": "Post Length", "value": "Semi-paragraph"}]));
        assert_eq!(v["info"][0]["group"], "General details");
        assert_eq!(v["info"][1]["items"][0]["value"], "Semi-paragraph");
        assert_eq!(v["info"][1]["items"][0]["link"], "");
        assert_eq!(v["badges"], json!(["Chat Moderator"]));
        assert_eq!(v["images"].as_array().unwrap().len(), 1);
        assert_eq!(v["images"][0]["full"], "https://static.f-list.net/images/charimage/7.png");
        assert_eq!(v["stats"][0], json!({"label": "Created", "date": 1600000000}), "dates go out as seconds; an unset one is left out");
        assert!(v["stats"].as_array().unwrap().iter().any(|s| s["value"] == "UTC-5"));
        assert_eq!(v["guestbook"], true);
        assert_eq!(v["showFriends"], false, "not public, even to its owner");
    }

    #[test]
    fn kink_columns_customs_and_comparison() {
        let own = json!({"kinks": {"157": "maybe", "5": "fave"}, "custom_kinks": {}});
        let v = view(&profile(), &mapping(), Some(&own));
        let k = &v["kinks"];
        assert_eq!(k["fave"][0]["name"], "Anal sex (giving)");
        assert_eq!(k["fave"][0]["compare"], "maybe");
        // Biting lives inside the custom kink, not in "no".
        assert_eq!(k["yes"][0]["custom"], true);
        assert_eq!(k["yes"][0]["subkinks"][0]["name"], "Biting");
        assert_eq!(k["yes"][1]["name"], "Cuddling");
        assert_eq!(k["yes"][1]["description"], "Hugs & more");
        assert_eq!(k["yes"][1]["compare"], "fave");
        assert_eq!(k["no"], json!([]));
        assert_eq!(v["match"], json!({}));
    }

    #[test]
    fn choices_resolve_custom_children() {
        let c = choices(&profile());
        assert_eq!(c[&6], "yes");
        assert_eq!(c[&137], "fave");
    }

    #[test]
    fn inline_gating() {
        let p = profile();
        let i = &inlines(&p)["3"];
        assert!(hides_inline(&p, i));
        assert!(!hides_inline(&json!({"current_user": {"inline_mode": 0}}), i));
    }

    #[test]
    fn cache_round_trip_and_unsafe_names() {
        let dir = std::env::temp_dir().join(format!("fcq-profile-test-{}", std::process::id()));
        let cache = Cache { dir: dir.clone() };
        cache.put("Test Subject", &json!({"a": 1}), 99).unwrap();
        assert_eq!(cache.get("test subject"), Some((json!({"a": 1}), 99)));
        assert!(cache.put("../evil", &json!({}), 1).is_err());
        assert!(cache.get("nobody").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
