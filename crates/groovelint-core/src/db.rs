//! The SQLite database: a cache of all tags, which a scan can restore at any time,
//! and the journal of changes, which it cannot (see `journal`).

use crate::walk::{Entry, Stamp};
use crate::Track;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    Message(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Sqlite(e) => write!(f, "database: {e}"),
            Error::Message(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Sqlite(e)
    }
}

const SCHEMA_VERSION: i64 = 5;
// paths are blobs: file names on Unix need not be valid UTF-8
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS library (
    id INTEGER PRIMARY KEY,
    path BLOB NOT NULL UNIQUE
);
CREATE TABLE file (
    library_id INTEGER NOT NULL REFERENCES library(id) ON DELETE CASCADE,
    path BLOB NOT NULL,
    size INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    ctime_ns INTEGER NOT NULL,
    error TEXT,
    title TEXT, artist TEXT, album TEXT, album_artist TEXT, genre TEXT, date TEXT,
    track_number TEXT, track_total TEXT, disc_number TEXT, mb_release_id TEXT,
    embedded_pictures INTEGER NOT NULL,
    embedded_pixels INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    PRIMARY KEY (library_id, path)
) WITHOUT ROWID;
CREATE TABLE cover (
    library_id INTEGER NOT NULL REFERENCES library(id) ON DELETE CASCADE,
    path BLOB NOT NULL,
    size INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    ctime_ns INTEGER NOT NULL,
    pixels INTEGER NOT NULL,
    PRIMARY KEY (library_id, path)
) WITHOUT ROWID;
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    pub id: i64,
    pub path: PathBuf,
}

/// A scanned file: its tags, or why they could not be read.
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    /// Relative to the library root.
    pub path: PathBuf,
    pub track: std::result::Result<Track, String>,
}

/// A cover file in an album folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub path: PathBuf,
    /// Shorter side in pixels, 0 if unknown.
    pub pixels: i64,
}

pub struct Db {
    pub(crate) conn: Connection,
}

fn blob(p: &Path) -> &[u8] {
    p.as_os_str().as_bytes()
}

fn path(row: &Row<'_>, index: usize) -> rusqlite::Result<PathBuf> {
    let bytes: Vec<u8> = row.get(index)?;
    Ok(PathBuf::from(OsStr::from_bytes(&bytes)))
}

impl Db {
    pub fn open(file: &Path) -> Result<Self> {
        Self::init(Connection::open(file)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.busy_timeout(Duration::from_secs(30))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        // the container has no /tmp
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        match version {
            0 => {
                tx.execute_batch(SCHEMA)?;
                tx.execute_batch(crate::journal::SCHEMA)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            // files and covers are only a cache: the next scan fills it again
            1 | 2 => {
                tx.execute_batch("DROP TABLE file; DROP TABLE cover;")?;
                tx.execute_batch(SCHEMA)?;
                tx.execute_batch(crate::journal::SCHEMA)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            3 => {
                crate::journal::migrate_genres(&tx)?;
                tx.execute_batch(crate::journal::SCHEMA)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            // new: pictures
            4 => {
                tx.execute_batch(crate::journal::SCHEMA)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            SCHEMA_VERSION => {}
            v => {
                return Err(Error::Message(format!(
                    "the database has version {v}, this groovelint only knows {SCHEMA_VERSION}"
                )))
            }
        }
        tx.commit()?;
        Ok(Self { conn })
    }

    pub fn libraries(&self) -> Result<Vec<Library>> {
        let mut q = self
            .conn
            .prepare("SELECT id, path FROM library ORDER BY path")?;
        let rows = q.query_map([], |r| {
            Ok(Library {
                id: r.get(0)?,
                path: path(r, 1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Returns the library at `root` (absolute), adding it if it is new.
    pub fn add_library(&self, root: &Path) -> Result<Library> {
        for lib in self.libraries()? {
            if lib.path == root {
                return Ok(lib);
            }
            // overlapping libraries would report every album twice
            if root.starts_with(&lib.path) || lib.path.starts_with(root) {
                return Err(Error::Message(format!(
                    "{} overlaps with the known library {}",
                    root.display(),
                    lib.path.display()
                )));
            }
        }
        self.conn
            .execute("INSERT INTO library (path) VALUES (?1)", [blob(root)])?;
        Ok(Library {
            id: self.conn.last_insert_rowid(),
            path: root.to_path_buf(),
        })
    }

    /// Forgets a library. Touches the database only.
    pub fn remove_library(&self, root: &Path) -> Result<bool> {
        let n = self
            .conn
            .execute("DELETE FROM library WHERE path = ?1", [blob(root)])?;
        Ok(n > 0)
    }

    pub fn stamps(&self, library: i64) -> Result<HashMap<PathBuf, Stamp>> {
        self.stamps_of("file", library)
    }

    fn stamps_of(&self, table: &str, library: i64) -> Result<HashMap<PathBuf, Stamp>> {
        let mut q = self.conn.prepare(&format!(
            "SELECT path, size, mtime_ns, ctime_ns FROM {table} WHERE library_id = ?1"
        ))?;
        let rows = q.query_map([library], |r| {
            let stamp = Stamp {
                size: r.get(1)?,
                mtime_ns: r.get(2)?,
                ctime_ns: r.get(3)?,
            };
            Ok((path(r, 0)?, stamp))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn save(
        &mut self,
        library: i64,
        batch: &[(&Entry, std::result::Result<Track, String>)],
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut q = tx.prepare_cached(
                "INSERT OR REPLACE INTO file VALUES
                 (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
            )?;
            let none = Track::default();
            for (entry, result) in batch {
                let (t, error) = match result {
                    Ok(t) => (t, None),
                    Err(e) => (&none, Some(e)),
                };
                q.execute(params![
                    library,
                    blob(&entry.path),
                    entry.stamp.size,
                    entry.stamp.mtime_ns,
                    entry.stamp.ctime_ns,
                    error,
                    t.title,
                    t.artist,
                    t.album,
                    t.album_artist,
                    t.genre,
                    t.date,
                    t.track_number,
                    t.track_total,
                    t.disc_number,
                    t.mb_release_id,
                    t.embedded_pictures,
                    t.embedded_pixels,
                    t.duration_ms,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove_files(&mut self, library: i64, paths: &[PathBuf]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for p in paths {
            tx.prepare_cached("DELETE FROM file WHERE library_id = ?1 AND path = ?2")?
                .execute(params![library, blob(p)])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn covers(&self, library: i64) -> Result<Vec<Cover>> {
        let mut q = self
            .conn
            .prepare("SELECT path, pixels FROM cover WHERE library_id = ?1 ORDER BY path")?;
        let rows = q.query_map([library], |r| {
            Ok(Cover {
                path: path(r, 0)?,
                pixels: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records one cover file, or with no stamp that it is gone.
    pub fn save_cover(
        &self,
        library: i64,
        path: &Path,
        stamp: Option<Stamp>,
        pixels: i64,
    ) -> Result<()> {
        match stamp {
            Some(s) => self.conn.execute(
                "INSERT OR REPLACE INTO cover VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![library, blob(path), s.size, s.mtime_ns, s.ctime_ns, pixels],
            )?,
            None => self.conn.execute(
                "DELETE FROM cover WHERE library_id = ?1 AND path = ?2",
                params![library, blob(path)],
            )?,
        };
        Ok(())
    }

    /// Stores new and changed covers, measured with `pixels`, and drops vanished
    /// ones, except below `keep`.
    pub fn sync_covers(
        &mut self,
        library: i64,
        found: &[Entry],
        pixels: impl Fn(&Path) -> i64,
        keep: impl Fn(&Path) -> bool,
    ) -> Result<()> {
        let known = self.stamps_of("cover", library)?;
        // measured first: the database must not stay locked while a slow disk works
        let changed: Vec<(&Entry, i64)> = found
            .iter()
            .filter(|e| known.get(&e.path) != Some(&e.stamp))
            .map(|e| (e, pixels(&e.path)))
            .collect();
        let found: HashSet<&PathBuf> = found.iter().map(|e| &e.path).collect();
        let tx = self.conn.transaction()?;
        for (e, pixels) in changed {
            tx.prepare_cached("INSERT OR REPLACE INTO cover VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?
                .execute(params![
                    library,
                    blob(&e.path),
                    e.stamp.size,
                    e.stamp.mtime_ns,
                    e.stamp.ctime_ns,
                    pixels
                ])?;
        }
        for p in known.keys().filter(|p| !found.contains(p) && !keep(p)) {
            tx.prepare_cached("DELETE FROM cover WHERE library_id = ?1 AND path = ?2")?
                .execute(params![library, blob(p)])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// All files of a library, ordered by path.
    pub fn files(&self, library: i64) -> Result<Vec<File>> {
        self.files_below(library, Path::new(""))
    }

    /// The files in `folder` and its subfolders, ordered by path.
    pub fn files_below(&self, library: i64, folder: &Path) -> Result<Vec<File>> {
        // "X/" <= path < "X0": '0' is the character after '/'
        let (mut from, mut to) = (blob(folder).to_vec(), blob(folder).to_vec());
        if from.is_empty() {
            to = vec![0xff; 8];
        } else {
            from.push(b'/');
            to.push(b'0');
        }
        let mut q = self.conn.prepare(
            "SELECT path, error, title, artist, album, album_artist, genre, date, track_number,
                    track_total, disc_number, mb_release_id, embedded_pictures, embedded_pixels, duration_ms
             FROM file WHERE library_id = ?1 AND path >= ?2 AND path < ?3 ORDER BY path",
        )?;
        let rows = q.query_map(params![library, from, to], |r| {
            let error: Option<String> = r.get(1)?;
            let track = match error {
                Some(e) => Err(e),
                None => Ok(Track {
                    title: r.get(2)?,
                    artist: r.get(3)?,
                    album: r.get(4)?,
                    album_artist: r.get(5)?,
                    genre: r.get(6)?,
                    date: r.get(7)?,
                    track_number: r.get(8)?,
                    track_total: r.get(9)?,
                    disc_number: r.get(10)?,
                    mb_release_id: r.get(11)?,
                    embedded_pictures: r.get(12)?,
                    embedded_pixels: r.get(13)?,
                    duration_ms: r.get(14)?,
                }),
            };
            Ok(File {
                path: path(r, 0)?,
                track,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn file_count(&self, library: i64) -> Result<i64> {
        Ok(self
            .conn
            .query_row(
                "SELECT count(*) FROM file WHERE library_id = ?1",
                [library],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0))
    }
}
