//! One-click fixes: what a problem needs, as far as the album itself or the file names
//! say it for sure. Everything else is left to people.

use crate::album::{self, disc_folder, key, Album, Kind};
use crate::check::{applies, number, required, Finding};
use crate::config::{Config, Feature};
use crate::db::File;
use crate::edit::{self, Field, Fields};
use crate::journal::{Plan, Values};
use crate::steps::{self, Case, Planned, Step};
use crate::t;
use crate::text::visible;
use crate::{cue, filename, genre, Track};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Rules with a fix.
pub const RULES: [&str; 13] = [
    "filename-hidden",
    "tag-missing",
    "tag-inconsistent",
    "tag-case",
    "whitespace",
    "html-entity",
    "genre-merged",
    "disc-missing",
    "track-duplicate",
    "cue-wrong",
    "genre-unknown",
    "unreadable",
    "damaged",
];

/// Whether that is safe without looking at each album. Nothing goes to the trash in bulk.
pub fn everywhere(rule: &str) -> bool {
    RULES.contains(&rule) && !trashes(rule)
}

/// Rules for which only the trash helps.
pub fn trashes(rule: &str) -> bool {
    matches!(rule, "unreadable" | "damaged")
}

/// Wanted values for the files of an album.
type Wanted<'a> = BTreeMap<&'a Path, (&'a File, Fields)>;

fn want<'a>(out: &mut Wanted<'a>, file: &'a File, field: Field, value: &str) {
    let entry = out.entry(&file.path);
    let (_, fields) = entry.or_insert_with(|| (file, Fields::new()));
    fields.insert(field, vec![value.to_owned()]);
}

/// Whether one click helps, at least with some of the files.
pub fn possible(album: &Album<'_>, finding: &Finding, config: &Config) -> bool {
    match finding.rule {
        "whitespace" | "html-entity" | "genre-merged" | "tag-case" | "cue-wrong" => true,
        "unreadable" | "damaged" => config.has(Feature::Duplicates),
        "genre-unknown" => {
            let genres = album.tracks().filter_map(|(_, t)| t.genre.as_deref());
            !spellings(genres, config).is_empty()
        }
        "filename-hidden" => album.files.iter().any(|f| clean_path(&f.path).is_some()),
        rule => wanted(album, rule, config, false)
            .keys()
            .any(|p| edit::supported(p)),
    }
}

/// Genres that are only spelled differently than in the list, with the right spelling.
fn spellings<'a>(
    genres: impl Iterator<Item = &'a str>,
    config: &Config,
) -> BTreeMap<String, String> {
    let all = genres.flat_map(|g| genre::split(Some(g)));
    let known = |g: &str| config.genres.iter().any(|k| k == g) || config.genre_map.contains_key(g);
    let new = all.filter(|g| !g.trim().is_empty() && !known(g));
    let right = |g: &str| config.genres.iter().find(|k| key(k) == key(g)).cloned();
    new.filter_map(|g| Some((g.to_owned(), right(g)?)))
        .collect()
}

/// Files that go to the trash. What only has a bad tag stays: `fine` listens to it.
pub fn to_trash(
    library: &Path,
    files: &[&File],
    name: &str,
    fine: impl Fn(&Path) -> bool,
) -> Planned {
    let mut left_out = Vec::new();
    let mut goes = Vec::new();
    for f in files {
        if f.track.is_err() && fine(&library.join(&f.path)) {
            let name = visible(&f.path.to_string_lossy());
            let why = t!("the sound is fine, only the tags cannot be read");
            left_out.push(format!("{name}: {why}"));
        } else {
            goes.push(crate::duplicates::Goes {
                library,
                path: &f.path,
                stays: None,
            });
        }
    }
    let (plans, more) = crate::duplicates::plan(&goes, name);
    left_out.extend(more);
    (plans, left_out)
}

/// A name as people see it: what stands for a forbidden character becomes something that
/// is allowed everywhere, what nobody can see goes. `None`: nothing to do, or a letter is
/// lost that only people can know.
fn clean_name(name: &str) -> Option<String> {
    crate::text::hidden_char(name)?;
    if name.contains('\u{fffd}') {
        return None;
    }
    let mut out = String::new();
    for c in name.chars() {
        match c {
            // how macOS and Samba store what Windows shares do not allow
            '\u{f020}' => out.push('\''),
            '\u{f022}' | '\u{f026}' | '\u{f027}' => out.push('-'),
            c if c.is_whitespace() || c == '\u{f028}' => out.push(' '),
            '\u{200d}' => out.push(c),
            c if crate::text::hidden_char(c.encode_utf8(&mut [0; 4])).is_some() => {}
            c => out.push(c),
        }
    }
    let out = out.replace("- ", " - ");
    let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let path = Path::new(&out);
    let ending = path.extension().and_then(|e| e.to_str());
    // "Vol. 1" has none
    let ending = ending.filter(|e| !e.contains(' '));
    let new = match (path.file_stem().and_then(|s| s.to_str()), ending) {
        (Some(stem), Some(e)) if !e.is_empty() => format!("{}.{e}", words(stem)),
        _ => words(&out),
    };
    Some(match new.as_str() {
        "" | "." | ".." => "_".to_owned(),
        // it must not vanish from the scan
        n if n.starts_with('.') && !name.starts_with('.') => format!("_{n}"),
        _ => new,
    })
}

/// The path with clean names, if that changes anything.
fn clean_path(path: &Path) -> Option<PathBuf> {
    let mut changed = false;
    let mut out = PathBuf::new();
    for part in path {
        let name = part.to_str()?;
        match clean_name(name) {
            Some(new) => {
                changed = true;
                out.push(new);
            }
            None if crate::text::hidden_char(name).is_some() => return None,
            None => out.push(name),
        }
    }
    changed.then_some(out)
}

/// Renames files and folders with hidden characters. `files` are all of the library.
/// `only`: this folder; with everything else in a folder that gets a new name, so that
/// it does not fall apart. `kept`: what must stay where it is.
pub fn hidden_names(
    library: &Path,
    files: &[File],
    only: Option<&Path>,
    kept: impl Fn(&Path) -> bool,
) -> Planned {
    let bad = |p: &Path| crate::text::hidden_char(&p.to_string_lossy()).is_some();
    let below = only.map(|folder| {
        let parts: Vec<_> = folder.iter().collect();
        let first = parts.iter().position(|p| bad(Path::new(p)));
        let end = first.map_or(parts.len(), |i| i + 1);
        (parts[..end].iter().collect::<PathBuf>(), first.is_some())
    });
    let here = |p: &Path| match &below {
        None => true,
        Some((folder, true)) => p.starts_with(folder),
        Some((folder, false)) => p.parent() == Some(folder),
    };
    let mut left_out = Vec::new();
    let mut moves = Vec::new();
    for f in files.iter().filter(|f| bad(&f.path) && here(&f.path)) {
        let name = visible(&f.path.to_string_lossy());
        if kept(&f.path) {
            left_out.push(format!(
                "{name}: {}",
                t!("this folder stays as it is, see the settings")
            ));
        } else if let Some(to) = clean_path(&f.path) {
            moves.push((f.path.clone(), to));
        } else {
            left_out.push(format!(
                "{name}: {}",
                t!("a letter is lost, only you can know which")
            ));
        }
    }
    let plans = crate::sort::relocate(library, files, moves.clone());
    let planned: BTreeSet<&Path> = plans.iter().map(|p| p.path.as_path()).collect();
    for (from, to) in moves
        .iter()
        .filter(|(from, _)| !planned.contains(from.as_path()))
    {
        let name = visible(&from.to_string_lossy());
        let why = t!("there is already {}", to.display());
        left_out.push(format!("{name}: {why}"));
    }
    (plans, left_out)
}

/// Changes for all problems of one rule in these albums. `careful`: without looking at
/// each album, so only what can hardly be wrong.
pub fn plan(
    library: &Path,
    albums: &[(&Album<'_>, Vec<Finding>)],
    rule: &str,
    config: &Config,
    careful: bool,
) -> Planned {
    let mut out = Planned::default();
    for (album, findings) in albums {
        // both are cleaned up in one go
        let text = |r: &str| matches!(r, "whitespace" | "html-entity");
        let same = |r: &str| r == rule || (text(r) && text(rule));
        let mine = findings.iter().filter(|f| same(f.rule));
        let names: BTreeSet<&str> = mine.flat_map(|f| &f.files).map(String::as_str).collect();
        if names.is_empty() {
            continue;
        }
        let affected: Vec<&File> = album
            .files
            .iter()
            .copied()
            .filter(|f| names.contains(f.path.to_string_lossy().as_ref()))
            .collect();
        let step = match rule {
            "whitespace" | "html-entity" => Some(Step::Clean { fields: Vec::new() }),
            "tag-case" => Some(Step::Case {
                fields: vec![Field::Title],
                to: Case::Title,
            }),
            _ => None,
        };
        if let Some(step) = step {
            let files: Vec<(&Path, &File)> = affected.iter().map(|f| (library, *f)).collect();
            if let Ok((plans, left_out)) = steps::plan(&files, &[step]) {
                out.0.extend(plans);
                out.1.extend(left_out);
            }
        } else if matches!(rule, "genre-merged" | "genre-unknown") {
            let files: Vec<File> = affected.into_iter().cloned().collect();
            let genres = files
                .iter()
                .filter_map(|f| f.track.as_ref().ok()?.genre.as_deref());
            let map = match rule {
                "genre-merged" => config.genre_map.clone(),
                _ => spellings(genres, config),
            };
            let plans = genre::plan(library, &files, Path::new(""), &map, true);
            out.0.extend(plans);
        } else {
            for (file, fields) in wanted(album, rule, config, careful).into_values() {
                match change(library, file, fields) {
                    Ok(plan) => out.0.extend(plan),
                    Err(e) => out.1.push(format!("{}: {e}", file.path.display())),
                }
            }
        }
    }
    out
}

/// Cue sheets that name a file as it was called before: path, old and new contents.
pub fn cue_sheets(library: &Path, files: &[&File]) -> Vec<(PathBuf, Vec<u8>, Vec<u8>)> {
    let wrong = files
        .iter()
        .filter_map(|f| Some((*f, f.sheet.as_ref()?)))
        .filter(|(f, s)| !s.is_right(&f.path));
    wrong
        .filter_map(|(f, s)| {
            let folder = s.path.parent().unwrap_or(Path::new(""));
            let name = crate::sort::lists::relative(folder, &f.path);
            let old = std::fs::read(library.join(&s.path)).ok()?;
            let new = cue::renamed(&old, name.to_str()?)?;
            Some((s.path.clone(), old, new))
        })
        .collect()
}

fn change(library: &Path, file: &File, mut after: Fields) -> Result<Option<Plan>, String> {
    if !edit::supported(&file.path) {
        return Err(t!("this file type cannot be changed yet").to_owned());
    }
    let before = edit::read(&library.join(&file.path), after.keys().copied())?;
    after.retain(|f, v| before.get(f).is_none_or(|old| old != v));
    if after.is_empty() {
        return Ok(None);
    }
    let old = |f: &Field| before.get(f).cloned().unwrap_or_default();
    let before = after.keys().map(|f| (*f, old(f))).collect();
    Ok(Some(Plan {
        library: library.to_path_buf(),
        path: file.path.clone(),
        before: Values::Tags(before),
        after: Values::Tags(after),
    }))
}

fn wanted<'a>(album: &Album<'a>, rule: &str, config: &Config, careful: bool) -> Wanted<'a> {
    match rule {
        "tag-missing" => missing(album, config),
        "tag-inconsistent" => uniform(album, careful),
        "disc-missing" => discs(album),
        "track-duplicate" => duplicates(album),
        _ => Wanted::new(),
    }
}

fn empty(value: Option<&str>) -> bool {
    value.is_none_or(|v| v.trim().is_empty())
}

/// The value of all tracks that have one, if it is always the same.
fn agreed(album: &Album<'_>, field: Field) -> Option<String> {
    let values = album.tracks().filter_map(|(_, t)| field.of(t));
    let values: BTreeSet<&str> = values.filter(|v| !v.trim().is_empty()).collect();
    match values.into_iter().collect::<Vec<_>>()[..] {
        // several genres in one field
        [one] if !one.contains('\0') => Some(one.to_owned()),
        _ => None,
    }
}

fn missing<'a>(album: &Album<'a>, config: &Config) -> Wanted<'a> {
    let mut out = Wanted::new();
    let options = filename::Options::default();
    for (name, get) in required(album, config) {
        let Some(field) = Field::by_name(name) else {
            continue;
        };
        let lacking = album
            .tracks()
            .filter(|(f, t)| applies(f, name) && empty(get(t)));
        let lacking: Vec<&File> = lacking.map(|(f, _)| f).collect();
        if lacking.is_empty() {
            continue;
        }
        if field == Field::TrackNumber {
            let lacking: BTreeSet<&Path> = lacking.iter().map(|f| f.path.as_path()).collect();
            for (file, n) in numbers(album, &lacking) {
                want(&mut out, file, field, &n.to_string());
            }
            continue;
        }
        let common = match field {
            Field::AlbumArtist => album.artist.clone().or_else(|| {
                (album.kind == Kind::Compilation).then(|| "Various Artists".to_owned())
            }),
            _ if album.kind == Kind::Loose => None,
            Field::Album => album.title.clone(),
            Field::Date | Field::Genre => agreed(album, field),
            _ => None,
        };
        for file in lacking {
            let from_sheet = file.sheet.as_ref().and_then(|s| match field {
                Field::Album => s.album.clone(),
                Field::Artist | Field::AlbumArtist => s.artist.clone(),
                Field::Genre => s.genre.clone(),
                Field::Date => s.date.clone(),
                _ => None,
            });
            let own = match field {
                _ if from_sheet.is_some() => from_sheet,
                Field::Artist | Field::Title => filename::read(&file.path, &options)
                    .and_then(|f| f.get(&field)?.first().cloned())
                    .filter(|v| !v.trim().is_empty()),
                _ => None,
            };
            if let Some(v) = own.or_else(|| common.clone()) {
                want(&mut out, file, field, &v);
            }
        }
    }
    out
}

/// The most frequent spelling for everybody.
fn uniform<'a>(album: &Album<'a>, careful: bool) -> Wanted<'a> {
    let mut out = Wanted::new();
    for field in [Field::Album, Field::AlbumArtist] {
        let values = || album.tracks().filter_map(|(f, t)| Some((f, field.of(t)?)));
        let Some(main) = album::most_common(values().map(|(_, v)| v)) else {
            continue;
        };
        for (file, value) in values() {
            // another title altogether may be a stray track
            if value != main && (!careful || key(value) == key(&main)) {
                want(&mut out, file, field, &main);
            }
        }
    }
    out
}

fn disc_of(file: &File, track: &Track) -> Option<u32> {
    number(track.disc_number.as_deref()).or_else(|| {
        let dir = file.path.parent()?.file_name()?;
        disc_folder(&dir.to_string_lossy())
    })
}

/// All tracks by disc; `None` are those that do not say it.
fn by_disc<'a>(album: &Album<'a>) -> BTreeMap<Option<u32>, Vec<(&'a File, &'a Track)>> {
    let mut out: BTreeMap<Option<u32>, Vec<_>> = BTreeMap::new();
    for (f, t) in album.tracks() {
        out.entry(disc_of(f, t)).or_default().push((f, t));
    }
    out
}

fn discs<'a>(album: &Album<'a>) -> Wanted<'a> {
    let mut out = Wanted::new();
    let mut discs = by_disc(album);
    let Some(unknown) = discs.remove(&None) else {
        return out;
    };
    let numbers = |tracks: &[(&File, &Track)]| -> Option<BTreeSet<u32>> {
        let all = tracks
            .iter()
            .map(|(_, t)| number(t.track_number.as_deref()));
        let all: Vec<u32> = all.collect::<Option<_>>()?;
        let set: BTreeSet<u32> = all.iter().copied().collect();
        (set.len() == all.len()).then_some(set)
    };
    // without different numbers, they may come from several discs
    let Some(own) = numbers(&unknown) else {
        return out;
    };
    let last = discs.keys().flatten().max().copied().unwrap_or(1);
    let fits = |disc: &u32| match discs.get(&Some(*disc)) {
        None => true,
        Some(there) => numbers(there).is_some_and(|n| n.is_disjoint(&own)),
    };
    let mut free = (1..=last.min(99)).filter(fits);
    if let (Some(disc), None) = (free.next(), free.next()) {
        for (file, _) in unknown {
            want(&mut out, file, Field::DiscNumber, &disc.to_string());
        }
    }
    out
}

/// "03 - Title", "3. Title" and "Artist - Album - 03 - Title".
fn number_in_name(path: &Path) -> Option<u32> {
    let name = path.file_stem()?.to_str()?;
    let read = |text: &str| {
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        let ends = text[digits..].starts_with([' ', '.', '-', '_']);
        ((1..=3).contains(&digits) && ends).then(|| text[..digits].parse().ok())?
    };
    let middle = || {
        let parts: Vec<&str> = name.split(" - ").collect();
        let inner = parts.get(1..parts.len().checked_sub(1)?)?;
        let digits =
            |p: &&&str| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
        inner.iter().rev().find(digits)?.parse().ok()
    };
    read(name).or_else(middle).filter(|n| *n > 0)
}

/// Track numbers from the file names, for these files. Only believed if the names of the
/// whole disc have different numbers and agree with the other tags.
fn numbers<'a>(album: &Album<'a>, files: &BTreeSet<&Path>) -> Vec<(&'a File, u32)> {
    let mut out = Vec::new();
    for tracks in by_disc(album).into_values() {
        let named = tracks.iter().map(|(f, _)| number_in_name(&f.path));
        let Some(mut named) = named.collect::<Option<Vec<u32>>>() else {
            continue;
        };
        // "203" is track 3 of disc 2
        let disc = named.first().map_or(0, |n| n / 100);
        if disc > 0 && named.iter().all(|n| n / 100 == disc && n % 100 > 0) {
            named.iter_mut().for_each(|n| *n %= 100);
        }
        let different: BTreeSet<u32> = named.iter().copied().collect();
        let tags = tracks
            .iter()
            .map(|(_, t)| number(t.track_number.as_deref()));
        let tags: Vec<Option<u32>> = tags.collect();
        // a number that several tracks have is wrong anyway
        let once = |n: &Option<u32>| tags.iter().filter(|t| *t == n).count() == 1;
        let mut both = tracks.iter().zip(&named).zip(&tags);
        let agree = both.all(|(((f, _), n), tag)| {
            files.contains(f.path.as_path()) || !once(tag) || *tag == Some(*n)
        });
        if different.len() == named.len() && agree {
            let both = tracks.into_iter().zip(named);
            let ours = both.filter(|((f, _), _)| files.contains(f.path.as_path()));
            out.extend(ours.map(|((f, _), n)| (f, n)));
        }
    }
    out
}

fn duplicates<'a>(album: &Album<'a>) -> Wanted<'a> {
    let mut out = Wanted::new();
    let mut twice = BTreeSet::new();
    for tracks in by_disc(album).into_values() {
        let mut by_number: BTreeMap<u32, Vec<(&File, &Track)>> = BTreeMap::new();
        for (f, t) in tracks {
            if let Some(n) = number(t.track_number.as_deref()) {
                by_number.entry(n).or_default().push((f, t));
            }
        }
        let several = by_number.into_values().filter(|f| f.len() > 1);
        twice.extend(several.flatten().map(|(f, _)| f.path.as_path()));
    }
    for (file, n) in numbers(album, &twice) {
        let old = file.track.as_ref().ok();
        if old.and_then(|t| number(t.track_number.as_deref())) != Some(n) {
            want(&mut out, file, Field::TrackNumber, &n.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::album::group;
    use crate::check::shouting;

    /// "path | artist | album artist | album | track | disc | title"
    fn files(list: &[&str]) -> Vec<File> {
        let file = |line: &&str| {
            let p: Vec<&str> = line.split('|').map(str::trim).collect();
            let get = |i: usize| p.get(i).filter(|v| !v.is_empty()).map(|v| (*v).to_owned());
            File {
                size: 0,
                added: 0,
                uid: 0,
                sheet: None,
                path: p[0].into(),
                track: Ok(Track {
                    artist: get(1),
                    album_artist: get(2),
                    album: get(3),
                    track_number: get(4),
                    disc_number: get(5),
                    title: get(6),
                    ..Track::default()
                }),
            }
        };
        list.iter().map(file).collect()
    }

    fn fixed(rule: &str, careful: bool, list: &[&str]) -> Vec<String> {
        let files = files(list);
        let albums = group(&files);
        assert_eq!(albums.len(), 1);
        let out = wanted(&albums[0], rule, &Config::default(), careful);
        let line = |(f, fields): (&File, Fields)| {
            let v: Vec<String> = fields
                .iter()
                .map(|(f, v)| format!("{}={}", f.name(), v.join("+")))
                .collect();
            format!("{}: {}", f.path.display(), v.join(", "))
        };
        out.into_values().map(line).collect()
    }

    #[test]
    fn missing_tags() {
        let list = [
            "x/01 - One.mp3 | A | | Big | 1 | | One",
            "x/02 - Two.mp3 | A | | | | | ",
            "x/03 - Three.mp3 | A feat. B | | Big | | | Three",
        ];
        assert_eq!(
            fixed("tag-missing", false, &list),
            [
                "x/01 - One.mp3: album artist=A",
                "x/02 - Two.mp3: title=Two, album=Big, album artist=A, track number=2",
                "x/03 - Three.mp3: album artist=A, track number=3",
            ]
        );
        let list = [
            "x/a.mp3 | A | | Mix | 1 | | One",
            "x/b.mp3 | B | | Mix | | | Two",
            "x/c.mp3 | C | | Mix | 3 | | Three",
        ];
        // the names say nothing about the number
        assert_eq!(
            fixed("tag-missing", false, &list),
            ["a", "b", "c"].map(|n| format!("x/{n}.mp3: album artist=Various Artists"))
        );
    }

    #[test]
    fn numbers_only_if_the_names_agree() {
        let list = [
            "x/05 - One.mp3 | A | | Big | 1 | | One",
            "x/06 - Two.mp3 | A | | Big | | | Two",
        ];
        assert!(fixed("tag-missing", false, &list).is_empty());
        let list = [
            "x/A - Big - 01 - One.mp3 | A | | Big | 1 | | One",
            "x/A - Big - 02 - Two.mp3 | A | | Big | 1 | | Two",
        ];
        assert_eq!(
            fixed("track-duplicate", false, &list),
            ["x/A - Big - 02 - Two.mp3: track number=2"]
        );
        let list = [
            "x/201 - One.mp3 | A | | Big | | | One",
            "x/202 - Two.mp3 | A | | Big | | | Two",
        ];
        assert_eq!(fixed("tag-missing", false, &list).len(), 2);
        assert!(fixed("tag-missing", false, &list)[1].ends_with("number=2"));
        assert_eq!(
            number_in_name(Path::new("808 State - Pacific.mp3")),
            Some(808)
        );
        assert_eq!(number_in_name(Path::new("1999.mp3")), None);
    }

    #[test]
    fn disc_numbers() {
        let list = [
            "x/a.mp3 | A | | Big | 1 | | One",
            "x/b.mp3 | A | | Big | 2 | | Two",
            "x/c.mp3 | A | | Big | 1 | 2 | Three",
        ];
        let expected = ["x/a.mp3: disc number=1", "x/b.mp3: disc number=1"];
        assert_eq!(fixed("disc-missing", false, &list), expected);
        // could be disc 1 or 2
        let list = [
            "x/a.mp3 | A | | Big | 2 | | One",
            "x/b.mp3 | A | | Big | 1 | 1 | Two",
            "x/c.mp3 | A | | Big | 1 | 2 | Three",
        ];
        assert!(fixed("disc-missing", false, &list).is_empty());
    }

    #[test]
    fn one_spelling() {
        let list = [
            "x/1.mp3 | A | A | Big | 1 | | One",
            "x/2.mp3 | A | A | Big | 2 | | Two",
            "x/3.mp3 | A | a | big! | 3 | | Three",
            "x/4.mp3 | A | A | Big | 4 | | Four",
            "x/5.mp3 | A | Someone | Big | 5 | | Five",
        ];
        assert_eq!(
            fixed("tag-inconsistent", false, &list),
            [
                "x/3.mp3: album=Big, album artist=A",
                "x/5.mp3: album artist=A"
            ]
        );
        assert_eq!(fixed("tag-inconsistent", true, &list).len(), 1);
    }

    #[test]
    fn capitals() {
        let list = |t: [&str; 3]| t.map(|t| format!("x/{t}.mp3 | A | | Big | | | {t}"));
        let test = |t: [&str; 3]| {
            let list = list(t);
            let files = files(&list.each_ref().map(String::as_str));
            shouting(&group(&files)[0]).is_some()
        };
        assert!(test(["ALL OF THAT", "LOUD MUSIC", "Quiet"]));
        assert!(test(["all of it", "quiet music", "more"]));
        assert!(!test(["All of It", "LOUD", "Quiet"]));
        // names and numbers are no words
        assert!(!test(["DNA", "XTC", "1999"]));
    }

    #[test]
    fn names_without_hidden_characters() {
        for (name, wanted) in [
            ("Top 02\u{f022}2015", Some("Top 02-2015")),
            ("Live\u{f022} Berlin.mp3", Some("Live - Berlin.mp3")),
            ("Why\u{f025}.mp3", Some("Why.mp3")),
            ("\u{f020}Hey\u{f020} \u{f021}.flac", Some("'Hey'.flac")),
            ("Vol. 1\u{f029}", Some("Vol. 1")),
            ("End\u{f028}", Some("End")),
            ("A\u{a0}B\u{200b}.mp3", Some("A B.mp3")),
            ("a\nb.mp3", Some("a b.mp3")),
            ("\u{f025}", Some("_")),
            ("\u{f025}.mp3", Some("_.mp3")),
            ("Bj\u{fffd}rk", None),
            ("Fine - name.mp3", None),
        ] {
            assert_eq!(clean_name(name).as_deref(), wanted, "{name:?}");
        }
        let path = Path::new("x\u{f022}y/CD 1/a\u{f025}.mp3");
        assert_eq!(clean_path(path).unwrap(), Path::new("x-y/CD 1/a.mp3"));
        assert!(clean_path(Path::new("x\u{f022}y/Bj\u{fffd}rk")).is_none());
    }

    #[test]
    fn what_can_be_played_does_not_go_to_the_trash() {
        let file = |path: &str| File {
            path: path.into(),
            track: Err("bad tag".to_owned()),
            size: Default::default(),
            added: Default::default(),
            uid: Default::default(),
            sheet: None,
        };
        let (a, b) = (file("x/plays.mp3"), file("x/broken.mp3"));
        let fine = |p: &Path| p.ends_with("plays.mp3");
        let (plans, left) = to_trash(Path::new("/nowhere"), &[&a, &b], "n", fine);
        let paths: Vec<_> = plans.iter().map(|p| p.path.as_path()).collect();
        assert_eq!(paths, [Path::new("x/broken.mp3")]);
        assert!(left.len() == 1 && left[0].starts_with("x/plays.mp3: the sound is fine"));
    }
}
