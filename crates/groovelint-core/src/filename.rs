//! Tags from file and folder names.

use crate::album::key;
use crate::db::File;
use crate::edit::{self, supported, Field, Fields};
use crate::journal::{Plan, Values};
use crate::t;
use std::path::{Path, PathBuf};

/// Tried in this order if no pattern is given; the first that fits wins.
/// `<artist> - <title>` fits almost everything and has to come last.
pub const AUTOMATIC: &[&str] = &[
    "<track> - <artist> - <title>",
    "<track>. <artist> - <title>",
    "<track> - <title>",
    "<track>. <title>",
    "<track>-<title>",
    "<artist> - <title>",
];

/// More to choose from. With folders, counted from the file upwards.
pub const SUGGESTIONS: &[&str] = &[
    "<artist> - <title>",
    "<title> - <artist>",
    "<track> - <title>",
    "<track> <title>",
    "<track> - <artist> - <title>",
    "<artist> - <album> - <track> - <title>",
    "<artist>/<album>/<track> - <title>",
    "<artist>/<title>",
    "<artist>/<album>/<title>",
    "<genre>/<artist>/<artist> - <title>",
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Field(Field),
    /// `<skip>`: anything, thrown away.
    Skip,
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    /// The file name last, folders before it.
    levels: Vec<Vec<Part>>,
}

impl Pattern {
    pub fn parse(text: &str) -> Result<Self, String> {
        let levels = text.trim().trim_matches('/').split('/').map(level);
        let levels = levels.collect::<Result<Vec<_>, _>>()?;
        let any = levels.iter().flatten().any(|p| matches!(p, Part::Field(_)));
        any.then_some(Self { levels })
            .ok_or_else(|| t!("the pattern contains no field, such as <artist>").to_owned())
    }

    pub fn fields(&self) -> impl Iterator<Item = Field> + '_ {
        self.levels.iter().flatten().filter_map(|p| match p {
            Part::Field(f) => Some(*f),
            _ => None,
        })
    }

    /// `path` is relative to the music folder.
    fn read(&self, path: &Path, max_digits: usize) -> Option<Fields> {
        let mut names: Vec<String> = Vec::new();
        for c in path.with_extension("").components() {
            names.push(tidy(c.as_os_str().to_str()?));
        }
        let start = names.len().checked_sub(self.levels.len())?;
        let mut out = Fields::new();
        for (parts, name) in self.levels.iter().zip(&names[start..]) {
            fit(parts, name, max_digits, &mut out)?;
        }
        Some(out)
    }
}

fn level(text: &str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let token = rest.find('<').unwrap_or(rest.len());
        if token > 0 {
            parts.push(Part::Text(tidy_keeping_ends(&rest[..token])));
            rest = &rest[token..];
            continue;
        }
        let end = rest.find('>').ok_or(t!("a < without its >"))?;
        let part = match rest[1..end].to_lowercase().replace([' ', '_'], "").as_str() {
            "artist" => Part::Field(Field::Artist),
            "title" => Part::Field(Field::Title),
            "album" => Part::Field(Field::Album),
            "albumartist" => Part::Field(Field::AlbumArtist),
            "track" | "tracknumber" => Part::Field(Field::TrackNumber),
            "genre" => Part::Field(Field::Genre),
            "skip" => Part::Skip,
            other => return Err(t!("unknown field <{}>", other)),
        };
        if matches!(parts.last(), Some(Part::Field(_) | Part::Skip)) {
            return Err(t!("two fields need something between them").to_owned());
        }
        parts.push(part);
        rest = &rest[end + 1..];
    }
    Ok(parts)
}

fn fit(parts: &[Part], name: &str, max_digits: usize, out: &mut Fields) -> Option<()> {
    let mut rest = name;
    for (i, part) in parts.iter().enumerate() {
        if let Part::Text(t) = part {
            rest = rest.strip_prefix(t.as_str())?;
            continue;
        }
        // a field ends at the next separator, or with the name
        let end = match parts.get(i + 1) {
            Some(Part::Text(t)) => rest.find(t.as_str())?,
            _ => rest.len(),
        };
        let value = rest[..end].trim();
        rest = &rest[end..];
        if value.is_empty() {
            return None;
        }
        let Part::Field(field) = part else { continue };
        let value = if *field == Field::TrackNumber {
            let digits = value.chars().all(|c| c.is_ascii_digit()) && value.len() <= max_digits;
            let number: u32 = digits.then(|| value.parse().ok()).flatten()?;
            number.to_string()
        } else {
            value.to_owned()
        };
        // the same field twice, as in <artist>/<artist> - <title>: the name of the
        // file is the more precise one
        out.insert(*field, vec![value]);
    }
    rest.trim().is_empty().then_some(())
}

/// All kinds of dashes become "-", special characters of network shares become
/// what they stand for, and names without any space get theirs back.
fn tidy_keeping_ends(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let c = match c {
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            '\u{f020}' => '"',
            '\u{f021}' => '*',
            '\u{f022}' => '/',
            '\u{f023}' => '<',
            '\u{f024}' => '>',
            '\u{f025}' => '?',
            '\u{f026}' => '\\',
            '\u{f027}' => '|',
            c if c.is_whitespace() => ' ',
            c if c.is_control() => continue,
            c => c,
        };
        if !(c == ' ' && out.ends_with(' ')) {
            out.push(c);
        }
    }
    out
}

fn tidy(name: &str) -> String {
    let name = tidy_keeping_ends(name);
    let name = if name.contains(' ') {
        name
    } else {
        name.replace('_', " ")
    };
    name.trim().to_owned()
}

/// "Sarabi (Original Mix) [Tech Warriors]" ends with the name of the label.
fn without_brackets(value: &str) -> &str {
    match (value.ends_with(']'), value.rfind('[')) {
        (true, Some(start)) if !value[..start].trim().is_empty() => value[..start].trim_end(),
        _ => value,
    }
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// `None`: automatic.
    pub pattern: Option<Pattern>,
    /// Also replace what is there already.
    pub overwrite: bool,
    pub drop_brackets: bool,
}

/// Fields from the name of a file.
pub fn read(path: &Path, options: &Options) -> Option<Fields> {
    let mut fields = match &options.pattern {
        Some(p) => p.read(path, 3)?,
        // "808 State - Pacific" is no track 808
        None => AUTOMATIC
            .iter()
            .filter_map(|p| Pattern::parse(p).ok())
            .find_map(|p| p.read(path, 2))?,
    };
    if options.drop_brackets {
        if let Some(title) = fields.get_mut(&Field::Title).and_then(|v| v.first_mut()) {
            *title = without_brackets(title).to_owned();
        }
    }
    Some(fields)
}

/// "Artist | Title", as video sites write it, also with the wide line that stands for `|`
/// in file names.
fn at_line(name: &str) -> Option<(&str, &str)> {
    let (artist, title) = name.split_once(['|', '\u{ff5c}'])?;
    let (artist, title) = (artist.trim(), title.trim());
    (!artist.is_empty() && !title.is_empty()).then_some((artist, title))
}

/// Artist and title to look for: what the tags know, otherwise the best guess from the
/// name of the file. Either may be empty.
pub fn artist_and_title(f: &File) -> (String, String) {
    let track = f.track.as_ref().ok();
    let known = |v: Option<&String>| v.map(|v| v.trim().to_owned()).unwrap_or_default();
    let mut artist = known(track.and_then(|t| t.artist.as_ref()));
    let mut title = known(track.and_then(|t| t.title.as_ref()));
    let stem = tidy(&f.path.file_stem().unwrap_or_default().to_string_lossy());
    if at_line(&stem).is_none() && (artist.is_empty() || title.is_empty()) {
        let named = read(&f.path, &Options::default()).unwrap_or_default();
        let named = |field| named.get(&field).and_then(|v| v.first()).cloned();
        if artist.is_empty() {
            artist = named(Field::Artist).unwrap_or_default();
        }
        if title.is_empty() {
            title = named(Field::Title).unwrap_or_default();
        }
    }
    // "01" is no title
    if title.is_empty() && !stem.chars().all(|c| c.is_ascii_digit()) {
        title = stem;
    }
    if let Some((first, rest)) = at_line(&title) {
        if artist.is_empty() || key(&artist) == key(first) {
            (artist, title) = (first.to_owned(), rest.to_owned());
        }
    }
    (artist, title)
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub plans: Vec<Plan>,
    /// Files that need tags, but whose names do not fit.
    pub unmatched: Vec<PathBuf>,
}

pub fn plan(library: &Path, files: &[File], folder: &Path, options: &Options) -> Outcome {
    let mut out = Outcome::default();
    for f in files.iter().filter(|f| f.path.starts_with(folder)) {
        let Ok(track) = &f.track else { continue };
        let missing = |field: Field| field.of(track).is_none();
        let incomplete = match &options.pattern {
            Some(p) => p.fields().any(missing),
            None => missing(Field::Title) || missing(Field::Artist),
        };
        if !supported(&f.path) || !(options.overwrite || incomplete) {
            continue;
        }
        let Some(mut after) = read(&f.path, options) else {
            out.unmatched.push(f.path.clone());
            continue;
        };
        after.retain(|field, new| match field.of(track) {
            None => true,
            Some(old) => options.overwrite && *old != new[0],
        });
        if after.is_empty() {
            continue;
        }
        // the scan only keeps the first of several artists
        let replaced = after.keys().any(|field| field.of(track).is_some());
        let exact = replaced
            .then(|| edit::read(&library.join(&f.path), after.keys().copied()).ok())
            .flatten();
        let scanned = || {
            let old = |field: &Field| {
                let v = field.of(track).into_iter().flat_map(|v| v.split('\0'));
                v.map(str::to_owned).collect()
            };
            after.keys().map(|field| (*field, old(field))).collect()
        };
        let before: Fields = exact.unwrap_or_else(scanned);
        out.plans.push(Plan {
            library: library.to_path_buf(),
            path: f.path.clone(),
            before: Values::Tags(before),
            after: Values::Tags(after),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(fields: Option<Fields>) -> String {
        let Some(fields) = fields else {
            return "-".to_owned();
        };
        let parts = fields.iter().map(|(f, v)| format!("{}={}", f.name(), v[0]));
        parts.collect::<Vec<_>>().join("|")
    }

    fn auto(name: &str) -> String {
        text(read(Path::new(name), &Options::default()))
    }

    fn with(pattern: &str, name: &str) -> String {
        let options = Options {
            pattern: Some(Pattern::parse(pattern).unwrap()),
            ..Options::default()
        };
        text(read(Path::new(name), &options))
    }

    #[test]
    fn names_from_a_real_collection() {
        for (name, expected) in [
            (
                "2021/08/Avoure - Aura (Grigoré Extended Remix).mp3",
                "artist=Avoure|title=Aura (Grigoré Extended Remix)",
            ),
            (
                "08/Goom Gum — Like A Friend (Original Mix).mp3",
                "artist=Goom Gum|title=Like A Friend (Original Mix)",
            ),
            (
                "x/95. The Avener - Fade Out Lines (Original Mix).mp3",
                "artist=The Avener|title=Fade Out Lines (Original Mix)|track number=95",
            ),
            (
                "x/Psycatron - People In Glass Houses - Original Mix.mp3",
                "artist=Psycatron|title=People In Glass Houses - Original Mix",
            ),
            ("x/1-Skeksis.mp3", "title=Skeksis|track number=1"),
            ("x/05-II, Teil 10.mp3", "title=II, Teil 10|track number=5"),
            (
                "x/03 - Artist - Song.flac",
                "artist=Artist|title=Song|track number=3",
            ),
            (
                "x/808 State - Pacific.mp3",
                "artist=808 State|title=Pacific",
            ),
            ("x/311 - Down.mp3", "artist=311|title=Down"),
            ("x/AC-DC - T.N.T..mp3", "artist=AC-DC|title=T.N.T."),
            ("x/Sasha_-_Xpander.mp3", "artist=Sasha|title=Xpander"),
            ("x/AUDISION_Yellow_Sunset_Edit.wav", "-"),
            ("x/Bieber.mp3", "-"),
        ] {
            assert_eq!(auto(name), expected, "{name}");
        }
    }

    #[test]
    fn what_to_look_for() {
        let name = "x/Chase & Status \u{ff5c} Live From Milton Keynes Bowl (2024).m4a";
        let live = ("Chase & Status", "Live From Milton Keynes Bowl (2024)");
        for (path, artist, title, expected) in [
            (name, None, None, live),
            (name, Some("Chase & Status"), None, live),
            (
                name,
                Some("Chase & Status"),
                Some("Chase & Status | Live From Milton Keynes Bowl (2024)"),
                live,
            ),
            ("x/Ann - Aura.mp3", None, None, ("Ann", "Aura")),
            ("x/Ann - Aura.mp3", Some("Bob"), Some(" "), ("Bob", "Aura")),
            ("x/1.mp3", Some("Bob"), Some("A | B"), ("Bob", "A | B")),
            ("x/01.mp3", Some("Bob"), None, ("Bob", "")),
            ("x/Some_Name.mp3", None, None, ("", "Some Name")),
        ] {
            let track = crate::Track {
                artist: artist.map(str::to_owned),
                title: title.map(str::to_owned),
                ..crate::Track::default()
            };
            let f = File {
                path: path.into(),
                track: Ok(track),
                size: 0,
                added: 0,
                uid: 0,
                sheet: None,
            };
            let (a, t) = artist_and_title(&f);
            assert_eq!((&*a, &*t), expected, "{path}");
        }
    }

    #[test]
    fn patterns_with_folders() {
        let name = "Techno/Umek/Gatex 2010/Gatex (Remix).mp3";
        assert_eq!(
            with("<genre>/<artist>/<album>/<title>", name),
            "artist=Umek|title=Gatex (Remix)|album=Gatex 2010|genre=Techno"
        );
        assert_eq!(
            with("<artist>/<skip>/<title>", name),
            "artist=Umek|title=Gatex (Remix)"
        );
    }

    #[test]
    fn other_patterns() {
        assert_eq!(
            with("<track> <title>", "101 Song.mp3"),
            "title=Song|track number=101"
        );
        assert_eq!(with("<track> <title>", "Song 2.mp3"), "-");
        assert_eq!(
            with("[<skip>] <artist> – <title>", "[X12] A - B.mp3"),
            "artist=A|title=B"
        );
        assert_eq!(
            with("<artist> - <title>", "02\u{f022}15 - B.mp3"),
            "artist=02/15|title=B"
        );
        for bad in ["", "abc", "<artist><title>", "<composer>", "<artist"] {
            assert!(Pattern::parse(bad).is_err(), "{bad}");
        }
        for p in AUTOMATIC.iter().chain(SUGGESTIONS) {
            Pattern::parse(p).unwrap();
        }
    }

    #[test]
    fn brackets() {
        assert_eq!(
            without_brackets("Sarabi (Original Mix) [Tech Warriors]"),
            "Sarabi (Original Mix)"
        );
        assert_eq!(without_brackets("[Untitled]"), "[Untitled]");
        assert_eq!(without_brackets("A [B] C"), "A [B] C");
    }
}
