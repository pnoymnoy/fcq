//! Logs in F-Chat 3.0's format, written by a real client (testdata/fchat-logs/README.md): every
//! conversion path must read them without damage and give back the same bytes.

use fcq_core::logmove::{self, Progress};
use fcq_core::logs::{LogStore, Logs, Record};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const META: [&str; 2] = ["README.md", "SHA256SUMS"];

/// The index counts local days, and the fixture was written in UTC: pin it, or the files would
/// differ on a machine whose zone puts noon UTC on another date.
fn fixture() -> PathBuf {
    static ZONE: std::sync::Once = std::sync::Once::new();
    // SAFETY: every test calls this before it reads the clock; std's own env reads take its lock.
    ZONE.call_once(|| unsafe { std::env::set_var("TZ", "UTC") });
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/fchat-logs")
}

/// Relative path (with `/`) -> bytes, for everything under `dir` except the fixture's own notes.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                walk(&path, base, out);
                continue;
            }
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if !META.contains(&rel.as_str()) {
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// A scratch folder, gone at the end of the test; the fixture itself is only ever read.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("fcq-fchat-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }

    fn with_fixture(name: &str) -> Scratch {
        let s = Scratch::new(name);
        for (rel, bytes) in files(&fixture()) {
            let to = s.join("logs-copy").join(rel);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(to, bytes).unwrap();
        }
        s
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn the_fixture_is_the_one_that_was_checked_in() {
    let listed: BTreeMap<String, String> = fs::read_to_string(fixture().join("SHA256SUMS"))
        .unwrap()
        .lines()
        .map(|l| {
            let (sum, name) = l.split_once("  ").unwrap();
            (name.to_string(), sum.to_string())
        })
        .collect();
    let found: BTreeMap<String, String> = files(&fixture()).into_iter().map(|(k, v)| (k, hex(&Sha256::digest(&v)))).collect();
    assert!(!found.is_empty());
    assert_eq!(found, listed, "a fixture file was added, removed or changed");
}

#[test]
fn every_file_reads_without_damage() {
    let s = Scratch::with_fixture("read");
    let root = s.join("logs-copy");
    let store = LogStore::new(&root);
    let (mut conversations, mut records, mut days) = (0, 0, 0);
    for character in store.characters().unwrap() {
        for (key, name) in store.conversations(&character).unwrap() {
            let file = fs::read(root.join(&character).join("logs").join(&key)).unwrap();
            let index = store.index(&character, &key).unwrap().expect("an index");
            assert_eq!(index.name, name);
            let mut again = Vec::new();
            for (day, size) in store.day_sizes(&character, &key).unwrap() {
                let recs = store.read_day(&character, &key, day).unwrap();
                assert!(!recs.is_empty(), "{character}/{key}: empty day {day}");
                assert_eq!(recs.iter().map(|r| r.encode().unwrap().len() as u64).sum::<u64>(), size, "{character}/{key}: day {day}");
                records += recs.len();
                days += 1;
                again.extend(recs);
            }
            assert_eq!(index.days.len(), store.day_sizes(&character, &key).unwrap().len());
            let rebuilt: Vec<u8> = again.iter().flat_map(|r: &Record| r.encode().unwrap()).collect();
            assert!(rebuilt == file, "{character}/{key}: records don't encode back to the file's bytes");
            conversations += 1;
        }
        assert_eq!(store.fix(&character).unwrap(), None, "{character}: nothing to repair");
    }
    assert!(conversations >= 5 && days >= 6 && records >= 100, "{conversations} conversations, {days} days, {records} records");
    assert_eq!(files(&root), files(&fixture()), "reading and checking left the files alone");
}

fn import_all(root: &Path, db: &Path) {
    let r = logmove::import(root, db, &Progress::default()).unwrap();
    assert_eq!((r.failed, r.skipped), (0, 0), "{:?}", r.errors);
    assert!(r.folder_size > 0);
}

fn export_all(db: &Path, root: &Path) -> logmove::Report {
    let r = logmove::export(db, root, &Progress::default(), true).unwrap();
    assert_eq!(r.failed, 0, "{:?}", r.errors);
    r
}

#[test]
fn folder_to_store_to_empty_folder_is_byte_identical() {
    let s = Scratch::with_fixture("trip");
    let db = s.join("logs.sqlite3");
    import_all(&s.join("logs-copy"), &db);
    let out = s.join("out");
    let r = export_all(&db, &out);
    assert!(r.records > 0);
    let (want, got) = (files(&fixture()), files(&out));
    assert_eq!(got.keys().collect::<Vec<_>>(), want.keys().collect::<Vec<_>>());
    for (name, bytes) in &want {
        assert!(&got[name] == bytes, "{name} differs after the round trip");
    }
}

#[test]
fn exporting_into_the_folder_the_logs_came_from_changes_nothing() {
    let s = Scratch::with_fixture("back");
    let (root, db) = (s.join("logs-copy"), s.join("logs.sqlite3"));
    import_all(&root, &db);
    assert_eq!(export_all(&db, &root).records, 0, "everything is already there");
    assert_eq!(files(&root), files(&fixture()));
}

#[test]
fn a_second_import_and_a_second_export_add_nothing() {
    let s = Scratch::with_fixture("twice");
    let (root, db, out) = (s.join("logs-copy"), s.join("logs.sqlite3"), s.join("out"));
    import_all(&root, &db);
    export_all(&db, &out);
    let first = files(&out);
    import_all(&root, &db);
    import_all(&out, &db);
    assert_eq!(export_all(&db, &out).records, 0);
    assert_eq!(files(&out), first);
    assert_eq!(first, files(&fixture()));
}

#[test]
fn the_backup_zip_holds_the_files_as_they_are() {
    let s = Scratch::with_fixture("zip");
    let zip_path = s.join("backup.zip");
    logmove::backup_folder(&s.join("logs-copy"), &zip_path, &Progress::default()).unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(&zip_path).unwrap()).unwrap();
    let mut got = BTreeMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let mut b = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut b).unwrap();
        got.insert(f.name().unwrap().to_string(), b);
    }
    got.retain(|k, _| !META.contains(&k.as_str()));
    assert!(got == files(&fixture()));
}
