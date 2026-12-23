//! Changing tags in music files.
//!
//! The rules for every change:
//! 1. The original is never opened for writing. A complete new file is built next
//!    to it, checked, and only then takes its place in one step.
//! 2. The check compares old and new: everything except the wanted field must be
//!    the same, otherwise the new file is thrown away.
//! 3. Files that cannot be handled safely are refused with a reason.

mod id3v2;
mod tail;

use id3v2::Id3v2;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::mp4::{AtomIdent, Mp4File};
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OpusFile, VorbisFile};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{fchown, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use tail::Tail;

type Result<T> = std::result::Result<T, String>;

const TEMP_PREFIX: &str = ".groovelint-";

fn context<T, E: std::fmt::Display>(what: &str, r: std::result::Result<T, E>) -> Result<T> {
    r.map_err(|e| format!("{what}: {e}"))
}

/// All genres of a file.
pub fn genres(path: &Path) -> Result<Vec<String>> {
    let read = || -> Result<Vec<String>> {
        let file = context("reading tags", Probe::open(path))?;
        let file = context("reading tags", file.guess_file_type())?;
        let file = context("reading tags", file.read())?;
        let tag = file.primary_tag().or_else(|| file.first_tag());
        Ok(tag.map_or_else(Vec::new, |t| {
            let genres = t.get_strings(ItemKey::Genre);
            genres
                .filter(|g| !g.is_empty())
                .map(str::to_owned)
                .collect()
        }))
    };
    std::panic::catch_unwind(read).unwrap_or_else(|_| Err("the tag parser crashed".to_owned()))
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

/// Replaces all genres of a file. `change` only serves to name the temporary file.
pub fn set_genres(path: &Path, change: i64, genres: &[String]) -> Result<()> {
    let format = format(path).ok_or("this file type cannot be changed yet")?;
    let before = context("reading the file", fs::symlink_metadata(path))?;
    if !before.is_file() {
        return Err("not a regular file".to_owned());
    }
    if before.nlink() > 1 {
        return Err("the file has hard links, for example a running torrent".to_owned());
    }
    let temp = temp_file(path, change);
    let result = std::panic::catch_unwind(|| build(path, &temp, format, genres))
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
    // makes the rename survive a power failure
    if let Some(Ok(dir)) = path.parent().map(File::open) {
        let _ = dir.sync_all();
    }
    Ok(())
}

fn build(path: &Path, temp: &Path, format: Format, genres: &[String]) -> Result<()> {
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
        Format::Mp3 => mp3(&mut old, &mut new, genres)?,
        _ => {
            context("copying the file", io::copy(&mut old, &mut new))?;
            let before = snapshot(&mut old, format)?;
            change(&mut new, format, genres)?;
            if snapshot(&mut new, format)? != before {
                return Err("the check failed: more than the genre would change".to_owned());
            }
        }
    }
    // the same view as everywhere else in the program; the type comes from the content
    if self::genres(temp)? != genres {
        return Err("the check failed: the new genre is not read back correctly".to_owned());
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

fn mp3(old: &mut File, new: &mut File, genres: &[String]) -> Result<()> {
    let Mp3 {
        head,
        mut tail,
        audio,
    } = read_mp3(old)?;
    // a new ID3v2 tag with nothing but the genre would hide the old title and artist
    let mut head = head.ok_or("the file has no ID3v2 tag, which cannot be created yet")?;
    let before = (head.clone(), tail.clone());
    head.set_text(*b"TCON", genres);
    let number = genres.first().and_then(|g| {
        let list = lofty::id3::v1::GENRES;
        list.iter().position(|k| k.eq_ignore_ascii_case(g))
    });
    tail.set_genre(genres, number.map(|n| n as u8));

    context("writing", new.write_all(&head.to_bytes()?))?;
    context("reading the file", old.seek(SeekFrom::Start(audio.0)))?;
    let copied = context(
        "copying the audio data",
        io::copy(&mut old.take(audio.1), new),
    )?;
    context("writing", new.write_all(&tail.to_bytes()))?;

    let check = read_mp3(new)?;
    let same = check
        .head
        .is_some_and(|h| h.without(*b"TCON") == before.0.without(*b"TCON"))
        && check.tail.without_genre() == before.1.without_genre()
        && copied == audio.1
        && check.audio.1 == audio.1;
    if !same {
        return Err("the check failed: more than the genre would change".to_owned());
    }
    Ok(())
}

fn change(file: &mut File, format: Format, genres: &[String]) -> Result<()> {
    let options = WriteOptions::default();
    let set = |c: &mut VorbisComments| {
        // field names ignore case, but `remove` does not
        let keys = c.items().map(|(k, _)| k.to_owned());
        let old: Vec<String> = keys.filter(|k| k.eq_ignore_ascii_case("genre")).collect();
        for key in old {
            c.remove(&key).for_each(drop);
        }
        for g in genres {
            c.push("GENRE".to_owned(), g.clone());
        }
    };
    let none = "the file has no tags, which cannot be created yet";
    // a macro, because the types share no trait for their comments
    macro_rules! edit {
        ($type:ty, $tag:ident, $change:expr) => {{
            context("reading tags", file.rewind())?;
            let mut f = context(
                "reading tags",
                <$type>::read_from(file, ParseOptions::new()),
            )?;
            $change(f.$tag());
            context("reading tags", file.rewind())?;
            context("writing tags", f.save_to(file, options))?;
        }};
    }
    match format {
        Format::Mp3 => unreachable!("has its own editor"),
        Format::Flac => {
            context("reading tags", file.rewind())?;
            let mut f = context(
                "reading tags",
                FlacFile::read_from(file, ParseOptions::new()),
            )?;
            if f.id3v2().is_some() {
                return Err("FLAC files with an ID3 tag cannot be changed yet".to_owned());
            }
            set(f.vorbis_comments_mut().ok_or(none)?);
            context("reading tags", file.rewind())?;
            context("writing tags", f.save_to(file, options))?;
        }
        Format::Opus => edit!(OpusFile, vorbis_comments_mut, set),
        Format::Vorbis => edit!(VorbisFile, vorbis_comments_mut, set),
        Format::Mp4 => {
            context("reading tags", file.rewind())?;
            let mut f = context(
                "reading tags",
                Mp4File::read_from(file, ParseOptions::new()),
            )?;
            let ilst = f.ilst_mut().ok_or(none)?;
            if genres.len() > 1 {
                return Err("several genres in M4A files are not supported".to_owned());
            }
            match genres.first() {
                Some(g) => ilst.set_genre(g.clone()),
                None => ilst.remove_genre(),
            }
            context("reading tags", file.rewind())?;
            context("writing tags", f.save_to(file, options))?;
        }
    }
    Ok(())
}

/// Everything in the file that must not change, as comparable pieces.
fn snapshot(file: &mut File, format: Format) -> Result<Vec<Vec<u8>>> {
    let comments = |c: &VorbisComments| -> Vec<Vec<u8>> {
        let items = c.items().filter(|(k, _)| !k.eq_ignore_ascii_case("genre"));
        let mut out: Vec<_> = items
            .map(|(k, v)| format!("{k}={v}").into_bytes())
            .collect();
        out.push(c.vendor().as_bytes().to_vec());
        for (picture, info) in lofty::ogg::OggPictureStorage::pictures(c) {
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
    let options = ParseOptions::new();
    Ok(match format {
        Format::Mp3 => unreachable!("has its own check"),
        Format::Flac => {
            let f = context("reading tags", FlacFile::read_from(file, options))?;
            let mut out = f.vorbis_comments().map(comments).unwrap_or_default();
            for (picture, info) in lofty::ogg::OggPictureStorage::pictures(&f) {
                out.push(format!("{:?} {info:?}", picture.pic_type()).into());
                out.push(picture.data().to_vec());
            }
            out.extend(flac_rest(file)?);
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
            let genre = [AtomIdent::Fourcc(*b"\xa9gen"), AtomIdent::Fourcc(*b"gnre")];
            let atoms = f.ilst().into_iter().flatten();
            let mut out: Vec<_> = atoms
                .filter(|a| !genre.contains(a.ident()))
                .map(|a| format!("{a:?}").into_bytes())
                .collect();
            out.push(format!("{:?}", f.properties().duration()).into());
            out
        }
    })
}

/// All metadata blocks lofty does not manage (cue sheets, seek tables, blocks of
/// other programs), and the length of the audio data.
fn flac_rest(file: &mut File) -> Result<Vec<Vec<u8>>> {
    let size = context("reading the file", file.metadata())?.len();
    if read_at(file, 0, 4)? != b"fLaC" {
        return Err("not a plain FLAC file".to_owned());
    }
    let mut out = Vec::new();
    let mut at = 4;
    loop {
        let head = read_at(file, at, 4)?;
        let length = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
        let kind = head[0] & 0x7f;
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
    Ok(out)
}
