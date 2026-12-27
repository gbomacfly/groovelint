//! One search for artists, albums, tracks and genres at once.

use crate::album::key;
use crate::db::{path, Db, File, Result};
use crate::genre;
use crate::overview::Item;
use std::cmp::Reverse;
use std::collections::HashMap;

/// The best of one kind, and how many there are.
#[derive(Debug)]
pub struct Found<T> {
    pub best: Vec<T>,
    pub total: usize,
}

#[derive(Debug)]
pub struct Hits {
    pub artists: Found<Item>,
    pub albums: Found<Item>,
    pub genres: Found<Item>,
    pub tracks: Found<(i64, File)>,
}

/// As people type it: "bjork" finds "Björk", and "strasse" finds "Straße".
pub fn simple(text: &str) -> String {
    match text.is_ascii() {
        true => text.to_lowercase(),
        false => deunicode::deunicode(text).to_lowercase(),
    }
}

/// Without signs within words: "ac/dc" is "acdc", and "m.u.s.e" is "muse".
fn tight(text: &str) -> String {
    let good = |c: &char| c.is_alphanumeric() || c.is_whitespace();
    text.chars().filter(good).collect()
}

/// Whether the word is in the text, as it is or without signs. Both are `simple` already.
fn has(text: &str, word: &str) -> bool {
    if text.contains(word) {
        return true;
    }
    let bare = tight(word);
    // of "?!" nothing would be left, and that is everywhere
    !bare.is_empty() && tight(text).contains(&bare)
}

/// What somebody is looking for.
pub struct Wanted {
    whole: String,
    words: Vec<String>,
}

impl Wanted {
    /// `None` if there is nothing to look for.
    pub fn new(text: &str) -> Option<Self> {
        let text = simple(text);
        let words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
        (!words.is_empty()).then(|| Self {
            whole: words.join(" "),
            words,
        })
    }

    /// Whether all words are in there; they have to be `simple` already.
    pub fn all_in(&self, text: &str) -> bool {
        self.words.iter().all(|w| has(text, w))
    }

    /// All words are in the name or in what is `beside` it, and at least one in the name.
    /// The smaller, the better.
    pub fn rank(&self, name: &str, beside: &str) -> Option<u8> {
        let name = simple(name);
        if !self.words.iter().any(|w| has(&name, w)) {
            return None;
        }
        if !self.all_in(&name) && !self.all_in(&format!("{name}\n{}", simple(beside))) {
            return None;
        }
        // the beginning of a word, not somewhere in it
        let bare = tight(&name);
        let begins = |w: &str| {
            let at = |text: &str, w: &str| {
                let mut places = text.match_indices(w);
                places.any(|(i, _)| !text[..i].ends_with(char::is_alphanumeric))
            };
            at(&name, w) || at(&bare, &tight(w))
        };
        let whole = tight(&self.whole);
        let same = !whole.trim().is_empty();
        Some(match () {
            () if name == self.whole || same && bare == whole => 0,
            () if name.starts_with(&self.whole) || same && bare.starts_with(&whole) => 1,
            () if self.words.iter().any(|w| begins(w)) => 2,
            () => 3,
        })
    }
}

/// The best first, then those with the most files, then by name.
fn best(all: impl Iterator<Item = (u8, Item)>, limit: usize) -> Found<Item> {
    let mut all: Vec<(u8, Item)> = all.collect();
    all.sort_by_cached_key(|(rank, i)| (*rank, Reverse(i.files), simple(&i.name)));
    Found {
        total: all.len(),
        best: all.into_iter().take(limit).map(|(_, i)| i).collect(),
    }
}

impl Db {
    pub fn search(&self, wanted: &Wanted, limit: usize) -> Result<Hits> {
        let mut q = self.conn.prepare(
            "SELECT library_id, path, title, artist, album, album_artist, genre FROM file",
        )?;
        let mut rows = q.query([])?;
        let mut artists: HashMap<String, (u8, Item)> = HashMap::new();
        let mut albums: HashMap<(String, String), (u8, Item)> = HashMap::new();
        let mut genres: HashMap<String, (u8, Item)> = HashMap::new();
        // most names come again and again
        let mut ranks: HashMap<(String, String), Option<u8>> = HashMap::new();
        let mut tracks = Vec::new();
        while let Some(r) = rows.next()? {
            let library: i64 = r.get(0)?;
            let path = path(r, 1)?;
            let text = |i: usize| -> rusqlite::Result<String> {
                Ok(r.get::<_, Option<String>>(i)?.unwrap_or_default())
            };
            let (title, artist, album) = (text(2)?, text(3)?, text(4)?);
            let (album_artist, genre) = (text(5)?, text(6)?);
            let mut rank = |name: &str, beside: &str| {
                *ranks
                    .entry((name.to_owned(), beside.to_owned()))
                    .or_insert_with(|| wanted.rank(name, beside))
            };
            let item = |name: &str, artist: &str| Item {
                name: name.to_owned(),
                artist: artist.to_owned(),
                files: 0,
                library,
                path: path.clone(),
            };
            let same = key(&artist) == key(&album_artist);
            for name in [Some(&album_artist), (!same).then_some(&artist)] {
                let Some(name) = name.filter(|n| !n.trim().is_empty()) else {
                    continue;
                };
                if let Some(rank) = rank(name, "") {
                    let known = artists.entry(name.to_lowercase());
                    known.or_insert_with(|| (rank, item(name, ""))).1.files += 1;
                }
            }
            let by = if album_artist.is_empty() {
                &artist
            } else {
                &album_artist
            };
            if let Some(rank) = rank(&album, by).filter(|_| !album.is_empty()) {
                // without an album artist, tracks of several people can be on it
                let id = (album.to_lowercase(), album_artist.to_lowercase());
                let known = albums.entry(id).or_insert_with(|| (rank, item(&album, by)));
                known.1.files += 1;
                if known.1.artist != *by {
                    known.1.artist.clear();
                }
            }
            for name in genre::split(Some(&genre)) {
                if let Some(rank) = rank(name, "") {
                    let known = genres.entry(name.to_owned());
                    known.or_insert_with(|| (rank, item(name, ""))).1.files += 1;
                }
            }
            let file = path.file_stem().unwrap_or_default().to_string_lossy();
            let name = if title.is_empty() { &*file } else { &title };
            let beside = format!("{artist}\n{album}\n{file}");
            // each track is there only once, so nothing has to be remembered
            if let Some(rank) = wanted.rank(name, &beside) {
                tracks.push((rank, simple(name), library, path));
            }
        }
        tracks.sort();
        let total = tracks.len();
        let mut best_tracks = Vec::new();
        for (_, _, library, path) in tracks.into_iter().take(limit) {
            best_tracks.extend(self.file(library, &path)?.map(|f| (library, f)));
        }
        Ok(Hits {
            artists: best(artists.into_values(), limit),
            albums: best(albums.into_values(), limit),
            genres: best(genres.into_values(), limit),
            tracks: Found {
                best: best_tracks,
                total,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{self, Field};
    use crate::scan::scan;

    const MP3: &[u8] = include_bytes!("../../testlib/fixtures/silence.mp3");

    #[test]
    fn ranks() {
        let rank = |q: &str, name: &str, beside: &str| Wanted::new(q).unwrap().rank(name, beside);
        assert!(Wanted::new("  ").is_none());
        assert_eq!(rank("bjork", "Björk", ""), Some(0));
        assert_eq!(rank("STRASSE", "Straßen", ""), Some(1));
        assert_eq!(rank("lines", "Fade Out Lines", ""), Some(2));
        assert_eq!(rank("ines", "Fade Out Lines", ""), Some(3));
        assert_eq!(
            rank("avener lines", "Fade Out Lines", "The Avener"),
            Some(2)
        );
        // signs within a name do not have to be typed
        for q in ["ACDC", "AC/DC", "ac-dc"] {
            assert_eq!(rank(q, "AC/DC", ""), Some(0), "{q}");
            assert_eq!(rank(&format!("{q} live"), "Live", "AC/DC"), Some(2), "{q}");
        }
        assert_eq!(rank("ac dc", "AC/DC", ""), Some(2));
        assert_eq!(rank("muse", "M.U.S.E & DJ San", ""), Some(1));
        assert_eq!(rank("?!", "Anything", ""), None);
        // only the artist fits: that is no hit for the album
        assert_eq!(rank("avener", "Fade Out Lines", "The Avener"), None);
        assert_eq!(rank("avener x", "Fade Out Lines", "The Avener"), None);
    }

    #[test]
    fn everything_at_once() {
        let dir = tempfile::tempdir().unwrap();
        for (file, artist, album, title, genre) in [
            ("1.mp3", "Björk", "Debut", "Venus as a Boy", "Pop"),
            (
                "2.mp3",
                "Björk",
                "Debut",
                "Human Behaviour",
                "Electronic\0Pop",
            ),
            ("3.mp3", "Pop Will Eat Itself", "Cure", "Bjork Song", "Rock"),
            ("4 Björk live.mp3", "", "", "", ""),
        ] {
            let path = dir.path().join(file);
            std::fs::write(&path, MP3).unwrap();
            let all = [
                (Field::Artist, artist),
                (Field::Album, album),
                (Field::Title, title),
                (Field::Genre, genre),
            ];
            let all = all.into_iter().filter(|(_, v)| !v.is_empty());
            let all = all.map(|(f, v)| (f, v.split('\0').map(str::to_owned).collect()));
            edit::write(&path, 1, &all.collect()).unwrap();
        }
        let mut db = Db::in_memory().unwrap();
        let library = db.add_library(dir.path()).unwrap();
        scan(&mut db, &library, false, |_, _| ()).unwrap();
        let hits = |q: &str| db.search(&Wanted::new(q).unwrap(), 10).unwrap();
        let names = |f: &Found<Item>| {
            let all = f.best.iter().map(|i| format!("{} {}", i.name, i.files));
            all.collect::<Vec<_>>()
        };

        let h = hits("bjork");
        assert_eq!(names(&h.artists), ["Björk 2"]);
        assert_eq!(h.albums.total, 0);
        assert_eq!(h.tracks.total, 2, "a title, and a name without tags");
        let h = hits("pop");
        assert_eq!(names(&h.genres), ["Pop 2"]);
        assert_eq!(names(&h.artists), ["Pop Will Eat Itself 1"]);
        let h = hits("debut bjork");
        assert_eq!(names(&h.albums), ["Debut 2"]);
        assert_eq!(h.albums.best[0].artist, "Björk");
        assert_eq!(hits("behaviour bjork").tracks.best.len(), 1);
        let none = hits("%_'\"");
        assert_eq!(none.tracks.total + none.artists.total, 0);
        let few = db.search(&Wanted::new("bjork").unwrap(), 1).unwrap();
        assert_eq!((few.tracks.best.len(), few.tracks.total), (1, 2));
    }
}
