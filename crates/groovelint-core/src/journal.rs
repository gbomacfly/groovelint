//! Planned and applied changes. Unlike the rest of the database, this cannot be
//! restored by a scan, so migrations must never drop these tables.

use crate::db::{Db, Result};
use rusqlite::{params, OptionalExtension, Row};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS run (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created INTEGER NOT NULL,
    title TEXT NOT NULL,
    started INTEGER NOT NULL DEFAULT 0,
    remember TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS change (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id INTEGER NOT NULL REFERENCES run(id) ON DELETE CASCADE,
    library BLOB NOT NULL,
    path BLOB NOT NULL,
    before TEXT NOT NULL,
    after TEXT NOT NULL,
    status TEXT NOT NULL,
    message TEXT
);
CREATE INDEX IF NOT EXISTS change_run ON change (run_id, status);
";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    Planned,
    /// Left out by the user.
    Skipped,
    /// The file is being replaced; found after a crash only.
    Writing,
    Done,
    Undoing,
    Undone,
    Failed,
}

impl Status {
    pub const ALL: [Self; 7] = [
        Self::Planned,
        Self::Skipped,
        Self::Writing,
        Self::Done,
        Self::Undoing,
        Self::Undone,
        Self::Failed,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Skipped => "skipped",
            Self::Writing => "writing",
            Self::Done => "done",
            Self::Undoing => "undoing",
            Self::Undone => "undone",
            Self::Failed => "failed",
        }
    }

    fn parse(name: &str) -> Self {
        let found = Self::ALL.into_iter().find(|s| s.name() == name);
        found.unwrap_or(Self::Failed)
    }
}

/// New genres for one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub library: PathBuf,
    pub path: PathBuf,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub id: i64,
    pub run: i64,
    pub plan: Plan,
    pub status: Status,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub id: i64,
    /// Seconds since 1970.
    pub created: i64,
    pub title: String,
    pub started: bool,
    /// Merged genres and, as the last entry, their target, to be remembered once
    /// the change is applied.
    pub remember: Vec<String>,
    pub counts: Vec<(Status, usize)>,
}

impl Run {
    pub fn count(&self, status: Status) -> usize {
        let found = self.counts.iter().find(|(s, _)| *s == status);
        found.map_or(0, |(_, n)| *n)
    }

    pub fn total(&self) -> usize {
        self.counts.iter().map(|(_, n)| n).sum()
    }
}

// Genres are stored with the unit separator, which no tag contains.
const SEPARATOR: char = '\u{1f}';

fn join(values: &[String]) -> String {
    values.join(&SEPARATOR.to_string())
}

fn split(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split(SEPARATOR).map(str::to_owned).collect()
}

fn change(r: &Row<'_>) -> rusqlite::Result<Change> {
    let path = |bytes: Vec<u8>| PathBuf::from(OsStr::from_bytes(&bytes));
    let (before, after): (String, String) = (r.get(4)?, r.get(5)?);
    Ok(Change {
        id: r.get(0)?,
        run: r.get(1)?,
        plan: Plan {
            library: path(r.get(2)?),
            path: path(r.get(3)?),
            before: split(&before),
            after: split(&after),
        },
        status: Status::parse(&r.get::<_, String>(6)?),
        message: r.get(7)?,
    })
}

const COLUMNS: &str = "id, run_id, library, path, before, after, status, message";

fn blob(p: &Path) -> &[u8] {
    p.as_os_str().as_bytes()
}

impl Db {
    pub fn add_run(
        &mut self,
        title: &str,
        created: i64,
        remember: &[String],
        plans: &[Plan],
    ) -> Result<i64> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO run (created, title, remember) VALUES (?1, ?2, ?3)",
            params![created, title, join(remember)],
        )?;
        let run = tx.last_insert_rowid();
        for p in plans {
            tx.prepare_cached(
                "INSERT INTO change (run_id, library, path, before, after, status)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'planned')",
            )?
            .execute(params![
                run,
                blob(&p.library),
                blob(&p.path),
                join(&p.before),
                join(&p.after)
            ])?;
        }
        tx.commit()?;
        Ok(run)
    }

    /// Newest first.
    pub fn runs(&self) -> Result<Vec<Run>> {
        let mut q = self
            .conn
            .prepare("SELECT id FROM run ORDER BY id DESC LIMIT 200")?;
        let ids: Vec<i64> = q
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut out = Vec::new();
        for id in ids {
            out.extend(self.run(id)?);
        }
        Ok(out)
    }

    pub fn run(&self, id: i64) -> Result<Option<Run>> {
        let run = self
            .conn
            .query_row(
                "SELECT created, title, started, remember FROM run WHERE id = ?1",
                [id],
                |r| {
                    Ok(Run {
                        id,
                        created: r.get(0)?,
                        title: r.get(1)?,
                        started: r.get(2)?,
                        remember: split(&r.get::<_, String>(3)?),
                        counts: Vec::new(),
                    })
                },
            )
            .optional()?;
        let Some(mut run) = run else {
            return Ok(None);
        };
        let mut q = self
            .conn
            .prepare("SELECT status, count(*) FROM change WHERE run_id = ?1 GROUP BY status")?;
        let counts = q.query_map([id], |r| {
            let (name, n): (String, i64) = (r.get(0)?, r.get(1)?);
            Ok((Status::parse(&name), n as usize))
        })?;
        run.counts = counts.collect::<rusqlite::Result<_>>()?;
        Ok(Some(run))
    }

    /// Failed changes first, then by path.
    pub fn changes(&self, run: i64, offset: usize, limit: usize) -> Result<Vec<Change>> {
        let mut q = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM change WHERE run_id = ?1
             ORDER BY status != 'failed', message IS NULL, library, path LIMIT ?2 OFFSET ?3"
        ))?;
        let rows = q.query_map(params![run, limit as i64, offset as i64], change)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn changes_with(&self, run: i64, status: &[Status]) -> Result<Vec<Change>> {
        let mut q = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM change WHERE run_id = ?1 ORDER BY library, path"
        ))?;
        let rows = q.query_map([run], change)?;
        let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(all
            .into_iter()
            .filter(|c| status.contains(&c.status))
            .collect())
    }

    /// Changes a crash has interrupted.
    pub fn interrupted(&self) -> Result<Vec<Change>> {
        let mut q = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM change WHERE status IN ('writing', 'undoing')"
        ))?;
        let rows = q.query_map([], change)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_status(&self, change: i64, status: Status, message: Option<&str>) -> Result<()> {
        self.conn
            .prepare_cached("UPDATE change SET status = ?2, message = ?3 WHERE id = ?1")?
            .execute(params![change, status.name(), message])?;
        Ok(())
    }

    /// Leaves a planned change out, or takes it back in.
    pub fn toggle_change(&self, change: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE change SET status = iif(status = 'planned', 'skipped', 'planned')
             WHERE id = ?1 AND status IN ('planned', 'skipped')",
            [change],
        )?;
        Ok(())
    }

    pub fn start_run(&self, run: i64) -> Result<()> {
        self.conn
            .execute("UPDATE run SET started = 1 WHERE id = ?1", [run])?;
        Ok(())
    }

    /// Only plans can be thrown away; what was applied stays for undoing.
    pub fn discard_run(&self, run: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM run WHERE id = ?1 AND started = 0", [run])?;
        Ok(())
    }

    /// The journal has to be on the disk before a file changes.
    pub fn durable(&self, on: bool) -> Result<()> {
        let mode = if on { "FULL" } else { "NORMAL" };
        self.conn.pragma_update(None, "synchronous", mode)?;
        Ok(())
    }
}
