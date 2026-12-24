use crate::db::{Db, Error, Library, Result};
use crate::walk::{walk, Entry, WalkError};
use crate::{cover_size, read_track};
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};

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
    let mut unreadable = 0;
    let mut done = 0;
    for batch in changed.chunks(BATCH) {
        let tracks: Vec<_> = batch
            .par_iter()
            .map(|e| (*e, read_track(&root.join(&e.path))))
            .collect();
        unreadable += tracks.iter().filter(|(_, t)| t.is_err()).count();
        db.save(library.id, &tracks)?;
        done += batch.len();
        progress(done, changed.len());
    }

    let unlisted = |p: &Path| {
        found
            .errors
            .iter()
            .any(|e| e.path.as_ref().is_none_or(|dir| p.starts_with(dir)))
    };
    let present: std::collections::HashSet<&PathBuf> =
        found.audio.iter().map(|e| &e.path).collect();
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
