//! The checks. What they expect comes from the [`Config`].

use crate::album::{disc_folder, key, Album, Kind};
use crate::config::Config;
use crate::db::{Cover, File};
use crate::genre;
use crate::i18n::{Text, Value};
use crate::text::{hidden_char, visible};
use crate::Track;
use crate::{n, text};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// All rules with a short explanation, in the order they are shown.
pub const RULES: &[(&str, &str)] = &[
    ("unreadable", n!("Damaged files whose tags cannot be read")),
    (
        "damaged",
        n!("Files in which Tdarr has found damage (see Tdarr in the settings)"),
    ),
    (
        "filename-hidden",
        n!("Invisible or private characters in file or folder names"),
    ),
    ("tag-missing", n!("Required tags that are empty")),
    (
        "tag-inconsistent",
        n!("Different album titles or album artists within an album"),
    ),
    (
        "tag-case",
        n!("Titles in CAPITALS or all in lower case (switch it on in the settings)"),
    ),
    ("whitespace", n!("Spaces at the start or end of tags")),
    ("html-entity", n!("HTML code such as &amp; in tags")),
    (
        "genre-merged",
        n!("Genres you have merged before that have turned up again"),
    ),
    ("genre-unknown", n!("Genres that are not in your list")),
    (
        "disc-missing",
        n!("Only some tracks of a set have a disc number"),
    ),
    (
        "track-missing",
        n!("Gaps in the numbering or missing tracks at the end"),
    ),
    ("track-duplicate", n!("The same track number twice")),
    (
        "cue-wrong",
        n!("Cue sheets that name another file than the one next to them"),
    ),
    (
        "cover-missing",
        n!("No cover, neither as file nor embedded"),
    ),
    ("cover-small", n!("The best cover is smaller than you want")),
    (
        "path-wrong",
        n!("Files that are not where your path template puts them (switch it on under Sort)"),
    ),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub rule: &'static str,
    pub message: Text,
    /// Affected files, relative to the library root. Empty if it is the album.
    pub files: Vec<String>,
}

pub type Field = (&'static str, fn(&Track) -> Option<&str>);

/// Tags that can be required, by their name in the configuration.
pub const REQUIRED: &[Field] = &[
    ("title", |t| t.title.as_deref()),
    ("artist", |t| t.artist.as_deref()),
    ("album", |t| t.album.as_deref()),
    ("album artist", |t| t.album_artist.as_deref()),
    ("date", |t| t.date.as_deref()),
    ("genre", |t| t.genre.as_deref()),
    ("track number", |t| t.track_number.as_deref()),
];
const TEXT: &[Field] = &[
    ("title", |t| t.title.as_deref()),
    ("artist", |t| t.artist.as_deref()),
    ("album", |t| t.album.as_deref()),
    ("album artist", |t| t.album_artist.as_deref()),
    ("genre", |t| t.genre.as_deref()),
];
/// Must be the same on all tracks of an album.
const UNIFORM: &[Field] = &[
    ("album", |t| t.album.as_deref()),
    ("album artist", |t| t.album_artist.as_deref()),
];

/// Best cover size by folder.
pub struct Covers(HashMap<PathBuf, i64>);

impl Covers {
    pub fn new(covers: &[Cover]) -> Self {
        let mut best: HashMap<PathBuf, i64> = HashMap::new();
        for c in covers {
            let folder = c.path.parent().unwrap_or(Path::new("")).to_path_buf();
            let pixels = best.entry(folder).or_default();
            *pixels = (*pixels).max(c.pixels);
        }
        Self(best)
    }
}

pub fn check(album: &Album<'_>, covers: &Covers, config: &Config) -> Vec<Finding> {
    let mut out = Vec::new();
    unreadable(album, &mut out);
    hidden_names(album, &mut out);
    cue_sheets(album, &mut out);
    // if no file is readable, nothing else can be said
    if album.tracks().next().is_some() {
        missing_tags(album, config, &mut out);
        dirty_text(album, &mut out);
        genres(album, config, &mut out);
        if album.kind != Kind::Loose {
            inconsistent(album, &mut out);
            if config.check_case {
                case(album, &mut out);
            }
            track_numbers(album, config, &mut out);
            cover(album, covers, config, &mut out);
        }
    }
    out.retain(|f| config.wants(f.rule, album));
    out
}

fn hidden_names(album: &Album<'_>, out: &mut Vec<Finding>) {
    let hint = |c: char| {
        Some(match c {
            // how macOS and Samba store characters that Windows shares do not allow
            '\u{f020}' => Value::from(text!("a quotation mark")),
            '\u{f021}' => Value::from("*"),
            '\u{f022}' => Value::from(text!(":, shown as / on a Mac")),
            '\u{f023}' => Value::from("<"),
            '\u{f024}' => Value::from(">"),
            '\u{f025}' => Value::from("?"),
            '\u{f026}' => Value::from(text!("a backslash")),
            '\u{f027}' => Value::from("|"),
            '\u{f028}' => Value::from(text!("a space at the end")),
            '\u{f029}' => Value::from(text!("a dot at the end")),
            _ => return None,
        })
    };
    let message = |folder: bool, name: &str, c: char| {
        let what = match folder {
            true => text!("folder"),
            false => text!("file"),
        };
        let name = visible(name);
        match hint(c) {
            Some(h) => text!(
                "hidden character in {} \"{}\" (stands for {})",
                what,
                name,
                h
            ),
            None => text!("hidden character in {} \"{}\"", what, name),
        }
    };
    let folder = album.folder.to_string_lossy();
    if let Some(c) = hidden_char(&folder) {
        out.push(Finding {
            rule: "filename-hidden",
            message: message(true, &folder, c),
            files: Vec::new(),
        });
    }
    for f in &album.files {
        let file = f.path.strip_prefix(&album.folder).unwrap_or(&f.path);
        let file = file.to_string_lossy();
        if let Some(c) = hidden_char(&file) {
            out.push(Finding {
                rule: "filename-hidden",
                message: message(false, &file, c),
                files: vec![name(f)],
            });
        }
    }
}

/// Such as "Album.wav" for "Album.flac". Many players then find nothing.
fn cue_sheets(album: &Album<'_>, out: &mut Vec<Finding>) {
    for f in &album.files {
        let Some(s) = f.sheet.as_ref().filter(|s| !s.is_right(&f.path)) else {
            continue;
        };
        let short = |p: &Path| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        out.push(Finding {
            rule: "cue-wrong",
            message: text!(
                "\"{}\" names the file \"{}\", but it is \"{}\"",
                visible(&short(&s.path)),
                visible(s.names.as_deref().unwrap_or_default()),
                visible(&short(&f.path))
            ),
            files: vec![name(f)],
        });
    }
}

fn genres(album: &Album<'_>, config: &Config, out: &mut Vec<Finding>) {
    let mut unknown: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (f, t) in album.tracks() {
        for g in genre::split(t.genre.as_deref()).filter(|g| !g.trim().is_empty()) {
            let fine = config.genres.is_empty() || config.genres.iter().any(|k| k == g);
            if !fine || config.genre_map.contains_key(g) {
                unknown.entry(g).or_default().push(name(f));
            }
        }
    }
    for (genre, files) in unknown {
        if let Some(target) = config.genre_map.get(genre) {
            out.push(Finding {
                rule: "genre-merged",
                message: text!("genre {} should be {}", quoted(genre), quoted(target)),
                files,
            });
            continue;
        }
        let similar = config.genres.iter().find(|k| key(k) == key(genre));
        out.push(Finding {
            rule: "genre-unknown",
            message: match similar {
                Some(k) => text!(
                    "genre {} is not in your list, did you mean {}?",
                    quoted(genre),
                    quoted(k)
                ),
                None => text!("genre {} is not in your list", quoted(genre)),
            },
            files,
        });
    }
}

fn quoted(text: &str) -> String {
    format!("{text:?}")
}

fn name(f: &File) -> String {
    f.path.to_string_lossy().into_owned()
}

fn unreadable(album: &Album<'_>, out: &mut Vec<Finding>) {
    for f in &album.files {
        if let Err(e) = &f.track {
            out.push(Finding {
                rule: "unreadable",
                message: text!("cannot read tags: {}", e),
                files: vec![name(f)],
            });
        }
    }
}

/// The tags this album has to have.
pub(crate) fn required(album: &Album<'_>, config: &Config) -> Vec<Field> {
    let loose = album.kind == Kind::Loose;
    let artists: BTreeSet<String> = album
        .tracks()
        .filter_map(|(_, t)| t.artist.as_deref().map(key))
        .collect();
    let needed = |field: &str| match field {
        // players fall back to the artist, which only works if there is just one
        "album artist" => !loose && (config.always_album_artist || artists.len() > 1),
        // the order of a single track is no question
        "track number" => !loose && album.tracks().filter(|(f, _)| f.sheet.is_none()).count() > 1,
        _ => true,
    };
    let wanted = |field: &str| config.required_tags.iter().any(|t| t == field);
    let all = REQUIRED.iter().filter(|(f, _)| wanted(f) && needed(f));
    all.copied().collect()
}

/// A whole album in one file has neither a title nor a number.
pub(crate) fn applies(file: &File, field: &str) -> bool {
    file.sheet.is_none() || !matches!(field, "title" | "track number")
}

/// Fields missing on the same files are reported together: a file without any
/// tags is one problem, not seven.
fn missing_tags(album: &Album<'_>, config: &Config, out: &mut Vec<Finding>) {
    let total = album.tracks().count();
    let mut groups: Vec<(Vec<String>, Vec<&str>)> = Vec::new();
    for (field, get) in required(album, config) {
        let files: Vec<String> = album
            .tracks()
            .filter(|(f, t)| applies(f, field) && get(t).is_none_or(|v| v.trim().is_empty()))
            .map(|(f, _)| name(f))
            .collect();
        if files.is_empty() {
            continue;
        }
        match groups.iter_mut().find(|(f, _)| *f == files) {
            Some((_, fields)) => fields.push(field),
            None => groups.push((files, vec![field])),
        }
    }
    for (files, fields) in groups {
        out.push(Finding {
            rule: "tag-missing",
            message: text!(
                "no {} on {} of {} tracks",
                list(&fields),
                files.len(),
                total
            ),
            files,
        });
    }
}

/// Names of fields, one after another.
fn list(fields: &[&'static str]) -> Value {
    let mut all = fields.iter().rev();
    let last = Text::new(all.next().unwrap_or(&""), Vec::new());
    let text = all.fold(last, |rest, f| {
        text!("{}, {}", Text::new(f, Vec::new()), rest)
    });
    text.into()
}

fn inconsistent(album: &Album<'_>, out: &mut Vec<Finding>) {
    for (field, get) in UNIFORM {
        let values = || album.tracks().filter_map(|(f, t)| Some((f, get(t)?)));
        let Some(main) = crate::album::most_common(values().map(|(_, v)| v)) else {
            continue;
        };
        let odd: Vec<_> = values().filter(|(_, v)| *v != main).collect();
        if !odd.is_empty() {
            let spellings: BTreeSet<&str> = odd.iter().map(|(_, v)| *v).collect();
            let spellings: Vec<String> = spellings.iter().map(|s| format!("{s:?}")).collect();
            out.push(Finding {
                rule: "tag-inconsistent",
                message: text!(
                    "{} is {}, but also {}",
                    Text::new(field, Vec::new()),
                    quoted(&main),
                    spellings.join(", ")
                ),
                files: odd.iter().map(|(f, _)| name(f)).collect(),
            });
        }
    }
}

/// Most titles are in capitals or have none at all: files and an example.
pub(crate) fn shouting<'a>(album: &Album<'a>) -> Option<(&'static str, Vec<&'a File>, &'a str)> {
    type Test = fn(char) -> bool;
    let titles = || {
        let all = album
            .tracks()
            .filter_map(|(f, t)| Some((f, t.title.as_deref()?)));
        // "DNA" and "XTC" are names, only longer words count
        all.filter(|(_, t)| {
            t.split_whitespace()
                .any(|w| w.chars().filter(|c| c.is_alphabetic()).count() > 3)
        })
    };
    let count = titles().count();
    let tests: [(&str, Test); 2] = [
        (n!("{} titles in capitals, e.g. {}"), char::is_lowercase),
        (n!("{} titles in lower case, e.g. {}"), char::is_uppercase),
    ];
    tests.into_iter().find_map(|(text, other)| {
        let hits: Vec<_> = titles().filter(|(_, t)| !t.contains(other)).collect();
        let (_, example) = *hits.first()?;
        let most = hits.len() > 1 && hits.len() * 2 > count;
        most.then(|| (text, hits.into_iter().map(|(f, _)| f).collect(), example))
    })
}

fn case(album: &Album<'_>, out: &mut Vec<Finding>) {
    if let Some((text, files, example)) = shouting(album) {
        out.push(Finding {
            rule: "tag-case",
            message: Text::new(text, vec![files.len().into(), quoted(example).into()]),
            files: files.into_iter().map(name).collect(),
        });
    }
}

fn dirty_text(album: &Album<'_>, out: &mut Vec<Finding>) {
    type Test = fn(&str) -> bool;
    let tests: [(&'static str, &'static str, Test); 2] = [
        ("whitespace", n!("stray spaces in {}, e.g. {}"), |v| {
            v != v.trim() && !v.trim().is_empty()
        }),
        (
            "html-entity",
            n!("HTML code in {}, e.g. {}"),
            has_html_entity,
        ),
    ];
    for (rule, text, test) in tests {
        for (field, get) in TEXT {
            let hits: Vec<_> = album
                .tracks()
                // a track can have several genres
                .flat_map(|(f, t)| {
                    get(t)
                        .into_iter()
                        .flat_map(|v| v.split('\0'))
                        .map(move |v| (f, v))
                })
                .filter(|(_, v)| test(v))
                .collect();
            if let Some((_, example)) = hits.first() {
                out.push(Finding {
                    rule,
                    message: Text::new(
                        text,
                        vec![Text::new(field, Vec::new()).into(), quoted(example).into()],
                    ),
                    files: hits.iter().map(|(f, _)| name(f)).collect(),
                });
            }
        }
    }
}

/// `&amp;`, `&#39;`, `&#x27;` and the like. A plain "&" or "R&B;" is fine.
fn has_html_entity(text: &str) -> bool {
    text.split('&').skip(1).any(|rest| {
        let Some((entity, _)) = rest.split_once(';') else {
            return false;
        };
        match entity.strip_prefix('#') {
            Some(n) => match n.strip_prefix(['x', 'X']) {
                Some(hex) => !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()),
                None => !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()),
            },
            None => matches!(entity, "amp" | "lt" | "gt" | "quot" | "apos" | "nbsp"),
        }
    })
}

/// "7", "07" and "7/12" are 7; "A1" is not a number.
pub(crate) fn number(text: Option<&str>) -> Option<u32> {
    text?.split('/').next()?.trim().parse().ok()
}

fn track_numbers(album: &Album<'_>, config: &Config, out: &mut Vec<Finding>) {
    #[derive(Default)]
    struct Disc {
        tracks: BTreeMap<u32, Vec<String>>,
        totals: BTreeSet<Option<u32>>,
    }
    let mut discs: BTreeMap<u32, Disc> = BTreeMap::new();
    let mut without_disc = Vec::new();
    let mut complete = album.files.iter().all(|f| f.track.is_ok());
    for (f, t) in album.tracks().filter(|(f, _)| f.sheet.is_none()) {
        let folder = || {
            let dir = f.path.parent()?.file_name()?;
            disc_folder(&dir.to_string_lossy())
        };
        let disc_number = number(t.disc_number.as_deref()).or_else(folder);
        if disc_number.is_none() {
            without_disc.push(name(f));
        }
        let disc = discs.entry(disc_number.unwrap_or(1)).or_default();
        disc.totals.insert(number(t.track_total.as_deref()));
        match number(t.track_number.as_deref()) {
            Some(n) => disc.tracks.entry(n).or_default().push(name(f)),
            // an unnumbered or damaged file may be the one that seems to be missing
            None => complete = false,
        }
    }

    // Nobody knows which disc these belong to, so gaps and duplicates would only
    // be consequences of this one mistake.
    if !without_disc.is_empty() && discs.keys().any(|d| *d > 1) {
        out.push(Finding {
            rule: "disc-missing",
            message: text!(
                "no disc number on {} of {} tracks, the others have one",
                without_disc.len(),
                album.tracks().count()
            ),
            files: without_disc,
        });
        return;
    }

    let several = discs.len() > 1;
    let mut gaps = Vec::new();
    let (mut present, mut expected) = (0, 0);
    let mut previous_last = 0;
    for (disc_number, disc) in &discs {
        let on = several.then_some(*disc_number);
        for (n, files) in disc.tracks.iter().filter(|(_, f)| f.len() > 1) {
            out.push(Finding {
                rule: "track-duplicate",
                message: match on {
                    Some(d) => text!("track {} on disc {} exists {} times", n, d, files.len()),
                    None => text!("track {} exists {} times", n, files.len()),
                },
                files: files.clone(),
            });
        }
        let (Some(first), Some(last)) = (
            disc.tracks.keys().next().copied(),
            disc.tracks.keys().next_back().copied(),
        ) else {
            continue;
        };
        // some sets keep counting on the next disc
        let continued = previous_last > 0 && first == previous_last + 1;
        let start = if continued { first } else { 1 };
        previous_last = last;
        // the total only counts if all tracks agree on it
        let total = match disc.totals.iter().collect::<Vec<_>>()[..] {
            [Some(t)] if !continued && *t <= 999 => *t,
            _ => 0,
        };
        let end = last.max(total);
        if last > 999 {
            complete = false;
            continue;
        }
        let missing: Vec<u32> = (start..=end)
            .filter(|n| !disc.tracks.contains_key(n))
            .collect();
        present += disc.tracks.len();
        expected += disc.tracks.len() + missing.len();
        if !missing.is_empty() {
            gaps.push(Finding {
                rule: "track-missing",
                message: {
                    let (some, all) = (missing.len(), end - start + 1);
                    let which = ranges(&missing);
                    match on {
                        Some(d) => {
                            text!(
                                "{} of {} tracks missing on disc {}: {}",
                                some,
                                all,
                                d,
                                which
                            )
                        }
                        None => text!("{} of {} tracks missing: {}", some, all, which),
                    }
                },
                files: Vec::new(),
            });
        }
    }
    // single tracks picked from an album are a choice, not a gap
    let enough = present * 100 >= expected * usize::from(config.min_album_percent);
    if complete && present > 1 && enough {
        out.append(&mut gaps);
    }
}

/// 1, 2, 3, 7 becomes "1-3, 7".
fn ranges(numbers: &[u32]) -> String {
    let mut parts: Vec<(u32, u32)> = Vec::new();
    for &n in numbers {
        match parts.last_mut() {
            Some((_, end)) if *end + 1 == n => *end = n,
            _ => parts.push((n, n)),
        }
    }
    let text = |(a, b): &(u32, u32)| {
        if a == b {
            a.to_string()
        } else {
            format!("{a}-{b}")
        }
    };
    parts.iter().map(text).collect::<Vec<_>>().join(", ")
}

fn cover(album: &Album<'_>, covers: &Covers, config: &Config, out: &mut Vec<Finding>) {
    let folders = album.files.iter().filter_map(|f| f.path.parent());
    let file = folders
        .chain([album.folder.as_path()])
        .filter_map(|p| covers.0.get(p))
        .max();
    let embedded = album
        .tracks()
        .filter(|(_, t)| t.embedded_pictures > 0)
        .map(|(_, t)| t.embedded_pixels)
        .max();
    let mut finding = |rule, message| {
        out.push(Finding {
            rule,
            message,
            files: Vec::new(),
        });
    };
    match file.copied().max(embedded) {
        None => finding(
            "cover-missing",
            text!("no cover, neither as file nor embedded"),
        ),
        // 0: the size could not be determined
        Some(best) if best > 0 && best < i64::from(config.min_cover_pixels) => finding(
            "cover-small",
            text!(
                "the best cover has only {} pixels, wanted are {}",
                best,
                config.min_cover_pixels
            ),
        ),
        Some(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::album::group;

    fn track(disc: u32, n: u32, total: Option<u32>) -> File {
        File {
            size: 0,
            added: 0,
            uid: 0,
            sheet: None,
            path: format!("X/{disc}-{n}.mp3").into(),
            track: Ok(Track {
                title: Some("T".into()),
                artist: Some("A".into()),
                album: Some("X".into()),
                album_artist: Some("A".into()),
                genre: Some("G".into()),
                date: Some("2001".into()),
                track_number: Some(n.to_string()),
                track_total: total.map(|t| t.to_string()),
                disc_number: Some(disc.to_string()),
                embedded_pictures: 1,
                ..Track::default()
            }),
        }
    }

    fn findings(files: &[File]) -> Vec<String> {
        let albums = group(files);
        assert_eq!(albums.len(), 1);
        check(&albums[0], &Covers::new(&[]), &Config::default())
            .into_iter()
            .map(|f| format!("{}: {}", f.rule, f.message))
            .collect()
    }

    #[test]
    fn clean_album() {
        let f: Vec<File> = (1..=5).map(|n| track(1, n, Some(5))).collect();
        assert!(findings(&f).is_empty());
    }

    #[test]
    fn gaps_and_missing_end() {
        let f: Vec<File> = [1, 2, 5, 6].map(|n| track(1, n, Some(8))).into();
        assert_eq!(
            findings(&f),
            ["track-missing: 4 of 8 tracks missing: 3-4, 7-8"]
        );
    }

    #[test]
    fn hidden_characters_in_names() {
        let mut f = track(1, 1, None);
        f.path = "Top 02\u{f022}2015/95. Song.mp3".into();
        assert_eq!(
            findings(&[f]),
            [
                "filename-hidden: hidden character in folder \"Top 02<U+F022>2015\" \
              (stands for :, shown as / on a Mac)"
            ]
        );
    }

    #[test]
    fn config_changes_the_result() {
        let mut f: Vec<File> = [1, 8].map(|n| track(1, n, None)).into();
        for file in &mut f {
            let t = file.track.as_mut().unwrap();
            t.album_artist = None;
            t.genre = Some("hip-hop".into());
            t.embedded_pixels = 400;
        }
        assert!(findings(&f).is_empty());
        let config = Config {
            always_album_artist: true,
            min_album_percent: 0,
            min_cover_pixels: 500,
            genres: vec!["Hip Hop".into()],
            disabled: vec!["cover-small".into()],
            ..Config::default()
        };
        let albums = group(&f);
        let found = check(&albums[0], &Covers::new(&[]), &config);
        let rules: Vec<_> = found.iter().map(|f| f.rule).collect();
        assert_eq!(rules, ["tag-missing", "genre-unknown", "track-missing"]);
        assert!(found[1]
            .message
            .to_string()
            .ends_with("did you mean \"Hip Hop\"?"));
    }

    #[test]
    fn picked_tracks_are_no_gap() {
        assert!(findings(&[track(1, 8, Some(12))]).is_empty());
        assert!(findings(&[track(1, 1, Some(2))]).is_empty());
        let f: Vec<File> = [4, 9].map(|n| track(1, n, None)).into();
        assert!(findings(&f).is_empty());
    }

    #[test]
    fn missing_disc_number_is_one_finding() {
        // disc 2 lacks its number on tracks 5 and 6
        let mut f: Vec<File> = (1..=6).map(|n| track(1, n, None)).collect();
        f.extend((1..=6).map(|n| track(2, n, None)));
        for file in &mut f[10..] {
            file.track.as_mut().unwrap().disc_number = None;
        }
        assert_eq!(
            findings(&f),
            ["disc-missing: no disc number on 2 of 12 tracks, the others have one"]
        );
    }

    #[test]
    fn album_artist_is_needed_for_several_artists_only() {
        let mut f: Vec<File> = (1..=3).map(|n| track(1, n, None)).collect();
        for file in &mut f {
            file.track.as_mut().unwrap().album_artist = None;
        }
        assert!(findings(&f).is_empty());
        f[2].track.as_mut().unwrap().artist = Some("B".into());
        assert_eq!(
            findings(&f),
            ["tag-missing: no album artist on 3 of 3 tracks"]
        );
    }

    #[test]
    fn untagged_files_are_one_finding() {
        let f: Vec<File> = (1..=3)
            .map(|n| File {
                size: 0,
                added: 0,
                uid: 0,
                sheet: None,
                path: format!("X/{n}.mp3").into(),
                track: Ok(Track::default()),
            })
            .collect();
        assert_eq!(
            findings(&f),
            ["tag-missing: no title, artist, album, date, genre on 3 of 3 tracks"]
        );
    }

    #[test]
    fn numbering_across_discs_is_fine() {
        let f: Vec<File> = (1..=3)
            .map(|n| track(1, n, None))
            .chain((4..=6).map(|n| track(2, n, None)))
            .collect();
        assert!(findings(&f).is_empty());
    }

    #[test]
    fn duplicates() {
        let mut f: Vec<File> = (1..=2).map(|n| track(1, n, None)).collect();
        f.push(track(1, 2, None));
        assert_eq!(findings(&f), ["track-duplicate: track 2 exists 2 times"]);
    }

    #[test]
    fn unreadable_file_hides_no_gap_but_raises_no_false_one() {
        let mut f: Vec<File> = [1, 3].map(|n| track(1, n, None)).into();
        f.push(File {
            size: 0,
            added: 0,
            uid: 0,
            sheet: None,
            path: "X/2.mp3".into(),
            track: Err("broken".into()),
        });
        assert_eq!(findings(&f), ["unreadable: cannot read tags: broken"]);
    }

    #[test]
    fn absurd_numbers_do_not_explode() {
        let f = [
            track(1, 1, Some(4_000_000_000)),
            track(1, 4_000_000_000, Some(4_000_000_000)),
        ];
        assert!(findings(&f).is_empty());
    }

    #[test]
    fn html_entities() {
        for s in ["A &amp; B", "Don&#39;t", "Don&#x27;t"] {
            assert!(has_html_entity(s), "{s}");
        }
        for s in ["A & B", "R&B; Soul", "AT&T", "&", "&#;"] {
            assert!(!has_html_entity(s), "{s}");
        }
    }
}
