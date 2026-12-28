use crate::api::{Account, ApiError};
use crate::proto::{Client, Server};
use futures_util::{SinkExt, StreamExt};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};
use reqwest_websocket::{CloseCode, Message};

pub const HOST: &str = "wss://chat.f-list.net/chat2";
/// F-List's policy wants a client's own name and version.
pub const CNAME: &str = crate::branding::DISPLAY_NAME;
pub const CVERSION: &str = env!("CARGO_PKG_VERSION");

const SENDS: u8 = 3;

const FATAL: [i32; 11] = [2, 3, 4, 9, 30, 31, 33, 39, 40, 62, -4];
// What MSG, PRI, LRP and RLL can answer with (fserv's event handlers), plus -10 (RLL's refusals).
const POST_ERR: [i32; 11] = [1, 5, 6, 15, 26, 36, 45, 56, 59, 60, -10];
const DIE: [i32; 5] = [9, 30, 31, 39, 40];

pub struct Timing {
    pub ping_timeout: Duration,
    pub connect_timeout: Duration,
    pub backoff: [Duration; 4],
    pub give_up: Duration,
    /// RLL shares the posts' flood timer.
    pub post_gap: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        let s = Duration::from_secs;
        Timing { ping_timeout: s(90), connect_timeout: s(30), backoff: [s(10), s(10), s(30), s(60)], give_up: s(120), post_gap: Duration::from_millis(1250) }
    }
}

#[derive(Debug)]
pub enum Command {
    Send(Client),
    Close,
    Reconnect,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Connecting { reconnect: bool },
    Connected { reconnect: bool },
    Server(Server),
    Posted(Client),
    Unsent(Vec<Client>),
    BadFrame(String),
    Closed { reconnecting: bool, reason: Option<String> },
    Stopped { reason: String },
}

enum Outcome {
    Closed,
    Die(String),
    Lost { reason: String, was_connected: bool },
}

pub async fn run(
    account: Arc<Account>,
    character: String,
    host: String,
    timing: Timing,
    mut commands: mpsc::UnboundedReceiver<Command>,
    events: mpsc::UnboundedSender<Event>,
) {
    let delay = |failures: usize| timing.backoff[failures.min(timing.backoff.len() - 1)];
    let mut failures = 0usize;
    let mut down_since: Option<Instant> = None;
    let mut ended = Instant::now();
    let (mut reconnect, mut was_online) = (false, false);
    let mut posts = VecDeque::new();
    loop {
        if reconnect {
            let wait = sleep_until(ended + delay(failures));
            tokio::pin!(wait);
            loop {
                tokio::select! {
                    _ = &mut wait => break,
                    cmd = commands.recv() => match cmd {
                        Some(Command::Close) | None => {
                            let _ = events.send(Event::Closed { reconnecting: false, reason: None });
                            return;
                        }
                        Some(Command::Send(c)) => bounce(&events, c),
                        _ => {}
                    },
                }
            }
        }
        let _ = events.send(Event::Connecting { reconnect });
        let outcome = connect(&account, &character, &host, &timing, &mut commands, &events, &mut posts, was_online).await;
        if !posts.is_empty() {
            let _ = events.send(Event::Unsent(posts.drain(..).collect()));
        }
        match outcome {
            Outcome::Closed => return drop(events.send(Event::Closed { reconnecting: false, reason: None })),
            Outcome::Die(reason) => return drop(events.send(Event::Closed { reconnecting: false, reason: Some(reason) })),
            Outcome::Lost { reason, was_connected } => {
                failures = if was_connected { 0 } else { failures + 1 };
                reconnect = true;
                was_online |= was_connected;
                ended = Instant::now();
                let since = if was_connected { *down_since.insert(ended) } else { *down_since.get_or_insert(ended) };
                if ended + delay(failures) <= since + timing.give_up {
                    let _ = events.send(Event::Closed { reconnecting: true, reason: Some(reason) });
                    continue;
                }
                let _ = events.send(Event::Stopped { reason });
                loop {
                    match commands.recv().await {
                        Some(Command::Reconnect) => break,
                        Some(Command::Close) | None => return drop(events.send(Event::Closed { reconnecting: false, reason: None })),
                        Some(Command::Send(c)) => bounce(&events, c),
                    }
                }
                failures = 0;
                down_since = None;
            }
        }
    }
}

/// No connection to send on: a post goes back to the app as unsent, the rest is dropped.
fn bounce(events: &mpsc::UnboundedSender<Event>, c: Client) {
    if is_post(&c) {
        let _ = events.send(Event::Unsent(vec![c]));
    }
}

fn is_post(c: &Client) -> bool {
    match c {
        Client::Pri { .. } | Client::Msg { .. } | Client::Lrp { .. } => true,
        // Dice and bottles share the posts' flood timer.
        Client::Raw(code, _) => code == "RLL",
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
async fn connect(
    account: &Account,
    character: &str,
    host: &str,
    timing: &Timing,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    events: &mpsc::UnboundedSender<Event>,
    posts: &mut VecDeque<Client>,
    reconnect: bool,
) -> Outcome {
    let lost = |reason: String, was_connected| Outcome::Lost { reason, was_connected };
    // Bounded: a half-open network would hold the attempt forever.
    let ticket = match tokio::time::timeout(timing.connect_timeout, account.login_ticket()).await {
        Ok(Ok(t)) => t,
        Ok(Err(ApiError::Network(e))) => return lost(e, false),
        Ok(Err(ApiError::Api(e))) => return Outcome::Die(e),
        Err(_) => return lost("no answer from F-List".into(), false),
    };
    let ws = match tokio::time::timeout(timing.connect_timeout, crate::net::connect_ws(host)).await {
        Ok(Ok(ws)) => ws,
        Ok(Err(e)) => return lost(e, false),
        Err(_) => return lost("no answer from the chat server".into(), false),
    };
    if commands.is_closed() {
        return Outcome::Closed;
    }
    let (mut tx, mut rx) = ws.split();
    let idn = Client::Idn {
        method: "ticket",
        account: account.name.clone(),
        ticket: ticket.to_string(),
        character: character.into(),
        cname: CNAME,
        cversion: CVERSION,
    };
    if let Err(e) = tx.send(Message::from(idn.encode())).await {
        return lost(e.to_string(), false);
    }

    let mut ticket = Some(ticket);
    let mut connected = false;
    // Wait for the login (own NLN): fserv answers anything but PIN before it with ERR 3 and closes.
    let mut held: Vec<Client> = Vec::new();
    // Once sent, posts[0] waits for the answer to a UPT sent right after it. fserv's flood check
    // stamps all commands of one read alike, so two posts delivered together lost the second (ERR
    // 5). Errors between the answers to a UPT sent right before it and that one are the post's: an
    // ERR 5 sends it again (at most `SENDS` times), any other error a post can draw fails it, and
    // the queue with it (the app clears every pending line).
    let (mut awaiting, mut armed, mut throttled, mut sends) = (false, false, false, 0u8);
    let mut upts: VecDeque<Fence> = VecDeque::new();
    let is_upt = |c: &Client| matches!(c, Client::Raw(code, _) if code == "UPT");
    let mut deadline = Instant::now() + timing.ping_timeout;
    let mut next_post = Instant::now();
    loop {
        tokio::select! {
            frame = rx.next() => {
                let text = match frame {
                    Some(Ok(Message::Text(t))) => t,
                    Some(Ok(Message::Close { .. })) | None => return lost("connection closed".into(), connected),
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => return lost(e.to_string(), connected),
                };
                let msg = match Server::parse(&text) {
                    Ok(m) => m,
                    Err(e) => { let _ = events.send(Event::BadFrame(e)); continue }
                };
                match &msg {
                    Server::Pin => {
                        deadline = Instant::now() + timing.ping_timeout;
                        if let Err(e) = tx.send(Message::from(Client::Pin.encode())).await {
                            return lost(e.to_string(), connected);
                        }
                        continue;
                    }
                    Server::Err { number, message } if FATAL.contains(number) => {
                        let die = DIE.contains(number) && !(*number == 30 && reconnect);
                        let outcome = if die { Outcome::Die(message.clone()) } else { lost(message.clone(), connected) };
                        let _ = events.send(Event::Server(msg));
                        return outcome;
                    }
                    Server::Nln { identity, .. } if !connected && identity.eq_ignore_ascii_case(character) => {
                        connected = true;
                        drop(ticket.take());
                        let _ = events.send(Event::Server(msg));
                        let _ = events.send(Event::Connected { reconnect });
                        for c in std::mem::take(&mut held) {
                            upts.extend(is_upt(&c).then_some(Fence::Asked));
                            if let Err(e) = tx.send(Message::from(c.encode())).await {
                                return lost(e.to_string(), connected);
                            }
                        }
                        continue;
                    }
                    Server::Upt(_) if upts.front() == Some(&Fence::Stale) => {
                        upts.pop_front();
                        continue;
                    }
                    Server::Upt(_) if upts.front() == Some(&Fence::Before) => {
                        upts.pop_front();
                        armed = true;
                        continue;
                    }
                    Server::Upt(_) if upts.front() == Some(&Fence::Post) => {
                        upts.pop_front();
                        (awaiting, armed) = (false, false);
                        next_post = Instant::now() + timing.post_gap;
                        if !(throttled && sends < SENDS) {
                            sends = 0;
                            if let Some(post) = posts.pop_front() {
                                let _ = events.send(Event::Posted(post));
                            }
                        }
                        throttled = false;
                        continue;
                    }
                    Server::Upt(_) => drop(upts.pop_front()),
                    Server::Err { number: 5, .. } if armed && sends < SENDS => {
                        throttled = true;
                        continue;
                    }
                    Server::Err { number, .. } if armed && POST_ERR.contains(number) => {
                        // Its UPT answer still comes; it must not count as the post's.
                        if let Some(u) = upts.iter_mut().find(|u| **u == Fence::Post) {
                            *u = Fence::Stale;
                        }
                        (awaiting, armed, throttled, sends) = (false, false, false, 0);
                        next_post = Instant::now() + timing.post_gap;
                        let _ = events.send(Event::Unsent(posts.drain(..).collect()));
                    }
                    _ => {}
                }
                let _ = events.send(Event::Server(msg));
            }
            cmd = commands.recv() => match cmd {
                Some(Command::Send(c)) if is_post(&c) => posts.push_back(c),
                Some(Command::Send(c)) if !connected => held.push(c),
                Some(Command::Send(c)) => {
                    upts.extend(is_upt(&c).then_some(Fence::Asked));
                    if let Err(e) = tx.send(Message::from(c.encode())).await {
                        return lost(e.to_string(), connected);
                    }
                }
                Some(Command::Close) | None => {
                    let _ = tx.send(Message::Close { code: CloseCode::Normal, reason: String::new() }).await;
                    return Outcome::Closed;
                }
                Some(Command::Reconnect) => {}
            },
            _ = sleep_until(next_post), if connected && !awaiting && !posts.is_empty() => {
                let upt = Client::Raw("UPT".into(), None);
                for c in [&upt, &posts[0], &upt] {
                    if let Err(e) = tx.send(Message::from(c.encode())).await {
                        return lost(e.to_string(), connected);
                    }
                }
                upts.extend([Fence::Before, Fence::Post]);
                (awaiting, sends) = (true, sends + 1);
            }
            _ = sleep_until(deadline) => return lost("ping timeout".into(), connected),
        }
    }
}

#[derive(PartialEq)]
enum Fence {
    Asked,
    Before,
    Post,
    Stale,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::serve;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::net::TcpListener;
    use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

    type Ws = WebSocketStream<tokio::net::TcpStream>;

    async fn chat_server<F, Fut>(script: F) -> String
    where
        F: Fn(usize, Ws) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let script = Arc::new(script);
        tokio::spawn(async move {
            let mut n = 0;
            loop {
                let (sock, _) = listener.accept().await.unwrap();
                let ws = tokio_tungstenite::accept_async(sock).await.unwrap();
                tokio::spawn(script(n, ws));
                n += 1;
            }
        });
        url
    }

    async fn recv(ws: &mut Ws) -> String {
        loop {
            if let Message::Text(t) = ws.next().await.unwrap().unwrap() {
                if t.as_str() == "UPT" {
                    ws.send(Message::text(r#"UPT {"time":0}"#)).await.unwrap();
                    continue;
                }
                return t.to_string();
            }
        }
    }

    async fn account() -> Arc<Account> {
        let n = Arc::new(AtomicUsize::new(0));
        let site = serve(move |_, _| format!(r#"{{"error":"","ticket":"t{}","characters":{{}}}}"#, n.fetch_add(1, Ordering::SeqCst))).await;
        let account = Arc::new(crate::api::Account::new(reqwest::Client::new(), &site, "acc", "pw"));
        account.characters().await.unwrap();
        account
    }

    fn fast() -> Timing {
        let ms = Duration::from_millis;
        Timing { ping_timeout: ms(300), connect_timeout: ms(2000), backoff: [ms(0), ms(50), ms(50), ms(50)], give_up: ms(200), post_gap: ms(200) }
    }

    fn start(account: Arc<Account>, host: String, timing: Timing) -> (mpsc::UnboundedSender<Command>, mpsc::UnboundedReceiver<Event>) {
        let (ctx, crx) = mpsc::unbounded_channel();
        let (etx, erx) = mpsc::unbounded_channel();
        tokio::spawn(run(account, "Me".into(), host, timing, crx, etx));
        (ctx, erx)
    }

    async fn next_matching(events: &mut mpsc::UnboundedReceiver<Event>, pred: impl Fn(&Event) -> bool) -> Event {
        loop {
            let e = tokio::time::timeout(Duration::from_secs(5), events.recv()).await.expect("event timeout").unwrap();
            if pred(&e) {
                return e;
            }
        }
    }

    const NLN: &str = r#"NLN {"identity":"Me","gender":"Female","status":"online"}"#;

    #[tokio::test]
    async fn identifies_answers_pings_and_reconnects_after_fatal_error() {
        let host = chat_server(|n, mut ws| async move {
            let idn = recv(&mut ws).await;
            assert!(idn.starts_with("IDN ") && idn.contains(r#""character":"Me""#) && idn.contains(CNAME), "{idn}");
            ws.send(Message::text(NLN)).await.unwrap();
            ws.send(Message::text("PIN")).await.unwrap();
            assert_eq!(recv(&mut ws).await, "PIN");
            if n == 0 {
                ws.send(Message::text(r#"ERR {"number":4,"message":"Identification failed."}"#)).await.unwrap();
            } else {
                let _ = ws.next().await;
            }
        })
        .await;
        let (_cmds, mut ev) = start(account().await, host, fast());
        assert_eq!(next_matching(&mut ev, |e| matches!(e, Event::Connected { .. })).await, Event::Connected { reconnect: false });
        let closed = next_matching(&mut ev, |e| matches!(e, Event::Closed { .. })).await;
        assert_eq!(closed, Event::Closed { reconnecting: true, reason: Some("Identification failed.".into()) });
        assert_eq!(next_matching(&mut ev, |e| matches!(e, Event::Connected { .. })).await, Event::Connected { reconnect: true });
    }

    #[tokio::test]
    async fn error_pages_are_retried_then_wait_for_reconnect() {
        let n = Arc::new(AtomicUsize::new(0));
        let site = serve(move |_, _| {
            if n.fetch_add(1, Ordering::SeqCst) == 0 { r#"{"error":"","ticket":"t","characters":{}}"#.into() } else { "<html>502 Bad Gateway</html>".into() }
        })
        .await;
        let account = Arc::new(crate::api::Account::new(reqwest::Client::new(), &site, "acc", "pw"));
        account.characters().await.unwrap();
        let (cmds, mut ev) = start(account, "ws://127.0.0.1:9".into(), Timing { give_up: Duration::from_millis(1500), ..fast() });
        let began = Instant::now();
        let first = next_matching(&mut ev, |e| matches!(e, Event::Closed { .. } | Event::Stopped { .. })).await;
        assert!(matches!(&first, Event::Closed { reconnecting: true, reason: Some(r) } if r.contains("unexpected response")), "{first:?}");
        let mut retries = 0;
        let stopped = loop {
            match next_matching(&mut ev, |e| matches!(e, Event::Connecting { .. } | Event::Stopped { .. })).await {
                Event::Connecting { .. } => retries += 1,
                e => break e,
            }
        };
        assert!(matches!(stopped, Event::Stopped { .. }) && retries >= 2, "{stopped:?} after {retries} retries");
        assert!(began.elapsed() < Duration::from_secs(6), "stopped after {:?}", began.elapsed());
        cmds.send(Command::Reconnect).unwrap();
        assert_eq!(next_matching(&mut ev, |e| matches!(e, Event::Connecting { .. })).await, Event::Connecting { reconnect: true });
    }

    #[tokio::test(start_paused = true)]
    async fn reconnect_waits_from_the_last_attempt() {
        for (idle, wait) in [(0, 10), (4, 6), (3600, 0)] {
            let (cmds, mut ev) = start(account().await, "ws://127.0.0.1:9".into(), Timing { give_up: Duration::ZERO, ..Timing::default() });
            while !matches!(ev.recv().await.unwrap(), Event::Stopped { .. }) {}
            sleep_until(Instant::now() + Duration::from_secs(idle)).await;
            let clicked = Instant::now();
            cmds.send(Command::Reconnect).unwrap();
            assert_eq!(ev.recv().await.unwrap(), Event::Connecting { reconnect: true });
            assert_eq!(clicked.elapsed().as_secs_f64().round() as u64, wait, "after {idle} s");
        }
    }

    #[tokio::test]
    async fn logins_under_way_share_a_ticket() {
        let (seen, mut tickets) = mpsc::unbounded_channel();
        let together = Arc::new(tokio::sync::Barrier::new(3));
        let host = chat_server(move |n, mut ws| {
            let (seen, together) = (seen.clone(), together.clone());
            async move {
                let idn = recv(&mut ws).await;
                seen.send(idn.split(r#""ticket":""#).nth(1).unwrap().split('"').next().unwrap().to_string()).unwrap();
                if n < 3 {
                    together.wait().await;
                }
                ws.send(Message::text(NLN)).await.unwrap();
                let _ = ws.next().await;
            }
        })
        .await;
        let account = account().await;
        let login = || start(account.clone(), host.clone(), Timing { ping_timeout: Duration::from_secs(5), ..fast() });
        let mut tabs = [login(), login(), login()];
        for (_, ev) in &mut tabs {
            next_matching(ev, |e| matches!(e, Event::Connected { .. })).await;
        }
        let _later = login();
        let mut all = Vec::new();
        for _ in 0..4 {
            all.push(tickets.recv().await.unwrap());
        }
        assert_eq!(all, ["t1", "t1", "t1", "t2"]);
    }

    #[tokio::test]
    async fn a_logout_while_connecting_sends_no_login() {
        let (seen, mut logins) = mpsc::unbounded_channel();
        let host = chat_server(move |_, mut ws| {
            let seen = seen.clone();
            async move { seen.send(matches!(ws.next().await, Some(Ok(Message::Text(_))))).unwrap() }
        })
        .await;
        let (cmds, mut ev) = start(account().await, host, fast());
        cmds.send(Command::Close).unwrap();
        drop(cmds);
        next_matching(&mut ev, |e| *e == Event::Closed { reconnecting: false, reason: None }).await;
        assert!(!logins.recv().await.unwrap());
    }

    #[tokio::test]
    async fn a_first_login_after_a_failed_attempt_is_no_reconnect() {
        let host = chat_server(|n, mut ws| async move {
            recv(&mut ws).await;
            if n == 0 {
                ws.send(Message::text(r#"ERR {"number":2,"message":"The server is full."}"#)).await.unwrap();
                return;
            }
            ws.send(Message::text(NLN)).await.unwrap();
            if n == 2 {
                let _ = ws.next().await;
            }
        })
        .await;
        let (_c, mut ev) = start(account().await, host, fast());
        for want in [false, true] {
            let e = next_matching(&mut ev, |e| matches!(e, Event::Connected { .. })).await;
            assert!(matches!(e, Event::Connected { reconnect } if reconnect == want), "{e:?}");
        }
    }

    #[tokio::test]
    async fn too_many_connections_is_final_only_for_a_first_login() {
        let full = r#"ERR {"number":30,"message":"Too many connections."}"#;
        let ends = |e: &Event| matches!(e, Event::Connected { reconnect: true } | Event::Closed { reconnecting: false, .. } | Event::Stopped { .. });
        let host = chat_server(move |n, mut ws| async move {
            recv(&mut ws).await;
            ws.send(Message::text(if n == 1 || n == 2 { full } else { NLN })).await.unwrap();
            if n == 3 {
                let _ = ws.next().await;
            }
        })
        .await;
        let (_c, mut ev) = start(account().await, host, Timing { give_up: Duration::from_secs(10), ..fast() });
        assert_eq!(next_matching(&mut ev, ends).await, Event::Connected { reconnect: true });

        let host = chat_server(move |_, mut ws| async move {
            recv(&mut ws).await;
            ws.send(Message::text(full)).await.unwrap();
        })
        .await;
        let (_c, mut ev) = start(account().await, host, fast());
        assert_eq!(next_matching(&mut ev, ends).await, Event::Closed { reconnecting: false, reason: Some("Too many connections.".into()) });
    }

    #[tokio::test]
    async fn die_errors_stop_and_ping_timeouts_reconnect() {
        let host = chat_server(|n, mut ws| async move {
            recv(&mut ws).await;
            ws.send(Message::text(NLN)).await.unwrap();
            if n == 0 {
                let _ = ws.next().await;
            } else {
                ws.send(Message::text(r#"ERR {"number":31,"message":"Logged in from elsewhere."}"#)).await.unwrap();
                let _ = ws.next().await;
            }
        })
        .await;
        let (_cmds, mut ev) = start(account().await, host, fast());
        let first = next_matching(&mut ev, |e| matches!(e, Event::Closed { .. })).await;
        assert_eq!(first, Event::Closed { reconnecting: true, reason: Some("ping timeout".into()) });
        let last = next_matching(&mut ev, |e| matches!(e, Event::Closed { .. })).await;
        assert_eq!(last, Event::Closed { reconnecting: false, reason: Some("Logged in from elsewhere.".into()) });
    }

    #[tokio::test]
    async fn spaces_own_posts_but_not_other_commands() {
        let (done_tx, mut done_rx) = mpsc::unbounded_channel();
        let host = chat_server(move |_, mut ws| {
            let done = done_tx.clone();
            async move {
                recv(&mut ws).await;
                ws.send(Message::text(NLN)).await.unwrap();
                let mut got = Vec::new();
                for _ in 0..4 {
                    got.push((recv(&mut ws).await, Instant::now()));
                }
                done.send(got).unwrap();
            }
        })
        .await;
        let (cmds, mut ev) = start(account().await, host, Timing { ping_timeout: Duration::from_secs(30), ..fast() });
        next_matching(&mut ev, |e| matches!(e, Event::Connected { .. })).await;
        let msg = |m: &str| Command::Send(Client::Msg { channel: "c".into(), message: m.into() });
        cmds.send(msg("one")).unwrap();
        cmds.send(msg("two")).unwrap();
        cmds.send(Command::Send(Client::Raw("RLL".into(), Some(serde_json::json!({"channel": "c", "dice": "1d6"}))))).unwrap();
        cmds.send(Command::Send(Client::Jch { channel: "x".into() })).unwrap();
        let got = done_rx.recv().await.unwrap();
        let at = |needle: &str| got.iter().position(|(f, _)| f.contains(needle)).unwrap();
        assert!(at("one") < at("two") && at("two") < at("RLL") && at("JCH") < at("two"), "{got:?}");
        assert!(got[at("two")].1 - got[at("one")].1 >= Duration::from_millis(190));
        assert!(got[at("RLL")].1 - got[at("two")].1 >= Duration::from_millis(190));
        assert!(matches!(next_matching(&mut ev, |e| matches!(e, Event::Posted(_))).await, Event::Posted(Client::Msg { .. })));
    }

    #[tokio::test]
    async fn commands_wait_for_the_login() {
        let (done_tx, mut done_rx) = mpsc::unbounded_channel();
        let host = chat_server(move |_, mut ws| {
            let done = done_tx.clone();
            async move {
                recv(&mut ws).await; // IDN
                let early = tokio::time::timeout(Duration::from_millis(300), recv(&mut ws)).await.ok();
                ws.send(Message::text(NLN)).await.unwrap();
                done.send((early, recv(&mut ws).await)).unwrap();
            }
        })
        .await;
        let (cmds, _ev) = start(account().await, host, Timing { ping_timeout: Duration::from_secs(30), ..fast() });
        cmds.send(Command::Send(Client::Tpn { character: "Bob".into(), status: "typing" })).unwrap();
        let (early, after) = done_rx.recv().await.unwrap();
        assert!(early.is_none() && after.starts_with("TPN "), "{early:?} {after}");
    }

    #[tokio::test]
    async fn queued_posts_come_back_when_the_connection_drops() {
        let host = chat_server(|_, mut ws| async move {
            recv(&mut ws).await;
            ws.send(Message::text(NLN)).await.unwrap();
            recv(&mut ws).await; // first post
            ws.close(None).await.unwrap();
        })
        .await;
        let (cmds, mut ev) = start(account().await, host, Timing { post_gap: Duration::from_secs(5), ..fast() });
        next_matching(&mut ev, |e| matches!(e, Event::Connected { .. })).await;
        for m in ["one", "two"] {
            cmds.send(Command::Send(Client::Pri { recipient: "x".into(), message: m.into() })).unwrap();
        }
        let unsent = next_matching(&mut ev, |e| matches!(e, Event::Unsent(_))).await;
        let pri = |m: &str| Client::Pri { recipient: "x".into(), message: m.into() };
        assert_eq!(unsent, Event::Unsent(vec![pri("one"), pri("two")]));
    }

    #[tokio::test]
    async fn a_post_during_backoff_comes_back_unsent() {
        let ms = Duration::from_millis;
        let timing = Timing { ping_timeout: ms(300), connect_timeout: ms(2000), backoff: [ms(500); 4], give_up: ms(5000), post_gap: ms(200) };
        let (tx, mut events) = start(account().await, "ws://127.0.0.1:1".into(), timing);
        next_matching(&mut events, |e| matches!(e, Event::Closed { reconnecting: true, .. })).await;
        tx.send(Command::Send(hello())).unwrap();
        let unsent = next_matching(&mut events, |e| matches!(e, Event::Unsent(_))).await;
        assert_eq!(unsent, Event::Unsent(vec![hello()]));
    }

    #[tokio::test]
    async fn a_post_the_server_throttles_goes_again() {
        let (done_tx, mut done_rx) = mpsc::unbounded_channel();
        let host = chat_server(move |_, mut ws| {
            let done = done_tx.clone();
            async move {
                recv(&mut ws).await;
                ws.send(Message::text(NLN)).await.unwrap();
                let first = recv(&mut ws).await;
                ws.send(Message::text(r#"ERR {"number":5,"message":"Your message was not sent because you are sending messages too quickly."}"#)).await.unwrap();
                let again = recv(&mut ws).await;
                done.send((first, again)).unwrap();
                let _ = recv(&mut ws).await;
            }
        })
        .await;
        let (cmds, mut ev) = start(account().await, host, Timing { ping_timeout: Duration::from_secs(30), ..fast() });
        next_matching(&mut ev, |e| matches!(e, Event::Connected { .. })).await;
        let post = Client::Msg { channel: "c".into(), message: "hello".into() };
        cmds.send(Command::Send(post.clone())).unwrap();
        let (first, again) = done_rx.recv().await.unwrap();
        assert!(first.contains("hello") && first == again, "{first} / {again}");
        let seen = next_matching(&mut ev, |e| matches!(e, Event::Posted(_) | Event::Server(Server::Err { .. }))).await;
        assert_eq!(seen, Event::Posted(post));
    }

    async fn rejected(errs: &'static [&'static str]) -> Event {
        let host = chat_server(move |_, mut ws| async move {
            recv(&mut ws).await;
            ws.send(Message::text(NLN)).await.unwrap();
            for e in errs {
                recv(&mut ws).await;
                ws.send(Message::text(*e)).await.unwrap();
            }
            let _ = recv(&mut ws).await;
        })
        .await;
        let (cmds, mut ev) = start(account().await, host, Timing { ping_timeout: Duration::from_secs(30), ..fast() });
        next_matching(&mut ev, |e| matches!(e, Event::Connected { .. })).await;
        cmds.send(Command::Send(hello())).unwrap();
        next_matching(&mut ev, |e| matches!(e, Event::Posted(_) | Event::Unsent(_))).await
    }

    fn hello() -> Client {
        Client::Msg { channel: "c".into(), message: "hello".into() }
    }

    const ERR45: &str = r#"ERR {"number":45,"message":"You are not in that channel."}"#;
    const ERR5: &str = r#"ERR {"number":5,"message":"too quickly"}"#;
    const ERR18: &str = r#"ERR {"number":18,"message":"No results."}"#;

    #[tokio::test]
    async fn a_rejected_post_comes_back_unsent() {
        assert_eq!(rejected(&[ERR45]).await, Event::Unsent(vec![hello()]));
    }

    #[tokio::test]
    async fn a_post_throttled_past_its_retries_comes_back_unsent() {
        assert_eq!(rejected(&[ERR5, ERR5, ERR5]).await, Event::Unsent(vec![hello()]));
    }

    #[tokio::test]
    async fn a_rejected_posts_fence_answer_isnt_shown() {
        let host = chat_server(move |_, mut ws| async move {
            recv(&mut ws).await;
            ws.send(Message::text(NLN)).await.unwrap();
            recv(&mut ws).await;
            ws.send(Message::text(ERR45)).await.unwrap();
            let _ = recv(&mut ws).await;
        })
        .await;
        let (cmds, mut ev) = start(account().await, host, Timing { ping_timeout: Duration::from_secs(30), ..fast() });
        next_matching(&mut ev, |e| matches!(e, Event::Connected { .. })).await;
        cmds.send(Command::Send(hello())).unwrap();
        next_matching(&mut ev, |e| matches!(e, Event::Unsent(_))).await;
        while let Ok(Some(e)) = tokio::time::timeout(Duration::from_millis(300), ev.recv()).await {
            assert!(!matches!(e, Event::Server(Server::Upt(_))), "{e:?}");
        }
    }

    #[tokio::test]
    async fn an_earlier_commands_error_during_a_post_isnt_the_posts() {
        let host = chat_server(move |_, mut ws| async move {
            recv(&mut ws).await;
            ws.send(Message::text(NLN)).await.unwrap();
            let mut first = true;
            while let Some(Ok(Message::Text(t))) = ws.next().await {
                if std::mem::take(&mut first) {
                    ws.send(Message::text(r#"ERR {"number":26,"message":"Could not locate the requested channel."}"#)).await.unwrap();
                }
                if t.as_str() == "UPT" {
                    ws.send(Message::text(r#"UPT {"time":0}"#)).await.unwrap();
                }
            }
        })
        .await;
        let (cmds, mut ev) = start(account().await, host, Timing { ping_timeout: Duration::from_secs(30), ..fast() });
        next_matching(&mut ev, |e| matches!(e, Event::Connected { .. })).await;
        cmds.send(Command::Send(hello())).unwrap();
        assert_eq!(next_matching(&mut ev, |e| matches!(e, Event::Posted(_) | Event::Unsent(_))).await, Event::Posted(hello()));
    }

    #[tokio::test]
    async fn an_error_posting_cannot_draw_is_not_the_posts() {
        assert_eq!(rejected(&[ERR18]).await, Event::Posted(hello()));
    }
}
