//! What the database knows about files that Tdarr has.

use crate::db::{blob, path, Db, Result};
use crate::tdarr::Before;
use rusqlite::{params, OptionalExtension, Row};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Tdarr has it.
    Waiting = 0,
    /// The new file is good; what it has lost is being written.
    Restoring = 1,
    /// Nothing has come of it, the original is in its place.
    Failed = 2,
    /// The new file is not as it should be. Somebody has to choose.
    Doubtful = 3,
}

#[derive(Debug, Clone)]
pub struct Conversion {
    pub id: i64,
    pub library: i64,
    pub uid: i64,
    pub path: PathBuf,
    /// Seconds since 1970.
    pub created: i64,
    /// Since when the original is known.
    pub added: i64,
    pub before: Before,
    pub state: State,
    pub run: i64,
    pub note: String,
}

fn conversion(r: &Row<'_>) -> rusqlite::Result<Conversion> {
    let before: String = r.get(6)?;
    Ok(Conversion {
        id: r.get(0)?,
        library: r.get(1)?,
        uid: r.get(2)?,
        path: path(r, 3)?,
        created: r.get(4)?,
        added: r.get(5)?,
        before: serde_json::from_str(&before).unwrap_or_default(),
        state: match r.get(7)? {
            0 => State::Waiting,
            1 => State::Restoring,
            2 => State::Failed,
            _ => State::Doubtful,
        },
        run: r.get(8)?,
        note: r.get(9)?,
    })
}

impl Db {
    pub fn conversions(&self) -> Result<Vec<Conversion>> {
        let mut q = self.conn.prepare(
            "SELECT id, library_id, uid, path, created, added, before, state, run, note
             FROM conversion ORDER BY id",
        )?;
        let rows = q.query_map([], conversion)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Returns its number. The same picture is only stored once.
    pub fn add_conversion(&mut self, c: &Conversion, picture: Option<&[u8]>) -> Result<i64> {
        let tx = self.conn.transaction()?;
        let sum = picture.map(|p| Sha256::digest(p).to_vec());
        if let (Some(sum), Some(data)) = (&sum, picture) {
            let sql = "INSERT OR IGNORE INTO conversion_picture (sum, data) VALUES (?1, ?2)";
            tx.execute(sql, params![sum, data])?;
        }
        let before = serde_json::to_string(&c.before).unwrap_or_default();
        tx.execute(
            "INSERT INTO conversion (library_id, uid, path, created, added, before, picture)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                c.library,
                c.uid,
                blob(&c.path),
                c.created,
                c.added,
                before,
                sum
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(id)
    }

    pub fn picture_of_conversion(&self, id: i64) -> Result<Option<Vec<u8>>> {
        let sql = "SELECT p.data FROM conversion c JOIN conversion_picture p ON p.sum = c.picture
                   WHERE c.id = ?1";
        Ok(self.conn.query_row(sql, [id], |r| r.get(0)).optional()?)
    }

    pub fn set_conversion(&self, id: i64, state: State, run: i64, note: &str) -> Result<()> {
        let sql = "UPDATE conversion SET state = ?2, run = ?3, note = ?4 WHERE id = ?1";
        self.conn
            .execute(sql, params![id, state as i64, run, note])?;
        Ok(())
    }

    pub fn end_conversion(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM conversion WHERE id = ?1", [id])?;
        self.conn.execute(
            "DELETE FROM conversion_picture
             WHERE sum NOT IN (SELECT picture FROM conversion WHERE picture IS NOT NULL)",
            [],
        )?;
        Ok(())
    }

    /// The new file is as old as the one it has replaced.
    pub fn set_added(&self, library: i64, file: &Path, added: i64) -> Result<()> {
        let sql = "UPDATE file SET added = ?3 WHERE library_id = ?1 AND path = ?2";
        self.conn
            .execute(sql, params![library, blob(file), added])?;
        Ok(())
    }

    /// Where the file with this number is now.
    pub fn place_of(&self, uid: i64) -> Result<Option<(i64, PathBuf)>> {
        let sql = "SELECT library_id, path FROM file WHERE uid = ?1";
        let found = self
            .conn
            .query_row(sql, [uid], |r| Ok((r.get(0)?, path(r, 1)?)));
        Ok(found.optional()?)
    }

    pub fn damaged(&self, library: i64) -> Result<HashSet<PathBuf>> {
        let sql = "SELECT path FROM damaged WHERE library_id = ?1";
        let mut q = self.conn.prepare(sql)?;
        let rows = q.query_map([library], |r| path(r, 0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Returns whether anything is different now.
    pub fn set_damaged(&mut self, all: &HashSet<(i64, PathBuf)>) -> Result<bool> {
        let tx = self.conn.transaction()?;
        let old: HashSet<(i64, PathBuf)> = {
            let mut q = tx.prepare("SELECT library_id, path FROM damaged")?;
            let rows = q.query_map([], |r| Ok((r.get(0)?, path(r, 1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        if old == *all {
            return Ok(false);
        }
        tx.execute("DELETE FROM damaged", [])?;
        for (library, file) in all {
            let sql = "INSERT INTO damaged (library_id, path) VALUES (?1, ?2)";
            tx.execute(sql, params![library, blob(file)])?;
        }
        tx.commit()?;
        Ok(true)
    }
}
