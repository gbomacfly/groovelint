//! Tempo and key: the settings, what is remembered about each file, and what of it goes
//! into the tags.

use crate::db::{Db, File, Result as DbResult};
use crate::edit::{self, Field, Fields};
use crate::journal::{Plan, Values};
use crate::listen::{Heard, Key, Notation};
use crate::t;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Goes up when listening gets better, so that everything is listened to again.
const ENGINE: i64 = 1;
/// From here on, a result is written without somebody looking at it.
pub const BPM_SURE: f64 = 0.5;
pub const KEY_SURE: f64 = 0.6;
/// The length of a file can change a little when its tags do.
const SAME_LENGTH: i64 = 1500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Analysis {
    pub bpm: bool,
    pub key: bool,
    /// Listen to new files after every scan.
    pub automatic: bool,
    /// Every tempo is halved or doubled until it is from here up to twice of it.
    pub lowest_bpm: u16,
    /// Drum and bass is fast and hip hop is slow, whatever the setting above says.
    pub by_genre: bool,
    /// 127.97 instead of 128.
    pub decimals: bool,
    pub notation: Notation,
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            bpm: true,
            key: true,
            automatic: false,
            lowest_bpm: 88,
            by_genre: true,
            decimals: true,
            notation: Notation::Musical,
        }
    }
}

/// The lowest tempo for genres in which everybody counts the same way.
fn lowest_of(genre: &str) -> Option<f64> {
    let g = genre.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|n| g.contains(n));
    if has(&[
        "drum & bass",
        "drum and bass",
        "drum 'n' bass",
        "drum n bass",
        "drum&bass",
        "dnb",
        "d&b",
        "jungle",
        "neurofunk",
    ]) {
        return Some(110.0);
    }
    if has(&["hardcore", "gabber", "hardstyle", "frenchcore"])
        && !has(&["punk", "metal", "rap", "hip"])
    {
        return Some(120.0);
    }
    let slow = [
        "hip hop",
        "hip-hop",
        "hiphop",
        "reggaeton",
        "reggae",
        "downtempo",
        "trip hop",
        "trip-hop",
        "lo-fi",
        "dancehall",
    ];
    if has(&slow) && !has(&["house", "techno", "jungle"]) {
        return Some(60.0);
    }
    None
}

impl Analysis {
    pub fn check(&self) -> Result<(), String> {
        match self.lowest_bpm {
            40..=140 => Ok(()),
            _ => Err(t!("the lowest tempo must be between 40 and 140").to_owned()),
        }
    }

    pub fn wants_anything(&self) -> bool {
        self.bpm || self.key
    }

    /// In the range, and without digits that are only noise.
    pub fn tempo(&self, heard: &Heard, genre: Option<&str>, duration_ms: i64) -> Option<f64> {
        let mut bpm = heard.bpm.filter(|b| *b > 1.0)?;
        let by_genre = genre
            .filter(|_| self.by_genre)
            .and_then(|g| g.split('\0').find_map(lowest_of));
        let low = by_genre.unwrap_or(f64::from(self.lowest_bpm));
        while bpm < low {
            bpm *= 2.0;
        }
        while bpm >= low * 2.0 {
            bpm /= 2.0;
        }
        // the longer the track, the better it can be measured
        let seconds = (duration_ms as f64 / 1000.0).max(1.0);
        let noise = (4.0 / seconds).clamp(0.01, 0.05);
        let whole = bpm.round();
        // an average of something that changes has no digits after the point
        let round = !heard.steady || (bpm - whole).abs() <= noise;
        Some(if round {
            whole
        } else {
            (bpm * 100.0).round() / 100.0
        })
    }

    pub fn write_tempo(&self, bpm: f64, path: &Path) -> String {
        // M4A files only have room for a whole number
        let e = path.extension().unwrap_or_default().to_string_lossy();
        let whole = matches!(&*e.to_lowercase(), "m4a" | "m4b" | "mp4" | "alac");
        match self.decimals && !whole {
            true => {
                let text = format!("{bpm:.2}");
                text.trim_end_matches('0').trim_end_matches('.').to_owned()
            }
            false => format!("{bpm:.0}"),
        }
    }
}

/// What was found out about a file, or why nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    duration_ms: i64,
    pub result: Result<Heard, String>,
}

/// How two tempos compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tempo {
    Same,
    /// Half or double.
    Double,
    Other,
}

pub fn compare(a: f64, b: f64) -> Tempo {
    let near = |x: f64| (a - x).abs() <= 0.55;
    if near(b) {
        Tempo::Same
    } else if near(b * 2.0) || near(b / 2.0) {
        Tempo::Double
    } else {
        Tempo::Other
    }
}

pub fn tempo_in_tag(file: &File) -> Option<f64> {
    let text = file.track.as_ref().ok()?.bpm.as_deref()?;
    let bpm: f64 = text.trim().replace(',', ".").parse().ok()?;
    (bpm > 1.0).then_some(bpm)
}

pub fn key_in_tag(file: &File) -> Option<Key> {
    Key::parse(file.track.as_ref().ok()?.initial_key.as_deref()?)
}

/// A file with what is in its tags and what was heard.
#[derive(Debug, Clone, Default)]
pub struct View {
    /// Nobody has listened to it yet.
    pub open: bool,
    pub problem: Option<String>,
    /// Ready to be shown and written.
    pub bpm: Option<f64>,
    pub key: Option<Key>,
    pub bpm_sure: bool,
    pub key_sure: bool,
    pub steady: bool,
    pub bpm_missing: bool,
    pub key_missing: bool,
    /// Compared with the tag; `None`: one of both is missing.
    pub tempo: Option<Tempo>,
    /// The same key, and whether it is at least related.
    pub same_key: Option<(bool, bool)>,
}

impl View {
    pub fn of(file: &File, known: Option<&Known>, config: &Analysis) -> Self {
        let Ok(track) = &file.track else {
            return Self::default();
        };
        let known = known.filter(|k| (k.duration_ms - track.duration_ms).abs() <= SAME_LENGTH);
        let empty = |v: &Option<String>| v.as_deref().is_none_or(|v| v.trim().is_empty());
        let mut out = Self {
            open: known.is_none(),
            // some programs write 0 for "unknown"
            bpm_missing: empty(&track.bpm) || track.bpm.as_deref().is_some_and(|b| b.trim() == "0"),
            key_missing: empty(&track.initial_key),
            ..Self::default()
        };
        let heard = match known.map(|k| &k.result) {
            None => return out,
            Some(Err(e)) => {
                out.problem = Some(e.clone());
                return out;
            }
            Some(Ok(h)) => h,
        };
        out.steady = heard.steady;
        if config.bpm {
            out.bpm = config.tempo(heard, track.genre.as_deref(), track.duration_ms);
            out.bpm_sure = out.bpm.is_some() && heard.bpm_sure >= BPM_SURE;
            let both = out.bpm.zip(tempo_in_tag(file));
            out.tempo = both.map(|(a, b)| compare(a, b));
        }
        if config.key {
            out.key = heard.key;
            out.key_sure = out.key.is_some() && heard.key_sure >= KEY_SURE;
            let both = out.key.zip(key_in_tag(file));
            out.same_key = both.map(|(a, b)| (a == b, a.related(b)));
        }
        out
    }

    /// Something that the tags do not have.
    pub fn new_values(&self) -> bool {
        (self.bpm_missing && self.bpm_sure) || (self.key_missing && self.key_sure)
    }

    /// Something was found, but better have a look.
    pub fn doubtful(&self) -> bool {
        (self.bpm.is_some() && !self.bpm_sure) || (self.key.is_some() && !self.key_sure)
    }

    pub fn differs(&self) -> bool {
        self.tempo == Some(Tempo::Other) || self.same_key.is_some_and(|(same, _)| !same)
    }
}

/// What a preview should do.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wish {
    /// Also where the tags already say something else.
    pub replace: bool,
    /// Also what is doubtful.
    pub doubtful: bool,
}

/// The new tags for a file, if there are any.
pub fn plan(
    library: &Path,
    file: &File,
    view: &View,
    config: &Analysis,
    wish: Wish,
) -> Result<Option<Plan>, String> {
    let mut wanted = Fields::new();
    if let Some(bpm) = view.bpm.filter(|_| view.bpm_sure || wish.doubtful) {
        let other = wish.replace && view.tempo != Some(Tempo::Same);
        if view.bpm_missing || other {
            wanted.insert(Field::Bpm, vec![config.write_tempo(bpm, &file.path)]);
        }
    }
    if let Some(key) = view.key.filter(|_| view.key_sure || wish.doubtful) {
        let other = wish.replace && !view.same_key.is_some_and(|(same, _)| same);
        if view.key_missing || other {
            wanted.insert(Field::InitialKey, vec![key.write(config.notation)]);
        }
    }
    change(library, file, wanted)
}

/// Whether the key in the tag is written in another way than in the settings.
pub fn other_notation(file: &File, notation: Notation) -> Option<String> {
    let new = key_in_tag(file)?.write(notation);
    let old = file.track.as_ref().ok()?.initial_key.as_deref()?;
    (old != new).then_some(new)
}

/// The key that is already there, written like in the settings.
pub fn plan_notation(
    library: &Path,
    file: &File,
    notation: Notation,
) -> Result<Option<Plan>, String> {
    match other_notation(file, notation) {
        Some(new) => change(library, file, [(Field::InitialKey, vec![new])].into()),
        None => Ok(None),
    }
}

fn change(library: &Path, file: &File, mut after: Fields) -> Result<Option<Plan>, String> {
    if after.is_empty() {
        return Ok(None);
    }
    if !edit::supported(&file.path) {
        return Err(t!("this file type cannot be changed yet").to_owned());
    }
    let mut before = edit::read(&library.join(&file.path), after.keys().copied())?;
    after.retain(|f, v| before.get(f) != Some(v));
    before.retain(|f, _| after.contains_key(f));
    Ok((!after.is_empty()).then(|| Plan {
        library: library.to_path_buf(),
        path: file.path.clone(),
        before: Values::Tags(before),
        after: Values::Tags(after),
    }))
}

impl Db {
    pub fn remember_heard(
        &self,
        uid: i64,
        duration_ms: i64,
        result: &Result<Heard, String>,
    ) -> DbResult<()> {
        let nothing = Heard {
            bpm: None,
            bpm_sure: 0.0,
            steady: false,
            key: None,
            key_sure: 0.0,
        };
        let (h, problem) = match result {
            Ok(h) => (h, None),
            Err(e) => (&nothing, Some(e)),
        };
        let mut q = self.conn.prepare_cached(
            "INSERT OR REPLACE INTO analysis (uid, engine, duration_ms, bpm, bpm_sure, steady,
             note, minor, key_sure, problem) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        )?;
        q.execute(params![
            uid,
            ENGINE,
            duration_ms,
            h.bpm,
            h.bpm_sure,
            h.steady,
            h.key.map(|k| k.note),
            h.key.is_some_and(|k| k.minor),
            h.key_sure,
            problem,
        ])?;
        Ok(())
    }

    /// Everything that was heard, by the uid of the files.
    pub fn heard(&self) -> DbResult<HashMap<i64, Known>> {
        let mut q = self.conn.prepare(
            "SELECT uid, duration_ms, bpm, bpm_sure, steady, note, minor, key_sure, problem
             FROM analysis WHERE engine = ?1",
        )?;
        let rows = q.query_map([ENGINE], |r| {
            let (note, minor): (Option<u8>, bool) = (r.get(5)?, r.get(6)?);
            let heard = Heard {
                bpm: r.get(2)?,
                bpm_sure: r.get(3)?,
                steady: r.get(4)?,
                key: note.filter(|n| *n < 12).map(|note| Key { note, minor }),
                key_sure: r.get(7)?,
            };
            let problem: Option<String> = r.get(8)?;
            let known = Known {
                duration_ms: r.get(1)?,
                result: problem.map_or(Ok(heard), Err),
            };
            Ok((r.get(0)?, known))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forgets files that are gone.
    pub(crate) fn tidy_heard(&self) -> DbResult<usize> {
        let sql = "DELETE FROM analysis WHERE uid NOT IN
            (SELECT uid FROM file UNION SELECT uid FROM trash WHERE deleted = 0)";
        Ok(self.conn.execute(sql, [])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;

    fn heard(bpm: f64) -> Heard {
        Heard {
            bpm: Some(bpm),
            bpm_sure: 0.9,
            steady: true,
            key: Some(Key {
                note: 9,
                minor: true,
            }),
            key_sure: 0.9,
        }
    }

    fn file(bpm: Option<&str>, key: Option<&str>) -> File {
        File {
            path: "a.mp3".into(),
            track: Ok(Track {
                bpm: bpm.map(str::to_owned),
                initial_key: key.map(str::to_owned),
                duration_ms: 300_000,
                ..Track::default()
            }),
            size: 1,
            added: 0,
            uid: 5,
            sheet: None,
        }
    }

    #[test]
    fn tempos_in_the_range() {
        let c = Analysis::default();
        let go = |bpm, genre| c.tempo(&heard(bpm), genre, 300_000).unwrap();
        assert_eq!(go(127.991, None), 128.0);
        assert_eq!(go(127.97, None), 127.97);
        assert_eq!(go(199.99, None), 100.0);
        assert_eq!(go(64.0, None), 128.0);
        assert_eq!(go(87.0, None), 174.0);
        assert_eq!(go(174.0, Some("Drum & Bass")), 174.0);
        assert_eq!(go(182.0, Some("Drum & Bass")), 182.0);
        assert_eq!(go(170.0, Some("Hip-Hop")), 85.0);
        assert_eq!(go(170.0, Some("Techno\0Jungle")), 170.0);
        let live = Heard {
            steady: false,
            ..heard(101.37)
        };
        assert_eq!(c.tempo(&live, None, 300_000), Some(101.0));
        let off = Analysis {
            by_genre: false,
            ..c
        };
        assert_eq!(
            off.tempo(&heard(182.0), Some("Drum & Bass"), 300_000),
            Some(91.0)
        );
    }

    #[test]
    fn written() {
        let c = Analysis::default();
        let mp3 = Path::new("a.mp3");
        assert_eq!(c.write_tempo(128.0, mp3), "128");
        assert_eq!(c.write_tempo(127.5, mp3), "127.5");
        assert_eq!(c.write_tempo(127.97, mp3), "127.97");
        assert_eq!(c.write_tempo(100.0, mp3), "100");
        assert_eq!(c.write_tempo(127.97, Path::new("a.M4A")), "128");
        let whole = Analysis {
            decimals: false,
            ..c
        };
        assert_eq!(whole.write_tempo(127.97, mp3), "128");
    }

    #[test]
    fn compared_with_the_tags() {
        let c = Analysis::default();
        let known = Known {
            duration_ms: 300_400,
            result: Ok(heard(127.97)),
        };
        let view = |f: &File| View::of(f, Some(&known), &c);
        let v = view(&file(None, None));
        assert!(v.new_values() && !v.differs() && !v.doubtful() && !v.open);
        let v = view(&file(Some("128.00"), Some("8A")));
        assert!(!v.new_values() && !v.differs());
        let v = view(&file(Some("64"), Some("1d")));
        assert_eq!(
            (v.tempo, v.same_key),
            (Some(Tempo::Double), Some((false, true)))
        );
        assert!(v.differs());
        assert!(view(&file(Some("0"), Some("8A"))).new_values());
        assert_eq!(view(&file(Some("120,5"), None)).tempo, Some(Tempo::Other));
        // another recording under the same name
        let long = Known {
            duration_ms: 200_000,
            ..known.clone()
        };
        assert!(View::of(&file(None, None), Some(&long), &c).open);
        assert_eq!(
            other_notation(&file(None, Some("8A")), Notation::Musical),
            Some("Am".into())
        );
        assert_eq!(
            other_notation(&file(None, Some("Am")), Notation::Musical),
            None
        );
        assert_eq!(
            other_notation(&file(None, Some("x")), Notation::Musical),
            None
        );
    }

    #[test]
    fn remembered() {
        let db = Db::in_memory().unwrap();
        db.remember_heard(5, 1000, &Ok(heard(120.5))).unwrap();
        db.remember_heard(6, 1000, &Err("no".to_owned())).unwrap();
        let all = db.heard().unwrap();
        assert_eq!(all[&5].result, Ok(heard(120.5)));
        assert_eq!(all[&6].result, Err("no".to_owned()));
        assert_eq!(db.tidy_heard().unwrap(), 2);
        assert!(db.heard().unwrap().is_empty());
    }
}
