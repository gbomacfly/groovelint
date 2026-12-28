//! Planned and applied changes. Unlike the rest of the database, this cannot be
//! restored by a scan, so migrations must never drop these tables.

use crate::db::{save_file, Db, Error, Result};
use crate::edit::{self, Field, Fields, Head, Items, Pictures, Raw};
use crate::is_audio;
use crate::sort::beside;
use crate::traktor;
use crate::walk::Entry;
use crate::Track;
use rusqlite::{params, OptionalExtension, Row, Transaction};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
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
CREATE TABLE IF NOT EXISTS picture (
    run_id INTEGER NOT NULL REFERENCES run(id) ON DELETE CASCADE,
    hash TEXT NOT NULL,
    data BLOB NOT NULL,
    PRIMARY KEY (run_id, hash)
);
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

/// Names a picture in the journal.
pub type Hash = String;

pub fn hash(data: &[u8]) -> Hash {
    let digest = Sha256::digest(data);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// What a change is about. Pictures are kept once per run, here are their hashes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum Values {
    Tags(Fields),
    Embedded {
        pictures: Vec<Hash>,
        #[serde(default)]
        area: Option<usize>,
    },
    /// Fields of a FLAC or Ogg file, and the exact entries for them.
    Items {
        tags: Fields,
        items: Items,
    },
    /// Fields of ID3v2 and the whole ID3v1 tag, as hexadecimal digits.
    Id3 {
        tags: Fields,
        id3v1: Option<String>,
    },
    /// The version of the ID3v2 tag. The tag itself is added when it is converted.
    Version {
        id3v2: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head: Option<Box<Head>>,
    },
    /// The cue points that Traktor has written into the file, as hexadecimal digits, and
    /// the size of all its data.
    Cues {
        cues: String,
        size: usize,
    },
    /// Where a file is, relative to the music folder. The first place is only for
    /// showing it: the real one, which need not be valid UTF-8, is the path of the plan.
    Place {
        place: String,
        /// For what goes into the trash: the file that playlists name from then on.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instead: Option<String>,
    },
    /// The contents of a cover or playlist; `None`: it does not exist.
    File {
        file: Option<Hash>,
    },
}

impl Values {
    pub fn embedded(raw: &[Raw]) -> Self {
        Self::Embedded {
            pictures: raw.iter().map(|r| hash(r)).collect(),
            area: None,
        }
    }

    pub fn file(data: Option<&[u8]>) -> Self {
        Self::File {
            file: data.map(hash),
        }
    }

    /// The size of the tag does not count.
    pub fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Embedded { pictures: a, .. }, Self::Embedded { pictures: b, .. }) => a == b,
            (Self::Tags(a), Self::Tags(b)) => edit::tidy(a) == edit::tidy(b),
            (Self::Items { tags: a, items: x }, Self::Items { tags: b, items: y }) => {
                let sorted = |i: &Items| {
                    let mut i = i.clone();
                    i.sort();
                    i
                };
                edit::tidy(a) == edit::tidy(b) && sorted(x) == sorted(y)
            }
            (Self::Cues { cues: a, .. }, Self::Cues { cues: b, .. }) => a == b,
            _ => self == other,
        }
    }

    /// The fields, if it is about tags.
    pub fn tags(&self) -> Option<&Fields> {
        match self {
            Self::Tags(f) | Self::Items { tags: f, .. } | Self::Id3 { tags: f, .. } => Some(f),
            Self::Embedded { .. }
            | Self::File { .. }
            | Self::Place { .. }
            | Self::Cues { .. }
            | Self::Version { .. } => None,
        }
    }

    /// The present values, of the same kind as `self`, and the pictures in them.
    pub fn read(&self, path: &Path) -> std::result::Result<(Self, Vec<Raw>), String> {
        Ok(match self {
            Self::Tags(f) => (Self::Tags(edit::read(path, f.keys().copied())?), Vec::new()),
            Self::Version { head: Some(h), .. } if edit::has_head(path, h)? => {
                (self.clone(), Vec::new())
            }
            Self::Version { .. } => {
                let id3v2 = edit::id3v2_version(path).ok_or("the file has no ID3v2 tag")?;
                (Self::Version { id3v2, head: None }, Vec::new())
            }
            Self::Cues { .. } => {
                let data = edit::traktor(path)?.ok_or("the file has no data of Traktor")?;
                let (list, size) = traktor::list_of(&data)?;
                (traktor::values(&list, size), Vec::new())
            }
            Self::Items { tags, .. } => {
                let found = edit::read(path, tags.keys().copied())?;
                let (items, _) = edit::items(path, tags)?.unwrap_or_default();
                (Self::Items { tags: found, items }, Vec::new())
            }
            Self::Id3 { tags, .. } => {
                let found = edit::read(path, tags.keys().copied())?;
                let v1 = edit::read_id3v1(path)?;
                (edit::id3v1::values(found, v1.as_deref()), Vec::new())
            }
            Self::Embedded { .. } => {
                let found = edit::read_pictures(path)?;
                let mut values = Self::embedded(&found.raw);
                if let Self::Embedded { area, .. } = &mut values {
                    *area = found.area;
                }
                (values, found.raw)
            }
            Self::Place { .. } => return Err("moves are handled elsewhere".to_owned()),
            Self::File { .. } => {
                let found = edit::read_file(path)?;
                (Self::file(found.as_deref()), found.into_iter().collect())
            }
        })
    }

    /// Changes of tags need nothing but the file; `None` for all others.
    pub(crate) fn write_tags(&self, path: &Path, change: i64) -> Option<Written> {
        Some(match self {
            Self::Tags(f) => edit::write(path, change, f),
            Self::Items { tags, items } => edit::write_items(path, change, tags, items),
            Self::Id3 { tags, id3v1 } => {
                let tag = match id3v1.as_deref().map(edit::id3v1::from_hex) {
                    Some(None) => {
                        return Some(Err("damaged ID3v1 tag in the journal".to_owned()));
                    }
                    tag => tag.flatten(),
                };
                edit::write_id3(path, change, tags, tag.as_deref())
            }
            _ => return None,
        })
    }

    pub fn write(&self, db: &Db, run: i64, path: &Path, change: i64) -> Result<Written> {
        let picture = |hash: &Hash| {
            let missing = || Error::Message("a picture is missing in the journal".to_owned());
            db.picture(run, hash)?.ok_or_else(missing)
        };
        if let Some(written) = self.write_tags(path, change) {
            return Ok(written);
        }
        Ok(match self {
            Self::Tags(_) | Self::Items { .. } | Self::Id3 { .. } => unreachable!("written above"),
            Self::Embedded { pictures, area } => {
                let raw = pictures.iter().map(picture).collect::<Result<_>>()?;
                edit::write_pictures(path, change, &Pictures { raw, area: *area })
            }
            Self::Place { .. } => Err("moves are handled elsewhere".to_owned()),
            Self::Version { head: Some(h), .. } => edit::write_head(path, change, h),
            // here it says why
            Self::Version { id3v2, head: None } => match edit::converted(path, *id3v2) {
                Ok(_) => Err("the tag could not be converted".to_owned()),
                Err(e) => Err(e),
            },
            Self::Cues { cues, size } => {
                let damaged = || Error::Message("damaged cue points in the journal".to_owned());
                let list = traktor::from_hex(cues).ok_or_else(damaged)?;
                edit::write_traktor(path, change, &list, *size)
            }
            Self::File { file } => {
                let data = file.as_ref().map(picture).transpose()?;
                edit::write_file(path, change, data.as_deref())
            }
        })
    }
}

/// Why a file could not be changed.
type Written = std::result::Result<(), String>;

/// New values for one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub library: PathBuf,
    pub path: PathBuf,
    /// Of the same kind as `after`, with exactly the same fields.
    pub before: Values,
    pub after: Values,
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
    /// Since when it can no longer be undone, because the data is gone; 0: it is there.
    pub cleaned: i64,
    /// When it was applied last; 0: never.
    pub applied: i64,
}

impl Run {
    /// When it changed files, or when the preview was made.
    pub fn when(&self) -> i64 {
        match self.started {
            true => self.applied,
            false => self.created,
        }
    }

    pub fn count(&self, status: Status) -> usize {
        let found = self.counts.iter().find(|(s, _)| *s == status);
        found.map_or(0, |(_, n)| *n)
    }

    pub fn total(&self) -> usize {
        self.counts.iter().map(|(_, n)| n).sum()
    }
}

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

fn encode(values: &Values) -> Result<String> {
    serde_json::to_string(values).map_err(|e| Error::Message(e.to_string()))
}

fn decode(text: &str) -> rusqlite::Result<Values> {
    serde_json::from_str(text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, Box::new(e))
    })
}

/// When a run was applied, and when its data for undoing was given up. Older versions do
/// not look at these columns.
pub(crate) fn add_times(tx: &Transaction<'_>) -> Result<()> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS tidied (
            id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, text TEXT NOT NULL
         );",
    )?;
    let sql = "SELECT count(*) FROM pragma_table_info('run') WHERE name = 'cleaned'";
    if tx.query_row(sql, [], |r| r.get::<_, i64>(0))? == 0 {
        // nobody knows when the old ones were applied, so they count as new
        tx.execute_batch(
            "ALTER TABLE run ADD COLUMN applied INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE run ADD COLUMN cleaned INTEGER NOT NULL DEFAULT 0;
             UPDATE run SET applied = unixepoch() WHERE started = 1;",
        )?;
    }
    Ok(())
}

/// Until v0.3.0, a change could only be about genres.
pub(crate) fn migrate_genres(tx: &Transaction<'_>) -> Result<()> {
    let mut q = tx.prepare("SELECT id, before, after FROM change")?;
    let rows = q.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    for row in rows.collect::<rusqlite::Result<Vec<_>>>()? {
        let genres = |text: &str| encode(&Values::Tags([(Field::Genre, split(text))].into()));
        tx.execute(
            "UPDATE change SET before = ?2, after = ?3 WHERE id = ?1",
            params![row.0, genres(&row.1)?, genres(&row.2)?],
        )?;
    }
    Ok(())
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
            before: decode(&before)?,
            after: decode(&after)?,
        },
        status: Status::parse(&r.get::<_, String>(6)?),
        message: r.get(7)?,
    })
}

const COLUMNS: &str = "id, run_id, library, path, before, after, status, message";

fn blob(p: &Path) -> &[u8] {
    p.as_os_str().as_bytes()
}

fn add_picture(tx: &Transaction<'_>, run: i64, data: &[u8]) -> Result<()> {
    tx.prepare_cached("INSERT OR IGNORE INTO picture VALUES (?1, ?2, ?3)")?
        .execute(params![run, hash(data), data])?;
    Ok(())
}

impl Db {
    pub fn add_run(
        &mut self,
        title: &str,
        created: i64,
        remember: &[String],
        plans: &[Plan],
    ) -> Result<i64> {
        let run = self.new_run(title, created, remember)?;
        self.extend_run(run, plans, &[])?;
        Ok(run)
    }

    pub fn new_run(&self, title: &str, created: i64, remember: &[String]) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO run (created, title, remember) VALUES (?1, ?2, ?3)",
            params![created, title, join(remember)],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Adds changes and the pictures they are about.
    pub fn extend_run(&mut self, run: i64, plans: &[Plan], pictures: &[&[u8]]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for p in pictures {
            add_picture(&tx, run, p)?;
        }
        for p in plans {
            tx.prepare_cached(
                "INSERT INTO change (run_id, library, path, before, after, status)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'planned')",
            )?
            .execute(params![
                run,
                blob(&p.library),
                blob(&p.path),
                encode(&p.before)?,
                encode(&p.after)?
            ])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Files that stay as they are, for the preview.
    pub fn add_left_out(
        &mut self,
        run: i64,
        library: &Path,
        files: &[(PathBuf, String)],
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (path, why) in files {
            let place = encode(&Values::Place {
                place: path.to_string_lossy().into_owned(),
                instead: None,
            })?;
            tx.prepare_cached(
                "INSERT INTO change (run_id, library, path, before, after, status, message)
                 VALUES (?1, ?2, ?3, ?4, ?4, 'skipped', ?5)",
            )?
            .execute(params![run, blob(library), blob(path), place, why])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// All carried out or undone moves, in their order.
    pub(crate) fn moves(&self) -> Result<Vec<Change>> {
        let mut q = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM change
             WHERE after LIKE '{{\"place%' AND status IN ('done', 'undone') ORDER BY id"
        ))?;
        let rows = q.query_map([], change)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The folders after the moves of a run, and how many files come into each.
    pub fn new_folders(&self, run: i64) -> Result<BTreeMap<PathBuf, usize>> {
        let mut q = self.conn.prepare(
            "SELECT after FROM change WHERE run_id = ?1 AND after LIKE '{\"place%'
             AND status != 'skipped'",
        )?;
        let rows = q.query_map([run], |r| decode(&r.get::<_, String>(0)?))?;
        let mut out = BTreeMap::new();
        for values in rows {
            if let Values::Place { place, .. } = values? {
                let folder = Path::new(&place).parent().unwrap_or(Path::new(""));
                *out.entry(folder.to_path_buf()).or_default() += 1;
            }
        }
        Ok(out)
    }

    pub fn picture(&self, run: i64, hash: &str) -> Result<Option<Vec<u8>>> {
        let mut q = self
            .conn
            .prepare_cached("SELECT data FROM picture WHERE run_id = ?1 AND hash = ?2")?;
        Ok(q.query_row(params![run, hash], |r| r.get(0)).optional()?)
    }

    /// Records what is really in the file right before it changes, and marks it.
    pub fn set_before(&mut self, c: &Change, before: &Values, pictures: &[Raw]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for p in pictures {
            add_picture(&tx, c.run, p)?;
        }
        tx.execute(
            "UPDATE change SET before = ?2, status = ?3, message = NULL WHERE id = ?1",
            params![c.id, encode(before)?, Status::Writing.name()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The same for several changes of tags at once; without values, only the mark.
    pub(crate) fn begin(&mut self, all: &[(i64, Option<&Values>)], during: Status) -> Result<()> {
        if all.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        for (id, before) in all {
            let before = before.map(encode).transpose()?;
            tx.prepare_cached(
                "UPDATE change SET before = coalesce(?2, before), status = ?3, message = NULL WHERE id = ?1",
            )?
            .execute(params![id, before, during.name()])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// How several changes have ended, and what the files are like now.
    pub(crate) fn finish(
        &mut self,
        ended: &[(i64, Status, Option<String>)],
        files: &[(i64, Entry, std::result::Result<Track, String>)],
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (id, status, message) in ended {
            tx.prepare_cached("UPDATE change SET status = ?2, message = ?3 WHERE id = ?1")?
                .execute(params![id, status.name(), message])?;
        }
        for (library, entry, track) in files {
            save_file(&tx, *library, entry, track, (entry.time(), None))?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Puts other values in place of the planned ones, right before a change.
    pub fn set_plan(&self, change: i64, before: &Values, after: &Values) -> Result<()> {
        self.conn.execute(
            "UPDATE change SET before = ?2, after = ?3 WHERE id = ?1",
            params![change, encode(before)?, encode(after)?],
        )?;
        Ok(())
    }

    /// How many changes could still be undone.
    pub fn undoable(&self) -> Result<i64> {
        let sql = "SELECT count(*) FROM change WHERE status = 'done'";
        Ok(self.conn.query_row(sql, [], |r| r.get(0))?)
    }

    pub fn run_count(&self) -> Result<usize> {
        let n: i64 = self
            .conn
            .query_row("SELECT count(*) FROM run", [], |r| r.get(0))?;
        Ok(n as usize)
    }

    /// Newest first.
    pub fn runs(&self, offset: usize, limit: usize) -> Result<Vec<Run>> {
        let mut q = self
            .conn
            .prepare("SELECT id FROM run ORDER BY id DESC LIMIT ?1 OFFSET ?2")?;
        let ids: Vec<i64> = q
            .query_map([limit as i64, offset as i64], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut out = Vec::new();
        for id in ids {
            out.extend(self.run(id)?);
        }
        Ok(out)
    }

    /// What was applied at that time or later, the last one first. Only that order leads
    /// back when several of them changed the same file.
    pub fn runs_since(&self, time: i64) -> Result<Vec<Run>> {
        let sql =
            "SELECT id FROM run WHERE started = 1 AND applied >= ?1 ORDER BY applied DESC, id DESC";
        let mut q = self.conn.prepare(sql)?;
        let ids = q.query_map([time], |r| r.get(0))?;
        let ids: Vec<i64> = ids.collect::<rusqlite::Result<_>>()?;
        let runs = ids.into_iter().map(|id| self.run(id));
        Ok(runs
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect())
    }

    pub fn run(&self, id: i64) -> Result<Option<Run>> {
        let run = self
            .conn
            .query_row(
                "SELECT created, title, started, remember, cleaned, applied FROM run WHERE id = ?1",
                [id],
                |r| {
                    Ok(Run {
                        id,
                        created: r.get(0)?,
                        title: r.get(1)?,
                        started: r.get(2)?,
                        remember: split(&r.get::<_, String>(3)?),
                        counts: Vec::new(),
                        cleaned: r.get(4)?,
                        applied: r.get(5)?,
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
    /// The music folders in which it changes something.
    pub fn libraries_of(&self, run: i64) -> Result<Vec<PathBuf>> {
        let mut q = self
            .conn
            .prepare("SELECT DISTINCT library FROM change WHERE run_id = ?1 ORDER BY library")?;
        let rows = q.query_map([run], |r| r.get::<_, Vec<u8>>(0))?;
        let path = |b: rusqlite::Result<Vec<u8>>| Ok(PathBuf::from(OsStr::from_bytes(&b?)));
        rows.map(path).collect()
    }

    pub fn changes(&self, run: i64, offset: usize, limit: usize) -> Result<Vec<Change>> {
        let mut q = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM change WHERE run_id = ?1
             ORDER BY status != 'failed', status = 'skipped' AND message IS NOT NULL,
             message IS NULL, library, path LIMIT ?2 OFFSET ?3"
        ))?;
        let rows = q.query_map(params![run, limit as i64, offset as i64], change)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn changes_with(&self, run: i64, status: &[Status]) -> Result<Vec<Change>> {
        let mut q = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM change WHERE run_id = ?1 ORDER BY id"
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
        let mut all = vec![change];
        all.extend(self.beside_track(change)?);
        for id in all {
            // what is the same before and after is only listed to say why
            self.conn.execute(
                "UPDATE change SET status = iif(status = 'planned', 'skipped', 'planned')
                 WHERE id = ?1 AND status IN ('planned', 'skipped') AND before != after",
                [id],
            )?;
        }
        Ok(())
    }

    /// Lyrics and the like that move along with a track.
    pub(crate) fn beside_track(&self, change: i64) -> Result<Vec<i64>> {
        let sql = format!("SELECT {COLUMNS}, run_id FROM change WHERE id = ?1");
        let mut q = self.conn.prepare(&sql)?;
        let mut rows = q.query_map([change], |r| Ok((self::change(r)?, r.get("run_id")?)))?;
        let Some((track, run)) = rows.next().transpose()? else {
            return Ok(Vec::new());
        };
        let Values::Place { place, .. } = &track.plan.after else {
            return Ok(Vec::new());
        };
        if !is_audio(&track.plan.path) {
            return Ok(Vec::new());
        }
        let stem = [(track.plan.path.as_path(), Path::new(place))];
        let mut near = self.changes_with(run, &[track.status])?;
        near.retain(|c| {
            !is_audio(&c.plan.path)
                && c.plan.library == track.plan.library
                && c.plan.path.parent() == track.plan.path.parent()
                && c.plan
                    .path
                    .file_name()
                    .and_then(|n| beside(n, &stem))
                    .map_or_else(|| is_sheet_of(&c.plan.after, place), |_| true)
        });
        Ok(near.iter().map(|c| c.id).collect())
    }

    /// The file was somewhere else than planned.
    pub(crate) fn set_source(&self, change: i64, path: &Path) -> Result<()> {
        let before = Values::Place {
            place: path.to_string_lossy().into_owned(),
            instead: None,
        };
        self.conn.execute(
            "UPDATE change SET path = ?2, before = ?3 WHERE id = ?1",
            params![change, blob(path), encode(&before)?],
        )?;
        Ok(())
    }

    pub(crate) fn last_change(&self) -> Result<i64> {
        let last = "SELECT coalesce(max(id), 0) FROM change";
        Ok(self.conn.query_row(last, [], |r| r.get(0))?)
    }

    pub fn start_run(&self, run: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE run SET started = 1, applied = unixepoch() WHERE id = ?1",
            [run],
        )?;
        Ok(())
    }

    /// Only plans can be thrown away; what was applied stays for undoing.
    pub fn discard_run(&self, run: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM run WHERE id = ?1 AND started = 0", [run])?;
        // the number may be given again
        let sql = "UPDATE match_result SET run = 0
                   WHERE run = ?1 AND ?1 NOT IN (SELECT id FROM run)";
        self.conn.execute(sql, [run])?;
        Ok(())
    }

    /// The journal has to be on the disk before a file changes.
    pub fn durable(&self, on: bool) -> Result<()> {
        let mode = if on { "FULL" } else { "NORMAL" };
        self.conn.pragma_update(None, "synchronous", mode)?;
        Ok(())
    }
}

/// Whether a cue sheet went along with a file and has its name since.
fn is_sheet_of(after: &Values, file: &str) -> bool {
    let Values::Place { place, .. } = after else {
        return false;
    };
    let (sheet, file) = (Path::new(place), Path::new(file));
    sheet.extension().is_some_and(|e| e == "cue") && sheet == file.with_extension("cue")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genre_changes_of_v0_3_0_can_still_be_undone() {
        let mut db = Db::in_memory().unwrap();
        let plan = Plan {
            library: "/music".into(),
            path: "a.mp3".into(),
            before: Values::Tags(Fields::new()),
            after: Values::Tags(Fields::new()),
        };
        let run = db.add_run("x", 1, &[], &[plan]).unwrap();
        db.conn
            .execute(
                "UPDATE change SET before = ?1, after = '', status = 'done'",
                ["Rap\u{1f}Pop"],
            )
            .unwrap();
        let tx = db.conn.transaction().unwrap();
        migrate_genres(&tx).unwrap();
        tx.commit().unwrap();
        let change = &db.changes(run, 0, 9).unwrap()[0];
        let genre = |g: &[&str]| {
            let g = g.iter().map(|g| (*g).to_owned()).collect();
            Values::Tags([(Field::Genre, g)].into())
        };
        assert_eq!(change.plan.before, genre(&["Rap", "Pop"]));
        assert_eq!(change.plan.after, genre(&[]));
        assert_eq!(change.status, Status::Done);
    }

    #[test]
    fn values_survive_the_database() {
        for v in [
            Values::Tags(Fields::new()),
            Values::Tags([(Field::Title, vec!["x".to_owned()])].into()),
            Values::embedded(&[]),
            Values::Embedded {
                pictures: vec!["ab".to_owned()],
                area: Some(5),
            },
            Values::file(None),
            Values::file(Some(b"x")),
            edit::id3v1::values(Fields::new(), None),
            edit::id3v1::values([(Field::Title, vec![])].into(), Some(&[1; 128])),
        ] {
            assert_eq!(decode(&encode(&v).unwrap()).unwrap(), v);
        }
    }

    #[test]
    fn pictures_vanish_with_a_discarded_preview() {
        let mut db = Db::in_memory().unwrap();
        let run = db.new_run("x", 1, &[]).unwrap();
        db.extend_run(run, &[], &[b"a", b"a"]).unwrap();
        assert_eq!(db.picture(run, &hash(b"a")).unwrap().unwrap(), b"a");
        db.discard_run(run).unwrap();
        assert_eq!(db.picture(run, &hash(b"a")).unwrap(), None);
    }
}
