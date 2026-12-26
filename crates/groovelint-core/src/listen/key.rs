//! The key.

use super::hann;
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const WINDOW: usize = 4096;
const HOP: usize = 2048;
/// Below is the bass. It plays few notes, and the drums are there as well.
const BASS: f64 = 150.0;
const BASS_WEIGHT: f64 = 0.3;
/// So much louder than its surroundings is a note.
const LEAST: f32 = 1.5;
const MOST: f32 = 6.0;
/// Parts of a half tone.
const FINE: usize = 5;
const SLOTS: usize = 12 * FINE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// Half tones above C.
    pub note: u8,
    pub minor: bool,
}

/// How a key is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notation {
    /// `Am`, `F#`
    #[default]
    Musical,
    /// `8A`
    Camelot,
    /// `1m`
    OpenKey,
}

const NOTES: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

impl Key {
    /// Number on the wheel of fifths, as Open Key counts: C and Am are 1.
    fn wheel(self) -> u8 {
        let major = if self.minor { self.note + 3 } else { self.note } % 12;
        // seven half tones are a fifth
        (major * 7) % 12 + 1
    }

    pub fn write(self, notation: Notation) -> String {
        match notation {
            Notation::Musical => {
                let m = if self.minor { "m" } else { "" };
                let name = match (self.note, self.minor) {
                    (1, true) => "C#",
                    (8, true) => "G#",
                    (3, true) => "Eb",
                    _ => NOTES[usize::from(self.note % 12)],
                };
                format!("{name}{m}")
            }
            Notation::OpenKey => {
                format!("{}{}", self.wheel(), if self.minor { "m" } else { "d" })
            }
            Notation::Camelot => {
                let n = (self.wheel() + 6) % 12 + 1;
                format!("{n}{}", if self.minor { "A" } else { "B" })
            }
        }
    }

    /// Neighbours on the wheel, and major and minor with the same notes: they fit together,
    /// and are what is confused most often.
    pub fn related(self, other: Self) -> bool {
        let away = self.wheel().abs_diff(other.wheel());
        match self.minor == other.minor {
            true => matches!(away, 0 | 1 | 11),
            false => away == 0,
        }
    }

    /// Reads every notation that programs write.
    pub fn parse(text: &str) -> Option<Self> {
        let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 {
            let n: u8 = t[..digits].parse().ok().filter(|n| (1..=12).contains(n))?;
            let (wheel, minor) = match &t[digits..] {
                "A" | "a" => ((n + 4) % 12, true),
                "B" | "b" => ((n + 4) % 12, false),
                "m" | "M" => (n - 1, true),
                "d" | "D" => (n - 1, false),
                _ => return None,
            };
            let major = wheel * 7 % 12;
            let note = if minor { (major + 9) % 12 } else { major };
            return Some(Self { note, minor });
        }
        let mut chars = t.chars();
        let mut note = match chars.next()?.to_ascii_uppercase() {
            'C' => 0,
            'D' => 2,
            'E' => 4,
            'F' => 5,
            'G' => 7,
            'A' => 9,
            'B' | 'H' => 11,
            _ => return None,
        };
        let mut rest = chars.as_str();
        for (sign, by) in [("#", 1), ("♯", 1), ("b", 11), ("♭", 11)] {
            if let Some(r) = rest.strip_prefix(sign) {
                note = (note + by) % 12;
                rest = r;
                break;
            }
        }
        let minor = match rest {
            "m" => true,
            "" | "M" => false,
            r => match r.to_lowercase().trim_start_matches('-') {
                "min" | "minor" | "moll" => true,
                "maj" | "major" | "dur" => false,
                _ => return None,
            },
        };
        Some(Self { note, minor })
    }
}

/// How strong each note is.
pub struct Notes {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// The bins with notes: bin, slot, and whether it is bass.
    slots: Vec<(usize, usize, bool)>,
    rest: Vec<f32>,
    bass: Vec<f64>,
    high: Vec<f64>,
    work: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

impl Notes {
    pub fn new(rate: f64) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(WINDOW);
        let slots = (2..WINDOW / 2 - 1).filter_map(|k| {
            let f = k as f64 * rate / WINDOW as f64;
            // slot 0 is the middle of C
            let tone = 12.0 * (f / 261.625_565).log2() + 60.0;
            let slot = (tone * FINE as f64).round() as usize % SLOTS;
            (50.0..=1500.0).contains(&f).then_some((k, slot, f < BASS))
        });
        Self {
            slots: slots.collect(),
            scratch: vec![Complex32::default(); fft.get_inplace_scratch_len()],
            fft,
            window: hann(WINDOW),
            rest: Vec::new(),
            bass: vec![0.0; SLOTS],
            high: vec![0.0; SLOTS],
            work: vec![Complex32::default(); WINDOW],
        }
    }

    pub fn feed(&mut self, samples: &[f32]) {
        self.rest.extend_from_slice(samples);
        let mut at = 0;
        while self.rest.len() >= at + WINDOW + HOP {
            for i in 0..WINDOW {
                let w = self.window[i];
                self.work[i] = Complex32::new(self.rest[at + i] * w, self.rest[at + HOP + i] * w);
            }
            self.fft
                .process_with_scratch(&mut self.work, &mut self.scratch);
            let (mut one, mut two) = (vec![0f32; WINDOW / 2], vec![0f32; WINDOW / 2]);
            for k in 1..WINDOW / 2 {
                let (x, y) = (self.work[k], self.work[WINDOW - k].conj());
                one[k] = (x + y).norm();
                two[k] = (x - y).norm();
            }
            self.add(&one);
            self.add(&two);
            at += 2 * HOP;
        }
        self.rest.drain(..at);
    }

    /// Only what stands out counts: drums are everywhere, notes are not. How loud it is
    /// does not matter.
    fn add(&mut self, spectrum: &[f32]) {
        let mut sums = Vec::with_capacity(spectrum.len() + 1);
        let mut sum = 0f64;
        sums.push(sum);
        for v in spectrum {
            sum += f64::from(*v);
            sums.push(sum);
        }
        if sum <= 1e-3 {
            return;
        }
        for (k, slot, bass) in &self.slots {
            let (k, v) = (*k, spectrum[*k]);
            if v <= spectrum[k - 1] || v < spectrum[k + 1] {
                continue;
            }
            let from = (k * 4 / 5).saturating_sub(2);
            let to = (k * 5 / 4 + 3).min(spectrum.len());
            let around = (sums[to] - sums[from]) / (to - from) as f64;
            let more = v / (around as f32 + 1e-9) - LEAST;
            if more > 0.0 {
                let all = if *bass {
                    &mut self.bass
                } else {
                    &mut self.high
                };
                all[*slot] += f64::from(more.min(MOST));
            }
        }
    }

    pub fn key(&self) -> Option<(Key, f64)> {
        let twelve = self.twelve()?;
        let mut all: Vec<(f64, Key)> = Vec::new();
        for note in 0..12u8 {
            for (minor, usual) in [(false, MAJOR), (true, MINOR)] {
                let turned: Vec<f64> = (0..12)
                    .map(|i| usual[(i + 12 - usize::from(note)) % 12])
                    .collect();
                all.push((alike(&twelve, &turned), Key { note, minor }));
            }
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (first, second) = (all[0], all[1]);
        let from = |x: f64, none: f64, full: f64| ((x - none) / (full - none)).clamp(0.0, 1.0);
        // noise and speech have all notes in the same way
        let mean = twelve.iter().sum::<f64>() / 12.0;
        let spread = twelve.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / 12.0;
        let music = from(first.0, 0.5, 0.7) * from(spread.sqrt() / mean, 0.15, 0.3);
        let sure = music * (0.3 + 0.7 * from(first.0 - second.0, 0.0, 0.12));
        if sure < 0.05 {
            return None;
        }
        Some((first.1, sure))
    }

    /// Twelve notes, whatever the instruments are tuned to.
    fn twelve(&self) -> Option<[f64; 12]> {
        let (bass, high) = (self.bass.iter().sum::<f64>(), self.high.iter().sum::<f64>());
        if bass + high <= 0.0 {
            return None;
        }
        let both = self.bass.iter().zip(&self.high);
        let all: Vec<f64> = both
            .map(|(b, h)| b / (bass + 1e-9) * BASS_WEIGHT + h / (high + 1e-9))
            .collect();
        let tuned = (0..FINE).map(|o| {
            let part = all.iter().skip(o).step_by(FINE).sum::<f64>();
            (part, o)
        });
        let off = tuned.max_by(|a, b| a.0.total_cmp(&b.0))?.1;
        let mut out = [0.0; 12];
        for (i, v) in all.iter().enumerate() {
            // the middle, and a little of both sides
            let from = (i + SLOTS - off + FINE / 2) % SLOTS;
            let away = (from % FINE).abs_diff(FINE / 2);
            out[from / FINE] += v * [1.0, 0.6, 0.15][away];
        }
        // more than half a tone too high is rather a lower note
        if off > FINE / 2 {
            out.rotate_right(1);
        }
        // one note that never stops should not decide alone
        Some(out.map(|v| v.powf(0.6)))
    }
}

fn alike(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma).powi(2);
        bb += (y - mb).powi(2);
    }
    ab / (aa * bb).sqrt().max(1e-12)
}

/// How much each note belongs to the key, beginning with the one that gives it its name:
/// first the chord, then the other notes of the scale.
const MAJOR: [f64; 12] = [6.0, 0.0, 3.0, 0.0, 4.0, 3.0, 0.0, 4.5, 0.0, 3.0, 0.0, 2.5];
const MINOR: [f64; 12] = [6.0, 0.0, 2.5, 4.0, 0.0, 3.0, 0.0, 4.5, 2.5, 0.0, 3.0, 0.5];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notations() {
        let key = |note, minor| Key { note, minor };
        let all = [
            (key(0, false), "C", "8B", "1d"),
            (key(9, true), "Am", "8A", "1m"),
            (key(6, true), "F#m", "11A", "4m"),
            (key(8, false), "Ab", "4B", "9d"),
            (key(8, true), "G#m", "1A", "6m"),
            (key(4, false), "E", "12B", "5d"),
            (key(1, true), "C#m", "12A", "5m"),
        ];
        for (k, musical, camelot, open) in all {
            assert_eq!(k.write(Notation::Musical), musical);
            assert_eq!(k.write(Notation::Camelot), camelot);
            assert_eq!(k.write(Notation::OpenKey), open);
        }
        for note in 0..12 {
            for minor in [false, true] {
                for n in [Notation::Musical, Notation::Camelot, Notation::OpenKey] {
                    let k = key(note, minor);
                    assert_eq!(Key::parse(&k.write(n)), Some(k), "{}", k.write(n));
                }
            }
        }
        for (text, k) in [
            ("A minor", key(9, true)),
            ("Bbmaj", key(10, false)),
            ("Gb min", key(6, true)),
            ("01A", key(8, true)),
            ("a#m", key(10, true)),
            ("Cb", key(11, false)),
            ("D♭", key(1, false)),
        ] {
            assert_eq!(Key::parse(text), Some(k), "{text}");
        }
        for text in ["", "0A", "13A", "H2", "o", "None", "8", "Amx", "♯", "8Ä"] {
            assert_eq!(Key::parse(text), None, "{text}");
        }
    }

    #[test]
    fn neighbours() {
        let k = |t| Key::parse(t).unwrap();
        assert!(k("8A").related(k("8B")) && k("8A").related(k("9A")) && k("1A").related(k("12A")));
        assert!(!k("8A").related(k("9B")) && !k("8A").related(k("10A")));
    }
}
