//! The trash: a hidden folder in each music folder. What goes there is moved like every
//! other file, so it can be undone; only emptying the trash deletes something.

use crate::db::{blob, Db, Library, Result};
use crate::journal::{Status, Values};
use crate::walk::{Entry, Stamp};
use crate::{cover_size, is_audio, read_track, t, walk::is_cover};
use rusqlite::{params, OptionalExtension};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// Hidden, so that neither a scan nor other programs look into it.
pub const FOLDER: &str = ".groovelint-trash";

/// What is needed to bring a file back as if it had never been away.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS trash (
    change INTEGER PRIMARY KEY,
    uid INTEGER NOT NULL,
    added INTEGER NOT NULL,
    at INTEGER NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0
);";

pub fn is_in(path: &Path) -> bool {
    path.starts_with(FOLDER)
}

/// Where a file goes. `name`: a folder of its own for each preview, so that nothing is in
/// the way of files with the same name.
pub fn place(name: &str, path: &Path) -> PathBuf {
    Path::new(FOLDER).join(name).join(path)
}

/// Whether the file that should stay really is there.
pub(crate) fn stays(path: &Path) -> std::result::Result<(), String> {
    let there = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0);
    there.then_some(()).ok_or_else(|| {
        t!(
            "the file that should stay is not there any more: {}",
            path.display()
        )
    })
}

/// Something in the trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub change: i64,
    pub run: i64,
    pub library: PathBuf,
    /// Where it came from.
    pub path: PathBuf,
    /// Where it is now, below the music folder.
    pub place: PathBuf,
    /// The file that stayed.
    pub instead: Option<String>,
    pub at: i64,
    pub size: u64,
}

impl Db {
    pub(crate) fn remember_trashed(&self, change: i64, library: i64, path: &Path) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO trash (change, uid, added, at)
             SELECT ?1, coalesce(max(uid), 0), coalesce(max(added), 0), unixepoch()
             FROM file WHERE library_id = ?2 AND path = ?3",
            params![change, library, blob(path)],
        )?;
        Ok(())
    }

    pub(crate) fn is_deleted(&self, change: i64) -> Result<bool> {
        let sql = "SELECT deleted != 0 FROM trash WHERE change = ?1";
        let found = self.conn.query_row(sql, [change], |r| r.get(0));
        Ok(found.optional()?.unwrap_or(false))
    }

    pub(crate) fn forget_file(&self, library: i64, path: &Path) -> Result<()> {
        for table in ["file", "cover", "cue"] {
            let sql = format!("DELETE FROM {table} WHERE library_id = ?1 AND path = ?2");
            self.conn.execute(&sql, params![library, blob(path)])?;
        }
        Ok(())
    }

    /// The file is known again as before, and not as a new one.
    pub(crate) fn back_from_trash(
        &mut self,
        library: &Library,
        change: i64,
        path: &Path,
    ) -> Result<()> {
        let sql = "SELECT added, uid FROM trash WHERE change = ?1";
        let known = self
            .conn
            .query_row(sql, [change], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        self.conn
            .execute("DELETE FROM trash WHERE change = ?1", [change])?;
        let full = library.path.join(path);
        let Ok(stamp) = Stamp::of(&full) else {
            return Ok(());
        };
        if is_audio(path) {
            let entry = Entry {
                path: path.to_path_buf(),
                stamp,
            };
            let (added, uid): (i64, i64) = known.unwrap_or_default();
            self.save(library.id, &[(&entry, read_track(&full))], |e| {
                let added = if added == 0 { e.time() } else { added };
                (added, Some(uid).filter(|u| *u != 0))
            })?;
        } else if is_cover(path) {
            self.save_cover(library.id, path, Some(stamp), cover_size(&full))?;
        }
        Ok(())
    }

    /// Everything that is in the trash, the newest first.
    pub fn trash(&self) -> Result<Vec<Item>> {
        let mut out = Vec::new();
        let mut q = self.conn.prepare(
            "SELECT c.run_id, t.at, c.id FROM trash t JOIN change c ON c.id = t.change
             WHERE t.deleted = 0 AND c.status = 'done' ORDER BY t.at DESC, c.id",
        )?;
        let rows = q.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        let rows: Vec<(i64, i64, i64)> = rows.collect::<rusqlite::Result<_>>()?;
        let mut last = (0, Vec::new());
        for (run, at, id) in rows {
            if last.0 != run {
                last = (run, self.changes_with(run, &[Status::Done])?);
            }
            let Ok(i) = last.1.binary_search_by_key(&id, |c| c.id) else {
                continue;
            };
            let c = &last.1[i];
            let Values::Place { place, instead } = &c.plan.after else {
                continue;
            };
            let place = PathBuf::from(place);
            // somebody has emptied it by hand
            let Ok(m) = c.plan.library.join(&place).symlink_metadata() else {
                continue;
            };
            out.push(Item {
                change: id,
                run,
                library: c.plan.library.clone(),
                path: c.plan.path.clone(),
                place,
                instead: instead.clone(),
                at,
                size: m.len(),
            });
        }
        Ok(out)
    }

    /// Runs whose data is still needed to bring something back.
    pub fn trash_runs(&self) -> Result<HashSet<i64>> {
        Ok(self.trash()?.into_iter().map(|i| i.run).collect())
    }

    /// Deletes these for good. Returns how many, and what went wrong.
    pub fn empty_trash(&self, items: &[Item], now: i64) -> Result<(usize, Vec<String>)> {
        let (mut done, mut problems) = (0, Vec::new());
        for i in items {
            let inside = i
                .place
                .components()
                .all(|c| matches!(c, Component::Normal(_)));
            if !inside || !is_in(&i.place) {
                continue;
            }
            let full = i.library.join(&i.place);
            if let Err(e) = std::fs::remove_file(&full) {
                problems.push(format!("{}: {e}", full.display()));
                continue;
            }
            self.conn.execute(
                "UPDATE trash SET deleted = ?2 WHERE change = ?1",
                [i.change, now],
            )?;
            done += 1;
            // empty folders go as well, up to the trash itself
            let mut dir = i.place.parent();
            while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
                if std::fs::remove_dir(i.library.join(d)).is_err() {
                    break;
                }
                dir = d.parent();
            }
        }
        Ok((done, problems))
    }
}
