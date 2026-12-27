//! Local HTTP proxy for previews. Qt Multimedia can't send headers, hotlink-protected hosts
//! want a Referer: Qt plays `http://127.0.0.1:<port>/<token>` and we fetch the real URL with
//! headers, passing Range through for seeking. Loopback only, only media we registered, each under
//! a random token.

use crate::preview::Media;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const KEEP: usize = 200;

#[derive(Clone)]
pub struct Proxy {
    port: u16,
    registry: Arc<Mutex<Registry>>,
}

#[derive(Default)]
struct Registry {
    media: HashMap<String, Media>,
    order: VecDeque<String>,
}

impl Proxy {
    pub async fn start(http: reqwest::Client) -> std::io::Result<Proxy> {
        // Delete old cache files that may have been left by crash
        #[cfg(windows)]
        for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("ffcache") {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let proxy = Proxy { port: listener.local_addr()?.port(), registry: Default::default() };
        let served = proxy.clone();
        tokio::spawn(async move {
            loop {
                // One client gone before it's accepted (Windows) mustn't end this.
                let Ok((sock, _)) = listener.accept().await else {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    continue;
                };
                let (proxy, http) = (served.clone(), http.clone());
                tokio::spawn(async move { proxy.serve(sock, &http).await });
            }
        });
        Ok(proxy)
    }

    pub fn register(&self, media: &Media) -> String {
        let token = format!("{:016x}{:016x}", getrandom::u64().unwrap(), getrandom::u64().unwrap());
        let mut r = self.registry.lock().unwrap();
        r.media.insert(token.clone(), media.clone());
        r.order.push_back(token.clone());
        while r.order.len() > KEEP {
            if let Some(old) = r.order.pop_front() {
                r.media.remove(&old);
            }
        }
        format!("http://127.0.0.1:{}/{token}", self.port)
    }

    async fn serve(&self, mut sock: TcpStream, http: &reqwest::Client) {
        let Some((method, path, range)) = read_head(&mut sock).await else { return };
        let media = self.registry.lock().unwrap().media.get(path.trim_start_matches('/')).cloned();
        let Some(media) = media.filter(|_| method == "GET" || method == "HEAD") else {
            return refuse(&mut sock, "404 Not Found").await;
        };
        let mut req = media.request(http, if method == "HEAD" { reqwest::Method::HEAD } else { reqwest::Method::GET });
        if let Some(range) = &range {
            req = req.header("range", range);
        }
        let mut upstream = match req.send().await {
            Ok(r) => r,
            Err(_) => return refuse(&mut sock, "502 Bad Gateway").await,
        };
        let status = upstream.status();
        if !status.is_success() {
            return refuse(&mut sock, &format!("{} {}", status.as_u16(), status.canonical_reason().unwrap_or(""))).await;
        }

        let from_start = status == reqwest::StatusCode::OK || range.as_deref().is_none_or(|r| r.trim().starts_with("bytes=0-"));
        // Before reading: reqwest's content_length() is what's left unread.
        let length = upstream.content_length();
        let mut first = Vec::new();
        let mut image = false;
        if from_start && method == "GET" {
            while first.len() < sniff_len(&first) {
                match upstream.chunk().await {
                    Ok(Some(chunk)) => first.extend_from_slice(&chunk),
                    _ => break,
                }
            }
            match sniff(&first) {
                None => return refuse(&mut sock, "415 Unsupported Media Type").await,
                kind => image = kind == Some(Kind::Image),
            }
            if image && length.is_some_and(|n| n > IMAGE_CAP) {
                return refuse(&mut sock, "413 Content Too Large").await;
            }
        }
        let mut head = format!("HTTP/1.1 {} {}\r\nconnection: close\r\n", status.as_u16(), status.canonical_reason().unwrap_or(""));
        for name in ["content-type", "content-length", "content-range", "accept-ranges", "last-modified", "etag"] {
            if let Some(v) = upstream.headers().get(name).and_then(|v| v.to_str().ok()) {
                head.push_str(&format!("{name}: {v}\r\n"));
            }
        }
        head.push_str("\r\n");
        if sock.write_all(head.as_bytes()).await.is_err() || method == "HEAD" || sock.write_all(&first).await.is_err() {
            return;
        }
        let mut sent = first.len() as u64;
        while let Ok(Some(chunk)) = upstream.chunk().await {
            sent += chunk.len() as u64;
            if (image && sent > IMAGE_CAP) || sock.write_all(&chunk).await.is_err() {
                return; // the player stopped or seeked elsewhere
            }
        }
    }
}

/// Qt holds a preview image whole in memory before decoding. Videos stream, no cap.
pub(crate) const IMAGE_CAP: u64 = 25 << 20;

#[derive(Debug, PartialEq)]
pub(crate) enum Kind {
    Image,
    Media,
}

pub(crate) fn sniff_len(b: &[u8]) -> usize {
    (id3_len(b) + 4).clamp(64, 1 << 20)
}

/// FFmpeg skips ID3v2 tags before it probes every demuxer on what follows.
fn id3_len(b: &[u8]) -> usize {
    let mut n = 0;
    while let Some(h) = b.get(n..n + 10).filter(|h| h.starts_with(b"ID3") && h[6..].iter().all(|&x| x < 0x80)) {
        n += 10 + h[6..].iter().fold(0, |size, &x| size << 7 | x as usize) + if h[5] & 0x10 != 0 { 10 } else { 0 };
    }
    n
}

/// Format of a body by its first bytes, if previews show it. Qt's decoders and FFmpeg pick by these
/// bytes, not the server's type, so this keeps every other installed decoder (TIFF, ICO, SVG, PSD,
/// HEIF, rare demuxers...) out of a link's reach.
pub(crate) fn sniff(b: &[u8]) -> Option<Kind> {
    let at = |i: usize, m: &[u8]| b.get(i..i + m.len()) == Some(m);
    let brands: Vec<&[u8]> = if at(4, b"ftyp") {
        let size = u32::from_be_bytes(b[..4].try_into().unwrap()) as usize;
        std::iter::once(&b[8..b.len().min(12)]).chain(b.get(16..size.min(b.len())).unwrap_or(&[]).as_chunks::<4>().0.iter().map(|c| c.as_slice())).collect()
    } else {
        Vec::new()
    };
    let brand = |names: &[&[u8]]| brands.iter().any(|b| names.contains(b));
    let tags = id3_len(b);
    // Not FF FE, the start of a UTF-16 text file.
    let audio = at(tags, b"fLaC") || b.get(tags..tags + 2).is_some_and(|s| s[0] == 0xff && s[1] & 0xe0 == 0xe0 && s[1] != 0xfe);
    if at(0, b"\x89PNG\r\n\x1a\n") || at(0, b"\xff\xd8\xff") || at(0, b"GIF87a") || at(0, b"GIF89a") || (at(0, b"RIFF") && at(8, b"WEBP")) || brand(&[b"avif", b"avis"]) {
        return Some(Kind::Image);
    }
    let heif = brand(&[b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1"]);
    let media = (!brands.is_empty() && !heif)
        || at(0, b"\x1a\x45\xdf\xa3")
        || at(0, b"OggS")
        || audio
        || (at(0, b"RIFF") && at(8, b"WAVE"));
    media.then_some(Kind::Media)
}

pub(crate) async fn refuse(sock: &mut TcpStream, status: &str) {
    let _ = sock.write_all(format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").as_bytes()).await;
}

pub(crate) async fn read_head_text(sock: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = sock.read(&mut chunk).await.ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > 16 * 1024 {
            return None;
        }
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

const HEAD_WAIT: std::time::Duration = if cfg!(test) { std::time::Duration::from_millis(300) } else { std::time::Duration::from_secs(15) };

async fn read_head(sock: &mut TcpStream) -> Option<(String, String, Option<String>)> {
    let head = tokio::time::timeout(HEAD_WAIT, read_head_text(sock)).await.ok()??;
    let mut lines = head.lines();
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_string(), first.next()?.to_string());
    let range = lines.find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("range")).map(|(_, v)| v.trim().to_string()));
    Some((method, path, range))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil;

    async fn get(url: &str, range: Option<&str>) -> (u16, String, String) {
        let mut req = reqwest::Client::new().get(url);
        if let Some(r) = range {
            req = req.header("range", r);
        }
        let r = req.send().await.unwrap();
        let status = r.status().as_u16();
        let content_range = r.headers().get("content-range").map_or(String::new(), |v| v.to_str().unwrap().to_string());
        (status, content_range, r.text().await.unwrap())
    }

    #[tokio::test]
    async fn stalls_end_with_an_error_in_bounded_time() {
        // An upstream that accepts and says nothing, and a local client that sends nothing.
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", silent.local_addr().unwrap());
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((s, _)) = silent.accept().await {
                held.push(s);
            }
        });
        let short = std::time::Duration::from_millis(300);
        let proxy = Proxy::start(crate::preview::client_within(short, short)).await.unwrap();
        let media = Media { url, user_agent: "A".into(), referrer: String::new(), headers: vec![], via: "direct", image: false };
        let local = proxy.register(&media);
        let (status, _, _) = tokio::time::timeout(std::time::Duration::from_secs(10), get(&local, None)).await.expect("ended in time");
        assert_eq!(status, 502);
        let mut idle = TcpStream::connect(("127.0.0.1", proxy.port)).await.unwrap();
        let mut b = [0u8; 1];
        let n = tokio::time::timeout(std::time::Duration::from_secs(10), idle.read(&mut b)).await.expect("closed in time");
        assert!(matches!(n, Ok(0) | Err(_)));
    }

    #[tokio::test]
    async fn streams_large_bodies_intact() {
        let body: String = "OggS".to_string() + &(0..600_000).map(|i| format!("{:09}\n", i)).collect::<String>();
        let served = body.clone();
        let upstream = testutil::serve_raw(move |req| {
            let range = req.lines().find_map(|l| l.strip_prefix("range: bytes=")).and_then(|r| r.trim().split_once('-'));
            match range {
                Some((a, _)) => {
                    let a: usize = a.parse().unwrap();
                    format!("HTTP/1.1 206 Partial Content\r\ncontent-range: bytes {a}-{}/{}\r\ncontent-length: {}\r\n\r\n{}", served.len() - 1, served.len(), served.len() - a, &served[a..])
                }
                None => format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{served}", served.len()),
            }
        })
        .await;
        let proxy = Proxy::start(reqwest::Client::new()).await.unwrap();
        let media = Media { url: format!("{upstream}big"), user_agent: "A".into(), referrer: String::new(), headers: vec![], via: "direct", image: false };
        let local = proxy.register(&media);
        let (status, _, got) = get(&local, None).await;
        assert_eq!(status, 200);
        assert!(got == body, "full body differs: {} vs {} bytes", got.len(), body.len());
        let (status, _, got) = get(&local, Some("bytes=4000000-")).await;
        assert_eq!(status, 206);
        assert!(got == body[4_000_000..], "range body differs: {} bytes", got.len());
    }

    #[tokio::test]
    async fn forwards_headers_and_ranges_for_registered_media_only() {
        let upstream = testutil::serve_raw(|req| {
            let header = |name: &str| req.lines().find_map(|l| l.strip_prefix(name)).unwrap_or("").trim().to_string();
            let body = format!("OggS ua={} referer={} cookie={}", header("user-agent:"), header("referer:"), header("cookie:"));
            match req.lines().find(|l| l.starts_with("range:")) {
                Some(_) => format!("HTTP/1.1 206 Partial Content\r\ncontent-range: bytes 0-3/99\r\ncontent-length: 4\r\n\r\n{}", &body[..4]),
                None => format!("HTTP/1.1 200 OK\r\ncontent-type: video/mp4\r\ncontent-length: {}\r\n\r\n{body}", body.len()),
            }
        })
        .await;
        let proxy = Proxy::start(reqwest::Client::new()).await.unwrap();
        let media = Media {
            url: format!("{upstream}clip.mp4"),
            user_agent: "TestAgent".into(),
            referrer: "https://site.example/post/1".into(),
            headers: vec!["Cookie: a=1".into()],
            via: "page",
            image: false,
        };
        let local = proxy.register(&media);
        assert!(local.starts_with("http://127.0.0.1:"));
        let (status, _, body) = get(&local, None).await;
        assert_eq!((status, body.as_str()), (200, "OggS ua=testagent referer=https://site.example/post/1 cookie=a=1"));
        let (status, content_range, body) = get(&local, Some("bytes=0-3")).await;
        assert_eq!((status, content_range.as_str(), body.as_str()), (206, "bytes 0-3/99", "OggS"));
        let unknown = format!("http://127.0.0.1:{}/0000", proxy.port);
        assert_eq!(get(&unknown, None).await.0, 404);
    }

    #[test]
    fn sniffs_only_preview_formats() {
        let ftyp = |major: &[u8], compat: &[u8]| [&[0, 0, 0, 16 + compat.len() as u8][..], b"ftyp", major, b"\0\0\0\0", compat].concat();
        assert_eq!(sniff(b"\xff\xfe1\0\n\0"), None, "UTF-16 subtitles");
        for image in [&b"\x89PNG\r\n\x1a\n...."[..], b"\xff\xd8\xff\xe0", b"GIF89a", b"RIFF\0\0\0\0WEBPVP8 ", &ftyp(b"avif", b"mif1"), &ftyp(b"mif1", b"avifmiaf")] {
            assert_eq!(sniff(image), Some(Kind::Image), "{image:?}");
        }
        for media in [&ftyp(b"isom", b"mp41")[..], &ftyp(b"qt  ", b""), b"\x1a\x45\xdf\xa3\x01", b"OggS", b"fLaC", b"\xff\xfb\x90", b"RIFF\0\0\0\0WAVEfmt ", b"ID3\x04\0\0\0\0\0\x02..\xff\xfb\x90", b"ID3\x04\0\0\0\0\0\0ID3\x03\0\x10\0\0\0\0..........fLaC"] {
            assert_eq!(sniff(media), Some(Kind::Media), "{media:?}");
        }
        for other in [&b"BM6\0\0\0"[..], b"II*\0", b"\0\0\x01\0", b"<svg xmlns", &ftyp(b"heic", b"mif1"), b"\xff\x0a", b"<!doctype html>", b"", b"\x89P", b"#EXTM3U\n", b"ID3\x04", b"ID3\x04\0\0\0\0\0\0BM6\0\0\0", b"ID3\x04\0\0\0\0\x01\0\xff\xfb"] {
            assert_eq!(sniff(other), None, "{other:?}");
        }
    }

    #[tokio::test]
    async fn refuses_other_formats_and_huge_images() {
        let upstream = testutil::serve_raw(|req| match req.lines().next().unwrap_or("") {
            l if l.contains("/page") => "HTTP/1.1 200 OK\r\ncontent-type: image/png\r\ncontent-length: 15\r\n\r\n<!doctype html>".into(),
            l if l.contains("/huge") => format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\nGIF89a", IMAGE_CAP + 1),
            l if l.contains("/gone") => "HTTP/1.1 404 Not Found\r\ncontent-length: 9\r\n\r\nOggS gone".into(),
            l if l.contains("/partial") => "HTTP/1.1 206 Partial Content\r\ncontent-length: 4\r\n\r\nII*\0".into(),
            l if l.contains("/zero") => "HTTP/1.1 206 Partial Content\r\ncontent-range: bytes 00-3/4\r\ncontent-length: 4\r\n\r\nII*\0".into(),
            l if l.contains("/203") => "HTTP/1.1 203 Non-Authoritative Information\r\ncontent-length: 4\r\n\r\nII*\0".into(),
            _ => "HTTP/1.1 200 OK\r\ncontent-length: 8\r\n\r\nGIF89a;;".into(),
        })
        .await;
        let proxy = Proxy::start(reqwest::Client::new()).await.unwrap();
        let fetch = |path: &str| {
            let local = proxy.register(&Media { url: format!("{upstream}{path}"), user_agent: "A".into(), referrer: String::new(), headers: vec![], via: "direct", image: true });
            async move { get(&local, None).await }
        };
        assert_eq!(fetch("page").await.0, 415);
        assert_eq!(fetch("huge").await.0, 413);
        assert_eq!(fetch("gone").await, (404, String::new(), String::new()));
        for path in ["partial", "zero", "203"] {
            assert_eq!(fetch(path).await.0, 415, "the upstream's reply can't skip the sniff: {path}");
        }
        assert_eq!(fetch("small.gif").await, (200, String::new(), "GIF89a;;".into()));
    }
}
