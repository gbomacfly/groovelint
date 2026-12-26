//! Reads files whose ID3v2 tag has broken entries.
//!
//! The tag library gives up on the whole file because of a single one, such as an empty
//! list of involved people. Players only leave out that entry, and so do we.

use crate::edit::id3v2::{self, Frame, Id3v2};
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFile};
use lofty::mpeg::MpegFile;
use lofty::probe::Probe;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// More than any tag with a few large pictures.
const LARGEST: usize = 64 << 20;

/// All tags and what is known about the sound.
pub(crate) fn read(path: &Path) -> Result<TaggedFile> {
    let first = Probe::open(path)?.guess_file_type()?.read();
    if first.is_ok() {
        return Ok(first?);
    }
    match without_broken(path) {
        Some(file) => {
            let again = Probe::new(BufReader::new(file)).guess_file_type()?.read();
            // if it is something else, the first reason says more
            Ok(again.or(first)?)
        }
        None => Ok(first?),
    }
}

/// The same file with a tag that only holds what can be read. `None` if that is not it.
fn without_broken(path: &Path) -> Option<Patched> {
    let mut file = File::open(path).ok()?;
    let mut start = [0; id3v2::HEADER];
    file.read_exact(&mut start).ok()?;
    let area = id3v2::area(&start).ok()??;
    if area > LARGEST {
        return None;
    }
    let mut head = vec![0; area];
    file.rewind().ok()?;
    file.read_exact(&mut head).ok()?;
    let mut tag = Id3v2::parse(&head).ok()?;
    let before = tag.frames.len();
    let all = std::mem::take(&mut tag.frames);
    let good = all.into_iter().filter(|f| readable(&tag, f)).collect();
    tag.frames = good;
    if tag.frames.len() == before {
        return None;
    }
    // of the same length, so the sound begins where it did
    let new = match tag.frames.is_empty() {
        true => {
            head[id3v2::HEADER..].fill(0);
            head
        }
        false => {
            tag.fit(Some(area));
            tag.to_bytes().ok().filter(|b| b.len() == area)?
        }
    };
    file.rewind().ok()?;
    Some(Patched {
        head: new,
        file,
        at: 0,
    })
}

/// Whether the tag library gets along with this one.
fn readable(tag: &Id3v2, frame: &Frame) -> bool {
    // without any other frames, these have been taken out
    let mut one = tag.clone();
    one.frames = vec![frame.clone()];
    one.area = 0;
    let Ok(bytes) = one.to_bytes() else {
        return false;
    };
    let options = ParseOptions::new().read_properties(false);
    let read = || MpegFile::read_from(&mut Cursor::new(bytes), options).is_ok();
    std::panic::catch_unwind(read).unwrap_or(false)
}

/// A file with another beginning of the same length.
struct Patched {
    head: Vec<u8>,
    file: File,
    at: u64,
}

impl Read for Patched {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let start = usize::try_from(self.at).unwrap_or(usize::MAX);
        let n = match self.head.get(start..).filter(|h| !h.is_empty()) {
            Some(mut h) => h.read(out)?,
            None => {
                self.file.seek(SeekFrom::Start(self.at))?;
                self.file.read(out)?
            }
        };
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for Patched {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let (from, by) = match to {
            SeekFrom::Start(n) => (n, 0),
            SeekFrom::Current(n) => (self.at, n),
            SeekFrom::End(n) => (self.file.metadata()?.len(), n),
        };
        self.at = from
            .checked_add_signed(by)
            .ok_or(std::io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::{self, Field};
    use crate::read_track;

    fn frame(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let size = (data.len() as u32).to_be_bytes();
        [&id[..], &size, &[0, 0], data].concat()
    }

    fn file(frames: &[Vec<u8>]) -> Vec<u8> {
        let mut body = frames.concat();
        body.resize(3000, 0);
        let n = body.len();
        let size = [0, 0, (n >> 7) as u8, (n & 0x7f) as u8];
        let sound = include_bytes!("../../testlib/fixtures/silence.mp3");
        // the fixture may bring a tag of its own
        let skip = match edit::id3v2::area(sound) {
            Ok(Some(a)) => a,
            _ => 0,
        };
        [&b"ID3\x03\0\0"[..], &size, &body, &sound[skip..]].concat()
    }

    /// As from a file that was bought and then went through several programs.
    #[test]
    fn one_broken_entry_does_not_hide_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mp3");
        let traktor = frame(b"PRIV", b"TRAKTOR4\0DMRT and more");
        let good = [
            frame(b"TPE1", b"\0The Avener"),
            frame(b"TIT2", b"\0Fade Out Lines"),
        ];
        std::fs::write(&path, file(&good)).unwrap();
        let fine = read_track(&path).unwrap();
        for broken in [
            frame(b"IPLS", b"\0"),
            frame(b"COMM", b"\0"),
            frame(b"APIC", b"\x09"),
        ] {
            let all = [
                good[0].clone(),
                broken.clone(),
                good[1].clone(),
                traktor.clone(),
            ];
            std::fs::write(&path, file(&all)).unwrap();
            let track = read_track(&path).unwrap();
            assert_eq!(track, fine, "{:?}", &broken[..4]);
            assert!(track.duration_ms > 0);

            // it can be changed, and nothing else in it does
            let genre = [(Field::Genre, vec!["Deep House".to_owned()])].into();
            edit::write(&path, 1, &genre).unwrap();
            assert_eq!(
                read_track(&path).unwrap().genre.as_deref(),
                Some("Deep House")
            );
            let bytes = std::fs::read(&path).unwrap();
            for part in [&broken, &traktor] {
                assert!(bytes.windows(part.len()).any(|w| w == &part[..]));
            }
        }
        // nothing but broken entries
        std::fs::write(&path, file(&[frame(b"IPLS", b"\0")])).unwrap();
        assert_eq!(read_track(&path).unwrap().title, None);
        // no music at all
        std::fs::write(&path, &file(&[frame(b"IPLS", b"\0")])[..3010]).unwrap();
        assert!(read_track(&path).is_err());
    }
}
