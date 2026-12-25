//! Finds files again that a playlist has lost.

use super::Entry;
use crate::album::key;
use crate::db::File;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

/// More than this does not help anybody to choose.
const MOST: usize = 8;
/// Seconds by which the length may differ.
const TOLERANCE: i64 = 3;

/// All files of a library, by everything a playlist may still know about them.
pub struct Index<'a> {
    files: &'a [File],
    paths: HashMap<&'a Path, usize>,
    names: HashMap<String, Vec<usize>>,
    stems: HashMap<String, Vec<usize>>,
    titles: HashMap<String, Vec<usize>>,
}

fn text(name: Option<&std::ffi::OsStr>) -> std::borrow::Cow<'_, str> {
    name.unwrap_or_default().to_string_lossy()
}

/// Macs write "ä" in two parts, and other systems ignore upper and lower case.
fn same(text: &str) -> String {
    text.nfc().flat_map(char::to_lowercase).collect()
}

impl<'a> Index<'a> {
    pub fn new(files: &'a [File]) -> Self {
        let mut out = Self {
            files,
            paths: HashMap::with_capacity(files.len()),
            names: HashMap::with_capacity(files.len()),
            stems: HashMap::with_capacity(files.len()),
            titles: HashMap::with_capacity(files.len()),
        };
        for (i, f) in files.iter().enumerate() {
            out.paths.insert(&f.path, i);
            let name = same(&text(f.path.file_name()));
            out.names.entry(name).or_default().push(i);
            let stem = key(&same(&text(f.path.file_stem())));
            out.stems.entry(stem).or_default().push(i);
            if let Ok(t) = &f.track {
                if let (Some(a), Some(t)) = (&t.artist, &t.title) {
                    let both = key(&same(&format!("{a}{t}")));
                    out.titles.entry(both).or_default().push(i);
                }
            }
        }
        out
    }

    pub fn file(&self, path: &Path) -> Option<&'a File> {
        self.paths.get(path).map(|i| &self.files[*i])
    }

    /// Files that this entry may mean, and whether the first is certain.
    pub fn find(&self, entry: &Entry) -> (Vec<&'a PathBuf>, bool) {
        let text = same(&entry.location.replace('\\', "/"));
        let parts: Vec<&str> = text.rsplit('/').collect();
        let name = parts.first().copied().unwrap_or_default();
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        let none = Vec::new();

        // the same name, best with the same folders above
        let named = self.names.get(name).unwrap_or(&none);
        let common = |i: &usize| {
            let path = same(&self.files[*i].path.to_string_lossy());
            let path: Vec<&str> = path.rsplit('/').collect();
            path.iter().zip(&parts).take_while(|(a, b)| a == b).count()
        };
        if let Some(most) = named.iter().map(common).max() {
            let best: Vec<usize> = named
                .iter()
                .copied()
                .filter(|i| common(i) == most)
                .collect();
            // "01.mp3" alone says nothing
            let telling = most > 1 || key(stem).chars().any(char::is_alphabetic);
            let one = best.len() == 1 && telling;
            return (self.paths_of(entry, &best), one);
        }
        // another ending, or other punctuation
        let digits = |t: &str| t.chars().all(|c| !c.is_alphabetic());
        let stems = self.stems.get(&key(stem)).filter(|_| !digits(stem));
        if let Some(found) = stems {
            let fits = found.len() == 1 && self.length_fits(entry, found[0]);
            return (self.paths_of(entry, found), fits);
        }
        // the title that is written next to it, or the name of the file
        for text in [entry.title.as_deref().unwrap_or_default(), stem] {
            let wanted = key(&same(text));
            let found = self.titles.get(&wanted).filter(|_| !wanted.is_empty());
            if let Some(found) = found {
                let fits = found.len() == 1 && self.length_fits(entry, found[0]);
                return (self.paths_of(entry, found), fits);
            }
        }
        (Vec::new(), false)
    }

    fn length(&self, i: usize) -> i64 {
        let track = self.files[i].track.as_ref();
        track.map_or(0, |t| t.duration_ms / 1000)
    }

    fn length_fits(&self, entry: &Entry, i: usize) -> bool {
        let known = entry.seconds.filter(|_| self.length(i) > 0);
        known.is_none_or(|s| (s - self.length(i)).abs() <= TOLERANCE)
    }

    /// The most similar length first.
    fn paths_of(&self, entry: &Entry, found: &[usize]) -> Vec<&'a PathBuf> {
        let mut found = found.to_vec();
        if let Some(s) = entry.seconds {
            found.sort_by_key(|i| (s - self.length(*i)).abs());
        }
        let found = found.into_iter().take(MOST);
        found.map(|i| &self.files[i].path).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;

    #[test]
    fn finding() {
        let file = |path: &str, artist: &str, title: &str, seconds: i64| File {
            size: 0,
            added: 0,
            uid: 0,
            sheet: None,
            path: path.into(),
            track: Ok(Track {
                artist: Some(artist.into()),
                title: Some(title.into()),
                duration_ms: seconds * 1000,
                ..Track::default()
            }),
        };
        let files = [
            file("Techno/Äther/01 - Eins.mp3", "Wer", "Eins", 100),
            file("House/X/02 - Zwei.flac", "Wer", "Zwei", 200),
            file("House/Y/03.mp3", "Ich", "Drei", 300),
            file("A/Same.mp3", "A", "Same", 100),
            file("B/Same.mp3", "B", "Same", 120),
        ];
        let index = Index::new(&files);
        let go = |location: &str, title: Option<&str>, seconds: Option<i64>| {
            let e = Entry {
                location: location.into(),
                title: title.map(str::to_owned),
                seconds,
                ..Entry::default()
            };
            let (found, sure) = index.find(&e);
            let names: Vec<_> = found.iter().map(|p| p.to_str().unwrap()).collect();
            (names.join("|"), sure)
        };
        let one = |p: &str| (p.to_owned(), true);
        assert_eq!(
            go("/Volumes/M/01 - EINS.mp3", None, None),
            one("Techno/Äther/01 - Eins.mp3")
        );
        assert_eq!(
            go("D:\\x\\02 - Zwei.mp3", None, Some(201)),
            one("House/X/02 - Zwei.flac")
        );
        assert!(!go("02 - Zwei.mp3", None, Some(400)).1);
        assert_eq!(
            go("weg.mp3", Some("Ich - Drei"), Some(300)),
            one("House/Y/03.mp3")
        );
        assert_eq!(
            go("Wer - Eins.mp3", None, None),
            one("Techno/Äther/01 - Eins.mp3")
        );
        assert_eq!(go("x/B/Same.mp3", None, None), one("B/Same.mp3"));
        assert_eq!(
            go("x/Same.mp3", None, Some(119)),
            ("B/Same.mp3|A/Same.mp3".to_owned(), false)
        );
        assert!(!go("Z/03.mp3", None, None).1);
        assert_eq!(go("nichts.mp3", None, None), (String::new(), false));
    }

    #[test]
    fn letters_of_macs() {
        let files = [File {
            size: 0,
            added: 0,
            uid: 0,
            sheet: None,
            path: "Größe.mp3".into(),
            track: Err(String::new()),
        }];
        let e = Entry {
            location: "x/Gro\u{308}ße.mp3".into(),
            ..Entry::default()
        };
        assert!(Index::new(&files).find(&e).1);
    }
}
