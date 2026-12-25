use crate::profile::Mapping;
use crate::proto::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The server refuses more.
pub const MAX_KINKS: usize = 5;
pub const HISTORY: usize = 15;

pub const LISTS: [(&str, &str, &str); 6] = [
    ("genders", "gender", "Genders"),
    ("orientations", "orientation", "Orientations"),
    ("languages", "languagepreference", "Languages"),
    ("furryprefs", "furrypref", "Furry Preferences"),
    ("roles", "subdom", "Dom/Sub Roles"),
    ("positions", "position", "Positions"),
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    pub kinks: Vec<u32>,
    pub genders: Vec<String>,
    pub orientations: Vec<String>,
    pub languages: Vec<String>,
    pub furryprefs: Vec<String>,
    pub roles: Vec<String>,
    pub positions: Vec<String>,
}

impl Query {
    fn lists(&self) -> [&Vec<String>; 6] {
        [&self.genders, &self.orientations, &self.languages, &self.furryprefs, &self.roles, &self.positions]
    }

    pub fn command(&self) -> Client {
        let mut payload = json!({ "kinks": self.kinks.iter().take(MAX_KINKS).collect::<Vec<_>>() });
        for ((field, ..), values) in LISTS.iter().zip(self.lists()) {
            if !values.is_empty() {
                payload[*field] = json!(values);
            }
        }
        Client::Raw("FKS".into(), Some(payload))
    }

    pub fn describe(&self, mapping: &Mapping) -> String {
        let mut parts: Vec<String> = self.kinks.iter().map(|id| mapping.kinks.get(id).map_or_else(|| format!("kink {id}"), |k| k.0.clone())).collect();
        parts.extend(self.lists().into_iter().flatten().cloned());
        if parts.is_empty() { "Everything".into() } else { parts.join(", ") }
    }
}

pub fn options(mapping: &Mapping) -> Value {
    let mut kinks: Vec<(u32, &str)> = mapping.kinks.iter().map(|(id, k)| (*id, k.0.as_str())).collect();
    kinks.sort_by_key(|(_, name)| name.to_lowercase());
    let lists: Vec<Value> = LISTS
        .iter()
        .map(|(field, list, label)| {
            let values: Vec<&str> = mapping.list_values.iter().filter(|(n, _)| n == list).map(|(_, v)| v.as_str()).collect();
            json!({ "field": field, "label": label, "values": values })
        })
        .collect();
    json!({ "kinks": kinks.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(), "lists": lists })
}

pub fn remember(history: &mut Vec<Query>, query: Query) {
    history.retain(|q| *q != query);
    history.insert(0, query);
    history.truncate(HISTORY);
}

pub fn sort_results(results: &mut [(String, String)]) {
    results.sort_by(|(a, sa), (b, sb)| (sb == "looking").cmp(&(sa == "looking")).then_with(|| a.cmp(b)));
}

pub fn error_message(number: i32) -> Option<&'static str> {
    match number {
        18 => Some("There were no search results."),
        50 => Some("You must wait five seconds between searches."),
        72 => Some("There are too many search results, please narrow your search."),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_options_history_and_order() {
        let q = Query { kinks: vec![1, 2, 3, 4, 5, 6], genders: vec!["Female".into()], ..Default::default() };
        assert_eq!(q.command().encode(), r#"FKS {"genders":["Female"],"kinks":[1,2,3,4,5]}"#);
        assert_eq!(Query::default().command().encode(), r#"FKS {"kinks":[]}"#);

        let mapping = Mapping::from_json(&json!({
            "kinks": [{"id": "2", "name": "Zebras", "description": "", "group_id": "1"}, {"id": "1", "name": "apples", "description": "", "group_id": "1"}],
            "listitems": [{"id": "10", "name": "gender", "value": "Female"}, {"id": "11", "name": "gender", "value": "Male"},
                          {"id": "20", "name": "postlength", "value": "Semi-paragraph"}, {"id": "30", "name": "subdom", "value": "Always dominant"}]
        }));
        let o = options(&mapping);
        assert_eq!(o["kinks"], json!([{"id": 1, "name": "apples"}, {"id": 2, "name": "Zebras"}]));
        assert_eq!(o["lists"][0], json!({"field": "genders", "label": "Genders", "values": ["Female", "Male"]}));
        assert_eq!(o["lists"][4]["values"], json!(["Always dominant"]));
        assert_eq!(Query { kinks: vec![2, 9], roles: vec!["Always dominant".into()], ..Default::default() }.describe(&mapping), "Zebras, kink 9, Always dominant");

        let mut history = Vec::new();
        for n in 0..20 {
            remember(&mut history, Query { kinks: vec![n], ..Default::default() });
        }
        remember(&mut history, Query { kinks: vec![10], ..Default::default() });
        assert_eq!(history.len(), HISTORY);
        assert_eq!((history[0].kinks[0], history[1].kinks[0]), (10, 19), "a repeated search moves to the front");

        let mut results = vec![("Zed".to_string(), "online".to_string()), ("Bob".into(), "away".into()), ("Yan".into(), "looking".into())];
        sort_results(&mut results);
        assert_eq!(results.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["Yan", "Bob", "Zed"]);
    }
}
