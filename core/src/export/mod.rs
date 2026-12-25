//! Log exports: `fchat` writes 3.0's formats, `fcq` our format.

pub mod fchat;
pub mod fcq;

use crate::logs::day_label;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Day(String, u16),
    Conversation(String),
    Character,
}

/// Empty outside a session, so everyone counts as unknown (as in 3.0).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Directory {
    pub characters: HashMap<String, Person>,
    pub channels: HashMap<String, Room>,
    /// 3.0 does this while connected with animated eicons off.
    pub png_eicons: bool,
    pub chat_ops: Vec<String>,
    pub ranks: HashMap<String, HashMap<String, String>>,
    pub highlights: HashMap<String, Highlight>,
    pub default_highlight: Highlight,
    pub disabled_tags: Vec<String>,
    pub fancy: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Highlight {
    pub words: String,
    pub watched: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Person {
    pub name: String,
    pub gender: String,
    pub chat_op: bool,
    pub crown: bool,
    pub bookmark: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Room {
    pub name: String,
    pub members: u32,
    pub joined: bool,
}

impl Directory {
    pub fn gender(&self, name: &str) -> String {
        self.characters.get(&name.to_lowercase()).map(|p| p.gender.to_lowercase()).filter(|g| !g.is_empty()).unwrap_or_else(|| "none".into())
    }
}

pub struct Names<'a> {
    dir: &'a Directory,
    genders: HashMap<String, String>,
    ranks: Option<&'a HashMap<String, String>>,
}

impl<'a> Names<'a> {
    pub fn new(dir: &'a Directory, lookup: &dyn Fn(&str) -> Option<String>, character: &str, key: &str) -> Names<'a> {
        let channel = key.starts_with('#');
        let genders = [Some(character), (!channel).then_some(key)]
            .into_iter()
            .flatten()
            .filter(|n| !dir.characters.contains_key(&n.to_lowercase()))
            .filter_map(|n| Some((n.to_lowercase(), lookup(n)?)))
            .collect();
        Names { dir, genders, ranks: if channel { dir.ranks.get(key) } else { None } }
    }

    pub fn gender(&self, name: &str) -> &str {
        let lower = name.to_lowercase();
        self.dir.characters.get(&lower).map(|p| p.gender.as_str()).or_else(|| self.genders.get(&lower).map(String::as_str)).unwrap_or("")
    }

    pub fn rank(&self, name: &str) -> &str {
        let lower = name.to_lowercase();
        if self.dir.chat_ops.contains(&lower) {
            return "gem";
        }
        self.ranks.and_then(|r| r.get(&lower)).map_or("", String::as_str)
    }
}

pub(crate) fn date(day: u16) -> String {
    day_label(day)[..10].to_string()
}

const MAX_NAME: usize = 100;

/// A name safe as a file or ZIP entry on any system: a room title is user-set, so `..` or `CON`
/// must not get through.
pub(crate) fn sanitize(name: &str) -> String {
    let mut s: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    s.truncate(s.floor_char_boundary(MAX_NAME));
    let mut s = s.trim_matches(['.', ' ']).to_string();
    if s.is_empty() || crate::logs::is_device(&s) {
        s.insert(0, '_');
    }
    s
}

pub(crate) fn unique(taken: &mut HashSet<String>, name: &str) -> String {
    let mut n = 1;
    let mut candidate = name.to_string();
    while !taken.insert(candidate.to_lowercase()) {
        n += 1;
        candidate = format!("{name} ({n})");
    }
    candidate
}

/// Writes to a private temp file beside `path` and renames it over, so a failed or cancelled
/// export leaves the earlier one alone and a planted symlink isn't followed.
pub(crate) fn commit(path: &Path, cancelled: &dyn Fn() -> bool, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let (tmp, mut file) = loop {
        let tmp = dir.join(format!(".fcq-{:016x}.part", fastrand::u64(..)));
        match crate::settings::private_file(std::fs::OpenOptions::new().write(true).create_new(true)).open(&tmp) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            r => break (tmp, r?),
        }
    };
    let done = write(&mut file).and_then(|_| file.flush()).and_then(|_| {
        drop(file);
        if cancelled() { Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled")) } else { std::fs::rename(&tmp, path) }
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// `Me and Bob`, or the channel's name (`Me - ` prefixed in a whole-character ZIP, where it could
/// collide with another character's folder).
pub(crate) fn title(character: &str, key: &str, name: &str, in_character_zip: bool) -> String {
    match key.starts_with('#') {
        true if in_character_zip => format!("{character} - {name}"),
        true => name.to_string(),
        false => format!("{character} and {name}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn names_are_safe_and_unique() {
        for bad in ["", ".", "..", " . ", "a/b", "CON", "con.txt", "Com1", "lpt9.x", "nul ", "a\u{7}b", "...x..."] {
            let s = sanitize(bad);
            assert!(!s.is_empty() && !s.starts_with(['.', ' ']) && !s.ends_with(['.', ' ']) && !s.contains(['/', '\\', ':', '\u{7}']), "{bad:?} -> {s:?}");
            assert!(!["CON", "PRN", "AUX", "NUL", "COM1", "LPT9"].contains(&s.split('.').next().unwrap().trim_end().to_uppercase().as_str()), "{s:?}");
        }
        assert_eq!(sanitize("COM10"), "COM10");
        let long = sanitize(&"é".repeat(300));
        assert!(long.len() <= MAX_NAME && long.chars().all(|c| c == 'é'));
        let mut taken = HashSet::new();
        let names: Vec<_> = ["Twin", "twin", "TWIN", "Twin (2)"].iter().map(|n| unique(&mut taken, n)).collect();
        assert_eq!(names, ["Twin", "twin (2)", "TWIN (3)", "Twin (2) (2)"]);
    }

    fn tempdir(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn commit_is_private_and_cancel_keeps_the_old_file() {
        let root = tempdir("fcq-commit");
        let path = root.join("a.txt");
        std::fs::write(&path, "old").unwrap();
        let err = commit(&path, &|| true, |f| f.write_all(b"new")).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1, "temp removed");
        commit(&path, &|| false, |f| f.write_all(b"new")).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&path).unwrap().permissions()) & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_symlink_isnt_written_through() {
        let root = tempdir("fcq-symlink");
        let victim = root.join("victim");
        std::fs::write(&victim, "mine").unwrap();
        std::os::unix::fs::symlink(&victim, root.join("a.txt")).unwrap();
        commit(&root.join("a.txt"), &|| false, |f| f.write_all(b"data")).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "mine");
        assert!(!root.join("a.txt").is_symlink());
        let _ = std::fs::remove_dir_all(&root);
    }
}
