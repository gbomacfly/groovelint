//! Playlists and cue sheets name files by their path. When files move, they follow.

use crate::cue::{self, Sheet};
use crate::is_audio;
use crate::playlist::{Format, Playlist, LARGEST};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    M3u,
    Pls,
    Cue,
    Xspf,
}

fn kind(path: &Path) -> Option<Kind> {
    let e = path.extension()?.to_str()?.to_lowercase();
    Some(match e.as_str() {
        "m3u" | "m3u8" => Kind::M3u,
        "pls" => Kind::Pls,
        "cue" => Kind::Cue,
        "xspf" => Kind::Xspf,
        _ => return None,
    })
}

/// All lists in a library. On a slow drive, that takes a while.
fn everywhere(library: &Path) -> Vec<PathBuf> {
    let shown =
        |e: &walkdir::DirEntry| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.');
    let all = WalkDir::new(library).sort_by_file_name().into_iter();
    let all = all.filter_entry(shown).flatten();
    all.filter(|e| e.file_type().is_file() && kind(e.path()).is_some())
        .filter_map(|e| Some(e.path().strip_prefix(library).ok()?.to_path_buf()))
        .collect()
}

/// The `known` ones, wherever they are now, and those in the folders of the moved files and
/// above them, which may be newer than the last scan.
fn nearby(
    library: &Path,
    moves: &HashMap<PathBuf, PathBuf>,
    known: &[PathBuf],
) -> BTreeSet<PathBuf> {
    let now = |p: &PathBuf| moves.get(p).unwrap_or(p).clone();
    let mut out: BTreeSet<PathBuf> = known.iter().map(now).collect();
    let places = moves.iter().flat_map(|(a, b)| [a, b]);
    let folders: BTreeSet<&Path> = places.flat_map(|p| p.ancestors().skip(1)).collect();
    for folder in folders {
        let all = fs::read_dir(library.join(folder)).into_iter().flatten();
        for e in all.flatten() {
            let path = folder.join(e.file_name());
            let hidden = e.file_name().to_string_lossy().starts_with('.');
            if !hidden && kind(&path).is_some() {
                out.insert(path);
            }
        }
    }
    out
}

/// Path, old and new contents of all lists that name moved files or have been moved
/// themselves. The files are in their new places already. `known`: all lists the last scan
/// has found; without that, the whole library is searched.
pub fn adapt(
    library: &Path,
    moves: &HashMap<PathBuf, PathBuf>,
    skip: &HashSet<PathBuf>,
    known: Option<&[PathBuf]>,
) -> Vec<(PathBuf, Vec<u8>, Vec<u8>)> {
    let mut out = Vec::new();
    let before: HashMap<&PathBuf, &PathBuf> = moves.iter().map(|(a, b)| (b, a)).collect();
    let mut audio: HashMap<&Path, Vec<&Path>> = HashMap::new();
    for p in moves.keys().filter(|p| is_audio(p)) {
        let folder = p.parent().unwrap_or(Path::new(""));
        audio.entry(folder).or_default().push(p);
    }
    let all: Vec<PathBuf> = match known {
        Some(known) => nearby(library, moves, known).into_iter().collect(),
        None => everywhere(library),
    };
    for path in all {
        let Some(kind) = kind(&path).filter(|_| !skip.contains(&path)) else {
            continue;
        };
        let whole = library.join(&path);
        let fits = |m: fs::Metadata| m.is_file() && m.len() <= LARGEST;
        if !whole.symlink_metadata().is_ok_and(fits) {
            continue;
        }
        let Ok(old) = fs::read(&whole) else {
            continue;
        };
        let old_path = before.get(&path).copied().unwrap_or(&path);
        let parent = |p: &Path| p.parent().unwrap_or(Path::new("")).to_path_buf();
        // "Album.wav" in the sheet can mean "Album.flac"
        let sheet = (kind == Kind::Cue).then(|| Sheet {
            path: old_path.clone(),
            ..cue::parse(&old).0
        });
        let place = Place {
            sheet,
            audio: &audio,
            library,
            from: parent(old_path),
            to: parent(&path),
            moves,
        };
        let new = rewrite(&old, kind, &place);
        if new != old {
            out.push((path, old, new));
        }
    }
    out
}

struct Place<'a> {
    /// Of a cue sheet, where it was before.
    sheet: Option<Sheet>,
    /// Moved music by its old folder.
    audio: &'a HashMap<&'a Path, Vec<&'a Path>>,
    library: &'a Path,
    /// Folder of the list, before and after.
    from: PathBuf,
    to: PathBuf,
    moves: &'a HashMap<PathBuf, PathBuf>,
}

/// XSPF has its paths encoded and not one per line.
fn rewrite_xspf(data: &[u8], place: &Place<'_>) -> Vec<u8> {
    let mut list = Playlist::parse(data, Format::Xspf);
    let mut any = false;
    for e in &mut list.entries {
        let new = place.adapted(e.location.as_bytes(), true);
        if let Some(new) = new.and_then(|n| String::from_utf8(n).ok()) {
            e.location = new;
            any = true;
        }
    }
    match any {
        true => list.build(Format::Xspf),
        false => data.to_vec(),
    }
}

fn rewrite(data: &[u8], kind: Kind, place: &Place<'_>) -> Vec<u8> {
    if kind == Kind::Xspf {
        return rewrite_xspf(data, place);
    }
    let mut out = Vec::with_capacity(data.len());
    // old playlists are in Latin-1, where every byte is a character
    let utf8 = std::str::from_utf8(data).is_ok();
    for line in data.split_inclusive(|b| *b == b'\n') {
        let end = line.len()
            - line
                .iter()
                .rev()
                .take_while(|b| b"\r\n".contains(b))
                .count();
        let (text, newline) = line.split_at(end);
        // the mark at the start of some UTF-8 files
        let mark = usize::from(text.starts_with(b"\xef\xbb\xbf")) * 3;
        let (mark, text) = text.split_at(mark);
        out.extend(mark);
        match entry(text, kind).and_then(|(a, b)| Some((a, b, place.adapted(&text[a..b], utf8)?))) {
            Some((a, b, new)) => {
                out.extend(&text[..a]);
                out.extend(new);
                out.extend(&text[b..]);
            }
            None => out.extend(text),
        }
        out.extend(newline);
    }
    out
}

/// Where in the line the path is.
fn entry(line: &[u8], kind: Kind) -> Option<(usize, usize)> {
    let starts = |start: &str| {
        let head = line.get(..start.len());
        head.is_some_and(|h| h.eq_ignore_ascii_case(start.as_bytes()))
    };
    match kind {
        Kind::M3u => (!line.is_empty() && line[0] != b'#').then_some((0, line.len())),
        Kind::Pls => {
            let at = line.iter().position(|b| *b == b'=')?;
            let digits = line.get(4..at)?;
            let fits = starts("file") && digits.iter().all(u8::is_ascii_digit);
            fits.then_some((at + 1, line.len()))
        }
        Kind::Xspf => None,
        Kind::Cue => {
            let text = line.iter().position(|b| !b.is_ascii_whitespace())?;
            if !line[text..]
                .get(..5)
                .is_some_and(|h| h.eq_ignore_ascii_case(b"FILE "))
            {
                return None;
            }
            let a = line.iter().position(|b| *b == b'"')? + 1;
            let b = line.iter().rposition(|b| *b == b'"')?;
            (a < b).then_some((a, b))
        }
    }
}

impl Place<'_> {
    /// The new text for an entry, if it has to change.
    fn adapted(&self, entry: &[u8], utf8: bool) -> Option<Vec<u8>> {
        let text = match utf8 {
            true => String::from_utf8(entry.to_vec()).ok()?,
            false => entry.iter().copied().map(char::from).collect(),
        };
        let backslashes = text.contains('\\') && !text.contains('/');
        let path = match backslashes {
            true => text.replace('\\', "/"),
            false => text.clone(),
        };
        if path.contains("://") {
            return None;
        }
        let path = Path::new(&path);
        let absolute = path.is_absolute();
        let old = match absolute {
            true => path.strip_prefix(self.library).ok()?.to_path_buf(),
            false => plain(&self.from.join(path))?,
        };
        let meant = self.sheet.as_ref().filter(|_| {
            !self.moves.contains_key(&old) && self.library.join(&old).symlink_metadata().is_err()
        });
        let meant = meant.and_then(|s| {
            s.find(|dir| self.audio.get(dir).cloned().unwrap_or_default())
                .and_then(|p| self.moves.get(p))
        });
        let new = meant.or_else(|| self.moves.get(&old)).unwrap_or(&old);
        if *new == old && (absolute || self.from == self.to) {
            return None;
        }
        let new = match absolute {
            true => self.library.join(new),
            false => relative(&self.to, new),
        };
        let new = new.to_str()?;
        let new = match backslashes {
            true => new.replace('/', "\\"),
            false => new.to_owned(),
        };
        if utf8 {
            return Some(new.into_bytes());
        }
        new.chars()
            .map(|c| u8::try_from(u32::from(c)).ok())
            .collect()
    }
}

/// Without "." and ".."; `None` if it leads out of the library.
pub fn plain(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Normal(n) => out.push(n),
            Component::CurDir => {}
            Component::ParentDir if out.pop() => {}
            _ => return None,
        }
    }
    Some(out)
}

pub fn relative(from: &Path, to: &Path) -> PathBuf {
    let same = from
        .iter()
        .zip(to.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let up = from.iter().skip(same).map(|_| "..".as_ref());
    up.chain(to.iter().skip(same)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &[u8], kind: Kind, from: &str, to: &str) -> Vec<u8> {
        let moves = [("Old/a.mp3", "New/Ä/b.mp3"), ("Old/x.mp3", "Old/y.mp3")];
        let moves = moves.map(|(a, b)| (a.into(), b.into())).into();
        let sheet = (kind == Kind::Cue).then(|| Sheet {
            path: Path::new(from).join("list.cue"),
            ..cue::parse(text).0
        });
        let old = [Path::new("Old/a.mp3"), Path::new("Old/x.mp3")];
        let audio = [(Path::new("Old"), old.to_vec())].into();
        let place = Place {
            sheet,
            audio: &audio,
            library: Path::new("/music"),
            from: from.into(),
            to: to.into(),
            moves: &moves,
        };
        rewrite(text, kind, &place)
    }

    #[test]
    fn known_lists_save_the_search() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for f in ["Rock/A", "Lists", "Far"] {
            fs::create_dir_all(root.join(f)).unwrap();
        }
        let lists = ["top.m3u", "Rock/new.m3u", "Lists/known.m3u", "Far/new.m3u"];
        for l in lists {
            let up = "../".repeat(l.matches('/').count());
            fs::write(root.join(l), format!("{up}Rock/A/old.mp3\n")).unwrap();
        }
        let moves = [("Rock/A/old.mp3".into(), "Rock/A/new.mp3".into())].into();
        let names = |known: Option<&[PathBuf]>| {
            let all = adapt(root, &moves, &HashSet::new(), known);
            all.into_iter().map(|(p, ..)| p).collect::<BTreeSet<_>>()
        };
        let all = |l: &[&str]| l.iter().map(PathBuf::from).collect::<BTreeSet<_>>();
        assert_eq!(names(None), all(&lists));
        // the one far away appeared after the last scan
        assert_eq!(names(Some(&["Lists/known.m3u".into()])), all(&lists[..3]));
    }

    #[test]
    fn playlists() {
        let old = "\u{feff}#EXTM3U\r\n#EXTINF:1,Old/a.mp3\r\nOld/a.mp3\r\nother.mp3\r\n\r\n/music/Old/a.mp3\nhttp://x/Old/a.mp3";
        let new = "\u{feff}#EXTM3U\r\n#EXTINF:1,Old/a.mp3\r\nNew/Ä/b.mp3\r\nother.mp3\r\n\r\n/music/New/Ä/b.mp3\nhttp://x/Old/a.mp3";
        assert_eq!(run(old.as_bytes(), Kind::M3u, "", ""), new.as_bytes());
        let old = b"../Old/a.mp3\n..\\Old\\x.mp3\n../../out.mp3\nz.mp3";
        let new = "../../New/Ä/b.mp3\n..\\..\\Old\\y.mp3\n../../out.mp3\n../../Lists/z.mp3";
        assert_eq!(run(old, Kind::M3u, "Lists", "P/Q"), new.as_bytes());
        let old = b"[playlist]\nFile1=Old/x.mp3\nTitle1=Old/x.mp3\n";
        let new = b"[playlist]\nFile1=Old/y.mp3\nTitle1=Old/x.mp3\n";
        assert_eq!(run(old, Kind::Pls, "", ""), new);
    }

    #[test]
    fn latin1_stays_latin1() {
        let new = run(b"\xdcb.mp3\nOld/a.mp3", Kind::M3u, "", "");
        assert_eq!(new, b"\xdcb.mp3\nNew/\xc4/b.mp3");
        let old = b"S\xfc/../Old/x.mp3";
        assert_eq!(run(old, Kind::M3u, "", ""), b"Old/y.mp3");
    }

    #[test]
    fn xspf() {
        let track = |path: &str| {
            format!("<playlist><trackList>\n    <track><location>{path}</location><x/></track>\n  </trackList></playlist>")
        };
        let new = run(track("Old/a.mp3").as_bytes(), Kind::Xspf, "", "");
        assert_eq!(String::from_utf8(new).unwrap(), track("New/%C3%84/b.mp3"));
        let new = run(
            track("file:///music/Old/a.mp3").as_bytes(),
            Kind::Xspf,
            "",
            "",
        );
        assert_eq!(
            String::from_utf8(new).unwrap(),
            track("file:///music/New/%C3%84/b.mp3")
        );
        let same = b"<trackList> <track><location>z.mp3</location></track></trackList>";
        assert_eq!(run(same, Kind::Xspf, "", ""), same);
    }

    #[test]
    fn cue_sheets() {
        let old = b"TITLE \"a.mp3\"\r\nFILE \"a.mp3\" MP3\r\n  TRACK 01 AUDIO\r\n";
        let new = b"TITLE \"a.mp3\"\r\nFILE \"b.mp3\" MP3\r\n  TRACK 01 AUDIO\r\n";
        assert_eq!(run(old, Kind::Cue, "Old", "New/Ä"), new);
        // it was a WAV file once
        let old = b"FILE \"A.wav\" WAVE\n";
        let new = b"FILE \"b.mp3\" WAVE\n";
        assert_eq!(run(old, Kind::Cue, "Old", "New/\u{c4}"), new);
    }
}
