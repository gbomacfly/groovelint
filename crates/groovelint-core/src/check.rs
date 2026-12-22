//! The built-in checks of v0.1. Configurable rules follow with v0.2.

use crate::album::{disc_folder, key, Album, Kind};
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
    dirty_text(album, &mut out);
    if album.kind != Kind::Loose {
        inconsistent(album, &mut out);
        track_numbers(album, &mut out);
        cover(album, covers, &mut out);
    }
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

/// Fields missing on the same files are reported together: a file without any
/// tags is one problem, not seven.
fn missing_tags(album: &Album<'_>, out: &mut Vec<Finding>) {
    let total = album.tracks().count();
    let loose = album.kind == Kind::Loose;
    let artists: BTreeSet<String> = album
        .tracks()
        .filter_map(|(_, t)| t.artist.as_deref().map(key))
        .collect();
    let mut groups: Vec<(Vec<String>, Vec<&str>)> = Vec::new();
    for (field, get) in REQUIRED {
        let needed = match *field {
            // players fall back to the artist, which only works if there is just one
            "album artist" => !loose && artists.len() > 1,
            // the order of a single track is no question
            "track number" => !loose && total > 1,
            _ => true,
        };
        if !needed {
            continue;
        }
        let files: Vec<String> = album
            .tracks()
            .filter(|(_, t)| get(t).is_none_or(|v| v.trim().is_empty()))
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
            message: format!(
                "no {} on {} of {total} tracks",
                fields.join(", "),
                files.len()
            ),
            files,
        });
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
    let mut without_disc = Vec::new();
    let mut complete = album.files.iter().all(|f| f.track.is_ok());
    for (f, t) in album.tracks() {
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
            message: format!(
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
    // single tracks picked from an album are a choice, not a gap
    if complete && present > 1 && present * 2 >= expected {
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
        let f: Vec<File> = [1, 2, 5, 6].map(|n| track(1, n, Some(8))).into();
        assert_eq!(
            findings(&f),
            ["track-missing: 4 of 8 tracks missing: 3-4, 7-8"]
        );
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
