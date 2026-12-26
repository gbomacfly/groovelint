//! Turns a flat list of files into albums.
//!
//! The folder decides, not the tags: tags are what we want to check, so they
//! cannot be trusted for grouping. Tags only split folders that clearly hold
//! several albums, such as a folder of loose tracks.

use crate::db::File;
use crate::Track;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Share of tracks an album title needs so that other titles in the same folder
/// count as mistakes and not as separate albums.
const DOMINANT_PERCENT: usize = 75;

/// In a folder with several albums, smaller groups count as loose tracks.
const SMALLEST_ALBUM: usize = 3;

const DISC_WORDS: &[&str] = &[
    "cd",
    "disc",
    "disk",
    "dvd",
    "sacd",
    "vinyl",
    "lp",
    "cassette",
    "medium",
    "blu-ray",
    "digital media",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Album,
    Compilation,
    /// Single tracks in a folder without a common album.
    Loose,
}

#[derive(Debug)]
pub struct Album<'a> {
    /// Relative to the library root, without the disc folder.
    pub folder: PathBuf,
    /// Most common title; `None` if no track has one.
    pub title: Option<String>,
    pub artist: Option<String>,
    pub kind: Kind,
    pub files: Vec<&'a File>,
}

impl<'a> Album<'a> {
    pub fn tracks(&self) -> impl Iterator<Item = (&'a File, &'a Track)> + '_ {
        self.files
            .iter()
            .filter_map(|f| f.track.as_ref().ok().map(|t| (*f, t)))
    }
}

/// Disc number from names like `CD 01`, `Disc2 - Live` or `Digital Media 01`.
pub fn disc_folder(name: &str) -> Option<u32> {
    let name = name.trim().to_lowercase();
    DISC_WORDS.iter().find_map(|word| {
        // 12" Vinyl 01: a size may come first
        let start = name.find(word)?;
        let prefix = &name[..start];
        if prefix
            .chars()
            .any(|c| !(c.is_ascii_digit() || "\"″ ".contains(c)))
        {
            return None;
        }
        let rest = name[start + word.len()..].trim_start_matches([' ', '-', '_', '.', '#']);
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let after = rest[digits..].chars().next();
        if !(1..=2).contains(&digits) || after.is_some_and(char::is_alphanumeric) {
            return None;
        }
        rest[..digits].parse().ok()
    })
}

/// Tracks as on the album: disc, number, and then the name. What has no number comes last.
pub fn track_order(path: &Path, disc: Option<&str>, track: Option<&str>) -> (u32, u32) {
    let folder = || disc_folder(&path.parent()?.file_name()?.to_string_lossy());
    let disc = crate::check::number(disc).or_else(folder).unwrap_or(1);
    let track = crate::check::number(track).filter(|n| *n > 0);
    (disc, track.unwrap_or(u32::MAX))
}

/// The same for a file.
pub fn order_of(f: &File) -> (u32, u32) {
    let t = f.track.as_ref().ok();
    let (disc, track) = (
        t.and_then(|t| t.disc_number.as_deref()),
        t.and_then(|t| t.track_number.as_deref()),
    );
    track_order(&f.path, disc, track)
}

/// Without the folder of a disc.
pub fn album_folder(file: &Path) -> &Path {
    let dir = file.parent().unwrap_or(Path::new(""));
    let is_disc = dir
        .file_name()
        .is_some_and(|n| disc_folder(&n.to_string_lossy()).is_some());
    match dir.parent() {
        Some(parent) if is_disc => parent,
        _ => dir,
    }
}

/// Spelling variants of a title compare equal: case, spaces, punctuation.
/// Titles made of nothing else (like "!!!") are kept as they are.
pub fn key(title: &str) -> String {
    let k: String = title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    if k.is_empty() {
        title.trim().to_owned()
    } else {
        k
    }
}

pub fn group(files: &[File]) -> Vec<Album<'_>> {
    let mut folders: BTreeMap<&Path, Vec<&File>> = BTreeMap::new();
    for f in files {
        folders.entry(album_folder(&f.path)).or_default().push(f);
    }
    let mut albums = Vec::new();
    for (folder, files) in folders {
        // a file with a cue sheet is an album of its own, or a disc of one
        let (images, files): (Vec<&File>, Vec<&File>) =
            files.into_iter().partition(|f| f.sheet.is_some());
        let mut whole: BTreeMap<String, Vec<&File>> = BTreeMap::new();
        for f in images {
            let title = f.track.as_ref().ok().and_then(|t| t.album.as_deref());
            match title.map(key).filter(|k| !k.is_empty()) {
                Some(k) => whole.entry(k).or_default().push(f),
                None => albums.push(build(folder, vec![f])),
            }
        }
        albums.extend(whole.into_values().map(|group| build(folder, group)));
        if files.is_empty() {
            continue;
        }
        let mut titles: BTreeMap<String, Vec<&File>> = BTreeMap::new();
        let mut untitled = Vec::new();
        for f in &files {
            let title = f.track.as_ref().ok().and_then(|t| t.album.as_deref());
            match title.map(key).filter(|k| !k.is_empty()) {
                Some(k) => titles.entry(k).or_default().push(f),
                None => untitled.push(*f),
            }
        }
        let titled = files.len() - untitled.len();
        let largest = titles.values().map(Vec::len).max().unwrap_or(0);
        if largest * 100 >= titled * DOMINANT_PERCENT {
            albums.push(build(folder, files));
        } else {
            let mut loose = untitled;
            for group in titles.into_values() {
                if group.len() >= SMALLEST_ALBUM {
                    albums.push(build(folder, group));
                } else {
                    loose.extend(group);
                }
            }
            if !loose.is_empty() {
                loose.sort_by(|a, b| a.path.cmp(&b.path));
                albums.push(Album {
                    folder: folder.to_path_buf(),
                    title: None,
                    artist: None,
                    kind: Kind::Loose,
                    files: loose,
                });
            }
        }
    }
    albums
}

fn build<'a>(folder: &Path, files: Vec<&'a File>) -> Album<'a> {
    let tracks: Vec<&Track> = files.iter().filter_map(|f| f.track.as_ref().ok()).collect();
    let title = most_common(tracks.iter().filter_map(|t| t.album.as_deref()));
    let album_artist = most_common(tracks.iter().filter_map(|t| t.album_artist.as_deref()));
    let artist = most_common(tracks.iter().filter_map(|t| t.artist.as_deref()));
    let artist_share = tracks.iter().filter(|t| t.artist == artist).count();
    let compilation = match &album_artist {
        Some(a) => matches!(
            key(a).as_str(),
            "variousartists" | "various" | "va" | "diverse" | "verschiedeneinterpreten"
        ),
        // no album artist: a compilation if no artist holds half of the tracks
        None => tracks.len() > 2 && artist_share * 2 < tracks.len(),
    };
    Album {
        folder: folder.to_path_buf(),
        // readable, but not one album title
        kind: if title.is_none() && !tracks.is_empty() {
            Kind::Loose
        } else if compilation {
            Kind::Compilation
        } else {
            Kind::Album
        },
        title,
        artist: album_artist.or(if compilation { None } else { artist }),
        files,
    }
}

/// Ties go to the alphabetically first value, so the result is stable.
pub(crate) fn most_common<'a>(values: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for v in values {
        *counts.entry(v).or_default() += 1;
    }
    let max = counts.values().copied().max()?;
    counts
        .into_iter()
        .find(|(_, n)| *n == max)
        .map(|(v, _)| v.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, album: Option<&str>, artist: &str) -> File {
        File {
            size: 0,
            added: 0,
            uid: 0,
            sheet: None,
            path: path.into(),
            track: Ok(Track {
                album: album.map(Into::into),
                artist: Some(artist.into()),
                ..Track::default()
            }),
        }
    }

    #[test]
    fn disc_folders() {
        for (name, disc) in [
            ("CD 01", 1),
            ("cd2", 2),
            ("Disc 3 - Live", 3),
            ("Digital Media 01", 1),
            ("12\" Vinyl 02", 2),
            ("Disk_1", 1),
        ] {
            assert_eq!(disc_folder(name), Some(disc), "{name}");
        }
        for name in [
            "CD",
            "Discovery",
            "Disco 2000",
            "LP1984",
            "ACDC 2",
            "Medium",
            "CD 1st",
        ] {
            assert_eq!(disc_folder(name), None, "{name}");
        }
    }

    #[test]
    fn discs_form_one_album() {
        let f = [
            file("A/X (2001)/CD 01/1.mp3", Some("X"), "A"),
            file("A/X (2001)/CD 02/1.mp3", Some("X"), "A"),
            file("A/Y/1.mp3", Some("Y"), "A"),
        ];
        let a = group(&f);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].folder, Path::new("A/X (2001)"));
        assert_eq!(a[0].files.len(), 2);
    }

    #[test]
    fn loose_tracks_are_split_but_typos_are_not() {
        let loose: Vec<File> = (0..4)
            .map(|i| file(&format!("Mix/{i}.mp3"), Some(&format!("Album {i}")), "A"))
            .collect();
        let a = group(&loose);
        assert_eq!((a.len(), a[0].kind), (1, Kind::Loose));

        let mut typo: Vec<File> = (0..9)
            .map(|i| file(&format!("X/{i}.mp3"), Some("Right"), "A"))
            .collect();
        typo.push(file("X/9.mp3", Some("Wrogn"), "A"));
        typo.push(file("X/10.mp3", None, "A"));
        let a = group(&typo);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].title.as_deref(), Some("Right"));
    }

    #[test]
    fn real_albums_in_a_mixed_folder_stay_albums() {
        let mut f: Vec<File> = (0..5)
            .map(|i| file(&format!("Mix/a{i}.mp3"), Some("Whole"), "A"))
            .collect();
        f.extend((0..4).map(|i| file(&format!("Mix/b{i}.mp3"), Some(&format!("S {i}")), "A")));
        let a = group(&f);
        assert_eq!(a.len(), 2);
        assert_eq!((a[0].kind, a[0].files.len()), (Kind::Album, 5));
        assert_eq!((a[1].kind, a[1].files.len()), (Kind::Loose, 4));
    }

    #[test]
    fn spelling_variants_are_one_album() {
        let f = [
            file("X/1.mp3", Some("Große Nächte"), "A"),
            file("X/2.mp3", Some("große  nächte!"), "A"),
        ];
        assert_eq!(group(&f).len(), 1);
    }

    #[test]
    fn untagged_folder_is_one_album() {
        let f = [file("X/1.mp3", None, "A"), file("X/2.mp3", None, "A")];
        let a = group(&f);
        assert_eq!((a.len(), a[0].files.len()), (1, 2));
        assert_eq!((&a[0].title, a[0].kind), (&None, Kind::Loose));
    }

    #[test]
    fn compilation_without_album_artist() {
        let f: Vec<File> = (0..5)
            .map(|i| file(&format!("X/{i}.mp3"), Some("Hits"), &format!("Artist {i}")))
            .collect();
        assert_eq!(group(&f)[0].kind, Kind::Compilation);
    }
}
