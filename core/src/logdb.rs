//! FCQ's log store: one SQLite file (`logs.sqlite3`, data folder).
//! A day is one zstd block of 3.0 records (`days`). The open day sits uncompressed in `today` until
//! a later day's record (or the next start) closes it. A channel is one conversation shared by all
//! own characters (`owner` ""): a line several logged is stored once, and `seen` keeps each
//! character's first and last line there per day, so it reads only that span (± `AROUND`). Each
//! distinct ad (poster + text) is stored once in `ads`. An AD record in a block holds the 8-byte LE
//! `ads.id` instead of text.

use crate::logs::{Logs, Record, is_long_post, kind, local_day, spans, system_offset};
use crate::settings::{self, create_private_dir, private_file as private};
use rusqlite::{Connection, MAIN_DB, OptionalExtension, Transaction, TransactionBehavior, params};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub(crate) type R<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn run<T>(f: impl FnOnce() -> R<T>) -> io::Result<T> {
    f().map_err(io::Error::other)
}

const VERSION: i32 = 1;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS conversations(id INTEGER PRIMARY KEY, kind INTEGER NOT NULL, key TEXT NOT NULL COLLATE NOCASE,
    owner TEXT NOT NULL, name TEXT NOT NULL, UNIQUE(kind, key, owner));
CREATE TABLE IF NOT EXISTS days(id INTEGER PRIMARY KEY, conversation INTEGER NOT NULL, day INTEGER NOT NULL,
    size INTEGER NOT NULL, data BLOB NOT NULL, UNIQUE(conversation, day));
CREATE TABLE IF NOT EXISTS today(id INTEGER PRIMARY KEY, conversation INTEGER NOT NULL, day INTEGER NOT NULL, record BLOB NOT NULL);
CREATE INDEX IF NOT EXISTS today_conversation ON today(conversation, id);
CREATE TABLE IF NOT EXISTS seen(conversation INTEGER NOT NULL, owner TEXT NOT NULL, day INTEGER NOT NULL,
    first INTEGER NOT NULL, last INTEGER NOT NULL, PRIMARY KEY(conversation, owner, day)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS ads(id INTEGER PRIMARY KEY, poster TEXT NOT NULL, hash INTEGER NOT NULL, text BLOB NOT NULL);
CREATE INDEX IF NOT EXISTS ads_hash ON ads(hash);
CREATE TABLE IF NOT EXISTS sync(owner TEXT NOT NULL, key TEXT NOT NULL, time INTEGER NOT NULL, count INTEGER NOT NULL,
    complete INTEGER NOT NULL, PRIMARY KEY(owner, key)) WITHOUT ROWID;
";

pub fn db_path() -> PathBuf {
    settings::data_dir().join("logs.sqlite3")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Backend {
    Folder(PathBuf),
    #[default]
    Store,
}

impl Backend {
    pub fn open(&self) -> io::Result<Box<dyn Logs>> {
        Ok(match self {
            Backend::Folder(root) => Box::new(crate::logs::LogStore::new(root)),
            Backend::Store => Box::new(LogDb::open(&db_path())?),
        })
    }
}

/// The second part is the store's open error: logs go to the folder this time, next start retries.
pub fn choose(want_store: bool, root: &Path, db: &Path) -> (Backend, Option<io::Error>) {
    if want_store && let Err(e) = LogDb::open(db).and_then(|db| db.close_old()) {
        return (Backend::Folder(root.to_path_buf()), Some(e));
    }
    (if want_store { Backend::Store } else { Backend::Folder(root.to_path_buf()) }, None)
}

fn kind_of(key: &str) -> i64 {
    match key {
        "_" => 2,
        k if k.starts_with('#') => 0,
        _ => 1,
    }
}

/// FNV-1a 64: stable across Rust versions, unlike std's hashers.
fn fnv(basis: u64, parts: [&[u8]; 3]) -> u64 {
    parts.iter().flat_map(|p| p.iter()).fold(basis, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// A second hash over other bytes tells ads apart in memory during a bulk import.
pub(crate) fn ad_hashes(poster: &str, text: &str) -> (u64, u64) {
    (fnv(0xcbf2_9ce4_8422_2325, [poster.as_bytes(), &[0], text.as_bytes()]), fnv(0x9e37_79b9_7f4a_7c15, [text.as_bytes(), &[1], poster.as_bytes()]))
}

pub(crate) fn find_ad(conn: &Connection, poster: &str, text: &str, hash: u64) -> R<Option<i64>> {
    let mut q = conn.prepare_cached("SELECT id, poster, text FROM ads WHERE hash = ?1")?;
    let mut rows = q.query([hash as i64])?;
    while let Some(r) = rows.next()? {
        if r.get::<_, String>(1)? == poster && zstd::stream::decode_all(&r.get::<_, Vec<u8>>(2)?[..])? == text.as_bytes() {
            return Ok(Some(r.get(0)?));
        }
    }
    Ok(None)
}

pub(crate) fn ad_ref(rec: &Record, id: i64) -> R<Vec<u8>> {
    let mut b = Record { time: rec.time, kind: rec.kind, sender: rec.sender.clone(), text: "\0".repeat(8) }.encode()?;
    let s = b[5] as usize;
    b[8 + s..16 + s].copy_from_slice(&id.to_le_bytes());
    Ok(b)
}

/// What a conversation holds around `day` (the day before and after too, a copy can cross
/// midnight), by the encoded record without its time: the times of each.
pub(crate) fn stored_around(conn: &Connection, owner: &str, key: &str, day: u16) -> R<HashMap<Vec<u8>, Vec<u32>>> {
    let _snapshot = conn.unchecked_transaction()?;
    let mut raw = Vec::new();
    for day in day.saturating_sub(1)..=day.saturating_add(1) {
        let block = conn
            .query_row("SELECT d.data, d.size FROM days d JOIN conversations c ON c.id = d.conversation WHERE c.kind = ?4 AND c.key = ?1 AND c.owner = ?3 AND d.day = ?2", params![key, day, owner, kind_of(key)], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)? as usize)))
            .optional()?;
        if let Some((data, size)) = block {
            raw.extend(zstd::bulk::decompress(&data, size)?);
        }
        let mut q = conn.prepare_cached("SELECT t.record FROM today t JOIN conversations c ON c.id = t.conversation WHERE c.kind = ?4 AND c.key = ?1 AND c.owner = ?3 AND t.day = ?2 ORDER BY t.id")?;
        for r in q.query_map(params![key, day, owner, kind_of(key)], |r| r.get::<_, Vec<u8>>(0))? {
            raw.extend(r?);
        }
    }
    let mut by: HashMap<Vec<u8>, Vec<u32>> = HashMap::new();
    for b in spans(&raw) {
        by.entry(b[4..].to_vec()).or_default().push(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    }
    Ok(by)
}

pub(crate) fn take_stored(by: &mut HashMap<Vec<u8>, Vec<u32>>, bytes: &[u8], fits: impl Fn(u32) -> bool) -> bool {
    let Some(times) = by.get_mut(&bytes[4..]) else { return false };
    let Some(at) = times.iter().position(|&t| fits(t)) else { return false };
    times.swap_remove(at);
    true
}

pub(crate) struct Entry {
    rec: Record,
    owner: String,
    absorbed: Vec<String>,
}

pub(crate) type Window = VecDeque<Entry>;

/// Two logs' copies of one line may differ in time by this much.
pub(crate) fn near(a: u32, b: u32) -> bool {
    a.abs_diff(b) <= AROUND
}

/// Is `rec` a copy to drop? Same kind, sender and text from another own character within the
/// window (64 lines, `AROUND`), not already absorbed by a copy from `owner` (repeating yourself is a
/// second line).
/// Strict on purpose: a missing line is worse than a duplicate.
pub(crate) fn is_copy(window: &mut Window, owner: &str, rec: &Record) -> bool {
    while window.front().is_some_and(|f| window.len() > 64 || rec.time.saturating_sub(f.rec.time) > AROUND) {
        window.pop_front();
    }
    let same = |e: &Entry| {
        e.owner != owner
            && !e.absorbed.iter().any(|a| a == owner)
            && near(e.rec.time, rec.time)
            && (e.rec.kind, &e.rec.sender, &e.rec.text) == (rec.kind, &rec.sender, &rec.text)
    };
    if let Some(e) = window.iter_mut().rev().find(|e| same(e)) {
        e.absorbed.push(owner.into());
        return true;
    }
    window.push_back(Entry { rec: rec.clone(), owner: owner.into(), absorbed: Vec::new() });
    false
}

#[derive(Default)]
struct Live {
    convs: HashMap<(String, String), (i64, String)>,
    windows: HashMap<i64, Window>,
    open: HashMap<i64, u16>,
}

pub(crate) const SEEN: &str = "INSERT INTO seen VALUES(?1, ?2, ?3, ?4, ?5)
    ON CONFLICT(conversation, owner, day) DO UPDATE SET first = min(first, excluded.first), last = max(last, excluded.last)";

/// A line a character logged may be stored as another's copy up to 120 s away: reads and 3.0 exports widen presence by it.
pub(crate) const AROUND: u32 = 120;

pub struct LogDb {
    pub(crate) conn: Connection,
    pub(crate) offset: fn(u32) -> i32,
    live: RefCell<Live>,
    ad_texts: RefCell<HashMap<i64, Arc<str>>>,
    damaged: RefCell<BTreeSet<(i64, u16)>>,
}

impl LogDb {
    /// Refuses a store newer than this code knows, before writing anything.
    pub fn open(path: &Path) -> io::Result<LogDb> {
        Self::open_with(path, system_offset)
    }

    pub(crate) fn open_with(path: &Path, offset: fn(u32) -> i32) -> io::Result<LogDb> {
        run(|| {
            create_private_dir(path.parent().unwrap_or(Path::new(".")))?;
            // Owner-only. SQLite gives -wal and -shm the main file's mode.
            match private(OpenOptions::new().write(true).create_new(true)).open(path) {
                Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e.into()),
                _ => {}
            }
            let conn = Connection::open(path)?;
            if conn.is_readonly(MAIN_DB)? {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied).into());
            }
            conn.busy_timeout(Duration::from_secs(30))?;
            let version: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
            if version > VERSION {
                return Err(format!("{} is a log store of version {version}; this FCQ only knows up to {VERSION}", path.display()).into());
            }
            conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
            if version == 0 {
                conn.execute_batch(&format!("BEGIN; {SCHEMA} PRAGMA user_version = {VERSION}; COMMIT"))?;
            }
            Ok(LogDb { conn, offset, live: RefCell::default(), ad_texts: RefCell::default(), damaged: RefCell::default() })
        })
    }

    #[cfg(unix)]
    pub fn moved(&self) -> bool {
        let mut moved = 0;
        self.conn.file_control(Some(MAIN_DB), rusqlite::FileControl::HasMoved(&mut moved)).is_ok() && moved != 0
    }

    fn day(&self, time: u32) -> u16 {
        local_day(time, (self.offset)(time))
    }

    pub fn sync(&self, owner: &str, key: &str) -> io::Result<Option<(u32, u32)>> {
        run(|| Ok(self.conn.query_row("SELECT time, count FROM sync WHERE owner = ?1 AND key = ?2", [owner, key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))
    }

    /// Up to when the file had all the store's lines: an import moves the mark past ours, which it hasn't.
    pub(crate) fn complete(&self, owner: &str, key: &str) -> io::Result<u32> {
        run(|| Ok(self.conn.query_row("SELECT complete FROM sync WHERE owner = ?1 AND key = ?2", [owner, key], |r| r.get(0)).optional()?.unwrap_or(0)))
    }

    pub fn set_sync(&self, owner: &str, key: &str, mark: (u32, u32), complete: bool) -> io::Result<()> {
        run(|| {
            self.conn
                .prepare_cached("INSERT INTO sync VALUES(?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE SET time = ?3, count = ?4, complete = MAX(complete, ?5)")?
                .execute(params![owner, key, mark.0, mark.1, if complete { mark.0 } else { 0 }])?;
            Ok(())
        })
    }

    /// Keys keep 3.0's case. With `spell` the given case becomes the stored one.
    pub(crate) fn conv_id(&self, key: &str, owner: &str, name: &str, spell: bool) -> R<i64> {
        let cached = self.live.borrow().convs.get(&(key.to_lowercase(), owner.to_string())).cloned();
        if let Some((id, spelling)) = cached {
            if spell && spelling != key {
                self.conn.execute("UPDATE conversations SET key = ?1 WHERE id = ?2", params![key, id])?;
                self.live.borrow_mut().convs.insert((key.to_lowercase(), owner.into()), (id, key.into()));
            }
            return Ok(id);
        }
        self.conn.execute("INSERT OR IGNORE INTO conversations(kind, key, owner, name) VALUES(?1, ?2, ?3, ?4)", params![kind_of(key), key, owner, name])?;
        let (id, spelling): (i64, String) = self.conn.query_row("SELECT id, key FROM conversations WHERE kind = ?1 AND key = ?2 AND owner = ?3", params![kind_of(key), key, owner], |r| Ok((r.get(0)?, r.get(1)?)))?;
        self.live.borrow_mut().convs.insert((key.to_lowercase(), owner.into()), (id, spelling));
        if spell {
            return self.conv_id(key, owner, name, true);
        }
        Ok(id)
    }

    fn find(&self, character: &str, key: &str) -> R<Option<(i64, bool)>> {
        let channel = key.starts_with('#');
        let owner = if channel { "" } else { character };
        let id = self.conn.prepare_cached("SELECT id FROM conversations WHERE kind = ?1 AND key = ?2 AND owner = ?3")?.query_row(params![kind_of(key), key, owner], |r| r.get(0)).optional()?;
        Ok(id.map(|id| (id, channel)))
    }

    pub(crate) fn add_block(&self, conv: i64, day: u16, new: &[u8]) -> R<()> {
        let old = self.conn.query_row("SELECT data, size FROM days WHERE conversation = ?1 AND day = ?2", params![conv, day], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)? as usize))).optional()?;
        let old = old.map(|(data, size)| zstd::bulk::decompress(&data, size)).transpose()?.unwrap_or_default();
        self.write_block(conv, day, spans(&old).chain(spans(new)).collect())
    }

    fn write_block(&self, conv: i64, day: u16, mut recs: Vec<&[u8]>) -> R<()> {
        recs.sort_by_key(|r| u32::from_le_bytes([r[0], r[1], r[2], r[3]]));
        let raw = recs.concat();
        self.conn.execute(
            "INSERT INTO days(conversation, day, size, data) VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(conversation, day) DO UPDATE SET size = ?3, data = ?4",
            params![conv, day, raw.len() as i64, zstd::bulk::compress(&raw, 3)?],
        )?;
        Ok(())
    }

    /// The caller holds the transaction.
    fn close(&self, conv: Option<i64>, before: u16) -> R<()> {
        let mut q = self.conn.prepare("SELECT DISTINCT conversation, day FROM today WHERE day < ?1 AND (?2 IS NULL OR conversation = ?2)")?;
        let groups = q.query_map(params![before, conv], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, u16>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
        for (conv, day) in groups {
            let raw = self.raw_day(conv, None, day)?;
            if self.is_damaged(conv, day) {
                continue;
            }
            self.write_block(conv, day, spans(&raw).collect())?;
            self.conn.execute("DELETE FROM today WHERE conversation = ?1 AND day = ?2", params![conv, day])?;
        }
        Ok(())
    }

    pub fn close_old(&self) -> io::Result<()> {
        run(|| {
            let now = crate::settings::now_secs() as u32;
            let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
            self.close(None, self.day(now))?;
            Ok(tx.commit()?)
        })
    }

    fn ad_id(&self, poster: &str, text: &str) -> R<i64> {
        let hash = ad_hashes(poster, text).0;
        if let Some(id) = find_ad(&self.conn, poster, text, hash)? {
            return Ok(id);
        }
        self.conn.execute("INSERT INTO ads(poster, hash, text) VALUES(?1, ?2, ?3)", params![poster, hash as i64, zstd::bulk::compress(text.as_bytes(), 3)?])?;
        Ok(self.conn.last_insert_rowid())
    }

    fn ad_text(&self, id: i64) -> R<Arc<str>> {
        if let Some(t) = self.ad_texts.borrow().get(&id) {
            return Ok(t.clone());
        }
        let blob = self.conn.prepare_cached("SELECT text FROM ads WHERE id = ?1")?.query_row([id], |r| r.get::<_, Vec<u8>>(0)).optional()?;
        let text: Arc<str> = String::from_utf8_lossy(&zstd::stream::decode_all(&blob.ok_or("damaged record in the log store")?[..])?).into();
        let mut texts = self.ad_texts.borrow_mut();
        if texts.len() >= 4096 {
            texts.clear();
        }
        texts.insert(id, text.clone());
        Ok(text)
    }

    fn ad_text_on(&self, conv: i64, day: u16, id: i64) -> Arc<str> {
        self.ad_text(id).unwrap_or_else(|_| {
            self.damaged.borrow_mut().insert((conv, day));
            "".into()
        })
    }

    fn is_damaged(&self, conv: i64, day: u16) -> bool {
        self.damaged.borrow().contains(&(conv, day))
    }

    fn ad_of(b: &[u8]) -> Option<i64> {
        let s = b[5] as usize;
        (b[4] == kind::AD && b.len() == s + 18).then(|| i64::from_le_bytes(b[8 + s..16 + s].try_into().unwrap()))
    }

    fn records(&self, conv: i64, day: u16, raw: &[u8]) -> R<Vec<Record>> {
        let mut out = Vec::new();
        for b in spans(raw) {
            let (mut rec, _) = Record::decode(b).ok_or("damaged record in the log store")?;
            if let Some(id) = Self::ad_of(b) {
                rec.text = self.ad_text_on(conv, day, id).to_string();
            }
            out.push(rec);
        }
        out.sort_by_key(|r| r.time);
        Ok(out)
    }

    /// With `who`, only the records within that character's presence that day, plus `AROUND`.
    fn raw_day(&self, conv: i64, who: Option<&str>, day: u16) -> R<Vec<u8>> {
        let _snapshot = self.conn.is_autocommit().then(|| self.conn.unchecked_transaction()).transpose()?;
        let block = self.conn.prepare_cached("SELECT data, size FROM days WHERE conversation = ?1 AND day = ?2")?.query_row(params![conv, day], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)? as usize))).optional()?;
        let readable = |b: &[u8]| spans(b).map(<[u8]>::len).sum::<usize>();
        let (mut raw, mut whole) = (Vec::new(), true);
        if let Some((data, size)) = block {
            raw = zstd::bulk::decompress(&data, size).unwrap_or_default();
            raw.truncate(readable(&raw));
            whole = raw.len() == size;
        }
        let mut q = self.conn.prepare_cached("SELECT record FROM today WHERE conversation = ?1 AND day = ?2 ORDER BY id")?;
        for r in q.query_map(params![conv, day], |r| r.get::<_, Vec<u8>>(0))? {
            let r = r?;
            if readable(&r) == r.len() { raw.extend(r) } else { whole = false }
        }
        if !whole {
            self.damaged.borrow_mut().insert((conv, day));
        }
        let Some(who) = who.filter(|w| !w.is_empty()) else { return Ok(raw) };
        let span = self.conn.prepare_cached("SELECT first, last FROM seen WHERE conversation = ?1 AND owner = ?2 AND day = ?3")?.query_row(params![conv, who, day], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u32>(1)?))).optional()?;
        let Some((first, last)) = span else { return Ok(Vec::new()) };
        let (from, to) = (first.saturating_sub(AROUND), last.saturating_add(AROUND));
        Ok(spans(&raw).filter(|b| (from..=to).contains(&u32::from_le_bytes([b[0], b[1], b[2], b[3]]))).collect::<Vec<_>>().concat())
    }
}

impl Logs for LogDb {
    fn append(&self, character: &str, key: &str, name: &str, rec: &Record) -> io::Result<()> {
        let done = run(|| {
            let channel = key.starts_with('#');
            let day = self.day(rec.time);
            let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
            let conv = self.conv_id(key, if channel { "" } else { character }, name, true)?;
            if channel {
                self.conn.prepare_cached(SEEN)?.execute(params![conv, character, day, rec.time, rec.time])?;
                if is_copy(self.live.borrow_mut().windows.entry(conv).or_default(), character, rec) {
                    return Ok(tx.commit()?);
                }
            }
            let bytes = if rec.kind == kind::AD { ad_ref(rec, self.ad_id(&rec.sender, &rec.text)?)? } else { rec.encode()? };
            let known = self.live.borrow().open.get(&conv).copied();
            let open = match known {
                Some(d) => Some(d),
                None => self.conn.query_row("SELECT MAX(day) FROM today WHERE conversation = ?1", [conv], |r| r.get::<_, Option<u16>>(0))?,
            };
            if open.is_some_and(|o| day > o) {
                self.close(Some(conv), day)?;
            }
            self.live.borrow_mut().open.insert(conv, open.map_or(day, |o| o.max(day)));
            self.conn.execute("INSERT INTO today(conversation, day, record) VALUES(?1, ?2, ?3)", params![conv, day, bytes])?;
            Ok(tx.commit()?)
        });
        if done.is_err() {
            self.live.take();
        }
        done
    }
    fn backlog(&self, character: &str, key: &str, n: usize) -> io::Result<Vec<Record>> {
        // Not day_sizes because that decompresses days for every other character
        let days: Vec<u16> = run(|| {
            let Some((conv, channel)) = self.find(character, key)? else { return Ok(Vec::new()) };
            let mut q = self.conn.prepare_cached(
                "SELECT day FROM (SELECT day FROM days WHERE conversation = ?1 UNION SELECT day FROM today WHERE conversation = ?1)
                 WHERE ?2 = '' OR day IN (SELECT day FROM seen WHERE conversation = ?1 AND owner = ?2) ORDER BY day DESC",
            )?;
            Ok(q.query_map(params![conv, if channel { character } else { "" }], |r| r.get(0))?.collect::<Result<_, _>>()?)
        })?;
        let mut out: Vec<Record> = Vec::new();
        for day in days {
            if out.len() >= n {
                break;
            }
            let mut recs = self.read_day(character, key, day)?;
            recs.append(&mut out);
            out = recs;
        }
        out.drain(..out.len().saturating_sub(n));
        Ok(out)
    }
    fn characters(&self) -> io::Result<Vec<String>> {
        run(|| {
            let mut q = self.conn.prepare("SELECT owner FROM conversations WHERE owner != '' UNION SELECT owner FROM seen")?;
            Ok(q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
        })
    }
    fn conversations(&self, character: &str) -> io::Result<Vec<(String, String)>> {
        run(|| {
            let mut q = self.conn.prepare(
                "SELECT key, name FROM conversations WHERE owner = ?1
                 UNION SELECT key, name FROM conversations c WHERE owner = '' AND EXISTS (SELECT 1 FROM seen s WHERE s.conversation = c.id AND s.owner = ?1)",
            )?;
            Ok(q.query_map([character], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
        })
    }
    fn day_sizes(&self, character: &str, key: &str) -> io::Result<Vec<(u16, u64)>> {
        run(|| {
            let Some((conv, channel)) = self.find(character, key)? else { return Ok(Vec::new()) };
            let mut sizes: BTreeMap<u16, u64> = BTreeMap::new();
            for sql in ["SELECT day, size FROM days WHERE conversation = ?1", "SELECT day, SUM(length(record)) FROM today WHERE conversation = ?1 GROUP BY day"] {
                let mut q = self.conn.prepare_cached(sql)?;
                for r in q.query_map([conv], |r| Ok((r.get::<_, u16>(0)?, r.get::<_, i64>(1)? as u64)))? {
                    let (day, size) = r?;
                    *sizes.entry(day).or_default() += size;
                }
            }
            if channel && !character.is_empty() {
                let mut q = self.conn.prepare_cached("SELECT day, owner FROM seen WHERE conversation = ?1")?;
                let mut who: HashMap<u16, (bool, bool)> = HashMap::new();
                for r in q.query_map([conv], |r| Ok((r.get::<_, u16>(0)?, r.get::<_, String>(1)? == character)))? {
                    let (day, mine) = r?;
                    let e = who.entry(day).or_default();
                    (e.0, e.1) = (e.0 || mine, e.1 || !mine);
                }
                let mut gone = Vec::new();
                for (&day, size) in sizes.iter_mut() {
                    match who.get(&day) {
                        // Only this character was there: everything stored is theirs.
                        Some((true, false)) => {}
                        Some((true, true)) => {
                            let mine = self.raw_day(conv, Some(character), day)?.len() as u64;
                            if mine > 0 || !self.is_damaged(conv, day) {
                                *size = mine;
                            }
                        }
                        _ => *size = 0,
                    }
                    if *size == 0 {
                        gone.push(day);
                    }
                }
                for d in gone {
                    sizes.remove(&d);
                }
            }
            Ok(sizes.into_iter().collect())
        })
    }
    fn read_day(&self, character: &str, key: &str, day: u16) -> io::Result<Vec<Record>> {
        run(|| {
            let Some((conv, channel)) = self.find(character, key)? else { return Ok(Vec::new()) };
            self.records(conv, day, &self.raw_day(conv, channel.then_some(character), day)?)
        })
    }
    fn name(&self, character: &str, key: &str) -> io::Result<String> {
        run(|| match self.find(character, key)? {
            Some((id, _)) => Ok(self.conn.query_row("SELECT name FROM conversations WHERE id = ?1", [id], |r| r.get(0))?),
            None => Ok(key.to_string()),
        })
    }
    fn day_posts(&self, character: &str, key: &str) -> io::Result<Vec<(u16, u32)>> {
        let days = self.day_sizes(character, key)?;
        run(|| {
            let Some((conv, channel)) = self.find(character, key)? else { return Ok(Vec::new()) };
            days.into_iter().map(|(day, _)| Ok((day, spans(&self.raw_day(conv, channel.then_some(character), day)?).filter(|b| Record::decode(b).is_some_and(|(r, _)| is_long_post(&r))).count() as u32))).collect()
        })
    }
    fn search_day(&self, character: &str, key: &str, day: u16, needle: &crate::logsearch::Needle, limit: usize) -> io::Result<crate::logsearch::Hits> {
        run(|| {
            let Some((conv, channel)) = self.find(character, key)? else { return Ok(Vec::new()) };
            let raw = self.raw_day(conv, channel.then_some(character), day)?;
            let recs: Vec<_> = spans(&raw).collect();
            let mut order: Vec<usize> = (0..recs.len()).collect();
            order.sort_by_key(|&i| u32::from_le_bytes(recs[i][..4].try_into().unwrap()));
            let mut out = Vec::new();
            for (at, &i) in order.iter().enumerate() {
                let b = recs[i];
                let ad = Self::ad_of(b).map(|id| self.ad_text_on(conv, day, id));
                if needle.matches_raw(b, ad.as_deref().map(str::as_bytes)) {
                    let (mut rec, _) = Record::decode(b).ok_or("damaged record in the log store")?;
                    if let Some(text) = ad {
                        rec.text = text.to_string();
                    }
                    out.push((at, rec));
                    if out.len() >= limit {
                        break;
                    }
                }
            }
            Ok(out)
        })
    }
    fn damaged(&self) -> Vec<(String, u16)> {
        let name = |id| self.conn.query_row("SELECT name FROM conversations WHERE id = ?1", [id], |r| r.get(0)).unwrap_or_default();
        self.damaged.borrow().iter().map(|&(conv, day)| (name(conv), day)).collect()
    }
    fn places(&self) -> io::Result<Vec<(String, String, String)>> {
        run(|| {
            let mut q = self.conn.prepare("SELECT owner, key, name FROM conversations")?;
            Ok(q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?)
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const DAY: u32 = 86400;

    pub fn rec(time: u32, kind: u8, sender: &str, text: &str) -> Record {
        Record { time, kind, sender: sender.into(), text: text.into() }
    }

    pub fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fcq-logdb-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    pub fn open(dir: &Path) -> LogDb {
        LogDb::open_with(&dir.join("logs.sqlite3"), |_| 3600).unwrap()
    }

    fn count(db: &LogDb, sql: &str) -> i64 {
        db.conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn round_trip_with_every_read() {
        let dir = tmp("trip");
        let db = open(&dir);
        let (a, b, c) = (rec(10, 0, "Bob", "hi"), rec(20, 1, "Me", " waves"), rec(DAY + 10, 5, "", "Welcome"));
        db.append("Me", "Bob", "Bob", &a).unwrap();
        db.append("Me", "bob", "Bob", &b).unwrap();
        db.append("Me", "_", "Console", &c).unwrap();
        db.append("Me", "#Chan", "A Channel", &rec(DAY + 20, 0, "Eve", "yo")).unwrap();
        db.append("Alt", "bob", "Bob", &rec(30, 0, "Bob", "other")).unwrap();

        assert_eq!(db.read_day("Me", "bob", 0).unwrap(), vec![a.clone(), b.clone()]);
        assert_eq!(db.read_day("Alt", "bob", 0).unwrap().len(), 1, "private conversations belong to a character");
        assert_eq!(db.backlog("Me", "bob", 1).unwrap(), vec![b.clone()]);
        assert_eq!(db.backlog("Me", "bob", 99).unwrap(), vec![a.clone(), b.clone()]);
        let size = (a.encode().unwrap().len() + b.encode().unwrap().len()) as u64;
        assert_eq!(db.day_sizes("Me", "bob").unwrap(), vec![(0, size)]);
        let mut chars = db.characters().unwrap();
        chars.sort();
        assert_eq!(chars, ["Alt", "Me"]);
        let mut convs = db.conversations("Me").unwrap();
        convs.sort();
        assert_eq!(convs, [("#Chan".into(), "A Channel".into()), ("_".into(), "Console".into()), ("bob".into(), "Bob".into())]);
        assert_eq!(db.name("Me", "#chan").unwrap(), "A Channel");
        assert_eq!(db.name("Me", "nobody").unwrap(), "nobody");
        assert!(db.conversations("Alt").unwrap().iter().all(|(k, _)| k != "#chan"));
        assert!(db.read_day("Me", "gone", 0).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_write_leaves_nothing_cached() {
        let dir = tmp("full");
        let db = open(&dir);
        db.append("Me", "#room", "Room", &rec(10, 0, "Zed", "first")).unwrap();
        let pages = count(&db, "PRAGMA page_count");
        let limit = |n: i64| count(&db, &format!("PRAGMA max_page_count = {n}"));
        let long = rec(20, 0, "Bob", &"long line ".repeat(3000));
        limit(pages);
        db.append("Me", "bob", "Bob", &long).unwrap_err();
        db.append("Me", "#room", "Room", &long).unwrap_err();
        limit(1_000_000);

        let (private, other) = (rec(30, 0, "Bob", "for you only"), rec(40, 0, "Alice", "hi"));
        db.append("Me", "bob", "Bob", &private).unwrap();
        db.append("Me", "alice", "Alice", &other).unwrap();
        assert_eq!(db.read_day("Me", "bob", 0).unwrap(), [private]);
        assert_eq!(db.read_day("Me", "alice", 0).unwrap(), [other]);
        db.append("Alt", "#room", "Room", &long).unwrap();
        assert!(db.read_day("Alt", "#room", 0).unwrap().contains(&long), "not taken for a copy of the line that failed");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn days_close_into_blocks_and_merge_into_existing_ones() {
        let dir = tmp("close");
        let db = open(&dir);
        db.append("Me", "bob", "Bob", &rec(10, 0, "Bob", "one")).unwrap();
        db.append("Me", "bob", "Bob", &rec(30, 0, "Bob", "three")).unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM today"), 2);
        db.append("Me", "bob", "Bob", &rec(DAY + 10, 0, "Bob", "next")).unwrap();
        assert_eq!((count(&db, "SELECT COUNT(*) FROM days"), count(&db, "SELECT COUNT(*) FROM today")), (1, 1));
        db.append("Me", "bob", "Bob", &rec(20, 0, "Bob", "two")).unwrap();
        let texts = |db: &LogDb| db.read_day("Me", "bob", 0).unwrap().into_iter().map(|r| r.text).collect::<Vec<_>>();
        assert_eq!(texts(&db), ["one", "two", "three"]);
        let size = db.day_sizes("Me", "bob").unwrap();
        let reopened = open(&dir);
        reopened.close_old().unwrap();
        assert_eq!(count(&reopened, "SELECT COUNT(*) FROM today"), 0);
        assert_eq!(count(&reopened, "SELECT COUNT(*) FROM days"), 2);
        assert_eq!(texts(&reopened), ["one", "two", "three"]);
        assert_eq!(reopened.day_sizes("Me", "bob").unwrap(), size, "the size is the uncompressed bytes either way");
        assert_eq!(reopened.backlog("Me", "bob", 2).unwrap()[0].text, "three");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn channel_copies_are_dropped_but_repeats_and_own_lines_are_not() {
        let dir = tmp("copies");
        let db = open(&dir);
        let line = |t, who: &str, text: &str| rec(t, 0, who, text);
        let say = |c: &str, r: &Record| db.append(c, "#frontpage", "Frontpage", r).unwrap();
        say("Me", &line(100, "Eve", "hello"));
        say("Alt", &line(101, "Eve", "hello"));
        say("Me", &line(110, "Eve", "hello"));
        say("Alt", &line(111, "Eve", "hello"));
        say("Me", &line(120, "Me", "hi all"));
        say("Alt", &line(121, "Me", "hi all"));
        say("Alt", &line(122, "Zed", "hello"));
        say("Me", &line(400, "Eve", "hello"));
        say("Me", &line(401, "Eve", "hello"));
        let day = db.read_day("Me", "#frontpage", 0).unwrap();
        let got: Vec<_> = day.iter().map(|r| (r.time, r.sender.as_str())).collect();
        assert_eq!(got, [(100, "Eve"), (110, "Eve"), (120, "Me"), (122, "Zed"), (400, "Eve"), (401, "Eve")]);
        assert_eq!(db.day_sizes("Alt", "#frontpage").unwrap().len(), 1);
        db.append("Me", "bob", "Bob", &line(5, "Bob", "psst")).unwrap();
        db.append("Alt", "bob", "Bob", &line(5, "Bob", "psst")).unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM today WHERE conversation != (SELECT id FROM conversations WHERE key = '#frontpage')"), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_channel_reads_only_what_fell_within_the_characters_presence() {
        let dir = tmp("scoped");
        let db = open(&dir);
        let say = |c: &str, t, text: &str| db.append(c, "#room", "Room", &rec(t, 0, "Eve", text)).unwrap();
        say("Me", 100, "m100");
        say("Me", 200, "m200");
        say("Me", 300, "x300");
        say("Alt", 250, "a250");
        say("Alt", 300, "x300");
        say("Alt", 400, "a400");
        say("Alt", 900, "a900");
        let texts = |c: &str| db.read_day(c, "#room", 0).unwrap().into_iter().map(|r| r.text).collect::<Vec<_>>();
        assert_eq!(texts("Me"), ["m100", "m200", "a250", "x300", "a400"], "Me was there 100-300, so up to 420");
        assert_eq!(texts("Alt"), ["m200", "a250", "x300", "a400", "a900"], "Alt 250-900, from 130");
        let search = |c: &str, n: &str| db.search_day(c, "#room", 0, &crate::logsearch::Needle::new(n), usize::MAX).unwrap().into_iter().map(|(i, r)| (i, r.text)).collect::<Vec<_>>();
        assert_eq!(search("Me", "a"), [(2, "a250".to_string()), (4, "a400".to_string())]);
        assert_eq!(search("Alt", "m"), [(0, "m200".to_string())]);
        let size = |c: &str| db.day_sizes(c, "#room").unwrap()[0].1;
        let enc = |n: u32, t: &str| rec(n, 0, "Eve", t).encode().unwrap().len() as u64;
        assert_eq!(size("Me"), enc(0, "m100") * 5);
        assert_eq!(size("Alt"), enc(0, "m100") * 5);
        assert_eq!(db.day_posts("Me", "#room").unwrap(), [(0, 0)]);
        db.append("Zed", "#room", "Room", &rec(5000, 0, "Eve", "z")).unwrap();
        assert_eq!(texts("Zed"), ["z"]);
        assert!(!texts("Me").contains(&"z".to_string()));
        db.append("Alt", "#room", "Room", &rec(10 * 86_400, 0, "Eve", "later")).unwrap();
        assert_eq!(db.backlog("Me", "#room", 10).unwrap().into_iter().map(|r| r.text).collect::<Vec<_>>(), texts("Me"));
        assert_eq!(db.backlog("Alt", "#room", 1).unwrap()[0].text, "later");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ads_are_stored_once_and_every_post_is_kept() {
        let dir = tmp("ads");
        let db = open(&dir);
        let ad = |t, who: &str, text: &str| rec(t, kind::AD, who, text);
        for t in [10, 20, 30] {
            db.append("Me", "#sexdrive", "Sex Driven LFRP", &ad(t, "Eve", "Looking for a [b]partner[/b]")).unwrap();
        }
        db.append("Me", "#sexdrive", "Sex Driven LFRP", &ad(40, "Zed", "Looking for a [b]partner[/b]")).unwrap();
        db.append("Me", "#sexdrive", "Sex Driven LFRP", &ad(50, "Eve", "Another ad")).unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM ads"), 3);
        let posts = db.read_day("Me", "#sexdrive", 0).unwrap();
        assert_eq!(posts.iter().map(|r| (r.time, r.sender.as_str(), r.text.as_str())).collect::<Vec<_>>(), [
            (10, "Eve", "Looking for a [b]partner[/b]"),
            (20, "Eve", "Looking for a [b]partner[/b]"),
            (30, "Eve", "Looking for a [b]partner[/b]"),
            (40, "Zed", "Looking for a [b]partner[/b]"),
            (50, "Eve", "Another ad"),
        ]);
        let hash = ad_hashes("Eve", "Another ad").0;
        db.conn.execute("UPDATE ads SET hash = ?1 WHERE poster = 'Zed'", [hash as i64]).unwrap();
        db.append("Me", "#sexdrive", "x", &ad(60, "Eve", "Another ad")).unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM ads"), 3);
        assert_eq!(fnv(0xcbf2_9ce4_8422_2325, [b"a", b"", b""]), 0xaf63_dc4c_8601_ec8c, "FNV-1a 64 of \"a\"");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_newer_store_is_refused_untouched() {
        let dir = tmp("version");
        let path = dir.join("logs.sqlite3");
        drop(open(&dir));
        Connection::open(&path).unwrap().execute_batch("PRAGMA user_version = 2").unwrap();
        let before = std::fs::read(&path).unwrap();
        let e = LogDb::open(&path).err().unwrap();
        assert!(e.to_string().contains("version 2"), "{e}");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::write(&path, b"this is not a database, and long enough to be read as a header").unwrap();
        assert!(LogDb::open(&path).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_day_leaves_the_rest_readable_and_is_named() {
        let dir = tmp("damaged-day");
        let db = open(&dir);
        let say = |day: u32, i: u32| db.append("Me", "bob", "Bob", &rec(day * DAY + i, 0, "Bob", &format!("hi {day}.{i}"))).unwrap();
        (0..3).for_each(|day| (1..4).for_each(|i| say(day, i)));
        db.conn.execute_batch("UPDATE days SET data = zeroblob(length(data)) WHERE day = 1; UPDATE today SET record = substr(record, 2) WHERE id = (SELECT MIN(id) + 1 FROM today)").unwrap();
        assert_eq!(db.day_posts("Me", "bob").unwrap().len(), 3);
        assert_eq!(db.damaged(), [("Bob".into(), 1), ("Bob".into(), 2)]);
        let mut found = Vec::new();
        crate::logsearch::search(&db, "Me", "bob", "hi", usize::MAX, |_, hits| {
            found.extend(hits.into_iter().map(|(_, r)| r.text));
            true
        })
        .unwrap();
        assert_eq!(found, ["hi 2.1", "hi 2.3", "hi 0.1", "hi 0.2", "hi 0.3"]);
        say(3, 1);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM today WHERE day = 2"), 3, "a damaged line isn't dropped as its day ends");
        assert_eq!(db.backlog("Me", "bob", 100).unwrap().len(), 6);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn the_store_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tmp("perms");
        let db = open(&dir);
        db.append("Me", "bob", "Bob", &rec(1, 0, "Bob", "hi")).unwrap();
        for f in ["logs.sqlite3", "logs.sqlite3-wal"] {
            let mode = std::fs::metadata(dir.join(f)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode & 0o077, 0, "{f} is {mode:o}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_second_connection_keeps_the_firsts_lock() {
        use std::os::unix::fs::MetadataExt;
        let dir = tmp("locks");
        let _writer = open(&dir);
        drop(open(&dir));
        let file = format!(":{} ", std::fs::metadata(dir.join("logs.sqlite3")).unwrap().ino());
        assert!(std::fs::read_to_string("/proc/locks").unwrap().contains(&file), "no lock left on the store");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn both_backends_answer_the_same_through_the_trait() {
        let (dir, root) = (tmp("trait"), tmp("trait-root"));
        let stores: Vec<Box<dyn Logs>> = vec![Box::new(open(&dir)), Box::new(crate::logs::LogStore::new(&root))];
        let (a, b, c) = (rec(DAY / 2, 0, "Bob", "hi"), rec((DAY / 2) + 5, 1, "Me", "waves"), rec(2 * DAY + DAY / 2, 0, "Bob", "later"));
        for logs in &stores {
            for r in [&a, &b, &c] {
                logs.append("Me", "bob", "Bob", r).unwrap();
            }
            logs.append("Me", "#frontpage", "Frontpage", &a).unwrap();
            assert_eq!(logs.backlog("Me", "bob", 2).unwrap(), [b.clone(), c.clone()]);
            assert_eq!(logs.characters().unwrap(), ["Me"]);
            let mut convs = logs.conversations("Me").unwrap();
            convs.sort();
            assert_eq!(convs, [("#frontpage".to_string(), "Frontpage".to_string()), ("bob".to_string(), "Bob".to_string())]);
            let days = logs.day_sizes("Me", "bob").unwrap();
            assert_eq!(days.len(), 2);
            assert_eq!(logs.read_day("Me", "bob", days[0].0).unwrap(), [a.clone(), b.clone()]);
            assert_eq!(logs.read_day("Me", "bob", days[1].0).unwrap(), std::slice::from_ref(&c));
            assert_eq!((logs.name("Me", "bob").unwrap(), logs.name("Me", "nobody").unwrap()), ("Bob".to_string(), "nobody".to_string()));
        }
        let _ = (std::fs::remove_dir_all(dir), std::fs::remove_dir_all(root));
    }
}
