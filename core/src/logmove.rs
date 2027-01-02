//! Logs between F-Chat's folder (3.0, Rising, Horizon: same layout) and our store, plus ZIP backups
//! of either. Nothing deletes what it reads, and a run cut short is finished by the next, since
//! what's there isn't copied again.
//! Folder -> store: each own character's file is read from its `sync` mark, conversations in
//! parallel (a channel's files of all characters merged by time to drop copies), into one SQLite
//! writer. Store -> folder: what each file lacks is appended, or merged in where it's older.

use crate::logdb::{LogDb, R, SEEN, Window, ad_hashes, ad_ref, find_ad, is_copy, near, stored_around, take_stored};
use crate::logs::{Index, LogStore, Logs, Record, is_litter, kind, local_day, past_devices, safe_component, system_offset};
use crate::settings::{self, Global};
use rusqlite::{Connection, OpenFlags, params};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, mpsc};

/// Doesn't revert what is done.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
}

impl Progress {
    pub fn step(&self, total: u64) {
        self.done.store(0, Relaxed);
        self.total.store(total, Relaxed);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Relaxed)
    }
}

#[derive(Default)]
pub struct Report {
    pub folder_size: u64,
    pub store_size: u64,
    pub skipped: u64,
    pub files: u64,
    pub records: u64,
    pub cancelled: bool,
    pub failed: u64,
    pub errors: Vec<String>,
}

/// Failures of parallel workers, which can't return them.
#[derive(Default)]
struct Failures(Mutex<(u64, Vec<String>)>);

impl Failures {
    fn add(&self, what: String) {
        eprintln!("{what}");
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        g.0 += 1;
        if g.1.len() < 3 {
            g.1.push(what);
        }
    }

    fn into(self, mut r: Report) -> Report {
        (r.failed, r.errors) = self.0.into_inner().unwrap_or_else(|e| e.into_inner());
        r
    }
}

impl Report {
    /// Kept in the store from now on, unless cancelled or anything failed (the next run goes on
    /// from the `sync` marks). Whether it switched.
    pub fn switch_to_store(&self, g: &mut Global) -> bool {
        !self.cancelled && self.failed == 0 && {
            g.use_store();
            true
        }
    }

    pub fn switch_to_folder(&self, g: &mut Global, folder: &Path) -> bool {
        !self.cancelled && self.failed == 0 && {
            g.use_folder(folder);
            true
        }
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Source {
    pub characters: usize,
    pub bytes: u64,
    pub newest: u64,
}

pub fn survey(root: &Path) -> Option<Source> {
    let characters = crate::settings::folder_characters(root);
    let mut out = Source { characters: characters.len(), ..Default::default() };
    for c in &characters {
        for e in fs::read_dir(past_devices(root.join(c).join("logs"))).into_iter().flatten().flatten() {
            let Ok(md) = e.metadata() else { continue };
            if md.is_file() && !is_litter(&e.file_name().to_string_lossy()) {
                out.bytes += md.len();
                let t = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                out.newest = out.newest.max(t);
            }
        }
    }
    (out.characters > 0).then_some(out)
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelled")
}

pub fn is_cancelled(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::Interrupted
}

/// Streamed (a log can be several GB), fast deflate.
pub fn zip_files(files: &[(String, PathBuf)], out: &Path, p: &Progress) -> io::Result<()> {
    if out.exists() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    crate::export::commit(out, &|| p.cancelled(), |file| {
        let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(1)).large_file(true);
        let mut buf = vec![0u8; 1 << 20];
        for (name, path) in files {
            let mut f = File::open(path)?;
            zip.start_file(name.as_str(), options)?;
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                if p.cancelled() {
                    return Err(cancelled());
                }
                io::Write::write_all(&mut zip, &buf[..n])?;
                p.done.fetch_add(n as u64, Relaxed);
            }
        }
        io::Write::flush(&mut zip.finish()?)
    })
}

pub fn tree(dir: &Path) -> io::Result<(Vec<(String, PathBuf)>, u64)> {
    let (mut files, mut bytes, mut todo) = (Vec::new(), 0, vec![(String::new(), dir.to_path_buf())]);
    while let Some((above, d)) = todo.pop() {
        for e in fs::read_dir(&d)? {
            let e = e?;
            let md = e.metadata()?;
            let (rel, path) = (format!("{above}{}", e.file_name().to_string_lossy()), past_devices(e.path()));
            if md.is_dir() {
                todo.push((rel + "/", path));
            } else if md.is_file() {
                bytes += md.len();
                files.push((rel, path));
            }
        }
    }
    Ok((files, bytes))
}

pub fn backup_folder(dir: &Path, out: &Path, p: &Progress) -> io::Result<()> {
    let (files, bytes) = tree(dir)?;
    p.step(bytes);
    zip_files(&files, out, p)
}

/// Zips a consistent copy (`VACUUM INTO`) made beside it, since FCQ keeps logging.
pub fn backup_store(db_path: &Path, out: &Path, p: &Progress) -> io::Result<()> {
    let copy = (0..)
        .map(|n| {
            let mut name = out.as_os_str().to_owned();
            name.push(format!(".{n}.tmp"));
            PathBuf::from(name)
        })
        .find_map(|p| match crate::settings::private_file(fs::OpenOptions::new().write(true).create_new(true)).open(&p) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => None,
            made => Some(made.map(|_| p)),
        })
        .unwrap()?;
    let made = LogDb::open(db_path).and_then(|db| db.conn.execute("VACUUM INTO ?1", [copy.to_string_lossy().as_ref()]).map(|_| ()).map_err(io::Error::other));
    let result = made.and_then(|()| {
        p.step(fs::metadata(&copy)?.len());
        zip_files(&[("logs.sqlite3".into(), copy.clone())], out, p)
    });
    let _ = fs::remove_file(&copy);
    result
}

// 8: the one writer is the limit, and each thread's allocator arena keeps what it freed.
fn parallel<J: Sync, M: Send>(jobs: &[J], work: impl Fn(&J, &mpsc::SyncSender<M>) + Sync, mut handle: impl FnMut(M) -> R<()>) -> R<()> {
    let mut result = Ok(());
    crate::pool(jobs, 8, || (), |_, job, tx, _| work(job, tx), |m| {
        result = handle(m);
        result.is_ok()
    });
    result
}

struct File3 {
    owner: String,
    file: String,
    path: PathBuf,
    ranges: Option<Vec<(u64, u64)>>,
}

struct Job {
    key: String,
    owner: String,
    name: String,
    files: Vec<File3>,
    len: u64,
    newest: Option<std::time::SystemTime>,
}

fn scan(root: &Path) -> io::Result<Vec<Job>> {
    let mut jobs: HashMap<(String, String), Job> = HashMap::new();
    for character in LogStore::new(root).characters()? {
        let dir = past_devices(root.join(&character).join("logs"));
        let entries = match fs::read_dir(&dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            r => r?,
        };
        for e in entries {
            let e = e?;
            let file = e.file_name().to_string_lossy().into_owned();
            if is_litter(&file) || file.ends_with(".idx") || !safe_component(&file) {
                continue;
            }
            let md = e.metadata()?;
            if !md.is_file() {
                continue;
            }
            let name = fs::read(past_devices(dir.join(format!("{file}.idx")))).ok().and_then(|b| Index::parse(&b)).map_or_else(|| file.clone(), |i| i.name);
            let owner = if file.starts_with('#') { String::new() } else { character.clone() };
            let job = jobs.entry((file.to_lowercase(), owner.clone())).or_insert_with(|| Job { key: file.clone(), owner, name, files: Vec::new(), len: 0, newest: None });
            if md.modified().ok() > job.newest {
                (job.key, job.newest) = (file.clone(), md.modified().ok());
            }
            job.len += md.len();
            job.files.push(File3 { owner: character.clone(), file, path: past_devices(e.path()), ranges: None });
        }
    }
    let mut jobs: Vec<Job> = jobs.into_values().collect();
    jobs.sort_by_key(|j| Reverse(j.len));
    Ok(jobs)
}

/// After a damaged record it searches byte by byte for where one decodes again (`Stream::find`), at
/// most to the next indexed day start, then goes on (as 3.0 does).
struct Stream<'a> {
    r: BufReader<File>,
    pos: u64,
    len: u64,
    days: Vec<u64>,
    buf: Vec<u8>,
    owner: String,
    file: String,
    skip: (u32, u32),
    cur: (u32, u32),
    unreported: u64,
    last: u32,
    progress: &'a Progress,
    skipped: &'a AtomicU64,
    ranges: Vec<(u64, u64)>,
}

const SCAN: u64 = 1 << 20;
const TWO_RECORDS: u64 = 2 * (255 + 0xffff + 10);

impl<'a> Stream<'a> {
    fn open(f: &File3, mark: (u32, u32), progress: &'a Progress, skipped: &'a AtomicU64) -> io::Result<Self> {
        let file = File::open(&f.path)?;
        let len = file.metadata()?.len();
        let mut idx = f.path.clone().into_os_string();
        idx.push(".idx");
        let index = fs::read(idx).ok().and_then(|b| Index::parse(&b));
        let mut days: Vec<u64> = index.iter().flat_map(|i| i.days.iter().map(|d| d.1)).collect();
        days.sort_unstable();
        // Starts two index days before the mark's: the index may come from another time zone.
        let want = local_day(mark.0, system_offset(mark.0));
        let start = index.iter().flat_map(|i| i.days.iter()).filter(|d| mark.0 > 0 && u32::from(d.0) + 1 < u32::from(want)).map(|d| d.1).max().unwrap_or(0).min(len);
        let mut ranges: Vec<(u64, u64)> = f.ranges.iter().flatten().map(|&(a, b)| (a.min(len), b.min(len))).rev().collect();
        let (start, len) = if f.ranges.is_some() { ranges.pop().unwrap_or((len, len)) } else { (start, len) };
        let mut r = BufReader::with_capacity(1 << 18, file);
        r.seek(SeekFrom::Start(start))?;
        Ok(Stream { r, pos: start, len, days, buf: Vec::new(), owner: f.owner.clone(), file: f.file.clone(), skip: mark, cur: mark, unreported: start, last: 0, progress, skipped, ranges })
    }

    fn read(&mut self) -> Option<Record> {
        let b = &mut self.buf;
        b.resize(6, 0);
        self.r.read_exact(b).ok()?;
        let s = b[5] as usize;
        b.resize(8 + s, 0);
        self.r.read_exact(&mut b[6..]).ok()?;
        let t = u16::from_le_bytes([b[6 + s], b[7 + s]]) as usize;
        b.resize(10 + s + t, 0);
        self.r.read_exact(&mut b[8 + s..]).ok()?;
        let (rec, size) = Record::decode(b)?;
        self.pos += size as u64;
        Some(rec)
    }

    /// First position where a record decodes and the next does too (or the file ends), with a time
    /// within a day of the last record's and of now. A bad idx may lack days, so don't leave it to
    /// that.
    fn find(&mut self, from: u64, bound: u64) -> Option<u64> {
        let (lo, hi) = (self.last.saturating_sub(86400), settings::now_secs().saturating_add(86400));
        let (mut base, mut buf) = (from, Vec::new());
        while base < bound {
            buf.clear();
            self.r.seek(SeekFrom::Start(base)).ok()?;
            (&mut self.r).take(SCAN + TWO_RECORDS).read_to_end(&mut buf).ok()?;
            for i in 0..buf.len().min((bound - base).min(SCAN) as usize) {
                let Some((time, size)) = Record::probe(&buf[i..]) else { continue };
                if (lo as u64..=hi).contains(&(time as u64)) && (base + (i + size) as u64 == self.len || Record::probe(&buf[i + size..]).is_some()) {
                    return Some(base + i as u64);
                }
            }
            base += SCAN;
        }
        None
    }

    fn next(&mut self) -> Option<Record> {
        loop {
            if self.pos >= self.len && let Some((from, to)) = self.ranges.pop() {
                (self.pos, self.len) = (from, to);
                if self.r.seek(SeekFrom::Start(from)).is_err() {
                    self.pos = self.len;
                }
                continue;
            }
            if self.pos >= self.len {
                self.progress.done.fetch_add(std::mem::take(&mut self.unreported) + self.len.saturating_sub(self.pos), Relaxed);
                return None;
            }
            let before = self.pos;
            let Some(rec) = self.read() else {
                let bound = self.days.iter().copied().find(|&o| o > self.pos).unwrap_or(self.len).min(self.len);
                let resume = self.find(self.pos + 1, bound).unwrap_or(bound);
                self.skipped.fetch_add(resume - self.pos, Relaxed);
                self.unreported += resume - self.pos;
                self.pos = resume;
                if self.r.seek(SeekFrom::Start(resume)).is_err() {
                    self.pos = self.len;
                }
                continue;
            };
            self.last = rec.time;
            self.unreported += self.pos - before;
            if self.unreported >= 1 << 22 {
                self.progress.done.fetch_add(std::mem::take(&mut self.unreported), Relaxed);
            }
            if rec.time < self.skip.0 || (rec.time == self.skip.0 && self.skip.1 > 0 && { self.skip.1 -= 1; true }) {
                continue;
            }
            return Some(rec);
        }
    }

    fn mark(&mut self, rec: &Record) {
        // A line dated in the future would keep every later import from adding anything.
        if u64::from(rec.time) > settings::now_secs() {
            return;
        }
        if rec.time > self.cur.0 {
            self.cur = (rec.time, 1);
        } else if rec.time == self.cur.0 {
            self.cur.1 += 1;
        }
    }
}

enum Msg {
    Ad(i64, String, u64, String),
    Block { key: String, owner: String, name: String, day: u16, raw: Vec<u8>, seen: Vec<(String, u16, u32, u32)>, marks: Vec<(String, String, u32, u32)> },
}

/// Shared by the workers: the writer gets each new ad before anyone can use its id.
struct Ads {
    // Keyed by two 64-bit hashes: a collision would merge two ads.
    shards: Vec<Mutex<HashMap<(u64, u64), i64>>>,
    next: AtomicI64,
    path: Option<PathBuf>,
}

impl Ads {
    fn id(&self, conn: Option<&Connection>, tx: &mpsc::SyncSender<Msg>, poster: &str, text: &str) -> i64 {
        let key = ad_hashes(poster, text);
        let mut known = self.shards[key.0 as usize % 64].lock().unwrap();
        if let Some(&id) = known.get(&key) {
            return id;
        }
        let id = conn.and_then(|c| find_ad(c, poster, text, key.0).ok().flatten()).unwrap_or_else(|| {
            let id = self.next.fetch_add(1, Relaxed);
            let _ = tx.send(Msg::Ad(id, poster.into(), key.0, text.into()));
            id
        });
        known.insert(key, id);
        id
    }
}

struct Days {
    offset: fn(u32) -> i32,
    quarter: u32,
    at: i32,
}

impl Days {
    fn of(&mut self, time: u32) -> u16 {
        if time / 900 != self.quarter {
            (self.quarter, self.at) = (time / 900, (self.offset)(time));
        }
        local_day(time, self.at)
    }
}

struct Shared<'a> {
    marks: HashMap<(String, String), (u32, u32)>,
    ads: Ads,
    offset: fn(u32) -> i32,
    progress: &'a Progress,
    skipped: AtomicU64,
    failures: Failures,
    path: &'a Path,
}

fn import_job(job: &Job, sh: &Shared, tx: &mpsc::SyncSender<Msg>) {
    if sh.progress.cancelled() {
        return;
    }
    let channel = job.key.starts_with('#');
    let mut streams = Vec::new();
    let mut failed = false;
    // A channel file with no mark is new to the store: its lines may already be stored from
    // another's copy. Past a mark, a line is stored already only if an export wrote it there.
    let mut marked = Vec::new();
    for f in &job.files {
        let mark = sh.marks.get(&(f.owner.clone(), f.file.clone())).copied();
        marked.push(mark.map(|m| m.0));
        match Stream::open(f, mark.unwrap_or_default(), sh.progress, &sh.skipped) {
            Ok(s) => streams.push(s),
            // The whole job waits for the retry: the other copies alone would be imported
            // again beside this one's later.
            Err(e) => {
                sh.failures.add(format!("{}: {e}", f.path.display()));
                failed = true;
            }
        }
    }
    if failed {
        return;
    }
    let conn = (channel || sh.ads.path.is_some() || marked.iter().any(Option::is_some)).then(|| Connection::open_with_flags(sh.path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()).flatten();
    let mut heads: Vec<Option<Record>> = streams.iter_mut().map(|s| s.next()).collect();
    let mut heap: BinaryHeap<Reverse<(u32, usize)>> = heads.iter().enumerate().filter_map(|(i, h)| Some(Reverse((h.as_ref()?.time, i)))).collect();
    let (mut window, mut seen, mut buf, mut current) = (Window::new(), HashMap::new(), Vec::new(), None);
    let mut days = Days { offset: sh.offset, quarter: u32::MAX, at: 0 };
    let mut stored: (Option<u16>, HashMap<Vec<u8>, Vec<u32>>) = (None, HashMap::new());
    let flush = |streams: &[Stream], day: u16, buf: &mut Vec<u8>, seen: &mut HashMap<(usize, u16), (u32, u32)>| {
        let marks = streams.iter().map(|s| (s.owner.clone(), s.file.clone(), s.cur.0, s.cur.1)).collect();
        let seen = seen.drain().map(|((i, d), (first, last))| (streams[i].owner.clone(), d, first, last)).collect();
        let _ = tx.send(Msg::Block { key: job.key.clone(), owner: job.owner.clone(), name: job.name.clone(), day, raw: std::mem::take(buf), seen, marks });
    };
    while let Some(Reverse((_, i))) = heap.pop() {
        if sh.progress.cancelled() {
            break;
        }
        let rec = heads[i].take().unwrap();
        heads[i] = streams[i].next();
        if let Some(h) = &heads[i] {
            heap.push(Reverse((h.time, i)));
        }
        let day = days.of(rec.time);
        let copy = channel && {
            let span = seen.entry((i, day)).or_insert((rec.time, rec.time));
            *span = (span.0.min(rec.time), span.1.max(rec.time));
            is_copy(&mut window, &streams[i].owner, &rec)
        };
        if !copy {
            let bytes = if rec.kind == kind::AD { ad_ref(&rec, sh.ads.id(conn.as_ref(), tx, &rec.sender, &rec.text)) } else { rec.encode().map_err(Into::into) };
            // Counted, not a set: identical lines in one second are real.
            let dup = (channel || marked[i].is_some()) && bytes.as_ref().is_ok_and(|b| {
                if stored.0 != Some(day) {
                    stored = (Some(day), conn.as_ref().and_then(|c| stored_around(c, &job.owner, &job.key, day).ok()).unwrap_or_default());
                }
                match marked[i] {
                    None => take_stored(&mut stored.1, b, |t| near(t, rec.time)),
                    Some(mark) => take_stored(&mut stored.1, b, |t| t == rec.time && t > mark),
                }
            });
            if !dup {
                if current != Some(day) {
                    if let Some(d) = current {
                        flush(&streams, d, &mut buf, &mut seen);
                    }
                    current = Some(day);
                }
                match bytes {
                    Ok(b) => buf.extend(b),
                    // Can't be written again (invalid UTF-8, replaced, past 3.0's limits): counted as
                    // damaged, not dropped silently.
                    Err(_) => {
                        sh.skipped.fetch_add(rec.sender.len() as u64 + rec.text.len() as u64 + 10, Relaxed);
                    }
                }
            }
        }
        streams[i].mark(&rec);
    }
    flush(&streams, current.unwrap_or(0), &mut buf, &mut seen);
}

pub fn import(root: &Path, path: &Path, p: &Progress) -> io::Result<Report> {
    let db = LogDb::open(path)?;
    let mut report = to_store(root, &db, path, p).map_err(io::Error::other)?;
    let _ = db.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
    report.store_size = fs::metadata(path).map_or(0, |m| m.len());
    report.cancelled = p.cancelled();
    Ok(report)
}

fn to_store(root: &Path, db: &LogDb, path: &Path, p: &Progress) -> R<Report> {
    store_jobs(&scan(root)?, db, path, p)
}

fn store_jobs(jobs: &[Job], db: &LogDb, path: &Path, p: &Progress) -> R<Report> {
    let old_size: u64 = jobs.iter().map(|j| j.len).sum();
    p.step(old_size);
    let last_ad: i64 = db.conn.query_row("SELECT COALESCE(MAX(id), 0) FROM ads", [], |r| r.get(0))?;
    let marks = db.conn.prepare("SELECT owner, key, time, count FROM sync")?.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?))))?.collect::<Result<_, _>>()?;
    let sh = Shared {
        marks,
        ads: Ads { shards: (0..64).map(|_| Mutex::default()).collect(), next: AtomicI64::new(last_ad + 1), path: (last_ad > 0).then(|| path.to_path_buf()) },
        offset: db.offset,
        progress: p,
        skipped: AtomicU64::new(0),
        failures: Failures::default(),
        path,
    };
    let mut ad_packer = zstd::bulk::Compressor::new(3)?;
    let mut handled = 0;
    db.conn.execute_batch("BEGIN")?;
    parallel(jobs, |job, tx| import_job(job, &sh, tx), |msg| {
        match msg {
            Msg::Ad(id, poster, hash, text) => {
                db.conn.prepare_cached("INSERT INTO ads(id, poster, hash, text) VALUES(?1, ?2, ?3, ?4)")?.execute(params![id, poster, hash as i64, ad_packer.compress(text.as_bytes())?])?;
            }
            Msg::Block { key, owner, name, day, raw, seen, marks } => {
                let conv = db.conv_id(&key, &owner, &name, false)?;
                if !raw.is_empty() {
                    db.add_block(conv, day, &raw)?;
                }
                for (who, day, first, last) in seen {
                    db.conn.prepare_cached(SEEN)?.execute(params![conv, who, day, first, last])?;
                }
                for (who, file, time, count) in marks {
                    let first = !sh.marks.contains_key(&(who.clone(), file.clone()));
                    db.set_sync(&who, &file, (time, count), first)?;
                }
            }
        }
        handled += 1;
        if handled % 500 == 0 {
            db.conn.execute_batch("COMMIT; BEGIN")?;
        }
        Ok(())
    })?;
    db.conn.execute_batch("COMMIT")?;
    Ok(sh.failures.into(Report { folder_size: old_size, skipped: sh.skipped.load(Relaxed), ..Default::default() }))
}

#[derive(Debug, Default, PartialEq)]
pub struct Estimate {
    /// Upper bound: an ad repeated over weeks counts once per sampled day.
    pub store: u64,
    pub zip: u64,
}

struct Count(u64);

impl io::Write for Count {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0 += b.len() as u64;
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Samples every Nth local day (about 2%, at least 64 MB, a smaller folder is read whole) through
/// the import into a throwaway store, and deflates as the backup does.
pub fn estimate(root: &Path, p: &Progress) -> io::Result<Estimate> {
    estimate_from(root, p, 64 << 20)
}

fn estimate_from(root: &Path, p: &Progress, floor: u64) -> io::Result<Estimate> {
    let mut jobs = scan(root)?;
    let total: u64 = jobs.iter().map(|j| j.len).sum();
    let n = total / (total / 50).max(floor);
    let mut sampled = 0;
    for f in jobs.iter_mut().flat_map(|j| j.files.iter_mut()) {
        let len = fs::metadata(&f.path).map_or(0, |m| m.len());
        let mut idx = f.path.clone().into_os_string();
        idx.push(".idx");
        let days = fs::read(idx).ok().and_then(|b| Index::parse(&b)).map(|i| i.days);
        let ranges = if n <= 1 {
            vec![(0, len)]
        } else if let Some(days) = days {
            let mut ends: Vec<u64> = days.iter().map(|d| d.1).collect();
            ends.sort_unstable();
            days.iter().filter(|d| (d.0 as u64).is_multiple_of(n)).map(|d| (d.1.min(len), ends.iter().copied().find(|&o| o > d.1).unwrap_or(len).min(len))).filter(|r| r.0 < r.1).collect()
        } else {
            vec![(0, len / n)]
        };
        sampled += ranges.iter().map(|r| r.1 - r.0).sum::<u64>();
        f.ranges = Some(ranges);
    }
    let all = tree(root)?.1;
    if sampled == 0 || p.cancelled() {
        return if p.cancelled() { Err(cancelled()) } else { Ok(Estimate::default()) };
    }
    let dir = std::env::temp_dir().join(format!("fcq-estimate-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())));
    let result = std::thread::scope(|s| {
        let zipped = s.spawn(|| -> io::Result<u64> {
            let mut zip = zip::ZipWriter::new_stream(Count(0));
            let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(1)).large_file(true);
            let mut buf = vec![0u8; 1 << 20];
            for (i, f) in jobs.iter().flat_map(|j| &j.files).enumerate() {
                let mut file = File::open(&f.path)?;
                zip.start_file(i.to_string(), options)?;
                for &(from, to) in f.ranges.iter().flatten() {
                    file.seek(SeekFrom::Start(from))?;
                    let mut left = to - from;
                    while left > 0 {
                        if p.cancelled() {
                            return Err(cancelled());
                        }
                        let want = left.min(buf.len() as u64) as usize;
                        let n = file.read(&mut buf[..want])?;
                        if n == 0 {
                            break;
                        }
                        io::Write::write_all(&mut zip, &buf[..n])?;
                        left -= n as u64;
                    }
                }
            }
            Ok(zip.finish()?.into_inner().0)
        });
        let path = dir.join("logs.sqlite3");
        let store = LogDb::open(&path).and_then(|db| {
            let _ = db.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
            let empty = fs::metadata(&path)?.len();
            store_jobs(&jobs, &db, &path, p).map_err(io::Error::other)?;
            let _ = db.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
            Ok((empty, fs::metadata(&path)?.len()))
        });
        Ok::<_, io::Error>((store, zipped.join().map_err(|_| io::Error::other("deflating panicked"))?))
    });
    let _ = fs::remove_dir_all(&dir);
    let (store, zip) = result?;
    let (store, zip) = (store?, zip?);
    if p.cancelled() {
        return Err(cancelled());
    }
    let scale = |x: u64, of: u64| (x as f64 * of as f64 / sampled as f64) as u64;
    Ok(Estimate { store: store.0 + scale(store.1.saturating_sub(store.0), total), zip: scale(zip, all) })
}

fn tail_mark(recs: &[Record]) -> (u32, u32) {
    let time = recs.last().map_or(0, |r| r.time);
    (time, recs.iter().filter(|r| r.time == time).count() as u32)
}

/// The last records plus every other one of the last second, however many share it.
fn same_second_tail(log: &LogStore, character: &str, file: &str) -> R<Vec<Record>> {
    let mut n = 64;
    loop {
        let recs = log.backlog(character, file, n)?;
        if recs.len() < n || recs.first().map(|r| r.time) != recs.last().map(|r| r.time) {
            return Ok(recs);
        }
        n *= 4;
    }
}

fn append_missing(db: &LogDb, log: &LogStore, (character, file, key, name): &(String, String, String, String), imported: bool, written: &AtomicU64) -> R<Option<(u32, u32)>> {
    let mark = tail_mark(&same_second_tail(log, character, file)?);
    let channel = key.starts_with('#');
    // Up to there, a channel's lines the file lacks are other characters' copies.
    let complete = if channel && imported { db.complete(character, file)? } else { 0 };
    let mut have: HashMap<Vec<u8>, Vec<u32>> = HashMap::new();
    if mark.0 > 0 {
        for rec in crate::logs::decode_past_damage(&log.raw(character, file)?) {
            if let Ok(b) = rec.encode() {
                have.entry(b[4..].to_vec()).or_default().push(rec.time);
            }
        }
    }
    let (mut any, mut late) = (false, Vec::new());
    for (day, _) in db.day_sizes(character, key)? {
        let mut new = Vec::new();
        for rec in db.read_day(character, key, day)? {
            let there = take_stored(&mut have, &rec.encode()?, |t| if channel { near(t, rec.time) } else { t == rec.time });
            if there || (rec.time <= complete && rec.time < mark.0) {
                continue;
            }
            if rec.time < mark.0 { late.push(rec) } else { new.push(rec) }
        }
        log.append_many(character, file, name, &new)?;
        written.fetch_add(new.len() as u64, Relaxed);
        any |= !new.is_empty();
    }
    if !late.is_empty() {
        log.merge(character, file, &late)?;
        written.fetch_add(late.len() as u64, Relaxed);
        any = true;
    }
    if !db.damaged().is_empty() {
        return Err("damaged record in the log store".into());
    }
    if !any {
        return Ok(None);
    }
    let covered = mark == (0, 0) || db.sync(character, file)? >= Some(mark);
    Ok(if covered { Some(tail_mark(&same_second_tail(log, character, file)?)) } else { None })
}

/// `marks`: imports read `root`, so they go on from where this leaves it. Not for a copy elsewhere.
pub fn export(path: &Path, root: &Path, p: &Progress, marks: bool) -> io::Result<Report> {
    let db = LogDb::open(path)?;
    let mut report = to_folder(&db, path, root, p, marks).map_err(io::Error::other)?;
    report.cancelled = p.cancelled();
    Ok(report)
}

fn to_folder(db: &LogDb, path: &Path, root: &Path, p: &Progress, marks: bool) -> R<Report> {
    // A file named as another client spelled the key (`#Frontpage`) is the one to append to.
    let mut jobs = Vec::new();
    for character in db.characters()? {
        let files: HashMap<String, String> = fs::read_dir(past_devices(root.join(&character).join("logs"))).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).map(|f| (f.to_lowercase(), f)).collect();
        for (key, name) in db.conversations(&character)? {
            jobs.push((character.clone(), files.get(&key.to_lowercase()).cloned().unwrap_or_else(|| key.clone()), key, name));
        }
    }
    p.step(jobs.len() as u64);
    let (log, written, files, failures) = (LogStore::new(root), AtomicU64::new(0), AtomicU64::new(0), Failures::default());
    parallel(
        &jobs,
        |job @ (character, file, key, _), tx| {
            if p.cancelled() {
                return;
            }
            let mine = AtomicU64::new(0);
            let mark: R<_> = LogDb::open(path).map_err(Into::into).and_then(|db| append_missing(&db, &log, job, marks, &mine));
            let n = mine.load(Relaxed);
            written.fetch_add(n, Relaxed);
            p.done.fetch_add(1, Relaxed);
            match mark {
                Ok(mark) => {
                    files.fetch_add(u64::from(n > 0), Relaxed);
                    drop(tx.send(mark.map(|m| (character.clone(), file.clone(), m))))
                }
                Err(e) => failures.add(format!("{character}/{key}: {e}")),
            }
        },
        |mark| match mark {
            Some((character, file, m)) if marks => Ok(db.set_sync(&character, &file, m, true)?),
            _ => Ok(()),
        },
    )?;
    Ok(failures.into(Report { store_size: fs::metadata(path).map_or(0, |m| m.len()), files: files.load(Relaxed), records: written.load(Relaxed), ..Default::default() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logdb::tests::{open, tmp};
    use crate::logs;

    const fn at(d: u32, secs: u32) -> u32 {
        d * 86400 + 43200 + secs
    }

    fn rec(time: u32, kind: u8, sender: &str, text: &str) -> Record {
        Record { time, kind, sender: sender.into(), text: text.into() }
    }

    fn show(r: Record) -> String {
        format!("{}:{}", r.sender, r.text)
    }

    fn texts(l: &LogDb, character: &str, key: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (day, _) in l.day_sizes(character, key).unwrap() {
            out.extend(l.read_day(character, key, day).unwrap().into_iter().map(show));
        }
        out
    }

    fn folder_texts(l: &LogStore, character: &str, key: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (day, _) in l.day_sizes(character, key).unwrap() {
            out.extend(l.read_day(character, key, day).unwrap().into_iter().map(show));
        }
        out
    }

    fn folder(root: &Path) -> LogStore {
        let f = LogStore::new(root);
        let a = |c: &str, key: &str, name: &str, r: Record| f.append(c, key, name, &r).unwrap();
        a("Me", "#frontpage", "Frontpage", rec(at(1, 0), 0, "Eve", "hello"));
        a("Alt", "#frontpage", "Frontpage", rec(at(1, 1), 0, "Eve", "hello"));
        a("Me", "#frontpage", "Frontpage", rec(at(1, 10), 2, "Eve", "Ad text"));
        a("Alt", "#frontpage", "Frontpage", rec(at(1, 11), 2, "Eve", "Ad text"));
        a("Me", "#frontpage", "Frontpage", rec(at(2, 0), 2, "Eve", "Ad text"));
        a("Me", "#frontpage", "Frontpage", rec(at(2, 5), 0, "Eve", "hello"));
        a("Alt", "#frontpage", "Frontpage", rec(at(2, 5), 0, "Eve", "hello"));
        a("Me", "bob", "Bob", rec(at(1, 3), 0, "Bob", "psst"));
        a("Alt", "bob", "Bob", rec(at(1, 3), 0, "Bob", "psst"));
        a("Me", "_", "Console", rec(at(1, 4), 5, "", "Welcome"));
        f
    }

    #[test]
    fn names_of_windows_devices_are_files() {
        let (dir, root) = (tmp("devices"), tmp("devices-root"));
        let f = LogStore::new(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        for name in ["Con", "Nul", "Aux", "Prn", "Com1", "Lpt1"] {
            let key = name.to_lowercase();
            f.append(name, &key, name, &rec(at(1, 0), 0, name, "one")).unwrap();
            f.append(name, &key, name, &rec(at(3, 0), 0, name, "three")).unwrap();
            f.merge(name, &key, &[rec(at(2, 0), 0, name, "two")]).unwrap();
            assert_eq!(folder_texts(&f, name, &key), ["one", "two", "three"].map(|t| format!("{name}:{t}")));
            assert_eq!(f.fix(name).unwrap(), None);

            let cache = crate::profile::Cache { dir: dir.join("profiles") };
            cache.put(name, &serde_json::json!({ "name": name }), 7).unwrap();
            cache.put("bob", &serde_json::json!({}), 7).unwrap();
            assert_eq!(cache.get(name).unwrap().0["name"], name);
        }
        f.append("Me", "#equestria ", "Equestria ", &rec(at(1, 0), 0, "Me", "hi")).unwrap();
        let mut found = settings::folder_characters(&root);
        found.sort();
        assert_eq!(found, ["Aux", "Com1", "Con", "Lpt1", "Me", "Nul", "Prn"]);
        assert_eq!(survey(&root).unwrap().characters, 7);
        let zip = dir.join("backup.zip");
        backup_folder(&root, &zip, &p).unwrap();
        assert!(zip::ZipArchive::new(File::open(&zip).unwrap()).unwrap().by_name("Con/logs/con").is_ok());
        assert!(zip::ZipArchive::new(File::open(&zip).unwrap()).unwrap().by_name("Me/logs/#equestria ").is_ok());

        assert_eq!(import(&root, &path, &p).unwrap().failed, 0);
        assert_eq!(texts(&LogDb::open(&path).unwrap(), "Nul", "nul"), ["Nul:one", "Nul:two", "Nul:three"]);
        let back = dir.join("back");
        assert_eq!(export(&path, &back, &p, false).unwrap().failed, 0);
        assert_eq!(folder_texts(&LogStore::new(&back), "Con", "con").len(), 3);
        for d in [dir, root] {
            let _ = fs::remove_dir_all(if cfg!(windows) { fs::canonicalize(&d).unwrap() } else { d });
        }
    }

    #[test]
    fn folder_to_store_merges_copies_and_resumes_by_appending() {
        let (dir, root) = (tmp("to-store"), tmp("to-store-root"));
        let f = folder(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        let report = import(&root, &path, &p).unwrap();
        assert!(report.folder_size > 0 && report.store_size > 0);
        let db = LogDb::open(&path).unwrap();
        assert_eq!(texts(&db, "Me", "#frontpage"), ["Eve:hello", "Eve:Ad text", "Eve:Ad text", "Eve:hello"], "copies dropped, the repeat kept");
        assert_eq!(texts(&db, "Alt", "#frontpage").len(), 4, "Alt was in the channel both days");
        assert_eq!(texts(&db, "Alt", "bob"), ["Bob:psst"], "private conversations stay per character");
        assert_eq!(texts(&db, "Me", "_"), [":Welcome"]);
        assert_eq!(db.conn.query_row("SELECT COUNT(*) FROM ads", [], |r| r.get::<_, i64>(0)).unwrap(), 1, "the ad is stored once, with both posts");
        assert_eq!(db.conversations("Alt").unwrap().len(), 2);
        assert_eq!(p.done.load(Relaxed), p.total.load(Relaxed));

        let count = |db: &LogDb| {
            let mut q = db.conn.prepare("SELECT data, size FROM days").unwrap();
            let lines = q.query_map([], |r| Ok(crate::logs::spans(&zstd::bulk::decompress(&r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)? as usize).unwrap()).count())).unwrap();
            lines.map(Result::unwrap).sum::<usize>()
        };
        let before = count(&db);
        to_store(&root, &db, &path, &p).unwrap();
        assert_eq!(count(&db), before, "an idempotent re-run");
        f.append("Me", "bob", "Bob", &rec(at(1, 3), 0, "Bob", "same second")).unwrap();
        f.append("Me", "bob", "Bob", &rec(at(3, 0), 0, "Me", "later")).unwrap();
        f.append("Me", "#frontpage", "Frontpage", &rec(at(2, 5), 0, "Zed", "new")).unwrap();
        f.append("Alt", "#frontpage", "Frontpage", &rec(at(2, 6), 0, "Zed", "new")).unwrap();
        to_store(&root, &db, &path, &p).unwrap();
        assert_eq!(texts(&db, "Me", "bob"), ["Bob:psst", "Bob:same second", "Me:later"]);
        assert_eq!(texts(&db, "Me", "#frontpage").last().unwrap(), "Zed:new");
        assert_eq!(count(&db), before + 3, "only what was missing");
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn a_copy_that_shows_up_after_an_import_adds_only_what_is_new() {
        let (dir, root) = (tmp("late-copy"), tmp("late-copy-root"));
        let f = LogStore::new(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        let say = |c: &str, t, text: &str| f.append(c, "#room", "Room", &rec(at(1, t), 0, "Eve", text)).unwrap();
        for _ in 0..3 {
            say("Me", 0, "burst");
        }
        say("Me", 10, "bye");
        import(&root, &path, &p).unwrap();
        for _ in 0..3 {
            say("Alt", 1, "burst");
        }
        say("Alt", 11, "bye");
        say("Alt", 20, "only");
        import(&root, &path, &p).unwrap();
        let db = LogDb::open(&path).unwrap();
        assert_eq!(texts(&db, "Me", "#room"), ["Eve:burst", "Eve:burst", "Eve:burst", "Eve:bye", "Eve:only"], "the burst stays three, copies a second off are not added");
        import(&root, &path, &p).unwrap();
        assert_eq!(texts(&db, "Me", "#room").len(), 5, "and nothing more on a third run");
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cant_be_read_fails_the_import() {
        let (dir, root) = (tmp("no-read"), tmp("no-read-root"));
        folder(&root);
        fs::create_dir_all(root.join("Settings Only/settings")).unwrap();
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        use std::os::unix::fs::PermissionsExt;
        let mode = |m| fs::set_permissions(root.join("Me/logs"), fs::Permissions::from_mode(m)).unwrap();
        mode(0);
        if fs::read_dir(root.join("Me/logs")).is_err() {
            assert!(import(&root, &path, &p).is_err());
        }
        mode(0o700);
        assert!(import(&root.join("gone"), &path, &p).is_err());
        assert_eq!(import(&root, &path, &p).unwrap().failed, 0, "a character without logs is fine");
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn a_line_from_the_future_doesnt_stop_later_imports() {
        let (dir, root) = (tmp("future"), tmp("future-root"));
        let (f, path, p) = (LogStore::new(&root), dir.join("logs.sqlite3"), Progress::default());
        let line = |time, text: &str| f.append("Me", "bob", "Bob", &Record { time, kind: 0, sender: "Bob".into(), text: text.into() }).unwrap();
        line(1_700_000_000, "a");
        line(u32::MAX - 1, "clock wrong");
        line(1_700_000_100, "b");
        import(&root, &path, &p).unwrap();
        line(1_700_000_200, "c");
        import(&root, &path, &p).unwrap();
        let db = LogDb::open(&path).unwrap();
        let mut texts: Vec<_> = db.day_sizes("Me", "bob").unwrap().into_iter().flat_map(|(d, _)| db.read_day("Me", "bob", d).unwrap()).map(|r| r.text).collect();
        texts.sort();
        assert_eq!(texts, ["a", "b", "c", "clock wrong"]);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[cfg(unix)]
    #[test]
    fn a_channel_with_an_unreadable_copy_waits_whole_for_the_retry() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, root) = (tmp("unreadable"), tmp("unreadable-root"));
        folder(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        let alt = root.join("Alt/logs/#frontpage");
        fs::set_permissions(&alt, fs::Permissions::from_mode(0o000)).unwrap();
        if File::open(&alt).is_ok() {
            return; // root reads anything
        }
        let report = import(&root, &path, &p).unwrap();
        assert_eq!(report.failed, 1, "the failure is reported");
        let db = LogDb::open(&path).unwrap();
        assert!(texts(&db, "Me", "#frontpage").is_empty(), "nothing of the channel yet");
        assert_eq!(texts(&db, "Me", "bob"), ["Bob:psst"], "other jobs went through");
        fs::set_permissions(&alt, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(import(&root, &path, &p).unwrap().failed, 0);
        assert_eq!(texts(&db, "Me", "#frontpage"), ["Eve:hello", "Eve:Ad text", "Eve:Ad text", "Eve:hello"], "no duplicates");
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn channel_keys_keep_their_case_both_ways() {
        let (dir, root, back) = (tmp("case"), tmp("case-root"), tmp("case-back"));
        let f = LogStore::new(&root);
        f.append("Me", "#Frontpage", "Frontpage", &rec(at(1, 0), 0, "Eve", "one")).unwrap();
        f.append("Alt", "#frontpage", "Frontpage", &rec(at(1, 50), 0, "Eve", "two")).unwrap();
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        fs::File::options().write(true).open(root.join("Alt/logs/#frontpage")).unwrap().set_modified(future).unwrap();
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        import(&root, &path, &p).unwrap();
        let db = LogDb::open(&path).unwrap();
        assert_eq!(db.conn.query_row("SELECT COUNT(*) FROM conversations", [], |r| r.get::<_, i64>(0)).unwrap(), 1, "one conversation");
        assert_eq!(db.conversations("Me").unwrap()[0].0, "#frontpage", "spelled as the newest file");
        assert_eq!(texts(&db, "Me", "#FRONTPAGE"), ["Eve:one", "Eve:two"]);
        db.append("Me", "#Frontpage", "Frontpage", &rec(at(2, 0), 0, "Eve", "three")).unwrap();
        assert_eq!(db.conversations("Alt").unwrap()[0].0, "#Frontpage");
        to_folder(&db, &path, &back, &p, true).unwrap();
        let names: Vec<String> = fs::read_dir(back.join("Me/logs")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert!(names.contains(&"#Frontpage".into()) && !names.contains(&"#frontpage".into()), "{names:?}");
        fs::remove_dir_all(back.join("Alt")).unwrap();
        fs::create_dir_all(back.join("Alt/logs")).unwrap();
        fs::write(back.join("Alt/logs/#FrontPAGE"), b"").unwrap();
        db.set_sync("Alt", "#FrontPAGE", (0, 0), false).unwrap();
        to_folder(&db, &path, &back, &p, true).unwrap();
        let names: Vec<_> = fs::read_dir(back.join("Alt/logs")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().all(|n| n.to_lowercase().starts_with("#frontpage")) && names.contains(&"#FrontPAGE.idx".to_string()), "{names:?}");
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root), fs::remove_dir_all(back));
    }

    #[test]
    fn damaged_files_are_read_on_from_the_next_day() {
        let (dir, root) = (tmp("damaged"), tmp("damaged-root"));
        let day = |d: u32, text: &str| rec(at(d, 0), 0, "Bob", text).encode().unwrap();
        let (d1, garbage, d2) = (day(1, "one"), vec![9u8; 7], day(2, "two"));
        let mut log = d1.clone();
        log.extend(&garbage);
        log.extend(&d2);
        let mut idx = logs::idx_header("Bob");
        idx.extend(logs::idx_entry(1, 0));
        idx.extend(logs::idx_entry(2, (d1.len() + garbage.len()) as u64));
        let logs_dir = root.join("Me/logs");
        fs::create_dir_all(&logs_dir).unwrap();
        fs::write(logs_dir.join("bob"), log).unwrap();
        fs::write(logs_dir.join("bob.idx"), idx).unwrap();
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        let report = import(&root, &path, &p).unwrap();
        assert_eq!(report.skipped, 7);
        assert_eq!(texts(&LogDb::open(&path).unwrap(), "Me", "bob"), ["Bob:one", "Bob:two"]);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    fn damaged_log(root: &Path, parts: &[Vec<u8>], days: &[(usize, u16)]) {
        let mut idx = logs::idx_header("Bob");
        for &(n, day) in days {
            idx.extend(logs::idx_entry(day, parts[..n].iter().map(|p| p.len() as u64).sum()));
        }
        let logs_dir = root.join("Me/logs");
        fs::create_dir_all(&logs_dir).unwrap();
        fs::write(logs_dir.join("bob"), parts.concat()).unwrap();
        fs::write(logs_dir.join("bob.idx"), idx).unwrap();
    }

    #[test]
    fn garbage_inside_a_day_loses_only_the_garbage() {
        let (dir, root) = (tmp("scan"), tmp("scan-root"));
        let line = |s: u32, text: &str| rec(at(1, s), 0, "Bob", text).encode().unwrap();
        let garbage = vec![0, 0, 0, 0, 0, 3, b'B', b'o', b'b', 200, 0, 1, 2, 3];
        damaged_log(&root, &[line(0, "one"), line(1, "two"), garbage.clone(), line(2, "three"), line(3, "four")], &[(0, 1)]);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        let report = import(&root, &path, &p).unwrap();
        assert_eq!(report.skipped, garbage.len() as u64);
        assert_eq!(texts(&LogDb::open(&path).unwrap(), "Me", "bob"), ["Bob:one", "Bob:two", "Bob:three", "Bob:four"]);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn an_index_without_later_days_does_not_lose_what_follows_the_damage() {
        let (dir, root) = (tmp("scan-idx"), tmp("scan-idx-root"));
        let line = |d: u32, text: &str| rec(at(d, 0), 0, "Bob", text).encode().unwrap();
        damaged_log(&root, &[line(1, "one"), vec![9u8; 7], line(2, "two"), line(3, "three")], &[(0, 1)]);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        let report = import(&root, &path, &p).unwrap();
        assert_eq!(report.skipped, 7);
        assert_eq!(texts(&LogDb::open(&path).unwrap(), "Me", "bob"), ["Bob:one", "Bob:two", "Bob:three"]);
        let far = rec(4_000_000_000, 0, "Bob", "far").encode().unwrap();
        let (dir2, root2) = (tmp("scan-far"), tmp("scan-far-root"));
        damaged_log(&root2, &[line(1, "one"), vec![9u8; 7], far, line(2, "two")], &[(0, 1)]);
        let report = import(&root2, &dir2.join("logs.sqlite3"), &p).unwrap();
        assert!(report.skipped > 7);
        assert_eq!(texts(&LogDb::open(&dir2.join("logs.sqlite3")).unwrap(), "Me", "bob"), ["Bob:one", "Bob:two"]);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root), fs::remove_dir_all(dir2), fs::remove_dir_all(root2));
    }

    #[test]
    fn store_to_folder_expands_ads_and_appends_only_what_is_missing() {
        let (dir, root) = (tmp("to-folder"), tmp("to-folder-root"));
        let db = open(&dir);
        let path = dir.join("logs.sqlite3");
        let put = |c: &str, key: &str, r: Record| db.append(c, key, if key == "bob" { "Bob" } else { "Frontpage" }, &r).unwrap();
        put("Me", "#frontpage", rec(at(1, 0), 0, "Eve", "hello"));
        put("Me", "#frontpage", rec(at(1, 2), 2, "Eve", "Ad text"));
        put("Alt", "#frontpage", rec(at(2, 2), 2, "Eve", "Ad text"));
        put("Me", "#frontpage", rec(at(2, 2), 2, "Eve", "Ad text"));
        put("Me", "bob", rec(at(1, 3), 0, "Bob", "psst"));
        put("Alt", "#frontpage", rec(at(2, 9), 0, "Zed", "late"));
        put("Me", "#frontpage", rec(at(2, 9), 0, "Zed", "late"));
        put("Me", "#frontpage", rec(at(2, 0) - 14400, 0, "Eve", "early"));
        put("Me", "#frontpage", rec(at(2, 2) - 60, 0, "Eve", "soon"));
        put("Me", "#frontpage", rec(at(2, 3600), 0, "Eve", "after"));
        db.close_old().unwrap();
        let p = Progress::default();
        let report = to_folder(&db, &path, &root, &p, true).unwrap();
        assert!(report.store_size > 0);
        assert_eq!((report.files, report.records), (3, 11), "Alt's channel file, Me's channel file and PM; every line (ads in full)");
        let f = LogStore::new(&root);
        assert_eq!(folder_texts(&f, "Me", "#frontpage"), ["Eve:hello", "Eve:Ad text", "Eve:early", "Eve:soon", "Eve:Ad text", "Zed:late", "Eve:after"]);
        assert_eq!(folder_texts(&f, "Alt", "#frontpage"), ["Eve:soon", "Eve:Ad text", "Zed:late"], "only while Alt was in the channel, ads in full");
        assert_eq!(f.index("Me", "bob").unwrap().unwrap().name, "Bob");
        assert_eq!(p.done.load(Relaxed), 3, "every conversation of every character");

        to_folder(&db, &path, &root, &p, true).unwrap();
        assert_eq!(folder_texts(&f, "Me", "bob"), ["Bob:psst"]);
        put("Me", "bob", rec(at(1, 3), 0, "Bob", "same second"));
        put("Me", "bob", rec(at(4, 0), 0, "Me", "newer"));
        to_folder(&db, &path, &root, &p, true).unwrap();
        assert_eq!(folder_texts(&f, "Me", "bob"), ["Bob:psst", "Bob:same second", "Me:newer"]);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn an_unwritable_destination_fails_the_export_and_does_not_switch() {
        let (dir, root) = (tmp("unwritable"), tmp("unwritable-root"));
        let path = dir.join("logs.sqlite3");
        LogDb::open(&path).unwrap().append("Me", "bob", "Bob", &rec(at(1, 0), 0, "Bob", "hi")).unwrap();
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Me"), b"a file, not a folder").unwrap();
        let r = export(&path, &root, &Progress::default(), true).unwrap();
        assert_eq!((r.failed, r.errors.len(), r.records), (1, 1, 0));
        let mut g = Global::default();
        assert!(!r.switch_to_folder(&mut g, &root));
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn marks_after_a_round_trip_keep_store_records_from_coming_back() {
        let (dir, root) = (tmp("round"), tmp("round-root"));
        folder(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        import(&root, &path, &p).unwrap();
        let db = LogDb::open(&path).unwrap();
        db.append("Me", "bob", "Bob", &rec(at(5, 0), 0, "Me", "from the store")).unwrap();
        export(&path, &root, &p, true).unwrap();
        assert_eq!(folder_texts(&LogStore::new(&root), "Me", "bob").last().unwrap(), "Me:from the store");
        assert_eq!(export(&path, &root, &p, true).unwrap().records, 0, "already there");
        import(&root, &path, &p).unwrap();
        assert_eq!(texts(&db, "Me", "bob"), ["Bob:psst", "Me:from the store"]);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn store_lines_older_than_the_folders_end_are_merged_in() {
        let (dir, root) = (tmp("merge"), tmp("merge-root"));
        let f = folder(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        import(&root, &path, &p).unwrap();
        let db = LogDb::open(&path).unwrap();
        db.append("Me", "bob", "Bob", &rec(at(5, 0), 0, "Me", "fcq day 5")).unwrap();
        f.append("Me", "bob", "Bob", &rec(at(7, 0), 0, "Bob", "rising day 7")).unwrap();
        let r = export(&path, &root, &p, true).unwrap();
        assert_eq!((r.records, r.failed), (1, 0));
        assert_eq!(folder_texts(&f, "Me", "bob"), ["Bob:psst", "Me:fcq day 5", "Bob:rising day 7"]);
        assert_eq!(f.index("Me", "bob").unwrap().unwrap().days.iter().map(|d| d.0).collect::<Vec<_>>(), [1, 5, 7]);
        assert!(fs::read_dir(root.join("Me/logs-backup")).unwrap().next().is_some());
        assert_eq!(export(&path, &root, &p, true).unwrap().records, 0, "already there");

        db.append("Me", "bob", "Bob", &rec(at(6, 0), 0, "Me", "fcq day 6")).unwrap();
        let mut b = fs::read(root.join("Me/logs/bob")).unwrap();
        b.extend_from_slice(&[1, 2, 3]);
        b.extend_from_slice(&rec(at(8, 0), 0, "Bob", "after damage").encode().unwrap());
        fs::write(root.join("Me/logs/bob"), &b).unwrap();
        let r = export(&path, &root, &p, true).unwrap();
        assert!(r.failed == 1 && !r.switch_to_folder(&mut Global::default(), &root), "a damaged file is left to Fix Logs");
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn our_lines_from_between_two_imports_are_exported() {
        for key in ["bob", "#room"] {
            let (dir, root) = (tmp("between"), tmp("between-root"));
            let f = LogStore::new(&root);
            let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
            let theirs = |c: &str, time, text: &str| f.append(c, key, key, &rec(time, 0, "Bob", text)).unwrap();
            theirs("Me", at(1, 0), "rising day 1");
            theirs("Me", at(1, 900), "rising later");
            theirs("Alt", at(1, 450), "only Alt's file has it");
            import(&root, &path, &p).unwrap();
            let db = LogDb::open(&path).unwrap();
            db.append("Me", key, key, &rec(at(5, 0), 0, "Me", "fcq day 5")).unwrap();
            theirs("Me", at(7, 0), "rising day 7");
            import(&root, &path, &p).unwrap();
            assert_eq!(export(&path, &root, &p, true).unwrap().records, 1, "{key}");
            assert_eq!(folder_texts(&f, "Me", key), ["Bob:rising day 1", "Bob:rising later", "Me:fcq day 5", "Bob:rising day 7"]);
            assert_eq!(export(&path, &root, &p, true).unwrap().records, 0, "already there");
            let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
        }
    }

    #[test]
    fn a_clock_set_back_or_old_damage_doesnt_export_lines_again() {
        let (dir, root) = (tmp("clock"), tmp("clock-root"));
        let f = LogStore::new(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        for key in ["bob", "#room"] {
            for (s, text) in [(0, "a"), (3600, "ahead"), (3700, "ahead too"), (200, "set back")] {
                f.append("Me", key, key, &rec(at(1, s), 0, "Bob", text)).unwrap();
            }
        }
        let log = root.join("Me/logs/bob");
        let mut b = fs::read(&log).unwrap();
        let second = rec(at(1, 0), 0, "Bob", "a").encode().unwrap().len();
        b.splice(second..second, [1, 2, 3]);
        fs::write(&log, &b).unwrap();
        import(&root, &path, &p).unwrap();
        let r = export(&path, &root, &p, true).unwrap();
        assert_eq!((r.records, r.failed), (0, 0));
        assert_eq!(fs::read(&log).unwrap(), b);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn lines_an_export_wrote_past_a_mark_are_not_imported_again() {
        let (dir, root) = (tmp("again"), tmp("again-root"));
        let f = folder(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        import(&root, &path, &p).unwrap();
        let db = LogDb::open(&path).unwrap();
        f.append("Me", "bob", "Bob", &rec(at(1, 60), 0, "Bob", "psst")).unwrap();
        db.append("Me", "bob", "Bob", &rec(at(5, 0), 0, "Me", "fcq day 5")).unwrap();
        f.append("Me", "bob", "Bob", &rec(at(7, 0), 0, "Bob", "rising day 7")).unwrap();
        db.append("Me", "bob", "Bob", &rec(at(8, 0), 0, "Me", "fcq day 8")).unwrap();
        export(&path, &root, &p, true).unwrap();
        import(&root, &path, &p).unwrap();
        assert_eq!(texts(&db, "Me", "bob"), ["Bob:psst", "Bob:psst", "Me:fcq day 5", "Bob:rising day 7", "Me:fcq day 8"]);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn a_copy_made_elsewhere_keeps_the_marks_of_the_folder_imports_read() {
        let (dir, root, copy) = (tmp("copy"), tmp("copy-root"), tmp("copy-elsewhere"));
        let f = folder(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        import(&root, &path, &p).unwrap();
        let db = LogDb::open(&path).unwrap();
        db.append("Me", "bob", "Bob", &rec(at(5, 0), 0, "Me", "fcq day 5")).unwrap();
        export(&path, &copy, &p, false).unwrap();
        f.append("Me", "bob", "Bob", &rec(at(3, 0), 0, "Bob", "rising day 3")).unwrap();
        import(&root, &path, &p).unwrap();
        assert_eq!(texts(&db, "Me", "bob"), ["Bob:psst", "Bob:rising day 3", "Me:fcq day 5"]);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root), fs::remove_dir_all(copy));
    }

    #[test]
    fn horizons_layout_imports_like_the_others_and_other_files_are_left_out() {
        let (dir, root) = (tmp("horizon"), tmp("horizon-root"));
        folder(&root);
        fs::create_dir_all(root.join("_")).unwrap();
        fs::write(root.join("_/settings"), "{}").unwrap();
        fs::create_dir_all(root.join("Me/logs/.sync-abc")).unwrap();
        fs::write(root.join("Me/logs/bob.json"), "[]").unwrap();
        fs::create_dir_all(root.join("Me/settings")).unwrap();
        fs::write(root.join("Me/settings/pinned"), "{}").unwrap();
        fs::create_dir_all(root.join("Settings Only/settings")).unwrap();
        let source = survey(&root).unwrap();
        assert_eq!(source.characters, 3, "Me, Alt, and the one with settings only; not `_`");
        let real: u64 = ["Me", "Alt"].iter().flat_map(|c| fs::read_dir(root.join(c).join("logs")).unwrap().flatten()).filter(|e| !e.file_name().to_string_lossy().ends_with(".json") && e.metadata().unwrap().is_file()).map(|e| e.metadata().unwrap().len()).sum();
        assert_eq!(source.bytes, real);
        assert!(source.newest > 1_700_000_000);
        assert!(survey(&dir).is_none(), "an empty folder holds nothing");
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        let report = import(&root, &path, &p).unwrap();
        assert_eq!(report.folder_size, real - ["Me", "Alt"].iter().flat_map(|c| fs::read_dir(root.join(c).join("logs")).unwrap().flatten()).filter(|e| e.file_name().to_string_lossy().ends_with(".idx")).map(|e| e.metadata().unwrap().len()).sum::<u64>(), "the logs, not their indexes");
        let db = LogDb::open(&path).unwrap();
        assert_eq!(db.conversations("Me").unwrap().len(), 3);
        assert_eq!(db.characters().unwrap().len(), 2);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn a_cancelled_import_keeps_what_it_did_and_the_next_run_finishes() {
        let (dir, root) = (tmp("cancel"), tmp("cancel-root"));
        let f = folder(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        import(&root, &path, &p).unwrap();
        let db = LogDb::open(&path).unwrap();
        f.append("Me", "bob", "Bob", &rec(at(3, 0), 0, "Me", "later")).unwrap();
        p.cancel.store(true, Relaxed);
        import(&root, &path, &p).unwrap();
        assert_eq!(texts(&db, "Me", "bob"), ["Bob:psst"]);
        p.cancel.store(false, Relaxed);
        import(&root, &path, &p).unwrap();
        assert_eq!(texts(&db, "Me", "bob"), ["Bob:psst", "Me:later"]);

        let many: Vec<Record> = (0..60_000).map(|i| rec(at(10, i), 0, "Bob", &format!("line {i}"))).collect();
        f.append_many("Me", "big", "Big", &many).unwrap();
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(3));
                p.cancel.store(true, Relaxed);
            });
            import(&root, &path, &p).unwrap();
        });
        p.cancel.store(false, Relaxed);
        import(&root, &path, &p).unwrap();
        let got = texts(&db, "Me", "big");
        assert_eq!(got.len(), 60_000);
        assert_eq!((got[0].as_str(), got[19_999].as_str()), ("Bob:line 0", "Bob:line 19999"));
        assert!(got.windows(2).all(|w| w[0] != w[1]));
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn the_backend_follows_a_run_that_finished_and_stays_when_it_was_cancelled() {
        use crate::logdb::{Backend, choose};
        let (dir, root, back) = (tmp("switch"), tmp("switch-root"), tmp("switch-back"));
        folder(&root);
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        let mut g = Global::default();
        g.use_folder(&root);
        assert!(g.wants_folder() && g.log_root() == root);
        p.cancel.store(true, Relaxed);
        let r = import(&root, &path, &p).unwrap();
        assert!(r.cancelled && !r.switch_to_store(&mut g) && g.wants_folder());
        p.cancel.store(false, Relaxed);
        let r = import(&root, &path, &p).unwrap();
        assert!(!r.cancelled && r.switch_to_store(&mut g) && !g.wants_folder() && g.log_backend == "store");
        assert_eq!(texts(&LogDb::open(&path).unwrap(), "Me", "bob"), ["Bob:psst"]);
        assert_eq!(choose(!g.wants_folder(), &g.log_root(), &path).0, Backend::Store);

        LogDb::open(&path).unwrap().append("Me", "bob", "Bob", &rec(at(5, 0), 0, "Me", "from the store")).unwrap();
        p.cancel.store(true, Relaxed);
        let r = export(&path, &back, &p, true).unwrap();
        assert!(r.cancelled && !r.switch_to_folder(&mut g, &back) && !g.wants_folder());
        p.cancel.store(false, Relaxed);
        let r = export(&path, &back, &p, true).unwrap();
        assert!(r.switch_to_folder(&mut g, &back) && g.wants_folder() && g.log_root() == back);
        assert_eq!(folder_texts(&LogStore::new(&back), "Me", "bob"), ["Bob:psst", "Me:from the store"]);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root), fs::remove_dir_all(back));
    }

    #[test]
    fn keeping_a_folder_for_logs_names_it_unless_it_is_f_chats_own() {
        let mut g = Global::default();
        assert!(!g.wants_folder(), "the store until a choice is made");
        g.use_folder(&settings::default_log_root());
        assert!(g.wants_folder() && g.log_directory.is_empty() && g.log_root() == settings::default_log_root());
        let dir = std::env::temp_dir().join("horizon-data");
        g.use_folder(&dir);
        assert_eq!((g.log_directory.as_str(), g.log_root()), (dir.to_str().unwrap(), dir.clone()));
        g.use_store();
        assert!(!g.wants_folder());
    }

    #[test]
    fn a_store_that_cannot_be_opened_falls_back_to_the_folder_for_the_session() {
        use crate::logdb::{Backend, choose};
        let (dir, root) = (tmp("fallback"), tmp("fallback-root"));
        let path = dir.join("logs.sqlite3");
        let ok = |want, expect: Backend| { let (b, e) = choose(want, &root, &path); assert!(b == expect && e.is_none(), "{b:?} {e:?}") };
        ok(true, Backend::Store);
        ok(false, Backend::Folder(root.clone()));
        fs::write(&path, b"this is not a database, and long enough to be read as a header").unwrap();
        let (backend, problem) = choose(true, &root, &path);
        assert_eq!(backend, Backend::Folder(root.clone()));
        assert!(problem.is_some(), "told, so the app can warn");
        ok(false, Backend::Folder(root.clone()));
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }

    #[test]
    fn zips_stream_the_files_and_a_cancel_leaves_none() {
        let (dir, src) = (tmp("zip"), tmp("zip-src"));
        fs::create_dir_all(src.join("Me/logs")).unwrap();
        let big: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(src.join("Me/logs/big"), &big).unwrap();
        fs::write(src.join("Me/logs/big.idx"), b"idx").unwrap();
        fs::write(src.join("top"), b"").unwrap();
        fs::create_dir_all(&dir).unwrap();
        let (out, p) = (dir.join("backup.zip"), Progress::default());
        backup_folder(&src, &out, &p).unwrap();
        assert_eq!((p.done.load(Relaxed), p.total.load(Relaxed)), (3_000_003, 3_000_003), "progress is in bytes read");
        let mut zip = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        let mut names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["Me/logs/big", "Me/logs/big.idx", "top"]);
        let mut got = Vec::new();
        zip.by_name("Me/logs/big").unwrap().read_to_end(&mut got).unwrap();
        assert!(got == big, "the file comes back whole");
        assert!(fs::metadata(&out).unwrap().len() < big.len() as u64, "deflated");
        assert!(backup_folder(&src, &out, &p).is_err(), "never replaces a backup");
        assert!(out.exists());
        let out2 = dir.join("second.zip");
        p.cancel.store(true, Relaxed);
        let e = backup_folder(&src, &out2, &p).unwrap_err();
        assert!(is_cancelled(&e) && !out2.exists());
        p.cancel.store(false, Relaxed);
        let db = LogDb::open(&dir.join("logs.sqlite3")).unwrap();
        db.append("Me", "bob", "Bob", &rec(at(1, 0), 0, "Bob", "hi")).unwrap();
        let out3 = dir.join("store.zip");
        backup_store(&dir.join("logs.sqlite3"), &out3, &p).unwrap();
        assert!(!dir.join("store.copy.sqlite3").exists(), "the copy made for it is gone");
        let (out4, sibling) = (dir.join("again.zip"), dir.join("again.copy.sqlite3"));
        fs::write(&sibling, b"mine").unwrap();
        backup_store(&dir.join("logs.sqlite3"), &out4, &p).unwrap();
        assert_eq!(fs::read(&sibling).unwrap(), b"mine", "a file with the temporary name's old pattern stays");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(src.join("Me"), fs::Permissions::from_mode(0o000)).unwrap();
            let out5 = dir.join("unreadable.zip");
            assert!(backup_folder(&src, &out5, &p).is_err() && !out5.exists(), "an unreadable folder fails the backup, not drops out of it");
            fs::set_permissions(src.join("Me"), fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count(), 0);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = dir.join("locked");
            fs::create_dir(&locked).unwrap();
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
            assert!(backup_store(&dir.join("logs.sqlite3"), &locked.join("x.zip"), &p).is_err(), "an unwritable folder fails, not loops");
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let mut zip = zip::ZipArchive::new(File::open(&out3).unwrap()).unwrap();
        let restored = dir.join("restored");
        fs::create_dir_all(&restored).unwrap();
        io::copy(&mut zip.by_name("logs.sqlite3").unwrap(), &mut File::create(restored.join("logs.sqlite3")).unwrap()).unwrap();
        assert_eq!(texts(&LogDb::open(&restored.join("logs.sqlite3")).unwrap(), "Me", "bob"), ["Bob:hi"]);
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(src));
    }

    #[test]
    fn estimates_come_from_a_sample_and_a_cancel_stops_them() {
        let (dir, root, back) = (tmp("estimate"), tmp("estimate-root"), tmp("estimate-back"));
        let f = LogStore::new(&root);
        let ad = "Come and see my wonderful, long advertisement text, with details about everything on offer. ".repeat(6);
        for d in 1..=240u32 {
            for c in ["Me", "Alt", "Third"] {
                for i in 0..6u32 {
                    let text = format!("{} line {d}/{i} {}", c, (d * 7919 + i * 104729) % 100003);
                    f.append(c, "bob", "Bob", &rec(at(d, i), 0, "Bob", &text)).unwrap();
                }
            }
            for i in 0..4u32 {
                let r = rec(at(d, 100 + i), if i == 0 { 2 } else { 0 }, "Eve", &if i == 0 { ad.clone() } else { format!("talk {d} {i} {}", (d * 31 + i) % 977) });
                f.append("Me", "#frontpage", "Frontpage", &r).unwrap();
                f.append("Alt", "#frontpage", "Frontpage", &r).unwrap();
            }
        }
        let real = import(&root, &dir.join("logs.sqlite3"), &Progress::default()).unwrap().store_size;
        fs::create_dir_all(&back).unwrap();
        let zipped = back.join("b.zip");
        backup_folder(&root, &zipped, &Progress::default()).unwrap();
        let zip = fs::metadata(&zipped).unwrap().len();
        let e = estimate_from(&root, &Progress::default(), 60_000).unwrap();
        eprintln!("store {} (real {real}), zip {} (real {zip})", e.store, e.zip);
        assert!(e.store as f64 >= real as f64 * 0.8 && e.store <= real * 3, "store estimate {} of {real}", e.store);
        assert!((e.zip as f64 - zip as f64).abs() <= zip as f64 * 0.25, "zip estimate {} of {zip}", e.zip);
        let whole = estimate_from(&root, &Progress::default(), u64::MAX).unwrap();
        assert!(whole.store as f64 >= real as f64 * 0.8 && whole.store as f64 <= real as f64 * 1.2, "{} of {real}", whole.store);
        let p = Progress::default();
        p.cancel.store(true, Relaxed);
        assert!(is_cancelled(&estimate_from(&root, &p, 60_000).unwrap_err()));
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root), fs::remove_dir_all(back));
    }

    #[test]
    fn many_in_one_second_are_not_duplicated() {
        let (dir, root) = (tmp("same"), tmp("same-root"));
        let f = LogStore::new(&root);
        for i in 0..100 {
            f.append("Me", "bob", "Bob", &rec(at(1, 3), 0, "Bob", &format!("m{i}"))).unwrap();
        }
        let (path, p) = (dir.join("logs.sqlite3"), Progress::default());
        import(&root, &path, &p).unwrap();
        let db = LogDb::open(&path).unwrap();
        for _ in 0..2 {
            to_folder(&db, &path, &root, &p, true).unwrap();
            assert_eq!(folder_texts(&f, "Me", "bob").len(), 100);
        }
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(root));
    }
}
