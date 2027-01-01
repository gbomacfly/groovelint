//! Where files belong according to their tags. Only plans, `apply` moves.

pub mod lists;
mod template;

pub use template::{name, Template, Token};

use crate::album::{self, disc_folder, key, Album, Kind};
use crate::db::File;
use crate::journal::{Plan, Values};
use crate::{is_audio, Track};
use crate::{n, t};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

/// Without any total, fewer tracks than this are no album.
const SMALLEST_ALBUM: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sort {
    pub album: String,
    pub multidisc: String,
    pub compilation: String,
    pub single: String,
    /// From this share on, it is an album; below, its files count as single tracks.
    pub album_from_percent: u8,
    /// Report files that are elsewhere (rule `path-wrong`).
    pub check: bool,
    /// Move new files to their places as soon as they are complete.
    pub new_files: bool,
    /// Move files at once if they belong elsewhere after a change of their tags.
    pub after_changes: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self::preset("genre").expect("exists")
    }
}

/// Name, title, and what it is good for.
pub const PRESETS: [(&str, &str, &str); 4] = [
    (
        "genre",
        n!("Genre first"),
        n!("For DJs: genre, artist, album"),
    ),
    (
        "artist",
        n!("Artist first"),
        n!("For Jellyfin, Navidrome, Kodi and most others"),
    ),
    (
        "plex",
        "Plex",
        n!("All discs in one folder, 301 is track 1 of disc 3"),
    ),
    ("lidarr", "Lidarr", n!("Like Lidarr with its usual names")),
];

impl Sort {
    pub fn preset(name: &str) -> Option<Self> {
        let new = |album: &str, multidisc: &str, compilation: &str, single: &str| Self {
            album: album.to_owned(),
            multidisc: multidisc.to_owned(),
            compilation: compilation.to_owned(),
            single: single.to_owned(),
            album_from_percent: 50,
            check: false,
            new_files: false,
            after_changes: false,
        };
        Some(match name {
            "genre" => new(
                "<genre>/<album artist>/<album>[ (<year>)]/<track> - <title>",
                "<genre>/<album artist>/<album>[ (<year>)]/CD <disc>/<track> - <title>",
                "<genre>/Various Artists/<album>[ (<year>)]/[<disc>-]<track> - <artist> - <title>",
                "<genre>/<artist>/<artist> - <title>",
            ),
            "artist" => new(
                "<album artist>/<album>[ (<year>)]/<track> - <title>",
                "<album artist>/<album>[ (<year>)]/Disc <disc>/<track> - <title>",
                "Various Artists/<album>[ (<year>)]/[<disc>-]<track> - <artist> - <title>",
                "<artist>/Singles/<artist> - <title>",
            ),
            "plex" => new(
                "<album artist>/<album>/<track> - <title>",
                "<album artist>/<album>/<disc><track> - <title>",
                "Various Artists/<album>/[<disc>]<track> - <artist> - <title>",
                "<artist>/Singles/<artist> - <title>",
            ),
            "lidarr" => new(
                "<album artist>/<album>[ (<year>)]/<album artist> - <album> - <track> - <title>",
                "<album artist>/<album>[ (<year>)]/CD <disc>/<album artist> - <album> - <track> - <title>",
                "Various Artists/<album>[ (<year>)]/[<disc>-]<track> - <artist> - <title>",
                "<artist>/Singles/<artist> - <title>",
            ),
            _ => return None,
        })
    }

    fn templates(&self) -> Result<Templates, String> {
        let one = |name: &str, text: &str| {
            Template::parse(text).map_err(|e| t!("Template for {}: {}", name, e))
        };
        Ok(Templates {
            album: one("albums", &self.album)?,
            multidisc: one(t!("several discs"), &self.multidisc)?,
            compilation: one("compilations", &self.compilation)?,
            single: one(t!("single tracks"), &self.single)?,
        })
    }

    pub fn check(&self) -> Result<(), String> {
        self.templates().map(drop)
    }

    /// What the four templates make of an example.
    pub fn examples(&self) -> Result<[String; 4], String> {
        let t = self.templates()?;
        let fill = |t: &Template, disc: Option<&str>, album_artist: &str| {
            let value = |token: Token| {
                let text = match token {
                    Token::Genre => "Techno",
                    Token::AlbumArtist => album_artist,
                    Token::Artist => "Avoure",
                    Token::Letter => "A",
                    Token::Album => "Aura",
                    Token::Title => "Morning Sun",
                    Token::Year => "2021",
                    Token::Date => "2021-05-17",
                    Token::Track => "03",
                    Token::Disc => disc?,
                };
                Some(text.to_owned())
            };
            t.fill(value)
                .map_or_else(|e| e, |parts| parts.join("/") + ".mp3")
        };
        Ok([
            fill(&t.album, None, "Avoure"),
            fill(&t.multidisc, Some("2"), "Avoure"),
            fill(&t.compilation, None, "Various Artists"),
            fill(&t.single, None, "Avoure"),
        ])
    }
}

struct Templates {
    album: Template,
    multidisc: Template,
    compilation: Template,
    single: Template,
}

/// Where a file belongs, or why it has to stay.
pub type Place = Result<PathBuf, String>;

fn lower(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn number(text: Option<&str>) -> Option<u32> {
    text?.trim().parse().ok()
}

/// From the tag or, without one, from a folder such as "CD 2".
fn disc_of(file: &File, track: &Track) -> Option<String> {
    let folder = || {
        let dir = file.path.parent()?.file_name()?;
        disc_folder(&dir.to_string_lossy()).map(|n| n.to_string())
    };
    // "CD1.flac" with "CD1.cue"
    let name = || {
        file.sheet.as_ref()?;
        let name = file.path.file_stem()?.to_string_lossy();
        disc_folder(&name).map(|n| n.to_string())
    };
    track.disc_number.clone().or_else(folder).or_else(name)
}

/// "3" becomes "03"; vinyl sides such as "A1" stay.
fn padded(text: Option<&str>, width: usize) -> Option<String> {
    let text = text?;
    Some(match text.trim().parse::<u32>() {
        Ok(0) => return None,
        Ok(n) => format!("{n:0width$}"),
        Err(_) => text.to_owned(),
    })
}

/// Tags of an album that decide about the folder. They have to be the same for all of
/// its files, or the album would fall apart.
struct Common {
    genre: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    date: Option<String>,
    /// Digits of the track numbers.
    width: usize,
}

fn first_genre(t: &Track) -> Option<&str> {
    let genre = t.genre.as_deref()?;
    genre.split('\0').find(|g| !g.trim().is_empty())
}

fn year(date: &str) -> Option<String> {
    let year = date.get(..4)?;
    year.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| year.to_owned())
}

impl Common {
    fn of(a: &Album<'_>) -> Self {
        let tracks: Vec<&Track> = a.tracks().map(|(_, t)| t).collect();
        let most = |get: fn(&Track) -> Option<&str>| {
            album::most_common(tracks.iter().filter_map(|t| get(t)))
        };
        let longest = tracks
            .iter()
            .filter_map(|t| number(t.track_number.as_deref()));
        Self {
            genre: most(first_genre),
            artist: a
                .artist
                .clone()
                .or_else(|| (a.kind == Kind::Compilation).then(|| "Various Artists".to_owned())),
            album: a.title.clone(),
            date: most(|t| t.date.as_deref()),
            width: if longest.max() > Some(99) { 3 } else { 2 },
        }
    }

    fn single(t: &Track) -> Self {
        let own = |v: &Option<String>| v.clone();
        Self {
            genre: first_genre(t).map(str::to_owned),
            artist: own(&t.album_artist).or_else(|| own(&t.artist)),
            album: own(&t.album),
            date: own(&t.date),
            width: 2,
        }
    }

    fn fill(&self, template: &Template, file: &File, t: &Track) -> Place {
        let value = |token: Token| match token {
            Token::Genre => self.genre.clone(),
            Token::AlbumArtist => self.artist.clone(),
            Token::Artist => t.artist.clone(),
            Token::Letter => {
                let first = self
                    .artist
                    .as_deref()?
                    .chars()
                    .find(|c| c.is_alphanumeric());
                Some(match first {
                    Some(c) if c.is_alphabetic() => c.to_uppercase().collect(),
                    _ => "#".to_owned(),
                })
            }
            Token::Album => self.album.clone(),
            Token::Title => t.title.clone(),
            Token::Year => year(self.date.as_deref()?),
            Token::Date => self.date.clone(),
            Token::Track => padded(t.track_number.as_deref(), self.width),
            Token::Disc => padded(t.disc_number.as_deref(), 1),
        };
        let mut parts = template.fill(value)?;
        if let (Some(name), Some(e)) = (parts.last_mut(), file.path.extension()) {
            *name = format!("{name}.{}", e.to_string_lossy().to_lowercase());
        }
        Ok(parts.iter().collect())
    }
}

impl Common {
    /// An album in one file: in the folder of the album, with the name of the album.
    fn image(&self, template: &Template, file: &File, mut t: Track) -> Place {
        const NAME: &str = "[<album artist> - ]<title>[ (CD <disc>)]";
        t.title.clone_from(&self.album);
        let name = Template::parse(NAME)?;
        let name = self.fill(&name, file, &t)?;
        // only the folders matter now
        t.artist = t.artist.or_else(|| self.artist.clone());
        t.track_number = Some("1".to_owned());
        Ok(self.fill(template, file, &t)?.with_file_name(name))
    }
}

/// How much of the album is there, in percent.
fn share(a: &Album<'_>) -> usize {
    if a.files.iter().any(|f| f.sheet.is_some()) {
        return 100;
    }
    let mut discs: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    let mut count = 0;
    for (_, t) in a.tracks() {
        count += 1;
        let disc = discs
            .entry(number(t.disc_number.as_deref()).unwrap_or(1))
            .or_default();
        disc.0 = disc.0.max(number(t.track_total.as_deref()).unwrap_or(0));
        disc.1 = disc.1.max(number(t.track_number.as_deref()).unwrap_or(0));
    }
    let known = discs.values().any(|(total, _)| *total > 0);
    if !known && count < SMALLEST_ALBUM {
        return 0;
    }
    let expected: u32 = discs.values().map(|(total, last)| total.max(last)).sum();
    match expected as usize {
        0 => 100,
        n => count * 100 / n,
    }
}

/// Every file with its place. Files outside of `folder` stay where they are.
struct Places<'a> {
    files: Vec<(&'a File, Place)>,
    /// Index of the album in which each file is; `None` for single tracks.
    albums: Vec<Option<usize>>,
}

fn places<'a>(files: &'a [File], sort: &Sort) -> Result<Places<'a>, String> {
    let templates = sort.templates()?;
    let mut out = Places {
        files: Vec::with_capacity(files.len()),
        albums: Vec::with_capacity(files.len()),
    };
    for (i, a) in album::group(files).iter().enumerate() {
        let single = a.kind == Kind::Loose || share(a) < usize::from(sort.album_from_percent);
        let discs: BTreeSet<Option<u32>> = a
            .tracks()
            .map(|(f, t)| number(disc_of(f, t).as_deref()))
            .collect();
        let several = discs.len() > 1 || discs.iter().any(|d| *d > Some(1));
        let common = Common::of(a);
        let title = a.title.as_deref().map(key);
        for file in &a.files {
            let place = match &file.track {
                Err(e) => Err(t!("cannot be read: {}", e)),
                Ok(t) if single => Common::single(t).fill(&templates.single, file, t),
                Ok(t) if t.album.as_deref().map(key) != title => Err(match &t.album {
                    None => t!("no album").to_owned(),
                    Some(_) => t!("another album than the rest of the folder").to_owned(),
                }),
                Ok(t) => {
                    let template = match a.kind {
                        Kind::Compilation => &templates.compilation,
                        _ if several => &templates.multidisc,
                        _ => &templates.album,
                    };
                    // one disc needs no number, even if the tag has one
                    let mut t = t.clone();
                    t.disc_number = match several {
                        true => disc_of(file, &t),
                        false => None,
                    };
                    match file.sheet {
                        Some(_) => common.image(template, file, t),
                        None => common.fill(template, file, &t),
                    }
                }
            };
            out.files.push((file, place));
            out.albums.push((!single).then_some(i));
        }
    }
    out.same_spelling();
    Ok(out)
}

impl Places<'_> {
    /// "techno" and "Techno" become one folder: the more frequent one.
    fn same_spelling(&mut self) {
        let mut names: HashMap<String, BTreeMap<String, usize>> = HashMap::new();
        let folders = |p: &Path| -> Vec<String> {
            let dir = p.parent().unwrap_or(Path::new(""));
            let names = dir.iter().map(|c| c.to_string_lossy().into_owned());
            names.collect()
        };
        let key = |parts: &[String]| parts.join("/").to_lowercase();
        for (_, place) in &self.files {
            let Ok(p) = place else { continue };
            let parts = folders(p);
            for i in 0..parts.len() {
                let spellings = names.entry(key(&parts[..=i])).or_default();
                *spellings.entry(parts[i].clone()).or_default() += 1;
            }
        }
        names.retain(|_, s| s.len() > 1);
        if names.is_empty() {
            return;
        }
        for (_, place) in &mut self.files {
            let Ok(p) = place else { continue };
            let parts = folders(p);
            let mut new = PathBuf::new();
            for i in 0..parts.len() {
                let best = names.get(&key(&parts[..=i])).and_then(|s| {
                    let most = s.values().max()?;
                    s.iter().find(|(_, n)| *n == most).map(|(name, _)| name)
                });
                new.push(best.unwrap_or(&parts[i]));
            }
            new.push(p.file_name().unwrap_or_default());
            *p = new;
        }
    }

    /// A single new track of an album that is in its place already belongs there, even
    /// if it has come in another folder.
    fn join_albums(
        &mut self,
        files: &[File],
        sort: &Sort,
        new: &HashSet<PathBuf>,
    ) -> Result<(), String> {
        let names = |t: &Track| -> Vec<(String, String)> {
            let Some(title) = t.album.as_deref().map(key).filter(|k| !k.is_empty()) else {
                return Vec::new();
            };
            let artists = [&t.album_artist, &t.artist].into_iter().flatten();
            artists.map(|a| (title.clone(), key(a))).collect()
        };
        let mut late: Vec<(usize, &Track)> = Vec::new();
        let mut folders: HashMap<(String, String), BTreeSet<&Path>> = HashMap::new();
        for (i, (f, _)) in self.files.iter().enumerate() {
            let Ok(t) = &f.track else { continue };
            if new.contains(&f.path) {
                if self.albums[i].is_none() {
                    late.push((i, t));
                }
            } else if self.albums[i].is_some() && f.sheet.is_none() {
                let folder = f.path.parent().unwrap_or(Path::new(""));
                for name in names(t) {
                    folders.entry(name).or_default().insert(folder);
                }
            }
        }
        // as if they were there already
        let mut joined: HashMap<PathBuf, usize> = HashMap::new();
        let mut all: Vec<File> = Vec::new();
        for (i, t) in late {
            let found = names(t).into_iter().find_map(|n| folders.get(&n));
            // on several discs, the tag says to which one it belongs
            let Some(folder) = found.and_then(BTreeSet::first) else {
                continue;
            };
            let path = &self.files[i].0.path;
            let ending = path.extension().unwrap_or_default().to_string_lossy();
            let there = folder.join(format!("\u{1}{i}.{ending}"));
            if all.is_empty() {
                all = files.to_vec();
            }
            if let Some(f) = all.iter_mut().find(|f| f.path == *path) {
                f.path.clone_from(&there);
                joined.insert(there, i);
            }
        }
        if joined.is_empty() {
            return Ok(());
        }
        let then = places(&all, sort)?;
        let mut disturbed: HashSet<usize> = HashSet::new();
        for i in 0..then.files.len() {
            if let (Some(a), true) = (then.albums[i], then.moves(i)) {
                if !joined.contains_key(&then.files[i].0.path) {
                    disturbed.insert(a);
                }
            }
        }
        for ((f, place), album) in then.files.into_iter().zip(then.albums) {
            let i = joined.get(&f.path).copied();
            if let (Some(i), Some(a)) = (i, album) {
                self.files[i].1 = match disturbed.contains(&a) {
                    false => place,
                    true => Err(t!("the rest of its album is not in the right place").to_owned()),
                };
            }
        }
        Ok(())
    }

    fn stay(&mut self, i: usize, why: String) {
        self.files[i].1 = Err(why);
    }

    fn moves(&self, i: usize) -> bool {
        let (f, place) = &self.files[i];
        place.as_ref().is_ok_and(|p| *p != f.path)
    }

    /// Two copies of an album must not end up mixed in one folder. The one that is
    /// already there, or the first, wins.
    fn one_copy(&mut self) {
        let mut order: Vec<usize> = (0..self.files.len())
            .filter(|i| self.albums[*i].is_some())
            .collect();
        order.sort_by_key(|i| (self.moves(*i), *i));
        let mut taken: HashMap<String, usize> = HashMap::new();
        let mut losers: BTreeMap<usize, PathBuf> = BTreeMap::new();
        for i in order {
            let (Ok(p), Some(album)) = (&self.files[i].1, self.albums[i]) else {
                continue;
            };
            let first = *taken.entry(lower(&p.with_extension(""))).or_insert(album);
            if first != album {
                let folder = p.parent().unwrap_or(p).to_path_buf();
                losers.insert(album, folder);
            }
        }
        for i in 0..self.files.len() {
            let folder = self.albums[i].and_then(|a| losers.get(&a));
            if let (Some(folder), true) = (folder, self.moves(i)) {
                let text = t!("another copy of this album belongs in {}", folder.display());
                self.stay(i, text);
            }
        }
    }

    /// An album moves as a whole or not at all.
    fn together(&mut self) {
        let mut stuck: HashMap<usize, String> = HashMap::new();
        for ((file, place), album) in self.files.iter().zip(&self.albums) {
            if let (Err(why), Some(a)) = (place, album) {
                let name = file.path.file_name().unwrap_or_default().to_string_lossy();
                stuck.entry(*a).or_insert_with(|| match why.as_str() {
                    "" => t!("another part of this album is somewhere else").to_owned(),
                    why => t!(
                        "the album stays together, and {} cannot move: {}",
                        name,
                        why
                    ),
                });
            }
        }
        for i in 0..self.files.len() {
            let why = self.albums[i].and_then(|a| stuck.get(&a));
            if let (Some(why), true) = (why, self.moves(i)) {
                self.stay(i, why.clone());
            }
        }
    }

    /// Nothing may be overwritten: files that stay keep their place, and of several
    /// with the same place only one gets it.
    fn no_collisions(&mut self) {
        loop {
            self.together();
            let mut taken: HashMap<String, usize> = HashMap::new();
            for (i, (f, _)) in self.files.iter().enumerate() {
                if !self.moves(i) {
                    taken.insert(lower(&f.path), i);
                }
            }
            let mut lost = Vec::new();
            for i in 0..self.files.len() {
                let Ok(p) = &self.files[i].1 else { continue };
                if self.moves(i) && *taken.entry(lower(p)).or_insert(i) != i {
                    lost.push((i, t!("there would be two files named {}", p.display())));
                }
            }
            if lost.is_empty() {
                lost = self.circles();
            }
            if lost.is_empty() {
                return;
            }
            for (i, why) in lost {
                self.stay(i, why);
            }
        }
    }

    /// Files that wait for each other's place.
    fn circles(&self) -> Vec<(usize, String)> {
        let next = self.blockers();
        let mut state = vec![0u8; self.files.len()];
        let mut out = Vec::new();
        for start in 0..self.files.len() {
            let mut way = Vec::new();
            let mut at = Some(start);
            while let Some(i) = at.filter(|i| state[*i] == 0) {
                state[i] = 1;
                way.push(i);
                at = next.get(&i).copied();
            }
            if let Some(end) = at.filter(|i| state[*i] == 1) {
                let from = way.iter().position(|i| *i == end).unwrap_or(0);
                let why = t!("files would have to swap their names");
                out.extend(way[from..].iter().map(|i| (*i, why.to_owned())));
            }
            for i in way {
                state[i] = 2;
            }
        }
        out
    }

    /// Which file has to go before another can take its place.
    fn blockers(&self) -> HashMap<usize, usize> {
        let mut at: HashMap<String, usize> = HashMap::new();
        for (i, (f, _)) in self.files.iter().enumerate() {
            at.insert(lower(&f.path), i);
        }
        let moving = (0..self.files.len()).filter(|i| self.moves(*i));
        moving
            .filter_map(|i| {
                let place = self.files[i].1.as_ref().ok()?;
                let other = *at.get(&lower(place))?;
                (other != i).then_some((i, other))
            })
            .collect()
    }

    /// All moves, each after the one that makes room for it.
    fn in_order(&self) -> Vec<usize> {
        let before = self.blockers();
        let mut done = vec![false; self.files.len()];
        let mut out = Vec::new();
        for i in (0..self.files.len()).filter(|i| self.moves(*i)) {
            let mut way = vec![i];
            while let Some(b) = way.last().and_then(|l| before.get(l)) {
                way.push(*b);
            }
            for i in way.into_iter().rev() {
                if !std::mem::replace(&mut done[i], true) {
                    out.push(i);
                }
            }
        }
        out
    }
}

/// Where each file belongs, or why there is no place. For copies, which can get other
/// names if two would be the same.
pub fn wanted(files: &[File], sort: &Sort) -> Result<HashMap<PathBuf, Place>, String> {
    let places = places(files, sort)?.files.into_iter();
    Ok(places.map(|(f, place)| (f.path.clone(), place)).collect())
}

/// Files that are not where they belong, with their right place. Reads no files.
pub fn misplaced(files: &[File], sort: &Sort) -> HashMap<PathBuf, PathBuf> {
    let Ok(mut p) = places(files, sort) else {
        return HashMap::new();
    };
    p.one_copy();
    p.no_collisions();
    let moving = (0..p.files.len()).filter(|i| p.moves(*i));
    let pair = |i: usize| Some((p.files[i].0.path.clone(), p.files[i].1.clone().ok()?));
    moving.filter_map(pair).collect()
}

#[derive(Debug, Default)]
pub struct Sorted {
    /// In the order in which they have to be carried out.
    pub plans: Vec<Plan>,
    /// Files that stay, and why.
    pub left_out: Vec<(PathBuf, String)>,
}

/// Which files are to be sorted.
#[derive(Debug, Clone, Copy)]
pub enum Which<'a> {
    Below(&'a Path),
    /// Only these.
    New(&'a HashSet<PathBuf>),
    /// These, and the rest of their albums.
    Changed(&'a HashSet<PathBuf>),
}

/// Plans to bring files to their places, with everything that belongs to them. `files`
/// are all files of the library.
pub fn plan(
    library: &Path,
    files: &[File],
    sort: &Sort,
    which: Which<'_>,
) -> Result<Sorted, String> {
    plan_but(library, files, sort, which, |_| false)
}

/// `fixed`: files that must stay where they are.
pub fn plan_but(
    library: &Path,
    files: &[File],
    sort: &Sort,
    which: Which<'_>,
    fixed: impl Fn(&Path) -> bool,
) -> Result<Sorted, String> {
    let mut p = places(files, sort)?;
    if let Which::New(some) = which {
        p.join_albums(files, sort, some)?;
    }
    let albums: HashSet<usize> = match which {
        Which::Changed(some) => {
            let all = p.files.iter().zip(&p.albums);
            let some = all.filter(|((f, _), _)| some.contains(&f.path));
            some.filter_map(|(_, album)| *album).collect()
        }
        _ => HashSet::new(),
    };
    // the rest keeps its place, silently
    let mut outside = HashSet::new();
    for i in 0..p.files.len() {
        let path = &p.files[i].0.path;
        let chosen = match which {
            Which::Below(folder) => path.starts_with(folder),
            Which::New(some) => some.contains(path),
            Which::Changed(some) => {
                some.contains(path) || p.albums[i].is_some_and(|a| albums.contains(&a))
            }
        };
        if !chosen {
            outside.insert(i);
            // what is in its place already does not keep the rest of the album away
            if p.moves(i) {
                p.stay(i, String::new());
            }
        } else if p.moves(i) && fixed(&p.files[i].0.path) {
            let why = t!("another program manages this folder, see Other programs");
            p.stay(i, why.to_owned());
        }
    }
    p.one_copy();
    p.no_collisions();
    let mut out = Sorted::default();
    for (i, (f, place)) in p.files.iter().enumerate() {
        if let (Err(why), false) = (place, outside.contains(&i)) {
            out.left_out.push((f.path.clone(), why.clone()));
        }
    }
    let audio: Vec<(PathBuf, PathBuf)> = p
        .in_order()
        .into_iter()
        .filter_map(|i| Some((p.files[i].0.path.clone(), p.files[i].1.clone().ok()?)))
        .collect();
    let mut moves = audio.clone();
    let map: HashMap<&Path, &Path> = audio
        .iter()
        .map(|(a, b)| (a.as_path(), b.as_path()))
        .collect();
    moves.extend(companions(library, files, &map));
    out.plans = place_plans(library, &moves);
    Ok(out)
}

/// Plans to move files to places that are known already, with everything that belongs to
/// them. What would land on something else stays.
pub fn relocate(library: &Path, files: &[File], mut moves: Vec<(PathBuf, PathBuf)>) -> Vec<Plan> {
    let mut taken: HashSet<String> = files.iter().map(|f| lower(&f.path)).collect();
    moves.retain(|(from, to)| {
        // "rock.mp3" can become "Rock.mp3", also on a drive to which both are the same
        let same = lower(from) == lower(to);
        let free = same || library.join(to).symlink_metadata().is_err();
        from != to && to.to_str().is_some() && free && (taken.insert(lower(to)) || same)
    });
    let map: HashMap<&Path, &Path> = moves
        .iter()
        .map(|(a, b)| (a.as_path(), b.as_path()))
        .collect();
    let more = companions(library, files, &map);
    moves.extend(more);
    place_plans(library, &moves)
}

/// Patterns for names of files, for choosing.
pub const NAMES: [&str; 6] = [
    "[<disc>-]<track> - <title>",
    "[<disc>-]<track> - <artist> - <title>",
    "<artist> - <title>",
    "[<disc>-]<track>-<title>",
    "<title>",
    "<album artist> - <album> - [<disc>-]<track> - <title>",
];

/// New names for `some` of the files from their tags; they stay in their folders. `kept`:
/// what must keep its name.
pub fn rename(
    library: &Path,
    files: &[File],
    some: &HashSet<PathBuf>,
    pattern: &str,
    kept: impl Fn(&Path) -> bool,
) -> Result<(Vec<Plan>, Vec<String>), String> {
    if pattern.contains('/') {
        return Err(t!("A name has no “/”. To move files, use the page “Sort”.").to_owned());
    }
    let template = Template::parse(pattern)?;
    let mut moves = Vec::new();
    let mut left_out = Vec::new();
    for a in &album::group(files) {
        if !a.files.iter().any(|f| some.contains(&f.path)) {
            continue;
        }
        let discs: BTreeSet<Option<u32>> = a
            .tracks()
            .map(|(f, t)| number(disc_of(f, t).as_deref()))
            .collect();
        let several = discs.len() > 1 || discs.iter().any(|d| *d > Some(1));
        let common = Common::of(a);
        for f in a.files.iter().filter(|f| some.contains(&f.path)) {
            let mut leave = |why: &str| {
                left_out.push(format!("{}: {why}", f.path.display()));
            };
            if kept(&f.path) {
                leave(t!("this folder stays as it is, see the settings"));
                continue;
            }
            let mut t = match &f.track {
                Ok(t) => t.clone(),
                Err(e) => {
                    leave(&t!("cannot be read: {}", e));
                    continue;
                }
            };
            t.disc_number = match several {
                true => disc_of(f, &t),
                false => None,
            };
            let new = match a.kind {
                Kind::Loose => Common::single(&t).fill(&template, f, &t),
                _ => common.fill(&template, f, &t),
            };
            match new {
                Ok(name) => moves.push((f.path.clone(), f.path.with_file_name(name))),
                Err(e) => leave(&e),
            }
        }
    }
    moves.retain(|(from, to)| from != to);
    let plans = relocate(library, files, moves.clone());
    let planned: BTreeSet<&Path> = plans.iter().map(|p| p.path.as_path()).collect();
    for (from, to) in moves.iter().filter(|(f, _)| !planned.contains(f.as_path())) {
        left_out.push(format!(
            "{}: {}",
            from.display(),
            t!("there is already {}", to.display())
        ));
    }
    Ok((plans, left_out))
}

/// Another name for one file, as typed, without its ending. What belongs to it comes along.
pub fn rename_one(
    library: &Path,
    files: &[File],
    file: &Path,
    typed: &str,
) -> Result<(PathBuf, Vec<Plan>), String> {
    let typed = typed.trim();
    if typed.contains('/') {
        return Err(t!("A name has no “/”. To move files, use the page “Sort”.").to_owned());
    }
    let mut new = name(typed).ok_or(t!("Enter a name."))?;
    if let Some(e) = file.extension() {
        new = format!("{new}.{}", e.to_string_lossy());
    }
    let to = file.with_file_name(new);
    if to == file {
        return Err(t!("The file has this name already.").to_owned());
    }
    let plans = relocate(library, files, vec![(file.to_path_buf(), to.clone())]);
    if plans.is_empty() {
        return Err(t!("there is already {}", to.display()));
    }
    Ok((to, plans))
}

/// Another path for a folder within the music folder, as typed. All that is in it comes
/// along.
pub fn rename_folder(
    library: &Path,
    files: &[File],
    folder: &Path,
    typed: &str,
) -> Result<(PathBuf, Vec<Plan>), String> {
    let parts = typed.trim().trim_matches('/').split('/');
    // "." and ".." would become ordinary names
    let part = |p: &str| name(p).filter(|_| !matches!(p.trim(), "." | ".."));
    let to: Option<PathBuf> = parts.map(part).collect();
    let to = to.ok_or(t!("Enter a name."))?;
    if to == folder {
        return Err(t!("The folder has this name already.").to_owned());
    }
    if to.starts_with(folder) {
        return Err(t!("A folder cannot move into itself.").to_owned());
    }
    // other ways to write it are the same on some drives
    if lower(&to) != lower(folder) && library.join(&to).symlink_metadata().is_ok() {
        return Err(t!("there is already {}", to.display()));
    }
    let moves = files.iter().filter_map(|f| {
        let inside = f.path.strip_prefix(folder).ok()?;
        Some((f.path.clone(), to.join(inside)))
    });
    let moves: Vec<_> = moves.collect();
    let count = moves.len();
    let plans = relocate(library, files, moves);
    if count == 0 || plans.len() < count {
        return Err(t!("This folder cannot be renamed.").to_owned());
    }
    Ok((to, plans))
}

fn place_plans(library: &Path, moves: &[(PathBuf, PathBuf)]) -> Vec<Plan> {
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let plan = |(from, to): &(PathBuf, PathBuf)| Plan {
        library: library.to_path_buf(),
        path: from.clone(),
        before: Values::Place {
            place: text(from),
            instead: None,
        },
        after: Values::Place {
            place: text(to),
            instead: None,
        },
    };
    moves.iter().map(plan).collect()
}

/// Covers, lyrics, booklets: everything next to the music that has to come along.
fn companions(
    library: &Path,
    files: &[File],
    moves: &HashMap<&Path, &Path>,
) -> Vec<(PathBuf, PathBuf)> {
    let parent = |p: &Path| p.parent().unwrap_or(Path::new("")).to_path_buf();
    // to which folder the music of each folder goes, if it is only one
    let mut goes: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
    for f in files {
        let to = moves.get(f.path.as_path()).copied().unwrap_or(&f.path);
        goes.entry(parent(&f.path)).or_default().insert(parent(to));
    }
    let mut target: BTreeMap<PathBuf, Option<PathBuf>> = BTreeMap::new();
    let mut discs: BTreeMap<PathBuf, Vec<Option<PathBuf>>> = BTreeMap::new();
    for (dir, to) in &goes {
        let one = (to.len() == 1).then(|| to.iter().next().cloned()).flatten();
        let name = dir.file_name().map(OsStr::to_string_lossy);
        if name.is_some_and(|n| disc_folder(&n).is_some()) {
            discs.entry(parent(dir)).or_default().push(one.clone());
        }
        target.insert(dir.clone(), one);
    }
    // the folder above the discs holds the cover and the booklet
    for (dir, to) in discs {
        if target.contains_key(&dir) {
            continue;
        }
        let same: BTreeSet<&PathBuf> = to.iter().flatten().collect();
        let above: BTreeSet<PathBuf> = to.iter().flatten().map(|t| parent(t)).collect();
        let one = match (to.iter().all(Option::is_some), same.len(), above.len()) {
            // a single disc says nothing about where the album is
            (true, 1, _) if to.len() > 1 => same.first().map(|p| (*p).clone()),
            (true, _, 1) => above.first().cloned(),
            _ => None,
        };
        target.insert(dir, one);
    }
    let mut out: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut leaving: HashSet<PathBuf> = moves.keys().map(|p| p.to_path_buf()).collect();
    let mut taken: HashSet<String> = moves.values().map(|p| lower(p)).collect();
    let mut by_folder: HashMap<&Path, Vec<(&Path, &Path)>> = HashMap::new();
    for (from, to) in moves {
        let dir = from.parent().unwrap_or(Path::new(""));
        by_folder.entry(dir).or_default().push((from, to));
    }
    // a cue sheet gets the name of its file
    for (f, s) in files.iter().filter_map(|f| Some((f, f.sheet.as_ref()?))) {
        let Some(to) = moves.get(f.path.as_path()) else {
            continue;
        };
        let to = to.with_extension("cue");
        let free = library.join(&to).symlink_metadata().is_err();
        let there = library.join(&s.path).symlink_metadata().is_ok();
        if free && there && s.path.to_str().is_some() && taken.insert(lower(&to)) {
            leaving.insert(s.path.clone());
            out.push((s.path.clone(), to));
        }
    }
    let sheets: HashSet<PathBuf> = out.iter().map(|(from, _)| from.clone()).collect();
    for (dir, to) in &target {
        // the music folder itself is no album
        let to = to
            .as_ref()
            .filter(|t| *t != dir && !dir.as_os_str().is_empty());
        let stems = by_folder.get(dir.as_path()).map_or(&[][..], Vec::as_slice);
        if to.is_none() && stems.is_empty() {
            continue;
        }
        let mut add = |from: PathBuf, to: PathBuf| {
            // the journal keeps places as text
            if to.to_str().is_none() {
                return;
            }
            let blocked = library.join(&to).symlink_metadata().is_ok() && !leaving.contains(&to);
            if from != to && !blocked && taken.insert(lower(&to)) {
                leaving.insert(from.clone());
                out.push((from, to));
            }
        };
        for (name, kind) in list(&library.join(dir)) {
            let path = dir.join(&name);
            if sheets.contains(&path) {
                continue;
            }
            if kind.is_file() && !is_audio(&path) {
                match (beside(&name, stems), to) {
                    (Some(new), _) => add(path, new),
                    (None, Some(t)) => add(path, t.join(&name)),
                    _ => {}
                }
            } else if let (true, Some(t)) = (kind.is_dir(), to) {
                let Some(below) = without_music(&library.join(&path)) else {
                    continue;
                };
                for f in below {
                    add(path.join(&f), t.join(&name).join(&f));
                }
            }
        }
    }
    out
}

/// Names and types, without hidden files and links.
fn list(dir: &Path) -> Vec<(std::ffi::OsString, fs::FileType)> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut out: Vec<_> = entries
        .filter_map(|e| Some((e.file_name(), e.file_type().ok()?)))
        .filter(|(name, _)| !name.to_string_lossy().starts_with('.'))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// "01 - Aura.de.lrc" follows "01 - Aura.mp3".
pub(crate) fn beside(name: &OsStr, stems: &[(&Path, &Path)]) -> Option<PathBuf> {
    let name = name.to_str()?;
    stems.iter().find_map(|(from, to)| {
        let rest = name.strip_prefix(from.file_stem()?.to_str()?)?;
        let stem = to.file_stem()?.to_str()?;
        rest.starts_with('.')
            .then(|| to.with_file_name(format!("{stem}{rest}")))
    })
}

/// All files of a folder such as "Scans"; `None` if it holds music.
fn without_music(dir: &Path) -> Option<Vec<PathBuf>> {
    let mut out = Vec::new();
    for e in walkdir::WalkDir::new(dir).max_depth(8) {
        let e = e.ok()?;
        if e.file_type().is_file() {
            if is_audio(e.path()) {
                return None;
            }
            out.push(e.path().strip_prefix(dir).ok()?.to_path_buf());
        }
    }
    out.sort();
    Some(out)
}

#[cfg(test)]
mod tests;
