//! The same recording more than once: found by its sound, whatever the tags say.
//!
//! First, a short part of every file is compared through numbers they have in common.
//! Whatever could be the same is then compared from the beginning to the end, so that a
//! muted word or another ending is noticed.

use crate::db::{Db, File, Result as DbResult};
use crate::journal::{Plan, Values};
use crate::sound::{self, Quality};
use crate::{is_audio, t, trash, Track};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Goes up when the comparison changes, so that everything is compared again.
const ENGINE: i64 = 1;
/// Numbers of a fingerprint in a second.
const PER_SECOND: f64 = 8.077;
/// The part that is kept of every file.
const PART: usize = 243;
/// So many equal numbers are worth a closer look.
const LEAST_SHARED: usize = 6;
/// A number that so many files have is silence or the like.
const COMMON: usize = 60;
/// The same recording can begin a little earlier or later.
const SHIFT: usize = 40;
/// Sets and audio books: the beginning is enough.
const WHOLE_SECONDS: u64 = 20 * 60;
/// Shares of different bits. Another encoding stays below 0.1, another version is above 0.35.
const SAME: f32 = 0.12;
const SIMILAR: f32 = 0.2;
/// So much more in a single second is another word, or none.
const OUTLIER: f32 = 0.17;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS print (
    uid INTEGER PRIMARY KEY,
    engine INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    data BLOB NOT NULL,
    lossless INTEGER NOT NULL,
    rate INTEGER NOT NULL,
    bits INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS same_sound (
    a INTEGER NOT NULL,
    b INTEGER NOT NULL,
    engine INTEGER NOT NULL,
    verdict INTEGER NOT NULL,
    PRIMARY KEY (a, b)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS no_duplicate (
    a INTEGER NOT NULL,
    b INTEGER NOT NULL,
    PRIMARY KEY (a, b)
) WITHOUT ROWID;";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Duplicates {
    /// Listen to new files after every scan.
    pub automatic: bool,
    /// Files in these folders stay, the first one before the others. Relative to the music
    /// folder.
    pub folders: Vec<String>,
    /// The same for file types such as "aiff". Without any, the better sound stays.
    pub formats: Vec<String>,
    /// After so many days, the trash deletes files for good; 0: only by hand.
    pub trash_days: u32,
}

impl Duplicates {
    pub fn check(&self) -> Result<(), String> {
        if (1..7).contains(&self.trash_days) {
            return Err(
                t!("files stay in the trash for at least 7 days, or for ever with 0").to_owned(),
            );
        }
        let good = |f: &String| f.chars().all(|c| c.is_ascii_alphanumeric()) && !f.is_empty();
        match self.formats.iter().find(|f| !good(f)) {
            Some(f) => Err(t!("{} is not a file type such as flac", format!("{f:?}"))),
            None => Ok(()),
        }
    }
}

/// What is kept about the sound of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    duration_ms: i64,
    print: Vec<u32>,
    pub quality: Quality,
}

pub fn listen(path: &Path, duration_ms: i64) -> Sound {
    // a problem is remembered as an empty print: there is nothing to compare
    let seconds = duration_ms as f64 / 1000.0;
    let from = if seconds >= 75.0 { 30.0 } else { 0.0 };
    let print = sound::raw_print(path, from as u64 + 32).unwrap_or_default();
    let from = (from * PER_SECOND) as usize;
    let part = print.get(from..).unwrap_or(&[]);
    Sound {
        duration_ms,
        print: part[..part.len().min(PART)].to_vec(),
        quality: sound::quality(path).unwrap_or_default(),
    }
}

/// The whole fingerprint, for the comparison of two files.
pub fn whole(path: &Path) -> Option<Vec<u32>> {
    sound::raw_print(path, WHOLE_SECONDS).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Same = 1,
    /// The same recording, but something is different somewhere.
    Similar = 2,
    Other = 3,
}

pub fn compare(a: &[u32], b: &[u32]) -> Verdict {
    if a.len().abs_diff(b.len()) > SHIFT || a.len().min(b.len()) < 2 * SHIFT {
        return Verdict::Other;
    }
    let errors = |shift: isize| -> Vec<f32> {
        let a = &a[usize::try_from(shift).unwrap_or(0)..];
        let b = &b[usize::try_from(-shift).unwrap_or(0)..];
        let pairs = a.iter().zip(b);
        pairs
            .map(|(a, b)| (a ^ b).count_ones() as f32 / 32.0)
            .collect()
    };
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let shift = SHIFT as isize;
    let all = (-shift..=shift).map(errors);
    let best = all.min_by(|x, y| mean(x).total_cmp(&mean(y)));
    let best = best.unwrap_or_default();
    let average = mean(&best);
    if average > SIMILAR {
        return Verdict::Other;
    }
    let worst = best.windows(8).map(mean).fold(0f32, f32::max);
    match average <= SAME && worst <= average + OUTLIER {
        true => Verdict::Same,
        false => Verdict::Similar,
    }
}

type Pair = (i64, i64);

fn pair(a: i64, b: i64) -> Pair {
    (a.min(b), a.max(b))
}

/// Files that could be the same, by their uid.
pub fn candidates(sounds: &HashMap<i64, Sound>) -> Vec<Pair> {
    let mut with: HashMap<u32, Vec<i64>> = HashMap::new();
    for (uid, s) in sounds {
        let numbers: HashSet<u32> = s.print.iter().copied().collect();
        for n in numbers {
            with.entry(n).or_default().push(*uid);
        }
    }
    let mut shared: HashMap<Pair, usize> = HashMap::new();
    for files in with.values().filter(|f| (2..=COMMON).contains(&f.len())) {
        for (i, a) in files.iter().enumerate() {
            for b in &files[i + 1..] {
                *shared.entry(pair(*a, *b)).or_default() += 1;
            }
        }
    }
    let near = |(a, b): &Pair| {
        (sounds[a].duration_ms - sounds[b].duration_ms).abs() <= SHIFT as i64 * 1000 / 8
    };
    let mut out: Vec<Pair> = shared
        .into_iter()
        .filter(|(p, n)| *n >= LEAST_SHARED && near(p))
        .map(|(p, _)| p)
        .collect();
    out.sort_unstable();
    out
}

/// What kind of duplicates these are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The same track twice. One is enough.
    Same,
    /// Something differs, in the sound or in the title.
    Look,
    /// The same recording on an album and a compilation, or on two editions.
    Albums,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub kind: Kind,
    /// Places in the list of files; the one that should stay comes first.
    pub files: Vec<usize>,
}

/// A file with its library and what is needed to choose between several.
pub struct Candidate<'a> {
    pub library: i64,
    pub file: &'a File,
    pub quality: Quality,
    /// It must stay where it is.
    pub fixed: bool,
    /// Made from a lossy file with about this bitrate, whatever its type says.
    pub fake: Option<u32>,
    /// Where its highest tones are cut off, in Hz; 0: nowhere.
    pub cut: u32,
    pub broken: bool,
}

fn text(v: &Option<String>) -> String {
    v.as_deref().unwrap_or_default().trim().to_lowercase()
}

/// Words in a title that make another version of it.
fn versions(track: &Track) -> HashSet<String> {
    const WORDS: [&str; 26] = [
        "acapella",
        "accapella",
        "acoustic",
        "bootleg",
        "clean",
        "club",
        "demo",
        "dirty",
        "dub",
        "edit",
        "explicit",
        "extended",
        "instrumental",
        "karaoke",
        "live",
        "mix",
        "original",
        "radio",
        "reprise",
        "remaster",
        "remastered",
        "remix",
        "rework",
        "unplugged",
        "version",
        "vip",
    ];
    let title = text(&track.title);
    let words = title.split(|c: char| !c.is_alphanumeric());
    // "(Original Mix)" is the track itself
    let plain = title.contains("original mix") || title.contains("original version");
    words
        .filter(|w| WORDS.contains(w))
        .filter(|w| !(plain && ["original", "mix", "version"].contains(w)))
        .map(str::to_owned)
        .collect()
}

/// The same place on the same album. What is missing is no difference.
fn same_place(a: &Track, b: &Track) -> bool {
    let (x, y) = (text(&a.album), text(&b.album));
    let number = |v: &Option<String>| -> Option<u32> {
        let v = text(v);
        v.split('/').next()?.trim().parse().ok().filter(|n| *n > 0)
    };
    let fits = |a: Option<u32>, b: Option<u32>| a.is_none() || b.is_none() || a == b;
    x.is_empty()
        || y.is_empty()
        || (x == y
            && fits(number(&a.track_number), number(&b.track_number))
            && fits(number(&a.disc_number), number(&b.disc_number)))
}

/// The best file has the highest value.
fn worth(c: &Candidate<'_>, config: &Duplicates) -> impl Ord {
    let folder = |f: &String| c.file.path.starts_with(f.trim_matches('/'));
    let folder = config.folders.iter().position(folder);
    let ending = c.file.path.extension().unwrap_or_default();
    let ending = ending.to_string_lossy().to_lowercase();
    let format = config
        .formats
        .iter()
        .position(|f| f.eq_ignore_ascii_case(&ending));
    let rank = |p: Option<usize>| p.map_or(i64::MIN, |p| -(p as i64));
    let track = c.file.track.as_ref().ok();
    let seconds = track.map_or(0, |t| t.duration_ms) as f64 / 1000.0;
    let rate = c.file.size as f64 * 8.0 / 1000.0 / seconds.max(1.0);
    // newer codecs need less for the same sound
    let factor = if ending == "mp3" { 1.0 } else { 1.3 };
    // steps of a tenth: less makes no difference
    let steps = |rate: f64| (rate.max(1.0).ln() * 8.0) as i64;
    let q = c.quality;
    // of two lossless files, the one whose highest tones are cut off is the copy
    let whole = match c.cut {
        0 => i64::MAX,
        hz => i64::from(hz / 500),
    };
    let sound = match (q.lossless, c.fake) {
        // encoded twice is worse than once
        (_, Some(rate)) => (0, steps(f64::from(rate)) - 1, 0),
        (true, None) => {
            let depth = i64::from(q.bits.max(16)) * 1_000_000 + i64::from(q.rate);
            (1, whole, depth)
        }
        (false, None) => (0, steps(rate * factor), 0),
    };
    let container = ["wav", "aif", "aiff", "m4a", "flac"];
    let container = container.iter().position(|e| *e == ending);
    let tags = track.map_or(0, |t| {
        let all = [
            &t.title,
            &t.artist,
            &t.album,
            &t.album_artist,
            &t.genre,
            &t.date,
            &t.track_number,
            &t.bpm,
            &t.initial_key,
        ];
        let there = all.iter().filter(|v| !text(v).is_empty()).count();
        there + usize::from(t.embedded_pictures > 0)
    });
    (
        c.fixed,
        !c.broken,
        rank(folder),
        rank(format),
        sound,
        container.filter(|_| q.lossless),
        tags,
        std::cmp::Reverse((c.file.added, c.library, c.file.path.clone())),
    )
}

/// Puts together what belongs together.
pub fn groups(
    files: &[Candidate<'_>],
    verdicts: &HashMap<Pair, Verdict>,
    apart: &HashSet<Pair>,
    config: &Duplicates,
) -> Vec<Group> {
    let known: HashMap<i64, usize> = files
        .iter()
        .enumerate()
        .map(|(i, c)| (c.file.uid, i))
        .collect();
    let mut head: Vec<usize> = (0..files.len()).collect();
    fn top(head: &mut [usize], mut i: usize) -> usize {
        while head[i] != i {
            head[i] = head[head[i]];
            i = head[i];
        }
        i
    }
    let mut linked: HashSet<usize> = HashSet::new();
    let joined = |p: &Pair, v: &Verdict| *v != Verdict::Other && !apart.contains(p);
    for (p, _) in verdicts.iter().filter(|(p, v)| joined(p, v)) {
        if let (Some(a), Some(b)) = (known.get(&p.0), known.get(&p.1)) {
            linked.extend([*a, *b]);
            let (a, b) = (top(&mut head, *a), top(&mut head, *b));
            head[a.max(b)] = a.min(b);
        }
    }
    let mut all: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut linked: Vec<usize> = linked.into_iter().collect();
    linked.sort_unstable();
    for i in linked {
        let first = top(&mut head, i);
        all.entry(first).or_default().push(i);
    }
    let differ = |a: usize, b: usize| {
        let p = pair(files[a].file.uid, files[b].file.uid);
        let titles = match (&files[a].file.track, &files[b].file.track) {
            (Ok(x), Ok(y)) if !text(&x.title).is_empty() && !text(&y.title).is_empty() => {
                versions(x) != versions(y)
            }
            _ => false,
        };
        // two that are only alike through a third one
        titles || verdicts.get(&p) != Some(&Verdict::Same) || apart.contains(&p)
    };
    let mut out = Vec::new();
    for mut one in all.into_values() {
        one.sort_by_cached_key(|i| std::cmp::Reverse(worth(&files[*i], config)));
        // files without an album come last, so that they find one
        let mut order = one.clone();
        order.sort_by_key(|i| {
            files[*i]
                .file
                .track
                .as_ref()
                .map_or(true, |t| text(&t.album).is_empty())
        });
        let mut places: Vec<Vec<usize>> = Vec::new();
        for i in order {
            let fits = |j: &usize| match (&files[i].file.track, &files[*j].file.track) {
                (Ok(a), Ok(b)) => same_place(a, b),
                _ => false,
            };
            match places.iter_mut().find(|p| p.iter().all(fits)) {
                Some(p) => p.push(i),
                None => places.push(vec![i]),
            }
        }
        let position = |i: &usize| one.iter().position(|j| j == i);
        for p in &mut places {
            p.sort_by_key(position);
        }
        places.sort_by_key(|p| position(&p[0]));
        let several = places.len() > 1;
        let best: Vec<usize> = places.iter().map(|p| p[0]).collect();
        for p in places.into_iter().filter(|p| p.len() > 1) {
            let look = p
                .iter()
                .enumerate()
                .any(|(n, a)| p[..n].iter().any(|b| differ(*a, *b)));
            // none of them is good enough to throw the others away
            let look = look || files[p[0]].broken;
            out.push(Group {
                kind: if look { Kind::Look } else { Kind::Same },
                files: p,
            });
        }
        if several {
            out.push(Group {
                kind: Kind::Albums,
                files: best,
            });
        }
    }
    let name = |g: &Group| files[g.files[0]].file.path.clone();
    out.sort_by_cached_key(|g| (g.kind, name(g)));
    out
}

/// A file that goes, and the one that stays for it, if there is one.
pub struct Goes<'a> {
    pub library: &'a Path,
    pub path: &'a Path,
    pub stays: Option<(&'a Path, &'a Path)>,
}

/// Moves into the trash, with lyrics beside the tracks, and with covers and the like from
/// folders in which no music is left.
pub fn plan(files: &[Goes<'_>], name: &str) -> (Vec<Plan>, Vec<String>) {
    let (mut plans, mut left) = (Vec::new(), Vec::new());
    let mut folders: BTreeMap<(&Path, &Path), Vec<&Path>> = BTreeMap::new();
    let going =
        |library: &Path, path: &Path| files.iter().any(|g| g.library == library && g.path == path);
    let step = |library: &Path, path: &Path, instead: Option<String>| Plan {
        library: library.to_path_buf(),
        path: path.to_path_buf(),
        before: Values::Place {
            place: path.to_string_lossy().into_owned(),
            instead: None,
        },
        after: Values::Place {
            place: trash::place(name, path).to_string_lossy().into_owned(),
            instead,
        },
    };
    for g in files {
        let folder = g.path.parent().unwrap_or(Path::new(""));
        let Some((library, path)) = g.stays else {
            plans.push(step(g.library, g.path, None));
            folders.entry((g.library, folder)).or_default().push(g.path);
            continue;
        };
        let problem = match going(library, path) {
            true => Some(t!("the file that should stay would go as well").to_owned()),
            false => trash::stays(&library.join(path)).err(),
        };
        if let Some(e) = problem {
            left.push(format!("{}: {e}", g.path.display()));
            continue;
        }
        let stays = match library == g.library {
            true => path.to_path_buf(),
            false => library.join(path),
        };
        plans.push(step(
            g.library,
            g.path,
            Some(stays.to_string_lossy().into_owned()),
        ));
        folders.entry((g.library, folder)).or_default().push(g.path);
    }
    for ((library, folder), gone) in folders {
        let Ok(inside) = std::fs::read_dir(library.join(folder)) else {
            continue;
        };
        let mut inside: Vec<PathBuf> = inside
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| folder.join(e.file_name()))
            .collect();
        inside.sort();
        let (music, others): (Vec<PathBuf>, Vec<PathBuf>) =
            inside.into_iter().partition(|p| is_audio(p));
        let stay: Vec<&PathBuf> = music
            .iter()
            .filter(|p| !gone.contains(&p.as_path()))
            .collect();
        let stem = |p: &Path| p.file_stem().map(OsStr::to_os_string);
        for o in others {
            let list = crate::playlist::Format::of(&o).is_some();
            let hidden = o
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
            // "01.de.lrc" belongs to "01.mp3"
            let of = |p: &Path| {
                let (name, stem) = (o.file_name(), stem(p));
                let (name, stem) = (
                    name.map(OsStr::to_string_lossy),
                    stem.map(|s| s.to_string_lossy().into_owned()),
                );
                name.zip(stem).is_some_and(|(n, s)| {
                    n.strip_prefix(s.as_str())
                        .is_some_and(|r| r.starts_with('.'))
                })
            };
            let alone = stay.is_empty() && !folder.as_os_str().is_empty();
            let beside = gone.iter().any(|p| of(p)) && !stay.iter().any(|p| of(p));
            if !list && !hidden && (alone || beside) {
                plans.push(step(library, &o, None));
            }
        }
    }
    (plans, left)
}

impl Db {
    pub fn remember_print(&self, uid: i64, s: &Sound) -> DbResult<()> {
        let data: Vec<u8> = s.print.iter().flat_map(|n| n.to_le_bytes()).collect();
        self.conn.execute(
            "INSERT OR REPLACE INTO print (uid, engine, duration_ms, data, lossless, rate, bits)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                uid,
                ENGINE,
                s.duration_ms,
                data,
                s.quality.lossless,
                s.quality.rate,
                s.quality.bits
            ],
        )?;
        // whatever was compared before was another sound
        self.conn
            .execute("DELETE FROM same_sound WHERE a = ?1 OR b = ?1", [uid])?;
        Ok(())
    }

    /// `files`: uid and length of what is there now.
    pub fn prints(&self, files: &HashMap<i64, i64>) -> DbResult<HashMap<i64, Sound>> {
        let mut q = self.conn.prepare(
            "SELECT uid, duration_ms, data, lossless, rate, bits FROM print WHERE engine = ?1",
        )?;
        let rows = q.query_map([ENGINE], |r| {
            let data: Vec<u8> = r.get(2)?;
            let (numbers, _) = data.as_chunks::<4>();
            let sound = Sound {
                duration_ms: r.get(1)?,
                print: numbers.iter().map(|n| u32::from_le_bytes(*n)).collect(),
                quality: Quality {
                    lossless: r.get(3)?,
                    rate: r.get(4)?,
                    bits: r.get(5)?,
                },
            };
            Ok((r.get::<_, i64>(0)?, sound))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (uid, s) = row?;
            // the length of a file can change a little when its tags do
            if files
                .get(&uid)
                .is_some_and(|d| (d - s.duration_ms).abs() <= 1500)
            {
                out.insert(uid, s);
            }
        }
        Ok(out)
    }

    pub fn remember_verdict(&self, (a, b): Pair, v: Verdict) -> DbResult<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO same_sound (a, b, engine, verdict) VALUES (?1, ?2, ?3, ?4)",
            params![a, b, ENGINE, v as i64],
        )?;
        Ok(())
    }

    pub fn verdicts(&self) -> DbResult<HashMap<Pair, Verdict>> {
        let mut q = self
            .conn
            .prepare("SELECT a, b, verdict FROM same_sound WHERE engine = ?1")?;
        let rows = q.query_map([ENGINE], |r| {
            let v = match r.get::<_, i64>(2)? {
                1 => Verdict::Same,
                2 => Verdict::Similar,
                _ => Verdict::Other,
            };
            Ok(((r.get(0)?, r.get(1)?), v))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Somebody has said that all of them should stay.
    pub fn no_duplicates(&self, uids: &[i64]) -> DbResult<()> {
        for (i, a) in uids.iter().enumerate() {
            for b in &uids[i + 1..] {
                let (a, b) = pair(*a, *b);
                let sql = "INSERT OR IGNORE INTO no_duplicate (a, b) VALUES (?1, ?2)";
                self.conn.execute(sql, [a, b])?;
            }
        }
        Ok(())
    }

    pub fn forget_no_duplicates(&self) -> DbResult<()> {
        self.conn.execute("DELETE FROM no_duplicate", [])?;
        Ok(())
    }

    pub fn known_apart(&self) -> DbResult<HashSet<Pair>> {
        let mut q = self.conn.prepare("SELECT a, b FROM no_duplicate")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forgets files that are gone. Those in the trash may come back.
    pub(crate) fn tidy_prints(&self) -> DbResult<()> {
        let there = "(SELECT uid FROM file UNION SELECT uid FROM trash WHERE deleted = 0)";
        self.conn.execute_batch(&format!(
            "DELETE FROM print WHERE uid NOT IN {there};
             DELETE FROM same_sound WHERE a NOT IN {there} OR b NOT IN {there};
             DELETE FROM no_duplicate WHERE a NOT IN {there} OR b NOT IN {there};"
        ))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apply;
    use crate::edit::id3v1::Sync;
    use crate::journal::Status;

    fn id3v1_off() -> Sync {
        Sync::Off
    }

    fn scan_library(db: &mut Db, library: &crate::db::Library) {
        crate::scan::scan(db, library, true, |_, _| {}).unwrap();
    }

    fn numbers(seed: u32, n: usize) -> Vec<u32> {
        let mut x = seed;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                x ^ (x >> 15)
            })
            .collect()
    }

    /// Changes so many of 32 bits in every number.
    fn noisy(v: &[u32], bits: u32) -> Vec<u32> {
        let one = |(i, n): (usize, &u32)| {
            (0..bits).fold(*n, |n, b| n ^ (1 << ((i as u32 * 7 + b * 11) % 32)))
        };
        v.iter().enumerate().map(one).collect()
    }

    #[test]
    fn comparing() {
        let a = numbers(1, 1500);
        assert_eq!(compare(&a, &a), Verdict::Same);
        assert_eq!(compare(&a, &noisy(&a, 2)), Verdict::Same, "encoded again");
        assert_eq!(
            compare(&a, &noisy(&a[9..], 1)),
            Verdict::Same,
            "starts later"
        );
        assert_eq!(compare(&a, &numbers(2, 1500)), Verdict::Other);
        assert_eq!(compare(&a, &a[..1300]), Verdict::Other, "too short");
        assert_eq!(compare(&a, &[]), Verdict::Other);
        // a word is missing
        let mut muted = a.clone();
        muted[700..708].fill(0);
        assert_eq!(compare(&a, &muted), Verdict::Similar);
        // the end is another one
        let mut end = a.clone();
        end[1000..].copy_from_slice(&numbers(3, 500));
        assert_eq!(compare(&a, &end), Verdict::Similar);
    }

    fn sound(print: Vec<u32>, duration_ms: i64) -> Sound {
        Sound {
            duration_ms,
            print,
            quality: Quality::default(),
        }
    }

    #[test]
    fn a_closer_look() {
        let a = numbers(1, PART);
        let mut all: HashMap<i64, Sound> = HashMap::new();
        all.insert(1, sound(a.clone(), 200_000));
        all.insert(2, sound(a.clone(), 201_000));
        all.insert(3, sound(a, 220_000));
        all.insert(4, sound(numbers(9, PART), 200_000));
        all.insert(5, sound(Vec::new(), 200_000));
        assert_eq!(candidates(&all), [(1, 2)]);
        // silence is no reason
        let silent = (10..200).map(|i| (i, sound(vec![7; PART], 200_000)));
        assert!(candidates(&silent.collect()).is_empty());
    }

    fn file(uid: i64, path: &str, album: &str, title: &str, track: &str, size: i64) -> File {
        let some = |v: &str| Some(v.to_owned()).filter(|v| !v.is_empty());
        File {
            path: path.into(),
            track: Ok(Track {
                title: some(title),
                album: some(album),
                track_number: some(track),
                duration_ms: 200_000,
                ..Track::default()
            }),
            size,
            added: uid,
            uid,
            sheet: None,
        }
    }

    fn show(files: &[File], pairs: &[(i64, i64, Verdict)], config: &Duplicates) -> Vec<String> {
        let candidates: Vec<Candidate<'_>> = files
            .iter()
            .map(|f| Candidate {
                library: 1,
                file: f,
                quality: Quality {
                    lossless: ["flac", "wav", "aiff"]
                        .iter()
                        .any(|e| f.path.extension().unwrap() == *e),
                    rate: 44100,
                    bits: 16,
                },
                fixed: f.path.starts_with("Fixed"),
                fake: f.path.starts_with("Fake").then_some(128),
                cut: if f.path.starts_with("Cut") { 20_100 } else { 0 },
                broken: f.path.starts_with("Broken"),
            })
            .collect();
        let verdicts = pairs.iter().map(|(a, b, v)| ((*a, *b), *v)).collect();
        let groups = groups(&candidates, &verdicts, &HashSet::new(), config);
        let one = |g: Group| {
            let names = g
                .files
                .iter()
                .map(|i| files[*i].path.to_string_lossy().into_owned());
            format!("{:?}: {}", g.kind, names.collect::<Vec<_>>().join(" > "))
        };
        groups.into_iter().map(one).collect()
    }

    #[test]
    fn what_stays() {
        use Verdict::{Same, Similar};
        let none = Duplicates::default();
        let files = [
            file(1, "a.mp3", "Aura", "One", "1", 8_000_000),
            file(2, "a.flac", "Aura", "One", "1", 25_000_000),
            file(3, "b.mp3", "", "", "", 3_000_000),
        ];
        let all = [(1, 2, Same), (1, 3, Same), (2, 3, Same)];
        assert_eq!(show(&files, &all, &none), ["Same: a.flac > a.mp3 > b.mp3"]);
        let mp3 = Duplicates {
            formats: vec!["mp3".into()],
            ..none.clone()
        };
        assert_eq!(show(&files, &all, &mp3), ["Same: a.mp3 > b.mp3 > a.flac"]);
        // the same recording on a compilation is wanted
        let mut two = files.clone();
        two[2] = file(3, "Hits/b.mp3", "Hits", "One", "7", 9_000_000);
        assert_eq!(
            show(&two, &all, &none),
            ["Same: a.flac > a.mp3", "Albums: a.flac > Hits/b.mp3"]
        );
        // and so is a second place on the same album
        two[2] = file(3, "b.mp3", "Aura", "One", "9", 9_000_000);
        assert_eq!(show(&two, &all, &none).len(), 2);
        // another version, by the title or by the sound
        two[2] = file(3, "b.mp3", "Aura", "One (Clean)", "1", 9_000_000);
        assert_eq!(show(&two, &all, &none), ["Look: a.flac > b.mp3 > a.mp3"]);
        assert_eq!(
            show(&files[..2], &[(1, 2, Similar)], &none),
            ["Look: a.flac > a.mp3"]
        );
        assert!(show(&files[..2], &[(1, 2, Verdict::Other)], &none).is_empty());
        // a FLAC made from an MP3 is no better than that
        two[2] = file(3, "Fake/b.flac", "Aura", "One", "1", 25_000_000);
        assert_eq!(
            show(&two, &all, &none),
            ["Same: a.flac > a.mp3 > Fake/b.flac"]
        );
        two[2] = file(3, "Cut/b.flac", "Aura", "One", "1", 35_000_000);
        assert_eq!(
            show(&two, &all, &none),
            ["Same: a.flac > Cut/b.flac > a.mp3"]
        );
        let broken = [
            file(1, "Broken/a.mp3", "Aura", "One", "1", 8_000_000),
            file(2, "Broken/b.mp3", "Aura", "One", "1", 7_000_000),
        ];
        assert_eq!(
            show(&broken, &all, &none),
            ["Look: Broken/a.mp3 > Broken/b.mp3"]
        );
        two[2] = file(3, "Broken/b.flac", "Aura", "One", "1", 25_000_000);
        assert_eq!(
            show(&two, &all, &none),
            ["Same: a.flac > a.mp3 > Broken/b.flac"]
        );
        // what another program manages stays
        two[2] = file(3, "Fixed/b.mp3", "Aura", "One", "1", 1_000_000);
        assert_eq!(
            show(&two, &all, &none),
            ["Same: Fixed/b.mp3 > a.flac > a.mp3"]
        );
        let folder = Duplicates {
            folders: vec!["DJ/".into()],
            ..none
        };
        two[2] = file(3, "DJ/b.mp3", "Aura", "One", "1", 1_000_000);
        assert_eq!(
            show(&two, &all, &folder),
            ["Same: DJ/b.mp3 > a.flac > a.mp3"]
        );
    }

    #[test]
    fn into_the_trash_and_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let wav = include_bytes!("../../testlib/fixtures/silence.wv");
        for p in ["Best/a.wv", "Copy/a.wv", "Copy/other.wv", "Old/a.wv"] {
            std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
            std::fs::write(root.join(p), wav).unwrap();
        }
        for p in [
            "Copy/a.lrc",
            "Copy/cover.jpg",
            "Old/cover.jpg",
            "Old/.hidden",
        ] {
            std::fs::write(root.join(p), p).unwrap();
        }
        let list = root.join("mix.m3u8");
        std::fs::write(&list, "Best/a.wv\nCopy/a.wv\nCopy/other.wv\n").unwrap();
        let mut db = Db::in_memory().unwrap();
        let library = db.add_library(&root).unwrap();
        scan_library(&mut db, &library);
        let known = |db: &Db, p: &str| db.file(library.id, Path::new(p)).unwrap();
        let before = known(&db, "Copy/a.wv").unwrap();

        let best = Path::new("Best/a.wv");
        let goes = |p: &'static str| Goes {
            library: &root,
            path: Path::new(p),
            stays: Some((&root, best)),
        };
        let (plans, left) = plan(&[goes("Copy/a.wv"), goes("Old/a.wv")], "1");
        assert!(left.is_empty(), "{left:?}");
        let names: Vec<_> = plans.iter().map(|p| p.path.to_string_lossy()).collect();
        assert_eq!(
            names,
            ["Copy/a.wv", "Old/a.wv", "Copy/a.lrc", "Old/cover.jpg"]
        );
        // never both
        let both = [
            goes("Copy/a.wv"),
            Goes {
                library: &root,
                path: best,
                stays: Some((&root, Path::new("Copy/a.wv"))),
            },
        ];
        assert_eq!(plan(&both, "1").0.len(), 0);

        let run = db.add_run("x", 1, &[], &plans).unwrap();
        let done = apply::apply(&mut db, run, id3v1_off(), |_| true, |_, _| {}).unwrap();
        assert_eq!((done.done, done.failed), (5, 0));
        assert!(!root.join("Copy/a.wv").exists() && root.join("Copy/other.wv").exists());
        assert!(root.join(".groovelint-trash/1/Copy/a.wv").exists());
        assert!(known(&db, "Copy/a.wv").is_none());
        // the playlist names the file that stays
        let text = || std::fs::read_to_string(&list).unwrap();
        assert_eq!(text(), "Best/a.wv\nBest/a.wv\nCopy/other.wv\n");
        assert_eq!(db.trash().unwrap().len(), 4);
        scan_library(&mut db, &library);
        assert_eq!(
            db.file_count(library.id).unwrap(),
            2,
            "a scan does not find it"
        );

        // the one that stays may not go as well, not even by an older preview
        let (second, _) = {
            let stays = (root.as_path(), Path::new("Copy/other.wv"));
            plan(
                &[Goes {
                    library: &root,
                    path: best,
                    stays: Some(stays),
                }],
                "2",
            )
        };
        let second = db.add_run("y", 2, &[], &second).unwrap();
        std::fs::rename(root.join("Copy/other.wv"), root.join("Copy/renamed.wv")).unwrap();
        let done = apply::apply(&mut db, second, id3v1_off(), |_| true, |_, _| {}).unwrap();
        assert_eq!((done.done, done.failed), (0, 1));
        assert!(root.join(best).exists());

        let undone = apply::undo(&mut db, run, None, |_| true, |_, _| {}).unwrap();
        assert_eq!((undone.done, undone.failed), (5, 0));
        assert_eq!(text(), "Best/a.wv\nCopy/a.wv\nCopy/other.wv\n");
        assert_eq!(
            std::fs::read(root.join("Copy/a.lrc")).unwrap(),
            b"Copy/a.lrc"
        );
        assert!(!root.join(".groovelint-trash").exists());
        let after = known(&db, "Copy/a.wv").unwrap();
        assert_eq!((after.uid, after.added), (before.uid, before.added));
        assert!(db.trash().unwrap().is_empty());
    }

    #[test]
    fn emptied() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let wv = include_bytes!("../../testlib/fixtures/silence.wv");
        std::fs::write(root.join("a.wv"), wv).unwrap();
        std::fs::write(root.join("b.wv"), wv).unwrap();
        let mut db = Db::in_memory().unwrap();
        let library = db.add_library(&root).unwrap();
        scan_library(&mut db, &library);
        let goes = Goes {
            library: &root,
            path: Path::new("b.wv"),
            stays: Some((&root, Path::new("a.wv"))),
        };
        let run = db.add_run("x", 1, &[], &plan(&[goes], "1").0).unwrap();
        apply::apply(&mut db, run, id3v1_off(), |_| true, |_, _| {}).unwrap();
        assert_eq!(db.trash_runs().unwrap(), [run].into());
        let items = db.trash().unwrap();
        let mut wrong = items.clone();
        wrong[0].place = "a.wv".into();
        assert_eq!(db.empty_trash(&wrong, 5).unwrap().0, 0, "not in the trash");
        wrong[0].place = ".groovelint-trash/../a.wv".into();
        assert_eq!(db.empty_trash(&wrong, 5).unwrap().0, 0);
        assert!(root.join("a.wv").exists());
        assert_eq!(db.empty_trash(&items, 5).unwrap(), (1, Vec::new()));
        assert!(!root.join(trash::FOLDER).exists() && root.join("a.wv").exists());
        assert!(db.trash().unwrap().is_empty());
        let undone = apply::undo(&mut db, run, None, |_| true, |_, _| {}).unwrap();
        assert_eq!((undone.done, undone.failed), (0, 1));
        let change = &db.changes_with(run, &[Status::Done]).unwrap()[0];
        assert!(change.message.as_deref().unwrap().contains("for good"));
    }
}
