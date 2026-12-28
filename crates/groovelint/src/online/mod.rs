//! Information from the internet about what is in the library: MusicBrainz and
//! Wikipedia. Everything is kept, and asked for again after some time.

pub(crate) mod client;
pub mod countries;
pub mod covers;
pub mod matching;
pub mod musicbrainz;
pub mod sound;
mod wiki;

use crate::server::lock;
use client::Client;
use groovelint_core::album::key;
use groovelint_core::config::Online;
use groovelint_core::t;
use musicbrainz as mb;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wiki::Wiki;

const DAY: u64 = 24 * 3600;
/// Groups of one artist: 300.
const PAGES: usize = 3;
/// Artists of the same name that are looked at more closely.
const COMPARED: usize = 4;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Text {
    pub text: String,
    /// Where it comes from.
    pub page: String,
    pub title: String,
    pub language: String,
    pub picture: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub extra: String,
    pub date: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub about: String,
    pub area: String,
    pub begin_area: String,
    /// Such as "GB".
    pub country: String,
    pub begin: String,
    pub end: String,
    pub ended: bool,
    pub genres: Vec<String>,
    /// Name and years.
    pub members: Vec<(String, String)>,
    pub related: Vec<(String, String)>,
    pub links: Vec<(String, String)>,
    pub groups: Vec<Group>,
    pub text: Option<Text>,
    /// Why there is no text, if Wikipedia did not answer.
    pub trouble: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Track {
    pub number: String,
    pub title: String,
    pub length_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub kind: String,
    pub extra: String,
    pub date: String,
    pub genres: Vec<String>,
    pub links: Vec<(String, String)>,
    /// Label and catalogue number.
    pub labels: Vec<(String, String)>,
    pub country: String,
    pub format: String,
    pub releases: usize,
    pub tracks: Vec<Track>,
    pub text: Option<Text>,
    /// Why there is no text, if Wikipedia did not answer.
    pub trouble: Option<String>,
}

/// Somebody or something that could be meant.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub about: String,
    pub country: String,
    pub aliases: Vec<String>,
    /// No live recording, compilation or the like.
    pub main: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Found<T> {
    Hit(T),
    /// Somebody has to say which one.
    Choose(Vec<Candidate>),
    Nothing,
}

#[derive(Default)]
struct About {
    text: Option<Text>,
    picture: Option<Vec<u8>>,
    trouble: Option<String>,
}

/// What is known about an album in the library.
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub title: String,
    pub artist: String,
    /// From the tags.
    pub release: Option<String>,
}

/// Looking for the covers of all albums without one.
#[derive(Debug, Clone, Default)]
pub struct CoversJob {
    pub progress: Progress,
    pub found: usize,
    /// The preview with what has been found.
    pub run: Option<i64>,
}

/// Recognizing files by their sound.
#[derive(Debug, Clone, Default)]
pub struct SoundJob {
    pub progress: Progress,
    /// Library and folder.
    pub place: (i64, String),
    /// Files whose sound cannot be read, and why.
    pub skipped: Vec<(String, String)>,
}

/// What is in the cache about something, and from when.
#[derive(Debug, Clone)]
pub struct State {
    pub made: i64,
    /// Why it could not be renewed.
    pub error: Option<String>,
}

/// Only for choosing; not shown later.
const TEMPORARY: [&str; 5] = ["covers/", "match/", "new/", "release/", "sound/"];

/// Goes by its age, not by a fixed date.
const BY_AGE: i64 = -1;

/// Looking up the countries of all artists.
#[derive(Debug, Clone, Default)]
pub struct Progress {
    pub running: bool,
    pub stop: bool,
    pub done: usize,
    pub total: usize,
    pub error: Option<String>,
}

/// What is missing because a server did not answer.
fn trouble<T: Serialize>(found: &Found<T>) -> Option<String> {
    let data = serde_json::to_value(found).ok()?;
    data["Hit"]["trouble"].as_str().map(str::to_owned)
}

pub struct Service {
    pub progress: Mutex<Progress>,
    /// Of asking again for everything that is old.
    pub refresh: Mutex<Progress>,
    /// Of looking for covers.
    pub covers_job: Mutex<CoversJob>,
    /// Of comparing all albums.
    pub match_job: Mutex<Progress>,
    /// Of listening to files.
    pub sound_job: Mutex<SoundJob>,
    client: Client,
    /// The last answers of MusicBrainz. Many pages need several of them: if one is missing,
    /// the next try only has to ask for that one.
    recent: Mutex<VecDeque<Recent>>,
    file: PathBuf,
    cache: Mutex<Option<Connection>>,
    /// One question after the other; the second one often finds the answer of the first.
    turn: Mutex<()>,
}

struct Recent {
    url: String,
    at: Instant,
    data: Vec<u8>,
}

const RECENT: Duration = Duration::from_secs(900);
const RECENT_BYTES: usize = 8 << 20;

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.as_ref().map_or(0, Duration::as_secs)
}

/// As in the configuration.
pub fn album_name(artist: &str, title: &str) -> String {
    format!("{artist} / {title}")
}

impl Service {
    /// The cache lies next to the database and may be deleted at any time.
    pub fn new(db_file: &Path) -> Self {
        Self {
            progress: Mutex::default(),
            refresh: Mutex::default(),
            covers_job: Mutex::default(),
            match_job: Mutex::default(),
            sound_job: Mutex::default(),
            client: Client::new(),
            recent: Mutex::default(),
            file: db_file.with_extension("online.db"),
            cache: Mutex::default(),
            turn: Mutex::default(),
        }
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Removes what is outdated. What is shown until somebody refreshes it stays.
    pub fn tidy(&self) -> Result<usize, String> {
        let time = now() as i64;
        self.cache(|c| {
            let answers = c.execute(
                "DELETE FROM answer WHERE until != ?1 AND until < ?2",
                [BY_AGE, time],
            )?;
            let countries = c.execute("DELETE FROM country WHERE until < ?1", [time])?;
            Ok(answers + countries)
        })
    }

    fn cache<T>(&self, work: impl Fn(&Connection) -> rusqlite::Result<T>) -> Result<T, String> {
        let mut cache = lock(&self.cache);
        if cache.is_none() {
            let open = || {
                let c = Connection::open(&self.file)?;
                c.busy_timeout(Duration::from_secs(5))?;
                c.pragma_update(None, "journal_mode", "WAL")?;
                c.pragma_update(None, "synchronous", "NORMAL")?;
                c.pragma_update(None, "temp_store", "MEMORY")?;
                c.execute_batch(
                    "CREATE TABLE IF NOT EXISTS answer (
                        name TEXT PRIMARY KEY, until INTEGER NOT NULL, data TEXT NOT NULL, picture BLOB
                     ) WITHOUT ROWID;
                     CREATE TABLE IF NOT EXISTS country (
                        artist TEXT PRIMARY KEY, code TEXT NOT NULL, until INTEGER NOT NULL
                     ) WITHOUT ROWID",
                )?;
                let columns =
                    "SELECT count(*) FROM pragma_table_info('answer') WHERE name = 'made'";
                if c.query_row(columns, [], |r| r.get::<_, i64>(0))? == 0 {
                    c.execute_batch(
                        "ALTER TABLE answer ADD COLUMN made INTEGER NOT NULL DEFAULT 0;
                         ALTER TABLE answer ADD COLUMN error TEXT;
                         UPDATE answer SET made = until - 30 * 86400;",
                    )?;
                }
                // covers to choose from are of no use any more after some time
                let old = "DELETE FROM answer WHERE until < ?1
                           AND (name LIKE 'covers/%' OR name LIKE 'picture/%'
                             OR name LIKE 'match/%' OR name LIKE 'release/%'
                             OR name LIKE 'sound/%' OR name LIKE 'new/%')";
                c.execute(old, [now() as i64])?;
                Ok(c)
            };
            *cache =
                Some(open().map_err(|e: rusqlite::Error| format!("{}: {e}", self.file.display()))?);
        }
        let c = cache.as_ref().ok_or("no cache")?;
        work(c).map_err(|e| format!("{}: {e}", self.file.display()))
    }

    /// What is in the cache, and whether that is still new enough.
    fn stored<T: for<'a> Deserialize<'a>>(
        &self,
        name: &str,
        days: u32,
    ) -> Result<Option<(Found<T>, bool)>, String> {
        let row: Option<(String, i64, i64)> = self.cache(|c| {
            let sql = "SELECT data, until, made FROM answer WHERE name = ?1";
            c.query_row(sql, [name], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()
        })?;
        let now = now() as i64;
        // from another version: ask again
        Ok(row.and_then(|(data, until, made)| {
            let fresh = match until {
                BY_AGE => days == 0 || made + i64::from(days) * DAY as i64 > now,
                until => until > now,
            };
            Some((serde_json::from_str(&data).ok()?, fresh))
        }))
    }

    fn keep<T: Serialize>(
        &self,
        name: &str,
        found: &Found<T>,
        picture: Option<Vec<u8>>,
    ) -> Result<(), String> {
        let data = serde_json::to_value(found).map_err(|e| e.to_string())?;
        let made = now() as i64;
        let after = |days: u64| made + (days * DAY) as i64;
        let until = match found {
            Found::Hit(_) if data["Hit"]["trouble"].is_string() => after(1),
            // somebody did not answer: only for looking at the page and choosing
            Found::Hit(_) if data["Hit"]["trouble"].get(0).is_some() => made + 600,
            Found::Hit(_) if TEMPORARY.iter().any(|t| name.starts_with(t)) => after(30),
            Found::Hit(_) => BY_AGE,
            _ => after(7),
        };
        let data = data.to_string();
        self.cache(|c| {
            c.execute(
                "INSERT OR REPLACE INTO answer (name, until, data, picture, made)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![name, until, data, picture, made],
            )
        })?;
        Ok(())
    }

    /// Only for something that has been found.
    pub fn state(&self, name: &str) -> Result<Option<State>, String> {
        self.cache(|c| {
            let sql = "SELECT made, error FROM answer WHERE name = ?1 AND data LIKE '{\"Hit\"%'";
            let state = |r: &rusqlite::Row<'_>| {
                Ok(State {
                    made: r.get(0)?,
                    error: r.get(1)?,
                })
            };
            c.query_row(sql, [name], state).optional()
        })
    }

    /// The next one who wants it has to ask again; until then, the old answer stays.
    pub fn expire(&self, name: &str) -> Result<(), String> {
        let known =
            self.cache(|c| c.execute("UPDATE answer SET until = 0 WHERE name = ?1", [name]))?;
        // new information is wanted; if there was none yet, the last try goes on
        if known > 0 {
            lock(&self.recent).clear();
        }
        Ok(())
    }

    /// Kinds and names of everything that is too old, or of `all`; and how much there is.
    pub fn old(
        &self,
        config: &Online,
        all: bool,
    ) -> Result<(Vec<(String, String)>, usize), String> {
        let before = match config.refresh_days {
            0 => 0,
            days => now() as i64 - i64::from(days) * DAY as i64,
        };
        let now = now() as i64;
        let mut out = Vec::new();
        let mut count = 0;
        let rows: Vec<(String, bool)> = self.cache(|c| {
            let sql = "SELECT name, (until = ?1 AND made < ?2) OR (until != ?1 AND until < ?3)
                       FROM answer WHERE data LIKE '{\"Hit\"%' ORDER BY made";
            let mut q = c.prepare(sql)?;
            let rows = q.query_map([BY_AGE, before, now], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect()
        })?;
        for (name, old) in rows {
            let mut parts = name.splitn(3, '/');
            let (Some(kind), Some(language), Some(rest)) =
                (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if matches!(kind, "artist" | "album" | "genre") && language == config.language {
                count += 1;
                if old || all {
                    out.push((kind.to_owned(), rest.to_owned()));
                }
            }
        }
        Ok((out, count))
    }

    pub fn forget(&self, name: &str) -> Result<(), String> {
        self.cache(|c| c.execute("DELETE FROM answer WHERE name = ?1", [name]))
            .map(drop)
    }

    fn keep_country(&self, artist: &str, code: &str) -> Result<(), String> {
        let until = (now() + 180 * DAY) as i64;
        self.cache(|c| {
            c.execute(
                "INSERT OR REPLACE INTO country VALUES (?1, ?2, ?3)",
                params![artist, code, until],
            )
        })
        .map(drop)
    }

    /// The country of each artist that has been looked up; empty if it is unknown.
    pub fn countries(&self) -> Result<HashMap<String, String>, String> {
        self.cache(|c| {
            let mut q = c.prepare("SELECT artist, code FROM country WHERE until > ?1")?;
            let rows = q.query_map([now() as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect()
        })
    }

    pub fn forget_country(&self, artist: &str) -> Result<(), String> {
        self.cache(|c| c.execute("DELETE FROM country WHERE artist = ?1", [artist]))
            .map(drop)
    }

    /// Only the country, which usually takes a single request.
    pub fn look_up_country(
        &self,
        config: &Online,
        artist: &str,
        owned: &[String],
    ) -> Result<(), String> {
        let _turn = lock(&self.turn);
        let code = match config.artists.get(artist) {
            Some(id) if id.is_empty() => String::new(),
            Some(id) => mb::text(&self.ask(config, &format!("artist/{id}"), &[])?, "country"),
            None => match self.choose_artist(config, artist, owned)? {
                Found::Hit(c) => c.country,
                // nobody knows which one it is
                _ => String::new(),
            },
        };
        self.keep_country(artist, &code)
    }

    pub fn picture(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        self.cache(|c| {
            let row = c.query_row("SELECT picture FROM answer WHERE name = ?1", [name], |r| {
                r.get(0)
            });
            row.optional().map(Option::flatten)
        })
    }

    /// From the cache, or by asking. If that fails, an old answer is better than none.
    fn answer<T: Serialize + for<'a> Deserialize<'a>>(
        &self,
        name: &str,
        days: u32,
        ask: impl Fn() -> Result<(Found<T>, Option<Vec<u8>>), String>,
    ) -> Result<Found<T>, String> {
        if let Some((found, true)) = self.stored(name, days)? {
            return Ok(found);
        }
        let _turn = lock(&self.turn);
        let old = match self.stored(name, days)? {
            Some((found, true)) => return Ok(found),
            Some((old @ Found::Hit(_), false)) => Some(old),
            _ => None,
        };
        match (ask(), old) {
            (Ok((found, picture)), old) => {
                // half of it is no improvement if everything was there before
                if let (Some(e), Some(old)) = (trouble(&found), old) {
                    if trouble(&old).is_none() {
                        return self.postpone(name, old, &e);
                    }
                }
                self.keep(name, &found, picture)?;
                Ok(found)
            }
            (Err(e), None) => Err(e),
            (Err(e), Some(old)) => self.postpone(name, old, &e),
        }
    }

    /// The old answer stays for another day.
    fn postpone<T>(&self, name: &str, old: Found<T>, error: &str) -> Result<Found<T>, String> {
        let again = (now() + DAY) as i64;
        let sql = "UPDATE answer SET until = ?2, error = ?3 WHERE name = ?1";
        self.cache(|c| c.execute(sql, params![name, again, error]))?;
        Ok(old)
    }

    fn ask(
        &self,
        config: &Online,
        path: &str,
        pairs: &[(&str, &str)],
    ) -> Result<serde_json::Value, String> {
        let mut q = form_urlencoded::Serializer::new(String::new());
        q.extend_pairs(pairs).append_pair("fmt", "json");
        let server = config.musicbrainz.trim_end_matches('/');
        let url = format!("{server}/ws/2/{path}?{}", q.finish());
        {
            let mut recent = lock(&self.recent);
            recent.retain(|r| r.at.elapsed() < RECENT);
            if let Some(r) = recent.iter().find(|r| r.url == url) {
                return serde_json::from_slice(&r.data).map_err(|e| e.to_string());
            }
        }
        let client::Answer::Data(data) = self.client.get(&url)? else {
            return Ok(serde_json::Value::default());
        };
        let answer = serde_json::from_slice(&data)
            .map_err(|_| t!("{} sent something unexpected", client::host(&url)))?;
        let mut recent = lock(&self.recent);
        let at = Instant::now();
        recent.push_back(Recent { url, at, data });
        let mut size: usize = recent.iter().map(|r| r.data.len()).sum();
        while size > RECENT_BYTES {
            size -= recent.pop_front().map_or(size, |r| r.data.len());
        }
        Ok(answer)
    }

    fn wiki<'a>(&'a self, config: &'a Online) -> Wiki<'a> {
        Wiki {
            client: &self.client,
            language: &config.language,
        }
    }

    /// Text and picture. Without them, the rest is still worth showing.
    fn about(&self, config: &Online, data: &serde_json::Value) -> About {
        let wiki = self.wiki(config);
        let Some(item) = mb::wikidata(data) else {
            return About::default();
        };
        match wiki.about(&item) {
            Ok(text) => About {
                picture: text.as_ref().and_then(|t| wiki.picture(&t.picture)),
                text,
                trouble: None,
            },
            Err(e) => About {
                trouble: Some(e),
                ..About::default()
            },
        }
    }

    fn groups(&self, config: &Online, artist: &str, pages: usize) -> Result<Vec<Group>, String> {
        let mut out = Vec::new();
        for page in 0..pages {
            let offset = (page * 100).to_string();
            let pairs = [("artist", artist), ("limit", "100"), ("offset", &offset)];
            let new = mb::groups(&self.ask(config, "release-group", &pairs)?);
            let full = new.len() == 100;
            out.extend(new);
            if !full {
                break;
            }
        }
        out.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.title.cmp(&b.title)));
        Ok(out)
    }

    /// `owned`: titles of albums and tracks in the library, to tell namesakes apart.
    fn choose_artist(
        &self,
        config: &Online,
        name: &str,
        owned: &[String],
    ) -> Result<Found<Candidate>, String> {
        let q = mb::quoted(name);
        let query = format!("artist:{q} OR alias:{q}");
        let found = self.ask(config, "artist", &[("query", &query), ("limit", "12")])?;
        let all = mb::artist_candidates(&found);
        let wanted = key(name);
        let is =
            |c: &&Candidate| key(&c.name) == wanted || c.aliases.iter().any(|a| key(a) == wanted);
        let mut same: Vec<Candidate> = all.iter().filter(is).cloned().collect();
        // an exact name counts more than an alias
        if same.iter().any(|c| key(&c.name) == wanted) {
            same.retain(|c| key(&c.name) == wanted);
        }
        match same.as_slice() {
            [] if all.is_empty() => return Ok(Found::Nothing),
            [] => return Ok(Found::Choose(all.into_iter().take(5).collect())),
            [one] => return Ok(Found::Hit(one.clone())),
            _ => {}
        }
        let owned: Vec<String> = owned.iter().map(|t| key(t)).collect();
        let mut hits = Vec::new();
        for c in same.iter().take(COMPARED) {
            let theirs = self.groups(config, &c.id, 1)?;
            let common = theirs
                .iter()
                .filter(|g| owned.contains(&key(&g.title)))
                .count();
            hits.push((common, c.clone()));
        }
        hits.sort_by_key(|h| std::cmp::Reverse(h.0));
        if hits[0].0 > hits[1].0 {
            return Ok(Found::Hit(hits.swap_remove(0).1));
        }
        Ok(Found::Choose(same))
    }

    /// What is known already, however old; nobody is asked.
    pub fn known_artist(&self, config: &Online, name: &str) -> Option<Artist> {
        self.known(&cache_name("artist", config, name))
    }

    pub fn known_album(&self, config: &Online, artist: &str, title: &str) -> Option<Album> {
        self.known(&cache_name("album", config, &album_name(artist, title)))
    }

    fn known<T: for<'a> Deserialize<'a>>(&self, name: &str) -> Option<T> {
        match self.stored(name, 0).ok()?? {
            (Found::Hit(t), _) => Some(t),
            _ => None,
        }
    }

    pub fn artist(
        &self,
        config: &Online,
        name: &str,
        owned: &[String],
    ) -> Result<Found<Artist>, String> {
        self.answer(
            &cache_name("artist", config, name),
            config.refresh_days,
            || {
                let id = match config.artists.get(name) {
                    Some(id) if id.is_empty() => return Ok((Found::Nothing, None)),
                    Some(id) => id.clone(),
                    None => match self.choose_artist(config, name, owned)? {
                        Found::Hit(c) => c.id,
                        Found::Choose(c) => return Ok((Found::Choose(c), None)),
                        Found::Nothing => return Ok((Found::Nothing, None)),
                    },
                };
                let found = self.artist_by_id(config, &id)?;
                if let Found::Hit(artist) = &found.0 {
                    self.keep_country(name, &artist.country)?;
                }
                Ok(found)
            },
        )
    }

    fn artist_by_id(
        &self,
        config: &Online,
        id: &str,
    ) -> Result<(Found<Artist>, Option<Vec<u8>>), String> {
        let inc = [("inc", "url-rels artist-rels genres")];
        let data = self.ask(config, &format!("artist/{id}"), &inc)?;
        let mut artist = mb::artist(&data);
        if artist.id.is_empty() {
            return Ok((Found::Nothing, None));
        }
        artist.groups = self.groups(config, &artist.id, PAGES)?;
        let about = self.about(config, &data);
        (artist.text, artist.trouble) = (about.text, about.trouble);
        Ok((Found::Hit(artist), about.picture))
    }

    /// Somebody who is not in the library. That is not kept for ever.
    pub fn new_artist(&self, config: &Online, id: &str) -> Result<Found<Artist>, String> {
        self.answer(&cache_name("new", config, id), config.refresh_days, || {
            self.artist_by_id(config, id)
        })
    }

    /// Artists whose name fits what somebody has typed, the best first.
    pub fn find_artists(&self, config: &Online, words: &str) -> Result<Vec<Candidate>, String> {
        let _turn = lock(&self.turn);
        let pairs = [("query", words), ("dismax", "true"), ("limit", "25")];
        let found = self.ask(config, "artist", &pairs)?;
        Ok(mb::artist_candidates(&found))
    }

    fn choose_album(&self, config: &Online, known: &Known) -> Result<Found<String>, String> {
        if let Some(id) = known.release.as_deref().and_then(mb::id) {
            let r = self.ask(
                config,
                &format!("release/{id}"),
                &[("inc", "release-groups")],
            )?;
            let group = mb::text(&r["release-group"], "id");
            if !group.is_empty() {
                return Ok(Found::Hit(group));
            }
        }
        // "Aura (Deluxe Edition)" is the same album
        let short = known.title.split(" (").next().unwrap_or_default();
        let short = short.split(" [").next().unwrap_or(short).to_owned();
        let mut titles = vec![known.title.clone()];
        if short != known.title && !short.trim().is_empty() {
            titles.push(short);
        }
        let mut others = Vec::new();
        for title in &titles {
            let mut query = format!("releasegroup:{}", mb::quoted(title));
            if !known.artist.is_empty() {
                query += &format!(" AND artist:{}", mb::quoted(&known.artist));
            }
            let found = self.ask(
                config,
                "release-group",
                &[("query", &query), ("limit", "12")],
            )?;
            let all = mb::album_candidates(&found);
            let same = all.iter().filter(|(c, artist)| {
                key(&c.name) == key(title)
                    && (known.artist.is_empty() || key(artist).contains(&key(&known.artist)))
            });
            let mut same: Vec<Candidate> = same.map(|(c, _)| c.clone()).collect();
            if same.iter().any(|c| c.main) {
                same.retain(|c| c.main);
            }
            match same.as_slice() {
                [one] => return Ok(Found::Hit(one.id.clone())),
                [] => others.extend(all.into_iter().map(|(c, _)| c).take(5)),
                _ => return Ok(Found::Choose(same)),
            }
        }
        Ok(match others.is_empty() {
            true => Found::Nothing,
            false => Found::Choose(others),
        })
    }

    pub fn album(&self, config: &Online, known: &Known) -> Result<Found<Album>, String> {
        let name = album_name(&known.artist, &known.title);
        self.answer(
            &cache_name("album", config, &name),
            config.refresh_days,
            || {
                let id = match config.albums.get(&name) {
                    Some(id) if id.is_empty() => return Ok((Found::Nothing, None)),
                    Some(id) => id.clone(),
                    None => match self.choose_album(config, known)? {
                        Found::Hit(id) => id,
                        Found::Choose(c) => return Ok((Found::Choose(c), None)),
                        Found::Nothing => return Ok((Found::Nothing, None)),
                    },
                };
                let inc = [("inc", "artist-credits releases url-rels genres")];
                let data = self.ask(config, &format!("release-group/{id}"), &inc)?;
                let mut album = mb::album(&data);
                if album.id.is_empty() {
                    return Ok((Found::Nothing, None));
                }
                // the tags may name the very release
                let own = known.release.as_deref().and_then(mb::id);
                if let Some(release) = own.or_else(|| mb::first_release(&data)) {
                    let inc = [("inc", "labels recordings")];
                    let r = self.ask(config, &format!("release/{release}"), &inc)?;
                    mb::add_release(&mut album, &r);
                }
                let about = self.about(config, &data);
                (album.text, album.trouble) = (about.text, about.trouble);
                Ok((Found::Hit(album), None))
            },
        )
    }

    /// From the cache if it is not too old, without asking anybody.
    pub fn fresh_album(&self, config: &Online, known: &Known) -> Option<Found<Album>> {
        let name = album_name(&known.artist, &known.title);
        let name = cache_name("album", config, &name);
        let stored = self.stored(&name, config.refresh_days).ok()?;
        stored.and_then(|(found, fresh)| fresh.then_some(found))
    }

    pub fn genre(&self, config: &Online, name: &str) -> Result<Found<Text>, String> {
        self.answer(
            &cache_name("genre", config, name),
            config.refresh_days,
            || {
                Ok(match self.wiki(config).genre(name)? {
                    Some(t) => (Found::Hit(t), None),
                    None => (Found::Nothing, None),
                })
            },
        )
    }
}

/// Texts differ by language, so the answers do as well.
pub fn cache_name(kind: &str, config: &Online, name: &str) -> String {
    format!("{kind}/{}/{name}", config.language)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_and_queries() {
        let id = "5b11f4ce-a62d-471e-81fc-a69a8278c7da";
        assert_eq!(mb::id(id).as_deref(), Some(id));
        let url = format!("https://musicbrainz.org/artist/{id}/?x=1");
        assert_eq!(mb::id(&url), None);
        let url = format!(" https://musicbrainz.org/artist/{}?x#y ", id.to_uppercase());
        assert_eq!(mb::id(&url).as_deref(), Some(id));
        assert_eq!(mb::id("../../etc"), None);
        assert_eq!(mb::quoted(r#"a"b\c"#), r#""a\"b\\c""#);
    }

    #[test]
    fn strange_answers_do_no_harm() {
        for v in [
            json!(null),
            json!([]),
            json!({"relations": 5, "life-span": [], "genres": {}}),
        ] {
            assert!(mb::artist(&v).id.is_empty());
            assert!(mb::album(&v).id.is_empty());
            assert!(mb::groups(&v).is_empty() && mb::artist_candidates(&v).is_empty());
            assert!(mb::first_release(&v).is_none() && mb::wikidata(&v).is_none());
            mb::add_release(&mut Album::default(), &v);
        }
        let url = |t: &str, u: &str| json!({"type": t, "url": {"resource": u}});
        let v = json!({"relations": [
            url("official homepage", "javascript:alert(1)"),
            url("purchase for download", "https://a.bandcamp.com/x"),
            url("discogs", "https://notdiscogs.com/"),
            url("wikidata", "https://www.wikidata.org/wiki/Q1&x=1"),
        ]});
        let a = mb::artist(&v);
        assert_eq!(
            a.links,
            [
                ("Bandcamp".into(), "https://a.bandcamp.com/x".into()),
                (
                    "Wikidata".into(),
                    "https://www.wikidata.org/wiki/Q1&x=1".into()
                )
            ]
        );
        assert_eq!(mb::wikidata(&v), None);
    }
}
