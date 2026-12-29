//! Fake F-List for development: ticket + JSON API on :8722, chat on :8723.
//! ```sh
//! cargo run -p fcq-core --example mock_chat &
//! FCQ_SITE=http://127.0.0.1:8722/ FCQ_HOST=ws://127.0.0.1:8723 FCQ_STATIC=http://127.0.0.1:8722/static/ \
//!     FCQ_DEV_LOGIN=tester:pw:Tester cargo run -p fcq
//! ```
//! `FCQ_EICONS=http://127.0.0.1:8722/eicons/` serves a small eicon list. Images under `/static/`
//! come from `$FCQ_MOCK_ASSETS` (default `tests/assets`): `e0.gif`..`e3.gif` for every
//! eicon (`short.gif` for names starting short, names starting gone are missing, flaky the first
//! time, svg an SVG), `wide.png` for inline images, `avatar.png` for the rest.
//! `FCQ_MOCK_LOAD=1` plays a busy server, for benchmarks (see [`load`]). Leave parts out with
//! e.g. `FCQ_MOCK_LOAD=no-eicons,no-status`: `no-eicons`, `no-status`, `no-chat` (no new messages
//! or ads once buffers are full), `no-joins`. `heavy` adds [`load::ROOMS`] joined channels and
//! [`load::PMS`] PMs per connection, and offers `Bench A`, `Bench B`, `Bench C`.
//! `FCQ_MOCK_DROP=1` cuts every connection after two seconds.

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const PEOPLE: &[(&str, &str, &str, &str)] = &[
    ("Bestie", "Female", "looking", "Up for [b]anything[/b]! [eicon]wave[/eicon]"),
    ("Friendly Fox", "Male", "online", ""),
    ("Grumpy Cat", "Cunt-boy", "busy", "Writing"),
    ("Herm Hero", "Herm", "away", "brb"),
    ("Taur Tom", "Male-Herm", "online", ""),
    ("Shy One", "Shemale", "dnd", "Do not disturb"),
    ("Tran Tess", "Transgender", "idle", ""),
    ("Nobody", "None", "online", "My pic: [url=http://127.0.0.1:8722/media/pic.png]here[/url]"),
];

const LINES: &[&str] = &[
    "Hello everyone!",
    "/me waves at the room, [i]very[/i] happily.",
    "Anyone up for a scene? &lt;3",
    "That's [b]bold[/b] of you to say.",
    "Tester, are you around?",
    "Cake is a lie.",
    // Regression: these crashed early builds (multi-byte chars near the /warn check).
    "1234\u{3164}fancy spacing",
    "\u{3164}\u{3164} 😀 emoji first",
    "/warn😀 stop that",
    "[eicon]wave[/eicon] hi [b][color=yellow]there[/color][/b] [eicon]dance[/eicon] and more words to wrap the line around [eicon]spin[/eicon]",
    "check https://example.com/page and [url=https://example.org/x]this site[/url] or [url=ftp://files.example.net/a]ftp[/url]",
    "[spoiler]the butler did it[/spoiler] [sup]up[/sup] [sub]down[/sub] [s]struck[/s] [u]under[/u] [i]slanted[/i]",
    "[user]Bestie[/user] [icon]Friendly Fox[/icon] [session=Cozy Corner]ADH-0123456789abcdef0123[/session] [channel]Development[/channel] [channel]Frontpage[/channel] and [user]Nobody[/user], who has no gender, and [user]Stranger[/user], who isn't online",
    "[noparse][b]not bold[/b][/noparse] [color=purple]purple[/color] [color=nope]bad color[/color] [big]big[/big]",
    "on dark themes [color=black]black text glows[/color] a little; [b][color=black]bold black[/color][/b] too",
    "[b]𝓕𝓪𝓷𝓬𝔂[/b] 𝕗𝕠𝕟𝕥𝕤: 𝐁𝐨𝐥𝐝, ｆｕｌｌｗｉｄｔｈ, ⓒⓘⓡⓒⓛⓔⓓ, ꜱᴍᴀʟʟ ᴄᴀᴘꜱ, ᵗⁱⁿʸ; but café, Привет, 日本語 and 😀 stay",
    "previews: http://127.0.0.1:8722/media/pic.png and [url=http://127.0.0.1:8722/media/page.html]a video page[/url] and http://127.0.0.1:8722/media/missing.png",
];

/// Benchmark load: a busy evening, seeded so every run gets the same traffic.
mod load {
    use serde_json::{Value, json};
    use std::sync::LazyLock;

    static OFF: LazyLock<String> = LazyLock::new(|| std::env::var("FCQ_MOCK_LOAD").unwrap_or_default());

    pub fn off(part: &str) -> bool {
        OFF.split(',').any(|k| k.strip_prefix("no-") == Some(part))
    }

    pub fn heavy() -> bool {
        OFF.split(',').any(|k| k == "heavy")
    }

    pub const ONLINE: usize = 6000;
    pub const ROOMS: usize = 12;
    pub const PMS: usize = 6;
    pub const CHANNELS: [(&str, &str, usize); 2] = [("Frontpage", "both", 1500), ("Looking for RP", "ads", 1000)];
    pub const TICK_MS: u64 = 125;

    const GENDERS: [&str; 8] = ["Male", "Female", "Transgender", "Herm", "Shemale", "Male-Herm", "Cunt-boy", "None"];
    const STATUSES: [&str; 5] = ["online", "looking", "away", "busy", "dnd"];
    const WORDS: [&str; 40] = [
        "the", "a", "and", "scene", "looking", "for", "partner", "tonight", "story", "long", "term", "fun", "quiet", "tavern", "forest",
        "city", "magic", "dragon", "knight", "rogue", "slow", "burn", "plot", "heavy", "light", "hearted", "anyone", "around", "maybe",
        "later", "coffee", "rain", "adventure", "mystery", "detailed", "posts", "paragraphs", "welcome", "friends", "hello",
    ];
    const EICONS: [&str; 12] = ["wave", "dance", "spin", "hug", "heart", "blush", "wink", "nod", "sparkle", "coffee", "rain", "star"];
    const COLORS: [&str; 6] = ["red", "blue", "green", "yellow", "pink", "purple"];

    pub fn name(i: usize) -> String {
        format!("Load {i:04}")
    }

    pub fn lis() -> Vec<String> {
        let all: Vec<Value> = (0..ONLINE)
            .map(|i| json!([name(i), GENDERS[i % GENDERS.len()], STATUSES[i % 2], if i % 3 == 0 { format!("[b]Status[/b] of {}", name(i)) } else { String::new() }]))
            .collect();
        all.chunks(100).map(|c| format!("LIS {}", json!({ "characters": c }))).collect()
    }

    pub fn members(channel: usize) -> std::ops::Range<usize> {
        let size = CHANNELS[channel].2;
        channel * 500..channel * 500 + size
    }

    fn sentence(rng: &mut fastrand::Rng, words: std::ops::Range<usize>) -> String {
        let n = rng.usize(words);
        (0..n).map(|_| WORDS[rng.usize(..WORDS.len())]).collect::<Vec<_>>().join(" ")
    }

    fn eicons(rng: &mut fastrand::Rng, count: std::ops::Range<usize>) -> String {
        let n = if off("eicons") { 0 } else { rng.usize(count) };
        (0..n).map(|_| format!("[eicon]{}[/eicon]", EICONS[rng.usize(..EICONS.len())])).collect()
    }

    pub fn message(rng: &mut fastrand::Rng) -> String {
        match rng.u8(0..10) {
            0..=4 => sentence(rng, 3..25),
            5 | 6 => format!("[b]{}[/b] [color={}]{}[/color] https://example.com/{}", sentence(rng, 1..4), COLORS[rng.usize(..COLORS.len())], sentence(rng, 3..12), rng.u32(..)),
            7 => format!("{} {}", sentence(rng, 2..10), eicons(rng, 1..4)),
            8 => format!("[icon]{}[/icon] {}", name(rng.usize(..ONLINE)), sentence(rng, 2..10)),
            _ => (0..rng.usize(3..7)).map(|_| sentence(rng, 8..20)).collect::<Vec<_>>().join(". "),
        }
    }

    pub fn ad(rng: &mut fastrand::Rng) -> String {
        let lines = rng.usize(3..13);
        let mut ad = format!("[color={}][b]{}[/b][/color]", COLORS[rng.usize(..COLORS.len())], sentence(rng, 2..6));
        for _ in 0..lines {
            ad.push('\n');
            ad.push_str(&sentence(rng, 4..14));
        }
        if rng.u8(0..3) == 0 {
            ad.push('\n');
            ad.push_str(&eicons(rng, 2..7));
        }
        ad
    }

    pub fn channel_list(rng: &mut fastrand::Rng, rooms: bool) -> String {
        let list: Vec<Value> = if rooms {
            (0..1500)
                .map(|i| json!({"name": format!("ADH-{i:020x}"), "title": format!("{} &amp; {} {i}", WORDS[i % WORDS.len()], WORDS[i * 7 % WORDS.len()]), "characters": 400 / (i % 200 + 1) + rng.usize(..5)}))
                .collect()
        } else {
            let modes = ["both", "chat", "ads"];
            (0..100).map(|i| json!({"name": format!("Official {i:03}"), "mode": modes[i % 3], "characters": 3000 / (i + 1) + rng.usize(..20)})).collect()
        };
        format!("{} {}", if rooms { "ORS" } else { "CHA" }, json!({ "channels": list }))
    }

    pub fn status(rng: &mut fastrand::Rng) -> String {
        let i = rng.usize(..ONLINE);
        format!("STA {}", json!({"character": name(i), "status": STATUSES[rng.usize(..STATUSES.len())], "statusmsg": if rng.bool() { sentence(rng, 2..8) } else { String::new() }}))
    }
}

#[tokio::main]
async fn main() {
    tokio::spawn(http());
    let ws = TcpListener::bind("127.0.0.1:8723").await.unwrap();
    println!("mock chat on ws://127.0.0.1:8723, site on http://127.0.0.1:8722/");
    loop {
        let (sock, _) = ws.accept().await.unwrap();
        tokio::spawn(async move {
            if let Ok(ws) = tokio_tungstenite::accept_async(sock).await {
                session(ws).await;
            }
        });
    }
}

async fn http() {
    let listener = TcpListener::bind("127.0.0.1:8722").await.unwrap();
    loop {
        let (mut sock, _) = listener.accept().await.unwrap();
        tokio::spawn(async move {
            let (method, path, form, referer, range) = read_request(&mut sock).await;
            let path = path.as_str();
            let agent = referer.split_once("ua=").map_or("", |(_, a)| a);
            if !path.starts_with("/media/") {
                println!("agent {agent:?} {path}");
            }
            if let Some(rest) = path.strip_prefix("/static/") {
                let assets = std::env::var("FCQ_MOCK_ASSETS").unwrap_or_else(|_| "tests/assets".into());
                static FLAKY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if rest.starts_with("eicon/gone") || rest.starts_with("eicon/flaky") && !FLAKY.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").await;
                    return;
                }
                if rest == "huge.png" {
                    let _ = sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: image/png\r\nconnection: close\r\n\r\n\x89PNG").await;
                    let (chunk, mut sent) = (vec![0u8; 1 << 20], 0);
                    while sent < 128 && sock.write_all(&chunk).await.is_ok() {
                        sent += 1;
                    }
                    println!("huge sent {sent} MB");
                    return;
                }
                let (file, ctype) = if rest.starts_with("eicon/") && rest.ends_with(".gif") {
                    if rest.starts_with("eicon/slow") {
                        tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
                    }
                    (if rest.starts_with("eicon/short") { "short.gif".to_string() } else if rest.starts_with("eicon/svg") { "square.svg".to_string() } else { format!("e{}.gif", rest.len() % 4) }, "image/gif")
                } else if rest.starts_with("charinline/") {
                    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                    (if rest.contains("/ff/") { "avatar.png" } else { "wide.png" }.to_string(), "image/png")
                } else if rest.ends_with(".gif") {
                    ("e0.gif".to_string(), "image/gif")
                } else {
                    ("avatar.png".to_string(), "image/png")
                };
                let bytes = std::fs::read(format!("{assets}/{file}")).unwrap_or_default();
                let head = format!("HTTP/1.1 200 OK\r\ncontent-type: {ctype}\r\ncontent-length: {}\r\ncache-control: max-age=3600\r\nconnection: close\r\n\r\n", bytes.len());
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(&bytes).await;
                return;
            }
            if path.starts_with("/hang/") {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                return;
            }
            if path == "/media/short" {
                let _ = sock.write_all(b"HTTP/1.1 302 Found\r\nlocation: http://localhost:8722/media/pic.png\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").await;
                return;
            }
            if path.starts_with("/media/page/") || path.starts_with("/media/signed/") {
                static PAGES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                let file = path.split('?').next().unwrap_or(path).rsplit('/').next().unwrap_or("");
                let answer = if path.starts_with(&format!("/media/signed/{}/", PAGES.load(std::sync::atomic::Ordering::Relaxed))) {
                    format!("HTTP/1.1 302 Found\r\nlocation: /media/{file}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                } else if path.starts_with("/media/signed/") {
                    format!("HTTP/1.1 302 Found\r\nlocation: /media/page/{file}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                } else {
                    let n = if method == "HEAD" { 0 } else { PAGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1 };
                    println!("page {path} signed {n}");
                    format!("HTTP/1.1 200 OK\r\ncontent-type: text/html\r\nconnection: close\r\n\r\n<a href=\"/media/signed/{n}/{file}\">Download</a>")
                };
                let _ = sock.write_all(answer.as_bytes()).await;
                return;
            }
            if let Some(file) = path.strip_prefix("/media/") {
                println!("media {method} {path} referer={referer:?} range={range:?}");
                // `FCQ_PREVIEW_LOCAL=1` lets previews hit loopback.
                let assets = std::env::var("FCQ_MOCK_ASSETS").unwrap_or_else(|_| "tests/assets".into());
                let ctype = match file.rsplit('.').next() {
                    Some("png") => "image/png",
                    Some("gif") => "image/gif",
                    Some("mp4") => "video/mp4",
                    Some("m4a") => "audio/mp4",
                    Some("html") => "text/html",
                    _ => "application/octet-stream",
                };
                let bytes = if file.contains('/') || file.contains("..") { Vec::new() } else { std::fs::read(format!("{assets}/{}", if file.starts_with("slow") { "e0.gif" } else { file })).unwrap_or_default() };
                let range = range.strip_prefix("bytes=").and_then(|r| r.split_once('-')).and_then(|(a, b)| {
                    let start: usize = a.parse().ok()?;
                    let end = b.parse::<usize>().unwrap_or(bytes.len().saturating_sub(1)).min(bytes.len().saturating_sub(1));
                    (start <= end).then_some((start, end))
                });
                let (status, body, extra) = match range {
                    _ if bytes.is_empty() => ("404 Not Found", &bytes[..], String::new()),
                    Some((a, b)) => ("206 Partial Content", &bytes[a..=b], format!("content-range: bytes {a}-{b}/{}\r\n", bytes.len())),
                    None => ("200 OK", &bytes[..], String::new()),
                };
                let head = format!("HTTP/1.1 {status}\r\ncontent-type: {ctype}\r\ncontent-length: {}\r\naccept-ranges: bytes\r\n{extra}connection: close\r\n\r\n", body.len());
                let _ = sock.write_all(head.as_bytes()).await;
                if method != "HEAD" {
                    if file.starts_with("slow") {
                        let _ = sock.write_all(&body[..body.len() / 2]).await;
                        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    }
                    let _ = sock.write_all(body).await;
                }
                return;
            }
            if let Some(rest) = path.strip_prefix("/eicons/") {
                let text = if rest == "base.doc" {
                    let mut t = String::from("# Mock eicon list\n# As Of: 1000\n");
                    for name in ["wave", "dance", "spin", "wavey", "catwave", "hug", "blush", "heart", "cake", "rain"] {
                        t.push_str(&format!("{name}\tx\n"));
                    }
                    t
                } else {
                    "# As Of: 2000\n+\tnewwave\n-\train\n".to_string()
                };
                let head = format!("HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", text.len());
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(text.as_bytes()).await;
                return;
            }
            let body: Value = if path.ends_with("getApiTicket.php") {
                json!({"error": "", "ticket": "mock-ticket", "characters": if load::heavy() { json!({"Bench A": 1, "Bench B": 2, "Bench C": 3}) } else { json!({"Tester": 1, "Alt Character": 2}) }, "default_character": 1})
            } else if path.ends_with("bookmark-list.php") {
                json!({"error": "", "characters": ["Friendly Fox"]})
            } else if path.ends_with("character-friend-list.php") {
                json!({"error": "", "name": "Tester",
                    "existing": [{"id": 5, "source": {"id": 1, "name": "Tester"}, "target": {"id": 77, "name": form.get("id").cloned().unwrap_or_default()}, "createdAt": 1600000000}],
                    "pending": [], "incoming": [{"id": 9, "source": {"id": 78, "name": "Someone Else"}, "target": {"id": 2, "name": "Alt Character"}, "createdAt": 1700000000}]})
            } else if path.ends_with("friend-list.php") {
                json!({"error": "", "friends": [{"source": "Tester", "dest": "Bestie", "last_online": 0}]})
            } else if path.ends_with("/releases/latest") {
                json!({"tag_name": "v99.0.0", "html_url": "http://127.0.0.1:8722/release"})
            } else if path.ends_with("mapping-list.php") {
                mapping()
            } else if path.ends_with("character-data.php") {
                profile(form.get("name").map_or("Nobody", String::as_str))
            } else if path.ends_with("character-guestbook.php") {
                let page: u32 = form.get("page").and_then(|p| p.parse().ok()).unwrap_or(0);
                json!({"error": "", "nextPage": page < 1, "posts": (0..3).map(|i| json!({
                    "id": page * 10 + i, "character": {"id": 50 + i, "name": PEOPLE[(i as usize) % PEOPLE.len()].0},
                    "approved": true, "private": i == 2, "postedAt": 1700000000 + i * 3600,
                    "message": format!("Guestbook post {} on page {page}: [b]lovely[/b] profile! [eicon]heart[/eicon]{}", i + 1, if i == 1 { "[collapse=More]Hidden[/collapse]" } else { "" }),
                    "reply": if i == 0 { Value::from("Thank you!") } else { Value::Null }, "canEdit": false})).collect::<Vec<_>>()})
            } else if path.ends_with("character-friends.php") {
                json!({"error": "", "friends": [{"id": 3, "name": "Bestie"}, {"id": 4, "name": "Friendly Fox"}, {"id": 6, "name": "Grumpy Cat"}]})
            } else if path.ends_with("report-submit.php") {
                println!("report: {} log bytes from {:?} about {:?}", form.get("log").map_or(0, String::len), form.get("character"), form.get("reportUser"));
                json!({"error": "", "log_id": 4242})
            } else if path.ends_with("character-memo-save.php") {
                json!({"error": "", "note": form.get("note").cloned().unwrap_or_default()})
            } else if ["bookmark-add.php", "bookmark-remove.php", "request-send2.php", "request-accept.php", "request-cancel.php", "request-deny.php", "friend-remove.php"].iter().any(|e| path.ends_with(e)) {
                println!("{path} {form:?}");
                json!({"error": ""})
            } else {
                json!({"error": "Unknown endpoint."})
            };
            let body = body.to_string();
            let resp = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            let _ = sock.write_all(resp.as_bytes()).await;
        });
    }
}

async fn read_request(sock: &mut tokio::net::TcpStream) -> (String, String, std::collections::HashMap<String, String>, String, String) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        let Ok(n) = sock.read(&mut chunk).await else { return ("GET".into(), "/".into(), Default::default(), String::new(), String::new()) };
        if n == 0 {
            break buf.len();
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end.min(buf.len())]).to_string();
    let len: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))).unwrap_or(0);
    while buf.len() < head_end + len {
        match sock.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let body = String::from_utf8_lossy(&buf[head_end.min(buf.len())..]).to_string();
    let decode = |s: &str| {
        let s = s.replace('+', " ");
        let mut out = Vec::new();
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%'
                && let Some(Ok(v)) = s.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16))
            {
                out.push(v);
                i += 3;
                continue;
            }
            out.push(b[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).to_string()
    };
    let form = body.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (decode(k), decode(v))).collect();
    let header = |name: &str| head.lines().find_map(|l| l.to_lowercase().starts_with(name).then(|| l[name.len()..].trim().to_string())).unwrap_or_default();
    let referer = format!("{} ua={}", header("referer:"), header("user-agent:").chars().take(24).collect::<String>());
    let range = header("range:");
    let mut parts = head.split(' ');
    (parts.next().unwrap_or("GET").to_string(), parts.next().unwrap_or("/").to_string(), form, referer, range)
}

fn mapping() -> Value {
    json!({"error": "",
        "kink_groups": [{"id": "1", "name": "Gentle"}, {"id": "2", "name": "Rough"}, {"id": "3", "name": "Settings"}],
        "kinks": [
            {"id": "1", "name": "Cuddling", "description": "Holding each other close.", "group_id": "1"},
            {"id": "2", "name": "Hand-holding", "description": "Fingers laced.", "group_id": "1"},
            {"id": "3", "name": "Kissing", "description": "Lips meet.", "group_id": "1"},
            {"id": "4", "name": "Wrestling", "description": "Playful grappling.", "group_id": "2"},
            {"id": "5", "name": "Pillow fights", "description": "Feathers everywhere.", "group_id": "2"},
            {"id": "6", "name": "Space stations", "description": "Orbital settings.", "group_id": "3"},
            {"id": "7", "name": "Haunted houses", "description": "Creaky floors &amp;amp; ghosts.", "group_id": "3"},
            {"id": "8", "name": "Tea parties", "description": "Pinkies out.", "group_id": "3"},
            {"id": "137", "name": "Giving gifts", "description": "Stand-in for a giving kink.", "group_id": "1"},
            {"id": "157", "name": "Receiving gifts", "description": "Stand-in for a receiving kink.", "group_id": "1"}],
        "infotag_groups": [{"id": "1", "name": "General details"}, {"id": "2", "name": "RPing preferences"}, {"id": "5", "name": "Contact details/Sites"}],
        "infotags": [
            {"id": "1", "name": "Age", "type": "text", "list": "", "group_id": "1"},
            {"id": "3", "name": "Gender", "type": "list", "list": "gender", "group_id": "1"},
            {"id": "2", "name": "Orientation", "type": "list", "list": "orientation", "group_id": "1"},
            {"id": "9", "name": "Species", "type": "text", "list": "", "group_id": "1"},
            {"id": "15", "name": "Dom/Sub Role", "type": "list", "list": "subdom", "group_id": "1"},
            {"id": "41", "name": "Position", "type": "list", "list": "position", "group_id": "1"},
            {"id": "24", "name": "Post Length", "type": "list", "list": "postlength", "group_id": "2"},
            {"id": "49", "name": "Language preference", "type": "list", "list": "language", "group_id": "2"},
            {"id": "60", "name": "Website", "type": "text", "list": "", "group_id": "5"}],
        "listitems": [
            {"id": "2", "name": "gender", "value": "Female"}, {"id": "1", "name": "gender", "value": "Male"},
            {"id": "6", "name": "orientation", "value": "Bisexual"}, {"id": "9", "name": "subdom", "value": "Switch"},
            {"id": "62", "name": "postlength", "value": "Multiple paragraphs"}, {"id": "50", "name": "language", "value": "English"},
            {"id": "32", "name": "gender", "value": "Herm"}, {"id": "5", "name": "orientation", "value": "Gay"},
            {"id": "4", "name": "orientation", "value": "Straight"}, {"id": "11", "name": "subdom", "value": "Always dominant"},
            {"id": "26", "name": "postlength", "value": "Very short"}, {"id": "28", "name": "postlength", "value": "Semi-paragraph"},
            {"id": "160", "name": "languagepreference", "value": "English"},
            {"id": "161", "name": "languagepreference", "value": "German"}, {"id": "70", "name": "furrypref", "value": "Furs and / or humans"},
            {"id": "88", "name": "position", "value": "Always top"}, {"id": "86", "name": "position", "value": "Usually bottom"}]})
}

fn profile(name: &str) -> Value {
    let collapsy = "[center][b]Welcome![/b]\nA profile laid out with collapses.[/center]\n[img=1]Inline above[/img]\n\n\
[collapse=Appearance]\nTall, green and [i]very[/i] fluffy.\nSecond line.\n[/collapse]\n\
[collapse=Personality]\nKind.\n[collapse=Nested]\nInside a collapse.\n[/collapse]\n[/collapse]\n\n\
[collapse=History]\nLong ago… [spoiler]a twist[/spoiler]\n[/collapse]\n\
Text after the collapses, some [color=black]in black[/color].";
    let eiconic = "[img=1]Inline above[/img]\nAfter the image, [color=black]black text[/color].\n\
[eicon]c1[/eicon][eicon]slowc2[/eicon][eicon]c3[/eicon][eicon]slowc4[/eicon]\n\
[collapse=More]\n[eicon]c5[/eicon][eicon]slowc6[/eicon]\n[/collapse]";
    let nested = "[center]\r\n[img=1]about[/img]\r\n[justify]Justified intro text that is long enough to wrap around the profile at least once, \
so that justification shows: more words, more words, more words, more words.[/justify][left] \r\n[collapse= ]\r\n\
[collapse=Special Mention][center]Centered inside a collapse inside left inside center.[/center]\r\n[icon]Bestie[/icon] - left text after it.[/collapse]\r\n\
[collapse=Stats][heading]Stats[/heading]\r\nS - 3\r\n[center][heading]Background[/heading][/center]Left text after a centered heading.[/collapse]\r\n\
[/collapse]\r\n[/left]\r\nCentered again after the left part.\r\n[img=2]small[/img]\r\n[justify]Justified words around a small inline image, long enough to wrap: \
more words, more words, more words [img=2]small[/img] and words after it, more words, more words.[/justify]\r\n[/center]\r\nLeft at the end.";
    let centered = "[center][color=white][b]Welcome to my page[/b]\n[img=1][/img]\n\
Some intro text that is long enough to wrap around the profile a couple of times, so the page scrolls and the collapses sit further down. \
More intro text, and then some more, because profiles like to talk.\n\nLikes:\nTea\nRain\nBooks\nLong walks\nQuiet rooms\n\n[eicon]wave[/eicon][eicon]dance[/eicon]\n\
[collapse=Appearance]\nTall, green and fluffy. [eicon]c1[/eicon]\n[img=1][/img]\n[/collapse]\n\
[collapse=Personality]\nKind.\nPatient.\nCurious.\n[/collapse]\n\
[collapse=History]\nA long story, told over several lines.\nLine two.\nLine three.\n[/collapse]\n[/color][/center]\n\
[indent][collapse=Notes]Indented notes.[/collapse][/indent]\nMore text after, [color=black]in black[/color].";
    let quirky = "[heading]Quirks[/heading]\n\
[center][color=pink]Pink[/color] [color=Pink]not a color[/color] [color=red][b]red bold[/b][/color] [color=black]black[/color][/center]\n\
Bad nesting: [b][i]bold italic?[/b][/i] then [u]fine[/u].\n\
Unclosed: [i]italic? [/u] and back to [b]bold[/b].\n\
[sub][s]struck?[/s][/sub] H[sub]2[/sub]O [big]big [b]bold[/b][/big] [small]small[/small] [B]not a tag[/B] [spoiler]no spoilers[/spoiler]\n\
[sub]A subscript line, gjpqy[/sub]\n[sup]A superscript line under it, ÉÅ[/sup]\nText with x[sup]2[/sup] after it.\n\
Emotes :cake: :heart: [url=https://example.com/a]titled[/url] [url]https://www.f-list.net/c/Bestie[/url] [url]example.com[/url] \
[user]Bestie[/user] [icon]Friendly Fox[/icon] [eicon]wave[/eicon][eicon]dance[/eicon]\n\
[img=1]Inline[/img]\n\
[img=2]Lewd[/img]\n\
[collapse=Appearance]\nTall.\n[collapse=Nested]Inside.[/collapse]\n[/collapse]\n\
[collapse=Personality]Kind. [eicon]c1[/eicon][/collapse]\n\
[quote]A quote holding a [collapse=Quoted]collapse in the text[/collapse][/quote]\n\
[indent]Indented [i]text[/i][/indent]\n\
[noparse][b]noparse[/b][/noparse]\n[hr]\n\
Stray closer [/b] stops it all: [b]not bold[/b]";
    let description = if name.eq_ignore_ascii_case("Quirky") { quirky.to_string() } else if name.eq_ignore_ascii_case("Collapsy") { collapsy.to_string() } else if name.eq_ignore_ascii_case("Eiconic") { eiconic.to_string() } else if name.eq_ignore_ascii_case("Centered") { centered.to_string() } else if name.eq_ignore_ascii_case("Nested") { nested.to_string() } else if name.eq_ignore_ascii_case("Fancy") { "[heading]𝓕𝓪𝓷𝓬𝔂 𝓗𝓮𝓪𝓭𝓲𝓷𝓰[/heading]𝐁𝐨𝐥𝐝, 𝔽𝕒𝕟𝕔𝕪, ｆｕｌｌｗｉｄｔｈ, ⓒⓘⓡⓒⓛⓔⓓ, ꜱᴍᴀʟʟ ᴄᴀᴘꜱ; but café, Привет, 日本語 and 😀 stay\n[collapse=𝕋𝕚𝕥𝕝𝕖]𝗦𝗮𝗻𝘀 𝗯𝗼𝗱𝘆[/collapse]".to_string() } else { format!("[heading][center]{name}[/center][/heading]\
[center][color=yellow]A wholly simulated character.[/color] [eicon]wave[/eicon][eicon]dance[/eicon][/center]\n\
[hr]\n\
[collapse=About me]I am a [b]test profile[/b] for fcq.\n[indent]Indented [i]text[/i] here.[/indent]\n[quote]A quoted line.[/quote][/collapse]\n\
[collapse=[hr]Stats[hr]]Strength: 3\nCharm: 9[/collapse]\n\
[row][col=1][b]Left column[/b]\nshort[/col][col=3][right]Right-aligned in a wide column[/right][/col][/row]\n\
[spoiler]A hidden twist.[/spoiler] [user]Bestie[/user] [icon]Friendly Fox[/icon] [url=https://example.com]a link[/url]\n\
[img=1]a wide inline image[/img]\n\
[small]small text[/small] [big]big text[/big] [sub]profile sub is small[/sub] [color=white]white[/color] [color=black]black[/color]") };
    let wide = name.eq_ignore_ascii_case("Wide");
    let long = "A".repeat(160);
    let description = if wide { format!("Text that wraps normally, and then a line that can't: {long}\n[row][col=1]One[/col][col=1]Two[/col][col=1]Three[/col][col=1]Four[/col][/row]") } else { description };
    let mut p = json!({"error": "", "id": 77, "name": name, "custom_title": if name.eq_ignore_ascii_case("Fancy") { "𝓢𝓲𝓶𝓾𝓵𝓪𝓽𝓲𝓸𝓷" } else { "Simulation &amp;amp; Test" }, "description": description,
        "views": 1234, "created_at": 1500000000, "updated_at": 1700000000, "timezone": 2, "is_self": name.eq_ignore_ascii_case("Tester"),
        "kinks": {"1": "fave", "2": "yes", "3": "maybe", "4": "no", "6": "yes", "7": "yes", "137": "fave"},
        "custom_kinks": {"500": {"name": "Cozy settings", "description": "Places that feel safe.", "choice": "fave", "children": [8, 6]},
                         "501": {"name": "Long walks", "description": "On simulated beaches.", "choice": "maybe", "children": []}},
        "infotags": {"1": "27", "3": "2", "2": "6", "9": "Synthetic fox", "15": "9", "24": "62", "49": "50", "60": "https://example.com/me"},
        "images": [{"image_id": "11", "extension": "gif", "description": "First"}, {"image_id": "12", "extension": "png", "description": ""}],
        "inlines": {"1": {"hash": "abcdef0123", "extension": "png", "nsfw": false}, "2": {"hash": "ffee001122", "extension": "png", "nsfw": true}},
        "settings": {"customs_first": true, "show_friends": true, "guestbook": true, "prevent_bookmarks": false},
        "badges": ["chanop"], "memo": {"id": 77, "memo": "Simulated memo text."},
        "character_list": [{"id": 78, "name": format!("{name} Alt")}],
        "current_user": {"inline_mode": if name.eq_ignore_ascii_case("Quirky") { 1 } else { 0 }, "animated_icons": true}});
    if name.eq_ignore_ascii_case("Tester") {
        for (k, v) in [("1", "30"), ("3", "1"), ("2", "4"), ("15", "11"), ("41", "88"), ("24", "26")] {
            p["infotags"][k] = json!(v);
        }
        p["kinks"]["554"] = json!("maybe");
    } else if name.eq_ignore_ascii_case("Bestie") {
        for (k, v) in [("15", "11"), ("41", "86"), ("24", "28")] {
            p["infotags"][k] = json!(v);
        }
    }
    if wide {
        p["kinks"] = json!({"1": "fave", "4": "no", "5": "no"});
        p["custom_kinks"] = json!({"500": {"name": long, "description": "A custom kink whose description is long enough to need wrapping in its column. ".repeat(3), "choice": "no", "children": []}});
        p["images"] = Value::Array((0..30).map(|i| json!({"image_id": (11 + i % 2).to_string(), "extension": "png", "description": format!("Image {i} with a description")})).collect());
    }
    p
}

async fn session(ws: tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>) {
    let (mut tx, mut rx) = ws.split();
    let mut me = String::new();
    let mut joined: Vec<String> = Vec::new();
    let busy = std::env::var_os("FCQ_MOCK_LOAD").is_some();
    let mut rng = fastrand::Rng::with_seed(7);
    let mut lists = fastrand::Rng::with_seed(8);
    let mut tick = tokio::time::interval(Duration::from_millis(if busy { load::TICK_MS } else { 2000 }));
    let mut n = 0usize;
    macro_rules! send {
        ($s:expr) => {
            if tx.send(Message::text($s)).await.is_err() {
                return;
            }
        };
    }
    loop {
        tokio::select! {
            frame = rx.next() => {
                let Some(Ok(Message::Text(t))) = frame else { return };
                let (code, payload) = t.split_at(3.min(t.len()));
                let v: Value = serde_json::from_str(payload.trim()).unwrap_or(Value::Null);
                match code {
                    "IDN" => {
                        me = v["character"].as_str().unwrap_or("Tester").to_string();
                        send!(json!({"character": me}).to_string().replace("{", "IDN {"));
                        for (k, val) in [("chat_max", 4096.0), ("priv_max", 50000.0), ("lfrp_max", 50000.0), ("lfrp_flood", 600.0), ("msg_flood", 0.5), ("permissions", 0.0)] {
                            send!(format!("VAR {}", json!({"variable": k, "value": val})));
                        }
                        send!(r#"HLO {"message":"Welcome. Running mock F-Chat."}"#.to_string());
                        send!(format!("CON {}", json!({"count": PEOPLE.len() + 1})));
                        let mut list: Vec<Value> = PEOPLE.iter().map(|(n, g, s, m)| json!([n, g, s, m])).collect();
                        list.push(json!([me, "Female", "online", ""]));
                        send!(format!("LIS {}", json!({"characters": list})));
                        if busy {
                            for frame in load::lis() {
                                send!(frame);
                            }
                        }
                        send!(r#"IGN {"action":"init","characters":[]}"#.to_string());
                        send!(r#"ADL {"ops":["Grumpy Cat"]}"#.to_string());
                        send!(format!("NLN {}", json!({"identity": me, "gender": "Female", "status": "online"})));
                        // Alt Character joins nothing: logging in as it after another leaves the
                        // tab in no channels.
                        if busy && me != "Alt Character" {
                            for (c, (ch, mode, _)) in load::CHANNELS.iter().enumerate() {
                                joined.push(ch.to_string());
                                send!(format!("JCH {}", json!({"channel": ch, "character": {"identity": me}, "title": ch})));
                                send!(format!("COL {}", json!({"channel": ch, "oplist": [load::name(c * 500)]})));
                                let mut users: Vec<Value> = load::members(c).map(|i| json!({"identity": load::name(i)})).collect();
                                users.push(json!({"identity": me}));
                                send!(format!("ICH {}", json!({"users": users, "channel": ch, "mode": mode})));
                                let wave = if load::off("eicons") { "" } else { "[eicon]wave[/eicon]" };
                                send!(format!("CDS {}", json!({"channel": ch, "description": format!("Welcome to [b]{ch}[/b]. {wave}\nBe nice.")})));
                            }
                            for k in 0..1200 {
                                let (ch, code, text) = match k {
                                    0..500 => ("Frontpage", "MSG", load::message(&mut rng)),
                                    500..700 => ("Frontpage", "LRP", load::ad(&mut rng)),
                                    _ => ("Looking for RP", "LRP", load::ad(&mut rng)),
                                };
                                let c = if ch == "Frontpage" { 0 } else { 1 };
                                let who = load::name(rng.usize(load::members(c)));
                                send!(format!("{code} {}", json!({"channel": ch, "character": who, "message": text})));
                            }
                            if load::heavy() {
                                for r in 0..load::ROOMS {
                                    let ch = format!("Room {:02}", r + 1);
                                    joined.push(ch.clone());
                                    send!(format!("JCH {}", json!({"channel": ch, "character": {"identity": me}, "title": ch})));
                                    let mut users: Vec<Value> = (r * 37..r * 37 + 300).map(|i| json!({"identity": load::name(i)})).collect();
                                    users.push(json!({"identity": me}));
                                    send!(format!("ICH {}", json!({"users": users, "channel": ch, "mode": "both"})));
                                    for _ in 0..150 {
                                        let who = load::name(rng.usize(r * 37..r * 37 + 300));
                                        send!(format!("MSG {}", json!({"channel": ch, "character": who, "message": load::message(&mut rng)})));
                                    }
                                }
                                for p in 0..load::PMS {
                                    let who = load::name(5000 + p);
                                    for _ in 0..10 {
                                        send!(format!("PRI {}", json!({"character": who, "message": load::message(&mut rng)})));
                                    }
                                }
                            }
                        }
                    }
                    "PIN" => {}
                    "CHA" | "ORS" if busy => send!(load::channel_list(&mut lists, code == "ORS")),
                    "CHA" => send!(format!("CHA {}", json!({"channels": [
                        {"name": "Frontpage", "mode": "both", "characters": 120},
                        {"name": "Looking for RP", "mode": "ads", "characters": 300},
                        {"name": "Development", "mode": "chat", "characters": 12}]}))),
                    "ORS" => send!(format!("ORS {}", json!({"channels": [
                        {"name": "ADH-0123456789abcdef0123", "title": "Cozy &amp; Quiet", "characters": 3},
                        {"name": "ADH-baadbaadbaadbaadbaad", "title": "&lt;img src=\"http://127.0.0.1:8999/room.png\"&gt; Trap", "characters": 1}]}))),
                    "JCH" => {
                        let ch = v["channel"].as_str().unwrap_or("Frontpage").to_string();
                        let title = if ch.starts_with("ADH-") { "Cozy &amp; Quiet".to_string() } else { ch.clone() };
                        joined.push(ch.clone());
                        send!(format!("JCH {}", json!({"channel": ch, "character": {"identity": me}, "title": title})));
                        send!(format!("COL {}", json!({"channel": ch, "oplist": ["Herm Hero", "Taur Tom"]})));
                        let mut users: Vec<Value> = PEOPLE.iter().map(|p| json!({"identity": p.0})).collect();
                        users.push(json!({"identity": me}));
                        let mode = if ch.eq_ignore_ascii_case("Looking for RP") { "ads" } else if ch.eq_ignore_ascii_case("Development") { "chat" } else { "both" };
                        send!(format!("ICH {}", json!({"users": users, "channel": ch, "mode": mode})));
                        let description = format!("Welcome to [b]{ch}[/b]. Be nice! [eicon]wave[/eicon]\nRules: [url=https://example.com/rules]read them[/url].\nLine three.\nLine four is hidden until expanded.");
                        send!(format!("CDS {}", json!({"channel": ch, "description": description})));
                        if ch.eq_ignore_ascii_case("Frontpage") {
                            for (k, line) in LINES.iter().filter(|l| l.contains('[')).enumerate() {
                                send!(format!("MSG {}", json!({"channel": ch, "character": PEOPLE[k % PEOPLE.len()].0, "message": line})));
                            }
                        }
                    }
                    "LCH" => {
                        let ch = v["channel"].as_str().unwrap_or_default().to_string();
                        joined.retain(|c| !c.eq_ignore_ascii_case(&ch));
                        send!(format!("LCH {}", json!({"channel": ch, "character": me})));
                    }
                    "STA" => {
                        println!("received STA {v}");
                        send!(format!("STA {}", json!({"status": v["status"], "character": me, "statusmsg": v["statusmsg"]})))
                    }
                    "UPT" => send!(format!("UPT {}", json!({"users": PEOPLE.len() + 1, "maxusers": PEOPLE.len() + 1, "channels": joined.len(), "starttime": 0, "time": 0, "accepted": 1, "startstring": "Sun Nov 22 00:00:00 2026"}))),
                    "FKS" => {
                        let kinks = v["kinks"].as_array().cloned().unwrap_or_default();
                        if kinks.iter().any(|k| k.as_u64() == Some(8)) {
                            send!(format!("ERR {}", json!({"number": 18, "message": "There were no search results."})));
                        } else {
                            send!(format!("FKS {}", json!({"characters": ["Shy One", "Bestie", "Grumpy Cat", "Nobody", "Taur Tom"], "kinks": kinks})));
                        }
                    }
                    "PRI" => {
                        let to = v["recipient"].as_str().unwrap_or_default().to_string();
                        send!(format!("TPN {}", json!({"character": to, "status": "typing"})));
                        tokio::time::sleep(Duration::from_millis(800)).await;
                        send!(format!("PRI {}", json!({"character": to, "message": format!("You said: {}", v["message"].as_str().unwrap_or_default())})));
                    }
                    "RLL" => {
                        let target = v["channel"].as_str().map(|c| ("channel", c.to_string())).unwrap_or(("recipient", v["recipient"].as_str().unwrap_or_default().to_string()));
                        let mut m = json!({"type": "dice", "message": "", "character": me, "rolls": [v["dice"]], "results": [4, 2], "endresult": 6});
                        m[target.0] = json!(target.1);
                        send!(format!("RLL {m}"));
                    }
                    _ => {}
                }
            }
            _ = tick.tick() => {
                n += 1;
                if n == 2 && std::env::var_os("FCQ_MOCK_DROP").is_some() {
                    return;
                }
                if busy {
                    if !load::off("status") {
                        send!(load::status(&mut rng));
                    }
                    if n.is_multiple_of(12) && !load::off("chat") {
                        let who = load::name(rng.usize(load::members(0)));
                        send!(format!("MSG {}", json!({"channel": "Frontpage", "character": who, "message": load::message(&mut rng)})));
                    }
                    for (every, ch, c) in [(40, "Frontpage", 0), (16, "Looking for RP", 1)] {
                        if n.is_multiple_of(every) && !load::off("chat") {
                            let who = load::name(rng.usize(load::members(c)));
                            send!(format!("LRP {}", json!({"channel": ch, "character": who, "message": load::ad(&mut rng)})));
                        }
                    }
                    if n.is_multiple_of(8) && !load::off("joins") {
                        let (c, i) = (n / 16 % 2, n / 32 % 50);
                        let (ch, who) = (load::CHANNELS[c].0, load::name(load::members(c).start + i));
                        let frame = if n.is_multiple_of(16) {
                            format!("LCH {}", json!({"channel": ch, "character": who}))
                        } else {
                            format!("JCH {}", json!({"channel": ch, "character": {"identity": who}, "title": ch}))
                        };
                        send!(frame);
                    }
                    if load::heavy() && n.is_multiple_of(4) && !load::off("chat") {
                        let r = n / 4 % load::ROOMS;
                        let who = load::name(rng.usize(r * 37..r * 37 + 300));
                        send!(format!("MSG {}", json!({"channel": format!("Room {:02}", r + 1), "character": who, "message": load::message(&mut rng)})));
                        if n.is_multiple_of(40) {
                            send!(format!("PRI {}", json!({"character": load::name(5000 + n / 40 % load::PMS), "message": load::message(&mut rng)})));
                        }
                    }
                    if n.is_multiple_of(240) {
                        send!("PIN".to_string());
                    }
                    continue;
                }
                if n.is_multiple_of(15) {
                    send!("PIN".to_string());
                }
                let (who, ..) = PEOPLE[n % PEOPLE.len()];
                if let Some(ch) = joined.get(n % joined.len().max(1)) {
                    if n.is_multiple_of(4) {
                        let more = if n.is_multiple_of(16) {
                            (2..=9).map(|k| if k >= 5 { format!("\nLine {k} [eicon]wave[/eicon][eicon]dance[/eicon]") } else { format!("\nLine {k} of a long ad.") }).collect()
                        } else if n.is_multiple_of(8) {
                            (2..=9).map(|k| format!("\nLine {k} of a long ad.")).collect()
                        } else {
                            String::new()
                        };
                        send!(format!("LRP {}", json!({"channel": ch, "character": who, "message": format!("[color=pink]Ad #{n}[/color] Looking for a long-term partner!{more}")})));
                    } else {
                        send!(format!("MSG {}", json!({"channel": ch, "character": who, "message": LINES[n % LINES.len()]})));
                    }
                }
                if n.is_multiple_of(3) {
                    let statuses = ["online", "looking", "away", "busy", "dnd"];
                    let (who, ..) = PEOPLE[(n / 3) % PEOPLE.len()];
                    send!(format!("STA {}", json!({"status": statuses[n % statuses.len()], "character": who, "statusmsg": format!("status #{n}")})));
                }
                if n.is_multiple_of(5) {
                    if n.is_multiple_of(10) {
                        send!(format!("NLN {}", json!({"identity": "Drifter", "gender": "Male", "status": "online"})));
                    }
                    for ch in &joined {
                        let frame = if n.is_multiple_of(10) {
                            format!("JCH {}", json!({"channel": ch, "character": {"identity": "Drifter"}, "title": ch}))
                        } else {
                            format!("LCH {}", json!({"channel": ch, "character": "Drifter"}))
                        };
                        send!(frame);
                    }
                }
                if n == 2 {
                    send!(format!("STA {}", json!({"status": "dnd", "character": "Shy One", "statusmsg": "<img src=\"http://127.0.0.1:8999/status.png\"> hi"})));
                    send!(format!("SYS {}", json!({"message": "<img src=\"http://127.0.0.1:8999/sys.png\"> notice"})));
                }
                if n == 4 || n == 6 {
                    let action = if n == 4 { "add" } else { "delete" };
                    send!(format!("IGN {}", json!({"action": action, "character": "Bestie"})));
                }
                if n == 2 && let Some(ch) = joined.first() {
                    send!(format!("MSG {}", json!({"channel": ch, "character": me, "message": "My own message, tinted a little."})));
                    send!(format!("LRP {}", json!({"channel": ch, "character": me, "message": "[b]My own ad[/b], tinted over the ad background."})));
                }
                if n == 3 {
                    send!(format!("PRI {}", json!({"character": "Bestie", "message": "Hey you! Got a minute?"})));
                    send!(format!("PRI {}", json!({"character": "Kit O'Neil", "message": "Hi &amp; &lt;hello&gt;, it&amp;#39;s me"})));
                    for id in [1, 2, 2] {
                        send!(format!("RTB {}", json!({"type": "note", "sender": "Bestie", "subject": "RE: Story", "id": id})));
                    }
                    send!(format!("PRI {}", json!({"character": "Bestie", "message": "[eicon]wave[/eicon][eicon]dance[/eicon][eicon]spin[/eicon]\n[eicon]spin[/eicon] [eicon]wave[/eicon] [eicon]dance[/eicon]\nA collage above, and [eicon]wave[/eicon] [eicon]spin[/eicon] in a line"})));
                }
            }

        }
    }
}
