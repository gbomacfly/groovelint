//! Changing tags in music files.
//!
//! The rules for every change:
//! 1. The original is never opened for writing. A complete new file is built next
//!    to it, checked, and only then takes its place in one step.
//! 2. The check compares old and new: everything except the wanted field must be
//!    the same, otherwise the new file is thrown away.
//! 3. Files that cannot be handled safely are refused with a reason.

mod comments;
mod field;
pub mod id3v1;
mod id3v2;
mod picture;
mod place;
mod tail;

pub use comments::Items;
pub use field::{Field, Fields};
pub use picture::{image, with_front, Raw};
pub use place::move_file;

use crate::{read_track, Track};
use id3v2::Id3v2;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File};
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OggPictureStorage, OpusFile, VorbisFile};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{fchown, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use tail::Tail;

type Result<T> = std::result::Result<T, String>;

const MORE: &str = "the check failed: more than the wanted fields would change";
const UNSUPPORTED: &str = "this file type cannot be changed yet";
const TEMP_PREFIX: &str = ".groovelint-";

fn context<T, E: std::fmt::Display>(what: &str, r: std::result::Result<T, E>) -> Result<T> {
    r.map_err(|e| format!("{what}: {e}"))
}

/// The present values of these fields.
pub fn read(path: &Path, fields: impl Iterator<Item = Field>) -> Result<Fields> {
    let read = || -> Result<Fields> {
        let file = context("reading tags", Probe::open(path))?;
        let file = context("reading tags", file.guess_file_type())?;
        let file = context("reading tags", file.read())?;
        let mp4 = file.file_type() == FileType::Mp4;
        let tag = file.primary_tag().or_else(|| file.first_tag());
        let values = |f: Field| {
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
            match (f, found) {
                (Field::Bpm, None) if mp4 => mp4_bpm(path).into_iter().collect(),
                (_, found) => found.unwrap_or_default(),
            }
        };
        Ok(fields.map(|f| (f, values(f))).collect())
    };
    let read = std::panic::AssertUnwindSafe(read);
    std::panic::catch_unwind(read).unwrap_or_else(|_| Err("the tag parser crashed".to_owned()))
}

/// The same value under two names, or twice, counts once.
fn distinct(values: impl IntoIterator<Item = String>) -> Vec<String> {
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

pub fn details(path: &Path) -> Result<Details> {
    let read = || -> Result<Details> {
        let file = context("reading tags", Probe::open(path))?;
        let file = context("reading tags", file.guess_file_type())?;
        let file = context("reading tags", file.read())?;
        let p = file.properties();
        let kind = path.extension().unwrap_or_default().to_string_lossy();
        let mut sound = vec![kind.to_uppercase()];
        sound.extend(p.audio_bitrate().map(|b| format!("{b} kbit/s")));
        sound.extend(
            p.sample_rate()
                .map(|r| format!("{} kHz", f64::from(r) / 1000.0)),
        );
        sound.extend(p.bit_depth().map(|b| format!("{b} bit")));
        sound.extend(p.channels().map(|c| match c {
            1 => "mono".to_owned(),
            2 => "stereo".to_owned(),
            n => format!("{n} channels"),
        }));
        let known: Vec<ItemKey> = Field::ALL.iter().flat_map(|f| f.keys()).copied().collect();
        let mut others = Vec::new();
        let tag = file.primary_tag().or_else(|| file.first_tag());
        for item in tag.into_iter().flat_map(|t| t.items()) {
            let about = item.description();
            if known.contains(&item.key()) && (item.key() != ItemKey::Comment || about.is_empty()) {
                continue;
            }
            if let Some(text) = item.value().text() {
                let name = match about {
                    "" => format!("{:?}", item.key()),
                    about => format!("{:?} ({about})", item.key()),
                };
                others.push((name, text.to_owned()));
            }
        }
        if format(path) == Some(Format::Mp3) {
            let mut file = context("reading the file", File::open(path))?;
            let head = read_mp3(&mut file)?.head;
            others.extend(head.iter().flat_map(|h| h.programs()));
        }
        Ok(Details {
            sound: sound.join(", "),
            others,
        })
    };
    std::panic::catch_unwind(read).unwrap_or_else(|_| Err("the tag parser crashed".to_owned()))
}

/// The common tag view leaves out numbers.
fn mp4_bpm(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let file = Mp4File::read_from(&mut file, ParseOptions::new()).ok()?;
    let atom = file.ilst()?.get(&AtomIdent::Fourcc(*b"tmpo"))?;
    let number = match atom.data().next()? {
        AtomData::SignedInteger(n) => i64::from(*n),
        AtomData::UnsignedInteger(n) => i64::from(*n),
        _ => return None,
    };
    (number > 0).then(|| number.to_string())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Mp3,
    Flac,
    Mp4,
    Opus,
    Vorbis,
}

fn format(path: &Path) -> Option<Format> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "mp3" => Format::Mp3,
        "flac" => Format::Flac,
        "m4a" | "m4b" => Format::Mp4,
        "opus" => Format::Opus,
        "ogg" | "oga" => Format::Vorbis,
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
    context("the folder is not writable", File::create(&probe))?;
    context("the folder is not writable", fs::remove_file(&probe))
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
    let format = format(path).ok_or(UNSUPPORTED)?;
    let mut file = context("reading the file", File::open(path))?;
    std::panic::catch_unwind(move || pictures(&mut file, format))
        .unwrap_or_else(|_| Err("the tag parser crashed".to_owned()))
}

/// The front cover as it has to be stored in this file.
pub fn front(path: &Path, image: &[u8]) -> Result<Raw> {
    picture::front(format(path).ok_or(UNSUPPORTED)?, image)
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
}

/// Sets these fields and nothing else. `change` only serves to name the temporary
/// file.
pub fn write(path: &Path, change: i64, fields: &Fields) -> Result<()> {
    let format = format(path).ok_or(UNSUPPORTED)?;
    let wanted = Wanted {
        fields: &tidy(fields),
        pictures: None,
        id3v1: None,
        items: None,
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
    let mut file = context("reading the file", File::open(path))?;
    let read = std::panic::AssertUnwindSafe(|| items_of(&mut file, format, after));
    let old = std::panic::catch_unwind(read)
        .unwrap_or_else(|_| Err("the tag parser crashed".to_owned()))?;
    let new = comments::change(old.clone(), after);
    Ok(Some((old, new)))
}

fn items_of(file: &mut File, format: Format, fields: &Fields) -> Result<Items> {
    context("reading tags", file.rewind())?;
    let all = |c: &VorbisComments| -> Items {
        let own = |k: &str| fields.keys().any(|f| comments::touches(*f, k));
        let items = c.items().filter(|(k, _)| own(k));
        items.map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
    };
    Ok(match format {
        Format::Flac => {
            let f = context("reading tags", FlacFile::read_from(file, as_stored()))?;
            f.vorbis_comments().map(all).unwrap_or_default()
        }
        Format::Opus => {
            let f = context("reading tags", OpusFile::read_from(file, as_stored()))?;
            all(f.vorbis_comments())
        }
        Format::Vorbis => {
            let f = context("reading tags", VorbisFile::read_from(file, as_stored()))?;
            all(f.vorbis_comments())
        }
        Format::Mp3 | Format::Mp4 => Vec::new(),
    })
}

/// Sets fields of FLAC and Ogg files by their exact entries.
pub fn write_items(path: &Path, change: i64, fields: &Fields, items: &Items) -> Result<()> {
    let format = format(path)
        .filter(|f| has_comments(*f))
        .ok_or(UNSUPPORTED)?;
    let wanted = Wanted {
        fields: &tidy(fields),
        pictures: None,
        id3v1: None,
        items: Some(items),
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
        return Err("only MP3 files have ID3v1 tags".to_owned());
    }
    let wanted = Wanted {
        fields,
        pictures: None,
        id3v1: Some(id3v1),
        items: None,
    };
    replace(path, change, |temp| build(path, temp, Format::Mp3, wanted))
}

pub fn is_mp3(path: &Path) -> bool {
    format(path) == Some(Format::Mp3)
}

/// The ID3v1 tag of an MP3 file.
pub fn read_id3v1(path: &Path) -> Result<Option<Vec<u8>>> {
    let mut file = context("reading the file", File::open(path))?;
    Ok(read_mp3(&mut file)?.tail.id3v1().map(<[u8]>::to_vec))
}

/// Replaces all embedded pictures and nothing else.
pub fn write_pictures(path: &Path, change: i64, pictures: &Pictures) -> Result<()> {
    let format = format(path).ok_or(UNSUPPORTED)?;
    let wanted = Wanted {
        fields: &Fields::new(),
        pictures: Some(pictures),
        id3v1: None,
        items: None,
    };
    replace(path, change, |temp| build(path, temp, format, wanted))
}

/// The content of a cover file; `None` if there is none.
pub fn read_file(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(m) if !m.is_file() => Err("not a regular file".to_owned()),
        _ => context("reading the file", fs::read(path)).map(Some),
    }
}

/// Creates, replaces or, with `None`, removes a cover file.
pub fn write_file(path: &Path, change: i64, data: Option<&[u8]>) -> Result<()> {
    let exists = read_file(path)?.is_some();
    let Some(data) = data else {
        if exists {
            context("removing the file", fs::remove_file(path))?;
            sync_folder(path);
        }
        return Ok(());
    };
    let build = |temp: &Path| {
        let mut new = context("creating the new file", File::create(temp))?;
        context("writing", new.write_all(data))?;
        if exists {
            let old = context("reading the file", File::open(path))?;
            copy_attributes(path, &old, &new)?;
        }
        context("writing to disk", new.sync_all())
    };
    if exists {
        return replace(path, change, build);
    }
    let temp = temp_file(path, change);
    let result = build(&temp).and_then(|()| context("creating the file", fs::rename(&temp, path)));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    sync_folder(path);
    result
}

/// Lets `build` create the new file and puts it in the place of the old one.
fn replace(path: &Path, change: i64, build: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let before = context("reading the file", fs::symlink_metadata(path))?;
    if !before.is_file() {
        return Err("not a regular file".to_owned());
    }
    if before.nlink() > 1 {
        return Err("the file has hard links, for example a running torrent".to_owned());
    }
    let temp = temp_file(path, change);
    let build = std::panic::AssertUnwindSafe(|| build(&temp));
    let result = std::panic::catch_unwind(build)
        .unwrap_or_else(|_| Err("the tag parser crashed on this file".to_owned()))
        .and_then(|()| {
            let after = context("reading the file", fs::symlink_metadata(path))?;
            if (after.mtime_nsec(), after.mtime(), after.size(), after.ino())
                != (
                    before.mtime_nsec(),
                    before.mtime(),
                    before.size(),
                    before.ino(),
                )
            {
                return Err("another program is changing the file right now".to_owned());
            }
            context("replacing the file", fs::rename(&temp, path))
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

fn build(path: &Path, temp: &Path, format: Format, wanted: Wanted<'_>) -> Result<()> {
    let fields = wanted.fields;
    let track = read_track(path)?;
    let mut old = context("reading the file", File::open(path))?;
    let mut new = context(
        "creating the new file",
        File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(temp),
    )?;
    match format {
        Format::Mp3 => mp3(&mut old, &mut new, &track, wanted)?,
        _ => {
            context("copying the file", io::copy(&mut old, &mut new))?;
            let before = snapshot(&mut old, format, wanted)?;
            change(&mut new, format, wanted)?;
            if snapshot(&mut new, format, wanted)? != before {
                return Err(MORE.to_owned());
            }
            if let Some(items) = wanted.items {
                let sorted = |mut i: Items| {
                    i.sort();
                    i
                };
                if sorted(items_of(&mut new, format, fields)?) != sorted(items.clone()) {
                    return Err(MORE.to_owned());
                }
            }
        }
    }
    if read(temp, fields.keys().copied())? != *fields {
        return Err("the check failed: the new values are not read back correctly".to_owned());
    }
    // the same view as everywhere else in the program
    let is = read_track(temp)?;
    let mut expected = track;
    if let Some(p) = wanted.pictures {
        if pictures(&mut new, format)?.raw != p.raw
            || (is.embedded_pictures == 0) != p.raw.is_empty()
        {
            return Err("the check failed: the picture is not read back correctly".to_owned());
        }
        expected.embedded_pictures = is.embedded_pictures;
        expected.embedded_pixels = is.embedded_pixels;
    }
    for (field, values) in fields {
        field.set(&mut expected, values);
    }
    if is != expected {
        return Err(MORE.to_owned());
    }
    copy_attributes(path, &old, &new)?;
    context("writing to disk", new.sync_all())
}

fn copy_attributes(path: &Path, old: &File, new: &File) -> Result<()> {
    use xattr::FileExt;
    let (was, is) = (
        context("reading the file", old.metadata())?,
        context("reading the file", new.metadata())?,
    );
    if (was.uid(), was.gid()) != (is.uid(), is.gid()) {
        // a different owner could lock other programs out
        context(
            "keeping the owner of the file",
            fchown(new, Some(was.uid()), Some(was.gid())),
        )?;
    }
    let mode = fs::Permissions::from_mode(was.mode() & 0o7777);
    context("keeping the permissions", new.set_permissions(mode))?;
    // file systems without extended attributes report an error here
    for name in xattr::list(path).into_iter().flatten() {
        if name.to_string_lossy().starts_with("security.") {
            continue; // set by the system
        }
        if let Ok(Some(value)) = old.get_xattr(&name) {
            context(
                "keeping the extended attributes",
                new.set_xattr(&name, &value),
            )?;
        }
    }
    Ok(())
}

fn read_at(file: &mut File, at: u64, length: usize) -> Result<Vec<u8>> {
    let mut data = vec![0; length];
    context("reading the file", file.seek(SeekFrom::Start(at)))?;
    context("reading the file", file.read_exact(&mut data))?;
    Ok(data)
}

struct Mp3 {
    head: Option<Id3v2>,
    tail: Tail,
    /// Position and length of everything in between.
    audio: (u64, u64),
}

fn read_mp3(file: &mut File) -> Result<Mp3> {
    let size = context("reading the file", file.metadata())?.len();
    let start = read_at(file, 0, size.min(id3v2::HEADER as u64) as usize)?;
    let head = match id3v2::area(&start)? {
        Some(area) if area as u64 <= size => Some(Id3v2::parse(&read_at(file, 0, area)?)?),
        Some(_) => return Err("damaged ID3v2 tag".to_owned()),
        None => None,
    };
    let begin = head.as_ref().map_or(0, |h| h.area) as u64;
    let rest = size - begin;
    // ID3v1 and the APE footer
    let end = rest.min(160);
    let end = read_at(file, size - end, end as usize)?;
    let needed = Tail::needed(&end) as u64;
    if needed > rest {
        return Err("damaged APE tag".to_owned());
    }
    // the header of the APE tag is not part of its size
    let length = (needed + 32).min(rest);
    let tail = Tail::parse(&read_at(file, size - length, length as usize)?)?;
    let audio = rest
        .checked_sub(tail.size as u64)
        .ok_or("damaged APE tag")?;
    Ok(Mp3 {
        head,
        tail,
        audio: (begin, audio),
    })
}

fn mp3(old: &mut File, new: &mut File, track: &Track, wanted: Wanted<'_>) -> Result<()> {
    let fields = wanted.fields;
    let Mp3 {
        head: old_head,
        tail: old_tail,
        audio,
    } = read_mp3(old)?;
    let mut ids: Vec<_> = fields.keys().map(|f| f.id3v2()).collect();
    if fields.contains_key(&Field::Date) {
        ids.extend(id3v2::DATES);
    }
    let mut head = match &old_head {
        Some(h) => h.clone(),
        // a new tag hides the old ones, so it has to take over what they contain
        None if old_tail.has_ape() => {
            return Err("the file only has an APE tag, which cannot be changed yet".to_owned())
        }
        None => from_id3v1(track, &old_tail),
    };
    let mut tail = old_tail.clone();
    for (field, values) in fields {
        set_id3(&mut head, *field, values);
        let old_values: Vec<String> = match field.of(track) {
            Some(v) => v.split('\0').map(str::to_owned).collect(),
            None => Vec::new(),
        };
        // otherwise the caller decides what ID3v1 says
        if wanted.id3v1.is_none() {
            tail.set(*field, &old_values, &fields[field]);
        }
    }
    let mut old_tail = old_tail;
    if let Some(tag) = wanted.id3v1 {
        // the APE tag still follows
        for (field, values) in fields {
            let old = field
                .of(track)
                .map(|v| v.split('\0').map(str::to_owned).collect());
            tail.set(*field, &old.unwrap_or_else(Vec::new), values);
        }
        tail.set_id3v1(tag);
        old_tail.set_id3v1(tag);
    }
    if let Some(p) = wanted.pictures {
        ids.push(PICTURE);
        let frames = p.raw.iter().map(|r| picture::to_id3(r));
        head.set_frames(PICTURE, frames.collect::<Result<_>>()?);
        head.fit(p.area);
    }

    context("writing", new.write_all(&head.to_bytes()?))?;
    context("reading the file", old.seek(SeekFrom::Start(audio.0)))?;
    let copied = context(
        "copying the audio data",
        io::copy(&mut old.take(audio.1), new),
    )?;
    context("writing", new.write_all(&tail.to_bytes()))?;

    let check = read_mp3(new)?;
    let frames = |h: &Option<Id3v2>| -> Vec<id3v2::Frame> {
        let h = h.iter().flat_map(|h| h.without(&ids));
        h.cloned().collect()
    };
    let same = (old_head.is_none() || frames(&check.head) == frames(&old_head))
        && check.tail.without(fields) == old_tail.without(fields)
        && copied == audio.1
        && check.audio.1 == audio.1;
    if !same {
        return Err(MORE.to_owned());
    }
    Ok(())
}

fn set_id3(head: &mut Id3v2, field: Field, values: &[String]) {
    let id = field.id3v2();
    match field {
        Field::Date => head.set_date(values.first().map(String::as_str)),
        Field::Comment => head.set_comments(values),
        _ => match field.half() {
            None => head.set_text(id, values),
            // "4/12": the other half stays
            Some(second) => {
                let text = head.text(id).unwrap_or_default();
                // many programs end their texts with a zero
                let text = text.trim_end_matches('\0');
                let (n, total) = text.split_once('/').unwrap_or((text, ""));
                let new = values.first().map_or("", String::as_str);
                let (n, total) = if second { (n, new) } else { (new, total) };
                let text = match (n, total) {
                    ("", "") => None,
                    (n, "") => Some(n.to_owned()),
                    (n, total) => Some(format!("{n}/{total}")),
                };
                head.set_text(id, text.as_slice());
            }
        },
    }
}

fn from_id3v1(track: &Track, tail: &Tail) -> Id3v2 {
    let mut head = Id3v2::new();
    if !tail.has_id3v1() {
        return head;
    }
    for field in Field::ALL {
        if let Some(v) = field.of(track) {
            set_id3(&mut head, field, &[v.to_owned()]);
        }
    }
    if let Some(comment) = tail.comment() {
        head.set_comments(&[comment]);
    }
    head
}

/// Frame of an embedded picture.
const PICTURE: [u8; 4] = *b"APIC";

fn pictures(file: &mut File, format: Format) -> Result<Pictures> {
    let options = ParseOptions::new();
    context("reading tags", file.rewind())?;
    let ogg = |c: &VorbisComments| -> Vec<Raw> {
        let all = c.pictures().iter();
        all.map(|(p, i)| picture::from_flac(p, *i)).collect()
    };
    let raw = match format {
        Format::Mp3 => {
            let head = read_mp3(file)?.head;
            let frames = head.iter().flat_map(|h| &h.frames);
            let raw = frames
                .filter(|f| f.id == PICTURE)
                .map(|f| picture::from_id3(f.flags, &f.data));
            return Ok(Pictures {
                raw: raw.collect(),
                area: Some(head.as_ref().map_or(0, |h| h.area)),
            });
        }
        Format::Flac => {
            let f = context("reading tags", FlacFile::read_from(file, options))?;
            if f.vorbis_comments()
                .is_some_and(|c| !c.pictures().is_empty())
            {
                return Err("unusual place of the picture in the FLAC file".to_owned());
            }
            let all = f.pictures().iter();
            all.map(|(p, i)| picture::from_flac(p, *i)).collect()
        }
        Format::Opus => {
            ogg(context("reading tags", OpusFile::read_from(file, options))?.vorbis_comments())
        }
        Format::Vorbis => {
            ogg(context("reading tags", VorbisFile::read_from(file, options))?.vorbis_comments())
        }
        Format::Mp4 => {
            let f = context("reading tags", Mp4File::read_from(file, options))?;
            let all = f.ilst().and_then(Ilst::pictures).into_iter().flatten();
            all.map(picture::from_mp4).collect()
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
        context("the picture", storage.insert_picture(picture, Some(info)))?;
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
    context("reading tags", file.rewind())?;
    let parse = as_stored();
    match format {
        Format::Mp3 => unreachable!("has its own editor"),
        Format::Flac => {
            let mut f = context("reading tags", FlacFile::read_from(file, parse))?;
            if f.id3v2().is_some() {
                return Err("FLAC files with an ID3 tag cannot be changed yet".to_owned());
            }
            if f.vorbis_comments().is_none() {
                f.set_vorbis_comments(VorbisComments::default());
            }
            f.vorbis_comments_mut().map(set);
            set_ogg_pictures(&mut f, pictures)?;
            context("reading tags", file.rewind())?;
            context("writing tags", f.save_to(file, options))
        }
        Format::Opus => {
            let mut f = context("reading tags", OpusFile::read_from(file, parse))?;
            set(f.vorbis_comments_mut());
            set_ogg_pictures(f.vorbis_comments_mut(), pictures)?;
            context("reading tags", file.rewind())?;
            context("writing tags", f.save_to(file, options))
        }
        Format::Vorbis => {
            let mut f = context("reading tags", VorbisFile::read_from(file, parse))?;
            set(f.vorbis_comments_mut());
            set_ogg_pictures(f.vorbis_comments_mut(), pictures)?;
            context("reading tags", file.rewind())?;
            context("writing tags", f.save_to(file, options))
        }
        Format::Mp4 => {
            let mut f = context("reading tags", Mp4File::read_from(file, parse))?;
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
            context("reading tags", file.rewind())?;
            context("writing tags", f.save_to(file, options))
        }
    }
}

const COVR: AtomIdent<'_> = AtomIdent::Fourcc(*b"covr");

fn set_mp4(ilst: &mut Ilst, fields: &Fields) -> Result<()> {
    for (field, values) in fields {
        if values.len() > 1 {
            return Err("several values per field in M4A files are not supported".to_owned());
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
        let idents = mp4_idents(*field);
        for ident in &idents {
            ilst.remove(ident).for_each(drop);
        }
        if let Some(v) = value {
            let data = match field {
                Field::Bpm => {
                    let n = v
                        .parse::<u16>()
                        .map_err(|_| "BPM in M4A files has to be a whole number".to_owned())?;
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
        mean: "com.apple.iTunes".into(),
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
    context("reading tags", file.rewind())?;
    let options = as_stored();
    Ok(match format {
        Format::Mp3 => unreachable!("has its own check"),
        Format::Flac => {
            let f = context("reading tags", FlacFile::read_from(file, options))?;
            let mut out = f.vorbis_comments().map(comments).unwrap_or_default();
            for (picture, info) in f.pictures().iter().filter(|_| keep_pictures) {
                out.push(format!("{:?} {info:?}", picture.pic_type()).into());
                out.push(picture.data().to_vec());
            }
            let (rest, blocks) = flac_rest(file)?;
            if blocks != f.pictures().len() {
                return Err("a damaged picture in the FLAC file would get lost".to_owned());
            }
            out.extend(rest);
            out
        }
        Format::Opus => {
            let f = context("reading tags", OpusFile::read_from(file, options))?;
            let mut out = comments(f.vorbis_comments());
            // the bitrate is calculated from the file size, which may change
            out.push(format!("{:?}", f.properties().duration()).into());
            out
        }
        Format::Vorbis => {
            let f = context("reading tags", VorbisFile::read_from(file, options))?;
            let mut out = comments(f.vorbis_comments());
            // the bitrate is calculated from the file size, which may change
            out.push(format!("{:?}", f.properties().duration()).into());
            out
        }
        Format::Mp4 => {
            let f = context("reading tags", Mp4File::read_from(file, options))?;
            let changed: Vec<_> = fields.keys().flat_map(|f| mp4_idents(*f)).collect();
            let wanted = |a: &&Atom<'_>| {
                let ident = a.ident();
                !changed.iter().any(|c| c == ident) && (keep_pictures || *ident != COVR)
            };
            let atoms = f.ilst().into_iter().flatten();
            let mut out: Vec<_> = atoms
                .filter(wanted)
                .map(|a| format!("{a:?}").into_bytes())
                .collect();
            out.push(format!("{:?}", f.properties().duration()).into());
            out
        }
    })
}

/// All metadata blocks lofty does not manage (cue sheets, seek tables, blocks of
/// other programs), and the length of the audio data. Also counts the pictures.
fn flac_rest(file: &mut File) -> Result<(Vec<Vec<u8>>, usize)> {
    let size = context("reading the file", file.metadata())?.len();
    if read_at(file, 0, 4)? != b"fLaC" {
        return Err("not a plain FLAC file".to_owned());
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
        set_id3(&mut head, Field::TrackTotal, &["9".to_owned()]);
        assert_eq!(head.text(*b"TRCK").unwrap(), "4/9");
    }
}
