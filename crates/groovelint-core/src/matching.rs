//! Compares an album with a release of MusicBrainz: which file is which track, how well
//! everything fits and why, and which tags follow from it.

use crate::album::{disc_folder, key, Album, Kind};
use crate::check::number;
use crate::db::File;
use crate::edit::{self, Field, Fields};
use crate::journal::{Plan, Values};
use crate::steps::Planned;
use crate::t;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

mod names;
pub use names::{Alias, Aliases, Names, Script};

/// "Various Artists" at MusicBrainz.
pub const VARIOUS: &str = "89ad4ac3-39f7-470e-963a-56509c546377";
/// More files or tracks than this are no album.
pub const MOST: usize = 400;
/// Hardly any doubt from here on.
const SURE: u32 = 90;
/// Points to the next album, so that it is no guess.
const LEAD: u32 = 5;
/// So few tracks could also be a part of something else.
const FEW: usize = 6;
/// Two lengths that differ this much belong to different recordings.
const OTHER_LENGTH_MS: i64 = 30_000;
/// Differences below this are normal.
const SAME_LENGTH_MS: i64 = 3_000;
/// For a match without doubt.
const NEAR_LENGTH_MS: i64 = 10_000;
/// For an incomplete album without doubt, where the number of tracks is no evidence.
const CLOSE_LENGTH_MS: i64 = 5_000;
/// A file and a track have to fit at least this well.
const PAIR: f64 = 0.5;
/// Of a title that counts for a comparison.
const LONGEST: usize = 80;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Release {
    pub id: String,
    /// The album, of which this is one edition.
    pub group: String,
    pub title: String,
    pub artist: String,
    /// Names and IDs of the single artists.
    pub artists: Vec<(String, String)>,
    pub date: String,
    /// Of the very first edition.
    pub first_date: String,
    pub country: String,
    pub label: String,
    pub catalog: String,
    pub barcode: String,
    pub official: bool,
    pub about: String,
    pub media: Vec<Medium>,
    /// Other names of all artists on it.
    pub aliases: Vec<Aliases>,
    /// Editions with transliterated or translated titles.
    pub versions: Vec<String>,
    /// From one of them.
    pub other_title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Medium {
    pub format: String,
    pub tracks: Vec<Song>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Song {
    pub id: String,
    pub recording: String,
    pub title: String,
    /// In another script.
    pub other_title: String,
    pub artist: String,
    pub artists: Vec<(String, String)>,
    /// 0: unknown.
    pub length_ms: i64,
}

impl Release {
    pub fn tracks(&self) -> usize {
        self.media.iter().map(|m| m.tracks.len()).sum()
    }

    /// Disc and number, both from 1.
    pub fn songs(&self) -> impl Iterator<Item = (usize, usize, &Song)> {
        let discs = (1..).zip(&self.media);
        discs.flat_map(|(d, m)| (1..).zip(&m.tracks).map(move |(n, s)| (d, n, s)))
    }

    pub fn various(&self) -> bool {
        self.artists.iter().any(|(_, id)| id == VARIOUS)
    }
}

/// A file and the track that it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    /// Index of the file in the album.
    pub file: usize,
    /// Index of the track in `Release::songs`.
    pub song: usize,
    /// 0 to 1.
    pub fit: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Doubt,
    Bad,
}

/// Place on the release, disc, number on it, and the track.
type Numbered<'a> = (usize, (usize, usize, &'a Song));

/// How well a release fits.
#[derive(Debug, Clone)]
pub struct Match {
    /// 0 to 100.
    pub score: u32,
    /// There is hardly any doubt, looking at this release alone.
    pub good: bool,
    pub pairs: Vec<Pair>,
    pub reasons: Vec<(Tone, String)>,
}

impl Match {
    pub fn of_file(&self, file: usize) -> Option<&Pair> {
        self.pairs.iter().find(|p| p.file == file)
    }

    pub fn of_song(&self, song: usize) -> Option<&Pair> {
        self.pairs.iter().find(|p| p.song == song)
    }
}

/// Only letters and digits, without accents: "Größe!" and "GROSSE" are the same.
fn fold(text: &str) -> Vec<char> {
    let plain = key(&deunicode::deunicode(text));
    // other scripts may leave nothing
    let plain = if plain.is_empty() { key(text) } else { plain };
    plain.chars().take(LONGEST).collect()
}

fn umlauts(text: &str) -> Vec<char> {
    const LONG: [(char, &str); 7] = [
        ('ä', "ae"),
        ('ö', "oe"),
        ('ü', "ue"),
        ('Ä', "ae"),
        ('Ö', "oe"),
        ('Ü', "ue"),
        ('ß', "ss"),
    ];
    let long = |c: char| LONG.iter().find(|(l, _)| *l == c);
    fold(&text.chars().fold(String::new(), |mut s, c| {
        match long(c) {
            Some((_, l)) => s += l,
            None => s.push(c),
        }
        s
    }))
}

fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (corner + usize::from(x != y))
                .min(above + 1)
                .min(row[j] + 1);
            corner = above;
        }
    }
    row[b.len()]
}

fn near(a: &[char], b: &[char]) -> f64 {
    let longest = a.len().max(b.len());
    if a == b || longest == 0 {
        return 1.0;
    }
    1.0 - distance(a, b) as f64 / longest as f64
}

/// Additions that say nothing about which recording it is, or that others leave out.
fn without_extras(title: &str) -> String {
    const NOTHING: [&str; 13] = [
        "feat",
        "ft",
        "featuring",
        "original mix",
        "original version",
        "album version",
        "remaster",
        "deluxe",
        "explicit",
        "bonus track",
        "expanded edition",
        "ep",
        "single",
    ];
    let mut out = String::new();
    let mut rest = title;
    while let Some(start) = rest.find(['(', '[']) {
        let close = if rest[start..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(len) = rest[start..].find(close) else {
            break;
        };
        let inner = rest[start + 1..start + len].to_lowercase();
        let extra = NOTHING.iter().any(|n| {
            let mut words = inner.split(|c: char| !c.is_alphanumeric());
            inner.contains("remaster") || inner == *n || words.next() == Some(n)
        });
        let extra = extra || inner.contains("deluxe");
        out += &rest[..start];
        if !extra {
            out += &rest[start..=start + len];
        }
        rest = &rest[start + len + 1..];
    }
    out += rest;
    let low = out.to_lowercase();
    for word in [" feat. ", " ft. ", " featuring "] {
        // the lower case text may have other lengths, so only if it has not
        if let Some(i) = low.find(word).filter(|_| low.len() == out.len()) {
            if out.is_char_boundary(i) {
                out.truncate(i);
                break;
            }
        }
    }
    for end in [" EP", " - EP", " - Single"] {
        if let Some(short) = out.trim_end().strip_suffix(end) {
            out = short.to_owned();
        }
    }
    match out.trim() {
        "" => title.to_owned(),
        t => t.to_owned(),
    }
}

/// How much two names are alike, prepared once for many comparisons.
struct Name([Vec<char>; 4], Vec<String>);

impl Name {
    fn new(text: &str) -> Self {
        let short = without_extras(text);
        let numbers = short.split(|c: char| !c.is_ascii_digit());
        let numbers = numbers.filter(|n| !n.is_empty());
        let numbers = numbers.map(|n| n.trim_start_matches('0').to_owned());
        let ways = [fold(text), umlauts(text), fold(&short), umlauts(&short)];
        Self(ways, numbers.collect())
    }

    fn alike(&self, other: &Self) -> f64 {
        let [a, b, c, d] = &self.0;
        let [w, x, y, z] = &other.0;
        let whole = near(a, w).max(near(b, x)).max(near(a, x)).max(near(b, w));
        let short = near(c, y).max(near(d, z)).max(near(c, z)).max(near(d, y));
        let all = whole.max(short * 0.97);
        // "Part 1" and "Part 2" are only one letter apart, but not the same
        match !self.1.is_empty() && !other.1.is_empty() && self.1 != other.1 {
            true => all.min(0.6),
            false => all,
        }
    }
}

pub fn alike(a: &str, b: &str) -> f64 {
    Name::new(a).alike(&Name::new(b))
}

pub fn is_various(artist: &str) -> bool {
    matches!(
        key(artist).as_str(),
        "variousartists" | "various" | "va" | "diverse" | "verschiedene" | "sampler"
    )
}

/// What a file says about itself.
struct Own {
    title: Option<Name>,
    disc: Option<usize>,
    number: Option<usize>,
    length_ms: i64,
}

fn own(f: &File) -> Own {
    let stem = f.path.file_stem().unwrap_or_default().to_string_lossy();
    let track = f.track.as_ref().ok();
    let title = track.and_then(|t| t.title.clone());
    let digits = stem.len() - stem.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let folder = f.path.parent().and_then(Path::file_name);
    let folder = folder.and_then(|n| disc_folder(&n.to_string_lossy()));
    let disc = track.and_then(|t| number(t.disc_number.as_deref()));
    let tagged = track.and_then(|t| number(t.track_number.as_deref()));
    let named = || {
        (1..=3)
            .contains(&digits)
            .then(|| stem[..digits].parse().ok())
    };
    let count = |n: Option<u32>| n.map(|n| n as usize).filter(|n| *n > 0);
    // "03 - Artist - Title": without tags, the last part is the best guess
    let from_name = || {
        let rest = stem[digits..].trim_start_matches([' ', '-', '_', '.']);
        let last = rest.rsplit(" - ").next().unwrap_or(rest);
        last.replace('_', " ")
    };
    let title = title.filter(|t| !t.trim().is_empty());
    let title = title.unwrap_or_else(from_name);
    Own {
        title: (!key(&title).is_empty()).then(|| Name::new(&title)),
        disc: count(disc.or(folder)),
        number: count(tagged.or_else(|| named().flatten())),
        length_ms: track.map_or(0, |t| t.duration_ms),
    }
}

/// 0 to 1, by title, length and place.
fn fit(own: &Own, song: (usize, usize, usize, &Song), titles: &[Name]) -> f64 {
    let (index, disc, number, song) = song;
    let (mut sum, mut weight) = (0.0, 0.0);
    let mut add = |value: f64, w: f64| {
        sum += value * w;
        weight += w;
    };
    if let Some(t) = &own.title {
        let alike = titles.iter().map(|title| t.alike(title));
        add(alike.fold(0.0, f64::max), 0.5);
    }
    if own.length_ms > 0 && song.length_ms > 0 {
        let off = (own.length_ms - song.length_ms).abs();
        if off > OTHER_LENGTH_MS {
            return 0.0;
        }
        let over = (off - SAME_LENGTH_MS).max(0) as f64;
        add(1.0 - over / (OTHER_LENGTH_MS - SAME_LENGTH_MS) as f64, 0.3);
    }
    if let Some(n) = own.number {
        // some count through all discs
        let same = (n == number && own.disc.is_none_or(|d| d == disc)) || n == index + 1;
        add(f64::from(u8::from(same)), 0.2);
    }
    // a place alone is no evidence
    match weight {
        w if w > 0.25 => sum / w,
        _ => 0.0,
    }
}

/// The best way to give each row a column of its own; `cost[row][column]`, not more rows
/// than columns. The Hungarian method.
fn assign(cost: &[Vec<f64>]) -> Vec<usize> {
    let rows = cost.len();
    let columns = cost.first().map_or(0, Vec::len);
    let (mut u, mut v) = (vec![0.0; rows + 1], vec![0.0; columns + 1]);
    let mut row_of = vec![0usize; columns + 1];
    let mut way = vec![0usize; columns + 1];
    for i in 1..=rows {
        row_of[0] = i;
        let mut j0 = 0;
        let mut least = vec![f64::INFINITY; columns + 1];
        let mut used = vec![false; columns + 1];
        loop {
            used[j0] = true;
            let i0 = row_of[j0];
            let (mut delta, mut j1) = (f64::INFINITY, 0);
            for j in 1..=columns {
                if used[j] {
                    continue;
                }
                let now = cost[i0 - 1][j - 1] - u[i0] - v[j];
                if now < least[j] {
                    least[j] = now;
                    way[j] = j0;
                }
                if least[j] < delta {
                    delta = least[j];
                    j1 = j;
                }
            }
            for j in 0..=columns {
                if used[j] {
                    u[row_of[j]] += delta;
                    v[j] -= delta;
                } else {
                    least[j] -= delta;
                }
            }
            j0 = j1;
            if row_of[j0] == 0 {
                break;
            }
        }
        while j0 != 0 {
            let j1 = way[j0];
            row_of[j0] = row_of[j1];
            j0 = j1;
        }
    }
    let mut out = vec![0; rows];
    for j in 1..=columns {
        if row_of[j] > 0 {
            out[row_of[j] - 1] = j - 1;
        }
    }
    out
}

/// What AcoustID said about a file: the recordings that sound like it. Empty: nothing.
pub type Heard = Vec<String>;

fn sounds(heard: &[Heard], file: usize, song: &Song) -> bool {
    heard.get(file).is_some_and(|h| h.contains(&song.recording))
}

/// A title, and the one in another script if there is one.
fn both<'a>(title: &'a str, other: &'a str) -> impl Iterator<Item = &'a str> {
    std::iter::once(title).chain(Some(other).filter(|o| !o.is_empty()))
}

fn alike_any(own: &str, title: &str, other: &str) -> f64 {
    both(title, other)
        .map(|t| alike(own, t))
        .fold(0.0, f64::max)
}

fn pairs(files: &[&File], release: &Release, heard: &[Heard]) -> Vec<Pair> {
    let own: Vec<Own> = files.iter().map(|f| own(f)).collect();
    let songs: Vec<_> = release.songs().enumerate().collect();
    if own.is_empty() || songs.is_empty() || own.len().max(songs.len()) > MOST {
        return Vec::new();
    }
    let titles: Vec<Vec<Name>> = songs
        .iter()
        .map(|(_, s)| both(&s.2.title, &s.2.other_title).map(Name::new).collect())
        .collect();
    let fits: Vec<Vec<f64>> = own
        .iter()
        .enumerate()
        .map(|(file, o)| {
            let one = |((i, (d, n, s)), t): (&Numbered<'_>, &Vec<Name>)| {
                let (i, d, n) = (*i, *d, *n);
                match fit(o, (i, d, n, s), t) {
                    // the sound says more than any tag, but not against the length
                    f if f > 0.0 && sounds(heard, file, s) => 0.9 + f * 0.1,
                    f if heard.get(file).is_some_and(|h| !h.is_empty()) => f * 0.85,
                    f => f,
                }
            };
            songs.iter().zip(&titles).map(one).collect()
        })
        .collect();
    let turned = own.len() > songs.len();
    let cost: Vec<Vec<f64>> = match turned {
        false => fits
            .iter()
            .map(|r| r.iter().map(|f| 1.0 - f).collect())
            .collect(),
        true => (0..songs.len())
            .map(|s| fits.iter().map(|r| 1.0 - r[s]).collect())
            .collect(),
    };
    let found = assign(&cost).into_iter().enumerate();
    let mut out: Vec<Pair> = found
        .map(|(a, b)| if turned { (b, a) } else { (a, b) })
        .map(|(file, song)| Pair {
            file,
            song,
            fit: fits[file][song],
        })
        .filter(|p| p.fit >= PAIR)
        .collect();
    out.sort_by_key(|p| p.song);
    out
}

fn many_tracks(n: usize) -> String {
    t!("{} track|{} tracks", n)
}

fn many_files(n: usize) -> String {
    t!("{} file|{} files", n)
}

/// How many tracks the whole album has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    /// 0: unknown, because some are missing here.
    pub tracks: usize,
    pub least: usize,
}

/// By the numbers in the tags: 2, 5 and 7 of 12 are an album of 12 tracks.
pub fn size(album: &Album<'_>) -> Size {
    #[derive(Default)]
    struct Disc {
        files: usize,
        lowest: usize,
        highest: usize,
        totals: BTreeSet<usize>,
    }
    let mut discs: BTreeMap<usize, Disc> = BTreeMap::new();
    let mut all = 1;
    for f in &album.files {
        let o = own(f);
        let d = discs.entry(o.disc.unwrap_or(1)).or_default();
        d.files += 1;
        if let Some(n) = o.number {
            d.highest = d.highest.max(n);
            d.lowest = if d.lowest == 0 { n } else { d.lowest.min(n) };
        }
        let count = |v: &Option<String>| number(v.as_deref()).filter(|n| (1..1000).contains(n));
        if let Ok(t) = &f.track {
            d.totals.extend(count(&t.track_total).map(|n| n as usize));
            // "1/2"
            let discs = t.disc_number.as_deref().and_then(|d| d.split_once('/'));
            let discs = discs.and_then(|(_, n)| n.trim().parse().ok());
            all = all.max(discs.unwrap_or(1));
        }
    }
    let files = album.files.len();
    let mut list = discs.values();
    let first = list.next().map_or(0, |d| d.highest);
    // some count through all discs
    let through = discs.len() > 1
        && list
            .try_fold(first, |before, d| (d.lowest > before).then_some(d.highest))
            .is_some();
    let highest = match through {
        true => discs.values().map(|d| d.highest).max().unwrap_or(0),
        false => discs.values().map(|d| d.highest.max(d.files)).sum(),
    };
    let least = files.max(highest);
    let last = discs.keys().next_back().copied().unwrap_or(1);
    let every_disc = discs.len() == last && all <= last;
    let total = |d: &Disc| {
        let one = d.totals.first().filter(|_| d.totals.len() == 1);
        one.copied().filter(|t| *t >= d.highest.max(d.files))
    };
    let totals: Option<usize> = discs.values().map(total).sum();
    let tracks = match totals {
        _ if !every_disc => 0,
        Some(t) if !through => t,
        _ if least == files => files,
        _ => 0,
    };
    Size { tracks, least }
}

pub fn compare(album: &Album<'_>, release: &Release, heard: &[Heard]) -> Match {
    let pairs = pairs(&album.files, release, heard);
    let songs: Vec<_> = release.songs().collect();
    let mut reasons = Vec::new();
    let mut say = |tone, text: String| reasons.push((tone, text));

    let known = heard.iter().filter(|h| !h.is_empty()).count();
    let same = pairs
        .iter()
        .filter(|p| sounds(heard, p.file, songs[p.song].2));
    let same = same.count();
    if known > 0 {
        let tone = match same {
            0 => Tone::Bad,
            n if n == album.files.len() => Tone::Good,
            _ => Tone::Doubt,
        };
        let files = many_files(album.files.len());
        say(tone, t!("{} of {} recognized by their sound", same, files));
    }
    // enough to do without any tags
    let sound = same >= 3 && same == album.files.len();

    let titled: Vec<f64> = pairs
        .iter()
        .filter_map(|p| {
            let title = album.files[p.file].track.as_ref().ok()?.title.as_deref()?;
            let song = songs[p.song].2;
            Some(alike_any(title, &song.title, &song.other_title))
        })
        .collect();
    let equal = titled.iter().filter(|a| **a > 0.95).count();
    if !titled.is_empty() {
        let tone = match equal * 10 / titled.len() {
            9.. => Tone::Good,
            6.. => Tone::Doubt,
            _ => Tone::Bad,
        };
        say(
            tone,
            t!("{} of {} titles are the same", equal, titled.len()),
        );
    }
    let off: Vec<i64> = pairs
        .iter()
        .filter_map(|p| {
            let own = album.files[p.file].track.as_ref().ok()?.duration_ms;
            let theirs = songs[p.song].2.length_ms;
            (own > 0 && theirs > 0).then_some((own - theirs).abs())
        })
        .collect();
    let largest = off.iter().max().copied();
    match largest {
        Some(most) if most <= SAME_LENGTH_MS => say(
            Tone::Good,
            match (most + 500) / 1000 {
                0 => t!("All lengths agree").to_owned(),
                s => t!("All lengths agree, at most {} s apart", s),
            },
        ),
        Some(most) => {
            let far = off.iter().filter(|o| **o > SAME_LENGTH_MS).count();
            let tone = if most > NEAR_LENGTH_MS {
                Tone::Bad
            } else {
                Tone::Doubt
            };
            let text = t!(
                "{} of {} lengths differ, by up to {} s",
                far,
                off.len(),
                (most + 500) / 1000
            );
            say(tone, text);
        }
        None if !pairs.is_empty() => say(Tone::Doubt, t!("No lengths to compare").to_owned()),
        None => {}
    }
    let elsewhere = pairs.iter().filter(|p| {
        let (disc, number, _) = songs[p.song];
        let own = own(album.files[p.file]);
        let there = |n| n == number && own.disc.is_none_or(|d| d == disc);
        own.number.is_some_and(|n| !there(n) && n != p.song + 1)
    });
    let elsewhere = elsewhere.count();
    match elsewhere {
        0 => {}
        n => say(Tone::Doubt, t!("{} at another place", many_tracks(n))),
    }
    let missing = songs.len() - pairs.len();
    let left = album.files.len() - pairs.len();
    match (missing, left) {
        (0, 0) => say(Tone::Good, t!("All {} are there", many_tracks(songs.len()))),
        _ => {
            if missing > 0 {
                let text = t!("{} of {} missing here", many_tracks(missing), songs.len());
                say(Tone::Doubt, text);
            }
            if left > 0 {
                say(Tone::Bad, t!("{} not on this release", many_files(left)));
            }
        }
    }

    // the number of tracks in the tags tells a single from the album
    let totals: Vec<(usize, bool)> = pairs
        .iter()
        .filter_map(|p| {
            let t = album.files[p.file].track.as_ref().ok()?;
            let own = number(t.track_total.as_deref()).filter(|n| *n > 0)? as usize;
            let disc = release.media[songs[p.song].0 - 1].tracks.len();
            Some((own, own == disc || own == songs.len()))
        })
        .collect();
    let total = (!totals.is_empty()).then(|| totals.iter().all(|(_, same)| *same));
    if let Some((own, _)) = totals.iter().find(|(_, same)| !same) {
        let text = t!(
            "Your tags say {}, this release has {}",
            many_tracks(*own),
            songs.len()
        );
        say(Tone::Doubt, text);
    } else if missing > 0 && total == Some(true) {
        say(
            Tone::Good,
            t!("The number of tracks in your tags is the same").to_owned(),
        );
    }

    let mut sum = 0.0;
    let mut weight = 0.0;
    let mut add = |value: f64, w: f64| {
        sum += value * w;
        weight += w;
    };
    let fits: f64 = pairs.iter().map(|p| p.fit).sum();
    add(fits / album.files.len().max(1) as f64, 60.0);
    // what is there counts more than what is missing
    let there = pairs.len() as f64 / songs.len().max(1) as f64;
    let there = match total {
        Some(true) => 0.9 + there * 0.1,
        Some(false) => there.min(0.3),
        None => 0.5 + there * 0.5,
    };
    add(there, 15.0);
    let title = album.title.as_deref();
    let title = title.map(|t| alike_any(t, &release.title, &release.other_title));
    if let Some(a) = title {
        add(a, 12.0);
        match a {
            a if a > 0.95 => say(Tone::Good, t!("The album title is the same").to_owned()),
            a if a > 0.7 => say(Tone::Doubt, t!("The album title is similar").to_owned()),
            _ => say(Tone::Bad, t!("The album title is different").to_owned()),
        }
    }
    let both = album.artist.as_deref().is_some_and(is_various) || album.kind == Kind::Compilation;
    let artist = match (both, release.various()) {
        (true, true) => Some(1.0),
        (true, false) => Some(0.3),
        (false, true) => album.artist.as_ref().map(|_| 0.3),
        (false, false) => album.artist.as_deref().map(|own| {
            let single = release.artists.iter().map(|(n, _)| alike(own, n) * 0.95);
            // the artist may have other names, too
            let known = |id: &str| release.artists.iter().any(|(_, i)| i == id);
            let aliases = release.aliases.iter().filter(|a| known(&a.id));
            let aliases = aliases.flat_map(|a| a.names.iter().map(|n| &n.name).chain([&a.sort]));
            let single = single.chain(aliases.map(|n| alike(own, n) * 0.95));
            single.fold(alike(own, &release.artist), f64::max)
        }),
    };
    if let Some(a) = artist {
        add(a, 13.0);
        match a {
            _ if both && a > 0.9 => say(Tone::Good, t!("Both are compilations").to_owned()),
            a if a > 0.9 => say(Tone::Good, t!("The artist is the same").to_owned()),
            a if a > 0.7 => say(Tone::Doubt, t!("The artist is similar").to_owned()),
            _ => say(Tone::Bad, t!("The artist is different").to_owned()),
        }
    }
    let year = |d: &str| d.get(..4).and_then(|y| y.parse::<i32>().ok());
    let dates: BTreeSet<i32> = album
        .tracks()
        .filter_map(|(_, t)| year(t.date.as_deref()?))
        .collect();
    if let (1, Some(theirs)) = (dates.len(), year(&release.date)) {
        let own = *dates.first().expect("there is one");
        if own == theirs {
            say(Tone::Good, t!("Released in {}", own));
        } else if Some(own) == year(&release.first_date) {
            let text = t!(
                "Your year {} is that of the first edition, this one is from {}",
                own,
                theirs
            );
            say(Tone::Doubt, text);
        } else {
            say(
                Tone::Doubt,
                t!("Released in {}, your tags say {}", theirs, own),
            );
        }
    }
    if tagged_release(album).is_some_and(|id| id == release.id) {
        say(
            Tone::Good,
            t!("Your tags name this very release").to_owned(),
        );
    }

    let score = (100.0 * sum / weight).round() as u32;
    // with a gap, it cannot be perfect
    let score = score.min(if missing + left > 0 { 99 } else { 100 });
    let whole = largest.is_some_and(|l| l <= NEAR_LENGTH_MS)
        && title.map_or(sound, |t| t > 0.8)
        && artist.map_or(sound, |a| a > 0.8);
    // fewer files prove less, so each of them has to fit in every way
    let part = || {
        let enough = total == Some(true) || pairs.len() >= 3;
        enough
            && titled.len() == pairs.len()
            && titled.iter().all(|t| *t > 0.9)
            && off.len() == pairs.len()
            && largest.is_some_and(|l| l <= CLOSE_LENGTH_MS)
            && elsewhere == 0
            && title.is_some_and(|t| t > 0.95)
            && artist.is_some_and(|a| a > 0.9)
    };
    let good = score >= SURE
        && left == 0
        && total != Some(false)
        && if missing == 0 { whole } else { part() };
    Match {
        score,
        good,
        pairs,
        reasons,
    }
}

/// The release that all files with a tag for it name.
pub fn tagged_release<'a>(album: &Album<'a>) -> Option<&'a str> {
    let ids = album
        .tracks()
        .filter_map(|(_, t)| t.mb_release_id.as_deref());
    let ids: BTreeSet<&str> = ids.collect();
    match ids.len() {
        1 => ids.into_iter().next(),
        _ => None,
    }
}

/// Whether every file names the same release.
pub fn is_matched(album: &Album<'_>) -> bool {
    let all = album.tracks().all(|(_, t)| t.mb_release_id.is_some());
    all && tagged_release(album).is_some()
}

pub struct Ranked {
    /// Index of the release and how well it fits, the best first.
    pub order: Vec<(usize, Match)>,
    /// The first one is right without anybody looking at it.
    pub sure: bool,
    /// Several editions fit equally well, so it is open which one it is.
    pub editions: bool,
}

pub fn rank(album: &Album<'_>, releases: &[Release], heard: &[Heard]) -> Ranked {
    let mut order: Vec<(usize, Match)> = releases
        .iter()
        .enumerate()
        .map(|(i, r)| (i, compare(album, r, heard)))
        .collect();
    let tagged = tagged_release(album);
    let years: BTreeSet<&str> = album
        .tracks()
        .filter_map(|(_, t)| t.date.as_deref()?.get(..4))
        .collect();
    order.sort_by_key(|(i, m)| {
        let r = &releases[*i];
        let year = r.date.get(..4).is_some_and(|y| years.contains(y));
        let date = match r.date.as_str() {
            "" => "9999",
            d => d,
        };
        let named = tagged == Some(r.id.as_str());
        (
            Reverse(m.score),
            Reverse(named),
            Reverse(r.official),
            Reverse(year),
            date,
        )
    });
    let Some((first, best)) = order.first() else {
        return Ranked {
            order,
            sure: false,
            editions: false,
        };
    };
    let first = &releases[*first];
    let others = || order.iter().skip(1).map(|(i, m)| (&releases[*i], m.score));
    let named = tagged == Some(first.id.as_str());
    // a whole EP can also be the beginning of an album of the same name
    let few = best.pairs.len() < FEW;
    let rival = order.iter().skip(1).any(|(i, m)| {
        releases[*i].group != first.group && (m.score + LEAD > best.score || few && m.good)
    });
    let editions = !named && others().any(|(r, s)| r.group == first.group && s + 1 >= best.score);
    Ranked {
        sure: best.good && (named || !rival),
        editions,
        order,
    }
}

/// What can be taken from a release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Title,
    Artist,
    Album,
    AlbumArtist,
    /// Of track and disc.
    Numbers,
    Date,
    /// With catalogue number and barcode.
    Label,
    Ids,
}

impl Part {
    pub const ALL: [Self; 8] = [
        Self::Title,
        Self::Artist,
        Self::Album,
        Self::AlbumArtist,
        Self::Numbers,
        Self::Date,
        Self::Label,
        Self::Ids,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::AlbumArtist => "album_artist",
            Self::Numbers => "numbers",
            Self::Date => "date",
            Self::Label => "label",
            Self::Ids => "ids",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Title => t!("Title"),
            Self::Artist => t!("Artist"),
            Self::Album => t!("Album"),
            Self::AlbumArtist => t!("Album artist"),
            Self::Numbers => t!("Track and disc numbers"),
            Self::Date => t!("Date"),
            Self::Label => t!("Label, catalogue number, barcode"),
            Self::Ids => t!("MusicBrainz IDs"),
        }
    }
}

/// What happens to the own tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Take {
    /// The release is right.
    pub replace: Vec<Part>,
    /// Only where there is nothing yet. Everything else stays as it is.
    pub fill: Vec<Part>,
    /// The date of the first edition instead of this one.
    pub first_date: bool,
    pub names: Names,
}

impl Default for Take {
    fn default() -> Self {
        let mut replace = Part::ALL.to_vec();
        replace.retain(|p| *p != Part::Label);
        Self {
            replace,
            fill: vec![Part::Label],
            first_date: false,
            names: Names::default(),
        }
    }
}

/// Files that name their fields like MP3 files do.
fn long_names(path: &Path) -> bool {
    let e = path.extension().unwrap_or_default().to_string_lossy();
    matches!(
        e.to_lowercase().as_str(),
        "mp3"
            | "aac"
            | "wav"
            | "wave"
            | "aif"
            | "aiff"
            | "aifc"
            | "dsf"
            | "dff"
            | "m4a"
            | "m4b"
            | "mp4"
            | "alac"
    )
}

/// Names as Picard writes them: for MP3 and M4A files, and for all others.
const IDS: [(&str, &str); 6] = [
    ("MusicBrainz Album Id", "MUSICBRAINZ_ALBUMID"),
    ("MusicBrainz Release Group Id", "MUSICBRAINZ_RELEASEGROUPID"),
    ("MusicBrainz Album Artist Id", "MUSICBRAINZ_ALBUMARTISTID"),
    ("MusicBrainz Artist Id", "MUSICBRAINZ_ARTISTID"),
    ("MusicBrainz Release Track Id", "MUSICBRAINZ_RELEASETRACKID"),
    // MP3 files have a frame of its own for it, which Picard fills
    ("", "MUSICBRAINZ_TRACKID"),
];

fn wanted(
    path: &Path,
    release: &Release,
    song: usize,
    take: &Take,
    edition: bool,
    complete: bool,
) -> Vec<(Part, Field, Vec<String>)> {
    let mut out = Vec::new();
    let mut add = |part, field, values: Vec<String>| {
        let values: Vec<String> = values.into_iter().filter(|v| !v.is_empty()).collect();
        if !values.is_empty() {
            out.push((part, field, values));
        }
    };
    let Some((disc, number, s)) = release.songs().nth(song) else {
        return out;
    };
    let one = |v: &str| vec![v.to_owned()];
    add(Part::Title, Field::Title, one(&s.title));
    add(Part::Artist, Field::Artist, one(&s.artist));
    add(Part::Album, Field::Album, one(&release.title));
    add(Part::AlbumArtist, Field::AlbumArtist, one(&release.artist));
    let discs = release.media.len();
    let total = release.media[disc - 1].tracks.len();
    for (field, value) in [
        (Field::TrackNumber, number),
        (Field::TrackTotal, total),
        (Field::DiscNumber, disc),
        (Field::DiscTotal, discs),
    ] {
        // a later edition may have more
        if !edition && !complete && matches!(field, Field::TrackTotal | Field::DiscTotal) {
            continue;
        }
        add(Part::Numbers, field, one(&value.to_string()));
    }
    let date = match take.first_date || !edition {
        true if !release.first_date.is_empty() => &release.first_date,
        _ => &release.date,
    };
    add(Part::Date, Field::Date, one(date));
    if edition {
        add(Part::Label, Field::Label, one(&release.label));
        for (name, value) in [
            ("CATALOGNUMBER", &release.catalog),
            ("BARCODE", &release.barcode),
        ] {
            if let Some(field) = Field::other(name) {
                add(Part::Label, field, one(value));
            }
        }
    }
    let ids = |all: &[(String, String)]| edit::distinct(all.iter().map(|(_, id)| id.clone()));
    let values = [
        if edition {
            one(&release.id)
        } else {
            Vec::new()
        },
        one(&release.group),
        ids(&release.artists),
        ids(&s.artists),
        if edition { one(&s.id) } else { Vec::new() },
        one(&s.recording),
    ];
    for ((long, short), values) in IDS.iter().zip(values) {
        let name = if long_names(path) { long } else { short };
        if let Some(field) = Field::other(name) {
            add(Part::Ids, field, values);
        }
    }
    out
}

/// Whether the file already says so, perhaps in another way or more exactly.
fn says(field: Field, before: &[String], after: &[String], names: &[(String, String)]) -> bool {
    if before == after {
        return true;
    }
    let (Some(old), Some(new)) = (before.first(), after.first()) else {
        return false;
    };
    match field {
        // "03" and "3/12"
        Field::TrackNumber | Field::TrackTotal | Field::DiscNumber | Field::DiscTotal => {
            number(Some(old)).is_some() && number(Some(old)) == number(Some(new))
        }
        Field::Date => old.len() > new.len() && old.starts_with(new.as_str()),
        // each artist as a value of its own
        Field::Artist | Field::AlbumArtist if before.len() > 1 => {
            before.iter().eq(names.iter().map(|(n, _)| n))
        }
        _ => false,
    }
}

/// The new tags for one file, as long as they differ.
fn plan_file(
    library: &Path,
    file: &File,
    release: &Release,
    song: usize,
    take: &Take,
    edition: bool,
    complete: bool,
) -> Result<Option<Plan>, String> {
    if !edit::supported(&file.path) {
        return Err(t!("this file type cannot be changed yet").to_owned());
    }
    let mut wanted = wanted(&file.path, release, song, take, edition, complete);
    wanted.retain(|(p, ..)| take.replace.contains(p) || take.fill.contains(p));
    let present = edit::read(&library.join(&file.path), wanted.iter().map(|w| w.1))?;
    let (mut before, mut after) = (Fields::new(), Fields::new());
    let single = release.media.len() == 1;
    for (part, field, values) in wanted {
        let old = present.get(&field).cloned().unwrap_or_default();
        let empty = old.iter().all(|v| v.trim().is_empty());
        let names = match field {
            Field::AlbumArtist => &release.artists,
            _ => &release.songs().nth(song).expect("it is there").2.artists,
        };
        let disc = matches!(field, Field::DiscNumber | Field::DiscTotal);
        // one of one: nobody needs that, but a wrong number has to go
        // "Aura" and "Aura (Deluxe Edition)": also something that differs
        let named = !edition
            && field == Field::Album
            && old
                .first()
                .is_some_and(|o| key(o) != key(&values[0]) && alike(o, &values[0]) > 0.95);
        let keep = named
            || (disc && single && empty)
            || (!empty && !take.replace.contains(&part))
            || says(field, &old, &values, names);
        if !keep {
            before.insert(field, old);
            after.insert(field, values);
        }
    }
    Ok((!after.is_empty()).then(|| Plan {
        library: library.to_path_buf(),
        path: file.path.clone(),
        before: Values::Tags(before),
        after: Values::Tags(after),
    }))
}

/// The tags of all files that are on this release. Without `edition`, it is open which
/// edition it is, and nothing is written that differs between them.
pub fn plan(
    library: &Path,
    album: &Album<'_>,
    release: &Release,
    found: &Match,
    take: &Take,
    edition: bool,
) -> Planned {
    let mut out = Planned::default();
    let complete = found.pairs.len() == release.tracks();
    for p in &found.pairs {
        let file = album.files[p.file];
        match plan_file(library, file, release, p.song, take, edition, complete) {
            Ok(plan) => out.0.extend(plan),
            Err(e) => out.1.push(format!("{}: {e}", file.path.display())),
        }
    }
    out
}

/// A track that was recognized by its sound.
#[derive(Debug, Clone, Default)]
pub struct Single {
    pub recording: String,
    pub title: String,
    pub artist: String,
    pub artists: Vec<(String, String)>,
}

/// Title and artist of a single track; without `replace`, only where there is nothing.
pub fn plan_single(
    library: &Path,
    path: &Path,
    new: &Single,
    replace: bool,
) -> Result<Option<Plan>, String> {
    if !edit::supported(path) {
        return Err(t!("this file type cannot be changed yet").to_owned());
    }
    let mut wanted = vec![
        (Field::Title, vec![new.title.clone()]),
        (Field::Artist, vec![new.artist.clone()]),
    ];
    let long = long_names(path);
    // a medley can name an artist twice
    let artists = edit::distinct(new.artists.iter().map(|(_, id)| id.clone()));
    let name = if long { IDS[3].0 } else { IDS[3].1 };
    wanted.extend(Field::other(name).map(|f| (f, artists)));
    if !long {
        let id = vec![new.recording.clone()];
        wanted.extend(Field::other(IDS[5].1).map(|f| (f, id)));
    }
    wanted.retain(|(_, v)| v.iter().all(|v| !v.is_empty()) && !v.is_empty());
    let present = edit::read(&library.join(path), wanted.iter().map(|w| w.0))?;
    let (mut before, mut after) = (Fields::new(), Fields::new());
    for (field, values) in wanted {
        let old = present.get(&field).cloned().unwrap_or_default();
        let empty = old.iter().all(|v| v.trim().is_empty());
        // IDs of somebody else would be wrong beside the new names
        let id = matches!(field, Field::Other(_));
        if (empty || replace || id) && !says(field, &old, &values, &new.artists) {
            before.insert(field, old);
            after.insert(field, values);
        }
    }
    Ok((!after.is_empty()).then(|| Plan {
        library: library.to_path_buf(),
        path: path.to_path_buf(),
        before: Values::Tags(before),
        after: Values::Tags(after),
    }))
}

#[cfg(test)]
mod tests;
