//! Playlists that fill themselves by rules and are written after every scan.

use super::{Entry, Format, Playlist};
use crate::db::{Column, File};
use crate::Track;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Automatic {
    pub name: String,
    /// One rule is enough; otherwise all have to fit.
    pub any: bool,
    pub sort: Column,
    pub descending: bool,
    /// 0: all.
    pub limit: usize,
    pub rules: Vec<Rule>,
}

impl Default for Automatic {
    fn default() -> Self {
        Self {
            name: String::new(),
            any: false,
            sort: Column::Artist,
            descending: false,
            limit: 0,
            rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub field: What,
    pub is: How,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
}

impl What {
    pub const ALL: [(Self, &'static str); 9] = [
        (Self::Genre, "Genre"),
        (Self::Artist, "Artist"),
        (Self::AlbumArtist, "Album artist"),
        (Self::Album, "Album"),
        (Self::Title, "Title"),
        (Self::Year, "Year"),
        (Self::Minutes, "Length in minutes"),
        (Self::Folder, "Folder"),
        (Self::FileType, "File type"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
        (Self::Equal, "is"),
        (Self::NotEqual, "is not"),
        (Self::Contains, "contains"),
        (Self::ContainsNot, "does not contain"),
        (Self::AtLeast, "is at least"),
        (Self::AtMost, "is at most"),
        (Self::Missing, "is missing"),
    ];
}

fn number(text: &str) -> Option<f64> {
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
        let numbers = matches!(self.field, What::Year | What::Minutes);
        match self.is {
            How::Missing => Ok(()),
            _ if self.value.trim().is_empty() => Err("a rule needs a value".to_owned()),
            How::AtLeast | How::AtMost if !numbers => {
                Err("“at least” and “at most” are for the year and the length".to_owned())
            }
            _ if numbers && number(&self.value).is_none() => {
                Err(format!("{:?} is no number", self.value))
            }
            _ => Ok(()),
        }
    }

    fn fits(&self, f: &File, t: &Track) -> bool {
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
        let wanted = self.value.trim().to_lowercase();
        let wanted = match self.field {
            What::Folder => wanted.trim_matches('/').to_owned(),
            What::FileType => wanted.trim_start_matches('.').to_owned(),
            _ => wanted,
        };
        let equal = |v: &String| match self.field {
            // with everything below
            What::Folder => *v == wanted || v.starts_with(&format!("{wanted}/")),
            What::Minutes => number(v).map(f64::floor) == number(&wanted).map(f64::floor),
            _ => *v == wanted,
        };
        let compare = |order: Ordering| {
            let limit = number(&wanted);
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
            How::Contains => values.iter().any(|v| v.contains(&wanted)),
            How::ContainsNot => !values.iter().any(|v| v.contains(&wanted)),
            How::AtLeast => compare(Ordering::Greater),
            How::AtMost => compare(Ordering::Less),
            How::Missing => values.is_empty(),
        }
    }
}

impl Automatic {
    pub fn check(&self) -> Result<(), String> {
        let name = super::file_name(&self.name);
        name.ok_or("an automatic playlist needs a name")?;
        if self.rules.is_empty() {
            return Err(format!("the playlist {:?} needs a rule", self.name));
        }
        let mut rules = self.rules.iter();
        rules
            .try_for_each(Rule::check)
            .map_err(|e| format!("playlist {:?}: {e}", self.name))
    }

    /// The files that belong in it, in their order.
    pub fn files<'a>(&self, files: &'a [File]) -> Vec<&'a File> {
        let fits = |f: &&File| {
            let Ok(t) = &f.track else { return false };
            match self.any {
                true => self.rules.iter().any(|r| r.fits(f, t)),
                false => self.rules.iter().all(|r| r.fits(f, t)),
            }
        };
        let mut found: Vec<&File> = files.iter().filter(fits).collect();
        found.sort_by_cached_key(|f| order(f, self.sort));
        if self.descending {
            found.reverse();
        }
        if self.limit > 0 {
            found.truncate(self.limit);
        }
        found
    }

    pub fn build(&self, files: &[File], folder: &Path, format: Format) -> (Vec<u8>, usize) {
        let entries = self.files(files).into_iter();
        let list = Playlist {
            entries: entries.filter_map(|f| Entry::of(folder, f)).collect(),
            automatic: Some(self.name.clone()),
            ..Playlist::default()
        };
        (list.build(format), list.entries.len())
    }
}

/// Files without a value come last.
fn order(f: &File, by: Column) -> (bool, String, i64, i64, String) {
    let path = f.path.to_string_lossy().to_lowercase();
    let Ok(t) = &f.track else {
        return (true, String::new(), 0, 0, path);
    };
    let number = |v: &Option<String>| {
        v.as_deref()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    };
    let (disc, track) = (number(&t.disc_number), number(&t.track_number));
    let text = |v: &Option<String>| v.as_deref().unwrap_or_default().to_lowercase();
    let main = match by {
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
    };
    let empty = main.trim_matches('\0').is_empty();
    (empty, main, disc, track, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<File> {
        let all = [
            ("Techno/a.mp3", "Techno\0Acid", "Zeta", "2021-05", 400),
            ("Techno/Sub/b.flac", "techno", "alpha", "2019", 200),
            ("House/c.mp3", "House", "Beta", "", 60),
            ("Technology/d.mp3", "", "Gamma", "2020", 61),
        ];
        let some = |t: &str| Some(t.to_owned()).filter(|t| !t.is_empty());
        let file = |(path, genre, artist, date, s): &(&str, &str, &str, &str, i64)| File {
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
        let names = a.files(&files).into_iter();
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
            let (data, n) = a.build(&files(), Path::new("Playlists"), f);
            assert_eq!(n, 1);
            let list = Playlist::parse(&data, f);
            assert_eq!(list.automatic.as_deref(), Some("Größe"));
            assert_eq!(list.entries[0].location, "../House/c.mp3");
            assert_eq!(list.build(f), data);
        }
    }
}
