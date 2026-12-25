use fastrand::Rng;
use fcq_core::bbcode::{self, Context, Set};
use fcq_core::proto::Server;
use fcq_core::settings::CharacterData;
use fcq_core::state::State;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// The server's longest private message.
const LEN: usize = 50_000;
const SLOW: Duration = Duration::from_secs(1);
const UNITS: &[&str] = &[
    "]", "[", "=", " ", "\n", "a", "/", "b]", "[]", "[/", "[=", "[b", "[b=", "[b]", "[/b]", "[b][/b]", "[b][i]", "[/i]", "[B ]", "[ b]", "[x]", "[sub]", "[sup]", "[/sup]",
    "[s][sup]a", "[color=red]", "[color=red", "[color=x]", "[/color]", "[color=", "[url]", "[url=", "[/url]", "[url]x[/url]", "[url=https://a.b]", "[url=https://a.b]x[/url]", "[url]https://a.b[/url]",
    "https://a.b ", "https://a.b", "https://", "http:", "www.", "[noparse]", "[/noparse]", "[noparse][b]", "[spoiler]", "[/spoiler]", "[spoiler]a[/spoiler]", "[eicon]", "[eicon]a[/eicon]",
    "[eicon]a", "[/eicon]", "[icon]a[/icon]", "[user]a[/user]", "[user]", "[session=a]b[/session]", "[session=", "[channel]a[/channel]", "[sub][eicon]a[/eicon]", "[sub][url]", "[hr]", "[collapse=", "[collapse=a]",
    "[/collapse]", "[collapse]a[/collapse]", "[quote]", "[/quote]", "[center]", "[indent]", "[heading]", "[img=1]a[/img]", "[img=1]", "[/", "\u{fffc}", "\u{336}", "𝐇", "é", "😀", "&amp;", "<", "\r", "\0", "/me ",
];

fn read(text: &str, from: usize, to: usize) -> Duration {
    let cx = Context { fancy: true, ..Context::default() };
    let start = Instant::now();
    bbcode::chat(text, &cx);
    bbcode::plain(text);
    bbcode::chat_source(text, &cx, from, to);
    bbcode::blocks(&bbcode::parse(text, Set::Profile, &|_| true, 0), &cx);
    start.elapsed()
}

fn random(rng: &mut Rng, max: usize) -> String {
    let units: Vec<&str> = (0..rng.usize(1..12)).map(|_| UNITS[rng.usize(..UNITS.len())]).collect();
    (0..rng.usize(0..max)).map(|_| units[rng.usize(..units.len())]).collect()
}

#[test]
fn long_messages_dont_freeze() {
    let fill = |unit: &str, len: usize| unit.repeat(len / unit.len());
    let slow = |name: &str, text: String| {
        let took = read(&text, LEN / 4, LEN / 2);
        assert!(took < SLOW, "{name}: {took:?}");
    };
    for a in UNITS {
        slow(a, fill(a, LEN));
        for b in ["]", "[/b]", "[url]"] {
            slow(&format!("{a} then {b}"), fill(a, LEN / 2) + &fill(b, LEN / 2));
        }
    }
}

#[test]
fn random_text_is_read() {
    let mut rng = Rng::with_seed(1);
    for _ in 0..20_000 {
        let text = random(&mut rng, 40);
        let len = text.encode_utf16().count();
        let (from, to) = (rng.usize(0..=len), rng.usize(0..=len));
        read(&text, from, to);
        bbcode::analyze(&text, Some((from.min(to), to)), &Context::default());
    }
}

#[test]
fn random_server_messages_are_read() {
    let mut rng = Rng::with_seed(1);
    let mut state = State::new("Me", CharacterData::default());
    let (mut read, mut refused) = (0, 0);
    for now in 0..60_000 {
        let text = random(&mut rng, 8);
        let name = [&text, "Me", "me", "Ann", "Bob", "", "É"][rng.usize(..7)];
        let channel = [&text, "ADH-1", "adh-1", "Frontpage", ""][rng.usize(..5)];
        let n = [i64::MIN, -1, 0, 1, 14, 18, i64::MAX][rng.usize(..7)];
        let mut v = json!({
            "character": name, "message": text, "channel": channel, "title": text, "name": name, "sender": name, "operator": name,
            "description": text, "statusmsg": text, "status": (["online", "idle", "typing", "clear", &text])[rng.usize(..5)],
            "identity": name, "gender": text, "mode": (["both", "ads", "chat", &text])[rng.usize(..4)], "ops": [name], "oplist": ([json!([]), json!([name, "Ann"])])[rng.usize(..2)],
            "users": [{ "identity": name }, { "identity": "Ann" }], "channels": [{ "name": channel, "title": text, "characters": 0 }], "characters": [name, "Ann"],
            "type": (["trackadd", "trackrem", "friendadd", "friendremove", "note", "friendrequest", "bugreport", "helpdeskreply", "dice", "bottle", &text])[rng.usize(..11)],
            "action": (["init", "add", "delete", "report", &text])[rng.usize(..5)], "id": n, "subject": text, "target": name, "recipient": name, "rolls": [text], "results": [n, 1], "endresult": n,
            "number": n.clamp(-1, 18), "length": 5, "count": 5, "variable": "permissions", "value": n,
        });
        let code = ["ADL", "AOP", "BRO", "CBU", "CDS", "CHA", "CIU", "CKU", "COL", "CTU", "DOP", "ERR", "FKS", "FLN", "ICH", "IGN", "JCH", "LCH", "LIS", "LRP", "MSG", "NLN", "ORS", "PRI", "RLL", "RMO", "RTB", "SFC", "STA", "SYS", "TPN", "UPT", "VAR", "ZZZ"][rng.usize(..34)];
        match code {
            "JCH" => v["character"] = json!({ "identity": name }),
            "LIS" => v["characters"] = json!([[name, text, "online", text]]),
            _ => {}
        }
        if rng.u8(..20) == 0 {
            let keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
            v[&keys[rng.usize(..keys.len())]] = Value::Null;
        }
        match Server::parse(&format!("{code} {v}")) {
            Ok(message) => {
                state.apply(message, now);
                read += 1;
            }
            Err(_) => refused += 1,
        }
    }
    assert!(read > refused * 10, "{read} read, {refused} refused");
}
