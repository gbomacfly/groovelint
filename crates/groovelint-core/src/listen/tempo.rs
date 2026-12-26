//! Beats per minute.

use super::hann;
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

const WINDOW: usize = 1024;
const HOP: usize = 256;
const BANDS: usize = 24;
/// Pieces in which the tempo is looked for on its own.
const PIECE_SECONDS: f64 = 12.0;
const SLOWEST: f64 = 50.0;
const FASTEST: f64 = 220.0;
/// Candidates: a constant step in relation to the tempo.
const STEP: f64 = 1.005;

#[derive(Debug, Clone, Copy)]
pub struct Beat {
    pub bpm: f64,
    pub sure: f64,
    pub steady: bool,
}

/// How much is new at every moment.
pub struct Onsets {
    rate: f64,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    edges: Vec<usize>,
    rest: Vec<f32>,
    before: Vec<f32>,
    out: Vec<f32>,
    work: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

impl Onsets {
    pub fn new(rate: f64) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(WINDOW);
        // narrow at the bottom, wide at the top
        let bin = rate / WINDOW as f64;
        let mel = |f: f64| (1.0 + f / 500.0).ln();
        let (from, to) = (mel(30.0), mel((rate * 0.45).min(9500.0)));
        let mut edges: Vec<usize> = (0..=BANDS)
            .map(|i| {
                let m = from + (to - from) * i as f64 / BANDS as f64;
                ((m.exp() - 1.0) * 500.0 / bin).round() as usize
            })
            .collect();
        edges[0] = edges[0].max(1);
        for i in 1..edges.len() {
            edges[i] = edges[i].max(edges[i - 1] + 1).min(WINDOW / 2);
        }
        Self {
            rate: rate / HOP as f64,
            scratch: vec![Complex32::default(); fft.get_inplace_scratch_len()],
            fft,
            window: hann(WINDOW),
            edges,
            rest: Vec::new(),
            before: Vec::new(),
            out: Vec::new(),
            work: vec![Complex32::default(); WINDOW],
        }
    }

    pub fn feed(&mut self, samples: &[f32]) {
        self.rest.extend_from_slice(samples);
        let mut at = 0;
        // two real pieces in one complex transform
        while self.rest.len() >= at + WINDOW + HOP {
            for i in 0..WINDOW {
                let w = self.window[i];
                self.work[i] = Complex32::new(self.rest[at + i] * w, self.rest[at + HOP + i] * w);
            }
            self.fft
                .process_with_scratch(&mut self.work, &mut self.scratch);
            let mut one = [0f32; BANDS];
            let mut two = [0f32; BANDS];
            for b in 0..BANDS {
                for k in self.edges[b]..self.edges[b + 1].max(self.edges[b] + 1) {
                    let (x, y) = (self.work[k], self.work[WINDOW - k].conj());
                    one[b] += (x + y).norm_sqr();
                    two[b] += (x - y).norm_sqr();
                }
            }
            for mut e in [one, two] {
                e.iter_mut()
                    .for_each(|v| *v = (1.0 + 100.0 * v.sqrt()).ln());
                let new = match self.before.is_empty() {
                    true => 0.0,
                    false => e
                        .iter()
                        .zip(&self.before)
                        .map(|(a, b)| (a - b).max(0.0))
                        .sum(),
                };
                self.out.push(new);
                self.before = e.to_vec();
            }
            at += 2 * HOP;
        }
        self.rest.drain(..at);
    }

    /// Without what is slow: only peaks remain.
    fn peaks(&self) -> Vec<f32> {
        let half = (self.rate * 0.4) as usize;
        let mut sums = vec![0f64];
        for v in &self.out {
            sums.push(sums[sums.len() - 1] + f64::from(*v));
        }
        let n = self.out.len();
        let one = |i: usize| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(n));
            let mean = (sums[b] - sums[a]) / (b - a) as f64;
            (f64::from(self.out[i]) - mean).max(0.0) as f32
        };
        (0..n).map(one).collect()
    }

    pub fn tempo(&self) -> Option<Beat> {
        let peaks = self.peaks();
        let size = (self.rate * PIECE_SECONDS) as usize;
        let count = ((FASTEST / SLOWEST).ln() / STEP.ln()) as usize + 1;
        let tempos: Vec<f64> = (0..count).map(|i| SLOWEST * STEP.powi(i as i32)).collect();
        let mut total = vec![0f64; count];
        let mut pieces: Vec<Vec<f64>> = Vec::new();
        let hop = (size / 2).max(1);
        let auto = Repeats::new((size * 2).next_power_of_two());
        let mut at = 0;
        while at == 0 || at + size <= peaks.len() {
            let piece = &peaks[at..(at + size).min(peaks.len())];
            at += hop;
            let Some(again) = auto.of(piece) else {
                continue;
            };
            let scores: Vec<f64> = tempos.iter().map(|t| self.score(&again, *t)).collect();
            for (t, s) in total.iter_mut().zip(&scores) {
                *t += s;
            }
            pieces.push(scores);
        }
        if pieces.is_empty() {
            return None;
        }
        total.iter_mut().for_each(|t| *t /= pieces.len() as f64);
        // between half and double tempo, only taste decides
        let taste = |bpm: f64| (-0.5 * ((bpm / 135.0).log2() / 0.65).powi(2)).exp();
        let weighed = |scores: &[f64]| {
            let all = scores.iter().zip(&tempos).map(|(s, t)| s * taste(*t));
            let best = all.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
            best.map_or(0, |b| b.0)
        };
        // the peaks repeat at many tempos; at the right one, they also all fall on it
        let value = |i: usize| total[i] * taste(tempos[i]);
        let mut found: Vec<usize> = (1..count - 1)
            .filter(|i| value(*i) > value(i - 1) && value(*i) >= value(i + 1))
            .collect();
        found.sort_by(|a, b| value(*b).total_cmp(&value(*a)));
        found.truncate(8);
        let tried: Vec<(usize, f64, f64, f64)> = found
            .iter()
            .map(|i| {
                let (bpm, held, all) = self.exact(&peaks, tempos[*i]);
                (*i, bpm, held, all)
            })
            .collect();
        let good = |t: &(usize, f64, f64, f64)| value(t.0) * t.3;
        let chosen = tried.iter().max_by(|a, b| good(a).total_cmp(&good(b)))?;
        let (best, bpm, held, all) = *chosen;
        let rough = tempos[best];
        // half, double and the like are no other opinion
        let related = |t: f64| {
            let r = t / rough;
            [
                1.0,
                2.0,
                0.5,
                1.5,
                0.75,
                4.0 / 3.0,
                2.0 / 3.0,
                3.0,
                1.0 / 3.0,
                4.0,
                0.25,
            ]
            .iter()
            .any(|x| (r / x).ln().abs() < 0.04)
        };
        let agree = pieces
            .iter()
            .filter(|p| related(tempos[weighed(p)]))
            .count();
        let agree = agree as f64 / pieces.len() as f64;
        let steady = held > 0.5;
        // speech and singing birds repeat as well, but hardly, and beside the beat
        let sum: f32 = peaks.iter().sum();
        let on = all / 3.0 / f64::from(sum.max(1e-9));
        let from = |x: f64, none: f64, full: f64| ((x - none) / (full - none)).clamp(0.0, 1.0);
        let music = from(total[best], 0.05, 0.2) * from(on, 0.2, 0.42);
        let sure = music * (0.4 + 0.6 * agree);
        if sure < 0.05 {
            return None;
        }
        Some(Beat { bpm, sure, steady })
    }

    /// How well the peaks repeat after one, two, three and four beats.
    fn score(&self, again: &[f32], bpm: f64) -> f64 {
        let lag = self.rate * 60.0 / bpm;
        let at = |x: f64| {
            let i = x as usize;
            let part = (x - i as f64) as f32;
            match (again.get(i), again.get(i + 1)) {
                (Some(a), Some(b)) => f64::from(a + (b - a) * part),
                _ => 0.0,
            }
        };
        // two thirds of the tempo fit after every second beat only, the right one always
        let all = [1.0, 2.0, 3.0, 4.0, 8.0].map(|k| at(lag * k));
        let least = all.iter().copied().fold(f64::MAX, f64::min);
        (all.iter().sum::<f64>() / all.len() as f64 + least) / 2.0
    }

    /// Over a long time, even a small difference moves the beats away from each other.
    /// Returns the tempo, how well it holds from the beginning to the end, and how much of
    /// the peaks is on the beat at all.
    fn exact(&self, peaks: &[f32], rough: f64) -> (f64, f64, f64) {
        let block = (self.rate * 8.0) as usize;
        let blocks: Vec<&[f32]> = peaks.chunks(block).collect();
        let wave = |bpm: f64, harmonic: f64| -> Vec<Complex32> {
            // every block on its own, put together afterwards
            let step = (harmonic * bpm / 60.0 / self.rate * std::f64::consts::TAU) as f32;
            blocks
                .iter()
                .map(|b| {
                    let turn = Complex32::from_polar(1.0, -step);
                    let mut now = Complex32::new(1.0, 0.0);
                    let mut sum = Complex32::default();
                    for v in *b {
                        sum += now * *v;
                        now *= turn;
                    }
                    sum
                })
                .collect()
        };
        // rough search: a grid of base tempos, between them only the phase between the blocks changes
        let block_time = block as f64 / self.rate;
        let mut best = (rough, 0.0, 0.0);
        let mut most = 0f64;
        let grid = 1.5; // BPM for 8 s are 0.2 turns: hardly any loss within a block
        let reach = rough * 0.02;
        let mut base = rough - reach;
        while base <= rough + reach {
            let waves = [wave(base, 1.0), wave(base, 2.0), wave(base, 4.0)];
            let alone: f64 = waves.iter().flatten().map(|c| f64::from(c.norm())).sum();
            most = most.max(alone);
            let fine = 60.0 / (blocks.len() as f64 * block_time) / 16.0;
            let n = (grid / 2.0 / fine).ceil() as i64;
            for i in -n..=n {
                let off = i as f64 * fine;
                let bpm = base + off;
                let mut sum = 0.0;
                for (w, h) in waves.iter().zip([1.0, 2.0, 4.0]) {
                    let turn = -h * bpm / 60.0 * block_time * std::f64::consts::TAU;
                    let mut re = 0.0;
                    let mut im = 0.0;
                    for (k, c) in w.iter().enumerate() {
                        let (s, co) = (turn * k as f64).sin_cos();
                        re += f64::from(c.re) * co - f64::from(c.im) * s;
                        im += f64::from(c.re) * s + f64::from(c.im) * co;
                    }
                    sum += (re * re + im * im).sqrt();
                }
                if sum > best.1 {
                    best = (bpm, sum, sum / alone.max(1e-9));
                }
            }
            base += grid;
        }
        (best.0, best.2, most)
    }
}

/// How similar a piece is to itself some time later.
struct Repeats {
    size: usize,
    there: Arc<dyn Fft<f32>>,
    back: Arc<dyn Fft<f32>>,
}

impl Repeats {
    fn new(size: usize) -> Self {
        let mut p = FftPlanner::new();
        Self {
            size,
            there: p.plan_fft_forward(size),
            back: p.plan_fft_inverse(size),
        }
    }

    fn of(&self, piece: &[f32]) -> Option<Vec<f32>> {
        let mean = piece.iter().sum::<f32>() / piece.len().max(1) as f32;
        let mut x: Vec<Complex32> = piece
            .iter()
            .map(|v| Complex32::new(v - mean, 0.0))
            .collect();
        x.resize(self.size, Complex32::default());
        self.there.process(&mut x);
        x.iter_mut()
            .for_each(|c| *c = Complex32::new(c.norm_sqr(), 0.0));
        self.back.process(&mut x);
        let whole = x[0].re;
        if whole <= 1e-3 * self.size as f32 {
            return None;
        }
        let n = piece.len();
        // less of it is left the longer the time is
        let one = |i: usize| x[i].re / whole * n as f32 / (n - i) as f32;
        Some((0..n / 2).map(one).collect())
    }
}
