//! Local forward proxy for gallery-dl (and its yt-dlp): they look names up and follow
//! redirects themselves, so every connection they make comes through here instead. CONNECT and
//! absolute-form GET/HEAD only. Each target is resolved once, refused unless every address is
//! public, and connected by that address (no second lookup to rebind). Through a system proxy,
//! which looks names up itself, only local names and addresses are refused.

use crate::preview::public;
use crate::proxy::{read_head_text, refuse};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

const STEP: Duration = Duration::from_secs(15);

pub async fn args() -> Option<Vec<String>> {
    static PORT: tokio::sync::OnceCell<Option<u16>> = tokio::sync::OnceCell::const_new();
    let port = (*PORT.get_or_init(|| async { start(dev_env!("FCQ_PREVIEW_LOCAL").is_some()).await.map_err(|e| eprintln!("egress proxy: {e}")).ok() }).await)?;
    let url = format!("http://127.0.0.1:{port}");
    let opts = ["proxy-env=false".to_string(), format!("extractor.ytdl.raw-options.proxy={url}")];
    Some(["--proxy".into(), url].into_iter().chain(opts.into_iter().flat_map(|o| ["-o".into(), o])).collect())
}

async fn start(local_ok: bool) -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    tokio::spawn(async move {
        loop {
            // One client gone before it's accepted (Windows) mustn't end this.
            let Ok((sock, _)) = listener.accept().await else {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                continue;
            };
            tokio::spawn(serve(sock, local_ok));
        }
    });
    Ok(port)
}

struct Request {
    connect: bool,
    method: String,
    host: String,
    port: u16,
    target: String,
    headers: String,
}

fn parse(head: &str) -> Result<Request, &'static str> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    if method == "CONNECT" {
        let (host, port) = target.rsplit_once(':').ok_or("400 Bad Request")?;
        let port = port.parse().map_err(|_| "400 Bad Request")?;
        return Ok(Request { connect: true, method: method.into(), host: host.trim_matches(['[', ']']).into(), port, target: target.into(), headers: String::new() });
    }
    if method != "GET" && method != "HEAD" {
        return Err("405 Method Not Allowed");
    }
    let url = reqwest::Url::parse(target).ok().filter(|u| u.scheme() == "http").ok_or("400 Bad Request")?;
    let host = url.host_str().ok_or("400 Bad Request")?.trim_matches(['[', ']']).to_string();
    // Hop-by-hop headers go: one request per connection.
    let headers = lines
        .filter(|l| !l.is_empty() && !["proxy-", "connection", "keep-alive"].iter().any(|p| l.to_lowercase().starts_with(p)))
        .fold(String::new(), |s, l| s + l + "\r\n");
    Ok(Request { connect: false, method: method.into(), host, port: url.port_or_known_default().unwrap_or(80), target: target.into(), headers })
}

enum Via {
    Direct,
    Socks { addr: (String, u16), login: Option<(String, String)> },
    Http { addr: (String, u16), auth: Option<String> },
    Refused,
}

/// `true`: the proxy looks names up, so ours isn't checked (its network isn't the user's LAN).
fn via(connect: bool, host: &str, port: u16) -> (Via, bool) {
    if let Some(m) = crate::net::manual() {
        return (Via::Socks { addr: (m.host, m.port), login: Some((m.user, m.password)).filter(|(u, _)| !u.is_empty()) }, false);
    }
    let host = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    match crate::net::system_proxy(&format!("{}://{host}:{port}/", if connect { "https" } else { "http" })) {
        Some(p) => (upstream(&p), true),
        None => (Via::Direct, false),
    }
}

fn upstream(p: &hyper_util::client::proxy::matcher::Intercept) -> Via {
    let u = p.uri();
    let default = match u.scheme_str() {
        Some("http") => 80,
        // TLS to a proxy isn't spoken; plain TCP would send its login unencrypted.
        Some("https") => return Via::Refused,
        _ => 1080,
    };
    let addr = (u.host().unwrap_or("").trim_matches(['[', ']']).to_string(), u.port_u16().unwrap_or(default));
    if u.scheme_str().is_some_and(|s| s.starts_with("socks5")) {
        return Via::Socks { addr, login: p.raw_auth().filter(|(u, _)| !u.is_empty()).map(|(u, p)| (u.to_string(), p.to_string())) };
    }
    Via::Http { addr, auth: p.basic_auth().and_then(|a| a.to_str().ok()).map(str::to_string) }
}

pub(crate) fn local_name(host: &str) -> bool {
    let h = host.trim_end_matches('.').to_lowercase();
    let h = reqwest::Url::parse(&format!("http://{h}/")).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or(h);
    if let Ok(ip) = h.parse::<IpAddr>() {
        return !public(ip);
    }
    // A name without a dot is the user's own network's (a search domain).
    !h.contains('.') || h.ends_with(".localhost") || h.ends_with(".local")
}

async fn serve(mut client: TcpStream, local_ok: bool) {
    let req = match timeout(STEP, read_head_text(&mut client)).await {
        Ok(Some(head)) => parse(&head),
        _ => return,
    };
    let req = match req {
        Ok(r) => r,
        Err(status) => return refuse(&mut client, status).await,
    };
    let (via, by_name) = via(req.connect, &req.host, req.port);
    let mut up = match timeout(STEP, open(&req, &via, by_name, local_ok)).await {
        Ok(Ok(s)) => s,
        Ok(Err(status)) => return refuse(&mut client, status).await,
        Err(_) => return refuse(&mut client, "504 Gateway Timeout").await,
    };
    let sent = if req.connect {
        client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await
    } else {
        // An HTTP proxy wants the absolute form.
        let target = if matches!(via, Via::Http { .. }) { req.target.clone() } else { origin_form(&req.target) };
        let auth = match &via {
            Via::Http { auth: Some(a), .. } => format!("Proxy-Authorization: {a}\r\n"),
            _ => String::new(),
        };
        up.write_all(format!("{} {target} HTTP/1.1\r\n{}{auth}Connection: close\r\n\r\n", req.method, req.headers).as_bytes()).await
    };
    if sent.is_ok() {
        let _ = tokio::io::copy_bidirectional(&mut client, &mut up).await;
    }
}

fn origin_form(target: &str) -> String {
    let Ok(u) = reqwest::Url::parse(target) else { return "/".into() };
    u.query().map_or(u.path().to_string(), |q| format!("{}?{q}", u.path()))
}

async fn open(req: &Request, via: &Via, by_name: bool, local_ok: bool) -> Result<TcpStream, &'static str> {
    let (host, port) = (req.host.as_str(), req.port);
    if by_name {
        if !local_ok && local_name(host) {
            return Err("403 Forbidden");
        }
        return match via {
            Via::Socks { addr, login } => socks5(addr, login, Target::Name(host), port).await,
            Via::Http { addr, auth } => http_proxy(addr, auth, req).await,
            Via::Direct | Via::Refused => Err("502 Bad Gateway"),
        };
    }
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port)).await.map_err(|_| "502 Bad Gateway")?.collect();
    if addrs.is_empty() {
        return Err("502 Bad Gateway");
    }
    if !local_ok && !addrs.iter().all(|a| public(a.ip())) {
        return Err("403 Forbidden");
    }
    match via {
        Via::Socks { addr, login } => socks5(addr, login, Target::Ip(addrs[0].ip()), port).await,
        _ => TcpStream::connect(&addrs[..]).await.map_err(|_| "502 Bad Gateway"),
    }
}

fn bad<E>(_: E) -> &'static str {
    "502 Bad Gateway"
}

enum Target<'a> {
    Name(&'a str),
    Ip(IpAddr),
}

async fn socks5(proxy: &(String, u16), login: &Option<(String, String)>, target: Target<'_>, port: u16) -> Result<TcpStream, &'static str> {
    let mut s = TcpStream::connect((proxy.0.as_str(), proxy.1)).await.map_err(bad)?;
    s.write_all(if login.is_some() { &[5, 2, 0, 2][..] } else { &[5, 1, 0][..] }).await.map_err(bad)?;
    let mut buf = [0u8; 2];
    s.read_exact(&mut buf).await.map_err(bad)?;
    if buf[0] != 5 {
        return Err("502 Bad Gateway");
    }
    if buf[1] == 2 {
        let (user, pw) = login.as_ref().ok_or("502 Bad Gateway")?;
        let (ul, pl) = (u8::try_from(user.len()).map_err(bad)?, u8::try_from(pw.len()).map_err(bad)?);
        s.write_all(&[&[1, ul][..], user.as_bytes(), &[pl], pw.as_bytes()].concat()).await.map_err(bad)?;
        s.read_exact(&mut buf).await.map_err(bad)?;
        if buf[1] != 0 {
            return Err("502 Bad Gateway");
        }
    } else if buf[1] != 0 {
        return Err("502 Bad Gateway");
    }
    let mut ask = vec![5, 1, 0];
    match target {
        Target::Ip(IpAddr::V4(a)) => ask.extend([&[1][..], &a.octets()].concat()),
        Target::Ip(IpAddr::V6(a)) => ask.extend([&[4][..], &a.octets()].concat()),
        Target::Name(n) => ask.extend([&[3, u8::try_from(n.len()).map_err(bad)?][..], n.as_bytes()].concat()),
    }
    ask.extend(port.to_be_bytes());
    s.write_all(&ask).await.map_err(bad)?;
    let mut head = [0u8; 4];
    s.read_exact(&mut head).await.map_err(bad)?;
    if head[1] != 0 {
        return Err("502 Bad Gateway");
    }
    let left = match head[3] {
        1 => 4,
        4 => 16,
        _ => usize::from(s.read_u8().await.map_err(bad)?),
    } + 2;
    s.read_exact(&mut vec![0u8; left]).await.map_err(bad)?;
    Ok(s)
}

async fn http_proxy(proxy: &(String, u16), auth: &Option<String>, req: &Request) -> Result<TcpStream, &'static str> {
    let mut s = TcpStream::connect((proxy.0.as_str(), proxy.1)).await.map_err(bad)?;
    if req.connect {
        let target = &req.target;
        let auth = auth.as_ref().map_or(String::new(), |a| format!("Proxy-Authorization: {a}\r\n"));
        s.write_all(format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n{auth}\r\n").as_bytes()).await.map_err(bad)?;
        let reply = read_head_text(&mut s).await.ok_or("502 Bad Gateway")?;
        if reply.split(' ').nth(1) != Some("200") {
            return Err("502 Bad Gateway");
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn raw(port: u16, request: &str) -> (TcpStream, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(request.as_bytes()).await.unwrap();
        let reply = read_head_text(&mut s).await.unwrap();
        (s, reply)
    }

    fn addr(url: &str) -> String {
        url.trim_start_matches("http://").trim_end_matches('/').to_string()
    }

    #[tokio::test]
    async fn refuses_local_targets() {
        let port = start(false).await.unwrap();
        let site = addr(&crate::testutil::serve_raw(|_| panic!("reached")).await);
        for request in [
            format!("CONNECT {site} HTTP/1.1\r\n\r\n"),
            format!("GET http://{site}/ HTTP/1.1\r\n\r\n"),
            format!("CONNECT localhost:{} HTTP/1.1\r\n\r\n", site.split(':').nth(1).unwrap()),
            "GET http://localhost:9/ HTTP/1.1\r\n\r\n".into(),
            "CONNECT 192.168.1.1:80 HTTP/1.1\r\n\r\n".into(),
        ] {
            assert!(raw(port, &request).await.1.starts_with("HTTP/1.1 403"), "{request}");
        }
        assert!(raw(port, "POST http://example.com/ HTTP/1.1\r\n\r\n").await.1.starts_with("HTTP/1.1 405"));
    }

    #[test]
    fn a_system_proxy_becomes_the_upstream() {
        let up = |proxy: &str, dst: &str| upstream(&hyper_util::client::proxy::matcher::Matcher::builder().all(proxy).build().intercept(&dst.parse().unwrap()).unwrap());
        assert!(matches!(up("socks5h://me:p%40ss@10.0.0.1", "https://example.com:443/"), Via::Socks { addr, login: Some((u, p)) } if addr == ("10.0.0.1".to_string(), 1080) && u == "me" && p == "p@ss"));
        assert!(matches!(up("socks5://[::1]:9050", "http://example.com:80/"), Via::Socks { addr, login: None } if addr == ("::1".to_string(), 9050)));
        assert!(matches!(up("proxy.corp:3128", "https://[2001:db8::1]:443/"), Via::Http { addr, auth: None } if addr == ("proxy.corp".to_string(), 3128)));
        assert!(matches!(up("http://me:pw@proxy.corp", "http://example.com:80/"), Via::Http { addr, auth: Some(a) } if addr == ("proxy.corp".to_string(), 80) && a == "Basic bWU6cHc="));
        assert!(matches!(up("https://me:pw@proxy.corp", "https://example.com:443/"), Via::Refused));
    }

    #[test]
    fn local_names() {
        for h in ["localhost", "a.localhost", "printer.local", "127.0.0.1", "10.0.0.5", "::1", "192.168.1.1", "fe80::1", "router", "127.1", "0x7f.1", "0177.0.0.1", "127.1."] {
            assert!(local_name(h), "{h}");
        }
        for h in ["example.com", "8.8.8.8", "localhost.example.com", "2001:4860:4860::8888"] {
            assert!(!local_name(h), "{h}");
        }
    }

    #[tokio::test]
    async fn refuses_local_names_before_a_proxy() {
        let by_name = |host: &str| Request { connect: true, method: "CONNECT".into(), host: host.into(), port: 80, target: format!("{host}:80"), headers: String::new() };
        // The proxy address is dead: only a refusal before forwarding gives 403.
        let via = Via::Http { addr: ("127.0.0.1".into(), 1), auth: None };
        for h in ["10.0.0.1", "localhost", "169.254.169.254"] {
            assert_eq!(open(&by_name(h), &via, true, false).await.err(), Some("403 Forbidden"), "{h}");
        }
        assert_eq!(open(&by_name("example.com"), &via, true, false).await.err(), Some("502 Bad Gateway"));
    }

    #[tokio::test]
    async fn relays_to_an_allowed_target() {
        let port = start(true).await.unwrap();
        let site = crate::testutil::serve_raw(|h| format!("HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}", if h.starts_with("get /a?b=1 ") && !h.contains("proxy-") { "ok" } else { "no" })).await;
        let http = reqwest::Client::builder().no_proxy().proxy(reqwest::Proxy::all(format!("http://127.0.0.1:{port}")).unwrap()).build().unwrap();
        assert_eq!(http.get(format!("{site}a?b=1")).send().await.unwrap().text().await.unwrap(), "ok");

        let (mut s, reply) = raw(port, &format!("CONNECT {} HTTP/1.1\r\n\r\n", addr(&site))).await;
        assert!(reply.starts_with("HTTP/1.1 200"));
        s.write_all(b"GET /a?b=1 HTTP/1.1\r\n\r\n").await.unwrap();
        assert!(read_head_text(&mut s).await.unwrap().starts_with("HTTP/1.1 200"));
    }

    #[tokio::test]
    async fn a_client_that_leaves_ends_the_relay() {
        let port = start(true).await.unwrap();
        let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = raw(port, &format!("CONNECT {} HTTP/1.1\r\n\r\n", target.local_addr().unwrap())).await;
        let (mut up, _) = target.accept().await.unwrap();
        drop(client);
        assert_eq!(timeout(Duration::from_secs(5), up.read(&mut [0u8; 1])).await.unwrap().unwrap(), 0);
    }

    #[tokio::test]
    async fn chains_through_a_socks_login() {
        let socks = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let socks_port = socks.local_addr().unwrap().port();
        let seen = tokio::spawn(async move {
            let (mut s, _) = socks.accept().await.unwrap();
            let mut b = [0u8; 64];
            s.read_exact(&mut b[..4]).await.unwrap();
            s.write_all(&[5, 2]).await.unwrap();
            let n = s.read(&mut b).await.unwrap();
            let login = b[..n].to_vec();
            s.write_all(&[1, 0]).await.unwrap();
            let n = s.read(&mut b).await.unwrap();
            s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
            (login, b[..n].to_vec())
        });
        let to = ("127.0.0.1".to_string(), socks_port);
        socks5(&to, &Some(("me".into(), "pw".into())), Target::Ip("1.2.3.4".parse().unwrap()), 443).await.unwrap();
        let (login, ask) = seen.await.unwrap();
        assert_eq!(login, b"\x01\x02me\x02pw");
        assert_eq!(ask, [5, 1, 0, 1, 1, 2, 3, 4, 1, 187]);
    }

    #[tokio::test]
    async fn chains_through_an_http_proxy_login() {
        let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let to = ("127.0.0.1".to_string(), proxy.local_addr().unwrap().port());
        let seen = tokio::spawn(async move {
            let mut heads = Vec::new();
            for answer in ["HTTP/1.1 200 Connection established\r\n\r\n", "HTTP/1.1 407 Proxy Authentication Required\r\n\r\n"] {
                let (mut s, _) = proxy.accept().await.unwrap();
                heads.push(read_head_text(&mut s).await.unwrap());
                s.write_all(answer.as_bytes()).await.unwrap();
            }
            heads
        });
        let req = Request { connect: true, method: "CONNECT".into(), host: "example.com".into(), port: 443, target: "example.com:443".into(), headers: String::new() };
        let auth = Some("Basic bWU6cHc=".to_string());
        assert!(http_proxy(&to, &auth, &req).await.is_ok());
        assert_eq!(http_proxy(&to, &auth, &req).await.err(), Some("502 Bad Gateway"), "a refused login");
        let head = &seen.await.unwrap()[0];
        assert!(head.starts_with("CONNECT example.com:443 HTTP/1.1\r\n") && head.contains("Proxy-Authorization: Basic bWU6cHc="), "{head}");
    }
}
