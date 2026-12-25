use crate::db::{Db, Error, Library, Result};
use crate::walk::{walk, Entry, WalkError};
use crate::{cover_size, read_track};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Files per transaction. An aborted first scan keeps all finished batches.
const BATCH: usize = 1024;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub files: usize,
    /// New or changed files that were read in this scan.
    pub read: usize,
    pub unchanged: usize,
    pub removed: usize,
    /// Files read in this scan whose tags are damaged.
    pub unreadable: usize,
    /// Folders or files that could not be listed.
    pub errors: Vec<String>,
    #[serde(skip)]
    pub playlists: Vec<PathBuf>,
}

/// Brings the database up to date with the disk. `progress` gets (done, total).
///
/// Vanished files are dropped, with two exceptions that point to a disk problem
/// instead: nothing at all is found where files used to be (missing mount), or
/// the folder could not be listed.
pub fn scan(
    db: &mut Db,
    library: &Library,
    allow_empty: bool,
    progress: impl Fn(usize, usize),
) -> Result<Summary> {
    let root = &library.path;
    let found = walk(root);
    if let Some(e) = found.errors.iter().find(|e| is_root(e)) {
        return Err(Error::Message(format!(
            "cannot read {}: {}",
            root.display(),
            e.message
        )));
    }
    let known = db.stamps(library.id)?;
    if found.audio.is_empty() && !known.is_empty() && !allow_empty {
        return Err(Error::Message(format!(
            "{} holds no audio files, but {} are known. Is the drive mounted? \
             Nothing was changed; use --allow-empty if this is correct",
            root.display(),
            known.len()
        )));
    }

    let changed: Vec<&Entry> = found
        .audio
        .iter()
        .filter(|e| known.get(&e.path) != Some(&e.stamp))
        .collect();
    let present: HashSet<&PathBuf> = found.audio.iter().map(|e| &e.path).collect();
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |d| d.as_secs() as i64);
    // what looks like a new file can be an old one with another name
    let mut moved: HashMap<(i64, i64), i64> = HashMap::new();
    if changed.iter().any(|e| !known.contains_key(&e.path)) {
        let gone = |p: &PathBuf| !present.contains(p);
        if known.keys().any(gone) {
            let times = db.added(library.id)?;
            for (p, s) in known.iter().filter(|(p, _)| gone(p)) {
                let time = times.get(p).copied().unwrap_or(now);
                moved.insert((s.size, s.mtime_ns), time);
            }
        }
    }
    let added = |e: &Entry| match moved.get(&(e.stamp.size, e.stamp.mtime_ns)) {
        Some(time) => *time,
        // not everything is new at the first scan
        None if known.is_empty() => e.time().min(now),
        None => now,
    };
    let mut unreadable = 0;
    let mut done = 0;
    for batch in changed.chunks(BATCH) {
        let tracks: Vec<_> = batch
            .par_iter()
            .map(|e| (*e, read_track(&root.join(&e.path))))
            .collect();
        unreadable += tracks.iter().filter(|(_, t)| t.is_err()).count();
        db.save(library.id, &tracks, added)?;
        done += batch.len();
        progress(done, changed.len());
    }

    let unlisted = |p: &Path| {
        found
            .errors
            .iter()
            .any(|e| e.path.as_ref().is_none_or(|dir| p.starts_with(dir)))
    };
    let removed: Vec<PathBuf> = known
        .into_keys()
        .filter(|p| !present.contains(p) && !unlisted(p))
        .collect();
    db.remove_files(library.id, &removed)?;
    let pixels = |p: &Path| cover_size(&root.join(p));
    db.sync_covers(library.id, &found.covers, pixels, unlisted)?;

    Ok(Summary {
        files: found.audio.len(),
        read: changed.len(),
        unchanged: found.audio.len() - changed.len(),
        removed: removed.len(),
        unreadable,
        playlists: found.playlists,
        errors: found.errors.into_iter().map(|e| e.message).collect(),
    })
}

fn is_root(e: &WalkError) -> bool {
    e.path.as_ref().is_some_and(|p| p.as_os_str().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    const MP3: &[u8] = include_bytes!("../../testlib/fixtures/silence.mp3");
    const DAY: u64 = 86_400;

    fn file(path: &Path, days: u64, more: &str) {
        let data = [MP3, more.as_bytes()].concat();
        fs::write(path, data).unwrap();
        let time = SystemTime::now() - Duration::from_secs(days * DAY);
        let f = fs::File::options().write(true).open(path).unwrap();
        f.set_modified(time).unwrap();
    }

    #[test]
    fn since_when_a_file_is_known() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        let mut db = Db::in_memory().unwrap();
        let library = db.add_library(dir.path()).unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let days = |db: &mut Db| -> Vec<(String, u64)> {
            scan(db, &library, false, |_, _| ()).unwrap();
            let files = db.files(library.id).unwrap().into_iter();
            let age = |f: &crate::db::File| (now.as_secs() + 60).saturating_sub(f.added as u64);
            files
                .map(|f| (f.path.display().to_string(), age(&f) / DAY))
                .collect()
        };
        let list = |all: &[(&str, u64)]| -> Vec<(String, u64)> {
            all.iter().map(|(p, d)| ((*p).to_owned(), *d)).collect()
        };
        file(&at("a.mp3"), 100, "");
        file(&at("b.mp3"), 50, "b");
        assert_eq!(days(&mut db), list(&[("a.mp3", 100), ("b.mp3", 50)]));
        // an old file that has just come, new tags, and another name
        file(&at("c.mp3"), 300, "ccc");
        file(&at("a.mp3"), 0, "aaaa");
        fs::rename(at("b.mp3"), at("d.mp3")).unwrap();
        let wanted = [("a.mp3", 100), ("c.mp3", 0), ("d.mp3", 50)];
        assert_eq!(days(&mut db), list(&wanted));
    }

    #[test]
    fn an_older_database_gets_the_times_of_the_files() {
        let dir = tempfile::tempdir().unwrap();
        file(&dir.path().join("a.mp3"), 100, "");
        let path = dir.path().join("x.db");
        let mut db = Db::open(&path).unwrap();
        let library = db.add_library(dir.path()).unwrap();
        scan(&mut db, &library, false, |_, _| ()).unwrap();
        let old = db.files(library.id).unwrap();
        db.conn
            .execute_batch("ALTER TABLE file DROP COLUMN added; PRAGMA user_version = 9;")
            .unwrap();
        drop(db);
        let mut db = Db::open(&path).unwrap();
        assert_eq!(db.files(library.id).unwrap(), old);
        let again = scan(&mut db, &library, false, |_, _| ()).unwrap();
        assert_eq!((again.read, again.unchanged), (0, 1));
    }
}
