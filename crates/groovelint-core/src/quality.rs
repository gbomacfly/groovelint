//! Files that do not sound as they should: cut off or damaged, with a low bitrate, or
//! lossless files that were made from lossy ones.
//!
//! MP3 encoders cut away the highest tones, and nothing brings them back. Music ends
//! gently towards the top, but such a cut is a cliff.

use crate::db::{path, Db, File, Result as DbResult};
use crate::listen::{hann, Ear, Heard};
use crate::sound::{self, mono, supported};
use crate::{n, t};
use rusqlite::params;
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Goes up when checking gets better, so that everything is checked again.
const ENGINE: i64 = 1;
/// So much less than the file says is missing.
const MISSING_MS: i64 = 1000;
/// Looks so many times in a second.
const LOOKS: u32 = 8;
/// With less, one loud moment would decide.
const LEAST_LOOKS: u32 = 40;
/// Steps of the loudness, and where they begin.
const STEP: f32 = 1.25;
const SILENCE: f32 = -150.0;
const STEPS: usize = 128;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS quality (
    uid INTEGER PRIMARY KEY,
    engine INTEGER NOT NULL,
    data TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS quality_fine (uid INTEGER PRIMARY KEY);";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Quality {
    /// Check new files after every scan.
    pub automatic: bool,
    /// MP3 files with less are listed; newer formats need two thirds of it. 0: none.
    pub min_bitrate: u32,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            automatic: false,
            min_bitrate: 160,
        }
    }
}

impl Quality {
    pub fn check(&self) -> Result<(), String> {
        match self.min_bitrate {
            0..=320 => Ok(()),
            _ => Err(t!("the lowest bitrate must be between 0 and 320").to_owned()),
        }
    }
}

/// What was measured. What it means is decided later.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Checked {
    /// Length and size as the scan knows them, to notice another file.
    duration_ms: i64,
    size: i64,
    pub lossless: bool,
    pub rate: u32,
    /// Where the highest tones are cut off, in Hz; 0: nowhere.
    pub cut: u32,
    /// How deep it goes down there, in dB.
    pub drop: u32,
    /// How long it should be, if the file says so.
    pub declared_ms: Option<i64>,
    pub decoded_ms: i64,
    pub errors: u32,
    pub wrong_sum: bool,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finding {
    /// It ends too early: seconds that are there and that should be there.
    Short(i64, i64),
    /// So many pieces cannot be decoded.
    Damaged(u32),
    /// The samples are not those that were encoded.
    WrongSum,
    Unreadable,
    /// Lossless, but made from a lossy file with about this bitrate.
    Fake(u32),
    /// The same, but it could also have been mastered like that.
    PerhapsFake(u32),
    /// A high bitrate with the sound of a low one.
    Inflated(u32),
    /// A high sample rate without anything that would need it.
    NoHighRate,
    /// In kbit/s.
    LowBitrate(u32),
}

impl Finding {
    /// The file is broken, and not only of low quality.
    pub fn is_damage(self) -> bool {
        matches!(
            self,
            Self::Short(..) | Self::Damaged(_) | Self::WrongSum | Self::Unreadable
        )
    }
}

fn ending(p: &Path) -> String {
    let e = p.extension().unwrap_or_default();
    e.to_string_lossy().to_lowercase()
}

/// With everything in it, so with a picture it is a little too high.
pub fn bitrate(file: &File) -> Option<u32> {
    let ms = file.track.as_ref().ok()?.duration_ms;
    (ms > 0).then(|| (file.size * 8 / ms) as u32)
}

/// What an encoder with such a cut was probably set to.
fn made_with(cut: u32) -> u32 {
    match cut {
        0..=16_700 => 128,
        16_701..=17_900 => 160,
        17_901..=19_200 => 192,
        19_201..=19_800 => 256,
        _ => 320,
    }
}

/// `checked`: `None` as long as nobody has listened to it.
pub fn findings(file: &File, checked: Option<&Checked>, config: &Quality) -> Vec<Finding> {
    let mut out = Vec::new();
    let ending = ending(&file.path);
    let checked = checked.filter(|c| c.fits(file));
    let lossless = ["wav", "aif", "aiff", "flac", "ape", "wv", "dsf", "dff"];
    let lossless = lossless.contains(&ending.as_str()) || checked.is_some_and(|c| c.lossless);
    let rate = bitrate(file).filter(|_| !lossless);
    if let Some(c) = checked {
        if c.problem.is_some() {
            out.push(Finding::Unreadable);
        }
        if let Some(d) = c.declared_ms.filter(|d| d - c.decoded_ms > MISSING_MS) {
            if c.problem.is_none() {
                out.push(Finding::Short(
                    (c.decoded_ms + 500) / 1000,
                    (d + 500) / 1000,
                ));
            }
        }
        // one is normal at the seams of MP3 files
        if c.errors > 1 || (c.errors > 0 && lossless) {
            out.push(Finding::Damaged(c.errors));
        } else if c.wrong_sum && !out.iter().any(|f| f.is_damage()) {
            out.push(Finding::WrongSum);
        }
        let cliff = c.cut > 0 && c.drop >= 25;
        let kbps = made_with(c.cut);
        if lossless && cliff {
            match c.cut {
                0..=19_800 => out.push(Finding::Fake(kbps)),
                19_801..=20_800 => out.push(Finding::PerhapsFake(kbps)),
                20_801..=24_500 if c.rate >= 88_200 => out.push(Finding::NoHighRate),
                _ => {}
            }
        } else if cliff && ending == "mp3" && c.cut <= 17_300 && rate.is_some_and(|r| r >= 224) {
            out.push(Finding::Inflated(kbps));
        }
    }
    let least = match ending.as_str() {
        "mp3" => config.min_bitrate,
        _ => config.min_bitrate * 2 / 3,
    };
    // 128 kbit/s are never exactly that
    if let Some(r) = rate.filter(|r| *r + 4 < least) {
        out.push(Finding::LowBitrate(r));
    }
    out
}

impl Checked {
    /// Whether it can be played from the beginning to the end.
    pub fn sounds_fine(&self) -> bool {
        let short = self
            .declared_ms
            .is_some_and(|d| d - self.decoded_ms > MISSING_MS);
        self.problem.is_none() && self.decoded_ms > 0 && self.errors <= 1 && !short
    }

    /// A bad file may have been replaced by a good one, so it has to have the same size as
    /// well. For all others, that only means other tags.
    pub fn fits(&self, file: &File) -> bool {
        let length = file.track.as_ref().map_or(0, |t| t.duration_ms);
        let short = self
            .declared_ms
            .is_some_and(|d| d - self.decoded_ms > MISSING_MS);
        let bad = self.cut > 0 || self.errors > 0 || self.wrong_sum || self.problem.is_some();
        (self.duration_ms - length).abs() <= 1500 && (self.size == file.size || !(bad || short))
    }
}

pub fn can_check(path: &Path) -> bool {
    supported(path)
}

/// Decodes the whole file once. `heard`: whether tempo and key are wanted as well.
pub fn check(
    path: &Path,
    (duration_ms, size): (i64, i64),
    heard: bool,
) -> (Checked, Option<Result<Heard, String>>) {
    let read = || {
        let mut spectrum = Spectrum::default();
        let mut ear = heard.then(Ear::default);
        let went = mono(path, true, |rate, samples| {
            spectrum.feed(rate, samples);
            if let Some(e) = &mut ear {
                e.feed(rate, samples);
            }
            true
        });
        let about = sound::quality(path).unwrap_or_default();
        let mut out = Checked {
            duration_ms,
            size,
            lossless: about.lossless,
            ..Checked::default()
        };
        let heard = match went {
            Err(e) => {
                out.problem = Some(e.clone());
                ear.map(|_| Err(e))
            }
            Ok(d) => {
                let ms = |n: u64| (n * 1000 / u64::from(d.rate.max(1))) as i64;
                out.rate = d.rate;
                out.decoded_ms = ms(d.frames);
                out.declared_ms = d.declared.map(ms);
                out.errors = d.errors;
                out.wrong_sum = d.wrong_sum;
                if d.frames == 0 {
                    out.problem = Some(n!("the sound cannot be read").to_owned());
                }
                (out.cut, out.drop) = spectrum.cut().unwrap_or_default();
                ear.map(Ear::finish)
            }
        };
        (out, heard)
    };
    // broken files should not end more than this
    std::panic::catch_unwind(read).unwrap_or_else(|_| {
        let e = n!("the sound cannot be read").to_owned();
        let out = Checked {
            duration_ms,
            size,
            problem: Some(e.clone()),
            ..Checked::default()
        };
        (out, heard.then_some(Err(e)))
    })
}

/// How loud every tone is, most of the time.
#[derive(Default)]
struct Spectrum {
    rate: u32,
    fft: Option<Arc<dyn Fft<f32>>>,
    window: Vec<f32>,
    rest: Vec<f32>,
    /// Samples until the next look.
    skip: usize,
    loudest: f32,
    looks: u32,
    /// For each tone, how often it had each loudness.
    count: Vec<[u16; STEPS]>,
    work: Vec<Complex32>,
}

impl Spectrum {
    fn feed(&mut self, rate: u32, samples: &[f32]) {
        if self.fft.is_none() {
            let size = if rate >= 64_000 { 4096 } else { 2048 };
            self.rate = rate;
            self.fft = Some(FftPlanner::new().plan_fft_forward(size));
            self.window = hann(size);
            self.count = vec![[0; STEPS]; size / 2];
        }
        let mut samples = samples;
        while !samples.is_empty() {
            if self.skip > 0 {
                let n = self.skip.min(samples.len());
                self.skip -= n;
                samples = &samples[n..];
                continue;
            }
            let n = (self.window.len() - self.rest.len()).min(samples.len());
            self.rest.extend_from_slice(&samples[..n]);
            samples = &samples[n..];
            if self.rest.len() == self.window.len() {
                self.look();
                self.rest.clear();
                self.skip =
                    (rate / LOOKS) as usize - self.window.len().min((rate / LOOKS) as usize);
            }
        }
    }

    fn look(&mut self) {
        let loud = self.rest.iter().map(|v| v * v).sum::<f32>();
        self.loudest = self.loudest.max(loud);
        // quiet moments say nothing about the highest tones
        if loud <= self.loudest * 4e-4 || loud < 1e-6 {
            return;
        }
        let Some(fft) = &self.fft else {
            return;
        };
        self.work.clear();
        let all = self.rest.iter().zip(&self.window);
        self.work
            .extend(all.map(|(v, w)| Complex32::new(v * w, 0.0)));
        fft.process(&mut self.work);
        let part = 4.0 / self.window.len() as f32;
        for (count, c) in self.count.iter_mut().zip(&self.work) {
            let db = 20.0 * (c.norm() * part + 1e-9).log10();
            let step = ((db - SILENCE) / STEP).clamp(0.0, STEPS as f32 - 1.0);
            let one = &mut count[step as usize];
            *one = one.saturating_add(1);
        }
        self.looks += 1;
    }

    /// The loudness that each tone reaches in one of four looks.
    fn profile(&self) -> Vec<f32> {
        let one = |count: &[u16; STEPS]| {
            let all: u32 = count.iter().map(|n| u32::from(*n)).sum();
            let mut left = all / 4;
            for (i, n) in count.iter().enumerate().rev() {
                match left.checked_sub(u32::from(*n)) {
                    Some(l) => left = l,
                    None => return SILENCE + i as f32 * STEP,
                }
            }
            SILENCE
        };
        self.count.iter().map(one).collect()
    }

    /// The place of the deepest cliff in Hz, and its height in dB.
    fn cut(&self) -> Option<(u32, u32)> {
        if self.looks < LEAST_LOOKS || self.rate < 32_000 {
            return None;
        }
        let profile = self.profile();
        let bin = self.rate as f32 / self.window.len() as f32;
        let at = |hz: f32| ((hz / bin) as usize).min(profile.len());
        let mean = |from: f32, to: f32| {
            let part = &profile[at(from)..at(to)];
            part.iter().sum::<f32>() / part.len().max(1) as f32
        };
        let top = self.rate as f32 / 2.0;
        let mut best = (0.0, 0.0);
        let mut all = Vec::new();
        let mut hz = 9000.0;
        while hz < top - 700.0 {
            let below = mean(hz - 900.0, hz - 150.0);
            let drop = below - mean(hz + 150.0, (hz + 900.0).min(top));
            all.push((drop, hz));
            if drop > best.0 {
                best = (drop, below);
            }
            hz += bin;
        }
        let (drop, below) = best;
        // the deepest place is as wide as the gap in the middle
        let deep = all.iter().filter(|(d, _)| *d > drop - 1.5);
        let deep: Vec<f32> = deep.map(|(_, hz)| *hz).collect();
        let hz = deep.iter().sum::<f32>() / deep.len().max(1) as f32;
        // nothing may come back above it
        let above = profile[at(hz + 300.0)..].iter().copied();
        let above = above.fold(SILENCE, f32::max);
        (drop >= 20.0 && above < below - 15.0).then_some((hz as u32, drop as u32))
    }
}

impl Db {
    pub fn remember_checked(&self, uid: i64, c: &Checked) -> DbResult<()> {
        let data = serde_json::to_string(c).unwrap_or_default();
        self.conn.execute(
            "INSERT OR REPLACE INTO quality (uid, engine, data) VALUES (?1, ?2, ?3)",
            params![uid, ENGINE, data],
        )?;
        Ok(())
    }

    pub fn checked(&self) -> DbResult<HashMap<i64, Checked>> {
        let mut q = self
            .conn
            .prepare("SELECT uid, data FROM quality WHERE engine = ?1")?;
        let rows = q.query_map([ENGINE], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
        let mut out = HashMap::new();
        for row in rows {
            let (uid, data) = row?;
            out.extend(serde_json::from_str(&data).ok().map(|c| (uid, c)));
        }
        Ok(out)
    }

    /// Somebody has looked at these and wants to keep them as they are.
    pub fn set_fine(&self, uids: &[i64]) -> DbResult<()> {
        for uid in uids {
            let sql = "INSERT OR IGNORE INTO quality_fine (uid) VALUES (?1)";
            self.conn.execute(sql, [uid])?;
        }
        Ok(())
    }

    pub fn forget_fine(&self) -> DbResult<()> {
        self.conn.execute("DELETE FROM quality_fine", [])?;
        Ok(())
    }

    pub fn fine(&self) -> DbResult<HashSet<i64>> {
        let mut q = self.conn.prepare("SELECT uid FROM quality_fine")?;
        let rows = q.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Files of a library that are broken.
    pub fn broken(&self, library: i64) -> DbResult<HashSet<PathBuf>> {
        let mut q = self.conn.prepare(
            "SELECT f.path, f.duration_ms, q.data, f.size FROM quality q JOIN file f ON f.uid = q.uid
             WHERE f.library_id = ?1 AND q.engine = ?2
             AND f.uid NOT IN (SELECT uid FROM quality_fine)",
        )?;
        let rows = q.query_map([library, ENGINE], |r| {
            let numbers: (i64, i64) = (r.get(1)?, r.get(3)?);
            Ok((path(r, 0)?, numbers, r.get::<_, String>(2)?))
        })?;
        let mut out = HashSet::new();
        for row in rows {
            let (path, (duration_ms, size), data) = row?;
            let Ok(c) = serde_json::from_str::<Checked>(&data) else {
                continue;
            };
            let file = File {
                path,
                track: Ok(crate::Track {
                    duration_ms,
                    ..crate::Track::default()
                }),
                size,
                added: 0,
                uid: 0,
                sheet: None,
            };
            let all = findings(&file, Some(&c), &Quality::default());
            if all.iter().any(|f| f.is_damage()) {
                out.insert(file.path);
            }
        }
        Ok(out)
    }

    pub(crate) fn tidy_checked(&self) -> DbResult<()> {
        let there = "(SELECT uid FROM file UNION SELECT uid FROM trash WHERE deleted = 0)";
        self.conn.execute_batch(&format!(
            "DELETE FROM quality WHERE uid NOT IN {there};
             DELETE FROM quality_fine WHERE uid NOT IN {there};"
        ))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;

    /// Noise, and what is left of it below `cut`.
    fn noise(seconds: usize, cut: f64) -> Vec<f32> {
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(seed >> 8) / f64::from(1u32 << 24) - 0.5
        };
        let all: Vec<f64> = (0..seconds * 44100).map(|_| next()).collect();
        if cut == 0.0 {
            return all.iter().map(|v| *v as f32).collect();
        }
        // a sinc with a window: more than 60 dB, but not as steep as real encoders
        let half = 120isize;
        let f = cut / 44100.0;
        let pi = std::f64::consts::PI;
        let tap = |i: isize| {
            let w = 0.42
                + 0.5 * (pi * i as f64 / half as f64).cos()
                + 0.08 * (2.0 * pi * i as f64 / half as f64).cos();
            match i {
                0 => 2.0 * f,
                _ => (2.0 * pi * f * i as f64).sin() / (pi * i as f64) * w,
            }
        };
        let taps: Vec<f64> = (-half..=half).map(tap).collect();
        let one = |w: &[f64]| w.iter().zip(&taps).map(|(a, b)| a * b).sum::<f64>() as f32;
        all.windows(taps.len()).map(one).collect()
    }

    fn cut_of(samples: &[f32]) -> Option<(u32, u32)> {
        let mut s = Spectrum::default();
        // pieces of any size
        samples.chunks(1153).for_each(|c| s.feed(44100, c));
        s.cut()
    }

    #[test]
    fn cliffs() {
        assert_eq!(cut_of(&noise(8, 0.0)), None);
        for wanted in [16_000.0, 19_000.0, 20_200.0] {
            let (cut, drop) = cut_of(&noise(8, wanted)).unwrap();
            assert!(
                (f64::from(cut) - wanted).abs() < 500.0,
                "{cut} for {wanted}"
            );
            assert!(drop > 25, "{drop}");
        }
        assert_eq!(cut_of(&noise(3, 16_000.0)), None, "too short to say");
        assert_eq!(cut_of(&vec![0.0; 44100 * 8]), None);
        // gently towards the top, as music is
        let mut last = 0.0;
        let soft: Vec<f32> = noise(8, 0.0)
            .iter()
            .map(|v| {
                last += (v - last) * 0.2;
                last
            })
            .collect();
        assert_eq!(cut_of(&soft), None);
    }

    fn file(name: &str, kbps: i64) -> File {
        File {
            path: name.into(),
            track: Ok(Track {
                duration_ms: 200_000,
                ..Track::default()
            }),
            size: kbps * 200_000 / 8,
            added: 0,
            uid: 1,
            sheet: None,
        }
    }

    #[test]
    fn meanings() {
        let config = Quality::default();
        let of = |name: &str, kbps: i64, change: &dyn Fn(&mut Checked)| {
            let f = file(name, kbps);
            let mut c = Checked {
                duration_ms: 200_100,
                size: f.size,
                lossless: name.ends_with("flac"),
                rate: 44_100,
                declared_ms: Some(200_000),
                decoded_ms: 200_000,
                ..Checked::default()
            };
            change(&mut c);
            findings(&f, Some(&c), &config)
        };
        let cut = |cut, drop| move |c: &mut Checked| (c.cut, c.drop) = (cut, drop);
        assert!(of("a.flac", 900, &|_| {}).is_empty());
        assert_eq!(of("a.flac", 900, &cut(16_100, 40)), [Finding::Fake(128)]);
        assert_eq!(of("a.flac", 900, &cut(19_000, 40)), [Finding::Fake(192)]);
        assert_eq!(
            of("a.flac", 900, &cut(20_200, 40)),
            [Finding::PerhapsFake(320)]
        );
        assert!(
            of("a.flac", 900, &cut(16_100, 21)).is_empty(),
            "not deep enough"
        );
        assert!(of("a.flac", 900, &cut(21_900, 60)).is_empty());
        let high = |c: &mut Checked| (c.cut, c.drop, c.rate) = (21_900, 60, 96_000);
        assert_eq!(of("a.flac", 2000, &high), [Finding::NoHighRate]);
        assert_eq!(of("a.mp3", 320, &cut(16_100, 40)), [Finding::Inflated(128)]);
        assert!(of("a.mp3", 192, &cut(16_100, 40)).is_empty());
        assert_eq!(of("a.mp3", 128, &|_| {}), [Finding::LowBitrate(128)]);
        assert!(of("a.m4a", 128, &|_| {}).is_empty());
        assert_eq!(
            of("a.flac", 900, &|c| c.decoded_ms = 120_400),
            [Finding::Short(120, 200)]
        );
        assert!(of("a.mp3", 192, &|c| c.errors = 1).is_empty());
        assert_eq!(of("a.mp3", 192, &|c| c.errors = 2), [Finding::Damaged(2)]);
        assert_eq!(
            of("a.flac", 900, &|c| c.wrong_sum = true),
            [Finding::WrongSum]
        );
        // without a check, the bitrate is known all the same
        assert_eq!(
            findings(&file("a.mp3", 96), None, &config),
            [Finding::LowBitrate(96)]
        );
        // new tags do not matter, a new file in the place of a bad one does
        let mut c = Checked {
            duration_ms: 200_000,
            size: 5,
            ..Checked::default()
        };
        assert!(c.fits(&file("a.flac", 900)));
        c.errors = 3;
        assert!(!c.fits(&file("a.flac", 900)));
    }

    #[test]
    fn broken_files() {
        let dir = tempfile::tempdir().unwrap();
        let samples = noise(6, 0.0);
        let mut w = b"RIFF".to_vec();
        w.extend((36 + samples.len() as u32 * 2).to_le_bytes());
        w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        w.extend(44100u32.to_le_bytes());
        w.extend(88200u32.to_le_bytes());
        w.extend(b"\x02\0\x10\0data");
        w.extend((samples.len() as u32 * 2).to_le_bytes());
        w.extend(
            samples
                .iter()
                .flat_map(|v| ((v * 30000.0) as i16).to_le_bytes()),
        );
        let path = dir.path().join("a.wav");
        std::fs::write(&path, &w).unwrap();
        let (good, heard) = check(&path, (6000, 1), true);
        assert_eq!((good.decoded_ms, good.declared_ms), (6000, Some(6000)));
        assert!(good.lossless && good.problem.is_none() && heard.unwrap().is_err());
        std::fs::write(&path, &w[..w.len() / 2]).unwrap();
        let (cut, _) = check(&path, (6000, 1), false);
        assert!(
            cut.decoded_ms < 3100 && cut.declared_ms == Some(6000),
            "{cut:?}"
        );
        std::fs::write(&path, b"RIFF").unwrap();
        assert!(check(&path, (0, 0), false).0.problem.is_some());

        let db = Db::in_memory().unwrap();
        db.remember_checked(3, &cut).unwrap();
        assert_eq!(db.checked().unwrap()[&3], cut);
        db.set_fine(&[3]).unwrap();
        assert!(db.fine().unwrap().contains(&3));
        db.tidy_checked().unwrap();
        assert!(db.checked().unwrap().is_empty() && db.fine().unwrap().is_empty());
    }
}
