//! The built-in checks of v0.1. Configurable rules follow with v0.2.

use crate::album::{disc_folder, Album};
use crate::db::File;
use crate::Track;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub rule: &'static str,
    pub message: String,
    /// Affected files, relative to the library root. Empty if it is the album.
    pub files: Vec<String>,
}

type Field = (&'static str, fn(&Track) -> Option<&str>);

const REQUIRED: &[Field] = &[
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

/// Folders that hold a cover file.
pub struct Covers(HashSet<PathBuf>);

impl Covers {
    pub fn new(files: &[PathBuf]) -> Self {
        let parent = |f: &PathBuf| f.parent().unwrap_or(Path::new("")).to_path_buf();
        Self(files.iter().map(parent).collect())
    }
}

pub fn check(album: &Album<'_>, covers: &Covers) -> Vec<Finding> {
    let mut out = Vec::new();
    unreadable(album, &mut out);
    if album.tracks().next().is_none() {
        return out; // nothing else can be said
    }
    missing_tags(album, &mut out);
    inconsistent(album, &mut out);
    dirty_text(album, &mut out);
    track_numbers(album, &mut out);
    cover(album, covers, &mut out);
    out
}

fn name(f: &File) -> String {
    f.path.to_string_lossy().into_owned()
}

fn unreadable(album: &Album<'_>, out: &mut Vec<Finding>) {
    for f in &album.files {
        if let Err(e) = &f.track {
            out.push(Finding {
                rule: "unreadable",
                message: format!("cannot read tags: {e}"),
                files: vec![name(f)],
            });
        }
    }
}

fn missing_tags(album: &Album<'_>, out: &mut Vec<Finding>) {
    let total = album.tracks().count();
    for (field, get) in REQUIRED {
        let files: Vec<String> = album
            .tracks()
            .filter(|(_, t)| get(t).is_none_or(|v| v.trim().is_empty()))
            .map(|(f, _)| name(f))
            .collect();
        if !files.is_empty() {
            out.push(Finding {
                rule: "tag-missing",
                message: format!("no {field} on {} of {total} tracks", files.len()),
                files,
            });
        }
    }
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
                message: format!("{field} is {main:?}, but also {}", spellings.join(", ")),
                files: odd.iter().map(|(f, _)| name(f)).collect(),
            });
        }
    }
}

fn dirty_text(album: &Album<'_>, out: &mut Vec<Finding>) {
    type Test = fn(&str) -> bool;
    let tests: [(&'static str, &str, Test); 2] = [
        ("whitespace", "stray spaces in", |v| {
            v != v.trim() && !v.trim().is_empty()
        }),
        ("html-entity", "HTML code in", has_html_entity),
    ];
    for (rule, text, test) in tests {
        for (field, get) in TEXT {
            let hits: Vec<_> = album
                .tracks()
                .filter_map(|(f, t)| Some((f, get(t)?)))
                .filter(|(_, v)| test(v))
                .collect();
            if let Some((_, example)) = hits.first() {
                out.push(Finding {
                    rule,
                    message: format!("{text} {field}, e.g. {example:?}"),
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
fn number(text: Option<&str>) -> Option<u32> {
    text?.split('/').next()?.trim().parse().ok()
}

fn track_numbers(album: &Album<'_>, out: &mut Vec<Finding>) {
    #[derive(Default)]
    struct Disc {
        tracks: BTreeMap<u32, Vec<String>>,
        totals: BTreeSet<Option<u32>>,
    }
    let mut discs: BTreeMap<u32, Disc> = BTreeMap::new();
    let mut complete = album.files.iter().all(|f| f.track.is_ok());
    for (f, t) in album.tracks() {
        let folder = || {
            let dir = f.path.parent()?.file_name()?;
            disc_folder(&dir.to_string_lossy())
        };
        let disc = discs
            .entry(
                number(t.disc_number.as_deref())
                    .or_else(folder)
                    .unwrap_or(1),
            )
            .or_default();
        disc.totals.insert(number(t.track_total.as_deref()));
        match number(t.track_number.as_deref()) {
            Some(n) => disc.tracks.entry(n).or_default().push(name(f)),
            // an unnumbered or damaged file may be the one that seems to be missing
            None => complete = false,
        }
    }

    let several = discs.len() > 1;
    let mut previous_last = 0;
    for (disc_number, disc) in &discs {
        let place = if several {
            format!(" on disc {disc_number}")
        } else {
            String::new()
        };
        for (n, files) in disc.tracks.iter().filter(|(_, f)| f.len() > 1) {
            out.push(Finding {
                rule: "track-duplicate",
                message: format!("track {n}{place} exists {} times", files.len()),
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
        if !complete || last > 999 {
            continue;
        }
        let missing: Vec<u32> = (start..=end)
            .filter(|n| !disc.tracks.contains_key(n))
            .collect();
        if !missing.is_empty() {
            out.push(Finding {
                rule: "track-missing",
                message: format!(
                    "{} of {} tracks missing{place}: {}",
                    missing.len(),
                    end - start + 1,
                    ranges(&missing)
                ),
                files: Vec::new(),
            });
        }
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

fn cover(album: &Album<'_>, covers: &Covers, out: &mut Vec<Finding>) {
    let embedded = album.tracks().any(|(_, t)| t.embedded_pictures > 0);
    let in_folder = covers.0.contains(&album.folder)
        || album
            .files
            .iter()
            .any(|f| f.path.parent().is_some_and(|p| covers.0.contains(p)));
    if !embedded && !in_folder {
        out.push(Finding {
            rule: "cover-missing",
            message: "no cover, neither as file nor embedded".to_owned(),
            files: Vec::new(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::album::group;

    fn track(disc: u32, n: u32, total: Option<u32>) -> File {
        File {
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
        check(&albums[0], &Covers::new(&[]))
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
        let f: Vec<File> = [1, 2, 5].map(|n| track(1, n, Some(8))).into();
        assert_eq!(
            findings(&f),
            ["track-missing: 5 of 8 tracks missing: 3-4, 6-8"]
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
