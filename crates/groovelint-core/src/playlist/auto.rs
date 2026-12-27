//! Playlists that fill themselves by rules and are written after every scan.

use super::{Entry, Format, Playlist};
use crate::db::{Column, File};
use crate::listen::{Key, Notation};
use crate::Track;
use crate::{n, t};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Automatic {
    pub name: String,
    /// One rule is enough; otherwise all have to fit.
    pub any: bool,
    pub sort: Column,
    pub descending: bool,
    /// In a new order every day.
    pub random: bool,
    /// 0: all.
    pub limit: usize,
    /// Length of the whole playlist in minutes; 0: any.
    pub minutes: u32,
    /// Size of all files in MB; 0: any.
    pub megabytes: u32,
    /// Tracks by the same artist; 0: any number.
    pub per_artist: usize,
    /// Also as a file in the music folder.
    pub file: bool,
    pub rules: Vec<Rule>,
}

impl Default for Automatic {
    fn default() -> Self {
        Self {
            name: String::new(),
            any: false,
            sort: Column::Artist,
            descending: false,
            random: false,
            limit: 0,
            minutes: 0,
            megabytes: 0,
            per_artist: 0,
            file: true,
            rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub field: What,
    pub is: How,
    /// Several ones are separated by `;`, and one of them is enough.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Genre,
    Artist,
    AlbumArtist,
    Album,
    Title,
    Year,
    Minutes,
    Folder,
    FileType,
    Added,
    Bpm,
    Key,
}

impl What {
    pub const ALL: [(Self, &'static str); 12] = [
        (Self::Genre, n!("Genre")),
        (Self::Artist, n!("Artist")),
        (Self::AlbumArtist, n!("Album artist")),
        (Self::Album, n!("Album")),
        (Self::Title, n!("Title")),
        (Self::Year, n!("Year")),
        (Self::Minutes, n!("Length in minutes")),
        (Self::Folder, n!("Folder")),
        (Self::FileType, n!("File type")),
        (Self::Added, n!("Days in the library")),
        (Self::Bpm, n!("BPM")),
        (Self::Key, n!("Musical key")),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Equal,
    NotEqual,
    Contains,
    ContainsNot,
    AtLeast,
    AtMost,
    Missing,
}

impl How {
    pub const ALL: [(Self, &'static str); 7] = [
        (Self::Equal, n!("is")),
        (Self::NotEqual, n!("is not")),
        (Self::Contains, n!("contains")),
        (Self::ContainsNot, n!("does not contain")),
        (Self::AtLeast, n!("is at least")),
        (Self::AtMost, n!("is at most")),
        (Self::Missing, n!("is missing")),
    ];
}

/// Several values in one line.
fn parts(value: &str) -> impl Iterator<Item = &str> {
    value.split(';').map(str::trim).filter(|v| !v.is_empty())
}

pub(super) fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse().ok()
}

fn year(t: &Track) -> Option<String> {
    let year = t.date.as_deref()?.get(..4)?;
    year.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| year.to_owned())
}

impl Rule {
    pub fn check(&self) -> Result<(), String> {
        let numbers = matches!(
            self.field,
            What::Year | What::Minutes | What::Added | What::Bpm
        );
        let range = matches!(self.is, How::AtLeast | How::AtMost);
        match self.is {
            How::Missing => Ok(()),
            _ if parts(&self.value).next().is_none() => Err(t!("a rule needs a value").to_owned()),
            _ if range && !numbers => Err(t!(
                "“at least” and “at most” are for the year, the length, the days and BPM"
            )
            .to_owned()),
            _ if range && parts(&self.value).count() > 1 => {
                Err(t!("“at least” and “at most” need a single value").to_owned())
            }
            _ if numbers && parts(&self.value).any(|v| number(v).is_none()) => {
                Err(t!("{} is no number", format!("{:?}", self.value)))
            }
            _ if self.field == What::Key
                && matches!(self.is, How::Equal | How::NotEqual)
                && parts(&self.value).any(|v| Key::parse(v).is_none()) =>
            {
                Err(t!(
                    "{} is no key; write it like Am, 8A or 1m",
                    format!("{:?}", self.value)
                ))
            }
            _ => Ok(()),
        }
    }

    fn fits(&self, f: &File, t: &Track, now: i64) -> bool {
        let one = |v: &Option<String>| v.clone().into_iter().collect::<Vec<_>>();
        let values: Vec<String> = match self.field {
            What::Genre => {
                let all = t.genre.as_deref().unwrap_or_default().split('\0');
                all.map(str::to_owned).collect()
            }
            What::Artist => one(&t.artist),
            What::AlbumArtist => one(&t.album_artist),
            What::Album => one(&t.album),
            What::Title => one(&t.title),
            What::Year => one(&year(t)),
            What::Minutes => vec![format!("{:.3}", t.duration_ms as f64 / 60_000.0)],
            What::Added => vec![format!("{:.3}", (now - f.added).max(0) as f64 / 86_400.0)],
            What::Bpm => one(&t.bpm.as_ref().map(|b| b.replace(',', "."))),
            What::Key => one(&t.initial_key),
            What::Folder => {
                let folder = f.path.parent().unwrap_or(Path::new(""));
                vec![folder.to_string_lossy().into_owned()]
            }
            What::FileType => {
                let ending = f.path.extension().unwrap_or_default();
                vec![ending.to_string_lossy().into_owned()]
            }
        };
        let values: Vec<String> = values
            .iter()
            .map(|v| v.trim().to_lowercase())
            .filter(|v| !v.is_empty())
            .collect();
        let wanted: Vec<String> = parts(&self.value)
            .map(str::to_lowercase)
            .map(|w| match self.field {
                What::Folder => w.trim_matches('/').to_owned(),
                What::FileType => w.trim_start_matches('.').to_owned(),
                _ => w,
            })
            .collect();
        let equal = |v: &String| {
            wanted.iter().any(|w| match self.field {
                // with everything below
                What::Folder => v == w || v.strip_prefix(w).is_some_and(|r| r.starts_with('/')),
                What::Minutes | What::Added => {
                    number(v).map(f64::floor) == number(w).map(f64::floor)
                }
                What::Bpm => match (number(v), number(w)) {
                    // 128 are also 127.97
                    (Some(a), Some(b)) => (a - b).abs() < 0.5,
                    _ => false,
                },
                // Am, 8A and 1m are the same
                What::Key => Key::parse(v).is_some_and(|k| Some(k) == Key::parse(w)),
                _ => v == w,
            })
        };
        let contains = |v: &String| wanted.iter().any(|w| v.contains(w));
        let compare = |order: Ordering| {
            let limit = wanted.first().and_then(|w| number(w));
            let limit = limit.unwrap_or(f64::NAN);
            let both = |v: &String| number(v).and_then(|v| v.partial_cmp(&limit));
            values
                .iter()
                .filter_map(both)
                .any(|o| o == order || o == Ordering::Equal)
        };
        match self.is {
            How::Equal => values.iter().any(equal),
            How::NotEqual => !values.iter().any(equal),
            How::Contains => values.iter().any(contains),
            How::ContainsNot => !values.iter().any(contains),
            How::AtLeast => compare(Ordering::Greater),
            How::AtMost => compare(Ordering::Less),
            How::Missing => values.is_empty(),
        }
    }
}

impl Automatic {
    pub fn check(&self) -> Result<(), String> {
        let name = super::file_name(&self.name);
        name.ok_or(t!("a smart playlist needs a name"))?;
        self.check_rules()
            .map_err(|e| t!("playlist {}: {}", format!("{:?}", self.name), e))
    }

    /// Without the name.
    pub fn check_rules(&self) -> Result<(), String> {
        if self.rules.is_empty() {
            return Err(t!("a smart playlist needs a rule").to_owned());
        }
        self.rules.iter().try_for_each(Rule::check)
    }

    /// What belongs in it, in its order. `file` gives the file of an item, `now` is in
    /// seconds since 1970.
    pub fn choose<T>(&self, mut all: Vec<T>, file: impl Fn(&T) -> &File, now: i64) -> Vec<T> {
        all.retain(|item| {
            let f = file(item);
            let Ok(t) = &f.track else { return false };
            match self.any {
                true => self.rules.iter().any(|r| r.fits(f, t, now)),
                false => self.rules.iter().all(|r| r.fits(f, t, now)),
            }
        });
        if self.random {
            // the same for the whole day: the file must not change with every scan
            let day = now.div_euclid(86_400);
            all.sort_by_cached_key(|item| {
                let mut hasher = DefaultHasher::new();
                (day, &self.rules, &file(item).path).hash(&mut hasher);
                hasher.finish()
            });
        } else {
            all.sort_by_cached_key(|item| order(file(item), self.sort));
            if self.descending {
                all.reverse();
            }
        }
        let (length, size) = (
            i64::from(self.minutes) * 60_000,
            i64::from(self.megabytes) * 1_000_000,
        );
        let (mut n, mut ms, mut bytes) = (0, 0, 0);
        let mut artists: HashMap<String, usize> = HashMap::new();
        // a track that is too long or too big makes room for the next one
        all.retain(|item| {
            let f = file(item);
            let Ok(t) = &f.track else { return false };
            let full = (self.limit > 0 && n >= self.limit)
                || (length > 0 && ms + t.duration_ms > length)
                || (size > 0 && bytes + f.size > size);
            if full {
                return false;
            }
            if let (1.., Some(a)) = (self.per_artist, &t.artist) {
                let count = artists.entry(a.trim().to_lowercase()).or_default();
                if *count >= self.per_artist {
                    return false;
                }
                *count += 1;
            }
            (n, ms, bytes) = (n + 1, ms + t.duration_ms, bytes + f.size);
            true
        });
        all
    }

    pub fn build(
        &self,
        files: &[File],
        folder: &Path,
        format: Format,
        now: i64,
    ) -> (Vec<u8>, usize) {
        let entries = self.choose(files.iter().collect(), |f| f, now).into_iter();
        let list = Playlist {
            entries: entries.filter_map(|f| Entry::of(folder, f)).collect(),
            automatic: Some(self.name.clone()),
            ..Playlist::default()
        };
        (list.build(format), list.entries.len())
    }
}

/// Files without a value come last.
pub fn order(f: &File, by: Column) -> (bool, String, i64, i64, String) {
    let path = f.path.to_string_lossy().to_lowercase();
    let Ok(t) = &f.track else {
        return (true, String::new(), 0, 0, path);
    };
    let (disc, track) = crate::album::order_of(f);
    let (disc, track) = (i64::from(disc), i64::from(track));
    let text = |v: &Option<String>| v.as_deref().unwrap_or_default().to_lowercase();
    let main = match by {
        Column::Order => {
            let folder = crate::album::album_folder(&f.path);
            folder.to_string_lossy().to_lowercase() + "/"
        }
        Column::File => path.clone(),
        Column::Title => text(&t.title),
        Column::Artist => text(&t.artist) + "\0" + &text(&t.album),
        Column::Album => text(&t.album),
        Column::AlbumArtist => {
            text(&t.album_artist.clone().or(t.artist.clone())) + "\0" + &text(&t.album)
        }
        Column::Genre => text(&t.genre),
        Column::Date => text(&t.date),
        Column::Track => format!("{track:06}"),
        Column::Disc => format!("{disc:06}"),
        Column::Length => format!("{:012}", t.duration_ms),
        Column::Cover => format!("{:09}", t.embedded_pixels),
        Column::Added => format!("{:012}", f.added),
        Column::Bpm => {
            let bpm = t.bpm.as_deref().and_then(super::auto::number);
            bpm.map_or_else(String::new, |b| format!("{b:012.3}"))
        }
        Column::Key => match t.initial_key.as_deref().and_then(Key::parse) {
            // around the wheel, so that neighbours fit together
            Some(k) => format!("{:0>3}", k.write(Notation::Camelot)),
            None => text(&t.initial_key),
        },
    };
    let empty = main.trim_matches('\0').is_empty();
    (empty, main, disc, track, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn files() -> Vec<File> {
        let all = [
            ("Techno/a.mp3", "Techno\0Acid", "Zeta", "2021-05", 400),
            ("Techno/Sub/b.flac", "techno", "alpha", "2019", 200),
            ("House/c.mp3", "House", "Beta", "", 60),
            ("Technology/d.mp3", "", "Gamma", "2020", 61),
        ];
        let some = |t: &str| Some(t.to_owned()).filter(|t| !t.is_empty());
        let file = |(path, genre, artist, date, s): &(&str, &str, &str, &str, i64)| File {
            size: s * 20_000,
            added: NOW - s * 86_400,
            uid: 0,
            sheet: None,
            path: path.into(),
            track: Ok(Track {
                genre: some(genre),
                artist: some(artist),
                date: some(date),
                title: some(path),
                duration_ms: s * 1000,
                ..Track::default()
            }),
        };
        all.iter().map(file).collect()
    }

    fn go(rules: &[(What, How, &str)], change: impl Fn(&mut Automatic)) -> String {
        let rule = |(field, is, value): &(What, How, &str)| Rule {
            field: *field,
            is: *is,
            value: (*value).to_owned(),
        };
        let mut a = Automatic {
            name: "x".into(),
            rules: rules.iter().map(rule).collect(),
            ..Automatic::default()
        };
        change(&mut a);
        a.check().unwrap();
        let files = files();
        let names = a.choose(files.iter().collect(), |f| f, NOW).into_iter();
        let names = names.map(|f| f.path.file_stem().unwrap().to_string_lossy().into_owned());
        names.collect()
    }

    #[test]
    fn rules() {
        use {How::*, What::*};
        let same = |_: &mut Automatic| {};
        assert_eq!(go(&[(Genre, Equal, "TECHNO")], same), "ba");
        assert_eq!(go(&[(Genre, NotEqual, "techno")], same), "cd");
        assert_eq!(go(&[(Genre, Missing, "")], same), "d");
        assert_eq!(go(&[(Folder, Equal, "/Techno/")], same), "ba");
        assert_eq!(go(&[(Folder, Contains, "techno")], same), "bda");
        assert_eq!(go(&[(FileType, Equal, ".FLAC")], same), "b");
        assert_eq!(go(&[(Year, AtLeast, "2020")], same), "da");
        assert_eq!(go(&[(Year, AtMost, "2020")], same), "bd");
        assert_eq!(go(&[(Minutes, AtMost, "1")], same), "c");
        assert_eq!(go(&[(Minutes, Equal, "1")], same), "cd");
        let two = [(Genre, Equal, "techno"), (Year, AtLeast, "2020")];
        assert_eq!(go(&two, same), "a");
        assert_eq!(go(&two, |a| a.any = true), "bda");
        assert_eq!(go(&two, |a| (a.any, a.limit) = (true, 2)), "bd");
        let last = |a: &mut Automatic| (a.any, a.sort, a.descending) = (true, Column::Length, true);
        assert_eq!(go(&two, last), "abd");
        // several values
        assert_eq!(go(&[(Genre, Equal, "house; ACID ;")], same), "ca");
        assert_eq!(go(&[(Genre, NotEqual, "house;acid")], same), "bd");
        assert_eq!(go(&[(Title, Contains, "a.mp3;b.fl")], same), "ba");
        // new ones
        assert_eq!(go(&[(Added, AtMost, "61")], same), "cd");
        assert_eq!(go(&[(Added, AtLeast, "200")], same), "ba");
        let new = |a: &mut Automatic| (a.sort, a.descending) = (Column::Added, true);
        assert_eq!(go(&[(Added, AtMost, "300")], new), "cdb");
    }

    #[test]
    fn limits() {
        use {How::*, What::*};
        let all = [(Folder, NotEqual, "x")];
        assert_eq!(go(&all, |_| ()), "bcda");
        // 200 + 60 + 61 seconds; the long one does not fit any more
        assert_eq!(go(&all, |a| a.minutes = 6), "bcd");
        // "c" is too much, but nothing smaller follows
        assert_eq!(go(&all, |a| a.megabytes = 4), "b");
        assert_eq!(
            go(&all, |a| (a.megabytes, a.sort) = (4, Column::Length)),
            "cd"
        );
        assert_eq!(go(&all, |a| a.per_artist = 1), "bcda");

        let mut files = files();
        for f in &mut files {
            f.track.as_mut().unwrap().artist = Some("One".into());
        }
        let rule = Rule {
            field: Folder,
            is: NotEqual,
            value: "x".into(),
        };
        let mut a = Automatic {
            name: "x".into(),
            rules: vec![rule],
            random: true,
            ..Automatic::default()
        };
        let go = |a: &Automatic, now| a.choose(files.iter().collect::<Vec<_>>(), |f| f, now);
        assert_eq!(go(&a, NOW), go(&a, NOW + 60));
        assert_eq!(go(&a, NOW).len(), 4);
        assert!((1..20).any(|day| go(&a, NOW + day * 86_400) != go(&a, NOW)));
        a.per_artist = 2;
        assert_eq!(go(&a, NOW).len(), 2);
    }

    #[test]
    fn mistakes() {
        let rule = |field, is, value: &str| Rule {
            field,
            is,
            value: value.to_owned(),
        };
        assert!(rule(What::Genre, How::AtLeast, "1").check().is_err());
        assert!(rule(What::Year, How::AtLeast, "x").check().is_err());
        assert!(rule(What::Year, How::AtLeast, "1;2").check().is_err());
        assert!(rule(What::Year, How::Equal, "1; 2").check().is_ok());
        assert!(rule(What::Genre, How::Equal, ";").check().is_err());
        assert!(rule(What::Genre, How::Equal, " ").check().is_err());
        assert!(rule(What::Genre, How::Missing, "").check().is_ok());
        assert!(Automatic::default().check().is_err());
    }

    #[test]
    fn it_can_be_recognised() {
        let a = Automatic {
            name: "Größe".into(),
            rules: vec![Rule {
                field: What::Genre,
                is: How::Equal,
                value: "House".into(),
            }],
            ..Automatic::default()
        };
        for f in [Format::M3u8, Format::M3u] {
            let (data, n) = a.build(&files(), Path::new("Playlists"), f, NOW);
            assert_eq!(n, 1);
            let list = Playlist::parse(&data, f);
            assert_eq!(list.automatic.as_deref(), Some("Größe"));
            assert_eq!(list.entries[0].location, "../House/c.mp3");
            assert_eq!(list.build(f), data);
        }
    }
}
