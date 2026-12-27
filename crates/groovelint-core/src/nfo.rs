//! Files with information for media centres: `album.nfo` and `artist.nfo`, in the format of
//! Kodi, which Jellyfin and Emby read and write as well. Each of them ignores what it does
//! not know, so there is one kind of file for all of them.

use crate::album::{group, key, order_of, Album, Kind};
use crate::db::File;
use crate::genre;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const ALBUM: &str = "album.nfo";
pub const ARTIST: &str = "artist.nfo";

/// By this, groovelint knows its own files again.
const MARK: &str = "<!-- groovelint -->";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Nfo {
    pub albums: bool,
    pub artists: bool,
    /// Also those that somebody else has written.
    pub replace: bool,
    /// After every scan, without asking.
    pub automatic: bool,
}

impl Default for Nfo {
    fn default() -> Self {
        Self {
            albums: true,
            artists: true,
            replace: false,
            automatic: false,
        }
    }
}

/// What the tags do not say, as far as somebody has looked it up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    /// Of the release group or the artist at MusicBrainz.
    pub id: String,
    pub text: String,
    pub label: String,
    /// "Person", "Group" and others.
    pub kind: String,
    pub begin: String,
    pub end: String,
    pub genres: Vec<String>,
}

pub fn is_own(data: &[u8]) -> bool {
    String::from_utf8_lossy(data).contains(MARK)
}

/// Text for XML. Control characters are not allowed there in any form.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.trim().chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' | '\t' => out.push(c),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

struct Xml(String);

impl Xml {
    fn new(root: &str) -> Self {
        Self(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{MARK}\n<{root}>\n"
        ))
    }

    /// Nothing for an empty text.
    fn add(&mut self, name: &str, text: &str) {
        self.at(1, name, text);
    }

    fn at(&mut self, depth: usize, name: &str, text: &str) {
        let text = escaped(text);
        if !text.is_empty() {
            let space = "  ".repeat(depth);
            self.0 += &format!("{space}<{name}>{text}</{name}>\n");
        }
    }

    fn block(&mut self, name: &str, inside: impl FnOnce(&mut Self)) {
        self.0 += &format!("  <{name}>\n");
        inside(self);
        self.0 += &format!("  </{name}>\n");
    }

    fn end(mut self, root: &str) -> String {
        self.0 += &format!("</{root}>\n");
        self.0
    }
}

fn number(text: Option<&str>) -> String {
    let digits = text.unwrap_or_default().trim();
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    digits.trim_start_matches('0').to_owned()
}

/// The genres of these tracks, the most frequent first.
fn genres<'a>(files: impl Iterator<Item = &'a File>) -> Vec<String> {
    let mut found: BTreeMap<String, usize> = BTreeMap::new();
    for f in files {
        let genre = f.track.as_ref().ok().and_then(|t| t.genre.as_deref());
        for g in genre::split(genre).map(str::trim).filter(|g| !g.is_empty()) {
            *found.entry(g.to_owned()).or_default() += 1;
        }
    }
    let mut all: Vec<(String, usize)> = found.into_iter().collect();
    all.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    all.into_iter().map(|(g, _)| g).collect()
}

/// What all tracks agree on.
fn common<'a>(values: impl Iterator<Item = Option<&'a str>>) -> &'a str {
    let all: BTreeSet<&str> = values.map(Option::unwrap_or_default).collect();
    match all.len() {
        1 => all.first().copied().unwrap_or_default(),
        _ => "",
    }
}

/// The earliest date with a year.
fn date(a: &Album<'_>) -> String {
    let dates = a.tracks().filter_map(|(_, t)| t.date.as_deref());
    let valid = dates.filter(|d| crate::stats::year_of(Some(d)).is_some());
    valid.min().unwrap_or_default().to_owned()
}

/// Such as 2007-05-21; not "2007" and not "2007-05".
fn whole(date: &str) -> Option<&str> {
    let day = date.get(..10)?;
    let b = day.as_bytes();
    let digits = [0, 1, 2, 3, 5, 6, 8, 9];
    (digits.iter().all(|i| b[*i].is_ascii_digit()) && b[4] == b'-' && b[7] == b'-').then_some(day)
}

const VARIOUS: &str = "Various Artists";

fn artist_of<'a>(a: &'a Album<'_>) -> &'a str {
    match (&a.artist, a.kind) {
        (Some(artist), _) => artist,
        (None, Kind::Compilation) => VARIOUS,
        (None, _) => "",
    }
}

pub fn album(a: &Album<'_>, known: &Known) -> String {
    let mut x = Xml::new("album");
    let artist = artist_of(a);
    x.add("title", a.title.as_deref().unwrap_or_default());
    x.add("artist", artist);
    x.add("albumartist", artist);
    x.add("artistdesc", artist);
    if !artist.is_empty() {
        x.block("albumArtistCredits", |x| x.at(2, "artist", artist));
    }
    let own = genres(a.files.iter().copied());
    for g in if own.is_empty() { &known.genres } else { &own } {
        x.add("genre", g);
    }
    let date = date(a);
    x.add("year", date.get(..4).unwrap_or_default());
    if let Some(day) = whole(&date) {
        x.add("premiered", day);
        x.add("releasedate", day);
    }
    if a.kind == Kind::Compilation {
        x.add("compilation", "true");
    }
    x.add("label", &known.label);
    x.add("review", &known.text);
    let ms: i64 = a.tracks().map(|(_, t)| t.duration_ms.max(0)).sum();
    if ms > 0 {
        x.add("runtime", &((ms + 30_000) / 60_000).max(1).to_string());
    }
    let release = common(a.tracks().map(|(_, t)| t.mb_release_id.as_deref()));
    x.add("musicbrainzalbumid", release);
    x.add("musicbrainzreleasegroupid", &known.id);
    let mut tracks: Vec<_> = a.tracks().collect();
    tracks.sort_by_cached_key(|(f, _)| (order_of(f), f.path.clone()));
    let discs: BTreeSet<u32> = tracks.iter().map(|(f, _)| order_of(f).0).collect();
    for (f, t) in tracks {
        x.block("track", |x| {
            if discs.len() > 1 {
                x.at(2, "disc", &order_of(f).0.to_string());
            }
            x.at(2, "position", &number(t.track_number.as_deref()));
            let stem = f.path.file_stem().unwrap_or_default().to_string_lossy();
            x.at(2, "title", t.title.as_deref().unwrap_or(&stem));
            let s = t.duration_ms.max(0) / 1000;
            x.at(2, "duration", &format!("{:02}:{:02}", s / 60, s % 60));
        });
    }
    x.end("album")
}

/// `albums`: those of the artist that are there.
pub fn artist(name: &str, albums: &[&Album<'_>], known: &Known) -> String {
    let mut x = Xml::new("artist");
    x.add("name", name);
    x.add("musicBrainzArtistID", &known.id);
    x.add("type", &known.kind);
    let own = genres(albums.iter().flat_map(|a| a.files.iter().copied()));
    for g in if own.is_empty() { &known.genres } else { &own } {
        x.add("genre", g);
    }
    let (begin, end) = match known.kind.as_str() {
        "Person" => ("born", "died"),
        _ => ("formed", "disbanded"),
    };
    x.add(begin, &known.begin);
    x.add(end, &known.end);
    x.add("biography", &known.text);
    let mut all: Vec<(String, &str)> = albums
        .iter()
        .map(|a| {
            let year = date(a).get(..4).unwrap_or_default().to_owned();
            (year, a.title.as_deref().unwrap_or_default())
        })
        .filter(|(_, title)| !title.is_empty())
        .collect();
    all.sort();
    all.dedup();
    for (year, title) in all {
        x.block("album", |x| {
            x.at(2, "title", title);
            x.at(2, "year", &year);
        });
    }
    x.end("artist")
}

/// All files that these albums and artists should have, relative to the music folder.
pub fn wanted(
    files: &[File],
    config: &Nfo,
    about_album: impl Fn(&str, &str) -> Known,
    about_artist: impl Fn(&str) -> Known,
) -> Vec<(PathBuf, String)> {
    let all = group(files);
    let mut folders: BTreeMap<&Path, usize> = BTreeMap::new();
    for a in &all {
        *folders.entry(&a.folder).or_default() += 1;
    }
    // a file is about its whole folder, so there must be nothing else in it
    let albums: Vec<&Album<'_>> = all
        .iter()
        .filter(|a| a.kind != Kind::Loose && a.title.is_some())
        .filter(|a| folders[a.folder.as_path()] == 1 && a.folder != Path::new(""))
        .collect();
    let mut out = Vec::new();
    if config.albums {
        for a in &albums {
            let known = about_album(artist_of(a), a.title.as_deref().unwrap_or_default());
            out.push((a.folder.join(ALBUM), album(a, &known)));
        }
    }
    if config.artists {
        // a folder that bears the name of the artist and holds nothing of anybody else
        let mut above: BTreeMap<&Path, Vec<&Album<'_>>> = BTreeMap::new();
        for a in &all {
            if let Some(p) = a.folder.parent().filter(|p| *p != Path::new("")) {
                above.entry(p).or_default().push(a);
            }
        }
        for (folder, albums) in above {
            let own = folder.file_name().unwrap_or_default().to_string_lossy();
            let one = |a: &&Album<'_>| a.artist.as_deref().map(key) == Some(key(&own));
            if !albums.iter().all(one) {
                continue;
            }
            // as the tags write it: the folder cannot have every character
            let name = albums.iter().find_map(|a| a.artist.as_deref());
            let name = name.unwrap_or(&own);
            let known = about_artist(name);
            out.push((folder.join(ARTIST), artist(name, &albums, &known)));
        }
    }
    out.retain(|(p, _)| p.to_str().is_some());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;

    fn file(path: &str, artist: &str, album: &str, track: &str) -> File {
        let some = |v: &str| (!v.is_empty()).then(|| v.to_owned());
        File {
            path: path.into(),
            track: Ok(Track {
                title: some("A < B & C\u{1}"),
                artist: some(artist),
                album: some(album),
                album_artist: some(artist),
                genre: some("Rock\0Hard Rock"),
                date: some("1992-10-27"),
                track_number: some(track),
                duration_ms: 185_000,
                ..Track::default()
            }),
            size: 1,
            added: 0,
            uid: 0,
            sheet: None,
        }
    }

    #[test]
    fn files_for_albums_and_artists() {
        let files = [
            file("Rock/AC-DC/Live/01.mp3", "AC/DC", "Live", "02/12"),
            file("Rock/AC-DC/Live/02.mp3", "AC/DC", "Live", "1"),
            file("Rock/Mixed/One/01.mp3", "Ann", "One", "1"),
            file("Rock/Mixed/Two/01.mp3", "Bob", "Two", "1"),
            file("Loose/a.mp3", "Ann", "", ""),
        ];
        let known = Known {
            id: "1-2".into(),
            text: "Über sie".into(),
            kind: "Group".into(),
            begin: "1973".into(),
            ..Known::default()
        };
        let all = wanted(
            &files,
            &Nfo::default(),
            |_, _| known.clone(),
            |_| known.clone(),
        );
        let names: Vec<&str> = all.iter().map(|(p, _)| p.to_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "Rock/AC-DC/Live/album.nfo",
                "Rock/Mixed/One/album.nfo",
                "Rock/Mixed/Two/album.nfo",
                "Rock/AC-DC/artist.nfo",
            ]
        );
        let album = &all[0].1;
        assert!(is_own(album.as_bytes()));
        for part in [
            "<title>Live</title>",
            "<artist>AC/DC</artist>",
            "<genre>Hard Rock</genre>",
            "<year>1992</year>",
            "<releasedate>1992-10-27</releasedate>",
            "<review>Über sie</review>",
            "<title>A &lt; B &amp; C</title>",
            "<duration>03:05</duration>",
            "<runtime>6</runtime>",
        ] {
            assert!(album.contains(part), "{part}\n{album}");
        }
        // in the order of the album
        let at = |n: &str| album.find(&format!("<position>{n}<")).unwrap();
        assert!(at("1") < at("2") && !album.contains("<disc>"));
        let artist = &all[3].1;
        assert!(artist.contains("<name>AC/DC</name>") && artist.contains("<formed>1973</formed>"));
        assert!(artist.contains("<musicBrainzArtistID>1-2<") && artist.contains("<year>1992<"));
        assert!(!is_own(b"<album></album>"));
    }

    #[test]
    fn days() {
        assert_eq!(whole("2007-05-21T00:00"), Some("2007-05-21"));
        for no in ["2007", "2007-05", "21.05.2007", "2007/05/21", "ü007-05-21"] {
            assert_eq!(whole(no), None, "{no}");
        }
    }
}
