use crate::branding::USER_AGENT;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};
use std::time::Duration;
use tokio::process::Command;

pub const NOTHING: &str = "Nothing to preview here.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Media {
    pub url: String,
    pub user_agent: String,
    pub referrer: String,
    pub headers: Vec<String>,
    #[serde(skip_deserializing)]
    pub via: &'static str,
    pub image: bool,
}

impl Media {
    fn plain(url: String, via: &'static str) -> Media {
        Media { url, user_agent: AGENT.into(), referrer: String::new(), headers: Vec::new(), via, image: false }
    }

    pub fn request(&self, http: &reqwest::Client, method: reqwest::Method) -> reqwest::RequestBuilder {
        let mut req = http.request(method, &self.url).header("user-agent", &self.user_agent);
        if !self.referrer.is_empty() {
            req = req.header("referer", &self.referrer);
        }
        for h in &self.headers {
            if let Some((name, value)) = h.split_once(':') {
                req = req.header(name.trim(), value.trim());
            }
        }
        req
    }
}

pub async fn check(http: &reqwest::Client, media: &Media) -> String {
    let mut r = match media.request(http, reqwest::Method::GET).header("range", "bytes=0-").timeout(Duration::from_secs(10)).send().await {
        Ok(r) => r,
        Err(e) => return format!("no answer: {e}"),
    };
    let mut line = status(&r);
    // The whole size: after "/" in Content-Range, else the length of a server ignoring Range.
    let size = r.headers().get("content-range").and_then(|v| v.to_str().ok()?.rsplit_once('/')?.1.parse::<u64>().ok()).or(r.content_length());
    if r.status().is_success() {
        let mut first = Vec::new();
        while first.len() < crate::proxy::sniff_len(&first)
            && let Ok(Some(chunk)) = r.chunk().await
        {
            first.extend_from_slice(&chunk);
        }
        match crate::proxy::sniff(&first) {
            None => line.push_str(", not a format previews show (refused)"),
            Some(crate::proxy::Kind::Image) if size.is_some_and(|n| n > crate::proxy::IMAGE_CAP) => line.push_str(", an image over 25 MB (refused)"),
            Some(_) => {}
        }
    }
    line
}

fn status(r: &reqwest::Response) -> String {
    let challenge = r.headers().get("cf-mitigated").is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"challenge"));
    format!("{}{}", r.status(), if challenge { ", blocked by Cloudflare's browser check" } else { "" })
}

/// Browser-like agent: some hosts refuse requests without one (catbox).
pub const AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";
/// Sites that ask clients to identify themselves (Danbooru's Cloudflare also blocks fake browser
/// agents).
const HONEST_SITES: [&str; 2] = ["donmai.us", "f-list.net"];

pub fn agent_for(url: &str) -> &'static str {
    let host = reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_lowercase)).unwrap_or_default();
    if HONEST_SITES.iter().any(|s| host == *s || host.ends_with(&format!(".{s}"))) { USER_AGENT.as_str() } else { AGENT }
}
const MEDIA_EXTENSIONS: [&str; 18] = ["jpg", "jpeg", "png", "gif", "webp", "avif", "mp4", "webm", "mov", "m4v", "mkv", "mp3", "m4a", "ogg", "oga", "opus", "flac", "wav"];
const IMAGE_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "gif", "webp", "avif"];
/// gallery-dl's yt-dlp: one file with audio and video (no merging), 720p if offered, video alone if
/// need be. Not HLS, which the proxy refuses.
const YTDL_FORMAT: &str = "b[height<=720][protocol~='^https?$']/b[protocol~='^https?$']/bv[height<=720][protocol~='^https?$']/bv[protocol~='^https?$']";

/// Redirects only to links `previewable` allows, names only to public addresses (unless a system
/// proxy looks them up): neither a redirect nor a public name pointing at a private address can aim
/// a link at this machine or LAN.
/// gallery-dl isn't held to this: its requests go through `egress`.
pub fn client() -> reqwest::Client {
    client_within(std::time::Duration::from_secs(15), std::time::Duration::from_secs(30))
}

/// The read timeout is per read: a paused stream stays open.
pub(crate) fn client_within(connect: std::time::Duration, read: std::time::Duration) -> reqwest::Client {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() < 5 && previewable(attempt.url().as_str()) { attempt.follow() } else { attempt.stop() }
    });
    let local_ok = dev_env!("FCQ_PREVIEW_LOCAL").is_some();
    let system = ["http://example.com/", "https://example.com/"].iter().filter_map(|d| crate::net::system_proxy(d)?.uri().host().map(|h| h.trim_matches(['[', ']']).to_string()));
    let proxies = system.chain(crate::net::manual().map(|m| m.host)).map(|h| h.to_lowercase()).collect();
    // reqwest's own Referer after a redirect is the whole previous address.
    crate::net::builder().connect_timeout(connect).read_timeout(read).redirect(policy).referer(false).dns_resolver(PublicOnly { local_ok, proxies }).build().unwrap_or_default()
}

/// Public addresses only (DNS rebinding: a public name may point at 127.0.0.1 or a router).
struct PublicOnly {
    local_ok: bool,
    proxies: Vec<String>,
}

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let local_ok = self.local_ok || self.proxies.contains(&name.as_str().to_lowercase());
        Box::pin(async move {
            let host = name.as_str().to_string();
            let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.filter(|a| local_ok || public(a.ip())).collect();
            if addrs.is_empty() {
                return Err(format!("{host} resolves only to local addresses").into());
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// What each lookup step did, for the preview log (`dev`): empty lookups are logged, all of them
/// with `FCQ_DEBUG_PREVIEW=1`. The second field is the host the link redirected to, if another
/// site.
#[derive(Default)]
pub struct Trace(pub Vec<String>, pub String);

impl Trace {
    fn landed(&mut self, url: &str, end: &reqwest::Url) {
        if site_root(url) != site_root(end.as_str()) {
            self.1 = end.host_str().unwrap_or("").trim_start_matches("www.").to_string();
        }
    }

    fn note(&mut self, line: String) {
        self.0.push(line);
    }

    fn fail<T>(&mut self, line: String) -> Option<T> {
        self.note(line);
        None
    }
}

pub fn verbose() -> bool {
    static ON: LazyLock<bool> = LazyLock::new(|| dev_env!("FCQ_DEBUG_PREVIEW").is_some());
    *ON
}

fn http_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// http(s), not this machine or the LAN, so a link can't make us poke the router or local services.
/// Literal host only. The client checks what names resolve to.
pub fn previewable(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    if !matches!(u.scheme(), "http" | "https") {
        return false;
    }
    let local_ok = dev_env!("FCQ_PREVIEW_LOCAL").is_some();
    let Some(host) = u.host_str() else { return false };
    // The site's own pages never preview (static.f-list.net, the image host, still does).
    if ["f-list.net", "www.f-list.net", "wiki.f-list.net"].contains(&host.to_lowercase().as_str()) {
        return false;
    }
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let dev = local_ok && host.parse::<IpAddr>().map_or(true, |ip| ip.is_loopback());
    dev || !crate::egress::local_name(host)
}

pub(crate) fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_multicast()
                || a == 0                          // 0.0.0.0/8 ("this network", 0.0.0.0 reaches this machine)
                || a >= 240                        // reserved, and the broadcast address
                || (a == 100 && b & 0xc0 == 64)    // 100.64.0.0/10, carrier-grade NAT
                || (a == 192 && b == 0 && c == 0)  // 192.0.0.0/24, protocol assignments
                || (a == 198 && b & 0xfe == 18))   // 198.18.0.0/15, benchmarking
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            let embedded = |hi: u16, lo: u16| public(IpAddr::V4(std::net::Ipv4Addr::from((u32::from(hi) << 16) | u32::from(lo))));
            !(v6.is_loopback() || v6.is_unspecified() || v6.is_multicast()
                || s[0] & 0xfe00 == 0xfc00         // unique local
                || s[0] & 0xffc0 == 0xfe80         // link-local
                || s[0] & 0xffc0 == 0xfec0)        // site-local (deprecated, still routed by some)
                // IPv4 inside: mapped/compatible (::ffff:a.b.c.d, ::a.b.c.d), NAT64 (64:ff9b::/96)
                // and 6to4 (2002::/16) reach it via a gateway.
                && v6.to_ipv4().is_none_or(|v4| public(IpAddr::V4(v4)))
                && (s[..6] != [0x64, 0xff9b, 0, 0, 0, 0] || embedded(s[6], s[7]))
                && s[..3] != [0x64, 0xff9b, 1]     // 64:ff9b:1::/48, a network's own NAT64
                && (s[0] != 0x2002 || embedded(s[1], s[2]))
        }
    }
}

fn extension(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or("");
    last.rsplit_once('.').map_or(String::new(), |(_, ext)| ext.to_lowercase())
}

fn media_extension(url: &str) -> bool {
    MEDIA_EXTENSIONS.contains(&extension(url).as_str())
}

/// Last two labels of the host: wrong under co.uk-style suffixes.
fn site_root(url: &str) -> String {
    let Ok(u) = reqwest::Url::parse(url) else { return String::new() };
    let host = u.host_str().unwrap_or("");
    let labels: Vec<&str> = host.split('.').collect();
    let site = if labels.len() > 2 && host.parse::<IpAddr>().is_err() { labels[labels.len() - 2..].join(".") } else { host.to_string() };
    format!("{}://{site}/", u.scheme())
}

fn own_host(url: &str) -> String {
    reqwest::Url::parse(url).map(|u| u.origin().ascii_serialization() + "/").unwrap_or_default()
}

pub async fn resolve(http: &reqwest::Client, url: &str, t: &mut Trace) -> Result<Media, String> {
    let mut found = find(http, url, t).await?;
    found.image |= IMAGE_EXTENSIONS.contains(&extension(&found.url).as_str());
    if found.user_agent == AGENT {
        found.user_agent = agent_for(&found.url).into();
    }
    // The whole host: Fandom's static.wikia.nocookie.net 404s on https://nocookie.net/.
    if found.referrer.is_empty() {
        found.referrer = own_host(if found.via == "direct" { &found.url } else { url });
    }
    Ok(found)
}

/// Rewrites for links the steps below get wrong: a `.gif` counts as a direct link before the tools
/// run, and Imgur's mp4 is a tenth of its gif.
static RULES: LazyLock<Vec<(Regex, fn(&regex::Captures) -> String)>> = LazyLock::new(|| {
    let r = |p: &str| Regex::new(p).unwrap();
    vec![
        (r(r"^https?://i\.imgur\.com/([A-Za-z0-9]+)\.gifv?(?:[?#].*)?$"), |c| format!("https://i.imgur.com/{}.mp4", &c[1])),
    ]
});

fn site_rule(url: &str) -> Option<String> {
    RULES.iter().find_map(|(re, rule)| re.captures(url).map(|c| rule(&c)))
}

async fn find(http: &reqwest::Client, url: &str, t: &mut Trace) -> Result<Media, String> {
    let url = &match site_rule(url) {
        Some(to) if previewable(&to) => {
            t.note(format!("site rule: {to}"));
            to
        }
        _ => url.to_string(),
    };
    if !previewable(url) {
        return Err("No previews for this kind of link.".into());
    }
    let (landed, kind) = head(http, url, t).await.unwrap_or_default();
    // A page's address can end like a file: Wikipedia's File:Example.jpg.
    if media_extension(url) && !kind.starts_with("text/html") {
        t.note("direct link (media file extension)".into());
        return Ok(Media::plain(url.to_string(), "direct"));
    }
    if ["image/", "video/", "audio/"].iter().any(|m| kind.starts_with(m)) {
        return Ok(Media { image: kind.starts_with("image/"), ..Media::plain(landed, "direct") });
    }
    if let Some(m) = gallery_dl(url, t).await {
        if m.url == *url && kind.starts_with("text/html") {
            t.note("gallery-dl: took the page for a file".into());
        } else if previewable(&m.url) {
            t.note(format!("gallery-dl: {}", m.url));
            return Ok(m);
        } else {
            t.note(format!("gallery-dl: not previewable: {}", m.url));
        }
    }
    match page_meta(http, url, t).await {
        Some(found) if previewable(&found) => {
            t.note(format!("page: {found}"));
            return Ok(Media::plain(found, "page"));
        }
        Some(found) => t.note(format!("page: not previewable: {found}")),
        None => {}
    }
    Err(NOTHING.into())
}

async fn head(http: &reqwest::Client, url: &str, t: &mut Trace) -> Option<(String, String)> {
    let r = match http.head(url).header("user-agent", agent_for(url)).header("referer", own_host(url)).timeout(Duration::from_secs(6)).send().await {
        Ok(r) => r,
        Err(e) => return t.fail(format!("HEAD failed: {e}")),
    };
    let kind = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
    t.note(format!("HEAD: {} {kind}", status(&r)));
    t.landed(url, r.url());
    r.status().is_success().then(|| (r.url().to_string(), kind))
}

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();

pub fn use_program(gallery_dl: &str) {
    let _ = PROGRAM.set(program_path("gallery-dl", gallery_dl));
}

/// Own `tools/` folder so `/usr/bin/fcq` doesn't take `/usr/bin/gallery-dl` over a newer one earlier
/// in PATH.
fn program_path(name: &str, setting: &str) -> PathBuf {
    let setting = setting.trim();
    if !setting.is_empty() {
        return crate::settings::expand_dir(setting).unwrap_or_else(|| setting.into());
    }
    bundled(name).unwrap_or_else(|| name.into())
}

/// An AppImage's copy is on a read-only mount, where gallery-dl can't update itself (it writes next
/// to the old file): there we run a copy in the cache folder, recopied when a newer one ships.
fn bundled(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let shipped = exe.parent()?.join("tools").join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    if !shipped.is_file() {
        return None;
    }
    if std::env::var_os("APPIMAGE").is_none() {
        return Some(shipped);
    }
    Some(writable_copy(&shipped, &crate::settings::cache_dir().join("tools")).unwrap_or(shipped))
}

fn writable_copy(file: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    let copy = dir.join(file.file_name().unwrap_or_default());
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified());
    if modified(&copy).ok() < Some(modified(file)?) {
        std::fs::create_dir_all(dir)?;
        let part = copy.with_extension("part");
        std::fs::copy(file, &part)?;
        std::fs::rename(&part, &copy)?;
    }
    Ok(copy)
}

pub fn has_bundled_tools() -> bool {
    bundled("gallery-dl").is_some()
}

/// The bundled gallery-dl updates itself to the daily build. A failure (in use, admin-only folder)
/// is quiet until the next day.
pub async fn update_tool(gallery_dl: &str) {
    let Some(path) = bundled("gallery-dl").filter(|_| gallery_dl.trim().is_empty()) else { return };
    let Some(egress) = crate::egress::args().await else { return };
    let mut cmd = Command::new(path);
    cmd.args(egress).args(["--update-to", "dev"]);
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    // Not killed when slow: one cut short mid-replace could leave the tool broken.
    let _ = tokio::time::timeout(Duration::from_secs(300), cmd.status()).await;
}

pub fn default_program(name: &str) -> PathBuf {
    let p = program_path(name, "");
    if p.is_absolute() {
        return p;
    }
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::var_os("PATH").and_then(|v| std::env::split_paths(&v).map(|d| d.join(&file)).find(|f| f.is_file())).unwrap_or_default()
}

pub fn default_gallery_dl() -> PathBuf {
    default_program("gallery-dl")
}

const OUT_CAP: usize = 4 << 20;
const ERR_TAIL: usize = 4096;

struct Captured {
    status: std::process::ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    /// Stdout went past `cap`: the process was killed.
    over: bool,
}

async fn capture(mut cmd: Command, cap: usize) -> std::io::Result<Captured> {
    use tokio::io::AsyncReadExt;
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd.spawn()?;
    let mut tree = Tree::of(&child);
    let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let tail = tokio::spawn(async move {
        let (mut tail, mut chunk) = (Vec::new(), [0u8; 4096]);
        while let Ok(n @ 1..) = err.read(&mut chunk).await {
            tail.extend_from_slice(&chunk[..n]);
            tail.drain(..tail.len().saturating_sub(ERR_TAIL));
        }
        tail
    });
    let mut stdout = Vec::new();
    (&mut out).take(cap as u64 + 1).read_to_end(&mut stdout).await?;
    let over = stdout.len() > cap;
    if over {
        tree.end();
        child.kill().await?;
        tail.abort();
        return Ok(Captured { status: child.wait().await?, stdout, stderr: Vec::new(), over });
    }
    let status = child.wait().await?;
    tree.reaped();
    Ok(Captured { status, stdout, stderr: tail.await.unwrap_or_default(), over })
}

/// A one-file build runs the real program as its child, which outlives a kill of the launcher alone.
#[cfg(unix)]
struct Tree(Option<i32>);

#[cfg(unix)]
impl Tree {
    fn of(child: &tokio::process::Child) -> Tree {
        Tree(child.id().and_then(|id| i32::try_from(id).ok()))
    }

    fn end(&mut self) {
        if let Some(group) = self.0.take() {
            // Its leader isn't reaped yet, so the id can't belong to someone else.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
    }

    fn reaped(&mut self) {
        self.0 = None;
    }
}

#[cfg(windows)]
struct Tree(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for Tree {}

#[cfg(windows)]
impl Tree {
    fn of(child: &tokio::process::Child) -> Tree {
        use windows_sys::Win32::System::JobObjects::*;
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if !job.is_null() {
                let mut limit: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limit).cast(), size_of_val(&limit) as u32);
                if let Some(process) = child.raw_handle() {
                    AssignProcessToJobObject(job, process);
                }
            }
            Tree(job)
        }
    }

    fn end(&mut self) {
        if !self.0.is_null() {
            unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
            self.0 = std::ptr::null_mut();
        }
    }

    fn reaped(&mut self) {}
}

impl Drop for Tree {
    fn drop(&mut self) {
        self.end();
    }
}

fn sweep(dir: &Path, before: std::time::SystemTime) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with("_MEI") && e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < before) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

async fn run(args: &[&str], url: &str, secs: u64, t: &mut Trace) -> Option<String> {
    let path = PROGRAM.get_or_init(|| program_path("gallery-dl", "")).clone();
    let Some(egress) = crate::egress::args().await else { return t.fail("gallery-dl: not run, the local proxy didn't start".into()) };
    let mut cmd = Command::new(&path);
    cmd.args(egress).args(args).args(["--", url]).stdin(std::process::Stdio::null());
    // A one-file build killed at the timeout leaves its unpacked _MEI folder. These go here to be cleaned.
    let tmp = if cfg!(windows) { std::env::temp_dir() } else { std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(crate::settings::cache_dir) }.join("fcq-tools");
    if std::fs::create_dir_all(&tmp).is_ok() {
        sweep(&tmp, std::time::SystemTime::now() - Duration::from_secs(3600));
        cmd.env("TMP", &tmp).env("TEMP", &tmp).env("TMPDIR", &tmp);
    }
    // Windows: CREATE_NO_WINDOW, no console flashing per run.
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = match tokio::time::timeout(Duration::from_secs(secs), capture(cmd, OUT_CAP)).await {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => return t.fail(format!("gallery-dl: couldn't run {}: {e}", path.display())),
        Err(_) => return t.fail(format!("gallery-dl: no answer within {secs} s")),
    };
    if out.over {
        return t.fail(format!("gallery-dl: more than {} MB of output", OUT_CAP >> 20));
    }
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = err.lines().map(str::trim).filter(|l| !l.is_empty()).rev().take(3).collect();
        let tail: Vec<String> = tail.into_iter().rev().map(|l| l.chars().take(300).collect()).collect();
        t.note(format!("gallery-dl failed ({}): {}", out.status, tail.join(" | ")));
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// gallery-dl does it all: its sites, plus (`extractor.ytdl.enabled`) the yt-dlp inside it for
/// other links. `-j` not `-g`: only it carries the HTTP headers a video needs. `noplaylist`: a
/// `&list=` link gives that video.
async fn gallery_dl(url: &str, t: &mut Trace) -> Option<Media> {
    let format = format!("extractor.ytdl.format={YTDL_FORMAT}");
    let args = ["-o", "extractor.ytdl.enabled=true", "-o", "extractor.ytdl.raw-options.noplaylist=true", "-o", &format, "-j", "--range", "1"];
    let out = run(&args, url, 40, t).await?;
    let found = parse_gallery_dl(&out);
    if found.is_none() {
        t.note("gallery-dl: no media in its output".into());
    }
    found
}

/// First file of `gallery-dl -j`: `[3, "<url>", {metadata}]`. `ytdl:` in front means yt-dlp found
/// it, and then the metadata is its own (the format's `http_headers`).
fn parse_gallery_dl(out: &str) -> Option<Media> {
    let list: Vec<serde_json::Value> = serde_json::from_str(out).ok()?;
    let file = list.iter().find(|m| m[0] == 3)?;
    let url = file[1].as_str()?;
    let url = url.strip_prefix("ytdl:").unwrap_or(url);
    if !http_url(url) {
        return None;
    }
    let mut m = Media::plain(url.to_string(), "gallery-dl");
    for (name, value) in file[2]["http_headers"].as_object().into_iter().flatten() {
        let Some(value) = value.as_str() else { continue };
        match name.to_lowercase().as_str() {
            "user-agent" => m.user_agent = value.to_string(),
            "referer" => m.referrer = value.to_string(),
            n if n.starts_with("accept") || n.starts_with("sec-fetch") => {}
            _ => m.headers.push(format!("{name}: {value}")),
        }
    }
    Some(m)
}

static META: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<meta\s[^>]*>"#).unwrap());
static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b(property|name|content)\s*=\s*(?:"([^"]*)"|'([^']*)')"#).unwrap());

async fn page_meta(http: &reqwest::Client, url: &str, t: &mut Trace) -> Option<String> {
    let mut r = match http.get(url).header("user-agent", agent_for(url)).timeout(Duration::from_secs(10)).send().await {
        Ok(r) => r,
        Err(e) => return t.fail(format!("page: {e}")),
    };
    let kind = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    if !r.status().is_success() || !kind.contains("html") {
        return t.fail(format!("page: {} {kind}", status(&r)));
    }
    let base = r.url().clone();
    t.landed(url, &base);
    let mut html = Vec::new();
    while let Ok(Some(chunk)) = r.chunk().await {
        html.extend_from_slice(&chunk);
        if html.len() > 1 << 20 {
            break;
        }
    }
    let found = parse_meta(&String::from_utf8_lossy(&html), &base);
    if found.is_none() {
        t.note(format!("page: {} {kind}, no media in its meta tags, video elements or main image", r.status()));
    }
    found
}

static ELEMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<(video|source|img|a)\b[^>]*>"#).unwrap());
static DATA_VIDEO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\bdata-(?:webm|mp4)\s*=\s*(?:"([^"]*)"|'([^']*)')"#).unwrap());
static ANY_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b([a-z][a-z0-9:_-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')"#).unwrap());

/// tmpfiles.org only links to it: `/dl/<token>/<id>/clip.mp4`.
fn own_file(href: &str, page: &reqwest::Url) -> bool {
    let name = |u: &reqwest::Url| u.path().rsplit('/').next().map(str::to_string);
    media_extension(page.path()) && page.join(&crate::state::decode_html(href)).is_ok_and(|u| u.path() != page.path() && name(&u) == name(page))
}

fn parse_meta(html: &str, base: &reqwest::Url) -> Option<String> {
    const RANKS: [&str; 11] = ["og:video:secure_url", "og:video:url", "og:video", "<video>", "data-", "<a>", "og:image:secure_url", "og:image", "img#image", "twitter:image", "<img>"];
    let rank = |what: &str| RANKS.iter().position(|r| *r == what);
    let mut found: Vec<(usize, String)> = Vec::new();
    for tag in META.find_iter(html) {
        let (mut key, mut content) = (None, None);
        for a in ATTR.captures_iter(tag.as_str()) {
            let value = a.get(2).or(a.get(3)).map_or("", |m| m.as_str());
            if a[1].eq_ignore_ascii_case("content") {
                content = Some(value);
            } else {
                key = Some(value.to_lowercase());
            }
        }
        if let (Some(k), Some(c)) = (key, content)
            && let Some(r) = rank(&k)
        {
            found.push((r, crate::state::decode_html(c)));
        }
    }
    for tag in ELEMENT.captures_iter(html) {
        let attrs: std::collections::HashMap<String, &str> =
            ANY_ATTR.captures_iter(&tag[0]).map(|a| (a[1].to_lowercase(), a.get(2).or(a.get(3)).map_or("", |m| m.as_str()))).collect();
        let src = attrs.get("src").or(attrs.get("href")).copied().unwrap_or("");
        let what = match tag[1].to_lowercase().as_str() {
            "video" => "<video>",
            "source" if attrs.get("type").is_some_and(|t| t.starts_with("video/")) || media_extension(src) => "<video>",
            "img" if attrs.get("id") == Some(&"image") => "img#image",
            "img" => "<img>",
            "a" if own_file(src, base) => "<a>",
            _ => "",
        };
        if !src.is_empty()
            && let Some(r) = rank(what)
        {
            found.push((r, crate::state::decode_html(src)));
        }
    }
    for a in DATA_VIDEO.captures_iter(html) {
        let v = a.get(1).or(a.get(2)).map_or("", |m| m.as_str());
        if !v.is_empty() {
            found.push((rank("data-").unwrap(), crate::state::decode_html(v)));
        }
    }
    found.sort_by_key(|(r, _)| *r);
    found.into_iter().find_map(|(_, c)| base.join(&c).ok().map(|u| u.to_string()).filter(|u| http_url(u)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn tool_output_is_capped() {
        let sh = |script: &str| {
            let mut c = Command::new("sh");
            c.args(["-c", script]);
            c
        };
        let big = capture(sh("yes | head -c 100000; sleep 30"), 1000).await.unwrap();
        assert!(big.over && big.stdout.len() == 1001);
        let ok = capture(sh("echo hi; i=0; while [ $i -lt 3000 ]; do echo err $i >&2; i=$((i+1)); done; exit 3"), 1000).await.unwrap();
        assert!(!ok.over && ok.stdout == b"hi\n" && !ok.status.success());
        assert!(ok.stderr.len() <= ERR_TAIL && String::from_utf8_lossy(&ok.stderr).ends_with("err 2999\n"));
    }

    #[test]
    fn only_public_http_links() {
        assert!(previewable("https://i.imgur.com/abc.png"));
        assert!(previewable("http://example.com/x"));
        assert!(!previewable("file:///etc/passwd"));
        for own in ["https://f-list.net/", "https://www.F-List.net/c/Foo", "https://wiki.f-list.net/Page"] {
            assert!(!previewable(own), "{own}");
        }
        assert!(previewable("https://static.f-list.net/images/avatar/foo.png"));
        assert!(!previewable("ftp://example.com/x.png"));
        for local in ["http://localhost/x", "http://127.0.0.1/x", "http://192.168.1.1/reboot", "http://10.0.0.5/",
                      "http://[::1]/", "http://[fe80::1]/", "http://router/", "http://printer.local/", "http://169.254.169.254/latest",
                      "http://100.64.0.1/", "http://[::ffff:192.168.0.1]/", "http://0.0.0.0/", "http://0.1.2.3/",
                      "http://240.0.0.1/", "http://255.255.255.255/", "http://224.0.0.1/", "http://192.0.0.8/", "http://198.19.0.1/",
                      "http://[::192.168.0.1]/", "http://[64:ff9b::c0a8:1]/", "http://[64:ff9b:1::808:808]/", "http://[2002:c0a8:1::]/", "http://[fec0::1]/", "http://[ff02::1]/"] {
            assert!(!previewable(local), "{local}");
        }
        for public in ["http://[64:ff9b::808:808]/", "http://[2002:808:808::1]/", "http://[2606:4700::1111]/", "http://198.20.0.1/"] {
            assert!(previewable(public), "{public}");
        }
    }

    #[test]
    fn site_rules() {
        let rw = |u: &str| site_rule(u);
        assert_eq!(rw("https://i.imgur.com/AbC123.gifv").as_deref(), Some("https://i.imgur.com/AbC123.mp4"));
        assert_eq!(rw("https://i.imgur.com/AbC123.gif?x=1").as_deref(), Some("https://i.imgur.com/AbC123.mp4"));
        assert_eq!(rw("https://i.imgur.com/AbC123.png"), None);
        assert_eq!(rw("https://example.com/gif/1"), None);
    }

    #[test]
    fn page_elements() {
        let base = reqwest::Url::parse("https://site.example/view/1").unwrap();
        let booru = r#"<img src="/thumb.jpg" class="thumb"><img alt="x" id="image" src="https://img.site.example/images/a.jpg">"#;
        assert_eq!(parse_meta(booru, &base).as_deref(), Some("https://img.site.example/images/a.jpg"));
        let gif = r#"<img id="image" src="/a.jpg"><video poster="/p.jpg"><source src="/g.webm" type="video/webm"></video>"#;
        assert_eq!(parse_meta(gif, &base).as_deref(), Some("https://site.example/g.webm"));
        let data = r#"<div class="gif" data-webm="https://cdn.example/x.webm"></div><meta property="og:image" content="/card.jpg">"#;
        assert_eq!(parse_meta(data, &base).as_deref(), Some("https://cdn.example/x.webm"));
        let meta = r#"<video src="/el.mp4"></video><meta property="og:video" content="/meta.mp4">"#;
        assert_eq!(parse_meta(meta, &base).as_deref(), Some("https://site.example/meta.mp4"));
        let both = r#"<meta name="twitter:image" content="/tw.jpg"><img id="image" src="/main.jpg"><meta property="og:image" content="/og.jpg">"#;
        assert_eq!(parse_meta(both, &base).as_deref(), Some("https://site.example/og.jpg"));
        let plain = r#"<img src="data:image/gif;base64,R0lGOD"><img src="/files/1.png"><img src="/2.png">"#;
        assert_eq!(parse_meta(plain, &base).as_deref(), Some("https://site.example/files/1.png"));
        let file = reqwest::Url::parse("https://site.example/x1/a%20b.mp4").unwrap();
        let links = r#"<a href="/x1/a b.mp4">a b</a><a href="/other.mp4">x</a><a class="download" href="/dl/9.f/x1/a%20b.mp4?s=1&amp;t=2">Get</a><img src="/logo.png">"#;
        assert_eq!(parse_meta(links, &file).as_deref(), Some("https://site.example/dl/9.f/x1/a%20b.mp4?s=1&t=2"));
        assert_eq!(parse_meta(links, &base).as_deref(), Some("https://site.example/logo.png"));
        assert_eq!(parse_meta(&format!("{plain}<meta name=\"twitter:image\" content=\"/tw.jpg\">"), &base).as_deref(), Some("https://site.example/tw.jpg"));
    }

    #[test]
    fn agents() {
        assert_eq!(agent_for("https://cdn.donmai.us/original/aa/bb/x.jpg"), *USER_AGENT);
        assert_eq!(agent_for("https://danbooru.donmai.us/posts/1"), *USER_AGENT);
        assert_eq!(agent_for("https://static.f-list.net/images/avatar/x.png"), *USER_AGENT);
        assert_eq!(agent_for("https://notdonmai.us/x"), AGENT);
        assert_eq!(agent_for("https://img4.gelbooru.com/x.jpg"), AGENT);
        assert_eq!(*USER_AGENT, concat!("FCQ/", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn only_old_unpacked_tool_folders_are_swept() {
        let dir = std::env::temp_dir().join(format!("fcq-sweep-{}", std::process::id()));
        for d in ["_MEIold", "other"] {
            std::fs::create_dir_all(dir.join(d).join("x")).unwrap();
        }
        sweep(&dir, std::time::SystemTime::now() - Duration::from_secs(3600));
        assert!(dir.join("_MEIold").exists(), "too new");
        sweep(&dir, std::time::SystemTime::now() + Duration::from_secs(60));
        assert!(!dir.join("_MEIold").exists() && dir.join("other").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn names_resolving_to_local_addresses_are_refused() {
        use reqwest::dns::Resolve;
        let strict = PublicOnly { local_ok: false, proxies: Vec::new() };
        let err = strict.resolve("localhost".parse().unwrap()).await.err().expect("refused");
        assert!(err.to_string().contains("only to local addresses"), "{err}");
        assert!(PublicOnly { local_ok: true, proxies: Vec::new() }.resolve("localhost".parse().unwrap()).await.is_ok());
        assert!(PublicOnly { local_ok: false, proxies: vec!["localhost".into()] }.resolve("localhost".parse().unwrap()).await.is_ok(), "the proxy's own name");
    }

    #[tokio::test]
    async fn cloudflare_checks_are_named() {
        let host = crate::testutil::serve_raw(|req| {
            let cf = if req.contains("/cf") { "cf-mitigated: challenge\r\n" } else { "" };
            format!("HTTP/1.1 403 Forbidden\r\n{cf}content-type: text/html\r\ncontent-length: 0\r\n\r\n")
        })
        .await;
        let http = reqwest::Client::new();
        let media = |path: &str| Media::plain(format!("{host}{path}"), "direct");
        assert_eq!(check(&http, &media("cf.jpg")).await, "403 Forbidden, blocked by Cloudflare's browser check");
        assert_eq!(check(&http, &media("x.jpg")).await, "403 Forbidden");
        let mut t = Trace::default();
        assert!(head(&http, &format!("{host}cf"), &mut t).await.is_none());
        assert!(t.0[0].ends_with("Cloudflare's browser check text/html"), "{:?}", t.0);
    }

    #[tokio::test]
    async fn a_timeout_ends_what_the_program_started() {
        let file = std::env::temp_dir().join(format!("fcq-tree-{}", std::process::id()));
        #[cfg(unix)]
        let mut cmd = Command::new("sh");
        #[cfg(unix)]
        cmd.args(["-c", &format!("sleep 60 & echo $! > '{}'; wait", file.display())]);
        #[cfg(windows)]
        let mut cmd = Command::new("powershell");
        #[cfg(windows)]
        cmd.args(["-NoProfile", "-Command", &format!("(Start-Process ping -ArgumentList '-n','60','127.0.0.1' -WindowStyle Hidden -PassThru).Id | Set-Content '{}'; Start-Sleep 60", file.display())]);
        assert!(tokio::time::timeout(Duration::from_secs(if cfg!(windows) { 8 } else { 1 }), capture(cmd, 1024)).await.is_err());
        let pid = std::fs::read_to_string(&file).unwrap().trim().to_string();
        let _ = std::fs::remove_file(&file);
        #[cfg(unix)]
        let alive = || std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.rsplit(") ").next().is_some_and(|r| r.starts_with('Z')));
        #[cfg(windows)]
        let alive = || String::from_utf8_lossy(&std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().unwrap().stdout).contains(&pid);
        for _ in 0..50 {
            if !alive() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
        panic!("{pid}, started by the program, outlived its timeout");
    }

    #[test]
    fn programs() {
        assert_eq!(program_path("gallery-dl", " /opt/gdl/gallery-dl "), PathBuf::from("/opt/gdl/gallery-dl"));
        assert_eq!(program_path("gallery-dl", "~/bin/gallery-dl"), std::env::home_dir().unwrap().join("bin/gallery-dl"));
        assert_eq!(program_path("gallery-dl", "gallery-dl-dev"), PathBuf::from("gallery-dl-dev"));
        assert_eq!(program_path("gallery-dl", ""), PathBuf::from("gallery-dl"));
        assert!(default_program("sh").is_absolute() && default_program("sh").is_file());
        assert_eq!(default_program("no-such-tool-fcq"), PathBuf::new());
    }

    #[test]
    fn appimage_tool_copy() {
        let d = std::env::temp_dir().join(format!("fcq-toolcopy-{}", std::process::id()));
        let (shipped, cache) = (d.join("mount/gallery-dl"), d.join("cache"));
        std::fs::create_dir_all(d.join("mount")).unwrap();
        let write = |p: &Path, text: &str, age: u64| {
            std::fs::write(p, text).unwrap();
            let when = std::time::SystemTime::now() - Duration::from_secs(age);
            std::fs::File::options().write(true).open(p).unwrap().set_modified(when).unwrap();
        };
        let run = || std::fs::read_to_string(writable_copy(&shipped, &cache).unwrap()).unwrap();
        write(&shipped, "release 1", 3600);
        assert_eq!(run(), "release 1", "copied");
        write(&cache.join("gallery-dl"), "updated", 1800);
        assert_eq!(run(), "updated", "a self-update is kept");
        write(&shipped, "release 2", 0);
        assert_eq!(run(), "release 2", "a newer AppImage's is copied again");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn site_roots() {
        assert_eq!(site_root("https://wimg.rule34.xxx//images/a.jpeg"), "https://rule34.xxx/");
        assert_eq!(site_root("https://img4.gelbooru.com/images/x.jpg"), "https://gelbooru.com/");
        assert_eq!(site_root("https://files.catbox.moe/x.png"), "https://catbox.moe/");
        assert_eq!(site_root("https://example.com/a"), "https://example.com/");
        assert_eq!(site_root("http://127.0.0.1:8722/media/x.png"), "http://127.0.0.1/");
        assert_eq!(own_host("https://static.wikia.nocookie.net/d/images/8/80/a.jpg/revision/latest?cb=1"), "https://static.wikia.nocookie.net/");
        assert_eq!(own_host("http://127.0.0.1:8722/media/x.png"), "http://127.0.0.1:8722/");
    }

    #[test]
    fn images_and_videos() {
        assert_eq!(extension("https://x.com/a/b.WebP?w=1#f"), "webp");
        assert_eq!(extension("https://x.com/dir.d/file"), "");
        assert!(IMAGE_EXTENSIONS.contains(&extension("https://cdn.x/anim.webp").as_str()));
        assert!(!IMAGE_EXTENSIONS.contains(&extension("https://cdn.x/clip.mp4").as_str()));
    }

    #[test]
    fn direct_media_by_extension() {
        assert!(media_extension("https://x.com/a/b.JPG?w=200"));
        assert!(media_extension("https://x.com/v.webm#t=3"));
        assert!(media_extension("https://x.com/song.mp3"));
        assert!(!media_extension("https://x.com/page.html"));
        assert!(!media_extension("https://x.com/gif/watch"));
    }

    #[test]
    fn tool_output() {
        // Captured from gallery-dl 1.33.0-dev: a ytdl: result (shortened) and an e621 one.
        let ytdl = r#"[[2, {"extractor": "Streamable"}], [3, "ytdl:https://cdn.x/video/dnd1.mp4?Expires=1", {"http_headers": {"Accept": "text/html,*/*", "Sec-Fetch-Mode": "navigate", "User-Agent": "Mozilla/5.0 (X11; Linux) like Gecko", "Referer": "https://x/", "X-Token": "a, b"}, "formats": []}]]"#;
        let m = parse_gallery_dl(ytdl).unwrap();
        assert_eq!((m.url.as_str(), m.user_agent.as_str(), m.referrer.as_str()), ("https://cdn.x/video/dnd1.mp4?Expires=1", "Mozilla/5.0 (X11; Linux) like Gecko", "https://x/"));
        assert_eq!(m.headers, vec!["X-Token: a, b".to_string()]);
        let e621 = r#"[[2, {"category": "e621"}], [3, "https://static1.e621.net/data/63/0b/630b.jpg", {"id": 535}]]"#;
        let m = parse_gallery_dl(e621).unwrap();
        assert!(m.url.ends_with("630b.jpg") && m.headers.is_empty() && m.referrer.is_empty());
        assert!(parse_gallery_dl("[[-1, {\"error\": \"NotFound\"}]]").is_none());
        assert!(parse_gallery_dl("[error] nope").is_none());
        assert!(parse_gallery_dl(r#"[[3, "file:///etc/passwd", {}]]"#).is_none());
    }

    #[test]
    fn page_meta_prefers_video_and_resolves_relative() {
        let base = reqwest::Url::parse("https://site.example/post/1").unwrap();
        let html = r#"<html><head>
            <meta content="/img/card.jpg" property="og:image">
            <meta name='twitter:image' content='https://cdn.example/t.jpg'>
            <META PROPERTY="og:video" CONTENT="https://cdn.example/v.mp4?a=1&amp;b=2">
            <meta property="og:title" content="Title"></head></html>"#;
        assert_eq!(parse_meta(html, &base).as_deref(), Some("https://cdn.example/v.mp4?a=1&b=2"));
        let html = r#"<meta property="og:image" content="/img/card.jpg"><meta property="og:image" content="javascript:alert(1)">"#;
        assert_eq!(parse_meta(html, &base).as_deref(), Some("https://site.example/img/card.jpg"));
        assert_eq!(parse_meta("<p>no meta</p>", &base), None);
    }
}
