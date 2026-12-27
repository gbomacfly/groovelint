//! Numbers about the collection.

use crate::album::key;
use crate::db::{Db, File, Result};
use crate::genre;
use crate::journal::Status;
use crate::listen::{Key, Notation};

use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

const DAY: i64 = 86_400;
/// How many of the long lists are kept.
const MOST: usize = 30;

/// How the collection was, one line for a day.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS history (
    day INTEGER PRIMARY KEY,
    tracks INTEGER NOT NULL,
    ms INTEGER NOT NULL,
    bytes INTEGER NOT NULL,
    problems INTEGER NOT NULL
);";

/// What all numbers are about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Sum {
    pub tracks: usize,
    /// Playing time.
    pub ms: i64,
    pub bytes: u64,
}

impl Sum {
    fn add(&mut self, f: &File) {
        self.tracks += 1;
        self.ms += length(f);
        self.bytes += f.size.max(0) as u64;
    }
}

/// A line of a list or a column of a chart.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Count {
    pub name: String,
    /// Of a range: at least this much and less than `to`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<f64>,
    #[serde(flatten)]
    pub sum: Sum,
}

/// A file that stands out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Record {
    pub library: i64,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    /// Milliseconds, bytes, BPM, a year or seconds since 1970.
    pub value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Extreme {
    Longest,
    Shortest,
    Largest,
    Smallest,
    Fastest,
    Slowest,
    Oldest,
    Newest,
    FirstAdded,
    LastAdded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Genre,
    Year,
    TrackNumber,
    Cover,
    Bpm,
    Key,
    MusicBrainz,
}

#[derive(Debug, Default, Serialize)]
pub struct Stats {
    pub total: Sum,
    /// Files whose tags cannot be read; they only count for the size.
    pub unreadable: usize,
    pub artists: usize,
    pub albums: usize,
    /// Tracks without an album.
    pub loose: usize,
    pub genres: usize,
    /// In types that lose nothing.
    pub lossless: usize,
    /// In kbit/s, with covers and tags.
    pub bitrate: u32,
    pub by_genre: Vec<Count>,
    pub by_artist: Vec<Count>,
    pub by_album: Vec<Count>,
    pub by_type: Vec<Count>,
    pub by_folder: Vec<Count>,
    pub by_year: Vec<Count>,
    pub by_decade: Vec<Count>,
    pub by_length: Vec<Count>,
    /// Without those that lose nothing.
    pub by_bitrate: Vec<Count>,
    pub by_bpm: Vec<Count>,
    /// As on the Camelot wheel: 1A, 1B, 2A ...
    pub by_key: Vec<Count>,
    /// Since when files are known; for those of the first scan, the date of the file.
    pub by_month: Vec<Count>,
    /// How many tracks have it.
    pub filled: BTreeMap<Part, usize>,
    pub extremes: BTreeMap<Extreme, Record>,
    /// Tracks by the key of their artist, to be joined with the countries.
    #[serde(skip)]
    pub artist_keys: HashMap<String, Sum>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Day {
    /// Seconds since 1970, at its beginning.
    pub time: i64,
    #[serde(flatten)]
    pub sum: Sum,
    pub problems: usize,
}

/// What groovelint has done.
#[derive(Debug, Default, Serialize)]
pub struct Work {
    pub changes: usize,
    pub files: usize,
    pub undone: usize,
    /// Changed files by month.
    pub by_month: Vec<Count>,
}

fn length(f: &File) -> i64 {
    f.track.as_ref().map_or(0, |t| t.duration_ms.max(0))
}

/// Year and month of a day since 1970, after Howard Hinnant's `civil_from_days`.
fn month_of(time: i64) -> (i64, i64) {
    let z = time.div_euclid(DAY) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month)
}

/// The first second of a month.
fn start_of((year, month): (i64, i64)) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) * DAY
}

/// Every month between the first and the last one, also the empty ones.
fn months(found: &BTreeMap<(i64, i64), Sum>) -> Vec<Count> {
    let (Some((first, _)), Some((last, _))) = (found.first_key_value(), found.last_key_value())
    else {
        return Vec::new();
    };
    let next = |(y, m): (i64, i64)| if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let mut out = Vec::new();
    let mut at = *first;
    while at <= *last {
        out.push(Count {
            name: format!("{:04}-{:02}", at.0, at.1),
            from: Some(start_of(at) as f64),
            to: Some(start_of(next(at)) as f64),
            sum: found.get(&at).copied().unwrap_or_default(),
        });
        at = next(at);
    }
    out
}

/// Different spellings count as one, under the most frequent name.
#[derive(Default)]
struct Names(HashMap<String, (Sum, HashMap<String, usize>)>);

impl Names {
    fn add(&mut self, id: String, name: &str, f: &File) {
        let (sum, names) = self.0.entry(id).or_default();
        sum.add(f);
        match names.get_mut(name) {
            Some(n) => *n += 1,
            None => drop(names.insert(name.to_owned(), 1)),
        }
    }

    fn all(self) -> Vec<Count> {
        let one = |(sum, names): (Sum, HashMap<String, usize>)| {
            let best = names
                .into_iter()
                .max_by(|a, b| (a.1, &b.0).cmp(&(b.1, &a.0)));
            Count {
                name: best.map(|(n, _)| n).unwrap_or_default(),
                from: None,
                to: None,
                sum,
            }
        };
        self.0.into_values().map(one).collect()
    }
}

/// Which of the three numbers orders the lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    #[default]
    Tracks,
    Time,
    Size,
}

impl By {
    pub fn of(self, s: &Sum) -> u64 {
        match self {
            Self::Tracks => s.tracks as u64,
            Self::Time => s.ms.max(0) as u64,
            Self::Size => s.bytes,
        }
    }

    fn largest(self, mut all: Vec<Count>) -> Vec<Count> {
        all.sort_by(|a, b| {
            let order = self.of(&b.sum).cmp(&self.of(&a.sum));
            order.then_with(|| a.name.cmp(&b.name))
        });
        all.truncate(MOST);
        all
    }
}

/// Ranges between these limits; the last one has no end.
struct Ranges(Vec<Count>);

impl Ranges {
    fn new(limits: &[f64]) -> Self {
        let ends = limits.iter().skip(1).copied().map(Some).chain([None]);
        let all = limits.iter().zip(ends).map(|(from, to)| Count {
            name: match to {
                Some(to) => format!("{from}–{to}"),
                None => format!("{from}+"),
            },
            from: Some(*from),
            to,
            sum: Sum::default(),
        });
        Self(all.collect())
    }

    fn add(&mut self, value: f64, f: &File) {
        let fits = |c: &&mut Count| c.from.is_some_and(|a| value >= a);
        if let Some(c) = self.0.iter_mut().rev().find(fits) {
            c.sum.add(f);
        }
    }

    /// Without the empty ones before the first and after the last.
    fn trimmed(mut self) -> Vec<Count> {
        let used = |c: &Count| c.sum.tracks > 0;
        let end = self.0.iter().rposition(used).map_or(0, |i| i + 1);
        self.0.truncate(end);
        let start = self.0.iter().position(used).unwrap_or(0);
        self.0.split_off(start)
    }
}

pub fn year_of(date: Option<&str>) -> Option<i64> {
    let year = date?.trim().get(..4)?.parse().ok()?;
    // years like 0001 are mistakes
    (1000..=2999).contains(&year).then_some(year)
}

fn bpm_of(text: Option<&str>) -> Option<f64> {
    let bpm: f64 = text?.trim().replace(',', ".").parse().ok()?;
    (bpm > 0.0 && bpm < 1000.0).then_some(bpm)
}

/// As the rules of smart playlists compare, so that a link shows as many as were counted.
fn same(name: &str) -> String {
    name.trim().to_lowercase()
}

const LOSSLESS: [&str; 8] = ["wav", "aif", "aiff", "flac", "ape", "wv", "dsf", "dff"];

/// Everything about these files. `genre`: only those that have it.
pub fn stats(files: &[(i64, File)], genre: &str, by: By) -> Stats {
    let wanted = same(genre);
    let has = |f: &File| {
        let all = f.track.as_ref().ok().and_then(|t| t.genre.as_deref());
        genre.is_empty() || genre::split(all).any(|g| same(g) == wanted)
    };
    let mut out = Stats::default();
    let (mut genres, mut artists, mut albums) = <(Names, Names, Names)>::default();
    let (mut types, mut folders) = <(Names, Names)>::default();
    let mut years: BTreeMap<i64, Sum> = BTreeMap::new();
    let mut added: BTreeMap<(i64, i64), Sum> = BTreeMap::new();
    let mut lengths = Ranges::new(&[0., 1., 2., 3., 4., 5., 6., 7., 8., 10., 15., 30., 60.]);
    let mut rates = Ranges::new(&[0., 96., 128., 160., 192., 224., 256., 288., 320.]);
    let steps: Vec<f64> = std::iter::once(0.)
        .chain((12..=40).map(|n| f64::from(n) * 5.))
        .collect();
    let mut tempos = Ranges::new(&steps);
    let mut keys: HashMap<String, Sum> = HashMap::new();
    let mut best: BTreeMap<Extreme, (f64, usize)> = BTreeMap::new();

    for (i, (_, f)) in files.iter().enumerate().filter(|(_, (_, f))| has(f)) {
        out.total.add(f);
        let folder = f.path.parent().and_then(|p| p.iter().next());
        if let Some(folder) = folder.map(|p| p.to_string_lossy()) {
            folders.add(folder.clone().into_owned(), &folder, f);
        }
        let ending = f.path.extension().unwrap_or_default();
        let ending = ending.to_string_lossy().to_lowercase();
        types.add(ending.clone(), &ending, f);
        let lossless = LOSSLESS.contains(&ending.as_str());
        out.lossless += usize::from(lossless);
        if f.added > 0 {
            added.entry(month_of(f.added)).or_default().add(f);
        }
        let mut extreme = |which: Extreme, value: f64, more: bool| {
            let old = best.entry(which).or_insert((value, i));
            if (more && value > old.0) || (!more && value < old.0) {
                *old = (value, i);
            }
        };
        extreme(Extreme::Largest, f.size as f64, true);
        extreme(Extreme::Smallest, f.size as f64, false);
        if f.added > 0 {
            extreme(Extreme::FirstAdded, f.added as f64, false);
            extreme(Extreme::LastAdded, f.added as f64, true);
        }
        let Ok(t) = &f.track else {
            out.unreadable += 1;
            continue;
        };
        if t.duration_ms > 0 {
            lengths.add(t.duration_ms as f64 / 60_000.0, f);
            extreme(Extreme::Longest, t.duration_ms as f64, true);
            extreme(Extreme::Shortest, t.duration_ms as f64, false);
            if !lossless {
                rates.add((f.size * 8) as f64 / t.duration_ms as f64, f);
            }
        }
        let text = |v: &Option<String>| -> Option<String> {
            let v = v.as_deref()?.trim();
            (!v.is_empty()).then(|| v.to_owned())
        };
        let (artist, album) = (text(&t.artist), text(&t.album));
        let album_artist = text(&t.album_artist);
        for g in genre::split(t.genre.as_deref()).map(str::trim) {
            if !g.is_empty() {
                genres.add(same(g), g, f);
            }
        }
        if let Some(a) = &artist {
            artists.add(same(a), a, f);
            out.artist_keys.entry(key(a)).or_default().add(f);
        }
        match &album {
            Some(a) => {
                let by = album_artist.as_deref().unwrap_or_default();
                albums.add(
                    format!("{}\0{}", same(a), same(by)),
                    &format!("{by}\0{a}"),
                    f,
                );
            }
            None => out.loose += 1,
        }
        let year = year_of(t.date.as_deref());
        if let Some(y) = year {
            years.entry(y).or_default().add(f);
            extreme(Extreme::Oldest, y as f64, false);
            extreme(Extreme::Newest, y as f64, true);
        }
        let bpm = bpm_of(t.bpm.as_deref());
        if let Some(b) = bpm {
            tempos.add(b, f);
            extreme(Extreme::Fastest, b, true);
            extreme(Extreme::Slowest, b, false);
        }
        let sounds = t.initial_key.as_deref().and_then(Key::parse);
        if let Some(k) = sounds {
            keys.entry(k.write(Notation::Camelot)).or_default().add(f);
        }
        for (part, there) in [
            (Part::Title, text(&t.title).is_some()),
            (Part::Artist, artist.is_some()),
            (Part::Album, album.is_some()),
            (Part::AlbumArtist, album_artist.is_some()),
            (Part::Genre, text(&t.genre).is_some()),
            (Part::Year, year.is_some()),
            (Part::TrackNumber, text(&t.track_number).is_some()),
            (Part::Cover, t.embedded_pictures > 0),
            (Part::Bpm, bpm.is_some()),
            (Part::Key, sounds.is_some()),
            (Part::MusicBrainz, text(&t.mb_release_id).is_some()),
        ] {
            *out.filled.entry(part).or_default() += usize::from(there);
        }
    }

    let (g, a, l) = (genres.all(), artists.all(), albums.all());
    (out.genres, out.artists, out.albums) = (g.len(), a.len(), l.len());
    out.by_genre = by.largest(g);
    out.by_artist = by.largest(a);
    out.by_album = by.largest(l);
    out.by_type = by.largest(types.all());
    out.by_folder = by.largest(folders.all());
    if let (Some(first), Some(last)) = (years.keys().next(), years.keys().next_back()) {
        let one = |from: i64, to: i64| {
            let mut sum = Sum::default();
            for (_, s) in years.range(from..to) {
                sum.tracks += s.tracks;
                sum.ms += s.ms;
                sum.bytes += s.bytes;
            }
            Count {
                name: from.to_string(),
                from: Some(from as f64),
                to: Some(to as f64),
                sum,
            }
        };
        // one wrong year must not make a chart of a thousand columns
        let from = (*first).max(last - 124);
        out.by_year = (from..=*last).map(|y| one(y, y + 1)).collect();
        let decades = (first / 10)..=(last / 10);
        out.by_decade = decades.map(|d| one(d * 10, d * 10 + 10)).collect();
        out.by_decade.retain(|d| d.sum.tracks > 0);
    }
    out.by_month = months(&added);
    out.by_length = lengths.trimmed();
    out.by_bitrate = rates.trimmed();
    out.by_bpm = tempos.trimmed();
    if !keys.is_empty() {
        let all = (1..=12).flat_map(|n| [format!("{n}A"), format!("{n}B")]);
        let one = |name: String| Count {
            sum: keys.get(&name).copied().unwrap_or_default(),
            name,
            from: None,
            to: None,
        };
        out.by_key = all.map(one).collect();
    }
    let time = out.total.ms.max(1) as u64;
    out.bitrate = (out.total.bytes * 8 / time).min(u64::from(u32::MAX)) as u32;
    if out.total.ms == 0 {
        out.bitrate = 0;
    }
    out.extremes = best
        .into_iter()
        .map(|(which, (value, i))| {
            let (library, f) = &files[i];
            let t = f.track.as_ref().ok();
            let text = |v: Option<&String>| v.cloned().unwrap_or_default();
            let record = Record {
                library: *library,
                path: f.path.clone(),
                title: text(t.and_then(|t| t.title.as_ref())),
                artist: text(t.and_then(|t| t.artist.as_ref())),
                value,
            };
            (which, record)
        })
        .collect();
    out
}

impl Db {
    /// Remembers how the collection is today; the last time of a day counts.
    pub fn remember_day(&self, now: i64, problems: usize) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO history
             SELECT ?1, count(*), coalesce(sum(duration_ms), 0), coalesce(sum(size), 0), ?2
             FROM file HAVING count(*) > 0",
            [now.div_euclid(DAY), problems as i64],
        )?;
        Ok(())
    }

    pub fn history(&self) -> Result<Vec<Day>> {
        let sql = "SELECT day, tracks, ms, bytes, problems FROM history ORDER BY day";
        let mut q = self.conn.prepare(sql)?;
        let rows = q.query_map([], |r| {
            Ok(Day {
                time: r.get::<_, i64>(0)? * DAY,
                sum: Sum {
                    tracks: r.get::<_, i64>(1)? as usize,
                    ms: r.get(2)?,
                    bytes: r.get::<_, i64>(3)? as u64,
                },
                problems: r.get::<_, i64>(4)? as usize,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn work_done(&self) -> Result<Work> {
        let mut q = self.conn.prepare(
            "SELECT r.applied, sum(c.status = ?1), sum(c.status = ?2)
             FROM run r JOIN change c ON c.run_id = r.id WHERE r.started = 1 GROUP BY r.id",
        )?;
        let states = [Status::Done.name(), Status::Undone.name()];
        let rows = q.query_map(states, |r| {
            Ok((r.get(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
        })?;
        let mut out = Work::default();
        let mut by_month: BTreeMap<(i64, i64), Sum> = BTreeMap::new();
        for row in rows {
            let (applied, done, undone) = row?;
            out.changes += 1;
            out.files += done as usize;
            out.undone += undone as usize;
            by_month.entry(month_of(applied)).or_default().tracks += done as usize;
        }
        out.by_month = months(&by_month);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;

    #[test]
    fn dates() {
        assert_eq!(month_of(0), (1970, 1));
        assert_eq!(month_of(951_782_400), (2000, 2)); // 29 February
        assert_eq!(month_of(1_798_329_600), (2026, 12));
        for m in [(1969, 12), (1970, 1), (2000, 3), (2024, 2), (2026, 12)] {
            assert_eq!(month_of(start_of(m)), m);
            assert_ne!(month_of(start_of(m) - 1), m);
        }
    }

    fn file(path: &str, artist: &str, genre: &str, date: &str, ms: i64) -> (i64, File) {
        let some = |v: &str| (!v.is_empty()).then(|| v.to_owned());
        let track = Track {
            artist: some(artist),
            genre: some(genre),
            date: some(date),
            album: some("X").filter(|_| date == "1999"),
            bpm: some("127,97").filter(|_| ms > 100_000),
            initial_key: some("Am").filter(|_| ms > 100_000),
            duration_ms: ms,
            ..Track::default()
        };
        let file = File {
            path: path.into(),
            track: Ok(track),
            size: ms * 40, // 320 kbit/s
            added: 1_798_329_600,
            uid: 0,
            sheet: None,
        };
        (1, file)
    }

    #[test]
    fn counting() {
        let mut files = vec![
            file("A/1.mp3", "Ann", "Techno", "1999", 180_000),
            file("A/2.mp3", "ann", "techno\0House", "1999-05", 240_000),
            file("B/3.flac", "Ann", "Techno", "2004", 60_000),
            file("4.mp3", "Bob", "", "", 30_000),
        ];
        let s = stats(&files, "", By::Tracks);
        assert_eq!((s.total.tracks, s.total.ms), (4, 510_000));
        assert_eq!((s.artists, s.genres, s.albums, s.loose), (2, 2, 1, 3));
        assert_eq!((s.lossless, s.bitrate), (1, 320));
        // spellings together, under the more frequent name
        assert_eq!(s.by_genre[0].name, "Techno");
        assert_eq!(s.by_genre[0].sum.tracks, 3);
        assert_eq!(s.by_artist[0].name, "Ann");
        assert_eq!(s.by_year.len(), 6);
        assert_eq!(s.by_decade.len(), 2);
        assert_eq!(s.by_length.first().unwrap().name, "0–1");
        assert_eq!(s.by_length.last().unwrap().name, "4–5");
        let total: usize = s.by_length.iter().map(|c| c.sum.tracks).sum();
        assert_eq!(total, 4);
        assert_eq!(s.by_bitrate.len(), 1);
        assert_eq!(s.by_bitrate[0].sum.tracks, 3);
        assert_eq!(s.by_bpm[0].name, "125–130");
        assert_eq!(s.by_key.len(), 24);
        let am = s.by_key.iter().find(|k| k.name == "8A").unwrap();
        assert_eq!(am.sum.tracks, 2);
        assert_eq!(s.by_month.len(), 1);
        assert_eq!((s.filled[&Part::Genre], s.filled[&Part::Cover]), (3, 0));
        assert_eq!(s.extremes[&Extreme::Longest].path, PathBuf::from("A/2.mp3"));
        assert_eq!(s.by_folder.len(), 2, "not the one directly in the music");

        assert_eq!(stats(&files, "house", By::Size).total.tracks, 1);
        files[0].1.track = Err("broken".into());
        let s = stats(&files, "", By::Time);
        assert_eq!((s.unreadable, s.total.tracks), (1, 4));
        let none = stats(&[], "", By::Tracks);
        assert!(none.by_year.is_empty() && none.by_month.is_empty() && none.bitrate == 0);
    }
}
