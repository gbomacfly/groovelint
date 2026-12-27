//! Single steps that change tags, and groups of them. The file browser, action groups
//! and one-click fixes all use these.

use crate::db::File;
use crate::edit::{self, id3v1, Field, Fields};
use crate::filename;
use crate::i18n::tr;
use crate::journal::{Plan, Values};
use crate::t;
use crate::Track;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Used if a step names no fields. The scan knows them all.
pub const MAIN: [Field; 5] = [
    Field::Artist,
    Field::Title,
    Field::Album,
    Field::AlbumArtist,
    Field::Genre,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// None empty the field.
    Set {
        field: Field,
        #[serde(default)]
        values: Vec<String>,
    },
    Replace {
        #[serde(default)]
        fields: Vec<Field>,
        find: String,
        #[serde(default)]
        with: String,
        #[serde(default)]
        regex: bool,
        #[serde(default)]
        match_case: bool,
        #[serde(default)]
        whole_words: bool,
    },
    Case {
        #[serde(default)]
        fields: Vec<Field>,
        to: Case,
    },
    /// Spaces and HTML entities.
    Clean {
        #[serde(default)]
        fields: Vec<Field>,
    },
    Copy {
        from: Field,
        to: Field,
        #[serde(default)]
        only_empty: bool,
    },
    /// Builds a field from others, such as "<artist> - <title>".
    Compose {
        to: Field,
        pattern: String,
    },
    Number {
        start: usize,
        #[serde(default)]
        per_folder: bool,
        #[serde(default)]
        total: bool,
    },
    Names {
        /// Empty: automatic.
        #[serde(default)]
        pattern: String,
        #[serde(default)]
        overwrite: bool,
        #[serde(default)]
        drop_brackets: bool,
    },
    Id3v1 {
        sync: id3v1::Sync,
    },
    /// Converts ID3v2 to v2.3 or v2.4.
    Id3v2 {
        version: u8,
    },
    /// A load marker for Traktor, on the line of the beat grid nearest to the first tone.
    LoadMarker {
        /// Also where there is one already.
        #[serde(default)]
        replace: bool,
        /// Without a beat grid: on the first tone itself.
        #[serde(default)]
        no_grid: bool,
    },
    /// Old name = new name; the empty name stands for files without a genre.
    Genres {
        map: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Case {
    /// Every Word
    Title,
    /// Only the first
    Sentence,
    Upper,
    Lower,
}

/// Steps with a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub name: String,
    #[serde(default)]
    pub steps: Vec<Step>,
}

/// A step with everything prepared that is the same for all files.
enum Ready<'a> {
    Plain(&'a Step),
    Replace(&'a [Field], Regex, String),
    Compose(Field, Vec<Part>),
    Names(filename::Options),
}

enum Part {
    Text(String),
    Field(Field),
}

fn list(fields: &[Field]) -> &[Field] {
    if fields.is_empty() {
        &MAIN
    } else {
        fields
    }
}

fn names(fields: &[Field]) -> String {
    if fields.is_empty() {
        return t!("the main fields").to_owned();
    }
    let names: Vec<&str> = fields.iter().map(|f| tr(f.name())).collect();
    names.join(", ")
}

impl Step {
    /// For titles and lists.
    pub fn describe(&self) -> String {
        match self {
            Self::Set { field, values } if values.is_empty() => t!("Empty {}", tr(field.name())),
            Self::Set { field, values } => {
                t!("Set {} to “{}”", tr(field.name()), values.join("; "))
            }
            Self::Replace {
                fields, find, with, ..
            } => t!("Replace “{}” with “{}” in {}", find, with, names(fields)),
            Self::Case { fields, to } => {
                let to = match to {
                    Case::Title => t!("Every Word"),
                    Case::Sentence => t!("Only the first"),
                    Case::Upper => t!("UPPER CASE"),
                    Case::Lower => t!("lower case"),
                };
                t!("Write {} as “{}”", names(fields), to)
            }
            Self::Clean { fields } => {
                t!("Clean up spaces and HTML codes in {}", names(fields))
            }
            Self::Copy {
                from,
                to,
                only_empty,
            } => {
                let (from, to) = (tr(from.name()), tr(to.name()));
                match only_empty {
                    true => t!("Copy {} to {} where that is empty", from, to),
                    false => t!("Copy {} to {}", from, to),
                }
            }
            Self::Compose { to, pattern } => t!("Build {} from {}", tr(to.name()), pattern),
            Self::Number { start, .. } => t!("Number tracks from {}", start),
            Self::Names { pattern, .. } if pattern.is_empty() => {
                t!("Tags from file names").to_owned()
            }
            Self::Names { pattern, .. } => t!("Tags from {}", pattern),
            Self::Id3v1 { sync } => sync.describe().to_owned(),
            Self::Id3v2 { version } => t!("Convert to ID3v2.{}", version),
            Self::Genres { map } => t!("Merge {} genres", map.len()),
            Self::LoadMarker { .. } => t!("Load marker for Traktor").to_owned(),
        }
    }

    pub fn check(&self) -> Result<(), String> {
        self.ready().map(drop)
    }

    fn ready(&self) -> Result<Ready<'_>, String> {
        Ok(match self {
            Self::Replace {
                fields,
                find,
                with,
                regex,
                match_case,
                whole_words,
            } => {
                if find.is_empty() {
                    return Err(t!("Enter what to search for.").to_owned());
                }
                let mut text = match regex {
                    true => find.clone(),
                    false => regex::escape(find),
                };
                if *whole_words {
                    // unlike \b, this also works for "ft."
                    text = format!(r"(?:\b{{start-half}}|^)(?:{text})(?:\b{{end-half}}|$)");
                }
                let found = RegexBuilder::new(&text)
                    .case_insensitive(!match_case)
                    .size_limit(1 << 20)
                    .build()
                    .map_err(|e| t!("The search pattern does not work: {}", e))?;
                // "$1" only means something in patterns
                let with = match regex {
                    true => with.clone(),
                    false => with.replace('$', "$$"),
                };
                Ready::Replace(list(fields), found, with)
            }
            Self::Id3v2 { version } if !matches!(version, 3 | 4) => {
                return Err(t!("Tags can be converted to ID3v2.3 or ID3v2.4.").to_owned())
            }
            Self::Copy { from, to, .. } if from == to => {
                return Err(t!("Choose two different fields.").to_owned())
            }
            Self::Compose { to, pattern } => Ready::Compose(*to, parts(pattern)?),
            Self::Names {
                pattern,
                overwrite,
                drop_brackets,
            } => Ready::Names(filename::Options {
                pattern: match pattern.as_str() {
                    "" => None,
                    p => Some(filename::Pattern::parse(p)?),
                },
                overwrite: *overwrite,
                drop_brackets: *drop_brackets,
            }),
            step => Ready::Plain(step),
        })
    }
}

impl Ready<'_> {
    /// Fields it reads or writes. Names are read from the path, so all of theirs.
    fn fields(&self) -> Vec<Field> {
        match self {
            Self::Replace(fields, ..) => fields.to_vec(),
            Self::Compose(to, parts) => {
                let from = parts.iter().filter_map(|p| match p {
                    Part::Field(f) => Some(*f),
                    Part::Text(_) => None,
                });
                from.chain([*to]).collect()
            }
            Self::Names(o) => match &o.pattern {
                Some(p) => p.fields().collect(),
                None => vec![Field::Artist, Field::Title, Field::TrackNumber],
            },
            Self::Plain(step) => match step {
                Step::Set { field, .. } => vec![*field],
                Step::Case { fields, .. } | Step::Clean { fields } => list(fields).to_vec(),
                Step::Copy { from, to, .. } => vec![*from, *to],
                Step::Number { total: true, .. } => vec![Field::TrackNumber, Field::TrackTotal],
                Step::Number { .. } => vec![Field::TrackNumber],
                Step::Genres { .. } => vec![Field::Genre],
                _ => Vec::new(),
            },
        }
    }

    /// `place`: number of the file among those that belong together, and how many.
    fn apply(&self, path: &Path, values: &mut Fields, place: &dyn Fn(bool) -> (usize, usize)) {
        let edit = |values: &mut Fields, fields: &[Field], change: &dyn Fn(&str) -> String| {
            for f in fields {
                if let Some(v) = values.get_mut(f) {
                    let new = v.iter().map(|t| change(t));
                    // two genres may have become the same
                    let mut out: Vec<String> = Vec::new();
                    for text in new.filter(|t| !t.is_empty()) {
                        if !out.contains(&text) {
                            out.push(text);
                        }
                    }
                    *v = out;
                }
            }
        };
        match self {
            Self::Replace(fields, find, with) => edit(values, fields, &|t| {
                let new = find.replace_all(t, with.as_str());
                match new {
                    // removing something often leaves spaces behind
                    std::borrow::Cow::Owned(n) => n.trim().to_owned(),
                    std::borrow::Cow::Borrowed(t) => t.to_owned(),
                }
            }),
            Self::Compose(to, parts) => {
                let mut out = String::new();
                for p in parts {
                    match p {
                        Part::Text(t) => out += t,
                        Part::Field(f) => match values.get(f).filter(|v| !v.is_empty()) {
                            Some(v) => out += &v.join(", "),
                            // half a result would be worse than none
                            None => return,
                        },
                    }
                }
                values.insert(*to, vec![out]);
            }
            Self::Names(o) => {
                for (field, new) in filename::read(path, o).into_iter().flatten() {
                    let old = values.entry(field).or_default();
                    if o.overwrite || old.is_empty() {
                        *old = new;
                    }
                }
            }
            Self::Plain(step) => match step {
                Step::Set { field, values: new } => {
                    values.insert(*field, new.clone());
                }
                Step::Case { fields, to } => edit(values, list(fields), &|t| case(t, *to)),
                Step::Clean { fields } => edit(values, list(fields), &clean),
                Step::Copy {
                    from,
                    to,
                    only_empty,
                } => {
                    let new = values.get(from).cloned().unwrap_or_default();
                    let old = values.entry(*to).or_default();
                    // an empty source would only destroy something
                    if !new.is_empty() && !(*only_empty && !old.is_empty()) {
                        *old = new;
                    }
                }
                Step::Number {
                    start,
                    per_folder,
                    total,
                } => {
                    let (index, count) = place(*per_folder);
                    values.insert(Field::TrackNumber, vec![(start + index).to_string()]);
                    if *total {
                        let last = (start + count).saturating_sub(1);
                        values.insert(Field::TrackTotal, vec![last.to_string()]);
                    }
                }
                Step::Genres { map } => {
                    let genres = values.entry(Field::Genre).or_default();
                    if let Some(new) = crate::genre::merge(genres, map, true) {
                        *genres = new;
                    }
                }
                _ => {}
            },
        }
    }
}

fn parts(pattern: &str) -> Result<Vec<Part>, String> {
    let mut out = Vec::new();
    let mut rest = pattern;
    while let Some(start) = rest.find('<') {
        let end = start
            + rest[start..]
                .find('>')
                .ok_or(t!("A “>” is missing in the pattern."))?;
        if start > 0 {
            out.push(Part::Text(rest[..start].to_owned()));
        }
        let name = &rest[start + 1..end];
        let field = Field::by_name(name).ok_or_else(|| t!("There is no field <{}>.", name))?;
        out.push(Part::Field(field));
        rest = &rest[end + 1..];
    }
    if !rest.is_empty() {
        out.push(Part::Text(rest.to_owned()));
    }
    if !out.iter().any(|p| matches!(p, Part::Field(_))) {
        return Err(t!("The pattern needs at least one field such as <artist>.").to_owned());
    }
    Ok(out)
}

pub fn case(text: &str, to: Case) -> String {
    let first_up = |word: &str| {
        let mut c = word.chars();
        c.next()
            .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
    };
    // "DJ Hell" keeps its capitals, "ALL OF IT" does not
    let shouting = !text.chars().any(char::is_lowercase);
    let base = if shouting {
        text.to_lowercase()
    } else {
        text.to_owned()
    };
    match to {
        Case::Upper => text.to_uppercase(),
        Case::Lower => text.to_lowercase(),
        Case::Sentence => {
            let low = text.to_lowercase();
            let start = low.find(char::is_alphanumeric).unwrap_or(0);
            format!("{}{}", &low[..start], first_up(&low[start..]))
        }
        Case::Title => {
            let mut out = String::new();
            let mut start = true;
            for c in base.chars() {
                if start {
                    out.extend(c.to_uppercase());
                } else {
                    out.push(c);
                }
                start = c.is_whitespace() || "([{-/\"“„&+.".contains(c);
            }
            out
        }
    }
}

/// Removes needless spaces and turns HTML entities into characters.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out += &rest[..start];
        rest = &rest[start..];
        let end = rest.find(';').filter(|end| *end <= 10);
        match end.and_then(|end| Some((end, entity(&rest[1..end])?))) {
            Some((end, c)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out += rest;
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn entity(name: &str) -> Option<char> {
    if let Some(n) = name.strip_prefix('#') {
        let code = match n.strip_prefix(['x', 'X']) {
            Some(h) => u32::from_str_radix(h, 16).ok()?,
            None => n.parse().ok()?,
        };
        return char::from_u32(code).filter(|c| !c.is_control());
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "auml" => 'ä',
        "ouml" => 'ö',
        "uuml" => 'ü',
        "Auml" => 'Ä',
        "Ouml" => 'Ö',
        "Uuml" => 'Ü',
        "szlig" => 'ß',
        "eacute" => 'é',
        "egrave" => 'è',
        "aacute" => 'á',
        "agrave" => 'à',
        "ccedil" => 'ç',
        "ntilde" => 'ñ',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        _ => return None,
    })
}

/// Whether the scan knows all of these fields.
fn known(file: &File, fields: &[Field]) -> bool {
    let several = |f: &Field| matches!(f, Field::Artist | Field::AlbumArtist);
    let one = |t: &Track| !(t.several && fields.iter().any(several));
    file.track.as_ref().is_ok_and(one) && fields.iter().all(|f| f.scanned())
}

/// The present values, from the scan if it knows all of these fields.
pub fn current(library: &Path, file: &File, fields: &[Field]) -> Result<Fields, String> {
    match &file.track {
        Ok(track) if known(file, fields) => {
            let values = |f: Field| -> Vec<String> {
                let v = f.of(track).into_iter().flat_map(|v| v.split('\0'));
                v.map(str::to_owned).collect()
            };
            Ok(fields.iter().map(|f| (*f, values(*f))).collect())
        }
        _ => edit::read(&library.join(&file.path), fields.iter().copied()),
    }
}

/// Changes for a preview, and why files were left out.
pub type Planned = (Vec<Plan>, Vec<String>);

/// All steps one after the other on every file, as one change per file.
pub fn plan(files: &[(&Path, &File)], steps: &[Step]) -> Result<Planned, String> {
    let ready: Vec<Ready<'_>> = steps.iter().map(Step::ready).collect::<Result<_, _>>()?;
    let mut fields: BTreeSet<Field> = ready.iter().flat_map(Ready::fields).collect();
    let sync = steps.iter().rev().find_map(|s| match s {
        Step::Id3v1 { sync } => Some(*sync),
        _ => None,
    });
    if sync.is_some() {
        fields.extend(id3v1::FIELDS);
    }
    let fields: Vec<Field> = fields.into_iter().collect();
    let version = steps.iter().rev().find_map(|s| match s {
        Step::Id3v2 { version } => Some(*version),
        _ => None,
    });
    let load = steps.iter().rev().find_map(|s| match s {
        Step::LoadMarker { replace, no_grid } => Some((*replace, *no_grid)),
        _ => None,
    });
    let only = |test: fn(&Step) -> bool| steps.iter().all(test);
    let only_load = only(|s| matches!(s, Step::LoadMarker { .. }));
    let only_sync = only(|s| {
        matches!(
            s,
            Step::Id3v1 { .. } | Step::Id3v2 { .. } | Step::LoadMarker { .. }
        )
    });
    let only_version = only(|s| matches!(s, Step::Id3v2 { .. } | Step::LoadMarker { .. }));

    // the place of each file in its folder and in the whole list
    let mut folders: BTreeMap<(&Path, Option<&Path>), usize> = BTreeMap::new();
    let mut places = Vec::new();
    for (library, f) in files {
        let n = folders.entry((library, f.path.parent())).or_default();
        places.push(*n);
        *n += 1;
    }

    let mut plans = Vec::new();
    let mut left_out = Vec::new();
    for (i, (library, f)) in files.iter().enumerate() {
        let name = f.path.to_string_lossy();
        if !edit::supported(&f.path) {
            left_out.push(format!(
                "{}: {}",
                name,
                t!("this file type cannot be changed yet")
            ));
            continue;
        }
        let mp3 = edit::is_mp3(&f.path);
        if only_sync && !edit::has_id3v2(&f.path) {
            continue;
        }
        // first, because groovelint does not change anything else in v2.2
        let found = version.and(edit::id3v2_version(&library.join(&f.path)));
        if let (Some(old), Some(new)) = (found.filter(|v| Some(*v) != version), version) {
            let value = |id3v2| Values::Version { id3v2, head: None };
            plans.push(Plan {
                library: library.to_path_buf(),
                path: PathBuf::from(&f.path),
                before: value(old),
                after: value(new),
            });
        }
        if let Some((replace, no_grid)) = load.filter(|_| edit::has_id3v2(&f.path)) {
            match crate::traktor::plan(library, &f.path, replace, no_grid) {
                Ok(p) => plans.extend(p),
                // among other steps, a file that Traktor does not know is no news
                Err(e) if only_load => left_out.push(format!("{name}: {e}")),
                Err(_) => {}
            }
        }
        if only_version || (only_sync && !mp3) {
            continue;
        }
        let before = match current(library, f, &fields) {
            Ok(b) => b,
            Err(e) => {
                left_out.push(format!("{name}: {e}"));
                continue;
            }
        };
        let place = |per_folder: bool| match per_folder {
            true => (places[i], folders[&(*library, f.path.parent())]),
            false => (i, files.len()),
        };
        if let [Ready::Names(o)] = ready.as_slice() {
            if filename::read(&f.path, o).is_none() {
                left_out.push(t!("{}: the name does not fit the pattern", name));
                continue;
            }
        }
        let run = |before: &Fields| {
            let mut after = before.clone();
            for step in &ready {
                step.apply(&f.path, &mut after, &place);
            }
            after
        };
        let mut before = before;
        let mut after = run(&before);
        // the scan only keeps the first of several artists, so what is going to change
        // is read from the file itself
        if before != after && known(f, &fields) {
            // unreadable by now: applying will notice it and say so
            if let Ok(b) = edit::read(&library.join(&f.path), fields.iter().copied()) {
                before = b;
                after = run(&before);
            }
        }
        let values = match sync.filter(|_| mp3) {
            Some(sync) => match id3v1::plan(&library.join(&f.path), &before, after, sync) {
                Ok(v) => v,
                Err(e) => {
                    left_out.push(format!("{name}: {e}"));
                    continue;
                }
            },
            None => tags(&before, after),
        };
        if let Some((before, after)) = values {
            plans.push(Plan {
                library: library.to_path_buf(),
                path: PathBuf::from(&f.path),
                before,
                after,
            });
        }
    }
    Ok((plans, left_out))
}

/// Only what differs.
fn tags(before: &Fields, mut after: Fields) -> Option<(Values, Values)> {
    after.retain(|field, new| before.get(field) != Some(new));
    if after.is_empty() {
        return None;
    }
    let old = |f: &Field| before.get(f).cloned().unwrap_or_default();
    let before: Fields = after.keys().map(|f| (*f, old(f))).collect();
    Some((Values::Tags(before), Values::Tags(after)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;

    fn file(path: &str, artist: &str, title: &str, genre: &str) -> File {
        let text = |t: &str| (!t.is_empty()).then(|| t.to_owned());
        File {
            size: 0,
            added: 0,
            uid: 0,
            sheet: None,
            path: path.into(),
            track: Ok(Track {
                artist: text(artist),
                title: text(title),
                genre: text(genre),
                ..Track::default()
            }),
        }
    }

    /// Runs the steps on one file and lists what would change.
    fn run(f: &File, steps: &[Step]) -> Vec<String> {
        let (plans, _) = plan(&[(Path::new("/m"), f)], steps).unwrap();
        let all = plans.into_iter().flat_map(|p| match p.after {
            Values::Tags(t) => t,
            _ => panic!(),
        });
        all.map(|(f, v)| format!("{}={}", f.name(), v.join("|")))
            .collect()
    }

    fn replace(find: &str, with: &str) -> Step {
        Step::Replace {
            fields: Vec::new(),
            find: find.to_owned(),
            with: with.to_owned(),
            regex: false,
            match_case: false,
            whole_words: false,
        }
    }

    #[test]
    fn replacing() {
        let f = file(
            "a.mp3",
            "A Ft. B",
            "Left $1 (Original Mix)",
            "Tech House\0Techno",
        );
        assert_eq!(run(&f, &[replace("ft.", "feat.")]), ["artist=A feat. B"]);
        assert_eq!(run(&f, &[replace("(original mix)", "")]), ["title=Left $1"]);
        assert_eq!(
            run(&f, &[replace("$1", "$2")]),
            ["title=Left $2 (Original Mix)"]
        );
        assert_eq!(
            run(&f, &[replace("Tech House", "Techno")]),
            ["genre=Techno"]
        );
        assert!(run(&f, &[replace("nothing", "x")]).is_empty());
        let words = |find: &str| Step::Replace {
            fields: vec![Field::Artist, Field::Title],
            find: find.to_owned(),
            with: "X".to_owned(),
            regex: false,
            match_case: false,
            whole_words: true,
        };
        // not the "ft" in "Left"
        assert_eq!(run(&f, &[words("ft.")]), ["artist=A X B"]);
        assert!(run(&f, &[words("eft")]).is_empty());
        let pattern = Step::Replace {
            fields: vec![Field::Title],
            find: r"^(\w+) .*$".to_owned(),
            with: "$1!".to_owned(),
            regex: true,
            match_case: true,
            whole_words: false,
        };
        assert_eq!(run(&f, &[pattern]), ["title=Left!"]);
        assert!(replace("", "x").check().is_err());
    }

    #[test]
    fn upper_and_lower_case() {
        let t = |s| case(s, Case::Title);
        assert_eq!(t("DJ hell - my definition"), "DJ Hell - My Definition");
        assert_eq!(t("DON'T STOP (THE MUSIC)"), "Don't Stop (The Music)");
        assert_eq!(t("über den wolken"), "Über Den Wolken");
        assert_eq!(case("(LIVE) in BERLIN", Case::Sentence), "(Live) in berlin");
        assert_eq!(case("Straße", Case::Upper), "STRASSE");
        assert_eq!(case("", Case::Title), "");
    }

    #[test]
    fn cleaning() {
        assert_eq!(clean("  Simon &amp; Garfunkel\u{a0} "), "Simon & Garfunkel");
        assert_eq!(
            clean("R&B; &#39;x&#x27; &unknown; & &#0; ä&"),
            "R&B; 'x' &unknown; & &#0; ä&"
        );
        assert_eq!(clean("&uuml;&ä"), "ü&ä");
    }

    #[test]
    fn steps_build_on_each_other() {
        let f = file("x/03 - Avoure - AURA.mp3", "", "", "");
        let steps = [
            Step::Names {
                pattern: String::new(),
                overwrite: false,
                drop_brackets: false,
            },
            Step::Case {
                fields: vec![Field::Title],
                to: Case::Title,
            },
            Step::Copy {
                from: Field::Artist,
                to: Field::AlbumArtist,
                only_empty: true,
            },
            Step::Compose {
                to: Field::Album,
                pattern: "<artist>: <title>".to_owned(),
            },
        ];
        let wanted = [
            "artist=Avoure",
            "title=Aura",
            "album=Avoure: Aura",
            "album artist=Avoure",
            "track number=3",
        ];
        assert_eq!(run(&f, &steps), wanted);
        let missing = Step::Compose {
            to: Field::Album,
            pattern: "<artist>".to_owned(),
        };
        assert!(run(&f, &[missing]).is_empty());
        for bad in ["", "abc", "<nothing>", "<artist"] {
            assert!(parts(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn numbering_by_folder() {
        let files: Vec<File> = ["a/1.mp3", "a/2.mp3", "b/1.mp3"]
            .map(|p| file(p, "", "", ""))
            .into();
        let files: Vec<(&Path, &File)> = files.iter().map(|f| (Path::new("/m"), f)).collect();
        let number = |per_folder| {
            let step = Step::Number {
                start: 1,
                per_folder,
                total: true,
            };
            let (plans, _) = plan(&files, &[step]).unwrap();
            let one = |p: Plan| match p.after {
                Values::Tags(t) => {
                    format!("{}/{}", t[&Field::TrackNumber][0], t[&Field::TrackTotal][0])
                }
                _ => panic!(),
            };
            plans.into_iter().map(one).collect::<Vec<_>>()
        };
        assert_eq!(number(true), ["1/2", "2/2", "1/1"]);
        assert_eq!(number(false), ["1/3", "2/3", "3/3"]);
    }
}
