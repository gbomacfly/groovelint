//! The SQLite database: a cache of all tags, which a scan can restore at any time,
//! and the journal of changes, which it cannot (see `journal`).

use crate::album::{album_folder, track_order};
use crate::cue::Sheet;
use crate::t;
use crate::walk::{Entry, Stamp};
use crate::Track;
use rusqlite::functions::FunctionFlags;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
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

const SCHEMA_VERSION: i64 = 11;
/// Nobody knows any more when the files came, so their own time has to do.
const ADDED: &str = "
ALTER TABLE file ADD COLUMN added INTEGER NOT NULL DEFAULT 0;
UPDATE file SET added = mtime_ns / 1000000000;";
/// How far a file in an inbox is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// Its tags have been changed by the rules.
    Tagged = 1,
    /// MusicBrainz has been asked.
    Matched = 2,
    /// It has no clear place.
    Unclear = 3,
    /// It has been sorted. If it is in the inbox again, somebody has put it back.
    Done = 4,
}

impl Stage {
    fn from_number(n: i64) -> Self {
        match n {
            1 => Self::Tagged,
            2 => Self::Matched,
            3 => Self::Unclear,
            _ => Self::Done,
        }
    }
}

/// How far files in an inbox are, by their uid. See [`Stage`].
const INBOX: &str = "CREATE TABLE IF NOT EXISTS inbox (
    uid INTEGER PRIMARY KEY,
    stage INTEGER NOT NULL,
    note TEXT NOT NULL DEFAULT ''
);";

/// New files that still have to go to their places, by their uid.
const ARRIVAL: &str = "CREATE TABLE IF NOT EXISTS arrival (uid INTEGER PRIMARY KEY);";
/// Files that Tdarr converts, and what is needed to check the result and to go back.
/// The uid belongs to the original.
const TDARR: &str = "
CREATE TABLE IF NOT EXISTS conversion (
    id INTEGER PRIMARY KEY,
    library_id INTEGER NOT NULL,
    uid INTEGER NOT NULL,
    path BLOB NOT NULL,
    created INTEGER NOT NULL,
    added INTEGER NOT NULL,
    before TEXT NOT NULL,
    picture BLOB,
    state INTEGER NOT NULL DEFAULT 0,
    run INTEGER NOT NULL DEFAULT 0,
    note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS conversion_picture (sum BLOB PRIMARY KEY, data BLOB NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS damaged (
    library_id INTEGER NOT NULL,
    path BLOB NOT NULL,
    PRIMARY KEY (library_id, path)
) WITHOUT ROWID;";

/// Tempo and key as they are in the tags.
const SOUND: &str = "
ALTER TABLE file ADD COLUMN bpm TEXT;
ALTER TABLE file ADD COLUMN initial_key TEXT;";
/// What was found in the sound of files, by their uid.
const ANALYSIS: &str = "
CREATE TABLE IF NOT EXISTS analysis (
    uid INTEGER PRIMARY KEY,
    engine INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    bpm REAL,
    bpm_sure REAL NOT NULL,
    steady INTEGER NOT NULL,
    note INTEGER,
    minor INTEGER NOT NULL,
    key_sure REAL NOT NULL,
    problem TEXT
);";

/// Cue sheets, and the file that each is about. Also filled again by every scan.
const CUE: &str = "
CREATE TABLE IF NOT EXISTS cue (
    library_id INTEGER NOT NULL,
    path BLOB NOT NULL,
    size INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    ctime_ns INTEGER NOT NULL,
    data TEXT NOT NULL,
    file BLOB,
    PRIMARY KEY (library_id, path)
);
CREATE INDEX IF NOT EXISTS cue_file ON cue (library_id, file);";
/// What the comparison with MusicBrainz found for an album, and what somebody has said
/// about it. Files are known by their uid, so that survives renaming.
const MATCHING: &str = "
CREATE TABLE IF NOT EXISTS match_result (
    library_id INTEGER NOT NULL,
    folder TEXT NOT NULL,
    album TEXT NOT NULL,
    release TEXT NOT NULL,
    about TEXT NOT NULL,
    score INTEGER NOT NULL,
    sure INTEGER NOT NULL,
    editions INTEGER NOT NULL,
    run INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (library_id, folder, album)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS match_rejected (
    uid INTEGER NOT NULL,
    id TEXT NOT NULL,
    PRIMARY KEY (uid, id)
) WITHOUT ROWID;";
const UID: &str = "
ALTER TABLE file ADD COLUMN uid INTEGER NOT NULL DEFAULT 0;
UPDATE file SET uid = random();";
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
    several INTEGER NOT NULL DEFAULT 0,
    added INTEGER NOT NULL DEFAULT 0,
    uid INTEGER NOT NULL DEFAULT 0,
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
    /// In bytes.
    pub size: i64,
    /// Since when it is known, in seconds since 1970.
    pub added: i64,
    /// Stays the same when the file is moved or renamed; 0: unknown.
    pub uid: i64,
    /// The file is a whole album or mix, with its tracks in this cue sheet.
    pub sheet: Option<Box<Sheet>>,
}

/// See `Db::match_results`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchResult {
    /// The best release; empty: nothing was found.
    pub release: String,
    /// Its name for people.
    pub about: String,
    pub score: u32,
    pub sure: bool,
    /// Several editions fit, so it is open which one it is.
    pub editions: bool,
    /// The preview for it, 0: none yet.
    pub run: i64,
    pub applied: bool,
    /// The preview waits for somebody.
    pub planned: bool,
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

pub(crate) fn blob(p: &Path) -> &[u8] {
    p.as_os_str().as_bytes()
}

pub(crate) fn path(row: &Row<'_>, index: usize) -> rusqlite::Result<PathBuf> {
    let bytes: Vec<u8> = row.get(index)?;
    Ok(PathBuf::from(OsStr::from_bytes(&bytes)))
}

/// What SQLite cannot do itself: ignoring case beyond ASCII, and looking into
/// fields with several values.
fn add_functions(conn: &Connection) -> rusqlite::Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    conn.create_scalar_function("fold", 1, flags, |c| {
        // paths need not be valid UTF-8, and one of them must not end the whole query
        let text = c.get_raw(0).as_bytes_or_null().unwrap_or_default();
        Ok(text.map(|t| String::from_utf8_lossy(t).to_lowercase()))
    })?;
    // folder by folder, and in each of them as on the album
    conn.create_scalar_function("track_order", 3, flags, |c| {
        let path = c.get_raw(0).as_bytes_or_null().unwrap_or_default();
        let path = Path::new(OsStr::from_bytes(path.unwrap_or_default()));
        let (disc, track): (Option<String>, Option<String>) = (c.get(1)?, c.get(2)?);
        let (disc, track) = track_order(path, disc.as_deref(), track.as_deref());
        let mut out = album_folder(path).as_os_str().as_bytes().to_vec();
        out.push(0);
        out.extend(disc.to_be_bytes());
        out.extend(track.to_be_bytes());
        Ok(out)
    })?;
    conn.create_scalar_function("has_value", 2, flags, |c| {
        let (all, one): (Option<String>, String) = (c.get(0)?, c.get(1)?);
        Ok(all.is_some_and(|a| a.split('\0').any(|v| v == one)))
    })
}

/// Which files to list.
#[derive(Debug, Clone, Default)]
pub struct Browse {
    /// Library and folder.
    pub folder: Option<(i64, PathBuf)>,
    pub subfolders: bool,
    /// Files with this value; an empty one means files without any.
    pub value: Option<(Group, String)>,
    /// All of these words appear somewhere.
    pub search: String,
    pub sort: Column,
    pub descending: bool,
    pub offset: usize,
    pub limit: usize,
    /// Starts at the page with this file instead, if it is in the list.
    pub near: Option<(i64, PathBuf)>,
}

/// Files of a page.
pub struct Browsed {
    pub files: Vec<(i64, File)>,
    /// In the whole list.
    pub total: usize,
    /// Where the page starts.
    pub offset: usize,
}

/// What files can be grouped by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Genre,
    Artist,
    AlbumArtist,
    Album,
    Year,
}

impl Group {
    fn sql(self) -> &'static str {
        match self {
            Self::Genre => "genre",
            Self::Artist => "artist",
            Self::AlbumArtist => "album_artist",
            Self::Album => "album",
            Self::Year => "substr(date, 1, 4)",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    /// Folder by folder, and in each of them by disc and track.
    #[default]
    Order,
    File,
    Title,
    Artist,
    Album,
    AlbumArtist,
    Track,
    Disc,
    Genre,
    Date,
    Length,
    Cover,
    Added,
    Bpm,
    Key,
}

const ORDER: &str = "track_order(path, disc_number, track_number)";

impl Column {
    fn sql(self) -> &'static str {
        match self {
            Self::Order => ORDER,
            Self::File => "path",
            Self::Title => "fold(title)",
            Self::Artist => "fold(artist)",
            Self::Album => "fold(album)",
            Self::AlbumArtist => "fold(album_artist)",
            Self::Track => "CAST(track_number AS INTEGER)",
            Self::Disc => "CAST(disc_number AS INTEGER)",
            Self::Genre => "fold(genre)",
            Self::Date => "date",
            Self::Length => "duration_ms",
            Self::Cover => "embedded_pixels",
            Self::Added => "added",
            Self::Bpm => "CAST(nullif(replace(bpm, ',', '.'), '') AS REAL)",
            Self::Key => "fold(initial_key)",
        }
    }
}

pub(crate) const FILE_COLUMNS: &str =
    "path, error, title, artist, album, album_artist, genre, date, \
    track_number, track_total, disc_number, mb_release_id, embedded_pictures, embedded_pixels, \
    duration_ms, several, size, added, uid, bpm, initial_key, \
    (SELECT c.path FROM cue c WHERE c.library_id = file.library_id AND c.file = file.path), \
    (SELECT c.data FROM cue c WHERE c.library_id = file.library_id AND c.file = file.path)";

pub(crate) fn file(r: &Row<'_>) -> rusqlite::Result<File> {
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
            several: r.get(15)?,
            bpm: r.get(19)?,
            initial_key: r.get(20)?,
        }),
    };
    let data: Option<String> = r.get(22)?;
    let sheet = data.and_then(|d| serde_json::from_str::<Sheet>(&d).ok());
    let sheet = match sheet {
        Some(s) => Some(Box::new(Sheet {
            path: path(r, 21)?,
            ..s
        })),
        None => None,
    };
    Ok(File {
        path: path(r, 0)?,
        track,
        size: r.get(16)?,
        added: r.get(17)?,
        uid: r.get(18)?,
        sheet,
    })
}

/// "X/" <= path < "X0": '0' is the character after '/'
fn range(folder: &Path) -> (Vec<u8>, Vec<u8>) {
    let (mut from, mut to) = (blob(folder).to_vec(), blob(folder).to_vec());
    if from.is_empty() {
        to = vec![0xff; 8];
    } else {
        from.push(b'/');
        to.push(b'0');
    }
    (from, to)
}

/// What has been read from a file. `origin`: since when it is known and its number, if it is new.
pub(crate) fn save_file(
    tx: &Transaction<'_>,
    library: i64,
    entry: &Entry,
    track: &std::result::Result<Track, String>,
    (added, uid): (i64, Option<i64>),
) -> Result<()> {
    let none = Track::default();
    let (t, error) = match track {
        Ok(t) => (t, None),
        Err(e) => (&none, Some(e)),
    };
    let mut q = tx.prepare_cached(
        "INSERT OR REPLACE INTO file (library_id, path, size, mtime_ns, ctime_ns, error, title,
                 artist, album, album_artist, genre, date, track_number, track_total, disc_number,
                 mb_release_id, embedded_pictures, embedded_pixels, duration_ms, several, bpm, initial_key, added, uid) VALUES
                 (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,
                 coalesce((SELECT added FROM file WHERE library_id = ?1 AND path = ?2), ?23),
                 coalesce((SELECT uid FROM file WHERE library_id = ?1 AND path = ?2), ?24, random()))",
    )?;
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
        t.several,
        t.bpm,
        t.initial_key,
        added,
        uid,
    ])?;

    Ok(())
}

impl Db {
    /// One page of files with their library, and how many there are.
    pub fn browse(&self, b: &Browse) -> Result<Browsed> {
        use rusqlite::types::Value;
        let mut wanted = vec!["1".to_owned()];
        let mut values: Vec<Value> = Vec::new();
        let mut add = |sql: &str, new: Vec<Value>| {
            wanted.push(sql.to_owned());
            values.extend(new);
        };
        if let Some((library, folder)) = &b.folder {
            let (from, to) = range(folder);
            let length = from.len() as i64;
            add(
                "library_id = ? AND path >= ? AND path < ?",
                vec![(*library).into(), from.into(), to.into()],
            );
            if !b.subfolders {
                add(
                    "instr(substr(path, ?), x'2f') = 0",
                    vec![(length + 1).into()],
                );
            }
        }
        if let Some((group, value)) = &b.value {
            let sql = group.sql();
            if value.is_empty() {
                add(&format!("ifnull({sql}, '') = '' AND error IS NULL"), vec![]);
            } else if *group == Group::Genre {
                add("has_value(genre, ?)", vec![value.clone().into()]);
            } else {
                add(&format!("{sql} = ?"), vec![value.clone().into()]);
            }
        }
        for word in b.search.split_whitespace() {
            add(
                "instr(fold(concat_ws(' ', title, artist, album, album_artist, genre, date, \
                 CAST(path AS TEXT))), ?) > 0",
                vec![word.to_lowercase().into()],
            );
        }
        let wanted = wanted.join(" AND ");
        let total: i64 = self.conn.query_row(
            &format!("SELECT count(*) FROM file WHERE {wanted}"),
            rusqlite::params_from_iter(&values),
            |r| r.get(0),
        )?;
        let (sort, order) = (b.sort.sql(), if b.descending { "DESC" } else { "ASC" });
        let sorted = format!("{sort} IS NULL, {sort} {order}, library_id, {ORDER}, path");
        let mut offset = b.offset;
        if let Some((library, file)) = b.near.as_ref().filter(|_| total as usize > b.limit) {
            let sql = format!(
                "SELECT at FROM (SELECT library_id, path, row_number() OVER (ORDER BY {sorted}) - 1 AS at
                 FROM file WHERE {wanted}) WHERE library_id = ? AND path = ?"
            );
            let mut values = values.clone();
            values.extend([(*library).into(), blob(file).to_vec().into()]);
            let mut q = self.conn.prepare(&sql)?;
            let at = q.query_row(rusqlite::params_from_iter(&values), |r| r.get::<_, i64>(0));
            if let Some(at) = at.optional()? {
                offset = at as usize / b.limit * b.limit;
            }
        }
        let mut q = self.conn.prepare(&format!(
            "SELECT {FILE_COLUMNS}, library_id FROM file WHERE {wanted}
             ORDER BY {sorted} LIMIT {} OFFSET {offset}",
            b.limit
        ))?;
        let rows = q.query_map(rusqlite::params_from_iter(&values), |r| {
            Ok((r.get("library_id")?, file(r)?))
        })?;
        Ok(Browsed {
            files: rows.collect::<rusqlite::Result<_>>()?,
            total: total as usize,
            offset,
        })
    }

    pub fn file(&self, library: i64, path: &Path) -> Result<Option<File>> {
        let sql = format!("SELECT {FILE_COLUMNS} FROM file WHERE library_id = ?1 AND path = ?2");
        let mut q = self.conn.prepare_cached(&sql)?;
        Ok(q.query_row(params![library, blob(path)], file).optional()?)
    }

    /// All values and how many files have them. The empty one: files without any.
    pub fn values(&self, group: Group) -> Result<HashMap<String, usize>> {
        let sql = group.sql();
        let mut q = self.conn.prepare(&format!(
            "SELECT ifnull({sql}, ''), count(*) FROM file WHERE error IS NULL GROUP BY 1"
        ))?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out: HashMap<String, usize> = HashMap::new();
        for row in rows {
            let (text, n) = row?;
            for value in text.split('\0') {
                *out.entry(value.to_owned()).or_default() += n as usize;
            }
        }
        Ok(out)
    }

    /// Folders directly below, and how many files they and their subfolders hold.
    pub fn subfolders(&self, library: i64, folder: &Path) -> Result<Vec<(String, usize)>> {
        let (from, to) = range(folder);
        let mut q = self.conn.prepare(
            "SELECT path FROM file WHERE library_id = ?1 AND path >= ?2 AND path < ?3 ORDER BY path",
        )?;
        let start = from.len();
        let mut rows = q.query(params![library, from, to])?;
        let mut out: Vec<(Vec<u8>, usize)> = Vec::new();
        while let Some(r) = rows.next()? {
            let path = r.get_ref(0)?.as_blob().unwrap_or_default();
            let rest = path.get(start..).unwrap_or_default();
            let Some(end) = rest.iter().position(|b| *b == b'/') else {
                continue;
            };
            match out.last_mut() {
                Some((name, n)) if name == &rest[..end] => *n += 1,
                _ => out.push((rest[..end].to_vec(), 1)),
            }
        }
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
        Ok(out.into_iter().map(|(name, n)| (text(name), n)).collect())
    }

    /// Writes a consistent copy, also while others are writing.
    pub fn snapshot(&self, to: &Path) -> Result<()> {
        self.conn
            .execute("VACUUM INTO ?1", [&*to.to_string_lossy()])?;
        let copy = Connection::open(to)?;
        let answer: String = copy.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        match answer.as_str() {
            "ok" => Ok(()),
            e => Err(Error::Message(format!(
                "the copy of the database is damaged: {e}"
            ))),
        }
    }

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
        add_functions(&conn)?;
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
                tx.execute_batch(ADDED)?;
                tx.execute_batch(UID)?;
                tx.execute_batch(
                    "ALTER TABLE file ADD COLUMN several INTEGER NOT NULL DEFAULT 0;
                     UPDATE file SET mtime_ns = 0, ctime_ns = 0;",
                )?;
                crate::journal::migrate_genres(&tx)?;
                tx.execute_batch(crate::journal::SCHEMA)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            // new in the journal: pictures (5), ID3v1 (6), entries of FLAC files (7), moves (8),
            // versions of ID3v2 (9)
            4..=8 => {
                tx.execute_batch(ADDED)?;
                tx.execute_batch(UID)?;
                // the next scan has to read every file again to know it
                tx.execute_batch(
                    "ALTER TABLE file ADD COLUMN several INTEGER NOT NULL DEFAULT 0;
                     UPDATE file SET mtime_ns = 0, ctime_ns = 0;",
                )?;
                tx.execute_batch(crate::journal::SCHEMA)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            // since when a file is known
            9 => {
                tx.execute_batch(ADDED)?;
                tx.execute_batch(UID)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            // files can be recognised after moving them
            10 => {
                tx.execute_batch(UID)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            SCHEMA_VERSION => {}
            v => {
                return Err(Error::Message(format!(
                    "the database has version {v}, this groovelint only knows {SCHEMA_VERSION}"
                )))
            }
        }
        // unknown tables do not disturb older versions, so this needs no new number
        let known = "SELECT count(*) FROM pragma_table_info('file') WHERE name = 'bpm'";
        if tx.query_row(known, [], |r| r.get::<_, i64>(0))? == 0 {
            tx.execute_batch(SOUND)?;
            // the next scan reads every file again for that
            tx.execute_batch("UPDATE file SET mtime_ns = 0, ctime_ns = 0;")?;
        }
        tx.execute_batch(ANALYSIS)?;
        tx.execute_batch(crate::duplicates::SCHEMA)?;
        tx.execute_batch(crate::trash::SCHEMA)?;
        tx.execute_batch(crate::quality::SCHEMA)?;
        tx.execute_batch(ARRIVAL)?;
        tx.execute_batch(crate::stats::SCHEMA)?;
        tx.execute_batch(INBOX)?;
        tx.execute_batch(TDARR)?;
        tx.execute_batch(CUE)?;
        tx.execute_batch(MATCHING)?;
        crate::journal::add_times(&tx)?;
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

    pub fn add_arrivals(&self, library: i64, files: &[PathBuf]) -> Result<()> {
        let sql = "INSERT OR IGNORE INTO arrival
                   SELECT uid FROM file WHERE library_id = ?1 AND path = ?2";
        let mut q = self.conn.prepare(sql)?;
        for f in files {
            q.execute(params![library, blob(f)])?;
        }
        Ok(())
    }

    /// New files that are not in their places yet.
    pub fn arrivals(&self, library: i64) -> Result<Vec<PathBuf>> {
        let sql = "SELECT path FROM file WHERE library_id = ?1
                   AND uid IN (SELECT uid FROM arrival) ORDER BY path";
        let mut q = self.conn.prepare(sql)?;
        let rows = q.query_map([library], |r| path(r, 0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn forget_arrivals(&self, library: i64, files: &[PathBuf]) -> Result<()> {
        let sql = "DELETE FROM arrival WHERE uid IN
                   (SELECT uid FROM file WHERE library_id = ?1 AND path = ?2)";
        let mut q = self.conn.prepare(sql)?;
        for f in files {
            q.execute(params![library, blob(f)])?;
        }
        Ok(())
    }

    /// Forgets all, or those whose files are gone.
    pub fn clean_arrivals(&self, all: bool) -> Result<()> {
        let sql = "DELETE FROM arrival WHERE ?1 OR uid NOT IN (SELECT uid FROM file)";
        self.conn.execute(sql, [all])?;
        Ok(())
    }

    /// How far files in an inbox are, by their uid, with the reason if they are unclear.
    pub fn inbox(&self) -> Result<HashMap<i64, (Stage, String)>> {
        let mut q = self.conn.prepare("SELECT uid, stage, note FROM inbox")?;
        let rows = q.query_map([], |r| {
            Ok((r.get(0)?, (Stage::from_number(r.get(1)?), r.get(2)?)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_inbox(&mut self, files: &[(i64, &str)], stage: Stage) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut q = tx.prepare(
                "INSERT INTO inbox (uid, stage, note) VALUES (?1, ?2, ?3)
                 ON CONFLICT (uid) DO UPDATE SET stage = ?2, note = ?3",
            )?;
            for (uid, note) in files {
                q.execute(params![uid, stage as i64, note])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// They begin anew.
    pub fn forget_inbox(&mut self, uids: &[i64]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for uid in uids {
            tx.execute("DELETE FROM inbox WHERE uid = ?1", [uid])?;
        }
        Ok(tx.commit()?)
    }

    /// Files that were on their way out of an inbox when groovelint was stopped: they
    /// begin again, instead of looking like put back by somebody.
    pub fn resume_inbox(&self) -> Result<usize> {
        let mut q = self.conn.prepare(
            "SELECT f.uid, c.id FROM change c JOIN run r ON r.id = c.run_id
             JOIN library l ON l.path = c.library
             JOIN file f ON f.library_id = l.id AND f.path = c.path
             JOIN inbox i ON i.uid = f.uid
             WHERE c.status = 'planned' AND r.started != 0 AND i.stage = ?1",
        )?;
        let all = q.query_map([Stage::Done as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let all: Vec<(i64, i64)> = all.collect::<rusqlite::Result<_>>()?;
        for (uid, change) in &all {
            self.conn
                .execute("DELETE FROM inbox WHERE uid = ?1", [uid])?;
            let sql = "UPDATE change SET status = 'skipped', message = ?2 WHERE id = ?1";
            let why = t!("interrupted, state checked afterwards");
            self.conn.execute(sql, params![change, why])?;
        }
        Ok(all.len())
    }

    /// Forgets those whose files are gone.
    pub fn clean_inbox(&self) -> Result<()> {
        let sql = "DELETE FROM inbox WHERE uid NOT IN (SELECT uid FROM file)";
        self.conn.execute(sql, [])?;
        Ok(())
    }

    /// Results by library, folder and title of the album.
    pub fn match_results(&self) -> Result<HashMap<(i64, String, String), MatchResult>> {
        // a preview that was thrown away is no answer
        let sql = "SELECT library_id, folder, album, release, about, score, sure, editions, run,
                     EXISTS (SELECT 1 FROM change WHERE run_id = run AND status = 'done'),
                     EXISTS (SELECT 1 FROM run WHERE id = match_result.run AND started = 0)
                   FROM match_result";
        let mut q = self.conn.prepare(sql)?;
        let rows = q.query_map([], |r| {
            let result = MatchResult {
                release: r.get(3)?,
                about: r.get(4)?,
                score: r.get(5)?,
                sure: r.get(6)?,
                editions: r.get(7)?,
                run: r.get(8)?,
                applied: r.get(9)?,
                planned: r.get(10)?,
            };
            Ok(((r.get(0)?, r.get(1)?, r.get(2)?), result))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Keeps the preview that there may be.
    pub fn save_match(
        &self,
        library: i64,
        folder: &str,
        album: &str,
        m: &MatchResult,
    ) -> Result<()> {
        let sql = "INSERT INTO match_result VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                   ON CONFLICT DO UPDATE SET release = excluded.release, about = excluded.about,
                     score = excluded.score, sure = excluded.sure, editions = excluded.editions,
                     run = iif(excluded.run = 0, run, excluded.run)";
        let mut q = self.conn.prepare_cached(sql)?;
        q.execute(params![
            library, folder, album, m.release, m.about, m.score, m.sure, m.editions, m.run
        ])?;
        Ok(())
    }

    /// Releases and albums that somebody rejected for most of these files.
    pub fn rejected(&self, uids: &[i64]) -> Result<Vec<String>> {
        let mut q = self
            .conn
            .prepare_cached("SELECT id FROM match_rejected WHERE uid = ?1")?;
        let mut count: HashMap<String, usize> = HashMap::new();
        for uid in uids.iter().filter(|u| **u != 0) {
            for id in q.query_map([uid], |r| r.get::<_, String>(0))? {
                *count.entry(id?).or_default() += 1;
            }
        }
        let mut out: Vec<String> = count
            .into_iter()
            .filter(|(_, n)| n * 2 > uids.len())
            .map(|(id, _)| id)
            .collect();
        out.sort();
        Ok(out)
    }

    /// Remembers or, with `not`, forgets that this is the wrong one for these files.
    pub fn reject(&mut self, uids: &[i64], id: &str, not: bool) -> Result<()> {
        let tx = self.conn.transaction()?;
        for uid in uids.iter().filter(|u| **u != 0) {
            tx.execute(
                match not {
                    true => "DELETE FROM match_rejected WHERE uid = ?1 AND id = ?2",
                    false => "INSERT OR IGNORE INTO match_rejected VALUES (?1, ?2)",
                },
                params![uid, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Since when files are known, and their uid.
    pub fn origins(&self, library: i64) -> Result<HashMap<PathBuf, (i64, i64)>> {
        let sql = "SELECT path, added, uid FROM file WHERE library_id = ?1";
        let mut q = self.conn.prepare(sql)?;
        let rows = q.query_map([library], |r| Ok((path(r, 0)?, (r.get(1)?, r.get(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn stamps(&self, library: i64) -> Result<HashMap<PathBuf, Stamp>> {
        self.stamps_of("file", library)
    }

    /// Files whose tags could not be read the last time.
    pub fn unreadable(&self, library: i64) -> Result<HashSet<PathBuf>> {
        let sql = "SELECT path FROM file WHERE library_id = ?1 AND error IS NOT NULL";
        let mut q = self.conn.prepare(sql)?;
        let rows = q.query_map([library], |r| path(r, 0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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

    /// `origin`: since when a file is known that is not in the database yet, and its
    /// uid if it is one that has been moved.
    pub fn save(
        &mut self,
        library: i64,
        batch: &[(&Entry, std::result::Result<Track, String>)],
        origin: impl Fn(&Entry) -> (i64, Option<i64>),
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (entry, track) in batch {
            save_file(&tx, library, entry, track, origin(entry))?;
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

    /// A file or cover is somewhere else now, with everything known about it.
    pub fn move_file(&mut self, library: i64, from: &Path, to: &Path, stamp: Stamp) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.prepare_cached("UPDATE cue SET file = ?3 WHERE library_id = ?1 AND file = ?2")?
            .execute(params![library, blob(from), blob(to)])?;
        for table in ["file", "cover", "cue"] {
            tx.prepare_cached(&format!(
                "UPDATE OR REPLACE {table} SET path = ?3, size = ?4, mtime_ns = ?5, ctime_ns = ?6
                 WHERE library_id = ?1 AND path = ?2"
            ))?
            .execute(params![
                library,
                blob(from),
                blob(to),
                stamp.size,
                stamp.mtime_ns,
                stamp.ctime_ns
            ])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The largest cover file in exactly this folder.
    pub fn cover_in(&self, library: i64, folder: &Path) -> Result<Option<PathBuf>> {
        let start = range(folder).0.len();
        let covers = self.covers_below(library, folder)?.into_iter();
        let here = covers.filter(|c| !blob(&c.path)[start..].contains(&b'/'));
        Ok(here.max_by_key(|c| c.pixels).map(|c| c.path))
    }

    /// Something to show for a folder: its cover file, one further below, or the first
    /// file with an embedded picture (`true`).
    pub fn picture_for(&self, library: i64, folder: &Path) -> Result<Option<(PathBuf, bool)>> {
        if let Some(path) = self.cover_in(library, folder)? {
            return Ok(Some((path, false)));
        }
        if let Some(c) = self.covers_below(library, folder)?.into_iter().next() {
            return Ok(Some((c.path, false)));
        }
        let (from, to) = range(folder);
        let mut q = self.conn.prepare_cached(
            "SELECT path FROM file WHERE library_id = ?1 AND path >= ?2 AND path < ?3
             AND embedded_pictures > 0 ORDER BY path LIMIT 1",
        )?;
        let found = q.query_row(params![library, from, to], |r| path(r, 0));
        Ok(found.optional()?.map(|p| (p, true)))
    }

    /// A file of this album, if possible with a picture.
    pub fn file_of_album(&self, album: &str) -> Result<Option<(i64, PathBuf)>> {
        let mut q = self.conn.prepare_cached(
            "SELECT library_id, path FROM file WHERE album = ?1
             ORDER BY embedded_pictures = 0, library_id, path LIMIT 1",
        )?;
        Ok(q.query_row([album], |r| Ok((r.get(0)?, path(r, 1)?)))
            .optional()?)
    }

    fn covers_below(&self, library: i64, folder: &Path) -> Result<Vec<Cover>> {
        let (from, to) = range(folder);
        let mut q = self.conn.prepare_cached(
            "SELECT path, pixels FROM cover WHERE library_id = ?1 AND path >= ?2 AND path < ?3
             ORDER BY path",
        )?;
        let rows = q.query_map(params![library, from, to], |r| {
            Ok(Cover {
                path: path(r, 0)?,
                pixels: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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

    /// Reads new and changed cue sheets with `read`, drops vanished ones except below
    /// `keep`, and finds the file of each among `audio`.
    pub fn sync_cues(
        &mut self,
        library: i64,
        found: &[Entry],
        audio: &[Entry],
        read: impl Fn(&Path) -> Sheet,
        read_embedded: impl Fn(&Path) -> Option<Sheet>,
        keep: impl Fn(&Path) -> bool,
    ) -> Result<()> {
        let known = self.stamps_of("cue", library)?;
        if known.is_empty() && found.is_empty() && audio.is_empty() {
            return Ok(());
        }
        let mut new: Vec<(&Entry, Sheet)> = found
            .iter()
            .filter(|e| known.get(&e.path) != Some(&e.stamp))
            .map(|e| (e, read(&e.path)))
            .collect();
        let mut found_paths: HashSet<PathBuf> = found.iter().map(|e| e.path.clone()).collect();
        for e in audio {
            if known.get(&e.path) == Some(&e.stamp) {
                // An unchanged audio path with a cue row is a cached embedded sheet.
                found_paths.insert(e.path.clone());
            } else if let Some(sheet) = read_embedded(&e.path) {
                found_paths.insert(e.path.clone());
                new.push((e, sheet));
            }
        }
        let mut folders: HashMap<&Path, Vec<&Path>> = HashMap::new();
        for e in audio {
            let folder = e.path.parent().unwrap_or(Path::new(""));
            folders.entry(folder).or_default().push(&e.path);
        }
        let tx = self.conn.transaction()?;
        for (e, sheet) in new {
            let data = serde_json::to_string(&sheet).unwrap_or_default();
            tx.prepare_cached("INSERT OR REPLACE INTO cue VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL)")?
                .execute(params![
                    library,
                    blob(&e.path),
                    e.stamp.size,
                    e.stamp.mtime_ns,
                    e.stamp.ctime_ns,
                    data
                ])?;
        }
        for p in known
            .keys()
            .filter(|p| !found_paths.contains(*p) && !keep(p))
        {
            tx.prepare_cached("DELETE FROM cue WHERE library_id = ?1 AND path = ?2")?
                .execute(params![library, blob(p)])?;
        }
        let mut sheets: Vec<Sheet> = Vec::new();
        {
            let sql = "SELECT path, data FROM cue WHERE library_id = ?1 ORDER BY path";
            let mut q = tx.prepare_cached(sql)?;
            let mut rows = q.query([library])?;
            while let Some(r) = rows.next()? {
                let data: String = r.get(1)?;
                let sheet: Sheet = serde_json::from_str(&data).unwrap_or_default();
                sheets.push(Sheet {
                    path: path(r, 0)?,
                    ..sheet
                });
            }
        }
        // of several sheets for one file, the one that names it is the best
        let near = |dir: &Path| folders.get(dir).cloned().unwrap_or_default();
        let mut best: HashMap<&Path, &Sheet> = HashMap::new();
        for s in sheets.iter().filter(|s| s.is_image()) {
            if let Some(file) = s.find(near) {
                let old = best.entry(file).or_insert(s);
                if s.is_right(file) && !old.is_right(file) {
                    *old = s;
                }
            }
        }
        let mut of: HashMap<&Path, &Path> = HashMap::new();
        of.extend(best.into_iter().map(|(file, s)| (s.path.as_path(), file)));
        for s in &sheets {
            let file = of.get(s.path.as_path()).map(|f| blob(f));
            let sql = "UPDATE cue SET file = ?3
                       WHERE library_id = ?1 AND path = ?2 AND file IS NOT ?3";
            tx.prepare_cached(sql)?
                .execute(params![library, blob(&s.path), file])?;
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
        let (from, to) = range(folder);
        let mut q = self.conn.prepare(&format!(
            "SELECT {FILE_COLUMNS} FROM file
             WHERE library_id = ?1 AND path >= ?2 AND path < ?3 ORDER BY path"
        ))?;
        let rows = q.query_map(params![library, from, to], file)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Some of the files in `folder` and its subfolders, and how many there are.
    pub fn files_page(
        &self,
        library: i64,
        folder: &Path,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<File>, usize)> {
        let (from, to) = range(folder);
        let below = "FROM file WHERE library_id = ?1 AND path >= ?2 AND path < ?3";
        let sql = format!("SELECT count(*) {below}");
        let total: i64 = self
            .conn
            .query_row(&sql, params![library, from, to], |r| r.get(0))?;
        let sql = format!("SELECT {FILE_COLUMNS} {below} ORDER BY path LIMIT ?4 OFFSET ?5");
        let mut q = self.conn.prepare(&sql)?;
        let rows = q.query_map(
            params![
                library,
                from,
                to,
                limit as i64,
                offset.min(i64::MAX as usize) as i64
            ],
            file,
        )?;
        let files = rows.collect::<rusqlite::Result<_>>()?;
        Ok((files, usize::try_from(total).unwrap_or(0)))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{self, Field};
    use crate::{apply, scan};
    use std::collections::BTreeSet;

    /// Databases as every older version has made them.
    const OLD: [&str; 11] = [
        include_str!("../testdata/schema-1.sql"),
        include_str!("../testdata/schema-2.sql"),
        include_str!("../testdata/schema-3.sql"),
        include_str!("../testdata/schema-4.sql"),
        include_str!("../testdata/schema-5.sql"),
        include_str!("../testdata/schema-6.sql"),
        include_str!("../testdata/schema-7.sql"),
        include_str!("../testdata/schema-8.sql"),
        include_str!("../testdata/schema-9.sql"),
        include_str!("../testdata/schema-10.sql"),
        include_str!("../testdata/schema-11.sql"),
    ];

    /// Tables and columns, in any order.
    fn shape(db: &Db) -> BTreeSet<String> {
        let sql = "SELECT m.name || '.' || c.name || ' ' || c.type || ' ' || c.\"notnull\"
             || ' ' || c.pk || ' ' || ifnull(c.dflt_value, '-')
             FROM sqlite_master m, pragma_table_info(m.name) c
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%'";
        let mut q = db.conn.prepare(sql).unwrap();
        let rows = q.query_map([], |r| r.get(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    #[test]
    fn databases_of_all_versions() {
        let wanted = shape(&Db::in_memory().unwrap());
        for (i, sql) in OLD.iter().enumerate() {
            let version = i as i64 + 1;
            let dir = tempfile::tempdir().unwrap();
            let music = dir.path().canonicalize().unwrap().join("music");
            std::fs::create_dir_all(music.join("A")).unwrap();
            let file = music.join("A/a.flac");
            let sound = include_bytes!("../../testlib/fixtures/silence.flac");
            std::fs::write(&file, sound).unwrap();
            let rock = [(Field::Genre, vec!["Rock".to_owned()])].into();
            edit::write(&file, 1, &rock).unwrap();
            let path = dir.path().join("g.db");
            let old = Connection::open(&path).unwrap();
            let sql = sql.replace("/music", music.to_str().unwrap());
            old.execute_batch(&sql).unwrap();
            drop(old);

            let mut db = Db::open(&path).unwrap_or_else(|e| panic!("{version}: {e}"));
            assert_eq!(shape(&db), wanted, "from version {version}");
            db.healthy().unwrap();
            let library = db.libraries().unwrap().remove(0);
            assert_eq!((library.id, &library.path), (7, &music));
            let known = db.file(7, Path::new("A/a.flac")).unwrap();
            // the first two versions only had what a scan finds again
            assert_eq!(known.is_some(), version > 2, "{version}");
            if let Some(f) = &known {
                assert!(f.uid != 0, "{version}");
                assert_eq!(f.track.as_ref().unwrap().title.as_deref(), Some("One"));
            }
            let found = scan::scan(&mut db, &library, false, |_, _| {}).unwrap();
            assert_eq!((found.files, found.read), (1, 1), "{version}");
            let now = db.file(7, Path::new("A/a.flac")).unwrap().unwrap();
            if let Some(f) = known {
                assert_eq!(f.uid, now.uid, "{version}: still the same file");
                assert!(found.new.is_empty(), "{version}: nothing is new");
            }

            // what was changed years ago can still be undone
            let runs = db.runs(0, 10).unwrap();
            assert_eq!(runs.len(), usize::from(version > 2), "{version}");
            if version > 2 {
                let done = apply::undo(&mut db, 3, None, |_| true, |_, _| {}).unwrap();
                assert_eq!((done.done, done.failed), (1, 0), "{version}");
                let genre = edit::read(&file, [Field::Genre].into_iter()).unwrap();
                assert_eq!(genre[&Field::Genre], ["Hard Rock"], "{version}");
            }
            // and a second start changes nothing
            drop(db);
            assert_eq!(shape(&Db::open(&path).unwrap()), wanted);
        }
    }

    /// The file has not changed, but groovelint can do more.
    #[test]
    fn unreadable_files_get_another_chance() {
        let dir = tempfile::tempdir().unwrap();
        let sound = include_bytes!("../../testlib/fixtures/silence.flac");
        std::fs::write(dir.path().join("a.flac"), sound).unwrap();
        std::fs::write(dir.path().join("b.flac"), "broken").unwrap();
        let mut db = Db::in_memory().unwrap();
        let library = db.add_library(dir.path()).unwrap();
        scan::scan(&mut db, &library, false, |_, _| {}).unwrap();
        db.conn.execute("UPDATE file SET error = 'x'", []).unwrap();
        let again = scan::scan(&mut db, &library, false, |_, _| {}).unwrap();
        assert_eq!(again.read, 1, "only the one that can be read now");
        let bad = db.unreadable(library.id).unwrap();
        assert_eq!(bad, [PathBuf::from("b.flac")].into());
    }

    #[test]
    fn a_database_from_the_future() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("g.db");
        let db = Connection::open(&path).unwrap();
        db.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        drop(db);
        assert!(Db::open(&path).is_err());
        let db = Connection::open(&path).unwrap();
        let sql = "SELECT count(*) FROM sqlite_master";
        let tables: i64 = db.query_row(sql, [], |r| r.get(0)).unwrap();
        assert_eq!(tables, 0, "nothing was touched");
    }
}
