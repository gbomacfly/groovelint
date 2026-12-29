use crate::cue::{self, Sheet};
use crate::db::{Db, Error, Library, Result};
use crate::walk::{walk, Entry, WalkError};
use crate::{cover_size, read_track, Track};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    #[serde(skip)]
    pub cues: Vec<PathBuf>,
    /// Files that are not read, by their endings.
    #[serde(skip)]
    pub others: BTreeMap<String, usize>,
    /// Files that were not there before; empty at the first scan.
    #[serde(skip)]
    pub new: Vec<PathBuf>,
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

    // a newer version may be able to read what an older one could not
    let unreadable = db.unreadable(library.id)?;
    let better =
        |e: &Entry| unreadable.contains(&e.path) && read_track(&root.join(&e.path)).is_ok();
    let changed: Vec<&Entry> = found
        .audio
        .par_iter()
        .filter(|e| known.get(&e.path) != Some(&e.stamp) || better(e))
        .collect();
    let present: HashSet<&PathBuf> = found.audio.iter().map(|e| &e.path).collect();
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |d| d.as_secs() as i64);
    // what looks like a new file can be an old one with another name
    let mut moved: HashMap<(i64, i64), Vec<PathBuf>> = HashMap::new();
    let mut origins = HashMap::new();
    if changed.iter().any(|e| !known.contains_key(&e.path)) {
        for (p, s) in known.iter().filter(|(p, _)| !present.contains(p)) {
            let same = moved.entry((s.size, s.mtime_ns)).or_default();
            same.push(p.clone());
        }
        if !moved.is_empty() {
            origins = db.origins(library.id)?;
        }
    }
    // each old file counts only once: files can have the same size and time
    let mut origin = |db: &Db, e: &Entry, track: Option<&Track>| -> Result<_> {
        // not everything is new at the first scan
        let new = match known.is_empty() {
            true => (e.time().min(now), None),
            false => (now, None),
        };
        let key = (e.stamp.size, e.stamp.mtime_ns);
        let Some(old) = moved.get_mut(&key).filter(|_| !known.contains_key(&e.path)) else {
            return Ok(new);
        };
        let mut at = (old.len() == 1).then_some(0);
        if at.is_none() {
            for (i, p) in old.iter().enumerate() {
                let file = db.file(library.id, p)?;
                if file.is_some_and(|f| f.track.ok().as_ref() == track) {
                    at = Some(i);
                    break;
                }
            }
        }
        let found = at.map(|i| old.swap_remove(i));
        let found = found.and_then(|p| origins.get(&p));
        Ok(found.map_or(new, |(added, uid)| (*added, Some(*uid))))
    };
    let mut new = Vec::new();
    let mut unreadable = 0;
    let mut done = 0;
    for batch in changed.chunks(BATCH) {
        let tracks: Vec<_> = batch
            .par_iter()
            .map(|e| (*e, read_track(&root.join(&e.path))))
            .collect();
        unreadable += tracks.iter().filter(|(_, t)| t.is_err()).count();
        let mut from = HashMap::new();
        for (e, t) in &tracks {
            let old = origin(db, e, t.as_ref().ok())?;
            if !known.is_empty() && !known.contains_key(&e.path) && old.1.is_none() {
                new.push(e.path.clone());
            }
            from.insert(&e.path, old);
        }
        db.save(library.id, &tracks, |e| from[&e.path])?;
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
    // a sheet that cannot be read says nothing
    let sheet = |p: &Path| cue::read(root, p).map_or_else(|_| Sheet::default(), |s| s.0);
    let embedded_sheet = |p: &Path| cue::read_embedded(root, p);
    db.sync_cues(
        library.id,
        &found.cues,
        &found.audio,
        sheet,
        embedded_sheet,
        unlisted,
    )?;

    Ok(Summary {
        files: found.audio.len(),
        read: changed.len(),
        unchanged: found.audio.len() - changed.len(),
        removed: removed.len(),
        unreadable,
        playlists: found.playlists,
        cues: found.cues.into_iter().map(|e| e.path).collect(),
        others: found.others,
        new,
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
        let uids = |db: &Db| -> Vec<i64> {
            let files = db.files(library.id).unwrap();
            files.iter().map(|f| f.uid).collect()
        };
        let old = uids(&db);
        let wanted = [("a.mp3", 100), ("c.mp3", 0), ("d.mp3", 50)];
        assert_eq!(days(&mut db), list(&wanted));
        let new = uids(&db);
        assert_eq!((new[0], new[2]), (old[0], old[1]));
        assert!(!old.contains(&new[1]));
    }

    #[test]
    fn renamed_files_with_the_same_size_and_time() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        let time = SystemTime::now() - Duration::from_secs(DAY);
        for i in 0..8 {
            let title = [(crate::edit::Field::Title, vec![format!("Title {i}")])];
            fs::write(at(&format!("{i}.mp3")), MP3).unwrap();
            crate::edit::write(&at(&format!("{i}.mp3")), 1, &title.into()).unwrap();
            let f = fs::File::options()
                .write(true)
                .open(at(&format!("{i}.mp3")));
            f.unwrap().set_modified(time).unwrap();
        }
        let mut db = Db::in_memory().unwrap();
        let library = db.add_library(dir.path()).unwrap();
        let mut uids = || -> HashMap<Option<String>, i64> {
            scan(&mut db, &library, false, |_, _| ()).unwrap();
            let files = db.files(library.id).unwrap().into_iter();
            files.map(|f| (f.track.unwrap().title, f.uid)).collect()
        };
        let before = uids();
        assert_eq!(before.len(), 8);
        for i in 0..8 {
            let new = format!("x{}.mp3", (i * 3) % 8);
            fs::rename(at(&format!("{i}.mp3")), at(&new)).unwrap();
        }
        assert_eq!(uids(), before);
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
            .execute_batch(
                "ALTER TABLE file DROP COLUMN added; ALTER TABLE file DROP COLUMN uid;
                 PRAGMA user_version = 9;",
            )
            .unwrap();
        drop(db);
        let mut db = Db::open(&path).unwrap();
        let mut new = db.files(library.id).unwrap();
        assert_ne!(new[0].uid, 0);
        new[0].uid = old[0].uid;
        assert_eq!(new, old);
        let again = scan(&mut db, &library, false, |_, _| ()).unwrap();
        assert_eq!((again.read, again.unchanged), (0, 1));
    }
    #[test]
    fn embedded_cuesheet_is_attached_and_not_duplicated_by_a_file_sheet() {
        const FLAC: &[u8] = include_bytes!("../../testlib/fixtures/silence.flac");
        const CUE: &str = "FILE \"original.wav\" WAVE\nTRACK 01 AUDIO\nTITLE \"One\"\nINDEX 01 00:00:00\nTRACK 02 AUDIO\nTITLE \"Two\"\nINDEX 01 03:00:00\n";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Album.flac");
        fs::write(&path, FLAC).unwrap();

        let field = crate::edit::Field::other("CUESHEET").unwrap();
        let mut fields = std::collections::BTreeMap::new();
        fields.insert(field, vec![CUE.to_owned()]);
        crate::edit::write(&path, 1, &fields).unwrap();

        let mut db = Db::in_memory().unwrap();
        let library = db.add_library(dir.path()).unwrap();
        scan(&mut db, &library, false, |_, _| ()).unwrap();
        let first = db.files(library.id).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].sheet.as_ref().map(|s| s.tracks), Some(2));
        assert_eq!(
            first[0].sheet.as_ref().and_then(|s| s.names.as_deref()),
            Some("Album.flac")
        );

        fs::write(dir.path().join("Album.cue"), CUE).unwrap();
        let summary = scan(&mut db, &library, false, |_, _| ()).unwrap();
        let second = db.files(library.id).unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].sheet.as_ref().map(|s| s.tracks), Some(2));
        assert_eq!(summary.cues, vec![PathBuf::from("Album.cue")]);
    }
}
