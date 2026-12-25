//! Cheap profile matching (gender, orientation, dom/sub, position, post length) by infotags and a
//! few kinks, after Rising's `matcher.ts`. Our own rules: a missing kink counts against nobody, a
//! gender kink also decides orientation, non-binary is neutral to orientation.

use serde_json::{Value, json};
use std::collections::HashMap;

/// -2 mismatch, -1 weak mismatch, 1 weak match, 2 match (neutral is `None`). Serialized as the kink
/// choice with the same color: no, maybe, yes, fave.
type Level = i8;
type Rating = Option<(Level, &'static str, &'static str)>;
type Choices = HashMap<u32, String>;

const LEVELS: [&str; 5] = ["no", "maybe", "", "yes", "fave"];

fn say(level: Level, what: &'static str) -> Rating {
    let verb = match level {
        2 => "loves",
        1 => "likes",
        -1 => "hesitant",
        _ => "no",
    };
    Some((level, verb, what))
}

fn kink_rating(choice: &str, what: &'static str) -> Rating {
    say(match choice { "fave" => 2, "yes" => 1, "maybe" => -1, "no" => -2, _ => return None }, what)
}

fn tag(data: &Value, id: u32) -> Option<u32> {
    let v = &data["infotags"][id.to_string()];
    v.as_u64().map(|n| n as u32).or_else(|| v.as_str()?.trim().parse().ok())
}

const MALE: u32 = 1;
const FEMALE: u32 = 2;
const TRANSGENDER: u32 = 3;
const HERM: u32 = 32;
const MALE_HERM: u32 = 51;
const CUNTBOY: u32 = 69;
const NO_GENDER: u32 = 105;
const SHEMALE: u32 = 141;
const STRAIGHT: u32 = 4;
const GAY: u32 = 5;
const BI: u32 = 6;
const BI_MALE: u32 = 89;
const BI_FEMALE: u32 = 90;
const BI_CURIOUS: u32 = 128;
const ROLE_REVERSAL: u32 = 408;
const NONBINARY: u32 = 712;
const TRANSGENDERS: u32 = 551;

fn gender_kink(g: u32) -> Option<(u32, &'static str)> {
    Some(match g {
        MALE => (553, "males"),
        FEMALE => (554, "females"),
        TRANSGENDER => (TRANSGENDERS, "trans people"),
        HERM => (132, "herms"),
        MALE_HERM => (552, "male-herms"),
        CUNTBOY => (231, "cuntboys"),
        SHEMALE => (356, "shemales"),
        _ => return None,
    })
}

fn cis(g: u32) -> Option<u32> {
    matches!(g, MALE | FEMALE).then_some(g)
}

/// a's own gender kinks first, else a's Non-binary kink for non-binary genders against a
/// straight/gay/bi a. No kink, no rating (Rising says mismatch).
pub fn gender(a: &Value, a_kinks: &Choices, b: &Value) -> Rating {
    let g = tag(b, 3).filter(|g| *g != NO_GENDER)?;
    if let Some((kink, what)) = gender_kink(g)
        && let Some(choice) = a_kinks.get(&kink)
    {
        return kink_rating(choice, what);
    }
    let a_cis = tag(a, 3).and_then(cis).is_some();
    if a_cis && cis(g).is_none() && matches!(tag(a, 2), Some(STRAIGHT | GAY | BI | BI_CURIOUS | BI_MALE | BI_FEMALE)) {
        return a_kinks.get(&NONBINARY).and_then(|c| kink_rating(c, "non-binary genders"));
    }
    None
}

/// a's kink for b's gender decides first. Otherwise both must be male or female. Non-binary on
/// either side is neutral, whatever kinks.
pub fn orientation(a: &Value, a_kinks: &Choices, b: &Value) -> Rating {
    if let Some(g) = tag(b, 3)
        && let Some((kink, what)) = gender_kink(g)
        && let Some(r) = a_kinks.get(&kink).and_then(|c| kink_rating(c, what))
    {
        return Some(r);
    }
    let (Some(ag), Some(bg), Some(o)) = (tag(a, 3), tag(b, 3), tag(a, 2)) else { return None };
    if !matches!(o, STRAIGHT | GAY | BI | BI_MALE | BI_FEMALE | BI_CURIOUS) || [ag, bg].contains(&NO_GENDER) {
        return None; // nothing to compare, or an orientation that loves everyone
    }
    let (a_sex, b_sex) = (cis(ag)?, cis(bg)?);
    let same = a_sex == b_sex;
    let prefers = match o { BI_FEMALE => Some(FEMALE), BI_MALE => Some(MALE), _ => None };
    let what = if same { "same sex partners" } else { "opposite sex partners" };
    match (o, same) {
        (STRAIGHT, true) | (GAY, false) => say(-2, what),
        (STRAIGHT, false) | (GAY, true) | (BI, _) => say(2, what),
        (BI_CURIOUS, true) => say(1, what),
        (BI_CURIOUS, false) => say(2, what),
        _ if prefers == Some(b_sex) => say(2, what),
        _ => say(1, what),
    }
}

/// Dom/sub (15) and position (41) share a shape: opposite or switch matches, same side mismatches,
/// softened for role-reversal fans. `names`: high side, low side, switches.
fn poles(a: u32, b: u32, ids: [u32; 5], reversal: Option<&str>, names: [&'static str; 3]) -> Rating {
    let pole = |x: u32| -> Option<(Option<bool>, bool)> {
        let i = ids.iter().position(|v| *v == x)?;
        Some(match i { 0 => (Some(false), true), 1 => (Some(false), false), 2 => (None, false), 3 => (Some(true), false), _ => (Some(true), true) })
    };
    let ((a_side, a_always), (b_side, b_always)) = (pole(a)?, pole(b)?);
    let name = |side: Option<bool>| match side { Some(true) => names[0], Some(false) => names[1], None => names[2] };
    let Some(a_side) = a_side else { return say(2, name(b_side)) }; // a switch loves everyone
    if b_side.is_none() {
        return say(if a_always { 1 } else { 2 }, names[2]);
    }
    if b_side != Some(a_side) {
        return say(2, name(b_side));
    }
    match reversal {
        Some("fave") => return say(2, "role reversal"),
        Some("yes") => return Some((2, "likes", "role reversal")),
        _ => {}
    }
    say(if a_always && b_always { -2 } else { -1 }, name(b_side))
}

pub fn dom_sub(a: &Value, a_kinks: &Choices, b: &Value) -> Rating {
    let reversal = a_kinks.get(&ROLE_REVERSAL).map(String::as_str);
    poles(tag(a, 15)?, tag(b, 15)?, [7, 8, 9, 10, 11], reversal, ["dominants", "submissives", "switches (role)"])
}

pub fn position(a: &Value, b: &Value) -> Rating {
    poles(tag(a, 41)?, tag(b, 41)?, [85, 86, 91, 87, 88], None, ["tops", "bottoms", "switches (position)"])
}

/// Post length (24), symmetric: neighbours match, two steps apart weak mismatch, further mismatch.
/// 63 is no preference.
pub fn post_length(a: &Value, b: &Value) -> Rating {
    const ORDER: [u32; 6] = [26, 27, 28, 60, 61, 62];
    let at = |d: &Value| ORDER.iter().position(|x| Some(*x) == tag(d, 24));
    let d = at(a)?.abs_diff(at(b)?);
    match d {
        0 | 1 => say(2, "similar post lengths"),
        2 => say(-1, "different post lengths"),
        _ => say(-2, "very different post lengths"),
    }
}

fn worse(you: Rating, they: Rating, both: bool) -> Option<Value> {
    let reason = |side: &str, r: Rating| r.map(|(_, verb, what)| json!({ "side": side, "verb": verb, "what": what }));
    let level = you.into_iter().chain(they).map(|r| r.0).min()?;
    let reasons: Vec<Value> = if both { vec![reason("both", you)] } else { vec![reason("you", you), reason("they", they)] }.into_iter().flatten().collect();
    Some(json!({ "level": LEVELS[(level + 2) as usize], "reasons": reasons }))
}

pub fn rows(you: &Value, them: &Value, you_kinks: &Choices, them_kinks: &Choices) -> Value {
    let mut out = serde_json::Map::new();
    let mut put = |id: u32, v: Option<Value>| {
        if let Some(v) = v {
            out.insert(id.to_string(), v);
        }
    };
    put(3, worse(gender(you, you_kinks, them), gender(them, them_kinks, you), false));
    put(2, worse(orientation(you, you_kinks, them), orientation(them, them_kinks, you), false));
    put(15, worse(dom_sub(you, you_kinks, them), dom_sub(them, them_kinks, you), false));
    put(41, worse(position(you, them), position(them, you), false));
    put(24, worse(post_length(you, them), None, true));
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(tags: &[(u32, u32)]) -> Value {
        json!({ "infotags": tags.iter().map(|(k, v)| (k.to_string(), json!(v.to_string()))).collect::<serde_json::Map<_, _>>() })
    }
    fn k(kinks: &[(u32, &str)]) -> Choices {
        kinks.iter().map(|(i, v)| (*i, v.to_string())).collect()
    }
    fn lv(r: Rating) -> Level {
        r.map_or(0, |r| r.0)
    }

    #[test]
    fn gender_kink_beats_orientation() {
        let (straight_man, woman) = (c(&[(3, MALE), (2, STRAIGHT)]), c(&[(3, FEMALE)]));
        assert_eq!(lv(orientation(&straight_man, &k(&[]), &woman)), 2);
        assert_eq!(lv(gender(&straight_man, &k(&[(554, "no")]), &woman)), -2);
        assert_eq!(lv(gender(&straight_man, &k(&[(554, "fave")]), &woman)), 2);
        assert_eq!(lv(gender(&straight_man, &k(&[(554, "maybe")]), &woman)), -1);
        assert_eq!(gender(&straight_man, &k(&[]), &woman), None);
    }

    #[test]
    fn gender_kink_decides_orientation_too() {
        let (man, shemale) = (c(&[(3, MALE), (2, STRAIGHT)]), c(&[(3, SHEMALE)]));
        assert_eq!(orientation(&man, &k(&[]), &shemale), None);
        assert_eq!(lv(orientation(&man, &k(&[(356, "fave")]), &shemale)), 2);
        assert_eq!(lv(orientation(&man, &k(&[(356, "no")]), &shemale)), -2);
        let r = rows(&man, &shemale, &k(&[(356, "fave")]), &k(&[(553, "fave")]));
        assert_eq!(r["2"]["level"], "fave");
        let r = rows(&man, &shemale, &k(&[(356, "fave")]), &k(&[(553, "no")]));
        assert_eq!(r["2"]["level"], "no");
    }

    #[test]
    fn non_binary_and_orientation() {
        let (man, herm) = (c(&[(3, MALE), (2, STRAIGHT)]), c(&[(3, HERM)]));
        assert_eq!(gender(&man, &k(&[]), &herm), None);
        assert_eq!(lv(gender(&man, &k(&[(NONBINARY, "yes")]), &herm)), 1);
        assert_eq!(lv(gender(&man, &k(&[(132, "fave")]), &herm)), 2);
        // A herm is neutral to orientation, whatever kinks they list.
        assert_eq!(orientation(&man, &k(&[]), &herm), None);
        let gay_woman = c(&[(3, FEMALE), (2, GAY)]);
        assert_eq!(orientation(&gay_woman, &k(&[]), &herm), None);
        let r = rows(&gay_woman, &herm, &k(&[]), &k(&[(554, "fave"), (TRANSGENDERS, "yes")]));
        assert_eq!(r["2"]["level"], "fave");
        assert_eq!(r["2"]["reasons"].as_array().unwrap().len(), 1);
        assert_eq!(rows(&gay_woman, &herm, &k(&[]), &k(&[(TRANSGENDERS, "yes")])).get("2"), None);
        assert_eq!(orientation(&herm, &k(&[]), &gay_woman), None);
        let gay = c(&[(3, MALE), (2, GAY)]);
        assert_eq!(lv(orientation(&gay, &k(&[]), &c(&[(3, MALE)]))), 2);
        assert_eq!(lv(orientation(&gay, &k(&[]), &c(&[(3, FEMALE)]))), -2);
        let curious = c(&[(3, MALE), (2, BI_CURIOUS)]);
        assert_eq!(lv(orientation(&curious, &k(&[]), &c(&[(3, MALE)]))), 1);
        assert_eq!(lv(orientation(&c(&[(3, MALE), (2, STRAIGHT)]), &k(&[]), &c(&[(3, MALE)]))), -2);
    }

    #[test]
    fn orientation_by_sex() {
        let rate = |o, a, b| lv(orientation(&c(&[(3, a), (2, o)]), &k(&[]), &c(&[(3, b)])));
        for (o, same, opp) in [(STRAIGHT, -2, 2), (GAY, 2, -2), (BI, 2, 2), (BI_CURIOUS, 1, 2)] {
            assert_eq!((rate(o, MALE, MALE), rate(o, MALE, FEMALE)), (same, opp), "{o}");
        }
        assert_eq!((rate(BI_FEMALE, MALE, FEMALE), rate(BI_FEMALE, MALE, MALE)), (2, 1));
        assert_eq!((rate(BI_MALE, FEMALE, MALE), rate(BI_MALE, FEMALE, FEMALE)), (2, 1));
        assert_eq!(rate(GAY, HERM, HERM), 0);
    }

    #[test]
    fn missing_data_is_neutral() {
        let (empty, full) = (c(&[]), c(&[(3, MALE), (2, GAY), (15, 11), (41, 88), (24, 26)]));
        assert_eq!(rows(&empty, &full, &k(&[]), &k(&[])), json!({}));
        assert_eq!(orientation(&c(&[(3, MALE), (2, 127)]), &k(&[]), &full), None); // pansexual
        assert_eq!(gender(&full, &k(&[]), &c(&[(3, NO_GENDER)])), None);
        assert_eq!(post_length(&c(&[(24, 63)]), &full), None);
    }

    #[test]
    fn dom_sub_and_role_reversal() {
        let (dom, sub, sw, usual) = (c(&[(15, 11)]), c(&[(15, 7)]), c(&[(15, 9)]), c(&[(15, 10)]));
        assert_eq!(lv(dom_sub(&dom, &k(&[]), &sub)), 2);
        assert_eq!(lv(dom_sub(&dom, &k(&[]), &sw)), 1);
        assert_eq!(lv(dom_sub(&usual, &k(&[]), &sw)), 2);
        assert_eq!(lv(dom_sub(&dom, &k(&[]), &dom)), -2);
        assert_eq!(lv(dom_sub(&usual, &k(&[]), &dom)), -1);
        assert_eq!(lv(dom_sub(&dom, &k(&[(408, "yes")]), &dom)), 2);
        assert_eq!(dom_sub(&dom, &k(&[(408, "yes")]), &dom).unwrap().1, "likes");
        assert_eq!(lv(dom_sub(&sub, &k(&[(408, "fave")]), &sub)), 2);
        assert_eq!(lv(dom_sub(&sub, &k(&[(408, "maybe")]), &sub)), -2);
        assert_eq!(lv(dom_sub(&sw, &k(&[]), &dom)), 2);
    }

    #[test]
    fn position_has_no_role_reversal() {
        let (top, bottom, sw) = (c(&[(41, 88)]), c(&[(41, 86)]), c(&[(41, 91)]));
        assert_eq!(lv(position(&top, &bottom)), 2);
        assert_eq!(lv(position(&top, &top)), -2);
        assert_eq!(lv(position(&bottom, &bottom)), -1);
        assert_eq!(lv(position(&top, &sw)), 1);
    }

    #[test]
    fn post_length_by_distance() {
        let at = |id| c(&[(24, id)]);
        assert_eq!(lv(post_length(&at(28), &at(28))), 2);
        assert_eq!(lv(post_length(&at(28), &at(60))), 2);
        assert_eq!(lv(post_length(&at(62), &at(61))), 2);
        assert_eq!(lv(post_length(&at(26), &at(28))), -1);
        assert_eq!(lv(post_length(&at(60), &at(26))), -2);
        assert_eq!(lv(post_length(&at(26), &at(62))), -2);
    }

    #[test]
    fn rows_show_the_worse_direction() {
        let (a, b) = (c(&[(15, 11)]), c(&[(15, 9)]));
        let r = rows(&a, &b, &k(&[]), &k(&[]));
        assert_eq!(r["15"]["level"], "yes");
        assert_eq!(r["15"]["reasons"].as_array().unwrap().len(), 2);
        assert_eq!(r["15"]["reasons"][0]["side"], "you");
    }
}
