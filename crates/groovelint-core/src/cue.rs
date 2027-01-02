//! Cue sheets: albums and mixes in a single file, with the tracks in a text file next to
//! it. Many of them still name the WAV file from which the FLAC file was made.

use crate::playlist::{decode, LARGEST};
use crate::sort::lists::plain;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// What is known about the sheet of a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    /// Relative to the library root.
    #[serde(skip)]
    pub path: PathBuf,
    /// The file as the sheet names it; `None` if it names several or none.
    pub names: Option<String>,
    pub tracks: usize,
    pub album: Option<String>,
    pub artist: Option<String>,
    pub genre: Option<String>,
    pub date: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Song {
    pub number: u32,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub start_ms: i64,
}

impl Sheet {
    /// Whether the whole sheet is about one file.
    pub fn is_image(&self) -> bool {
        self.names.is_some() && self.tracks > 1
    }

    /// Where the named file would be.
    fn named(&self) -> Option<PathBuf> {
        let name = self.names.as_deref()?.replace('\\', "/");
        let name = Path::new(&name);
        // a drive of another computer: only the name can be right
        let name = match name.is_absolute() || name.to_string_lossy().contains(":/") {
            true => Path::new(name.file_name()?),
            false => name,
        };
        plain(&self.path.parent()?.join(name))
    }

    /// Whether the sheet names this file, and not only one like it.
    pub fn is_right(&self, file: &Path) -> bool {
        self.named().is_some_and(|n| n == file)
    }

    /// The file that is meant. `audio` gives the music files of a folder.
    pub fn find<'a>(&self, audio: impl Fn(&Path) -> Vec<&'a Path>) -> Option<&'a Path> {
        let named = self.named()?;
        let low = |s: Option<&std::ffi::OsStr>| s.map(|s| s.to_string_lossy().to_lowercase());
        let near = audio(named.parent()?);
        let only = |test: &dyn Fn(&Path) -> bool, all: &[&'a Path]| {
            let mut hits = all.iter().filter(|p| test(p));
            hits.next().copied().filter(|_| hits.next().is_none())
        };
        if let Some(p) = near.iter().find(|p| **p == named) {
            return Some(p);
        }
        let same_name = |p: &Path| low(p.file_name()) == low(named.file_name());
        let same_stem = |p: &Path| low(p.file_stem()) == low(named.file_stem());
        // "Album.cue" or "Album.flac.cue"
        let stem = low(self.path.file_stem());
        let like_sheet = |p: &Path| low(p.file_stem()) == stem || low(p.file_name()) == stem;
        only(&same_name, &near)
            .or_else(|| only(&same_stem, &near))
            .or_else(|| only(&like_sheet, &audio(self.path.parent()?)))
    }
}

/// `TITLE "A" "B"` or `TITLE A`.
fn value(rest: &str) -> Option<String> {
    let rest = rest.trim();
    let text = match (rest.find('"'), rest.rfind('"')) {
        (Some(a), Some(b)) if a < b => &rest[a + 1..b],
        _ => rest.trim_matches('"'),
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Minutes, seconds and frames, of which a second has 75.
fn time(text: &str) -> Option<i64> {
    let mut parts = text.trim().split(':').map(|p| p.trim().parse::<i64>().ok());
    let (m, s, f) = (parts.next()??, parts.next()??, parts.next()??);
    Some((m.checked_mul(60)?.checked_add(s)?).checked_mul(1000)? + f.min(75) * 1000 / 75)
}

pub fn parse(data: &[u8]) -> (Sheet, Vec<Song>) {
    let (text, _) = decode(data);
    let mut sheet = Sheet::default();
    let mut songs: Vec<Song> = Vec::new();
    let mut files = Vec::new();
    // data tracks of a CD are no music
    let mut in_song = false;
    let mut in_track = false;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let song = songs.last_mut().filter(|_| in_song);
        match word.to_ascii_uppercase().as_str() {
            "FILE" => {
                // the type comes last
                let name = match rest.contains('"') {
                    true => rest,
                    false => rest.trim().rsplit_once(' ').map_or(rest, |(name, _)| name),
                };
                files.extend(value(name));
            }
            "TRACK" => {
                in_track = true;
                in_song = rest.trim().to_ascii_uppercase().ends_with("AUDIO");
                if in_song {
                    let number = rest.split_whitespace().next().and_then(|n| n.parse().ok());
                    songs.push(Song {
                        number: number.unwrap_or(songs.len() as u32 + 1),
                        ..Song::default()
                    });
                }
            }
            "TITLE" if in_track => song.into_iter().for_each(|s| s.title = value(rest)),
            "TITLE" => sheet.album = value(rest),
            "PERFORMER" if in_track => song.into_iter().for_each(|s| s.artist = value(rest)),
            "PERFORMER" => sheet.artist = value(rest),
            "INDEX" => {
                let start = rest.trim().split_once(char::is_whitespace);
                let start = start.filter(|(n, _)| n.parse() == Ok(1));
                if let (Some(s), Some(t)) = (song, start.and_then(|(_, t)| time(t))) {
                    s.start_ms = t;
                }
            }
            "REM" if !in_track => {
                let (what, rest) = rest.trim().split_once(' ').unwrap_or_default();
                match what.to_ascii_uppercase().as_str() {
                    "GENRE" => sheet.genre = value(rest),
                    "DATE" => sheet.date = value(rest),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    sheet.tracks = songs.len();
    files.dedup();
    if let [one] = &files[..] {
        sheet.names = Some(one.clone());
    }
    (sheet, songs)
}

pub fn read(root: &Path, path: &Path) -> std::io::Result<(Sheet, Vec<Song>)> {
    let full = root.join(path);
    if fs::metadata(&full)?.len() > LARGEST {
        return Err(std::io::Error::other("too big for a cue sheet"));
    }
    let (mut sheet, songs) = parse(&fs::read(full)?);
    path.clone_into(&mut sheet.path);
    Ok((sheet, songs))
}

/// Reads a textual CUESHEET Vorbis comment from a FLAC file. A native FLAC
/// CUESHEET metadata block is separate and is not treated as tag text.
pub fn read_embedded(root: &Path, path: &Path) -> Option<Sheet> {
    if !path
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("flac"))
    {
        return None;
    }
    let field = crate::edit::Field::other("CUESHEET")?;
    let fields = crate::edit::read(&root.join(path), [field].into_iter()).ok()?;
    let text = fields.get(&field)?.first()?;
    embedded_sheet(path, text)
}

fn embedded_sheet(path: &Path, text: &str) -> Option<Sheet> {
    let (mut sheet, _) = parse(text.as_bytes());
    if !sheet.is_image() {
        return None;
    }
    sheet.names = Some(path.file_name()?.to_string_lossy().into_owned());
    path.clone_into(&mut sheet.path);
    Some(sheet)
}

/// The sheet with another name in its only `FILE` line. The rest stays byte by byte.
pub fn renamed(data: &[u8], name: &str) -> Option<Vec<u8>> {
    let utf8 = std::str::from_utf8(data).is_ok();
    let name: Option<Vec<u8>> = match utf8 {
        true => Some(name.as_bytes().to_vec()),
        false => name
            .chars()
            .map(|c| u8::try_from(u32::from(c)).ok())
            .collect(),
    };
    let name = name?;
    let mut out = Vec::with_capacity(data.len());
    let mut done = false;
    for line in data.split_inclusive(|b| *b == b'\n') {
        let text = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
        let text = text.trim_ascii_start();
        let is_file = text
            .get(..5)
            .is_some_and(|w| w.eq_ignore_ascii_case(b"FILE "));
        if !is_file {
            out.extend(line);
            continue;
        }
        if done {
            return None;
        }
        let quote = |b: &u8| *b == b'"';
        let start = line.len() - text.len() + 5;
        let (a, b) = match (line.iter().position(quote), line.iter().rposition(quote)) {
            (Some(a), Some(b)) if a < b => (a, b + 1),
            _ => (
                start,
                start
                    + text[5..]
                        .trim_ascii_end()
                        .iter()
                        .rposition(|b| *b == b' ')?,
            ),
        };
        out.extend(&line[..a]);
        out.push(b'"');
        out.extend(&name);
        out.push(b'"');
        out.extend(&line[b..]);
        done = true;
    }
    done.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: &str = "\u{feff}REM GENRE \"Techno\"\r\nREM DATE 1999\r\nPERFORMER \"Größe\"\r\n\
        TITLE \"Alles \"Live\"\"\r\nFILE \"CDImage.wav\" WAVE\r\n  TRACK 01 AUDIO\r\n    \
        TITLE \"Eins\"\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    TITLE \"Zwei\"\r\n    \
        PERFORMER \"Gast\"\r\n    INDEX 00 04:58:00\r\n    INDEX 01 05:00:45\r\n  \
        TRACK 03 MODE1/2352\r\n    INDEX 01 70:00:00\r\n";

    #[test]
    fn embedded_sheet_names_the_flac_that_contains_it() {
        let path = Path::new("A/Album.flac");
        let sheet = embedded_sheet(path, SHEET).unwrap();
        assert_eq!(sheet.tracks, 2);
        assert_eq!(sheet.names.as_deref(), Some("Album.flac"));
        assert!(sheet.is_right(path));
    }

    #[test]
    fn parsing() {
        let (s, songs) = parse(SHEET.as_bytes());
        let text = |t: &str| Some(t.to_owned());
        assert_eq!((s.genre, s.date), (text("Techno"), text("1999")));
        assert_eq!((s.artist, s.album), (text("Größe"), text("Alles \"Live\"")));
        assert_eq!((s.names, s.tracks), (text("CDImage.wav"), 2));
        let two = Song {
            number: 2,
            title: text("Zwei"),
            artist: text("Gast"),
            start_ms: 300_600,
        };
        assert_eq!(songs[1], two);
        // Latin-1, without quotation marks, and several files
        let (s, _) = parse(b"TITLE Gr\xf6\xdfe\nFILE My Mix.mp3 MP3\nTRACK 01 AUDIO");
        assert_eq!((s.album, s.names), (text("Größe"), text("My Mix.mp3")));
        let (s, _) = parse(b"FILE \"1.wav\" WAVE\nTRACK 01 AUDIO\nFILE \"2.wav\" WAVE\n");
        assert_eq!(s.names, None);
        for bad in [
            &b""[..],
            b"FILE",
            b"\"",
            b"INDEX 01 9:9",
            b"TRACK",
            b"FILE \"",
            b"\xff\xfe",
        ] {
            assert!(!parse(bad).0.is_image());
        }
    }

    #[test]
    fn finding_the_file() {
        let find = |sheet: &str, names: &str, there: &[&str]| -> Option<String> {
            let s = Sheet {
                path: sheet.into(),
                names: Some(names.to_owned()),
                ..Sheet::default()
            };
            let all: Vec<&Path> = there.iter().map(|p| Path::new(*p)).collect();
            let found = s.find(|dir| {
                let here = all.iter().filter(|p| p.parent() == Some(dir));
                here.copied().collect()
            });
            found.map(|p| p.to_string_lossy().into_owned())
        };
        let yes = |p: &str| Some(p.to_owned());
        assert_eq!(
            find("A/x.cue", "b.flac", &["A/a.flac", "A/b.flac"]),
            yes("A/b.flac")
        );
        assert_eq!(
            find("A/x.cue", "B.WAV", &["A/a.flac", "A/b.flac"]),
            yes("A/b.flac")
        );
        assert_eq!(find("A/x.cue", "CDImage.wav", &["A/X.ape"]), yes("A/X.ape"));
        assert_eq!(
            find("A/x.flac.cue", "a.wav", &["A/x.flac"]),
            yes("A/x.flac")
        );
        assert_eq!(
            find("A/x.cue", "C:\\Rips\\y.wav", &["A/y.flac"]),
            yes("A/y.flac")
        );
        // nobody knows which one
        assert_eq!(find("A/x.cue", "b.wav", &["A/b.flac", "A/b.mp3"]), None);
        assert_eq!(find("A/x.cue", "../../b.wav", &["b.flac"]), None);
        assert_eq!(find("A/x.cue", "b.wav", &["A/01.flac", "A/02.flac"]), None);
    }

    #[test]
    fn another_name() {
        let new = renamed(SHEET.as_bytes(), "Neu.flac").unwrap();
        let wanted = SHEET.replace("CDImage.wav", "Neu.flac");
        assert_eq!(String::from_utf8(new).unwrap(), wanted);
        let new = renamed(b"TITLE \xdf\nFILE a b.mp3 MP3\r\nTRACK", "ß.mp3").unwrap();
        assert_eq!(new, b"TITLE \xdf\nFILE \"\xdf.mp3\" MP3\r\nTRACK");
        assert_eq!(renamed(b"FILE \"a\" WAVE\nFILE \"b\" WAVE\n", "c"), None);
        assert_eq!(renamed(b"TITLE x", "c"), None);
    }
}
