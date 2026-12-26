//! Tempo and key of a file, from its sound alone.
//!
//! Tempo: how much louder each part of the spectrum gets from one moment to the next shows
//! the beats. What repeats in most parts of the track is the tempo, and its phase over the
//! whole length gives the digits after the point. Key: how strong each of the twelve notes
//! is, compared with what is usual for each of the 24 keys.

mod key;
mod tempo;

pub use key::{Key, Notation};

use crate::n;
use crate::sound::mono;
use std::path::Path;

/// Everything after that sounds like what was before. Sets and audio books are long.
const MOST_SECONDS: usize = 20 * 60;
const LEAST_SECONDS: usize = 8;

/// What was found out about a file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// Beats per minute; `None`: there are none.
    pub bpm: Option<f64>,
    /// 0 to 1.
    pub bpm_sure: f64,
    /// Whether the tempo is the same from the beginning to the end.
    pub steady: bool,
    pub key: Option<Key>,
    /// 0 to 1.
    pub key_sure: f64,
}

/// Lowers the rate by a whole number, without what would be too high for it.
struct Lower {
    by: usize,
    taps: Vec<f32>,
    rest: Vec<f32>,
}

impl Lower {
    fn new(by: usize) -> Self {
        let half = 12 * by;
        let n = 2 * half + 1;
        let cut = 0.44 / by as f32;
        let mut taps: Vec<f32> = (0..n)
            .map(|i| {
                let x = i as f32 - half as f32;
                let pi = std::f32::consts::PI;
                let sinc = match x == 0.0 {
                    true => 2.0 * cut,
                    false => (2.0 * pi * cut * x).sin() / (pi * x),
                };
                let w = 2.0 * pi * i as f32 / (n - 1) as f32;
                sinc * (0.42 - 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
            })
            .collect();
        let sum: f32 = taps.iter().sum();
        taps.iter_mut().for_each(|t| *t /= sum);
        Self {
            by,
            taps,
            rest: Vec::new(),
        }
    }

    fn feed(&mut self, new: &[f32], out: &mut Vec<f32>) {
        if self.by == 1 {
            out.extend_from_slice(new);
            return;
        }
        self.rest.extend_from_slice(new);
        let mut at = 0;
        while let Some(w) = self.rest.get(at..at + self.taps.len()) {
            out.push(dot(w, &self.taps));
            at += self.by;
        }
        self.rest.drain(..at.min(self.rest.len()));
    }
}

/// In pieces of eight, so that the compiler can use the wide instructions.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0f32; 8];
    let ((x, rest_x), (y, rest_y)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let rest: f32 = rest_x.iter().zip(rest_y).map(|(a, b)| a * b).sum();
    for (a, b) in x.iter().zip(y) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    sums.iter().sum::<f32>() + rest
}

pub(crate) fn hann(n: usize) -> Vec<f32> {
    let step = 2.0 * std::f32::consts::PI / n as f32;
    (0..n)
        .map(|i| 0.5 - 0.5 * (step * i as f32).cos())
        .collect()
}

/// Half and double tempo are the same for a machine; see [`crate::analysis::Analysis`].
pub fn listen(path: &Path) -> Result<Heard, String> {
    // broken files should not end more than this
    std::panic::catch_unwind(|| read(path))
        .unwrap_or_else(|_| Err(n!("the sound cannot be read").to_owned()))
}

fn read(path: &Path) -> Result<Heard, String> {
    let mut ear = Ear::default();
    mono(path, false, |rate, samples| {
        ear.feed(rate, samples);
        !ear.full()
    })?;
    ear.finish()
}

/// Takes the sound piece by piece.
#[derive(Default)]
pub(crate) struct Ear {
    parts: Option<(Lower, Lower, tempo::Onsets, key::Notes)>,
    middle: Vec<f32>,
    low: Vec<f32>,
    frames: usize,
    rate: usize,
}

impl Ear {
    /// More would not change anything.
    pub fn full(&self) -> bool {
        self.frames >= self.rate.max(1) * MOST_SECONDS
    }

    pub fn feed(&mut self, rate: u32, samples: &[f32]) {
        self.rate = rate as usize;
        if self.full() {
            return;
        }
        let rate = f64::from(rate);
        let (first, second, onsets, notes) = self.parts.get_or_insert_with(|| {
            let by = ((rate / 22050.0).round() as usize).max(1);
            let one = rate / by as f64;
            let then = ((one / 11025.0).round() as usize).max(1);
            (
                Lower::new(by),
                Lower::new(then),
                tempo::Onsets::new(one),
                key::Notes::new(one / then as f64),
            )
        });
        self.middle.clear();
        self.low.clear();
        first.feed(samples, &mut self.middle);
        second.feed(&self.middle, &mut self.low);
        onsets.feed(&self.middle);
        notes.feed(&self.low);
        self.frames += samples.len();
    }

    pub fn finish(self) -> Result<Heard, String> {
        let enough = self.frames >= self.rate.max(1) * LEAST_SECONDS;
        let Some((_, _, onsets, notes)) = self.parts.filter(|_| enough) else {
            return Err(n!("too short to find a tempo or a key").to_owned());
        };
        let beat = onsets.tempo();
        let key = notes.key();
        Ok(Heard {
            bpm: beat.map(|b| b.bpm),
            bpm_sure: beat.map_or(0.0, |b| b.sure),
            steady: beat.is_some_and(|b| b.steady),
            key: key.map(|k| k.0),
            key_sure: key.map_or(0.0, |k| k.1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// A kick on every beat, hats between them, and chords in A minor: Am, F, Dm, Em.
    fn track(bpm: f64, seconds: usize, rate: usize) -> Vec<u8> {
        let beat = rate as f64 * 60.0 / bpm;
        let mut seed = 7u32;
        let mut samples = Vec::new();
        for i in 0..seconds * rate {
            let t = i as f64 / rate as f64;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = f64::from(seed >> 16) / 32768.0 - 1.0;
            let now = i as f64 / beat;
            let (after, half) = (now.fract() * beat, ((now + 0.5).fract()) * beat);
            let (after, half) = (after / rate as f64, half / rate as f64);
            let kick = (TAU * (50.0 * after + 6.0 * (1.0 - (-after * 30.0).exp()))).sin();
            let mut v = 0.5 * kick * (-after * 14.0).exp() + 0.15 * noise * (-half * 60.0).exp();
            let chord = [[57, 60, 64], [53, 57, 60], [50, 53, 57], [52, 55, 59]];
            for n in chord[(now / 8.0) as usize % 4] {
                let f = 440.0 * f64::from(n - 69).exp2().powf(1.0 / 12.0);
                v += (1..4)
                    .map(|h| (TAU * f * f64::from(h) * t).sin())
                    .sum::<f64>()
                    * 0.04;
            }
            samples.extend(((v * 20000.0) as i16).to_le_bytes());
        }
        let mut w = b"RIFF".to_vec();
        w.extend((36 + samples.len() as u32).to_le_bytes());
        w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        w.extend((rate as u32).to_le_bytes());
        w.extend((rate as u32 * 2).to_le_bytes());
        w.extend(b"\x02\0\x10\0data");
        w.extend((samples.len() as u32).to_le_bytes());
        w.extend(samples);
        w
    }

    #[test]
    fn a_track() {
        let dir = tempfile::tempdir().unwrap();
        for (bpm, rate) in [(127.3, 44100), (140.0, 48000), (118.0, 22050)] {
            let file = dir.path().join("a.wav");
            std::fs::write(&file, track(bpm, 40, rate)).unwrap();
            let h = listen(&file).unwrap();
            let found = h.bpm.unwrap();
            assert!((found - bpm).abs() < 0.1, "{found} instead of {bpm}");
            assert!(h.steady && h.bpm_sure > 0.7, "{h:?}");
            assert_eq!(h.key.unwrap().write(Notation::Musical), "Am", "{h:?}");
        }
    }

    #[test]
    fn no_music() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.wav");
        let mut data = track(120.0, 20, 22050);
        // noise and silence have neither tempo nor key
        let mut seed = 5u32;
        for v in &mut data[44..] {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *v = (seed >> 24) as u8;
        }
        std::fs::write(&file, &data).unwrap();
        let h = listen(&file).unwrap();
        assert_eq!((h.bpm, h.key), (None, None));
        data[44..].fill(0);
        std::fs::write(&file, &data).unwrap();
        let h = listen(&file).unwrap();
        assert_eq!((h.bpm, h.key), (None, None));
        std::fs::write(&file, track(120.0, 3, 22050)).unwrap();
        assert!(listen(&file).is_err());
        std::fs::write(&file, b"RIFF").unwrap();
        assert!(listen(&file).is_err());
    }
}
