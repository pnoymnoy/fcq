use std::sync::OnceLock;

#[derive(Debug)]
enum Mode {
    System,
    Direct,
    Manual(Manual),
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Manual {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

impl Manual {
    fn parsed(&self) -> Option<reqwest::Url> {
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        reqwest::Url::parse(&format!("socks5://{host}:{}", self.port)).ok().filter(|u| u.port() == Some(self.port))
    }

    fn url(&self) -> String {
        let mut url = self.parsed().expect("proxy URL");
        if !self.user.is_empty() {
            let _ = url.set_username(&self.user);
            let _ = url.set_password(Some(&self.password));
        }
        url.to_string()
    }
}

static MODE: OnceLock<Mode> = OnceLock::new();

const LOOPBACK: &str = "127.0.0.1,localhost,::1";
const PROXY_VARS: [&str; 6] = ["all_proxy", "https_proxy", "http_proxy", "ALL_PROXY", "HTTPS_PROXY", "HTTP_PROXY"];

fn mode() -> &'static Mode {
    MODE.get_or_init(|| Mode::System)
}

pub fn parse_address(address: &str) -> Option<Manual> {
    let (login, at) = address.trim().rsplit_once('@').unwrap_or(("", address.trim()));
    let (user, password) = login.split_once(':').unwrap_or((login, ""));
    let (host, port) = at.rsplit_once(':')?;
    let host = host.trim_matches(['[', ']']);
    if host.is_empty() {
        return None;
    }
    let m = Manual { host: host.into(), port: port.parse().ok()?, user: user.into(), password: password.into() };
    m.parsed().map(|_| m)
}

/// Sets environment variables: not thread-safe, call first thing in `main`.
pub fn init(mode: &str, address: &str) {
    let manual = || {
        parse_address(address).unwrap_or_else(|| {
            // Fail closed: a bad address must not bypass the proxy. Not printed, may hold a
            // password.
            eprintln!("proxy: the address is not host:port or user:password@host:port; connections will fail");
            Manual { host: "proxy.invalid".into(), port: 1, ..Default::default() }
        })
    };
    let _ = MODE.set(match mode {
        "none" => Mode::Direct,
        "manual" => {
            let mut m = manual();
            // Resolve the proxy's own name once, here: the previews' resolver refuses local
            // addresses ("localhost:1080", ssh -D, Tor).
            use std::net::ToSocketAddrs;
            if let Some(a) = (m.host.as_str(), m.port).to_socket_addrs().ok().and_then(|mut a| a.next()) {
                m.host = a.ip().to_string();
            }
            Mode::Manual(m)
        }
        _ => Mode::System,
    });
    #[cfg(windows)]
    let internet_settings = matches!(self::mode(), Mode::System).then(internet_settings).flatten();
    // FFmpeg and reqwest read these: keep loopback direct.
    let no_proxy = ["no_proxy", "NO_PROXY"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    #[cfg(windows)]
    let no_proxy = no_proxy.or_else(|| internet_settings.as_ref().map(|s| s.1.clone()).filter(|n| !n.is_empty()));
    let no_proxy = no_proxy.map_or(LOOPBACK.to_string(), |v| format!("{v},{LOOPBACK}"));
    // SAFETY: single-threaded at startup (see above).
    unsafe {
        std::env::set_var("no_proxy", &no_proxy);
        std::env::set_var("NO_PROXY", &no_proxy);
        #[cfg(windows)]
        for (k, v) in internet_settings.into_iter().flat_map(|([http, https], _)| [("http_proxy", http), ("https_proxy", https)]) {
            if let Some(v) = v && std::env::var_os(k).is_none_or(|e| e.is_empty()) {
                std::env::set_var(k, v);
            }
        }
        // Qt and FFmpeg only read lower case.
        for k in ["all_proxy", "https_proxy", "http_proxy"] {
            if std::env::var_os(k).is_none() && let Some(v) = std::env::var_os(k.to_uppercase()) {
                std::env::set_var(k, v);
            }
        }
        // Follow system: the proxy looks names up, as Qt does for socks5://.
        if matches!(self::mode(), Mode::System) {
            for k in PROXY_VARS {
                if let Some(rest) = std::env::var(k).ok().and_then(|v| v.strip_prefix("socks5://").map(str::to_string)) {
                    std::env::set_var(k, format!("socks5h://{rest}"));
                }
            }
        }
    }
}

// hyper-util's own reader takes ProxyServer as one URL and ignores ProxyOverride under no_proxy.
#[cfg(windows)]
fn internet_settings() -> Option<([Option<String>; 2], String)> {
    let k = windows_registry::CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings").ok()?;
    if k.get_u32("ProxyEnable").unwrap_or(0) == 0 {
        return None;
    }
    Some(parse_internet_settings(&k.get_string("ProxyServer").unwrap_or_default(), &k.get_string("ProxyOverride").unwrap_or_default()))
}

#[cfg(any(windows, test))]
fn parse_internet_settings(server: &str, bypass: &str) -> ([Option<String>; 2], String) {
    let list = |s: &str| s.split([';', ' ']).filter(|e| !e.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let servers = list(server);
    let tagged = |tag: &str| servers.iter().find_map(|e| e.strip_prefix(tag)?.strip_prefix('=').map(str::to_string));
    // WinINet reads socks= as SOCKS4; Qt reads it as SOCKS5, the only one egress speaks.
    let socks = tagged("socks").map(|s| if s.contains("://") { s } else { format!("socks5h://{s}") });
    let pick = |tag| if server.contains('=') { tagged(tag).or_else(|| socks.clone()) } else { servers.first().cloned() };
    // <local> (dotless names) has no no_proxy form.
    let no = list(bypass).iter().filter(|e| !e.starts_with('<')).map(|e| e.trim_start_matches("*.").to_string()).collect::<Vec<_>>().join(",");
    ([pick("http"), pick("https")], no)
}

pub fn system_proxy(dst: &str) -> Option<hyper_util::client::proxy::matcher::Intercept> {
    static MATCHER: OnceLock<hyper_util::client::proxy::matcher::Matcher> = OnceLock::new();
    if !matches!(mode(), Mode::System) {
        return None;
    }
    MATCHER.get_or_init(hyper_util::client::proxy::matcher::Matcher::from_system).intercept(&dst.parse().ok()?)
}

fn api_redirect_ok(from: &reqwest::Url, to: &reqwest::Url) -> bool {
    to.scheme() == "https" && from.host_str() == to.host_str()
}

pub fn api_client() -> reqwest::Client {
    let policy = reqwest::redirect::Policy::custom(|a| {
        if a.previous().len() < 3 && api_redirect_ok(&a.previous()[a.previous().len() - 1], a.url()) { a.follow() } else { a.stop() }
    });
    builder().redirect(policy).connect_timeout(std::time::Duration::from_secs(15)).read_timeout(std::time::Duration::from_secs(30)).build().unwrap_or_default()
}

pub fn manual() -> Option<Manual> {
    match mode() {
        Mode::Manual(m) => Some(m.clone()),
        _ => None,
    }
}

pub fn builder() -> reqwest::ClientBuilder {
    let b = reqwest::Client::builder().user_agent(crate::branding::USER_AGENT.as_str());
    match mode() {
        Mode::System => b,
        Mode::Direct => b.no_proxy(),
        Mode::Manual(m) => b.no_proxy().proxy(reqwest::Proxy::all(m.url()).expect("proxy URL").no_proxy(reqwest::NoProxy::from_string(LOOPBACK))),
    }
}

/// Bounded, so a hung request can't hold a login or the ticket lock forever.
pub fn client() -> reqwest::Client {
    builder().connect_timeout(std::time::Duration::from_secs(15)).read_timeout(std::time::Duration::from_secs(30)).build().unwrap_or_default()
}

pub async fn connect_ws(url: &str) -> Result<reqwest_websocket::WebSocket, String> {
    upgrade(builder(), url).await
}

/// HTTP/1.1 only: HTTP/2 has no upgrade.
async fn upgrade(b: reqwest::ClientBuilder, url: &str) -> Result<reqwest_websocket::WebSocket, String> {
    use reqwest_websocket::Upgrade;
    let response = b.http1_only().build().map_err(|e| with_cause(&e))?.get(url).upgrade().send().await.map_err(|e| with_cause(&e))?;
    response.into_websocket().await.map_err(|e| with_cause(&e))
}

pub(crate) fn with_cause(e: &dyn std::error::Error) -> String {
    match std::iter::successors(e.source(), |c| c.source()).last() {
        Some(root) => format!("{e}: {root}"),
        None => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    async fn ws_server() -> std::net::SocketAddr {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let (s, _) = l.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
            ws.send(tokio_tungstenite::tungstenite::Message::text("hi")).await.unwrap();
            let _ = ws.next().await;
        });
        addr
    }

    async fn proxy(socks: bool, target: std::net::SocketAddr) -> (u16, tokio::task::JoinHandle<Vec<u8>>) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        (port, tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = [0u8; 512];
            let req = if socks {
                s.read_exact(&mut buf[..2]).await.unwrap();
                let methods = usize::from(buf[1]);
                s.read_exact(&mut buf[..methods]).await.unwrap();
                s.write_all(&[5, 0]).await.unwrap();
                let n = s.read(&mut buf).await.unwrap();
                s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
                buf[..n].to_vec()
            } else {
                let n = s.read(&mut buf).await.unwrap();
                s.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
                buf[..n].to_vec()
            };
            if let Ok(mut t) = TcpStream::connect(target).await {
                let _ = tokio::io::copy_bidirectional(&mut s, &mut t).await;
            }
            req
        }))
    }

    fn via(url: String) -> reqwest::ClientBuilder {
        reqwest::Client::builder().no_proxy().proxy(reqwest::Proxy::all(url).unwrap())
    }

    #[tokio::test]
    async fn websocket_through_socks5_sends_name_or_address() {
        // socks5h: the proxy resolves the name.
        let port = ws_server().await;
        let (pport, req) = proxy(true, port).await;
        let mut ws = upgrade(via(format!("socks5h://127.0.0.1:{pport}")), "ws://chat.invalid:9722/").await.unwrap();
        assert!(matches!(ws.next().await, Some(Ok(reqwest_websocket::Message::Text(t))) if t == "hi"));
        drop(ws); // the proxy returns when the relay ends
        assert_eq!(&req.await.unwrap()[3..], b"\x03\x0cchat.invalid\x25\xfa");

        // socks5: we resolve, so a bad name fails before the proxy hears of it.
        let (pport, _) = proxy(true, port).await;
        assert!(upgrade(via(format!("socks5://127.0.0.1:{pport}")), "ws://chat.invalid:9722/").await.is_err());
    }

    #[tokio::test]
    async fn requests_name_fcq() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = l.local_addr().unwrap();
        let seen = tokio::spawn(async move {
            let mut heads = Vec::new();
            for _ in 0..2 {
                let (mut s, _) = l.accept().await.unwrap();
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).await.unwrap();
                heads.push(String::from_utf8_lossy(&buf[..n]).to_lowercase());
            }
            heads
        });
        let _ = api_client().post(format!("http://{at}/")).send().await;
        let _ = connect_ws(&format!("ws://{at}/")).await;
        for head in seen.await.unwrap() {
            assert!(head.contains(concat!("\r\nuser-agent: fcq/", env!("CARGO_PKG_VERSION"), "\r\n")), "{head}");
        }
    }

    #[test]
    fn addresses_with_and_without_a_login() {
        let m = |host: &str, port, user: &str, password: &str| Manual { host: host.into(), port, user: user.into(), password: password.into() };
        assert_eq!(parse_address(" host:1080 "), Some(m("host", 1080, "", "")));
        assert_eq!(parse_address("me:p@ss:w@[::1]:1080"), Some(m("::1", 1080, "me", "p@ss:w")));
        assert_eq!(parse_address("me@host:1"), Some(m("host", 1, "me", "")));
        assert_eq!(parse_address("me:pw@:1080"), None);
        assert_eq!(parse_address("host"), None);
        for bad in ["socks5://127.0.0.1:9050", "socks5h://localhost:9050", "http://proxy:8080", "my proxy:1080", "proxy/x:1080"] {
            assert_eq!(parse_address(bad), None, "{bad}");
        }
        assert_eq!(m("::1", 1080, "me", "p@ss:w").url(), "socks5://me:p%40ss%3Aw@[::1]:1080");
    }

    #[test]
    fn windows_proxy_forms() {
        let s = |v: &str| Some(v.to_string());
        assert_eq!(parse_internet_settings("h:3128", ""), ([s("h:3128"), s("h:3128")], String::new()));
        assert_eq!(parse_internet_settings("ftp=f:21;https=s:443;http=h:80", "").0, [s("h:80"), s("s:443")]);
        assert_eq!(parse_internet_settings("socks=k:1080;https=s:443", "").0, [s("socks5h://k:1080"), s("s:443")]);
        assert_eq!(parse_internet_settings("ftp=f:21", "").0, [None, None]);
        assert_eq!(parse_internet_settings("", "a.invalid; *.b.invalid;<local>;10.1.2.3").1, "a.invalid,b.invalid,10.1.2.3");
    }

    #[tokio::test]
    async fn socks5_login_from_the_address() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = [0u8; 64];
            s.read_exact(&mut buf[..2]).await.unwrap();
            let methods = usize::from(buf[1]);
            s.read_exact(&mut buf[..methods]).await.unwrap();
            s.write_all(&[5, 2]).await.unwrap(); // username and password
            let n = s.read(&mut buf).await.unwrap();
            buf[..n].to_vec()
        });
        let m = Manual { host: "127.0.0.1".into(), port, user: "me".into(), password: "p@ss:w".into() };
        let _ = via(m.url()).build().unwrap().get("http://127.0.0.1:9/").send().await;
        assert_eq!(seen.await.unwrap(), b"\x01\x02me\x06p@ss:w");
    }

    #[tokio::test]
    async fn network_errors_name_their_cause() {
        let port = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();
        let e = connect_ws(&format!("ws://127.0.0.1:{port}/")).await.unwrap_err();
        assert!(e.contains("os error"), "{e}");
        let e = crate::api::ApiError::from(client().get(format!("http://127.0.0.1:{port}/")).send().await.unwrap_err());
        assert!(e.to_string().contains("os error"), "{e}");
    }

    #[tokio::test]
    async fn websocket_through_http_connect() {
        let (pport, req) = proxy(false, ws_server().await).await;
        // wss: a TLS handshake follows the CONNECT, which the plain test server can't answer.
        assert!(upgrade(via(format!("http://127.0.0.1:{pport}")), "wss://chat.invalid:9722/").await.is_err());
        assert!(req.await.unwrap().starts_with(b"CONNECT chat.invalid:9722 HTTP/1.1"));
    }

    #[test]
    fn api_redirects_stay_on_the_host_over_https() {
        let u = |s| reqwest::Url::parse(s).unwrap();
        assert!(api_redirect_ok(&u("https://a.net/x"), &u("https://a.net/y")));
        assert!(!api_redirect_ok(&u("https://a.net/x"), &u("https://b.net/y")));
        assert!(!api_redirect_ok(&u("https://a.net/x"), &u("http://a.net/y")));
    }

    #[tokio::test]
    async fn api_calls_follow_no_redirect_off_host_or_to_http() {
        let target = crate::testutil::serve_raw(|_| panic!("followed")).await;
        let moved = crate::testutil::serve_raw(move |_| format!("HTTP/1.1 307 Temporary Redirect\r\nlocation: {target}x\r\ncontent-length: 0\r\n\r\n")).await;
        let r = api_client().post(&moved).form(&[("password", "pw")]).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 307);
        // same host, but plain http
        let same = crate::testutil::serve_raw(|h| {
            let host = h.lines().find_map(|l| l.strip_prefix("host: ")).unwrap().to_string();
            format!("HTTP/1.1 308 Permanent Redirect\r\nlocation: http://{host}/y\r\ncontent-length: 0\r\n\r\n")
        })
        .await;
        assert_eq!(api_client().post(&same).send().await.unwrap().status().as_u16(), 308);
    }
}
