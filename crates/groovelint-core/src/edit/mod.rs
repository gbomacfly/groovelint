//! Changing tags in music files.
//!
//! The rules for every change:
//! 1. The original is never opened for writing. A complete new file is built next
//!    to it, checked, and only then takes its place in one step.
//! 2. The check compares old and new: everything except the wanted field must be
//!    the same, otherwise the new file is thrown away.
//! 3. Files that cannot be handled safely are refused with a reason.

mod chunks;
mod comments;
mod field;
mod head;
pub mod id3v1;
pub(crate) mod id3v2;
mod picture;
mod place;
mod sound;
mod tail;
mod version;

pub use comments::Items;
pub(crate) use field::RECORDING;
pub use field::{Field, Fields};
pub use head::Head;
pub use picture::{image, with_front, Raw};
pub use place::{adopt, move_file, new_folder, repair};
pub use sound::same_sound;

use crate::i18n::tr;
use crate::track::main_tag;
use crate::{n, t};
use crate::{read_track, Track};
use chunks::{Chunks, Part};
use id3v2::Id3v2;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::mp4::{Atom, AtomData, AtomIdent, DataType, Ilst, Mp4File};
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OggPictureStorage, OpusFile, VorbisFile};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag, TagType};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{fchown, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use tail::Tail;

type Result<T> = std::result::Result<T, String>;

const MORE: &str = n!("the check failed: more than the wanted fields would change");
const UNSUPPORTED: &str = n!("this file type cannot be changed yet");
const TEMP_PREFIX: &str = ".groovelint-";

fn context<T, E: std::fmt::Display>(what: &str, r: std::result::Result<T, E>) -> Result<T> {
    r.map_err(|e| format!("{what}: {e}"))
}

/// The present values of these fields.
pub fn read(path: &Path, fields: impl Iterator<Item = Field> + Clone) -> Result<Fields> {
    let read = || -> Result<Fields> {
        let file = context(t!("reading tags"), crate::lenient::read(path))?;
        let mp4 = file.file_type() == FileType::Mp4;
        let tag = main_tag(&file);
        let mut own = fields
            .clone()
            .filter(|f| matches!(f, Field::Other(_)))
            .peekable();
        let own = match own.peek() {
            Some(_) => others(path)?,
            None => Fields::new(),
        };
        let texts: Vec<_> = match tag.map(Tag::tag_type) {
            Some(TagType::Ape) => {
                let mut file = context(t!("reading the file"), File::open(path))?;
                read_tail(&mut file)?.ape_texts().collect()
            }
            _ => Vec::new(),
        };
        let values = |f: Field| {
            if matches!(f, Field::Other(_)) {
                return own.get(&f).cloned().unwrap_or_default();
            }
            let of = |key: &ItemKey| -> Vec<String> {
                let items = tag.into_iter().flat_map(|t| t.get_items(*key));
                // comments with a description belong to other programs
                let items = items.filter(|i| f != Field::Comment || i.description().is_empty());
                let values = items.filter_map(|i| i.value().text());
                let values = values.filter(|v| crate::track::says_something(f, v));
                distinct(values.map(str::to_owned))
            };
            let mut all = f.keys().iter().map(of);
            let found = all.find(|v| !v.is_empty());
            let ape = || {
                let mut all = texts
                    .iter()
                    .filter(|(n, _)| f.ape().iter().any(|k| k.eq_ignore_ascii_case(n)));
                all.next().map(|(_, v)| distinct(v.iter().cloned()))
            };
            // not every name in APE tags is known there
            let found = found.or_else(ape);
            match (f, found) {
                (Field::Bpm, None) if mp4 => mp4_bpm(path).into_iter().collect(),
                (_, found) => found.unwrap_or_default(),
            }
        };
        Ok(fields.clone().map(|f| (f, values(f))).collect())
    };
    let read = std::panic::AssertUnwindSafe(read);
    std::panic::catch_unwind(read).unwrap_or_else(|_| Err(t!("the tag parser crashed").to_owned()))
}

/// All fields that are not on the list and have a text.
pub fn others(path: &Path) -> Result<Fields> {
    let read = || -> Result<Fields> {
        let mut out = Fields::new();
        let mut add = |name: &str, values: Vec<String>| {
            let Some(field) = Field::other(name) else {
                return;
            };
            let all: &mut Vec<String> = out.entry(field).or_default();
            let new = values.into_iter().filter(|v| !v.is_empty());
            *all = distinct(std::mem::take(all).into_iter().chain(new));
        };
        let mut file = context(t!("reading the file"), File::open(path))?;
        let options = as_stored();
        let what = t!("reading tags");
        // while it is being written, the name does not tell
        let kind = format(path).or_else(|| match Probe::open(path).ok()?.guess_file_type() {
            Ok(p) => format_of(p.file_type()?),
            Err(_) => None,
        });
        match kind {
            Some(Format::Ape) => {
                for (name, values) in read_tail(&mut file)?.ape_texts() {
                    add(&name, values);
                }
            }
            Some(kind) if kind.has_id3() => {
                let Some(mut head) = head_in(&mut file, kind)? else {
                    if matches!(kind, Format::Mp3 | Format::Aac) {
                        for (name, values) in read_tail(&mut file)?.ape_texts() {
                            add(&name, values);
                        }
                    }
                    return Ok(out);
                };
                if head.version() == 2 {
                    // only to look at it
                    head = version::convert(&head, 3, &[]).unwrap_or(head);
                }
                add("LYRICS", head.lyrics());
                for (name, frame) in field::common() {
                    if frame == b"USLT" {
                        continue; // not only a text
                    }
                    if frame[0] == b'W' {
                        add(name, head.addresses(*frame));
                        continue;
                    }
                    if let Some(text) = head.text(*frame) {
                        add(name, text.split('\0').map(str::to_owned).collect());
                    }
                }
                for (name, role) in field::PEOPLE {
                    add(name, head.people(role));
                }
                for (name, value) in head.entries() {
                    add(&name, vec![value]);
                }
                let recording = head.recording();
                let has_recording = !recording.is_empty();
                add(RECORDING, recording);
                for (name, values) in head.named() {
                    // the frame of its own counts
                    let own = |(n, f): (&str, &[u8; 4])| {
                        let there = match f {
                            b"USLT" => !head.lyrics().is_empty(),
                            f => head.has(*f),
                        };
                        there && n.eq_ignore_ascii_case(&name)
                    };
                    let recording = has_recording && name.eq_ignore_ascii_case(RECORDING);
                    let role = field::PEOPLE
                        .iter()
                        .find(|p| p.0.eq_ignore_ascii_case(&name));
                    let other =
                        role.is_some_and(|p| !head.people(p.1).is_empty()) || head.has_entry(&name);
                    if !recording && !other && !field::common().any(own) {
                        add(&name, values);
                    }
                }
            }
            Some(Format::Mp4) => {
                let f = context(what, Mp4File::read_from(&mut file, options))?;
                for atom in f.ilst().into_iter().flatten() {
                    let name = match atom.ident() {
                        AtomIdent::Freeform { mean, name } if mean == ITUNES => name.as_ref(),
                        AtomIdent::Fourcc(id) => match field::common_mp4(*id) {
                            Some(name) => name,
                            None => continue,
                        },
                        AtomIdent::Freeform { .. } => continue,
                    };
                    let texts = atom.data().filter_map(|d| match d {
                        AtomData::UTF8(t) | AtomData::UTF16(t) => Some(t.clone()),
                        other => number_in(other).map(|n| n.to_string()),
                    });
                    add(name, texts.collect());
                }
            }
            Some(format) => {
                for (name, value) in all_comments(&mut file, format)? {
                    add(&name, vec![value]);
                }
            }
            None => {}
        }
        out.retain(|_, v| !v.is_empty());
        Ok(out)
    };
    std::panic::catch_unwind(read).unwrap_or_else(|_| Err(t!("the tag parser crashed").to_owned()))
}

/// Who defines the free-form entries of M4A files that everybody uses.
const ITUNES: &str = "com.apple.iTunes";

/// The same value under two names, or twice, counts once.
pub(crate) fn distinct(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in values {
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// Fields the way `read` returns them. Journals of old versions have repeated values.
pub fn tidy(fields: &Fields) -> Fields {
    let one = |(f, v): (&Field, &Vec<String>)| (*f, distinct(v.iter().cloned()));
    fields.iter().map(one).collect()
}

/// What else is in a file, only for showing it.
#[derive(Debug, Default)]
pub struct Details {
    /// Such as "MP3, 320 kbit/s, 44.1 kHz, stereo".
    pub sound: String,
    /// Tags that are no `Field`, and data of other programs.
    pub others: Vec<(String, String)>,
}

/// How a file was made.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sound {
    /// In Hz.
    pub rate: Option<u32>,
    pub bits: Option<u8>,
}

pub fn sound(path: &Path) -> Option<Sound> {
    let read = || {
        let file = crate::lenient::read(path).ok()?;
        let p = file.properties();
        Some(Sound {
            rate: p.sample_rate(),
            bits: p.bit_depth(),
        })
    };
    std::panic::catch_unwind(read).ok().flatten()
}

pub fn details(path: &Path) -> Result<Details> {
    let read = || -> Result<Details> {
        let file = context(t!("reading tags"), crate::lenient::read(path))?;
        let p = file.properties();
        let kind = path.extension().unwrap_or_default().to_string_lossy();
        let mut sound = vec![kind.to_uppercase()];
        sound.extend(p.audio_bitrate().map(|b| format!("{b} kbit/s")));
        sound.extend(p.sample_rate().map(|r| t!("{} kHz", f64::from(r) / 1000.0)));
        sound.extend(p.bit_depth().map(|b| t!("{} bit", b)));
        sound.extend(p.channels().map(|c| match c {
            1 => "mono".to_owned(),
            2 => "stereo".to_owned(),
            n => t!("{} channels", n),
        }));
        let known: Vec<ItemKey> = Field::ALL.iter().flat_map(|f| f.keys()).copied().collect();
        let own = self::others(path)?;
        let offered = |name: &str| Field::other(name).is_some_and(|f| own.contains_key(&f));
        let own: Vec<&String> = own.values().flatten().collect();
        let mut others = Vec::new();
        let tag = main_tag(&file);
        for item in tag.into_iter().flat_map(|t| t.items()) {
            let about = item.description();
            if known.contains(&item.key()) && (item.key() != ItemKey::Comment || about.is_empty()) {
                continue;
            }
            let value = item.value();
            if let Some(text) = value.text().or_else(|| value.locator()) {
                if item.key() == ItemKey::AppleXid {
                    continue; // on offer as "xid"
                }
                // the stars are, but not how often it was played
                let played = item.key() == ItemKey::Popularimeter && !text.ends_with("|0");
                if !played && own.iter().any(|v| *v == text) {
                    continue; // on offer as a field
                }
                let name = match about {
                    "" => format!("{:?}", item.key()),
                    about => format!("{:?} ({about})", item.key()),
                };
                let rated = item.key() == ItemKey::Popularimeter && !played;
                if offered(&name) || rated {
                    continue;
                }
                others.push((name, text.to_owned()));
            }
        }
        sound.extend(id3v2_version(path).map(|v| format!("ID3v2.{v}")));
        if let Some(kind) = format(path).filter(|f| f.has_id3()) {
            let mut file = context(t!("reading the file"), File::open(path))?;
            let head = head_in(&mut file, kind)?;
            let all = head.iter().flat_map(|h| h.programs());
            others.extend(all.filter(|(name, _)| !offered(name)));
        }
        Ok(Details {
            sound: sound.join(", "),
            others,
        })
    };
    std::panic::catch_unwind(read).unwrap_or_else(|_| Err(t!("the tag parser crashed").to_owned()))
}

/// The number in an entry of an M4A file. Some programs leave out that it is one.
fn number_in(data: &AtomData) -> Option<i64> {
    Some(match data {
        AtomData::SignedInteger(n) => i64::from(*n),
        AtomData::UnsignedInteger(n) => i64::from(*n),
        AtomData::Bool(b) => i64::from(*b),
        AtomData::Unknown { data, .. } if matches!(data.len(), 1..=7) => {
            data.iter().fold(0, |n, b| n << 8 | i64::from(*b))
        }
        AtomData::Unknown { data, .. } => i64::from_be_bytes(data.as_slice().try_into().ok()?),
        _ => return None,
    })
}

/// The common tag view leaves out numbers.
pub(crate) fn mp4_bpm(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let file = Mp4File::read_from(&mut file, ParseOptions::new()).ok()?;
    let atom = file.ilst()?.get(&AtomIdent::Fourcc(*b"tmpo"))?;
    let number = number_in(atom.data().next()?)?;
    (number > 0).then(|| number.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Mp3,
    Flac,
    Mp4,
    Opus,
    Vorbis,
    /// These have the tags of an MP3 file.
    Aac,
    Wav,
    Aiff,
    Dff,
    Dsf,
    /// And everything with an APE tag at the end: Monkey's Audio, Musepack and WavPack.
    Ape,
}

impl Format {
    fn has_id3(self) -> bool {
        use Format::{Aac, Aiff, Dff, Dsf, Mp3, Wav};
        matches!(self, Mp3 | Aac | Wav | Aiff | Dff | Dsf)
    }
}

fn format(path: &Path) -> Option<Format> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "mp3" => Format::Mp3,
        "flac" => Format::Flac,
        "m4a" | "m4b" => Format::Mp4,
        "opus" => Format::Opus,
        "ogg" | "oga" => Format::Vorbis,
        "aac" => Format::Aac,
        "wav" => Format::Wav,
        "aif" | "aiff" => Format::Aiff,
        "dff" => Format::Dff,
        "dsf" => Format::Dsf,
        "ape" | "mpc" | "wv" => Format::Ape,
        _ => return None,
    })
}

fn format_of(kind: FileType) -> Option<Format> {
    Some(match kind {
        FileType::Mpeg => Format::Mp3,
        FileType::Flac => Format::Flac,
        FileType::Mp4 => Format::Mp4,
        FileType::Opus => Format::Opus,
        FileType::Vorbis => Format::Vorbis,
        FileType::Aac => Format::Aac,
        FileType::Wav => Format::Wav,
        FileType::Aiff => Format::Aiff,
        FileType::Dff => Format::Dff,
        FileType::Dsf => Format::Dsf,
        FileType::Ape | FileType::Mpc | FileType::WavPack => Format::Ape,
        _ => return None,
    })
}

/// Whether files of this type can be changed at all, judging by the name.
pub fn supported(path: &Path) -> bool {
    format(path).is_some()
}

/// Tries it: neither permissions nor a read-only mount can be judged otherwise.
pub fn folder_writable(folder: &Path) -> Result<()> {
    let probe = folder.join(format!("{TEMP_PREFIX}test"));
    context(t!("the folder is not writable"), File::create(&probe))?;
    context(t!("the folder is not writable"), fs::remove_file(&probe))
}

/// Name of the new file until it takes the place of the original.
pub fn temp_file(path: &Path, change: i64) -> PathBuf {
    path.with_file_name(format!("{TEMP_PREFIX}{change}.tmp"))
}

/// The embedded pictures of a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pictures {
    pub raw: Vec<Raw>,
    /// Size of the ID3v2 tag. Undoing restores it, or the space of a removed
    /// cover would stay in the file.
    pub area: Option<usize>,
}

pub fn read_pictures(path: &Path) -> Result<Pictures> {
    let format = format(path).ok_or(tr(UNSUPPORTED))?;
    let mut file = context(t!("reading the file"), File::open(path))?;
    std::panic::catch_unwind(move || pictures(&mut file, format))
        .unwrap_or_else(|_| Err(t!("the tag parser crashed").to_owned()))
}

/// The front cover as it has to be stored in this file.
pub fn front(path: &Path, image: &[u8]) -> Result<Raw> {
    picture::front(format(path).ok_or(tr(UNSUPPORTED))?, image)
}

/// What a change sets. Everything else must stay the same.
#[derive(Clone, Copy)]
struct Wanted<'a> {
    fields: &'a Fields,
    pictures: Option<&'a Pictures>,
    /// The ID3v1 tag, or that there is to be none.
    id3v1: Option<Option<&'a [u8]>>,
    /// The exact entries for these fields in FLAC and Ogg files.
    items: Option<&'a Items>,
    /// The whole ID3v2 tag, which has to say the same as before.
    head: Option<&'a Id3v2>,
}

/// Sets these fields and nothing else. `change` only serves to name the temporary
/// file.
pub fn write(path: &Path, change: i64, fields: &Fields) -> Result<()> {
    let format = format(path).ok_or(tr(UNSUPPORTED))?;
    let wanted = Wanted {
        fields: &tidy(fields),
        pictures: None,
        id3v1: None,
        items: None,
        head: None,
    };
    replace(path, change, |temp| build(path, temp, format, wanted))
}

fn has_comments(format: Format) -> bool {
    matches!(format, Format::Flac | Format::Opus | Format::Vorbis)
}

/// The entries for these fields as they are in the file, and how `after` would change
/// them. `None` for other types of files.
pub fn items(path: &Path, after: &Fields) -> Result<Option<(Items, Items)>> {
    let Some(format) = format(path).filter(|f| has_comments(*f)) else {
        return Ok(None);
    };
    let mut file = context(t!("reading the file"), File::open(path))?;
    let read = std::panic::AssertUnwindSafe(|| items_of(&mut file, format, after));
    let old = std::panic::catch_unwind(read)
        .unwrap_or_else(|_| Err(t!("the tag parser crashed").to_owned()))?;
    let new = comments::change(old.clone(), after);
    Ok(Some((old, new)))
}

fn items_of(file: &mut File, format: Format, fields: &Fields) -> Result<Items> {
    let mut all = all_comments(file, format)?;
    all.retain(|(k, _)| fields.keys().any(|f| comments::touches(*f, k)));
    Ok(all)
}

fn all_comments(file: &mut File, format: Format) -> Result<Items> {
    context(t!("reading tags"), file.rewind())?;
    let all = |c: &VorbisComments| -> Items {
        let items = c.items();
        items.map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
    };
    Ok(match format {
        Format::Flac => {
            let f = context(t!("reading tags"), FlacFile::read_from(file, as_stored()))?;
            f.vorbis_comments().map(all).unwrap_or_default()
        }
        Format::Opus => {
            let f = context(t!("reading tags"), OpusFile::read_from(file, as_stored()))?;
            all(f.vorbis_comments())
        }
        Format::Vorbis => {
            let f = context(t!("reading tags"), VorbisFile::read_from(file, as_stored()))?;
            all(f.vorbis_comments())
        }
        _ => Vec::new(),
    })
}

/// Sets fields of FLAC and Ogg files by their exact entries.
pub fn write_items(path: &Path, change: i64, fields: &Fields, items: &Items) -> Result<()> {
    let format = format(path)
        .filter(|f| has_comments(*f))
        .ok_or(tr(UNSUPPORTED))?;
    let wanted = Wanted {
        fields: &tidy(fields),
        pictures: None,
        id3v1: None,
        items: Some(items),
        head: None,
    };
    replace(path, change, |temp| build(path, temp, format, wanted))
}

/// "3/12" in one entry must not become two just because the title changes.
fn as_stored() -> ParseOptions {
    let mut options = ParseOptions::new();
    options.implicit_conversions(false);
    options
}

/// Sets fields of ID3v2 and replaces the whole ID3v1 tag, in MP3 files.
pub fn write_id3(path: &Path, change: i64, fields: &Fields, id3v1: Option<&[u8]>) -> Result<()> {
    if !is_mp3(path) {
        return Err(t!("only MP3 files have ID3v1 tags").to_owned());
    }
    let wanted = Wanted {
        fields: &tidy(fields),
        pictures: None,
        id3v1: Some(id3v1),
        items: None,
        head: None,
    };
    replace(path, change, |temp| build(path, temp, Format::Mp3, wanted))
}

const OLD_VERSION: &str =
    n!("ID3v2.2 tags have to be converted first, with “ID3 version” in the file browser");

/// Whether files with this name have ID3v2 tags.
pub fn has_id3v2(path: &Path) -> bool {
    format(path).is_some_and(Format::has_id3)
}

/// The version of the ID3v2 tag of a file: 2, 3 or 4.
pub fn id3v2_version(path: &Path) -> Option<u8> {
    let kind = format(path).filter(|f| f.has_id3())?;
    let mut file = File::open(path).ok()?;
    if matches!(kind, Format::Mp3 | Format::Aac) {
        let mut start = [0; id3v2::HEADER];
        file.read_exact(&mut start).ok()?;
        return start.starts_with(b"ID3").then_some(start[3]);
    }
    Some(head_in(&mut file, kind).ok()??.version())
}

fn head_of(path: &Path) -> Result<Id3v2> {
    let mut file = context(t!("reading the file"), File::open(path))?;
    let head = head_in(&mut file, format(path).ok_or(tr(UNSUPPORTED))?)?;
    head.ok_or_else(|| t!("the file has no ID3v2 tag").to_owned())
}

/// The present tag and what it becomes in this version.
pub fn converted(path: &Path, version: u8) -> Result<(Head, Head)> {
    let old = head_of(path)?;
    let genres = read(path, [Field::Genre].into_iter())?;
    let new = version::convert(&old, version, &genres[&Field::Genre])?;
    // with its real size
    let new = Id3v2::parse(&new.to_bytes()?)?;
    Ok((Head::new(&old, &new), Head::new(&new, &old)))
}

pub fn has_head(path: &Path, head: &Head) -> Result<bool> {
    Ok(head.is(&head_of(path)?))
}

/// Replaces the ID3v2 tag by one that says the same in another version.
pub fn write_head(path: &Path, change: i64, head: &Head) -> Result<()> {
    let new = head.restore(&head_of(path)?);
    let new = new.ok_or(t!(
        "the file no longer has the pictures or other data of this tag"
    ))?;
    let wanted = Wanted {
        fields: &Fields::new(),
        pictures: None,
        id3v1: None,
        items: None,
        head: Some(&new),
    };
    let format = format(path).ok_or(tr(UNSUPPORTED))?;
    replace(path, change, |temp| build(path, temp, format, wanted))
}

fn is_traktor(f: &id3v2::Frame) -> bool {
    f.id == *b"PRIV" && f.data.starts_with(crate::traktor::OWNER)
}

/// What Traktor has written into the file, without the name in front of it.
pub(crate) fn traktor(path: &Path) -> Result<Option<Vec<u8>>> {
    if !has_id3v2(path) {
        return Err(
            t!("this only works for files with ID3v2 tags, such as MP3 and AIFF").to_owned(),
        );
    }
    let mut file = context(t!("reading the file"), File::open(path))?;
    let head = head_in(&mut file, format(path).ok_or(tr(UNSUPPORTED))?)?;
    let head = head.into_iter().flat_map(|h| h.frames);
    let mut found = head.filter(is_traktor);
    Ok(found
        .next()
        .map(|f| f.data[crate::traktor::OWNER.len()..].to_vec()))
}

/// Whether Traktor has written its data into the file.
pub fn knows_traktor(path: &Path) -> bool {
    traktor(path).is_ok_and(|d| d.is_some())
}

/// Replaces the list of cue points in it.
pub(crate) fn write_traktor(path: &Path, change: i64, list: &[u8], size: usize) -> Result<()> {
    let mut new = head_of(path)?;
    let frame = new.frames.iter_mut().find(|f| is_traktor(f));
    let frame = frame.ok_or_else(|| t!("the file has no data of Traktor").to_owned())?;
    let owner = crate::traktor::OWNER;
    let data = crate::traktor::with_list(&frame.data[owner.len()..], list, size)?;
    frame.data = [owner, &data].concat();
    let wanted = Wanted {
        fields: &Fields::new(),
        pictures: None,
        id3v1: None,
        items: None,
        head: Some(&new),
    };
    let format = format(path).ok_or(tr(UNSUPPORTED))?;
    replace(path, change, |temp| build(path, temp, format, wanted))
}

/// Everything the tag parser finds, to compare two versions of a tag.
fn all_values(path: &Path) -> Result<Vec<String>> {
    let file = context(t!("reading tags"), crate::lenient::read(path))?;
    let tag = main_tag(&file);
    let items = tag.into_iter().flat_map(|t| t.items());
    // dates have other frames in v2.4 and are compared as part of the track
    let items = items.filter(|i| !matches!(i.key(), ItemKey::Year | ItemKey::RecordingDate));
    let mut out: Vec<String> = items
        .map(|i| format!("{:?} {} {:?}", i.key(), i.description(), i.value()))
        .collect();
    let pictures = tag.into_iter().flat_map(|t| t.pictures());
    out.extend(pictures.map(|p| crate::journal::hash(p.data())));
    out.sort();
    // a year can be there twice, in the frames of both versions
    out.dedup();
    Ok(out)
}

pub fn is_mp3(path: &Path) -> bool {
    format(path) == Some(Format::Mp3)
}

/// The ID3v1 tag of an MP3 file.
pub fn read_id3v1(path: &Path) -> Result<Option<Vec<u8>>> {
    let mut file = context(t!("reading the file"), File::open(path))?;
    Ok(read_mp3(&mut file)?.tail.id3v1().map(<[u8]>::to_vec))
}

/// Replaces all embedded pictures and nothing else.
pub fn write_pictures(path: &Path, change: i64, pictures: &Pictures) -> Result<()> {
    let format = format(path).ok_or(tr(UNSUPPORTED))?;
    let wanted = Wanted {
        fields: &Fields::new(),
        pictures: Some(pictures),
        id3v1: None,
        items: None,
        head: None,
    };
    replace(path, change, |temp| build(path, temp, format, wanted))
}

/// The content of a cover file; `None` if there is none.
pub fn read_file(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(m) if !m.is_file() => Err(t!("not a regular file").to_owned()),
        _ => context(t!("reading the file"), fs::read(path)).map(Some),
    }
}

/// Creates, replaces or, with `None`, removes a cover file or playlist.
pub fn write_file(path: &Path, change: i64, data: Option<&[u8]>) -> Result<()> {
    let exists = read_file(path)?.is_some();
    let Some(data) = data else {
        if exists {
            context(t!("removing the file"), fs::remove_file(path))?;
            sync_folder(path);
        }
        return Ok(());
    };
    place::folder_for(path)?;
    let build = |temp: &Path| {
        let mut new = context(t!("creating the new file"), File::create(temp))?;
        context("writing", new.write_all(data))?;
        if exists {
            let old = context(t!("reading the file"), File::open(path))?;
            copy_attributes(path, &old, &new)?;
        }
        context(t!("writing to disk"), new.sync_all())
    };
    if exists {
        return replace(path, change, build);
    }
    let temp = temp_file(path, change);
    let result =
        build(&temp).and_then(|()| context(t!("creating the file"), fs::rename(&temp, path)));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    sync_folder(path);
    result
}

/// Lets `build` create the new file and puts it in the place of the old one.
fn replace(path: &Path, change: i64, build: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let before = context(t!("reading the file"), fs::symlink_metadata(path))?;
    if !before.is_file() {
        return Err(t!("not a regular file").to_owned());
    }
    if before.nlink() > 1 {
        return Err(t!("the file has hard links, for example a running torrent").to_owned());
    }
    let temp = temp_file(path, change);
    let build = std::panic::AssertUnwindSafe(|| build(&temp));
    let result = std::panic::catch_unwind(build)
        .unwrap_or_else(|_| Err(t!("the tag parser crashed on this file").to_owned()))
        .and_then(|()| {
            let after = context(t!("reading the file"), fs::symlink_metadata(path))?;
            if (after.mtime_nsec(), after.mtime(), after.size(), after.ino())
                != (
                    before.mtime_nsec(),
                    before.mtime(),
                    before.size(),
                    before.ino(),
                )
            {
                return Err(t!("another program is changing the file right now").to_owned());
            }
            context(t!("replacing the file"), fs::rename(&temp, path))
        });
    if result.is_err() {
        let _ = fs::remove_file(&temp);
        return result;
    }
    sync_folder(path);
    Ok(())
}

/// Makes a rename survive a power failure.
fn sync_folder(path: &Path) {
    if let Some(Ok(dir)) = path.parent().map(File::open) {
        let _ = dir.sync_all();
    }
}

/// ID3v2.3 stores neither seconds nor time zones.
fn same_minute(is: &str, wanted: &str) -> bool {
    let digits = |t: &str| t.bytes().filter(u8::is_ascii_digit).collect::<Vec<_>>();
    let (is, wanted) = (digits(is), digits(wanted));
    is.len() == 12 && wanted.starts_with(&is)
}

fn build(path: &Path, temp: &Path, format: Format, wanted: Wanted<'_>) -> Result<()> {
    let fields = wanted.fields;
    let mut less_exact = None;
    let track = read_track(path)?;
    let mut old = context(t!("reading the file"), File::open(path))?;
    let mut new = context(
        t!("creating the new file"),
        File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(temp),
    )?;
    match format {
        Format::Mp3 | Format::Aac => mp3(path, &mut old, &mut new, &track, wanted)?,
        Format::Wav | Format::Aiff | Format::Dff => {
            in_chunks(path, &mut old, &mut new, format, wanted)?;
        }
        Format::Dsf => dsf(path, &mut old, &mut new, wanted)?,
        Format::Ape => ape(path, &mut old, &mut new, &track, wanted)?,
        _ => {
            context(t!("copying the file"), io::copy(&mut old, &mut new))?;
            let before = snapshot(&mut old, format, wanted)?;
            change(&mut new, format, wanted)?;
            if snapshot(&mut new, format, wanted)? != before {
                return Err(tr(MORE).to_owned());
            }
            if let Some(items) = wanted.items {
                let sorted = |mut i: Items| {
                    i.sort();
                    i
                };
                if sorted(items_of(&mut new, format, fields)?) != sorted(items.clone()) {
                    return Err(tr(MORE).to_owned());
                }
            }
        }
    }
    let mut found = read(temp, fields.keys().copied())?;
    let date = |f: &Fields| f.get(&Field::Date)?.first().cloned();
    let dates = date(&found).zip(date(fields));
    if let Some((found_date, _)) = dates.filter(|(is, wanted)| same_minute(is, wanted)) {
        found.insert(Field::Date, fields[&Field::Date].clone());
        less_exact = Some(found_date);
    }
    // some formats keep only the number: "01" is read back as "1"
    let mut numbers = Vec::new();
    for f in [
        Field::TrackNumber,
        Field::TrackTotal,
        Field::DiscNumber,
        Field::DiscTotal,
    ] {
        if let (Some([is]), Some([to])) = (
            found.get(&f).map(Vec::as_slice),
            fields.get(&f).map(Vec::as_slice),
        ) {
            let number = |t: &str| t.parse::<u32>().ok();
            if is != to && number(is).is_some() && number(is) == number(to) {
                numbers.push((f, vec![is.clone()]));
            }
        }
    }
    for (f, _) in &numbers {
        found.insert(*f, fields[f].clone());
    }
    if found != *fields {
        return Err(t!("the check failed: the new values are not read back correctly").to_owned());
    }
    // the same view as everywhere else in the program
    let is = read_track(temp)?;
    let mut expected = track;
    if let Some(p) = wanted.pictures {
        if pictures(&mut new, format)?.raw != p.raw
            || (is.embedded_pictures == 0) != p.raw.is_empty()
        {
            return Err(t!("the check failed: the picture is not read back correctly").to_owned());
        }
        expected.embedded_pictures = is.embedded_pictures;
        expected.embedded_pixels = is.embedded_pixels;
    }
    if wanted.head.is_some() && all_values(temp)? != all_values(path)? {
        return Err(t!("the check failed: the converted tag would say something else").to_owned());
    }
    for (field, values) in fields {
        field.set(&mut expected, values);
    }
    for (field, values) in &numbers {
        field.set(&mut expected, values);
    }
    expected.several = is.several;
    // a field of its own for the scan, but not on the list
    let release = |f: &&Field| {
        let name = f.name().replace(' ', "").to_lowercase();
        matches!(f, Field::Other(_))
            && matches!(&*name, "musicbrainzalbumid" | "musicbrainz_albumid")
    };
    if let Some(f) = fields.keys().find(release) {
        if is.mb_release_id.as_ref() == fields[f].first() {
            expected.mb_release_id.clone_from(&is.mb_release_id);
        }
    }
    if less_exact.is_some() {
        expected.date = less_exact;
    }
    // here it is calculated from the size of the file
    if format == Format::Aac && (expected.duration_ms - is.duration_ms).abs() < 100 {
        expected.duration_ms = is.duration_ms;
    }
    let mut is = is;
    if wanted.head.is_some() {
        // "(26)Ambient" counts as two genres of the same name
        for t in [&mut is, &mut expected] {
            let names = t
                .genre
                .iter()
                .flat_map(|g| g.split('\0'))
                .map(str::to_owned);
            let names = distinct(names).join("\0");
            t.genre = t.genre.is_some().then_some(names);
        }
        // a year in the frame of the other version, which only now counts
        expected.date = expected.date.or_else(|| is.date.clone());
        // and when that is taken back
        let year = |h: &Id3v2| h.version() == 4 && !h.has(*b"TDRC") && h.has(*b"TYER");
        if is.date.is_none() && wanted.head.is_some_and(year) {
            expected.date = None;
        }
    }
    if is != expected {
        return Err(tr(MORE).to_owned());
    }
    copy_attributes(path, &old, &new)?;
    context(t!("writing to disk"), new.sync_all())
}

fn copy_attributes(path: &Path, old: &File, new: &File) -> Result<()> {
    let (was, is) = (
        context(t!("reading the file"), old.metadata())?,
        context(t!("reading the file"), new.metadata())?,
    );
    if (was.uid(), was.gid()) != (is.uid(), is.gid()) {
        // a different owner could lock other programs out
        let kept = fchown(new, Some(was.uid()), Some(was.gid()));
        if kept.is_err() && was.uid() == is.uid() {
            // only root may give a file to a group without being in it
            return Err(t!(
                "the file belongs to group {}, and groovelint is not in it. With Docker, `group_add` puts it there",
                was.gid()
            ));
        }
        context(t!("keeping the owner of the file"), kept)?;
    }
    copy_mode(&was, new)?;
    copy_xattrs(path, old, new)
}

fn copy_mode(was: &fs::Metadata, new: &File) -> Result<()> {
    let mode = fs::Permissions::from_mode(was.mode() & 0o7777);
    context(t!("keeping the permissions"), new.set_permissions(mode))
}

fn copy_xattrs(path: &Path, old: &File, new: &File) -> Result<()> {
    use xattr::FileExt;
    // file systems without extended attributes report an error here
    for name in xattr::list(path).into_iter().flatten() {
        if name.to_string_lossy().starts_with("security.") {
            continue; // set by the system
        }
        if let Ok(Some(value)) = old.get_xattr(&name) {
            context(
                t!("keeping the extended attributes"),
                new.set_xattr(&name, &value),
            )?;
        }
    }
    Ok(())
}

fn read_at(file: &mut File, at: u64, length: usize) -> Result<Vec<u8>> {
    let mut data = vec![0; length];
    context(t!("reading the file"), file.seek(SeekFrom::Start(at)))?;
    context(t!("reading the file"), file.read_exact(&mut data))?;
    Ok(data)
}

/// `rest`: how much of the file can be old tags.
fn tail_of(file: &mut File, size: u64, rest: u64) -> Result<Tail> {
    // ID3v1 and the APE footer
    let end = rest.min(160);
    let end = read_at(file, size - end, end as usize)?;
    let needed = Tail::needed(&end) as u64;
    if needed > rest {
        return Err(t!("damaged APE tag").to_owned());
    }
    // the header of the APE tag is not part of its size
    let length = (needed + 32).min(rest);
    Tail::parse(&read_at(file, size - length, length as usize)?)
}

struct Mp3 {
    head: Option<Id3v2>,
    tail: Tail,
    /// Position and length of everything in between.
    audio: (u64, u64),
}

/// The ID3v2 tag, wherever this format has it.
fn head_in(file: &mut File, format: Format) -> Result<Option<Id3v2>> {
    match format {
        Format::Mp3 | Format::Aac => Ok(read_mp3(file)?.head),
        Format::Dsf => Ok(read_dsf(file)?.0),
        _ => {
            let all = Chunks::read(file, format)?;
            let Some(i) = all.id3()? else {
                return Ok(None);
            };
            whole_tag(&all.data(file, &all.list[i])?)
        }
    }
}

/// A tag that has to fill all of these bytes.
fn whole_tag(data: &[u8]) -> Result<Option<Id3v2>> {
    if data.is_empty() {
        return Ok(None);
    }
    let area = id3v2::area(data)?.filter(|a| *a <= data.len());
    let area = area.ok_or(t!("damaged ID3v2 tag"))?;
    if data[area..].iter().any(|b| *b != 0) {
        return Err(t!("there is something behind the ID3v2 tag").to_owned());
    }
    let mut head = Id3v2::parse(&data[..area])?;
    // unused space, which undoing restores as well
    head.area = data.len();
    Ok(Some(head))
}

/// The tag of a DSF file, and where it starts or would start.
fn read_dsf(file: &mut File) -> Result<(Option<Id3v2>, u64)> {
    let size = context(t!("reading the file"), file.metadata())?.len();
    let start = read_at(file, 0, 28.min(size) as usize)?;
    let number = |at: usize| {
        let b = start.get(at..at + 8).and_then(|b| b.try_into().ok());
        b.map(u64::from_le_bytes)
    };
    match (start.starts_with(b"DSD "), number(12), number(20)) {
        (true, Some(all), Some(0)) if all == size => Ok((None, size)),
        (true, Some(all), Some(at)) if all == size && (28..size).contains(&at) => {
            let length = usize::try_from(size - at).map_err(|e| e.to_string())?;
            Ok((whole_tag(&read_at(file, at, length)?)?, at))
        }
        _ => Err(t!("the parts of the file do not fit together").to_owned()),
    }
}

/// The pictures of an APE tag, the way an ID3v2 tag has them.
fn pictures_of_ape(file: &mut File) -> Result<Vec<Raw>> {
    let mut out = Vec::new();
    for p in read_tail(file)?.pictures() {
        let raw = picture::from_ape(&p);
        let image = picture::image(&raw).ok_or(t!("a damaged picture in the APE tag"))?;
        out.push(picture::front(Format::Mp3, image)?);
    }
    Ok(out)
}

/// The images in an APE tag; the tag parser leaves them out.
pub(crate) fn ape_images(path: &Path) -> Vec<Vec<u8>> {
    let read = || -> Result<Vec<Vec<u8>>> {
        let mut file = context(t!("reading the file"), File::open(path))?;
        let raw = read_tail(&mut file)?.pictures();
        let raw = raw.iter().map(|p| picture::from_ape(p));
        Ok(raw
            .filter_map(|r| picture::image(&r).map(<[u8]>::to_vec))
            .collect())
    };
    read().unwrap_or_default()
}

/// What is known about a file from other tags, for a new ID3v2 tag that hides them.
fn collected(path: &Path) -> Result<Id3v2> {
    let mut head = Id3v2::new();
    for (field, values) in read(path, Field::ALL.into_iter())?
        .into_iter()
        .chain(others(path)?)
    {
        if !values.is_empty() {
            set_id3(&mut head, field, &values)?;
        }
    }
    let mut file = context(t!("reading the file"), File::open(path))?;
    if matches!(format(path), Some(Format::Mp3 | Format::Aac)) {
        let raw = pictures_of_ape(&mut file)?;
        let frames = raw.iter().map(|r| picture::to_id3(r));
        head.set_frames(PICTURE, frames.collect::<Result<_>>()?);
    }
    Ok(head)
}

/// The tag with all changes. `first` is used if there is none yet.
fn new_head(
    old: Option<&Id3v2>,
    wanted: Wanted<'_>,
    first: impl FnOnce() -> Result<Id3v2>,
) -> Result<Id3v2> {
    let touched = !wanted.fields.is_empty() || wanted.pictures.is_some();
    let mut head = match (old, wanted.head) {
        (Some(_), Some(new)) => new.clone(),
        (Some(h), _) if h.version() == 2 && touched => return Err(tr(OLD_VERSION).to_owned()),
        (Some(h), _) => h.clone(),
        (None, _) => first()?,
    };
    for (field, values) in wanted.fields {
        set_id3(&mut head, *field, values)?;
    }
    if let Some(p) = wanted.pictures {
        let frames = p.raw.iter().map(|r| picture::to_id3(r));
        head.set_frames(PICTURE, frames.collect::<Result<_>>()?);
        head.fit(p.area);
    }
    Ok(head)
}

/// Whether nothing else in the tag has changed.
fn same_head(old: Option<&Id3v2>, new: Option<&Id3v2>, wanted: Wanted<'_>) -> bool {
    let fields = wanted.fields;
    let mut ids: Vec<_> = fields.keys().map(|f| f.id3v2()).collect();
    ids.retain(|id| *id != id3v2::NAMED);
    if fields.contains_key(&Field::Date) {
        ids.extend(id3v2::DATES);
    }
    if wanted.pictures.is_some() {
        ids.push(PICTURE);
    }
    let roles: Vec<&str> = fields.keys().filter_map(|f| f.role()).collect();
    let frames = |h: Option<&Id3v2>| -> Vec<id3v2::Frame> {
        let h = h.into_iter().flat_map(|h| h.without(&ids));
        let own = |f: &&id3v2::Frame| {
            let is = |k: &Field| {
                f.is_named(k.name())
                    || (k.is_recording() && f.is_recording())
                    || (k.entry().is_some() && f.is_entry(k.name()))
            };
            fields.keys().any(is)
        };
        h.filter(|f| !own(f))
            .filter_map(|f| f.without_roles(&roles))
            .collect()
    };
    match wanted.head {
        Some(h) => new.is_some_and(|c| c.frames == h.frames),
        None => old.is_none() || frames(new) == frames(old),
    }
}

fn in_chunks(
    path: &Path,
    old: &mut File,
    new: &mut File,
    format: Format,
    wanted: Wanted<'_>,
) -> Result<()> {
    let all = Chunks::read(old, format)?;
    let place = all.id3()?;
    let old_head = match place {
        Some(i) => whole_tag(&all.data(old, &all.list[i])?)?,
        None => None,
    };
    let head = new_head(old_head.as_ref(), wanted, || collected(path))?;
    let tag = head.to_bytes()?;
    let before = read(path, wanted.fields.keys().copied())?;
    let mut parts = Vec::new();
    for (i, chunk) in all.list.iter().enumerate() {
        if place == Some(i) {
            if !tag.is_empty() {
                parts.push(Part::New(chunk.id, tag.clone()));
            }
            continue;
        }
        parts.push(match all.texts(old, chunk, &before, wanted.fields)? {
            Some(data) => Part::New(chunk.id, data),
            None => Part::Same(chunk.clone()),
        });
    }
    if place.is_none() && !tag.is_empty() {
        parts.push(Part::New(all.new_id(), tag));
    }
    all.write(old, new, &parts)?;

    let check = Chunks::read(new, format)?;
    let head = head_in(new, format)?;
    let same = check.sound() == all.sound();
    match same && same_head(old_head.as_ref(), head.as_ref(), wanted) {
        true => Ok(()),
        false => Err(tr(MORE).to_owned()),
    }
}

fn dsf(path: &Path, old: &mut File, new: &mut File, wanted: Wanted<'_>) -> Result<()> {
    let (old_head, at) = read_dsf(old)?;
    let head = new_head(old_head.as_ref(), wanted, || collected(path))?;
    let tag = head.to_bytes()?;
    chunks::copy(old, new, 0, at)?;
    context("writing", new.write_all(&tag))?;
    context("writing", new.seek(SeekFrom::Start(12)))?;
    let size = at + tag.len() as u64;
    let place = if tag.is_empty() { 0 } else { at };
    let numbers = [size.to_le_bytes(), place.to_le_bytes()].concat();
    context("writing", new.write_all(&numbers))?;
    let (head, end) = read_dsf(new)?;
    match end == at && same_head(old_head.as_ref(), head.as_ref(), wanted) {
        true => Ok(()),
        false => Err(tr(MORE).to_owned()),
    }
}

/// The old tags at the end of a file.
fn read_tail(file: &mut File) -> Result<Tail> {
    let size = context(t!("reading the file"), file.metadata())?.len();
    tail_of(file, size, size)
}

fn ape(
    path: &Path,
    old: &mut File,
    new: &mut File,
    track: &Track,
    wanted: Wanted<'_>,
) -> Result<()> {
    let size = context(t!("reading the file"), old.metadata())?.len();
    let old_tail = read_tail(old)?;
    let mut tail = old_tail.clone();
    if !tail.has_ape() {
        // a new tag hides the others, so it has to take over what they contain
        let found = read(path, Field::ALL.into_iter())?;
        for (field, values) in found.iter().filter(|(_, v)| !v.is_empty()) {
            tail.set_ape(*field, values);
        }
    }
    for (field, values) in wanted.fields {
        // first ID3v1, which only follows if it says the same
        let mut last = tail.without_ape();
        let before = field
            .of(track)
            .map(|v| v.split('\0').map(str::to_owned).collect());
        last.set(*field, &before.unwrap_or_else(Vec::new), values);
        tail.set_id3v1(last.id3v1());
        tail.set_ape(*field, values);
    }
    if let Some(p) = wanted.pictures {
        let raw: Vec<_> = p
            .raw
            .iter()
            .map(|r| picture::to_ape(r))
            .collect::<Result<_>>()?;
        tail.set_pictures(&raw).ok_or(t!("a damaged picture"))?;
    }
    tail.drop_empty();
    let audio = size
        .checked_sub(old_tail.size as u64)
        .ok_or(t!("damaged APE tag"))?;
    chunks::copy(old, new, 0, audio)?;
    context("writing", new.write_all(&tail.to_bytes()))?;

    let check = read_tail(new)?;
    let rest = |t: &Tail| {
        let mut t = t.without(wanted.fields);
        if wanted.pictures.is_some() && t.has_ape() {
            t.set_pictures(&[]);
        }
        t.drop_empty();
        match old_tail.has_ape() {
            true => t,
            false => t.without_ape(),
        }
    };
    let end = context(t!("reading the file"), new.metadata())?.len();
    match rest(&check) == rest(&old_tail) && end == audio + check.size as u64 {
        true => Ok(()),
        false => Err(tr(MORE).to_owned()),
    }
}

fn read_mp3(file: &mut File) -> Result<Mp3> {
    let size = context(t!("reading the file"), file.metadata())?.len();
    let start = read_at(file, 0, size.min(id3v2::HEADER as u64) as usize)?;
    let head = match id3v2::area(&start)? {
        Some(area) if area as u64 <= size => Some(Id3v2::parse(&read_at(file, 0, area)?)?),
        Some(_) => return Err(t!("damaged ID3v2 tag").to_owned()),
        None => None,
    };
    let begin = head.as_ref().map_or(0, |h| h.area) as u64;
    let rest = size - begin;
    let tail = tail_of(file, size, rest)?;
    let audio = rest
        .checked_sub(tail.size as u64)
        .ok_or(t!("damaged APE tag"))?;
    Ok(Mp3 {
        head,
        tail,
        audio: (begin, audio),
    })
}

fn mp3(
    path: &Path,
    old: &mut File,
    new: &mut File,
    track: &Track,
    wanted: Wanted<'_>,
) -> Result<()> {
    let fields = wanted.fields;
    let Mp3 {
        head: old_head,
        tail: mut old_tail,
        audio,
    } = read_mp3(old)?;
    // a new tag hides the old ones, so it has to take over what they contain
    let head = new_head(old_head.as_ref(), wanted, || match old_tail.has_ape() {
        true => collected(path),
        false => from_id3v1(track, &old_tail),
    })?;
    let mut tail = old_tail.clone();
    for (field, values) in fields {
        let old = field.of(track);
        let old = old.map(|v| v.split('\0').map(str::to_owned).collect());
        tail.set(*field, &old.unwrap_or_else(Vec::new), values);
    }
    if let Some(tag) = wanted.id3v1 {
        // only the APE tag follows, the caller decides what ID3v1 says
        tail.set_id3v1(tag);
        old_tail.set_id3v1(tag);
    }

    context("writing", new.write_all(&head.to_bytes()?))?;
    chunks::copy(old, new, audio.0, audio.1)?;
    context("writing", new.write_all(&tail.to_bytes()))?;

    let check = read_mp3(new)?;
    let same = same_head(old_head.as_ref(), check.head.as_ref(), wanted)
        && check.tail.without(fields) == old_tail.without(fields)
        && check.audio.1 == audio.1;
    match same {
        true => Ok(()),
        false => Err(tr(MORE).to_owned()),
    }
}

fn set_id3(head: &mut Id3v2, field: Field, values: &[String]) -> Result<()> {
    let id = field.id3v2();
    match field {
        f if f.is_recording() => {
            // some programs write it as a text, which then stays one
            let as_text = head.recording().is_empty()
                && head.named().any(|n| n.0.eq_ignore_ascii_case(RECORDING));
            if as_text || values.is_empty() {
                head.set_named(RECORDING, values);
            }
            if !as_text {
                head.set_recording(values);
            }
        }
        f if f.is_lyrics() && id != id3v2::NAMED => {
            // some programs write them as a text with a name
            head.set_named(field.name(), &[]);
            head.set_plain(id, values);
        }
        Field::Other(_) => {
            let name = field.name();
            let (entry, role) = (field.entry(), field.role());
            let there = match (entry, role) {
                (Some(_), _) => head.has_entry(name),
                (_, Some(role)) => !head.people(role).is_empty(),
                _ => head.has(id),
            };
            let own = entry.is_some() || role.is_some() || id != id3v2::NAMED;
            // some programs write it as a text with a name, which then stays one, and not
            // every version has all frames
            if !own || (!there && (head.has_named(name) || !field.is_in(head.version()))) {
                head.set_named(name, values);
                return Ok(());
            }
            if values.is_empty() {
                head.set_named(name, &[]);
            }
            match (entry, role) {
                (Some(e), _) => head.set_entry(name, e, values)?,
                (_, Some(role)) => head.set_people(role, values),
                _ if id[0] == b'W' => head.set_addresses(id, values)?,
                _ => head.set_text(id, values),
            }
        }
        Field::Date => head.set_date(values.first().map(String::as_str)),
        Field::Comment => head.set_plain(*b"COMM", values),
        _ => match field.half() {
            None => head.set_text(id, values),
            // "4/12": the other half stays
            Some(second) => {
                let text = head.text(id).unwrap_or_default();
                // many programs end their texts with a zero
                let text = text.trim_end_matches('\0');
                let word = |t: &str| !t.is_empty() && t.parse::<u32>().is_err();
                // what is no number counts as the total when it is read
                let (n, total) = match text.split_once('/') {
                    Some(both) => both,
                    None if word(text) => ("", text),
                    None => (text, ""),
                };
                let new = values.first().map_or("", String::as_str);
                let (n, total) = if second { (n, new) } else { (new, total) };
                let text = match (n, total) {
                    ("", "") => None,
                    (n, "") => Some(n.to_owned()),
                    ("", total) if word(total) => Some(total.to_owned()),
                    (n, total) if word(total) => Some(n.to_owned()),
                    (n, total) => Some(format!("{n}/{total}")),
                };
                head.set_text(id, text.as_slice());
            }
        },
    }
    Ok(())
}

fn from_id3v1(track: &Track, tail: &Tail) -> Result<Id3v2> {
    let mut head = Id3v2::new();
    if !tail.has_id3v1() {
        return Ok(head);
    }
    for field in Field::ALL {
        if let Some(v) = field.of(track) {
            set_id3(&mut head, field, &[v.to_owned()])?;
        }
    }
    if let Some(comment) = tail.comment() {
        head.set_plain(*b"COMM", &[comment]);
    }
    Ok(head)
}

/// Frame of an embedded picture.
const PICTURE: [u8; 4] = *b"APIC";

fn pictures(file: &mut File, format: Format) -> Result<Pictures> {
    let options = ParseOptions::new();
    context(t!("reading tags"), file.rewind())?;
    let ogg = |c: &VorbisComments| -> Vec<Raw> {
        let all = c.pictures().iter();
        all.map(|(p, i)| picture::from_flac(p, *i)).collect()
    };
    let raw = match format {
        Format::Ape => read_tail(file)?
            .pictures()
            .iter()
            .map(|p| picture::from_ape(p))
            .collect(),
        Format::Flac => {
            let f = context(t!("reading tags"), FlacFile::read_from(file, options))?;
            if f.vorbis_comments()
                .is_some_and(|c| !c.pictures().is_empty())
            {
                return Err(t!("unusual place of the picture in the FLAC file").to_owned());
            }
            let all = f.pictures().iter();
            all.map(|(p, i)| picture::from_flac(p, *i)).collect()
        }
        Format::Opus => {
            ogg(context(t!("reading tags"), OpusFile::read_from(file, options))?.vorbis_comments())
        }
        Format::Vorbis => ogg(
            context(t!("reading tags"), VorbisFile::read_from(file, options))?.vorbis_comments(),
        ),
        Format::Mp4 => {
            let f = context(t!("reading tags"), Mp4File::read_from(file, options))?;
            let all = f.ilst().and_then(Ilst::pictures).into_iter().flatten();
            all.map(picture::from_mp4).collect()
        }
        _ => {
            let head = head_in(file, format)?;
            if head.as_ref().is_some_and(|h| h.version() == 2) {
                return Err(tr(OLD_VERSION).to_owned());
            }
            if head.is_none() && matches!(format, Format::Mp3 | Format::Aac) {
                return Ok(Pictures {
                    raw: pictures_of_ape(file)?,
                    area: Some(0),
                });
            }
            let frames = head.iter().flat_map(|h| &h.frames);
            let raw = frames
                .filter(|f| f.id == PICTURE)
                .map(|f| picture::from_id3(f.flags, &f.data));
            return Ok(Pictures {
                raw: raw.collect(),
                area: Some(head.as_ref().map_or(0, |h| h.area)),
            });
        }
    };
    Ok(Pictures { raw, area: None })
}

fn set_ogg_pictures(
    storage: &mut impl OggPictureStorage,
    pictures: Option<&Pictures>,
) -> Result<()> {
    let Some(p) = pictures else {
        return Ok(());
    };
    storage.remove_pictures();
    for raw in &p.raw {
        let (picture, info) = picture::to_flac(raw)?;
        context(
            t!("the picture"),
            storage.insert_picture(picture, Some(info)),
        )?;
    }
    Ok(())
}

fn change(file: &mut File, format: Format, wanted: Wanted<'_>) -> Result<()> {
    let Wanted {
        fields, pictures, ..
    } = wanted;
    let options = WriteOptions::default();
    let new = match wanted.items {
        Some(i) => i.clone(),
        None => comments::change(items_of(file, format, fields)?, fields),
    };
    let set = |c: &mut VorbisComments| {
        // names ignore case, but `remove` does not
        let keys = c.items().map(|(k, _)| k.to_owned());
        let old: Vec<String> = keys
            .filter(|k| fields.keys().any(|f| comments::touches(*f, k)))
            .collect();
        for key in old {
            c.remove(&key).for_each(drop);
        }
        for (key, value) in &new {
            c.push(key.clone(), value.clone());
        }
    };
    context(t!("reading tags"), file.rewind())?;
    let parse = as_stored();
    match format {
        Format::Flac => {
            let mut f = context(t!("reading tags"), FlacFile::read_from(file, parse))?;
            if f.id3v2().is_some() {
                return Err(t!("FLAC files with an ID3 tag cannot be changed yet").to_owned());
            }
            if f.vorbis_comments().is_none() {
                f.set_vorbis_comments(VorbisComments::default());
            }
            f.vorbis_comments_mut().map(set);
            set_ogg_pictures(&mut f, pictures)?;
            context(t!("reading tags"), file.rewind())?;
            context(t!("writing tags"), f.save_to(file, options))
        }
        Format::Opus => {
            let mut f = context(t!("reading tags"), OpusFile::read_from(file, parse))?;
            set(f.vorbis_comments_mut());
            set_ogg_pictures(f.vorbis_comments_mut(), pictures)?;
            context(t!("reading tags"), file.rewind())?;
            context(t!("writing tags"), f.save_to(file, options))
        }
        Format::Vorbis => {
            let mut f = context(t!("reading tags"), VorbisFile::read_from(file, parse))?;
            set(f.vorbis_comments_mut());
            set_ogg_pictures(f.vorbis_comments_mut(), pictures)?;
            context(t!("reading tags"), file.rewind())?;
            context(t!("writing tags"), f.save_to(file, options))
        }
        Format::Mp4 => {
            let mut f = context(t!("reading tags"), Mp4File::read_from(file, parse))?;
            if f.ilst().is_none() {
                f.set_ilst(Ilst::default());
            }
            if let Some(ilst) = f.ilst_mut() {
                set_mp4(ilst, fields)?;
                if let Some(p) = pictures {
                    ilst.remove(&COVR).for_each(drop);
                    for raw in &p.raw {
                        ilst.insert_picture(picture::to_mp4(raw)?);
                    }
                }
            }
            context(t!("reading tags"), file.rewind())?;
            context(t!("writing tags"), f.save_to(file, options))
        }
        _ => Err(tr(UNSUPPORTED).to_owned()),
    }
}

const COVR: AtomIdent<'_> = AtomIdent::Fourcc(*b"covr");

fn set_mp4(ilst: &mut Ilst, fields: &Fields) -> Result<()> {
    for (field, values) in fields {
        if values.len() > 1 && !field.several() {
            return Err(t!("{} can only have one value", field.name()));
        }
        let value = values.first();
        if field.half().is_some() {
            // number and total share one entry
            let number = |v: &String| context(field.name(), v.parse::<u32>());
            let new = value.map(number).transpose()?;
            let track = matches!(field, Field::TrackNumber | Field::TrackTotal);
            let mut pair = match track {
                true => (ilst.track(), ilst.track_total()),
                false => (ilst.disk(), ilst.disk_total()),
            };
            match field.half() {
                Some(true) => pair.1 = new,
                _ => pair.0 = new,
            }
            let ident = AtomIdent::Fourcc(*field.mp4()[0]);
            ilst.remove(&ident).for_each(drop);
            match (track, pair) {
                (true, (n, total)) => {
                    n.into_iter().for_each(|n| ilst.set_track(n));
                    total.into_iter().for_each(|n| ilst.set_track_total(n));
                }
                (false, (n, total)) => {
                    n.into_iter().for_each(|n| ilst.set_disk(n));
                    total.into_iter().for_each(|n| ilst.set_disk_total(n));
                }
            }
            continue;
        }
        let mut idents = mp4_idents(*field);
        if let Some(name) = field.mp4_name() {
            // written in another way
            let same = |i: &&AtomIdent<'_>| {
                matches!(i, AtomIdent::Freeform { mean, name: n }
                    if mean == ITUNES && n.eq_ignore_ascii_case(name))
            };
            let found: Vec<_> = (&*ilst)
                .into_iter()
                .map(|a| a.ident())
                .filter(same)
                .collect();
            let found: Vec<_> = found
                .into_iter()
                .cloned()
                .map(AtomIdent::into_owned)
                .collect();
            idents.splice(0..0, found);
        }
        for ident in &idents {
            ilst.remove(ident).for_each(drop);
        }
        let number = match idents[0] {
            AtomIdent::Fourcc(id) => field::number_mp4(id),
            AtomIdent::Freeform { .. } => false,
        };
        if let (Some(size), Some(v)) = (field.store_number(), value) {
            let wrong = || t!("{} in M4A files has to be a whole number", field.name());
            let n = v.parse::<i64>().ok().filter(|n| n.to_string() == *v);
            let n = n.ok_or_else(wrong)?;
            let all = n.to_be_bytes();
            let data = all[8 - size..].to_vec();
            let short = AtomData::Unknown {
                code: DataType::BeSignedInteger,
                data: data.clone(),
            };
            if number_in(&short) != Some(n) {
                return Err(wrong());
            }
            let data = match <[u8; 4]>::try_from(data) {
                Ok(b) => AtomData::SignedInteger(i32::from_be_bytes(b)),
                Err(_) => short,
            };
            ilst.insert(Atom::new(idents[0].clone(), data));
        } else if let (true, Some(v)) = (number, value) {
            let wrong = || t!("{} in M4A files has to be a whole number", field.name());
            let n = v.parse::<u8>().ok().filter(|_| values.len() == 1);
            let n = n.ok_or_else(wrong)?;
            let yes_no =
                matches!(idents[0], AtomIdent::Fourcc(id) if &id == b"cpil" || &id == b"pgap");
            let data = match yes_no {
                true if n > 1 => return Err(wrong()),
                true => AtomData::Bool(n == 1),
                false => AtomData::SignedInteger(i32::from(n)),
            };
            ilst.insert(Atom::new(idents[0].clone(), data));
        } else if let (true, false) = (field.several(), values.is_empty()) {
            let data = values.iter().cloned().map(AtomData::UTF8);
            let new = Atom::from_collection(idents[0].clone(), data.collect());
            new.into_iter().for_each(|a| ilst.insert(a));
        } else if let Some(v) = value {
            let data = match field {
                Field::Bpm => {
                    let n = v
                        .parse::<u16>()
                        .map_err(|_| t!("BPM in M4A files has to be a whole number").to_owned())?;
                    AtomData::SignedInteger(i32::from(n))
                }
                _ => AtomData::UTF8(v.clone()),
            };
            ilst.insert(Atom::new(idents[0].clone(), data));
        }
    }
    Ok(())
}

fn mp4_idents(field: Field) -> Vec<AtomIdent<'static>> {
    let free = field.mp4_name().map(|name| AtomIdent::Freeform {
        mean: ITUNES.into(),
        name: name.into(),
    });
    let known = field.mp4().iter().map(|id| AtomIdent::Fourcc(**id));
    known.chain(free).collect()
}

/// Everything in the file that must not change, as comparable pieces.
fn snapshot(file: &mut File, format: Format, wanted: Wanted<'_>) -> Result<Vec<Vec<u8>>> {
    let Wanted {
        fields, pictures, ..
    } = wanted;
    let keep_pictures = pictures.is_none();
    let comments = |c: &VorbisComments| -> Vec<Vec<u8>> {
        let items = c
            .items()
            .filter(|(k, _)| !fields.keys().any(|f| comments::touches(*f, k)));
        let mut out: Vec<_> = items
            .map(|(k, v)| format!("{k}={v}").into_bytes())
            .collect();
        // vanishes together with the last comment
        if !out.is_empty() {
            out.push(c.vendor().as_bytes().to_vec());
        }
        for (picture, info) in c.pictures().iter().filter(|_| keep_pictures) {
            out.push(
                format!(
                    "{:?} {:?} {info:?}",
                    picture.pic_type(),
                    picture.mime_type()
                )
                .into(),
            );
            out.push(picture.data().to_vec());
        }
        out
    };
    context(t!("reading tags"), file.rewind())?;
    let options = as_stored();
    Ok(match format {
        Format::Flac => {
            let f = context(t!("reading tags"), FlacFile::read_from(file, options))?;
            let mut out = f.vorbis_comments().map(comments).unwrap_or_default();
            for (picture, info) in f.pictures().iter().filter(|_| keep_pictures) {
                out.push(format!("{:?} {info:?}", picture.pic_type()).into());
                out.push(picture.data().to_vec());
            }
            let (rest, blocks) = flac_rest(file)?;
            if blocks != f.pictures().len() {
                return Err(t!("a damaged picture in the FLAC file would get lost").to_owned());
            }
            out.extend(rest);
            out
        }
        Format::Opus => {
            let f = context(t!("reading tags"), OpusFile::read_from(file, options))?;
            let mut out = comments(f.vorbis_comments());
            // the bitrate is calculated from the file size, which may change
            out.push(format!("{:?}", f.properties().duration()).into());
            out
        }
        Format::Vorbis => {
            let f = context(t!("reading tags"), VorbisFile::read_from(file, options))?;
            let mut out = comments(f.vorbis_comments());
            // the bitrate is calculated from the file size, which may change
            out.push(format!("{:?}", f.properties().duration()).into());
            out
        }
        Format::Mp4 => {
            let f = context(t!("reading tags"), Mp4File::read_from(file, options))?;
            let changed: Vec<_> = fields.keys().flat_map(|f| mp4_idents(*f)).collect();
            let wanted = |a: &&Atom<'_>| {
                let ident = a.ident();
                let same = |c: &AtomIdent<'_>| match (c, ident) {
                    // names ignore case
                    (
                        AtomIdent::Freeform { mean: a, name: n },
                        AtomIdent::Freeform { mean: b, name: m },
                    ) => a == b && n.eq_ignore_ascii_case(m),
                    (c, i) => c == i,
                };
                !changed.iter().any(same) && (keep_pictures || *ident != COVR)
            };
            let atoms = f.ilst().into_iter().flatten();
            let mut out: Vec<_> = atoms
                .filter(wanted)
                .map(|a| format!("{a:?}").into_bytes())
                .collect();
            out.push(format!("{:?}", f.properties().duration()).into());
            out
        }
        _ => return Err(tr(UNSUPPORTED).to_owned()),
    })
}

/// All metadata blocks lofty does not manage (cue sheets, seek tables, blocks of
/// other programs), and the length of the audio data. Also counts the pictures.
fn flac_rest(file: &mut File) -> Result<(Vec<Vec<u8>>, usize)> {
    let size = context(t!("reading the file"), file.metadata())?.len();
    if read_at(file, 0, 4)? != b"fLaC" {
        return Err(t!("not a plain FLAC file").to_owned());
    }
    let mut out = Vec::new();
    let mut pictures = 0;
    let mut at = 4;
    loop {
        let head = read_at(file, at, 4)?;
        let length = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
        let kind = head[0] & 0x7f;
        pictures += usize::from(kind == 6);
        // padding, comments and pictures are compared elsewhere
        if !matches!(kind, 1 | 4 | 6) {
            let mut block = vec![kind];
            block.extend(read_at(file, at + 4, length)?);
            out.push(block);
        }
        at += 4 + length as u64;
        if head[0] & 0x80 != 0 {
            break;
        }
    }
    out.push(size.saturating_sub(at).to_be_bytes().to_vec());
    Ok((out, pictures))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_at_the_end_of_the_track_number() {
        let mut head = Id3v2::new();
        head.set_text(*b"TRCK", &["4\0".to_owned()]);
        set_id3(&mut head, Field::TrackTotal, &["9".to_owned()]).unwrap();
        assert_eq!(head.text(*b"TRCK").unwrap(), "4/9");
    }

    #[test]
    fn recording_of_musicbrainz() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mp3");
        let field = Field::other("musicbrainz track id").unwrap();
        let frame = |id: &[u8; 4], data: &[u8]| id3v2::Frame {
            id: *id,
            flags: [0, 0],
            data: data.to_vec(),
        };
        let other = frame(b"UFID", b"http://www.example.org\0x");
        let ours = frame(b"UFID", b"http://musicbrainz.org\0old");
        let text = frame(b"TXXX", b"\0MusicBrainz Track Id\0old");
        let file = |frames: &[&id3v2::Frame]| {
            let mut head = Id3v2::new();
            head.frames = frames.iter().map(|f| (*f).clone()).collect();
            let mut data = head.to_bytes().unwrap();
            let mut audio = vec![0xff, 0xfb, 0x90, 0x64];
            audio.resize(417, 0);
            data.extend(audio.repeat(20));
            fs::write(&path, data).unwrap();
        };
        let now = || read(&path, [field].into_iter()).unwrap()[&field].clone();
        let set = |values: &[&str]| {
            let values = values.iter().map(|v| (*v).to_owned()).collect();
            write(&path, 1, &[(field, values)].into()).unwrap();
            assert_eq!(
                read_mp3(&mut File::open(&path).unwrap())
                    .unwrap()
                    .head
                    .unwrap()
                    .frames[0],
                other
            );
        };
        let frames = || {
            let head = read_mp3(&mut File::open(&path).unwrap()).unwrap().head;
            head.unwrap().frames
        };
        for start in [
            &[&other][..],
            &[&other, &ours],
            &[&other, &text],
            &[&other, &ours, &text],
        ] {
            file(start);
            let before = now();
            assert_eq!(before.len(), usize::from(start.len() > 1));
            set(&["new"]);
            assert_eq!(now(), ["new"]);
            assert_eq!(frames().len(), start.len().max(2));
            set(&before.iter().map(String::as_str).collect::<Vec<_>>());
            assert_eq!(now(), before);
            // as it was
            assert!(frames().iter().eq(start.iter().copied()));
            set(&[]);
            assert!(frames().iter().eq([&other]));
        }
        file(&[&other]);
        set(&["new"]);
        // the way other programs look for it
        assert_eq!(frames()[1], frame(b"UFID", b"http://musicbrainz.org\0new"));
        let tags = crate::lenient::read(&path).unwrap();
        let tag = main_tag(&tags).unwrap();
        assert_eq!(tag.get_string(ItemKey::MusicBrainzRecordingId), Some("new"));
    }

    fn mp3(frames: Vec<id3v2::Frame>) -> Vec<u8> {
        let mut head = Id3v2::new();
        head.frames = frames;
        let mut data = head.to_bytes().unwrap();
        // MPEG 1, layer III, 128 kbit/s, 44.1 kHz
        let mut audio = vec![0xff, 0xfb, 0x90, 0x64];
        audio.resize(417, 0);
        data.extend(audio.repeat(20));
        data
    }

    #[test]
    fn a_word_instead_of_the_number_of_discs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mp3");
        let frame = id3v2::Frame {
            id: *b"TPOS",
            flags: [0, 0],
            data: b"\0some website".to_vec(),
        };
        fs::write(&path, mp3(vec![frame])).unwrap();
        let both = [Field::DiscNumber, Field::DiscTotal];
        let now = || read(&path, both.into_iter()).unwrap();
        let set = |f: Field, v: &[&str]| {
            let values = v.iter().map(|v| (*v).to_owned()).collect();
            write(&path, 1, &[(f, values)].into()).unwrap();
        };
        assert_eq!(now()[&Field::DiscTotal], ["some website"]);
        set(Field::DiscTotal, &[]);
        assert!(now().values().all(Vec::is_empty));
        // undoing
        set(Field::DiscTotal, &["some website"]);
        assert_eq!(now()[&Field::DiscTotal], ["some website"]);
        set(Field::DiscNumber, &["2"]);
        assert_eq!(now()[&Field::DiscNumber], ["2"]);
    }

    #[test]
    fn numbers_in_m4a_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.m4a");
        let silence = include_bytes!("../../../testlib/fixtures/silence.m4a");
        fs::write(&path, silence).unwrap();
        #[allow(clippy::let_and_return)]
        let atom = |id: &[u8; 4]| {
            let f = Mp4File::read_from(&mut File::open(&path).unwrap(), as_stored()).unwrap();
            let found = f.ilst()?.get(&AtomIdent::Fourcc(*id))?;
            let first = found.data().next().cloned();
            first
        };
        for (name, id, value, stored, wrong) in [
            ("COMPILATION", b"cpil", "1", AtomData::Bool(true), "yes"),
            ("ITUNESGAPLESS", b"pgap", "1", AtomData::Bool(true), "2"),
            (
                "ITUNESADVISORY",
                b"rtng",
                "1",
                AtomData::SignedInteger(1),
                "x",
            ),
            (
                "ITUNESMEDIATYPE",
                b"stik",
                "10",
                AtomData::SignedInteger(10),
                "-1",
            ),
        ] {
            let field = Field::typed(name).unwrap();
            let set = |v: &[&str]| {
                let values = v.iter().map(|v| (*v).to_owned()).collect();
                write(&path, 1, &[(field, values)].into())
            };
            set(&[value]).unwrap();
            assert_eq!(atom(id), Some(stored), "{name}");
            assert_eq!(others(&path).unwrap()[&field], [value], "{name}");
            assert!(
                set(&[wrong]).is_err() && set(&["1", "0"]).is_err(),
                "{name}"
            );
            set(&[]).unwrap();
            assert_eq!(atom(id), None, "{name}");
        }
        // what the store has written
        let mut file = File::options().read(true).write(true).open(&path).unwrap();
        let mut f = Mp4File::read_from(&mut file, as_stored()).unwrap();
        let mut ilst = f.ilst().cloned().unwrap_or_default();
        ilst.insert(Atom::new(
            AtomIdent::Fourcc(*b"sfID"),
            AtomData::SignedInteger(143_443),
        ));
        f.set_ilst(ilst);
        f.save_to(&mut file, WriteOptions::new()).unwrap();
        for (name, old, new, wrong) in [
            ("sfID", Some("143443"), "143441", "x"),
            ("akID", None, "1", "300"),
            ("plID", None, "1440857781123", "1.5"),
            ("xid", None, "Label:isrc:1", ""),
            ("DESCRIPTION", None, "About it", ""),
        ] {
            let field = Field::typed(name).unwrap();
            let set = |v: &[&str]| {
                let values = v.iter().map(|v| (*v).to_owned()).collect();
                write(&path, 1, &[(field, values)].into())
            };
            let is = || others(&path).unwrap().get(&field).map(|v| v.join("|"));
            assert_eq!(is().as_deref(), old, "{name}");
            set(&[new]).unwrap();
            assert_eq!(is().as_deref(), Some(new), "{name}");
            assert!(wrong.is_empty() || set(&[wrong]).is_err(), "{name}");
            set(&[]).unwrap();
            assert_eq!(is(), None, "{name}");
        }
    }

    #[test]
    fn compilations_and_other_frames() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mp3");
        let frame = |id: &[u8; 4], data: &[u8]| id3v2::Frame {
            id: *id,
            flags: [0, 0],
            data: data.to_vec(),
        };
        let all = vec![
            frame(b"TCMP", b"\x001"),
            frame(b"PCNT", &[0, 0, 1, 2]),
            frame(b"RVA2", b"SeratoGain\0\x01\xfc\x00\0"),
            frame(b"UFID", b"http://www.beatport.com\0track-1"),
            frame(b"WXXX", b"\x01\xff\xfea\0\0\0https://example.org"),
            frame(b"WXXX", b"\0\0https://example.org/b"),
            frame(b"WOAR", b"https://example.org/c"),
            frame(b"USER", b"\0engall rights reserved"),
            frame(b"POPM", b"a@b.org\0\xc4\0\0\0\x05"),
            frame(b"COMM", b"\0engad\0x.org"),
            frame(b"COMM", b"\0engiTunNORM\0 0001"),
            frame(b"USLT", b"\0engad\0x.org"),
            frame(b"IPLS", b"\0producer\0Ann\0engineer\0Bo"),
        ];
        fs::write(&path, mp3(all)).unwrap();
        let field = Field::typed("compilation").unwrap();
        assert_eq!(others(&path).unwrap()[&field], ["1"]);
        let shown = details(&path).unwrap().others;
        let gain = ("RVA2 (SeratoGain)".to_owned(), "-2.00 dB".to_owned());
        // the stars are a field, how often it was played is not
        let played = ("Popularimeter".to_owned(), "a@b.org|4|5".to_owned());
        let volume = ("Comment (iTunNORM)".to_owned(), " 0001".to_owned());
        assert_eq!(shown, [played, volume, gain]);
        let start = read_mp3(&mut File::open(&path).unwrap()).unwrap().head;
        let start = start.unwrap().frames;
        for (name, value, new, wrong) in [
            ("PCNT", "258", "7", "-1"),
            ("UFID (http://www.beatport.com)", "track-1", "2", "a b"),
            (
                "WXXX (a)",
                "https://example.org",
                "https://a.org/b;c",
                "\u{416}",
            ),
            ("WXXX", "https://example.org/b", "http://b.org", "a\nb"),
            (
                "WEBSITE",
                "https://example.org/c",
                "http://c.org",
                "\u{416}",
            ),
            ("USER", "all rights reserved", "\u{416}", ""),
            ("Popularimeter (a@b.org)", "196", "255", "256"),
            ("Comment (ad)", "x.org", "Gr\u{fc}n; \u{416}", ""),
            ("Lyrics (ad)", "x.org", "one\ntwo", ""),
            ("PRODUCER", "Ann", "Zo\u{eb}", ""),
        ] {
            let f = Field::typed(name).unwrap();
            assert_eq!(others(&path).unwrap()[&f], [value], "{name}");
            assert!(crate::about::about(name).is_some(), "{name}");
            let set = |v: &[&str]| {
                let values = v.iter().map(|v| (*v).to_owned()).collect();
                write(&path, 1, &[(f, values)].into())
            };
            assert!(wrong.is_empty() || set(&[wrong]).is_err(), "{name}");
            set(&[new]).unwrap();
            assert_eq!(others(&path).unwrap()[&f], [new], "{name}");
            set(&[value]).unwrap();
            let head = read_mp3(&mut File::open(&path).unwrap()).unwrap().head;
            assert_eq!(head.unwrap().frames.len(), start.len(), "{name}");
            set(&[]).unwrap();
            assert!(!others(&path).unwrap().contains_key(&f), "{name}");
            set(&[value]).unwrap();
            assert_eq!(others(&path).unwrap()[&f], [value], "{name}");
        }
        let head = read_mp3(&mut File::open(&path).unwrap()).unwrap().head;
        let head = head.unwrap();
        // still played 5 times, and the engineer is still there
        let rated = head.frames.iter().find(|f| f.id == *b"POPM").unwrap();
        assert_eq!(rated.data, b"a@b.org\0\xc4\0\0\0\x05");
        assert_eq!(head.people("engineer"), ["Bo"]);
        // the frame, and no text with this name
        write(&path, 1, &[(field, vec!["0".to_owned()])].into()).unwrap();
        let head = read_mp3(&mut File::open(&path).unwrap()).unwrap().head;
        assert_eq!(head.unwrap().text(*b"TCMP").unwrap(), "0");
    }

    #[test]
    fn lyrics() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mp3");
        let frame = |id: &[u8; 4], data: &[u8]| id3v2::Frame {
            id: *id,
            flags: [0, 0],
            data: data.to_vec(),
        };
        let other = frame(b"USLT", b"\0engPlaylist\0mine");
        let wide = frame(b"USLT", b"\x01deu\xff\xfe\0\0\xff\xfeA\0;\0 \0B\0\n\0C\0");
        let field = Field::typed("lyrics").unwrap();
        let frames = || {
            let head = read_mp3(&mut File::open(&path).unwrap()).unwrap().head;
            head.unwrap().frames
        };
        let set = |v: &[&str]| {
            let values = v.iter().map(|v| (*v).to_owned()).collect();
            write(&path, 1, &[(field, values)].into()).unwrap();
        };
        fs::write(&path, mp3(vec![other.clone(), wide.clone()])).unwrap();
        assert_eq!(others(&path).unwrap()[&field], ["A; B\nC"]);
        let named = Field::typed("Lyrics (Playlist)").unwrap();
        assert_eq!(others(&path).unwrap()[&named], ["mine"]);
        set(&[]);
        assert_eq!(frames(), std::slice::from_ref(&other));
        set(&["Ä\nB"]);
        assert_eq!(others(&path).unwrap()[&field], ["Ä\nB"]);
        assert_eq!(frames()[0], other);
        let tags = crate::lenient::read(&path).unwrap();
        let found = main_tag(&tags).unwrap();
        let mut found = found.get_strings(ItemKey::UnsyncLyrics);
        assert!(found.any(|l| l == "Ä\nB"));
        // as it was, also the language
        fs::write(&path, mp3(vec![wide.clone()])).unwrap();
        set(&["new"]);
        set(&["A; B\nC"]);
        assert_eq!(frames(), [wide]);

        let path = dir.path().join("a.m4a");
        fs::write(
            &path,
            include_bytes!("../../../testlib/fixtures/silence.m4a"),
        )
        .unwrap();
        write(&path, 1, &[(field, vec!["A\nB".to_owned()])].into()).unwrap();
        assert_eq!(others(&path).unwrap()[&field], ["A\nB"]);
        write(&path, 1, &[(field, Vec::new())].into()).unwrap();
        assert!(!others(&path).unwrap().contains_key(&field));
    }

    /// AcoustID names an artist twice for a medley of two songs.
    #[test]
    fn a_value_twice_beside_id3v1() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mp3");
        // MPEG 1, layer III, 128 kbit/s, 44.1 kHz
        let mut frame = vec![0xff, 0xfb, 0x90, 0x64];
        frame.resize(417, 0);
        fs::write(&path, frame.repeat(20)).unwrap();
        let id = Field::other("MusicBrainz Artist Id").unwrap();
        let ids = ["a", "b", "b"].map(str::to_owned).to_vec();
        let fields: Fields = [(Field::Title, vec!["One / Two".to_owned()]), (id, ids)].into();
        let old = id3v1::build(&fields).unwrap();
        write_id3(&path, 1, &fields, Some(&old)).unwrap();
        assert_eq!(read(&path, [id].into_iter()).unwrap()[&id], ["a", "b"]);
        assert_eq!(read_id3v1(&path).unwrap(), Some(old));
    }
}
