//! Playlists: M3U, M3U8, PLS and XSPF. What groovelint does not understand in a file
//! stays in it.

pub mod auto;
mod repair;

pub use repair::Index;

use crate::db::File;
use crate::sort::lists::{plain, relative};
use crate::t;
use std::path::{Path, PathBuf};

/// Larger files are no playlists.
pub const LARGEST: u64 = 8 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    M3u8,
    M3u,
    Pls,
    Xspf,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::M3u8, Self::M3u, Self::Pls, Self::Xspf];

    pub fn of(path: &Path) -> Option<Self> {
        let ending = path.extension()?.to_str()?.to_lowercase();
        Self::ALL.into_iter().find(|f| f.ending() == ending)
    }

    pub fn ending(self) -> &'static str {
        match self {
            Self::M3u8 => "m3u8",
            Self::M3u => "m3u",
            Self::Pls => "pls",
            Self::Xspf => "xspf",
        }
    }

    fn is_m3u(self) -> bool {
        matches!(self, Self::M3u8 | Self::M3u)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    /// A path or an address, without any encoding.
    pub location: String,
    pub title: Option<String>,
    pub seconds: Option<i64>,
    /// How the rest of it was written: comment lines, or the whole track of XSPF.
    raw: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Playlist {
    pub entries: Vec<Entry>,
    /// Name of the automatic playlist that writes this file.
    pub automatic: Option<String>,
    source: Option<Format>,
    head: Vec<String>,
    tail: Vec<String>,
    latin1: bool,
    mark: bool,
    newline: &'static str,
}

const AUTOMATIC: &str = "#GROOVELINT-AUTOMATIC:";

/// Where an entry leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Relative to the music folder.
    Library(PathBuf),
    Stream,
    /// Another drive, or a path of another computer.
    Outside,
}

impl Entry {
    pub fn new(location: String, title: Option<String>, seconds: Option<i64>) -> Self {
        Self {
            location,
            title: title.map(|t| one_line(&t)),
            seconds,
            raw: Vec::new(),
        }
    }

    pub fn of(folder: &Path, f: &File) -> Option<Self> {
        let track = f.track.as_ref().ok();
        let title = track.and_then(|t| {
            let title = t.title.as_deref()?;
            Some(match &t.artist {
                Some(a) => format!("{a} - {title}"),
                None => title.to_owned(),
            })
        });
        Some(Self {
            location: relative(folder, &f.path).to_str()?.to_owned(),
            title: title.map(|t| one_line(&t)),
            seconds: track.map(|t| (t.duration_ms + 500) / 1000),
            raw: Vec::new(),
        })
    }

    /// `folder`: of the playlist, relative to the music folder.
    pub fn place(&self, library: &Path, folder: &Path) -> Place {
        let text = self.location.replace('\\', "/");
        let text = if self.location.contains('/') {
            &self.location
        } else {
            &text
        };
        if text.contains("://") {
            return Place::Stream;
        }
        let path = Path::new(text);
        let found = match path.is_absolute() {
            true => path.strip_prefix(library).ok().and_then(plain),
            false => plain(&folder.join(path)),
        };
        // "C:\Music" is no folder of the library
        let drive = text.as_bytes().get(1) == Some(&b':');
        found
            .filter(|_| !drive)
            .map_or(Place::Outside, Place::Library)
    }

    /// Leads to another file of the library, written the same way as before.
    pub fn lead_to(&mut self, library: &Path, folder: &Path, target: &Path) -> Option<()> {
        let inside = matches!(self.place(library, folder), Place::Library(_));
        let absolute = self.location.starts_with('/') && inside;
        let backslashes = self.location.contains('\\') && !self.location.contains('/');
        let new = match absolute {
            true => library.join(target),
            false => relative(folder, target),
        };
        let new = new.to_str()?;
        self.location = match backslashes && inside {
            true => new.replace('/', "\\"),
            false => new.to_owned(),
        };
        Some(())
    }
}

fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// Text of a file, and whether it was Latin-1.
pub(crate) fn decode(data: &[u8]) -> (String, bool) {
    match std::str::from_utf8(data) {
        Ok(t) => (t.to_owned(), false),
        Err(_) => (data.iter().map(|b| char::from(*b)).collect(), true),
    }
}

/// `file:///a%20b` becomes `/a b`; other addresses stay.
fn from_address(text: &str) -> String {
    match text.strip_prefix("file://") {
        Some(rest) => {
            // a computer may be named in front of the path
            let path = rest.find('/').map_or(rest, |i| &rest[i..]);
            percent_decode(path)
        }
        None => text.to_owned(),
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).filter(|_| bytes[i] == b'%');
        let hex = hex.and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

fn percent_encode(path: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => out.push(b.into()),
            b'/' | b'-' | b'.' | b'_' | b'~' | b'(' | b')' | b'!' | b',' => out.push(b.into()),
            b => out += &format!("%{b:02X}"),
        }
    }
    out
}

pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            // XML has no way to write these
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out += &rest[..i];
        rest = &rest[i..];
        let end = rest.find(';').filter(|e| *e <= 10);
        let name = end.map_or("", |e| &rest[1..e]);
        let code = |n: &str| match n.strip_prefix('x') {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => n.parse().ok(),
        };
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n => n.strip_prefix('#').and_then(code).and_then(char::from_u32),
        };
        match (c, end) {
            (Some(c), Some(end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// Where the text of the first element with this name is.
fn element(xml: &str, name: &str) -> Option<(usize, usize)> {
    let open = format!("<{name}");
    let mut from = 0;
    loop {
        let at = from + xml.get(from..)?.find(&open)? + open.len();
        // not <trackList> for <track>
        if xml[at..].starts_with(|c: char| c == '>' || c.is_whitespace()) {
            let start = at + xml[at..].find('>')? + 1;
            let end = start + xml[start..].find(&format!("</{name}"))?;
            return Some((start, end));
        }
        from = at;
    }
}

impl Playlist {
    pub fn new(entries: Vec<Entry>) -> Self {
        Self {
            entries,
            ..Self::default()
        }
    }

    pub fn parse(data: &[u8], format: Format) -> Self {
        let (text, latin1) = decode(data);
        let mark = text.starts_with('\u{feff}');
        let text = text.trim_start_matches('\u{feff}');
        let mut out = Self {
            source: Some(format),
            latin1,
            mark,
            newline: if text.contains("\r\n") { "\r\n" } else { "\n" },
            ..Self::default()
        };
        match format {
            Format::M3u | Format::M3u8 => out.parse_m3u(text),
            Format::Pls => out.parse_pls(text),
            Format::Xspf => out.parse_xspf(text),
        }
        out
    }

    fn parse_m3u(&mut self, text: &str) {
        let mut raw: Vec<String> = Vec::new();
        for line in text.lines() {
            if let Some(name) = line.strip_prefix(AUTOMATIC) {
                self.automatic = Some(name.to_owned());
            } else if line.starts_with("#EXTM3U") || line.starts_with("#PLAYLIST:") {
                self.head.push(line.to_owned());
            } else if line.trim().is_empty() {
            } else if line.starts_with('#') {
                raw.push(line.to_owned());
            } else {
                let info = raw.iter().find_map(|l| l.strip_prefix("#EXTINF:"));
                let (length, title) = info.and_then(|i| i.split_once(',')).unzip();
                let length = length.map(|l| l.split([' ', '.']).next().unwrap_or_default());
                let title = title.map(str::trim).filter(|t| !t.is_empty());
                self.entries.push(Entry {
                    location: from_address(line),
                    title: title.map(str::to_owned),
                    seconds: length.and_then(|l| l.parse().ok()).filter(|s| *s > 0),
                    raw: std::mem::take(&mut raw),
                });
            }
        }
        self.tail = raw;
    }

    fn parse_pls(&mut self, text: &str) {
        let mut found: std::collections::BTreeMap<u32, Entry> = std::collections::BTreeMap::new();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let name = name.trim().to_lowercase();
            let number = name.trim_start_matches(|c: char| !c.is_ascii_digit());
            let Ok(n) = number.parse() else { continue };
            let what = &name[..name.len() - number.len()];
            let e = found.entry(n).or_default();
            match what {
                "file" => e.location = from_address(value.trim_end()),
                "title" => e.title = Some(value.trim().to_owned()).filter(|t| !t.is_empty()),
                "length" => e.seconds = value.trim().parse().ok().filter(|s| *s > 0),
                _ => {}
            }
        }
        let found = found.into_values().filter(|e| !e.location.is_empty());
        self.entries = found.collect();
    }

    fn parse_xspf(&mut self, text: &str) {
        let Some((start, end)) = element(text, "trackList") else {
            return;
        };
        self.head = vec![text[..start].to_owned()];
        self.tail = vec![text[end..].to_owned()];
        let mut rest = &text[start..end];
        while let Some((a, b)) = element(rest, "track") {
            let track = &rest[a..b];
            let get = |name: &str| {
                let (a, b) = element(track, name)?;
                Some(unescape(track[a..b].trim())).filter(|t| !t.is_empty())
            };
            if let Some(location) = get("location") {
                let title = match (get("creator"), get("title")) {
                    (Some(a), Some(t)) => Some(format!("{a} - {t}")),
                    (a, t) => t.or(a),
                };
                self.entries.push(Entry {
                    location: match location.contains("://") {
                        true => from_address(&location),
                        false => percent_decode(&location),
                    },
                    title,
                    seconds: get("duration")
                        .and_then(|d| d.parse::<i64>().ok())
                        .map(|ms| ms / 1000),
                    raw: vec![track.to_owned()],
                });
            }
            let close = rest[b..].find('>').map_or(rest.len(), |i| b + i + 1);
            rest = &rest[close..];
        }
    }

    pub fn build(&self, format: Format) -> Vec<u8> {
        let own = self
            .source
            .is_some_and(|s| s == format || (s.is_m3u() && format.is_m3u()));
        let text = match format {
            Format::M3u | Format::M3u8 => self.build_m3u(own),
            Format::Pls => self.build_pls(),
            Format::Xspf => self.build_xspf(own),
        };
        let newline = if self.newline.is_empty() {
            "\n"
        } else {
            self.newline
        };
        let text = match newline {
            "\n" => text,
            n if format == Format::Xspf => {
                let _ = n; // XML does not care, and what is kept has its own
                text
            }
            n => text.replace('\n', n),
        };
        // what was in Latin-1 stays so, as long as it can
        let latin1 = self.latin1 && own && format != Format::M3u8;
        if latin1 {
            let bytes = text.chars().map(|c| u8::try_from(c).ok());
            if let Some(b) = bytes.collect() {
                return b;
            }
        }
        match self.mark && own {
            true => format!("\u{feff}{text}").into_bytes(),
            false => text.into_bytes(),
        }
    }

    fn build_m3u(&self, own: bool) -> String {
        let mut out = String::new();
        let mut line = |l: &str| {
            out += l;
            out.push('\n');
        };
        match own && !self.head.is_empty() {
            true => self.head.iter().for_each(|l| line(l)),
            // old lists without any comments stay as plain as they are
            false
                if own
                    && self
                        .entries
                        .iter()
                        .all(|e| e.raw.is_empty() && e.title.is_none()) => {}
            false => line("#EXTM3U"),
        }
        if let Some(name) = &self.automatic {
            line(&format!("{AUTOMATIC}{}", one_line(name)));
        }
        for e in &self.entries {
            if own && !e.raw.is_empty() {
                e.raw.iter().for_each(|l| line(l));
            } else if let Some(t) = &e.title {
                line(&format!(
                    "#EXTINF:{},{}",
                    e.seconds.unwrap_or(-1),
                    one_line(t)
                ));
            }
            // a name that begins like a comment
            match e.location.starts_with('#') {
                true => line(&format!("./{}", e.location)),
                false => line(&e.location),
            }
        }
        if own {
            self.tail.iter().for_each(|l| line(l));
        }
        out
    }

    fn build_pls(&self) -> String {
        let mut out = "[playlist]\n".to_owned();
        for (i, e) in self.entries.iter().enumerate() {
            let n = i + 1;
            out += &format!("File{n}={}\n", e.location);
            if let Some(t) = &e.title {
                out += &format!("Title{n}={}\n", one_line(t));
            }
            out += &format!("Length{n}={}\n", e.seconds.unwrap_or(-1));
        }
        out + &format!("NumberOfEntries={}\nVersion=2\n", self.entries.len())
    }

    fn build_xspf(&self, own: bool) -> String {
        let mut out = match self.head.first().filter(|_| own) {
            Some(h) => h.clone(),
            None => "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                     <playlist version=\"1\" xmlns=\"http://xspf.org/ns/0/\">\n  <trackList>"
                .to_owned(),
        };
        for e in &self.entries {
            let place = match e.location.as_str() {
                l if l.contains("://") => l.to_owned(),
                l if l.starts_with('/') => format!("file://{}", percent_encode(l)),
                l => percent_encode(&l.replace('\\', "/")),
            };
            let place = escape(&place);
            let raw = e.raw.first().filter(|_| own);
            let kept = raw.and_then(|t| element(t, "location").map(|(a, b)| (t, a, b)));
            out += "\n    <track>";
            if let Some((t, a, b)) = kept {
                out += &format!("{}{place}{}", &t[..a], &t[b..]);
            } else {
                out += &format!("\n      <location>{place}</location>");
                if let Some(t) = &e.title {
                    out += &format!("\n      <title>{}</title>", escape(t));
                }
                if let Some(s) = e.seconds {
                    out += &format!("\n      <duration>{}</duration>", s * 1000);
                }
                out += "\n    ";
            }
            out += "</track>";
        }
        match self.tail.first().filter(|_| own) {
            Some(t) => out + "\n  " + t,
            None => out + "\n  </trackList>\n</playlist>\n",
        }
    }
}

/// Playlists written by a program or person, below this folder.
pub fn read(library: &Path, path: &Path) -> Result<Playlist, String> {
    let format = Format::of(path).ok_or(t!("this is no playlist"))?;
    let full = library.join(path);
    let about = std::fs::symlink_metadata(&full).map_err(|e| e.to_string())?;
    if !about.is_file() || about.len() > LARGEST {
        return Err(t!("this is no playlist").to_owned());
    }
    let data = std::fs::read(&full).map_err(|e| e.to_string())?;
    Ok(Playlist::parse(&data, format))
}

/// A name for a file that works everywhere.
pub fn file_name(name: &str) -> Option<String> {
    crate::sort::name(name).filter(|n| n != "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_understood_stays() {
        let m3u = "\u{feff}#EXTM3U x-y=1\r\n#PLAYLIST:Nacht\r\n#EXTINF:12 logo=\"a,b\",A - B\r\n#EXTVLCOPT:start=3\r\nA\\b.mp3\r\n/music/c.mp3\r\n#EXT-LAST\r\n";
        let list = Playlist::parse(m3u.as_bytes(), Format::M3u8);
        assert_eq!(list.entries.len(), 2);
        assert_eq!(list.entries[0].seconds, Some(12));
        assert_eq!(list.build(Format::M3u8), m3u.as_bytes());

        let plain = b"\xdc/a.mp3\nb.mp3\n";
        let list = Playlist::parse(plain, Format::M3u);
        assert_eq!(list.entries[0].location, "Ü/a.mp3");
        assert_eq!(list.build(Format::M3u), plain);
        let text = String::from_utf8(list.build(Format::M3u8)).unwrap();
        assert!(text.contains("Ü/a.mp3"), "{text}");

        let xspf = "<?xml version=\"1.0\"?>\n<playlist><title>T</title><trackList>\n    <track><location>file:///music/A%20%26%20B/%C3%84.mp3</location><creator>A &amp; C</creator><title>&#196;</title><image>x</image><duration>61000</duration></track>\n  </trackList><extension/></playlist>";
        let list = Playlist::parse(xspf.as_bytes(), Format::Xspf);
        assert_eq!(list.entries[0].location, "/music/A & B/Ä.mp3");
        assert_eq!(list.entries[0].title.as_deref(), Some("A & C - Ä"));
        assert_eq!(list.entries[0].seconds, Some(61));
        assert_eq!(String::from_utf8(list.build(Format::Xspf)).unwrap(), xspf);
    }

    #[test]
    fn every_format_into_every_other() {
        let entry = |location: &str, title: &str| Entry {
            location: location.to_owned(),
            title: Some(title.to_owned()),
            seconds: Some(200),
            raw: Vec::new(),
        };
        let entries = vec![
            entry("../A & B/01 - <Ä> 100% #1.mp3", "Ä & \"B\" - <C>"),
            entry("http://radio.example/x?a=1&b=2", "Radio"),
            entry("#1.mp3", "One"),
        ];
        for a in Format::ALL {
            for b in Format::ALL {
                let list = Playlist {
                    entries: entries.clone(),
                    ..Playlist::default()
                };
                let once = Playlist::parse(&list.build(a), a);
                let twice = Playlist::parse(&once.build(b), b);
                let short = |l: &Playlist| -> Vec<(String, Option<String>, Option<i64>)> {
                    let all = l.entries.iter();
                    let plain = |l: &str| l.trim_start_matches("./").to_owned();
                    all.map(|e| (plain(&e.location), e.title.clone(), e.seconds))
                        .collect()
                };
                assert_eq!(short(&twice), short(&list), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn places() {
        let (library, folder) = (Path::new("/music"), Path::new("Lists"));
        let at = |l: &str| {
            let e = Entry {
                location: l.to_owned(),
                ..Entry::default()
            };
            e.place(library, folder)
        };
        assert_eq!(at("../A/b.mp3"), Place::Library("A/b.mp3".into()));
        assert_eq!(at("..\\A\\b.mp3"), Place::Library("A/b.mp3".into()));
        assert_eq!(at("/music/A/b.mp3"), Place::Library("A/b.mp3".into()));
        assert_eq!(at("/Volumes/x/b.mp3"), Place::Outside);
        assert_eq!(at("C:\\Music\\b.mp3"), Place::Outside);
        assert_eq!(at("../../b.mp3"), Place::Outside);
        assert_eq!(at("https://x/b.mp3"), Place::Stream);
        for (old, new) in [
            ("..\\A\\b.mp3", "..\\C\\d.mp3"),
            ("/music/A/b.mp3", "/music/C/d.mp3"),
            ("/Volumes/x/b.mp3", "../C/d.mp3"),
            ("D:\\b.mp3", "../C/d.mp3"),
        ] {
            let mut e = Entry {
                location: old.to_owned(),
                ..Entry::default()
            };
            e.lead_to(library, folder, Path::new("C/d.mp3")).unwrap();
            assert_eq!(e.location, new);
        }
    }

    #[test]
    fn damaged_files() {
        for f in Format::ALL {
            for text in [
                "",
                "\0\u{1}",
                "<trackList>",
                "<trackList><track></trackList>",
                "File1",
                "File1=\nTitle=",
                "<trackList><track><location>&#x110000;&;</location></track></trackList>",
                "#EXTINF:\nx",
                "<track",
                "File99999999999=x",
                "<trackList><track><location>%zz%C3</location></track></trackList>",
            ] {
                let list = Playlist::parse(text.as_bytes(), f);
                let _ = list.build(f);
            }
        }
    }
}
