//! What a file sounds like, as a fingerprint for AcoustID. The same as `fpcalc` makes.

use crate::n;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use md5::{Digest, Md5};
use rusty_chromaprint::{Configuration, FingerprintCompressor, Fingerprinter};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::audio::well_known::{
    CODEC_ID_AAC, CODEC_ID_MP1, CODEC_ID_MP2, CODEC_ID_MP3, CODEC_ID_OPUS, CODEC_ID_PCM_S16BE,
    CODEC_ID_PCM_S16LE, CODEC_ID_PCM_S24BE, CODEC_ID_PCM_S24LE, CODEC_ID_VORBIS,
};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

/// AcoustID knows the first two minutes.
const SECONDS: u64 = 120;
/// With less, everything sounds the same.
const LEAST_SECONDS: u64 = 10;
/// So many damaged pieces in a row: this is no music.
const MOST_ERRORS: u32 = 200;

/// Whether the sound of such a file can be read.
pub fn supported(path: &Path) -> bool {
    let e = path.extension().unwrap_or_default().to_string_lossy();
    matches!(
        e.to_lowercase().as_str(),
        "mp3"
            | "flac"
            | "ogg"
            | "oga"
            | "wav"
            | "wave"
            | "aif"
            | "aiff"
            | "aifc"
            | "aac"
            | "m4a"
            | "m4b"
            | "mp4"
            | "alac"
    )
}

pub fn fingerprint(path: &Path) -> Result<String, String> {
    if !supported(path) {
        return Err(n!("the sound of this file type cannot be read yet").to_owned());
    }
    // broken files should not end more than this
    std::panic::catch_unwind(|| read(path))
        .unwrap_or_else(|_| Err(n!("the sound cannot be read").to_owned()))
}

/// How decoding went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Decoded {
    pub rate: u32,
    pub frames: u64,
    /// How many there should be, if the file says so.
    pub declared: Option<u64>,
    /// Pieces that could not be decoded, without those at the very beginning: a cut MP3
    /// file lacks what came before.
    pub errors: u32,
    /// The file has a sum of its samples, and it is another one.
    pub wrong_sum: bool,
}

/// Decodes a file piece by piece, as long as `each` wants more. Damaged pieces are left out.
/// `verify`: also compute the sum, which takes a little longer.
fn decode(
    path: &Path,
    verify: bool,
    mut each: impl FnMut(&GenericAudioBufferRef<'_>) -> bool,
) -> Result<Decoded, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let source = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(e) = path.extension() {
        hint.with_extension(&e.to_string_lossy().to_lowercase());
    }
    let wrong = |e: Error| format!("the sound cannot be read: {e}");
    let (format, meta) = (FormatOptions::default(), MetadataOptions::default());
    let probe = symphonia::default::get_probe();
    let mut format = probe.probe(&hint, source, format, meta).map_err(wrong)?;
    let track = format.default_track(TrackType::Audio);
    let track = track.ok_or(n!("there is no sound in it"))?;
    let (id, declared) = (track.id, track.num_frames);
    let codec = track.codec_params.as_ref().and_then(|c| c.audio());
    let codec = codec.ok_or("the kind of sound is unknown")?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(codec, &AudioDecoderOptions::default().verify(verify))
        .map_err(wrong)?;
    let mut out = Decoded {
        declared,
        ..Decoded::default()
    };
    let mut errors = 0;
    let mut started = None;
    let mut whole = true;
    // an error is the end as well: of a damaged file
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        let sound = match decoder.decode(&packet) {
            Ok(s) => s,
            Err(Error::DecodeError(_) | Error::IoError(_)) if errors < MOST_ERRORS => {
                errors += 1;
                out.errors += u32::from(started.is_some());
                continue;
            }
            Err(_) => break,
        };
        errors = 0;
        let kind = (sound.spec().rate(), sound.spec().channels().count());
        if kind.0 == 0 || kind.1 == 0 {
            continue;
        }
        if *started.get_or_insert(kind) != kind || !each(&sound) {
            whole = false;
            break;
        }
        out.rate = kind.0;
        out.frames += sound.frames() as u64;
    }
    out.wrong_sum = verify && whole && decoder.finalize().verify_ok == Some(false);
    Ok(out)
}

fn read(path: &Path) -> Result<String, String> {
    let print = raw_print(path, SECONDS)?;
    let packed = FingerprintCompressor::from(&Configuration::preset_test2()).compress(&print);
    Ok(URL_SAFE_NO_PAD.encode(packed))
}

/// The fingerprint of so many seconds from the beginning, one number for each eighth of a
/// second.
pub(crate) fn raw_print(path: &Path, seconds: u64) -> Result<Vec<u32>, String> {
    if !supported(path) {
        return Err(n!("the sound of this file type cannot be read yet").to_owned());
    }
    std::panic::catch_unwind(|| numbers(path, seconds))
        .unwrap_or_else(|_| Err(n!("the sound cannot be read").to_owned()))
}

fn numbers(path: &Path, seconds: u64) -> Result<Vec<u32>, String> {
    let config = Configuration::preset_test2();
    let mut printer = Fingerprinter::new(&config);
    let (mut rate, mut frames) = (0, 0u64);
    let mut problem = None;
    let mut samples: Vec<i16> = Vec::new();
    decode(path, false, |sound| {
        let channels = sound.spec().channels().count();
        if rate == 0 {
            rate = sound.spec().rate();
            let channels = u32::try_from(channels).unwrap_or(0);
            if let Err(e) = printer.start(rate, channels) {
                problem = Some(e.to_string());
                return false;
            }
        }
        sound.copy_to_vec_interleaved(&mut samples);
        let left = (u64::from(rate) * seconds - frames) as usize;
        let now = (samples.len() / channels).min(left);
        printer.consume(&samples[..now * channels]);
        frames += now as u64;
        now < left
    })?;
    if let Some(e) = problem {
        return Err(e);
    }
    if frames < u64::from(rate.max(1)) * LEAST_SECONDS {
        return Err("too short to be recognized".to_owned());
    }
    printer.finish();
    Ok(printer.fingerprint().to_vec())
}

/// How good the sound can be at all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Quality {
    pub lossless: bool,
    pub rate: u32,
    /// Per sample; 0 where that says nothing.
    pub bits: u32,
}

pub fn quality(path: &Path) -> Option<Quality> {
    let read = || {
        let source = MediaSourceStream::new(
            Box::new(File::open(path).ok()?),
            MediaSourceStreamOptions::default(),
        );
        let mut hint = Hint::new();
        if let Some(e) = path.extension() {
            hint.with_extension(&e.to_string_lossy().to_lowercase());
        }
        let (format, meta) = (FormatOptions::default(), MetadataOptions::default());
        let format = symphonia::default::get_probe().probe(&hint, source, format, meta);
        let format = format.ok()?;
        let track = format.default_track(TrackType::Audio)?;
        let codec = track.codec_params.as_ref()?.audio()?;
        let lossy = [
            CODEC_ID_MP1,
            CODEC_ID_MP2,
            CODEC_ID_MP3,
            CODEC_ID_AAC,
            CODEC_ID_VORBIS,
            CODEC_ID_OPUS,
        ];
        let lossless = !lossy.contains(&codec.codec);
        Some(Quality {
            lossless,
            rate: codec.sample_rate.unwrap_or(0),
            bits: codec.bits_per_sample.filter(|_| lossless).unwrap_or(0),
        })
    };
    std::panic::catch_unwind(read).ok().flatten()
}

/// The whole sound in mono, handed over piece by piece with its rate.
pub(crate) fn mono(
    path: &Path,
    verify: bool,
    mut each: impl FnMut(u32, &[f32]) -> bool,
) -> Result<Decoded, String> {
    if !supported(path) {
        return Err(n!("the sound of this file type cannot be read yet").to_owned());
    }
    let mut samples: Vec<f32> = Vec::new();
    let mut one: Vec<f32> = Vec::new();
    decode(path, verify, |sound| {
        let channels = sound.spec().channels().count();
        sound.copy_to_vec_interleaved(&mut samples);
        one.clear();
        let part = 1.0 / channels as f32;
        one.extend(
            samples
                .chunks_exact(channels)
                .map(|c| c.iter().sum::<f32>() * part),
        );
        each(sound.spec().rate(), &one)
    })
}

/// MD5 of all samples as FLAC computes it, for WAV and AIFF with 16 or 24 bits.
pub fn digest(path: &Path) -> Option<String> {
    let e = path.extension()?.to_string_lossy().to_lowercase();
    if !matches!(e.as_str(), "wav" | "wave" | "aif" | "aiff") {
        return None;
    }
    std::panic::catch_unwind(|| samples(path)).ok().flatten()
}

fn samples(path: &Path) -> Option<String> {
    let source = File::open(path).ok()?;
    let source = MediaSourceStream::new(Box::new(source), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    hint.with_extension(&path.extension()?.to_string_lossy().to_lowercase());
    let (format, meta) = (FormatOptions::default(), MetadataOptions::default());
    let probe = symphonia::default::get_probe();
    let mut format = probe.probe(&hint, source, format, meta).ok()?;
    let track = format.default_track(TrackType::Audio)?;
    let id = track.id;
    let codec = track.codec_params.as_ref()?.audio()?.clone();
    // samples with a fraction have no equal in FLAC
    let bytes = match codec.codec {
        CODEC_ID_PCM_S16LE | CODEC_ID_PCM_S16BE => 2,
        CODEC_ID_PCM_S24LE | CODEC_ID_PCM_S24BE => 3,
        _ => return None,
    };
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&codec, &AudioDecoderOptions::default())
        .ok()?;
    let mut sum = Md5::new();
    let mut samples: Vec<i32> = Vec::new();
    let mut raw = Vec::new();
    while let Some(packet) = format.next_packet().ok()? {
        if packet.track_id != id {
            continue;
        }
        decoder
            .decode(&packet)
            .ok()?
            .copy_to_vec_interleaved(&mut samples);
        raw.clear();
        for s in &samples {
            // the value is in the upper bytes
            raw.extend_from_slice(&s.to_le_bytes()[4 - bytes..]);
        }
        sum.update(&raw);
    }
    Some(sum.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// What a FLAC file says about its samples.
pub fn flac_digest(path: &Path) -> Option<String> {
    let mut head = Vec::new();
    File::open(path)
        .ok()?
        .take(64 << 10)
        .read_to_end(&mut head)
        .ok()?;
    // ID3v2 does not belong there, but exists
    let start = match head.starts_with(b"ID3") {
        true => head.windows(4).position(|w| w == b"fLaC")?,
        false => 0,
    };
    let info = head.get(start..start + 42)?;
    if !info.starts_with(b"fLaC") || info[4] & 0x7f != 0 {
        return None;
    }
    let sum = &info[26..42];
    let known = sum.iter().any(|b| *b != 0);
    known.then(|| sum.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chords, 11025 Hz: the rate at which nothing has to be converted.
    fn music(seconds: u32) -> Vec<u8> {
        let samples = seconds * 11025;
        let mut w = b"RIFF".to_vec();
        w.extend((36 + samples * 2).to_le_bytes());
        w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        w.extend(11025u32.to_le_bytes());
        w.extend(22050u32.to_le_bytes());
        w.extend(b"\x02\0\x10\0data");
        w.extend((samples * 2).to_le_bytes());
        // whole numbers only, so that it is the same everywhere
        let steps = [262, 330, 392, 440, 523, 294, 349, 587, 659, 220];
        for i in 0..samples {
            let n = (i / 5000) as usize;
            let saw = |f: u32| (i * f % 11025) as i32 - 5512;
            let v = saw(steps[n % 10]) + saw(steps[(n * 3 + 1) % 10]);
            w.extend((v as i16).to_le_bytes());
        }
        w
    }

    #[test]
    fn the_same_as_fpcalc() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.wav");
        std::fs::write(&file, music(12)).unwrap();
        if let Ok(to) = std::env::var("KEEP") {
            std::fs::copy(&file, to).unwrap();
        }
        assert_eq!(fingerprint(&file).unwrap(), FPCALC);
    }

    /// `fpcalc -plain` 1.5.1
    const FPCALC: &str = "AQAAS0s0JUuaKeib4Yx4XFLy4UWYCD30I3_Qle7w4eh1vE1QKjnhJcSNP0Y4EzryJNVx7RH8qzgnfDnuY09LlNaNZOmPPEd_HPvx4MeR-Aif4dzxRcpxhhziwSuE_LgedHeHK0CvGLXyBE_ywzPuI2_YQMORJ6kslNqXCM0vnDke4ZgfMkYY9kiGLj2e48f04kePF8kRfgAIFAGGEG0UpBY4Q5lBQxACBHOEAEAAAEIYKhgijhkNEFHIaGQItIQAQQFgAwDAiPPAEGYQAEgpITk";

    #[test]
    fn broken_files() {
        let dir = tempfile::tempdir().unwrap();
        let good = music(11);
        let mut seed = 5u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        };
        for e in ["mp3", "flac", "ogg", "wav", "aiff", "aac", "m4a"] {
            let file = dir.path().join(format!("x.{e}"));
            let mut damaged = good.clone();
            for i in (0..200).chain((200..damaged.len()).step_by(97)) {
                if i % 3 == 0 {
                    damaged[i] = noise();
                }
            }
            let random: Vec<u8> = (0..200_000).map(|_| noise()).collect();
            for data in [
                &b""[..],
                b"RIFF",
                b"\xff\xfb",
                b"fLaC\0",
                b"OggS",
                &damaged,
                &random,
                &good[..40],
            ] {
                std::fs::write(&file, data).unwrap();
                // whatever comes out, it comes
                let _ = fingerprint(&file);
            }
        }
        assert!(fingerprint(Path::new("x.opus")).is_err());
        assert!(fingerprint(&dir.path().join("none.mp3")).is_err());
    }
}
