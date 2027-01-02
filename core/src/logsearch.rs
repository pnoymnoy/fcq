//! Log search over one conversation's days or every conversation, several at a time. A line matches
//! like 3.0's filter: text, or the sender of anything but an event, contains the search text, any
//! case.

use crate::logs::{Logs, Record, kind};
use std::collections::BTreeSet;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// Matched on a line's bytes. A clone gets its own scratch space (one per thread, shared they'd
/// wait on each other).
#[derive(Clone)]
pub struct Needle(regex::bytes::Regex);

impl Needle {
    pub fn new(text: &str) -> Needle {
        Needle(regex::bytes::RegexBuilder::new(&regex::escape(text)).case_insensitive(true).build().expect("escaped text"))
    }

    pub fn found_in(&self, text: &[u8]) -> bool {
        self.0.is_match(text)
    }

    pub fn matches(&self, rec: &Record) -> bool {
        self.found_in(rec.text.as_bytes()) || (rec.kind != kind::EVENT && self.found_in(rec.sender.as_bytes()))
    }

    pub fn matches_raw(&self, b: &[u8], text: Option<&[u8]>) -> bool {
        let s = b[5] as usize;
        self.found_in(text.unwrap_or(&b[8 + s..b.len() - 2])) || (b[4] != kind::EVENT && self.found_in(&b[6..6 + s]))
    }
}

pub type Hits = Vec<(usize, Record)>;

/// `found` gets every day, even with no hits, so a long search can still be stopped. Returns
/// whether to go on. Stops after `limit` hits in all.
pub fn search(logs: &dyn Logs, character: &str, key: &str, needle: &str, limit: usize, found: impl FnMut(u16, Hits) -> bool) -> io::Result<()> {
    search_with(logs, character, key, &Needle::new(needle), &AtomicUsize::new(limit), found)
}

/// `budget` is what's left to find, shared by the searches running together.
fn search_with(logs: &dyn Logs, character: &str, key: &str, needle: &Needle, budget: &AtomicUsize, mut found: impl FnMut(u16, Hits) -> bool) -> io::Result<()> {
    let mut days = logs.day_sizes(character, key)?;
    days.sort_unstable_by_key(|d| std::cmp::Reverse(d.0));
    for (day, _) in days {
        let left = budget.load(Relaxed);
        if left == 0 {
            break;
        }
        let hits = logs.search_day(character, key, day, needle, left)?;
        let _ = budget.try_update(Relaxed, Relaxed, |b| Some(b.saturating_sub(hits.len())));
        if !found(day, hits) {
            break;
        }
    }
    Ok(())
}

pub type Place = (String, String, String);

/// `open` gives each thread its own logs (a store's connection is one thread's). The other
/// conversations are searched even if one can't be read, and the first error comes back at the end.
pub fn search_all(open: &(dyn Fn() -> io::Result<Box<dyn Logs>> + Sync), places: &[Place], needle: &str, limit: usize, cancel: &AtomicBool, mut found: impl FnMut(&Place, u16, Hits) -> bool) -> io::Result<Vec<(String, u16)>> {
    let (needle, budget, failed, damaged) = (Needle::new(needle), AtomicUsize::new(limit), Mutex::new(None), Mutex::new(BTreeSet::new()));
    let fail = |e| {
        failed.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(e);
    };
    // At most 4: each thread's allocator arena keeps what it freed (32 threads held gigabytes after
    // a search).
    crate::pool(
        places,
        4,
        || (open().map_err(fail).ok(), needle.clone()),
        |state, place, tx, stop| {
            let (Some(logs), needle) = state else { return };
            if cancel.load(Relaxed) {
                return;
            }
            if let Err(e) = search_with(&**logs, &place.0, &place.1, needle, &budget, |day, hits| (hits.is_empty() || tx.send((place, day, hits)).is_ok()) && !stop.load(Relaxed) && !cancel.load(Relaxed)) {
                fail(e);
            }
            damaged.lock().unwrap_or_else(|e| e.into_inner()).extend(logs.damaged());
        },
        |(place, day, hits)| found(place, day, hits),
    );
    let damaged = damaged.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().collect();
    failed.into_inner().unwrap_or_else(|e| e.into_inner()).map_or(Ok(damaged), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logdb::tests::{open, rec, tmp};

    const DAY: u32 = 86400;

    fn fill(logs: &dyn Logs) {
        let lines = [
            ("Me", "#chan", rec(10, 0, "Eve", "The Lighthouse scene")),
            ("Alt", "#chan", rec(10, 0, "Eve", "The Lighthouse scene")),
            ("Me", "bob", rec(20, 0, "Bob", "meet at the lighthouse?")),
            ("Me", "bob", rec(DAY + 20, 1, "Me", " nods")),
            ("Me", "bob", rec(2 * DAY + 20, 0, "Bob", "LIGHTHOUSE again")),
            ("Alt", "bob", rec(30, 0, "Bob", "lighthouse, other character")),
            ("Me", "_", rec(40, 5, "Lighthouse", "an event")),
        ];
        for (owner, key, r) in lines {
            logs.append(owner, key, key, &r).unwrap();
        }
    }

    fn days(logs: &dyn Logs, character: &str, key: &str, needle: &str) -> Vec<(u16, Vec<String>)> {
        let mut out = Vec::new();
        search(logs, character, key, needle, usize::MAX, |day, hits| {
            if !hits.is_empty() {
                out.push((day, hits.into_iter().map(|(_, r)| r.text).collect()));
            }
            true
        })
        .unwrap();
        out
    }

    fn everywhere(open: &(dyn Fn() -> io::Result<Box<dyn Logs>> + Sync), needle: &str) -> Vec<String> {
        let mut out = Vec::new();
        let places = open().unwrap().places().unwrap();
        search_all(open, &places, needle, usize::MAX, &AtomicBool::new(false), |(owner, key, _), _, hits| {
            out.extend(hits.into_iter().map(|_| format!("{owner}/{key}")));
            true
        })
        .unwrap();
        out.sort();
        out
    }

    #[test]
    fn one_conversation_newest_day_first_any_case() {
        let dir = tmp("search-one");
        let (store, folder) = (open(&dir), crate::logs::tests::store(&dir.join("folder")));
        for logs in [&store as &dyn Logs, &folder] {
            fill(logs);
            assert_eq!(days(logs, "Me", "bob", "lighthouse"), [(2, vec!["LIGHTHOUSE again".to_string()]), (0, vec!["meet at the lighthouse?".to_string()])]);
            assert_eq!(days(logs, "Me", "bob", "BOB").len(), 2, "senders match too");
            assert!(days(logs, "Me", "_", "lighthouse").is_empty(), "an event's sender doesn't");
            let mut seen = 0;
            search(logs, "Me", "bob", "", usize::MAX, |_, _| {
                seen += 1;
                false
            })
            .unwrap();
            assert_eq!(seen, 1, "stops when asked");
        }
    }

    /// Not a check: times searches over made-up ~2 GB of logs, built on first run in FCQ_TIMING_DIR
    /// (default target/search-timing):
    /// `cargo test -p fcq-core --release logsearch::tests::timing -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn timing() {
        use std::time::Instant;
        let dir = std::env::var_os("FCQ_TIMING_DIR").map_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/search-timing"), Into::into);
        let (root, db) = (dir.join("folder"), dir.join("logs.sqlite3"));
        if !db.exists() {
            let t = Instant::now();
            make_folder(&root);
            println!("folder made in {:.0?}", t.elapsed());
            let t = Instant::now();
            crate::logmove::import(&root, &db, &Default::default()).unwrap();
            println!("store imported in {:.0?}", t.elapsed());
        }
        let size = |p: &std::path::Path| crate::logmove::tree(p).unwrap().1;
        println!("folder {} MB, store {} MB", size(&root) >> 20, std::fs::metadata(&db).unwrap().len() >> 20);
        let folder = crate::logs::LogStore::new(&root);
        let store = crate::logdb::LogDb::open(&db).unwrap();
        let open_folder = || Ok(Box::new(crate::logs::LogStore::new(&root)) as Box<dyn Logs>);
        let open_store = || Ok(Box::new(crate::logdb::LogDb::open(&db)?) as Box<dyn Logs>);
        let opens: [&(dyn Fn() -> io::Result<Box<dyn Logs>> + Sync); 2] = [&open_folder, &open_store];
        for ((name, logs), open) in [("folder", &folder as &dyn Logs), ("store", &store)].into_iter().zip(opens) {
            for (what, character, key) in [("busiest channel", "Aria", "#chan0"), ("a PM", "Aria", "partner7")] {
                let (t, mut n) = (Instant::now(), 0);
                search(logs, character, key, "lighthouse", usize::MAX, |_, h| {
                    n += h.len();
                    true
                })
                .unwrap();
                println!("{name}: {what}: {n} hits in {:.0?}", t.elapsed());
            }
            let (t, mut n) = (Instant::now(), 0);
            search_all(open, &logs.places().unwrap(), "lighthouse", usize::MAX, &AtomicBool::new(false), |_, _, h| {
                n += h.len();
                true
            })
            .unwrap();
            println!("{name}: all logs: {n} hits in {:.0?}", t.elapsed());
            for (what, character, key) in [("busiest channel", "Aria", "#chan0"), ("a PM", "Aria", "partner7")] {
                let t = Instant::now();
                let posts: u32 = logs.day_posts(character, key).unwrap().iter().map(|d| d.1).sum();
                println!("{name}: long posts of {what}: {posts} in {:.0?}", t.elapsed());
            }
        }
    }

    struct Gen {
        seed: u64,
        words: Vec<String>,
    }

    impl Gen {
        fn n(&mut self, n: u64) -> u64 {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            self.seed % n.max(1)
        }

        fn text(&mut self, len: u64) -> String {
            let mut s = String::with_capacity(len as usize + 12);
            while (s.len() as u64) < len {
                let (rare, i) = (self.n(4000) == 0, self.n(2000) as usize);
                s.push_str(if rare { "lighthouse" } else { &self.words[i] });
                s.push(' ');
            }
            s
        }
    }

    fn make_folder(root: &std::path::Path) {
        let syllables = ["ka", "ri", "mo", "sen", "tha", "lu", "vor", "en", "dri", "pa", "ul", "kes", "no", "ae", "shi", "rum"];
        let words = (0..2000).map(|i| (0..2 + i % 3).map(|j| syllables[(i * 7 + j * 5 + i / 16) % 16]).collect()).collect();
        let mut g = Gen { seed: 0x9e37_79b9_7f4a_7c15, words };
        let folder = crate::logs::LogStore::new(root);
        let owners = ["Aria", "Brin", "Cass", "Dov"];
        let ads: Vec<String> = (0..300).map(|_| {
            let len = 300 + g.n(1200);
            g.text(len)
        }).collect();
        const START: u32 = 1_700_000_000;
        for c in 0..8 {
            let mut recs = Vec::new();
            for day in 0..900u32 {
                for _ in 0..140 + g.n(40) {
                    let time = START + day * 86400 + g.n(86400) as u32;
                    let ad = g.n(10) < 3;
                    let (sender, text) = if ad {
                        let a = g.n(300) as usize;
                        (format!("Advertiser{a}"), ads[a].clone())
                    } else {
                        let len = 20 + g.n(180);
                        (format!("User{}", g.n(500)), g.text(len))
                    };
                    recs.push(Record { time, kind: if ad { kind::AD } else { kind::MESSAGE }, sender, text });
                }
            }
            recs.sort_by_key(|r| r.time);
            for owner in &owners[..2 + c % 3] {
                folder.append_many(owner, &format!("#chan{c}"), &format!("Channel {c}"), &recs).unwrap();
            }
        }
        for owner in owners {
            let mut convs: Vec<Vec<Record>> = vec![Vec::new(); 60];
            for day in 0..900u32 {
                let (plays, chats) = (g.n(4), g.n(6));
                for s in 0..plays + chats {
                    let long = s < plays;
                    let p = g.n(60) as usize;
                    let mut time = START + day * 86400 + g.n(60000) as u32;
                    let posts = if long { 20 + g.n(40) } else { 5 + g.n(25) };
                    for i in 0..posts {
                        time += 60 + g.n(600) as u32;
                        let sender = if i % 2 == 0 { owner.to_string() } else { format!("Partner{p}") };
                        let len = if long { 300 + g.n(2200) } else { 10 + g.n(140) };
                        let text = g.text(len);
                        convs[p].push(Record { time, kind: kind::MESSAGE, sender, text });
                    }
                }
            }
            for (p, mut recs) in convs.into_iter().enumerate() {
                recs.sort_by_key(|r| r.time);
                folder.append_many(owner, &format!("partner{p}"), &format!("Partner{p}"), &recs).unwrap();
            }
        }
    }

    #[test]
    fn matches_point_into_the_day_ads_included() {
        let dir = tmp("search-at");
        let (store, folder) = (open(&dir), crate::logs::tests::store(&dir.join("folder")));
        for logs in [&store as &dyn Logs, &folder] {
            for r in [rec(10, kind::AD, "Eve", "Lighthouse tours, apply within"), rec(20, 0, "Eve", "hi"), rec(30, 0, "Bob", "the lighthouse")] {
                logs.append("Me", "#chan", "#chan", &r).unwrap();
            }
            let day = logs.read_day("Me", "#chan", 0).unwrap();
            let hits = logs.search_day("Me", "#chan", 0, &Needle::new("LIGHTHOUSE"), usize::MAX).unwrap();
            assert_eq!(hits.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 2], "the ad (kept apart in the store) too");
            assert!(hits.iter().all(|(i, r)| day[*i] == *r), "each where read_day has it");
        }
    }

    #[test]
    fn the_limit_stops_a_day_early() {
        let dir = tmp("search-limit");
        let (store, folder) = (open(&dir), crate::logs::tests::store(&dir.join("folder")));
        for logs in [&store as &dyn Logs, &folder] {
            for t in (10..15).chain(DAY + 10..DAY + 15) {
                logs.append("Me", "bob", "Bob", &rec(t, 0, "Bob", "lighthouse")).unwrap();
            }
            assert_eq!(logs.search_day("Me", "bob", 0, &Needle::new("lighthouse"), 2).unwrap().len(), 2);
            let mut got = Vec::new();
            search(logs, "Me", "bob", "lighthouse", 7, |_, h| {
                got.push(h.len());
                true
            })
            .unwrap();
            assert_eq!(got, [5, 2], "the second day gets what's left");
        }
    }

    #[test]
    fn a_failed_open_is_an_error() {
        let places = vec![("Me".to_string(), "bob".to_string(), "Bob".to_string())];
        let r = search_all(&|| Err(io::Error::other("no store")), &places, "x", usize::MAX, &AtomicBool::new(false), |_, _, _| true);
        assert_eq!(r.unwrap_err().to_string(), "no store");
    }

    #[test]
    fn long_posts_by_day() {
        let dir = tmp("posts");
        let (store, folder) = (open(&dir), crate::logs::tests::store(&dir.join("folder")));
        let long = "é".repeat(300);
        for logs in [&store as &dyn Logs, &folder] {
            for r in [rec(10, 0, "Bob", &long), rec(20, 1, "Me", &long), rec(30, 0, "Bob", &long[..598]), rec(40, 2, "Bob", &long), rec(50, 5, "", &long), rec(DAY + 10, 0, "Bob", "hi")] {
                logs.append("Me", "bob", "Bob", &r).unwrap();
            }
            assert_eq!(logs.day_posts("Me", "bob").unwrap(), [(0, 2), (1, 0)], "a message and an action of 300 characters; not 299, an ad or an event");
        }
    }

    #[test]
    fn everywhere_channels_once_in_the_store() {
        let dir = tmp("search-all");
        let (store, folder) = (open(&dir), crate::logs::tests::store(&dir.join("folder")));
        fill(&store);
        fill(&folder);
        drop(store);
        assert_eq!(everywhere(&|| Ok(Box::new(open(&dir))), "lighthouse"), ["/#chan", "Alt/bob", "Me/bob", "Me/bob"]);
        let root = dir.join("folder");
        assert_eq!(everywhere(&|| Ok(Box::new(crate::logs::tests::store(&root))), "lighthouse"), ["Alt/#chan", "Alt/bob", "Me/#chan", "Me/bob", "Me/bob"], "the folder keeps a copy each");
        let open = || -> io::Result<Box<dyn Logs>> { Ok(Box::new(crate::logs::tests::store(&root))) };
        let places = open().unwrap().places().unwrap();
        search_all(&open, &places, "lighthouse", usize::MAX, &AtomicBool::new(true), |_, _, _| panic!("a cancelled search found something")).unwrap();
    }
}
