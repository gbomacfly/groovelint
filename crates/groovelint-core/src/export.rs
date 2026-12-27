//! Copies music to another drive: with its own folders and names, smaller covers and
//! playlists. The music itself is only read. In the target, only files that have been
//! put there before are ever replaced or removed.

use crate::cover::for_tags;
use crate::db::{Browse, Db, File, Group, Library};
use crate::edit::{self, Field, Fields};
use crate::playlist::auto::Automatic;
use crate::playlist::{self, Entry, Format, Place, Playlist};
use crate::sort::{self, Sort, Template};
use crate::walk::Stamp;
use crate::{cue, embedded_cover};
use crate::{n, t};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Folder for playlists in the target.
const LISTS: &str = "Playlists";
/// Remembers what has been put into the target.
const MANIFEST: &str = ".groovelint-export.json";
/// How often the list is saved while copying. It can have many megabytes.
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// Files without the tags for a template.
const OTHERS: &str = "Other";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    All,
    Playlist,
    Smart,
    Genre,
    Artist,
    AlbumArtist,
    Album,
    Year,
    Folder,
    Search,
}

impl Kind {
    pub const ALL: [(Self, &'static str); 10] = [
        (Self::All, n!("Everything")),
        (Self::Playlist, "Playlists"),
        (Self::Smart, n!("Smart playlists")),
        (Self::Genre, n!("Genres")),
        (Self::Artist, n!("Artists")),
        (Self::AlbumArtist, n!("Album artists")),
        (Self::Album, n!("Albums")),
        (Self::Year, n!("Years")),
        (Self::Folder, n!("Folders")),
        (Self::Search, n!("Search")),
    ];

    fn group(self) -> Option<Group> {
        Some(match self {
            Self::Genre => Group::Genre,
            Self::Artist => Group::Artist,
            Self::AlbumArtist => Group::AlbumArtist,
            Self::Album => Group::Album,
            Self::Year => Group::Year,
            _ => return None,
        })
    }
}

/// Which files are meant. Playlists are "library:path".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pick {
    pub kind: Kind,
    pub values: Vec<String>,
}

pub type Picked = Vec<(i64, File)>;

/// The smart playlists there are, and the time in seconds since 1970.
#[derive(Debug, Clone, Copy, Default)]
pub struct Smart<'a> {
    pub lists: &'a [Automatic],
    pub now: i64,
}

impl Smart<'_> {
    fn files(&self, name: &str, db: &Db, libraries: &[Library]) -> Result<Picked, String> {
        let list = self.lists.iter().find(|a| a.name == name);
        let list =
            list.ok_or_else(|| t!("the smart playlist {} is unknown", format!("{name:?}")))?;
        smart_files(list, db, libraries, self.now)
    }
}

/// What a smart playlist has in all music folders together.
pub fn smart_files(
    list: &Automatic,
    db: &Db,
    libraries: &[Library],
    now: i64,
) -> Result<Picked, String> {
    let mut all: Picked = Vec::new();
    for l in libraries {
        let files = db.files(l.id).map_err(|e| e.to_string())?;
        all.extend(files.into_iter().map(|f| (l.id, f)));
    }
    Ok(list.choose(all, |(_, f)| f, now))
}

impl Pick {
    /// The files in their order, each once.
    pub fn files(
        &self,
        db: &Db,
        libraries: &[Library],
        smart: &Smart<'_>,
    ) -> Result<Picked, String> {
        let text = |e: crate::db::Error| e.to_string();
        let mut out: Picked = Vec::new();
        let browse = |b: Browse| {
            let b = Browse {
                limit: i64::MAX as usize,
                ..b
            };
            db.browse(&b).map(|found| found.files).map_err(text)
        };
        if self.kind == Kind::All {
            return browse(Browse::default());
        }
        for value in &self.values {
            if let Some(group) = self.kind.group() {
                let value = Some((group, value.clone()));
                out.extend(browse(Browse {
                    value,
                    ..Browse::default()
                })?);
            } else if self.kind == Kind::Smart {
                out.extend(smart.files(value, db, libraries)?);
            } else if self.kind == Kind::Search {
                let search = value.clone();
                out.extend(browse(Browse {
                    search,
                    ..Browse::default()
                })?);
            } else if self.kind == Kind::Folder {
                for l in libraries {
                    out.extend(browse(Browse {
                        folder: Some((l.id, PathBuf::from(value.trim_matches('/')))),
                        subfolders: true,
                        ..Browse::default()
                    })?);
                }
            } else {
                let (library, path) = named_list(value, libraries)?;
                let list = playlist::read(&library.path, path);
                let list = list.map_err(|e| format!("{}: {e}", path.display()))?;
                let folder = path.parent().unwrap_or(Path::new(""));
                for e in &list.entries {
                    if let Place::Library(p) = e.place(&library.path, folder) {
                        let file = db.file(library.id, &p).map_err(text)?;
                        out.extend(file.map(|f| (library.id, f)));
                    }
                }
            }
        }
        let mut seen = HashSet::new();
        out.retain(|(l, f)| seen.insert((*l, f.path.clone())));
        Ok(out)
    }
}

/// "library:path"
pub fn named_list<'l, 'n>(
    name: &'n str,
    libraries: &'l [Library],
) -> Result<(&'l Library, &'n Path), String> {
    let unknown = || t!("the playlist {} is unknown", format!("{name:?}"));
    let (id, path) = name.split_once(':').ok_or_else(unknown)?;
    let library = libraries.iter().find(|l| l.id.to_string() == id);
    let path = Path::new(path);
    let inside = path.components().all(|c| matches!(c, Component::Normal(_)));
    let good = library.filter(|_| inside && Format::of(path).is_some());
    Ok((good.ok_or_else(unknown)?, path))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    /// Where to, as a full path.
    pub folder: String,
    pub what: Pick,
    /// Empty: the folders of the library.
    pub template: String,
    /// Only plain letters in names, for old car radios.
    pub ascii: bool,
    /// Longest name in characters; 0: no limit.
    pub longest: usize,
    /// Embedded covers have at most this side; 0: they stay as they are.
    pub cover: u32,
    /// Version of ID3v2; 0: it stays.
    pub id3v2: u8,
    /// Only these endings; empty: all.
    pub types: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playlists: Option<Format>,
    /// Remove what no longer belongs there.
    pub delete: bool,
    /// For DJ software: a copy keeps its place and name for good, and what other
    /// programs have written into it.
    pub keep: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: String::new(),
            folder: String::new(),
            what: Pick::default(),
            template: String::new(),
            ascii: false,
            longest: 0,
            cover: 0,
            id3v2: 0,
            types: Vec::new(),
            playlists: Some(Format::M3u8),
            delete: false,
            keep: false,
        }
    }
}

/// Name, title, and what it is good for.
pub const PRESETS: [(&str, &str, &str); 3] = [
    (
        "dj",
        n!("DJ software"),
        n!("Traktor, rekordbox, Serato: folders by genre, copies keep their place and cue points"),
    ),
    (
        "usb",
        n!("USB stick"),
        n!("Players and TVs: folders by artist, covers up to 800 pixels"),
    ),
    (
        "car",
        n!("Car radio"),
        n!("Plain letters, short names, small covers, ID3v2.3, no FLAC"),
    ),
];

impl Profile {
    pub fn preset(name: &str) -> Option<Self> {
        let new = Self::default();
        Some(match name {
            "dj" => Self {
                template: "<genre>/<album artist>/[<album>/][<track> - ]<artist> - <title>"
                    .to_owned(),
                keep: true,
                ..new
            },
            "usb" => Self {
                template: "<album artist>/[<album>/][<track> - ]<title>".to_owned(),
                cover: 800,
                ..new
            },
            "car" => Self {
                template: "<album artist>/[<album>/][<track> - ]<title>".to_owned(),
                ascii: true,
                longest: 60,
                cover: 300,
                id3v2: 3,
                types: ["mp3", "m4a", "aac", "wav"].map(str::to_owned).to_vec(),
                playlists: Some(Format::M3u),
                ..new
            },
            _ => return None,
        })
    }

    pub fn check(&self) -> Result<(), String> {
        let fail = |e: &str| Err(t!("export {}: {}", format!("{:?}", self.name), e));
        if sort::name(&self.name).is_none_or(|n| n == "_") {
            return Err(t!("an export needs a name").to_owned());
        }
        let folder = Path::new(&self.folder);
        let inside = |c: Component<'_>| matches!(c, Component::Normal(_) | Component::RootDir);
        if !folder.is_absolute() || folder.parent().is_none() || !folder.components().all(inside) {
            return fail(t!("the target needs a full path, such as /export/usb"));
        }
        if self.what.kind != Kind::All && self.what.values.is_empty() {
            return fail(t!("choose what to copy"));
        }
        if !self.template.is_empty() {
            Template::parse(&self.template)
                .map_err(|e| t!("export {}: {}", format!("{:?}", self.name), e))?;
        }
        if !matches!(self.id3v2, 0 | 3 | 4) {
            return fail(t!("tags can be converted to ID3v2.3 or ID3v2.4"));
        }
        if self.longest != 0 && self.longest < 12 {
            return fail(t!("names need room for at least 12 characters"));
        }
        Ok(())
    }

    /// Everything that changes how a copy looks.
    fn look(&self) -> String {
        format!("cover {}, id3v2 {}", self.cover, self.id3v2)
    }

    fn part(&self, text: &str) -> String {
        let text = match self.ascii {
            true => ascii(text),
            false => text.to_owned(),
        };
        let mut name = sort::name(&text).unwrap_or_else(|| "_".to_owned());
        if self.longest > 0 && name.chars().count() > self.longest {
            name = name.chars().take(self.longest).collect();
            name = name.trim_end_matches([' ', '.']).to_owned();
        }
        name
    }

    /// The name for the target. The ending does not count as a part of it.
    fn clean(&self, path: &Path) -> PathBuf {
        let folders = path.parent().unwrap_or(Path::new(""));
        let mut out: PathBuf = folders
            .iter()
            .map(|c| self.part(&c.to_string_lossy()))
            .collect();
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut limited = self.clone();
        let ending = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if self.longest > 0 {
            limited.longest = self.longest - (ending.len() + 1).min(self.longest / 2);
        }
        out.push(format!("{}.{ending}", limited.part(&stem)));
        out
    }
}

/// "Größe" becomes "Groesse", "Ж" becomes "Zh".
fn ascii(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            'ä' => out += "ae",
            'ö' => out += "oe",
            'ü' => out += "ue",
            'Ä' => out += "Ae",
            'Ö' => out += "Oe",
            'Ü' => out += "Ue",
            'ß' => out += "ss",
            c => out += deunicode::deunicode_char(c).unwrap_or("_"),
        }
    }
    out
}

/// What is known about a file in the target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Known {
    source: String,
    size: i64,
    mtime: i64,
    look: String,
    /// Size of the copy; 0 while it is being written.
    copy: u64,
    /// Of the file in the database.
    #[serde(default, skip_serializing_if = "is_zero")]
    uid: i64,
    /// Another program has written into the copy.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    touched: bool,
    /// Short hashes of the tags and the cover that have been copied.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tags: Vec<u32>,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

impl Known {
    /// The source is as it was at the last time.
    fn is_current(&self, new: &Self) -> bool {
        (self.size, self.mtime, &self.look) == (new.size, new.mtime, &new.look)
    }

    /// Whether the copy is still as it was written. Not every drive can store the exact
    /// time; then it counts as changed, which is only slower.
    fn is_untouched(&self, copy: &fs::Metadata) -> bool {
        let time = copy.mtime() * 1_000_000_000 + copy.mtime_nsec();
        let near = time.abs_diff(self.mtime) <= 2_000_000_000;
        !self.touched && copy.len() == self.copy && near
    }
}

/// By the name of the export.
type Manifest = BTreeMap<String, BTreeMap<String, Known>>;

fn manifest(folder: &Path) -> Result<Manifest, String> {
    match fs::read(folder.join(MANIFEST)) {
        Ok(data) => serde_json::from_slice(&data)
            .map_err(|e| t!("{} in the target is damaged: {}", MANIFEST, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Manifest::new()),
        Err(e) => Err(t!("reading the target: {}", e)),
    }
}

fn save_manifest(folder: &Path, all: &Manifest) -> Result<(), String> {
    let data = serde_json::to_vec(all).map_err(|e| e.to_string())?;
    put(folder, Path::new(MANIFEST), &data).map_err(|e| t!("writing to the target: {}", e))
}

/// Writes a small file in one step.
fn put(folder: &Path, path: &Path, data: &[u8]) -> io::Result<()> {
    let to = folder.join(path);
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = beside(&to);
    let write = || {
        let mut f = fs::File::create(&temp)?;
        f.write_all(data)?;
        f.sync_all()?;
        fs::rename(&temp, &to)
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

fn beside(path: &Path) -> PathBuf {
    path.with_file_name(".groovelint-new")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub library: PathBuf,
    /// Relative to the music folder.
    pub from: PathBuf,
    /// Relative to the target.
    pub to: PathBuf,
    pub bytes: u64,
    /// There is an older copy.
    pub changed: bool,
    /// What has been copied before, if other programs have changed the copy since. Then
    /// only new tags are written into it.
    update: Option<Known>,
    /// For files without a cover of their own.
    cover: Option<PathBuf>,
    known: Known,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub copies: Vec<Copy>,
    /// Copies that are up to date.
    pub same: usize,
    pub remove: Vec<PathBuf>,
    /// Copies of files that are no longer chosen or gone. They stay.
    pub left: Vec<PathBuf>,
    /// Copies that stay where they are although they would go elsewhere now.
    pub kept: usize,
    /// Space the copies need in addition, and what is free, in bytes.
    pub more: u64,
    pub space: Option<u64>,
    /// Files that cannot be copied, or not to where they should, and why.
    pub notes: Vec<(PathBuf, String)>,
    pub lists: Vec<(PathBuf, Vec<u8>)>,
    manifest: Manifest,
}

impl Copy {
    /// Only tags and cover of the copy are changed.
    pub fn is_update(&self) -> bool {
        self.update.is_some()
    }
}

impl Plan {
    /// Whether there is not enough space on the target.
    pub fn is_too_much(&self) -> bool {
        self.space.is_some_and(|s| s < self.more)
    }

    pub fn bytes(&self) -> u64 {
        self.copies.iter().map(|c| c.bytes).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.copies.is_empty() && self.remove.is_empty() && self.lists.is_empty()
    }
}

/// Whether the target can be used. It has to be there: a drive that is not mounted must
/// not fill the disk of the server instead.
pub fn target(profile: &Profile, libraries: &[Library]) -> Result<PathBuf, String> {
    let folder = PathBuf::from(&profile.folder);
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let above = folder.parent().unwrap_or(&folder);
    if !folder.is_dir() && (above.parent().is_none() || !above.is_dir()) {
        return Err(t!(
            "{} is not there. Is the drive mounted, and in Docker the folder as a volume?",
            folder.display()
        ));
    }
    let full = match folder.is_dir() {
        true => real(&folder),
        false => real(above).join(folder.file_name().unwrap_or_default()),
    };
    for l in libraries {
        let music = real(&l.path);
        if full.starts_with(&music) || music.starts_with(&full) {
            return Err(t!("the target must not be in a music folder, or contain one").to_owned());
        }
    }
    Ok(folder)
}

/// Where the copies of files are, even if the files have been moved since.
fn known_places(
    db: &Db,
    libraries: &[Library],
    files: &Picked,
    own: &BTreeMap<String, Known>,
) -> Result<HashMap<(i64, PathBuf), String>, String> {
    let ending = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase());
    let mut everywhere: HashSet<i64> = HashSet::new();
    let mut paths: HashSet<String> = HashSet::new();
    let mut roots: HashMap<i64, &Path> = HashMap::new();
    let full = |root: &Path, p: &Path| root.join(p).to_string_lossy().into_owned();
    for l in libraries {
        roots.insert(l.id, &l.path);
        for f in db.files(l.id).map_err(|e| e.to_string())? {
            everywhere.insert(f.uid);
            paths.insert(full(&l.path, &f.path));
        }
    }
    let mut by_uid: HashMap<i64, &String> = HashMap::new();
    let mut by_source: HashMap<&str, &String> = HashMap::new();
    let mut by_stamp: HashMap<(i64, i64), Option<&String>> = HashMap::new();
    for (name, k) in own {
        if k.source.is_empty() {
            continue; // a playlist
        }
        if k.uid != 0 && everywhere.contains(&k.uid) {
            by_uid.insert(k.uid, name);
            continue;
        }
        // an older list, or a new database
        by_source.insert(&k.source, name);
        if !paths.contains(&k.source) {
            let same = by_stamp.entry((k.size, k.mtime)).or_insert(Some(name));
            // two with the same time and size: nobody knows which is which
            same.take_if(|n| *n != name);
        }
    }
    let mut out = HashMap::new();
    let mut used: HashSet<String> = HashSet::new();
    let mut add = |id: i64, f: &File, name: Option<&&String>| -> bool {
        let Some(name) = name.filter(|n| ending(Path::new(n)) == ending(&f.path)) else {
            return false;
        };
        let new = used.insert((*name).clone());
        if new {
            out.insert((id, f.path.clone()), (*name).clone());
        }
        new
    };
    for (id, f) in files {
        if add(*id, f, by_uid.get(&f.uid)) {
            continue;
        }
        let Some(root) = roots.get(id) else { continue };
        let source = full(root, &f.path);
        if add(*id, f, by_source.get(source.as_str())) || by_stamp.is_empty() {
            continue;
        }
        if let Ok(s) = Stamp::of(&root.join(&f.path)) {
            let name = by_stamp.get(&(s.size, s.mtime_ns));
            add(*id, f, name.and_then(Option::as_ref));
        }
    }
    Ok(out)
}

/// What there is to do. `lists`: all known playlist files, as library and path.
pub fn plan(
    db: &Db,
    libraries: &[Library],
    profile: &Profile,
    lists: &[(i64, PathBuf)],
    smart: &Smart<'_>,
) -> Result<Plan, String> {
    profile.check()?;
    let folder = target(profile, libraries)?;
    let mut out = Plan {
        manifest: manifest(&folder)?,
        ..Plan::default()
    };
    let mut files = profile.what.files(db, libraries, smart)?;
    if files.is_empty() {
        return Err(t!("nothing fits, so there is nothing to copy").to_owned());
    }
    let types: Vec<String> = profile.types.iter().map(|t| t.to_lowercase()).collect();
    let ending = |p: &Path| {
        p.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    };
    let all = files.len();
    files.retain(|(_, f)| types.is_empty() || types.contains(&ending(&f.path)));
    if files.len() < all {
        let text = t!("{} files of other types are left out", all - files.len());
        out.notes.push((PathBuf::new(), text));
    }

    let mut own = out.manifest.remove(&profile.name).unwrap_or_default();
    let mut placed: HashMap<(i64, PathBuf), String> = HashMap::new();
    if profile.keep {
        placed = known_places(db, libraries, &files, &own)?;
        // a place is free again when both the file and its copy are gone
        let used: HashSet<&String> = placed.values().collect();
        own.retain(|name, _| used.contains(name) || folder.join(name).exists());
    }
    let foreign: HashSet<String> = out
        .manifest
        .iter()
        .filter(|(name, _)| **name != profile.name)
        .flat_map(|(_, files)| files.keys().map(|k| k.to_lowercase()))
        .collect();
    // names that differ only in upper and lower case are the same on USB sticks
    let mut taken: HashSet<String> = match profile.keep {
        true => {
            let music = own.iter().filter(|(_, k)| !k.source.is_empty());
            music.map(|(name, _)| name.to_lowercase()).collect()
        }
        false => HashSet::new(),
    };
    let mut went: HashMap<(i64, PathBuf), PathBuf> = HashMap::new();
    for library in libraries {
        if !files.iter().any(|(l, _)| *l == library.id) {
            continue;
        }
        let text = |e: crate::db::Error| e.to_string();
        // albums can only be recognised as a whole
        let places = match profile.template.is_empty() {
            true => HashMap::new(),
            false => {
                let t = &profile.template;
                let sort = Sort {
                    album: t.clone(),
                    multidisc: t.clone(),
                    compilation: t.clone(),
                    single: t.clone(),
                    album_from_percent: 0,
                    ..Sort::default()
                };
                sort::wanted(&db.files(library.id).map_err(text)?, &sort)?
            }
        };
        let covers: HashMap<PathBuf, PathBuf> = match profile.cover {
            0 => HashMap::new(),
            _ => {
                let all = db.covers(library.id).map_err(text)?;
                let mut all: Vec<_> = all.into_iter().map(|c| (c.pixels, c.path)).collect();
                all.sort();
                let parent = |p: &Path| p.parent().unwrap_or(Path::new("")).to_path_buf();
                all.into_iter().map(|(_, p)| (parent(&p), p)).collect()
            }
        };
        for (_, f) in files.iter().filter(|(l, _)| *l == library.id) {
            let old = placed.get(&(library.id, f.path.clone()));
            let place = match places.get(&f.path) {
                _ if profile.template.is_empty() => f.path.clone(),
                Some(Ok(p)) => p.clone(),
                other => {
                    let why = match other {
                        Some(Err(e)) => e.clone(),
                        _ => "unknown".to_owned(),
                    };
                    if old.is_none() {
                        let text = t!("goes to “{}”: {}", OTHERS, why);
                        out.notes.push((f.path.clone(), text));
                    }
                    Path::new(OTHERS).join(f.path.file_name().unwrap_or_default())
                }
            };
            let clean = profile.clean(&place);
            let to = match old {
                Some(name) => {
                    out.kept += usize::from(!is_at(Path::new(name), &clean));
                    PathBuf::from(name)
                }
                None => free(&clean, &mut taken),
            };
            let name = to.to_string_lossy().into_owned();
            let full = folder.join(&to);
            let there = fs::symlink_metadata(&full).ok();
            let known = own.get(&name);
            let is_foreign = known.is_none() && there.is_some();
            if is_foreign || foreign.contains(&name.to_lowercase()) {
                let text = t!("there is another file in the target, which stays").to_owned();
                out.notes.push((f.path.clone(), text));
                continue;
            }
            let source = library.path.join(&f.path);
            let stamp = match Stamp::of(&source) {
                Ok(s) => s,
                Err(e) => {
                    out.notes.push((f.path.clone(), e.to_string()));
                    continue;
                }
            };
            went.insert((library.id, f.path.clone()), to.clone());
            let new = Known {
                source: source.to_string_lossy().into_owned(),
                size: stamp.size,
                mtime: stamp.mtime_ns,
                look: profile.look(),
                copy: 0,
                uid: f.uid,
                touched: false,
                tags: Vec::new(),
            };
            let known = known.zip(there.as_ref());
            let current = known.is_some_and(|(k, copy)| match profile.keep {
                // whatever other programs have written into it
                true => k.is_current(&new),
                false => k.is_current(&new) && k.source == new.source && copy.len() == k.copy,
            });
            if current {
                out.same += 1;
                if let Some(k) = own.get_mut(&name) {
                    (k.source, k.uid) = (new.source, new.uid);
                }
                continue;
            }
            let update = known.filter(|(k, copy)| profile.keep && !k.is_untouched(copy));
            let update = update.map(|(k, _)| k.clone());
            let bytes = stamp.size.max(0) as u64;
            if update.is_none() {
                out.more += bytes.saturating_sub(there.as_ref().map_or(0, fs::Metadata::len));
            }
            let embedded = f.track.as_ref().is_ok_and(|t| t.embedded_pictures > 0);
            let parent = f.path.parent().unwrap_or(Path::new(""));
            let cover = covers.get(parent).filter(|_| !embedded);
            out.copies.push(Copy {
                library: library.path.clone(),
                from: f.path.clone(),
                to,
                bytes,
                changed: there.is_some(),
                update,
                cover: cover.map(|c| library.path.join(c)),
                known: new,
            });
        }
    }
    // some players go by the order in which files were written
    out.copies.sort_by(|a, b| a.to.cmp(&b.to));

    let mut keep: BTreeSet<String> = went
        .values()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    // small files that are written whole: source, target and contents
    let mut texts: Vec<(PathBuf, PathBuf, Vec<u8>)> = Vec::new();
    for (l, f) in &files {
        let sheet = f.sheet.as_ref().zip(went.get(&(*l, f.path.clone())));
        let library = libraries.iter().find(|lib| lib.id == *l);
        let (Some((sheet, to)), Some(library)) = (sheet, library) else {
            continue;
        };
        let name = to.file_name().unwrap_or_default().to_string_lossy();
        let data = fs::read(library.path.join(&sheet.path)).ok();
        let to = to.with_extension("cue");
        match data.and_then(|d| cue::renamed(&d, &name)) {
            Some(data) if taken.insert(to.to_string_lossy().to_lowercase()) => {
                texts.push((sheet.path.clone(), to, data));
            }
            _ => {
                let text = t!("the cue sheet cannot be copied").to_owned();
                out.notes.push((sheet.path.clone(), text));
            }
        }
    }
    if let Some(format) = profile.playlists {
        let chosen: Vec<(i64, PathBuf)> = match profile.what.kind {
            Kind::Playlist => {
                let all = profile.what.values.iter();
                all.filter_map(|v| named_list(v, libraries).ok())
                    .map(|(l, p)| (l.id, p.to_path_buf()))
                    .collect()
            }
            Kind::Smart => Vec::new(),
            _ => lists.to_vec(),
        };
        let mut wanted: Vec<(PathBuf, Vec<Listed>)> = Vec::new();
        for (id, path) in chosen {
            let library = libraries.iter().find(|l| l.id == id);
            let entries = library.and_then(|l| listed(l, &path));
            wanted.extend(entries.map(|e| (path, e)));
        }
        if profile.what.kind == Kind::Smart {
            for name in &profile.what.values {
                let files = smart.files(name, db, libraries)?.into_iter();
                let entries = files.filter_map(|(l, f)| {
                    let entry = Entry::of(Path::new(""), &f)?;
                    Some((l, f.path, entry))
                });
                // with an ending, as it would have as a file
                let path = playlist::file_name(name).unwrap_or_default() + ".m3u8";
                wanted.push((path.into(), entries.collect()));
            }
        }
        for (path, entries) in wanted {
            let new = list_for(&path, &entries, profile, format, &went, &mut taken);
            texts.extend(new.map(|(to, data)| (path, to, data)));
        }
    }
    for (path, to, data) in texts {
        let name = to.to_string_lossy().into_owned();
        let old = fs::read(folder.join(&to)).ok();
        if old.is_some() && !own.contains_key(&name) {
            let text = t!("there is another one in the target, which stays").to_owned();
            out.notes.push((path, text));
            continue;
        }
        if old.as_ref() != Some(&data) {
            out.lists.push((to, data));
        }
        keep.insert(name);
    }
    let old = own.keys().filter(|k| !keep.contains(*k));
    let old = old.map(PathBuf::from);
    match profile.delete {
        true => out.remove = old.collect(),
        false => out.left = old.filter(|p| folder.join(p).exists()).collect(),
    }
    out.manifest.insert(profile.name.clone(), own);
    let near = folder.ancestors().find(|p| p.is_dir());
    let space = near.and_then(|p| rustix::fs::statvfs(p).ok());
    out.space = space.map(|s| s.f_bavail.saturating_mul(s.f_frsize));
    Ok(out)
}

/// A name that nothing else in the target has.
fn free(path: &Path, taken: &mut HashSet<String>) -> PathBuf {
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    if taken.insert(lower(path)) {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    let mut n = 2;
    loop {
        let next = path.with_file_name(format!("{stem} ({n}).{ending}"));
        if taken.insert(lower(&next)) {
            return next;
        }
        n += 1;
    }
}

/// The playlist with the names in the target; `None` if nothing of it goes there.
fn list_for(
    path: &Path,
    entries: &[Listed],
    profile: &Profile,
    format: Format,
    went: &HashMap<(i64, PathBuf), PathBuf>,
    taken: &mut HashSet<String>,
) -> Option<(PathBuf, Vec<u8>)> {
    let mut new = Vec::new();
    for (library, from, e) in entries {
        if let Some(to) = went.get(&(*library, from.clone())) {
            let location = sort::lists::relative(Path::new(LISTS), to);
            let title = e.title.as_deref().map(|t| match profile.ascii {
                true => ascii(t),
                false => t.to_owned(),
            });
            new.push(Entry::new(location.to_str()?.to_owned(), title, e.seconds));
        }
    }
    if new.is_empty() {
        return None;
    }
    let name = profile.clean(&PathBuf::from(LISTS).join(path.file_name()?));
    let to = free(&name.with_extension(format.ending()), taken);
    Some((to, Playlist::new(new).build(format)))
}

/// Library and path of a file in a playlist, with its title and length.
type Listed = (i64, PathBuf, Entry);

/// What is in the file of a playlist.
fn listed(library: &Library, path: &Path) -> Option<Vec<Listed>> {
    let list = playlist::read(&library.path, path).ok()?;
    let folder = path.parent().unwrap_or(Path::new(""));
    let entries = list.entries.into_iter();
    let found = entries.filter_map(|e| match e.place(&library.path, folder) {
        Place::Library(p) => Some((library.id, p, e)),
        _ => None,
    });
    Some(found.collect())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub copied: usize,
    /// Copies with new tags that otherwise stay as they are.
    pub updated: usize,
    pub same: usize,
    pub removed: usize,
    pub lists: usize,
    pub bytes: u64,
    pub stopped: bool,
    /// What went wrong or differently.
    pub notes: Vec<String>,
    pub failed: usize,
}

/// Carries out the plan. `work`: a folder for copies that have to be changed first.
/// `progress` gets the number of finished copies and says whether to go on.
pub fn run(
    profile: &Profile,
    libraries: &[Library],
    mut plan: Plan,
    work: &Path,
    progress: impl Fn(usize) -> bool,
) -> Result<Outcome, String> {
    let folder = target(profile, libraries)?;
    fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut out = Outcome {
        same: plan.same,
        ..Outcome::default()
    };
    let named = |p: &Path, text: &str| match p.as_os_str().is_empty() {
        true => text.to_owned(),
        false => format!("{}: {text}", p.display()),
    };
    out.notes
        .extend(plan.notes.iter().map(|(p, text)| named(p, text)));
    let text = |p: &Path| p.to_string_lossy().into_owned();

    // removing first makes room
    for path in &plan.remove {
        let own = plan.manifest.entry(profile.name.clone()).or_default();
        match fs::remove_file(folder.join(path)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                out.failed += 1;
                out.notes.push(named(path, &e.to_string()));
            }
            _ => {
                own.remove(&text(path));
                out.removed += 1;
                let mut dir = path.parent();
                while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
                    if fs::remove_dir(folder.join(d)).is_err() {
                        break;
                    }
                    dir = d.parent();
                }
            }
        }
    }
    // so that a crash leaves no copies that nobody knows about
    let own = plan.manifest.entry(profile.name.clone()).or_default();
    for c in &plan.copies {
        // what is known about an older copy counts until there is a new one
        own.entry(text(&c.to)).or_insert_with(|| c.known.clone());
    }
    let list = |n: usize| Known {
        source: String::new(),
        size: 0,
        mtime: 0,
        look: String::new(),
        copy: n as u64,
        uid: 0,
        touched: false,
        tags: Vec::new(),
    };
    for (path, data) in &plan.lists {
        own.insert(text(path), list(data.len()));
    }
    save_manifest(&folder, &plan.manifest)?;

    let mut covers = Covers::default();
    let mut finished = Ok(());
    let mut saved = Instant::now();
    for (i, c) in plan.copies.iter().enumerate() {
        if !progress(i) {
            out.stopped = true;
            break;
        }
        let result = match &c.update {
            Some(old) => update(profile, &folder, c, old, &mut covers, work),
            None => copy(profile, &folder, c, &mut covers, work).map(Some),
        };
        match result {
            Ok(None) => {
                let text = t!("this is another recording now; the copy stays because another program has written into it. Delete it to get the new one");
                out.notes.push(named(&c.from, text));
            }
            Ok(Some(done)) => {
                let own = plan.manifest.entry(profile.name.clone()).or_default();
                let new = Known {
                    copy: done.size,
                    touched: c.is_update(),
                    tags: done.tags,
                    ..c.known.clone()
                };
                own.insert(text(&c.to), new);
                match c.is_update() {
                    true => out.updated += 1,
                    false => {
                        out.copied += 1;
                        out.bytes += done.size;
                    }
                }
                out.notes.extend(done.note.map(|n| named(&c.from, &n)));
            }
            Err(e) => {
                out.failed += 1;
                out.notes.push(named(&c.from, &e.to_string()));
                let full = matches!(
                    e.kind(),
                    io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
                );
                if full || !folder.is_dir() {
                    finished = Err(match full {
                        true => t!("the target is full").to_owned(),
                        false => t!("the target has disappeared").to_owned(),
                    });
                    break;
                }
            }
        }
        // sometimes in between, so that little is copied again after a crash
        if saved.elapsed() > SAVE_EVERY {
            save_manifest(&folder, &plan.manifest)?;
            saved = Instant::now();
        }
    }
    if finished.is_ok() && !out.stopped {
        for (path, data) in &plan.lists {
            match put(&folder, path, data) {
                Ok(()) => out.lists += 1,
                Err(e) => {
                    out.failed += 1;
                    out.notes.push(named(path, &e.to_string()));
                }
            }
        }
    }
    let saved = save_manifest(&folder, &plan.manifest);
    finished?;
    saved?;
    Ok(out)
}

/// Covers made smaller lately: the tracks of an album mostly have the same one.
#[derive(Default)]
struct Covers(VecDeque<(u64, usize, Result<Vec<u8>, String>)>);

impl Covers {
    const KEEP: usize = 32;

    fn smaller(&mut self, image: &[u8], max: u32) -> Result<Vec<u8>, String> {
        let mut hasher = DefaultHasher::new();
        image.hash(&mut hasher);
        let key = (hasher.finish(), image.len());
        if let Some((.., done)) = self.0.iter().find(|(h, len, _)| (*h, *len) == key) {
            return done.clone();
        }
        let done = for_tags(image, Some(max));
        self.0.truncate(Self::KEEP - 1);
        self.0.push_front((key.0, key.1, done.clone()));
        done
    }
}

/// How a file has been copied.
struct Done {
    size: u64,
    tags: Vec<u32>,
    /// What did not work on the way.
    note: Option<String>,
}

/// FNV-1a: it must stay the same in all versions.
fn short_hash<'a>(parts: impl Iterator<Item = &'a [u8]>) -> u32 {
    let mut hash = 0x811c_9dc5_u32;
    for part in parts {
        for b in part.iter().chain([&0xff]) {
            hash = (hash ^ u32::from(*b)).wrapping_mul(0x0100_0193);
        }
    }
    hash
}

/// Tags and the cover as short hashes, to see later what has changed.
fn hashes(tags: &Fields, cover: Option<&[u8]>) -> Vec<u32> {
    let one = |f: &Field| {
        let values = tags.get(f).into_iter().flatten();
        short_hash(values.map(String::as_bytes))
    };
    let tags = Field::ALL.iter().map(one);
    tags.chain([short_hash(cover.into_iter())]).collect()
}

/// The cover a copy is to have.
fn cover_for(
    profile: &Profile,
    c: &Copy,
    source: &Path,
    covers: &mut Covers,
) -> Result<Option<Vec<u8>>, String> {
    let own = embedded_cover(source);
    if profile.cover == 0 {
        return Ok(own);
    }
    let image = own.or_else(|| fs::read(c.cover.as_deref()?).ok());
    image.map(|i| covers.smaller(&i, profile.cover)).transpose()
}

/// Puts new tags and a new cover into a copy that other programs have written into, and
/// leaves everything else in it alone. `None`: it is not the same recording any more.
fn update(
    profile: &Profile,
    folder: &Path,
    c: &Copy,
    old: &Known,
    covers: &mut Covers,
    work: &Path,
) -> io::Result<Option<Done>> {
    let source = c.library.join(&c.from);
    let to = folder.join(&c.to);
    if !edit::same_sound(&source, &to)? {
        return Ok(None);
    }
    let all = || Field::ALL.into_iter();
    let tags = edit::read(&source, all()).map_err(io::Error::other)?;
    let there = edit::read(&to, all()).map_err(io::Error::other)?;
    let cover = cover_for(profile, c, &source, covers).map_err(io::Error::other)?;
    let new = hashes(&tags, cover.as_deref());
    let differs = |i: usize| old.tags.get(i) != new.get(i);
    let mut write = Fields::new();
    for (i, field) in all().enumerate() {
        let (value, now) = (tags.get(&field), there.get(&field));
        // the software knows better, and people write their notes there
        let theirs = matches!(field, Field::Bpm | Field::InitialKey | Field::Comment)
            && now.is_some_and(|v| !v.is_empty());
        if differs(i) && value != now && !theirs {
            write.insert(field, value.cloned().unwrap_or_default());
        }
    }
    let cover = cover.filter(|_| differs(Field::ALL.len()));
    let cover = cover.filter(|i| embedded_cover(&to).as_ref() != Some(i));
    let before = Stamp::of(&to)?;
    let mut size = before.size.max(0) as u64;
    if !write.is_empty() || cover.is_some() {
        let path = working_copy(&to, work)?;
        let change = || -> Result<(), String> {
            if !write.is_empty() {
                edit::write(&path, 0, &write)?;
            }
            if let Some(image) = &cover {
                let raw = vec![edit::front(&path, image)?];
                edit::write_pictures(&path, 0, &edit::Pictures { raw, area: None })?;
            }
            Ok(())
        };
        let result = change().map_err(io::Error::other).and_then(|()| {
            place(&path, &to, None, || match Stamp::of(&to)? == before {
                true => Ok(()),
                false => Err(io::Error::other(t!("another program is changing the copy"))),
            })
        });
        let _ = fs::remove_file(&path);
        size = result?;
    }
    Ok(Some(Done {
        size,
        tags: new,
        note: None,
    }))
}

/// A copy in the folder for work that can be changed.
fn working_copy(from: &Path, work: &Path) -> io::Result<PathBuf> {
    let ending = from.extension().unwrap_or_default().to_string_lossy();
    let path = work.join(format!("copy.{ending}"));
    let _ = fs::remove_file(&path);
    fs::copy(from, &path)?;
    // the original may be read-only
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644))?;
    Ok(path)
}

/// Puts a file into the target in one step and returns its size. `check` has the last word.
fn place(
    from: &Path,
    to: &Path,
    time: Option<SystemTime>,
    check: impl FnOnce() -> io::Result<()>,
) -> io::Result<u64> {
    let temp = beside(to);
    let write = || -> io::Result<u64> {
        let mut old = fs::File::open(from)?;
        let mut new = fs::File::create(&temp)?;
        let size = io::copy(&mut old, &mut new)?;
        // programs sort by it; not every drive can store it
        if let Some(time) = time {
            let _ = new.set_modified(time);
        }
        new.sync_all()?;
        check()?;
        fs::rename(&temp, to)?;
        Ok(size)
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

/// Whether a copy is where it should be, perhaps with a number because of another file.
fn is_at(path: &Path, wanted: &Path) -> bool {
    let stem = |p: &Path| {
        p.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let (is, should) = (stem(path), stem(wanted));
    let number = is.strip_prefix(&should).unwrap_or("x");
    path.parent() == wanted.parent()
        && (number.is_empty() || (number.starts_with(" (") && number.ends_with(')')))
}

/// Copies one file.
fn copy(
    profile: &Profile,
    folder: &Path,
    c: &Copy,
    covers: &mut Covers,
    work: &Path,
) -> io::Result<Done> {
    let source = c.library.join(&c.from);
    let to = folder.join(&c.to);
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut note = None;
    let mut from = source.clone();
    let changed = match prepared(profile, &source, c.cover.as_deref(), covers, work) {
        Ok(changed) => changed,
        Err(e) => {
            note = Some(t!("copied as it is: {}", e));
            None
        }
    };
    from = changed.unwrap_or(from);
    let time = fs::metadata(&source).and_then(|m| m.modified()).ok();
    let result = place(&from, &to, time, || Ok(()));
    if from != source {
        let _ = fs::remove_file(&from);
    }
    let mut tags = Vec::new();
    if profile.keep && edit::supported(&source) {
        let all = Field::ALL.into_iter();
        // without them, all tags are compared the next time
        if let Ok(t) = edit::read(&source, all) {
            let cover = cover_for(profile, c, &source, covers).unwrap_or_default();
            tags = hashes(&t, cover.as_deref());
        }
    }
    Ok(Done {
        size: result?,
        tags,
        note,
    })
}

/// A copy with another version of the tag or another cover, if that is needed.
fn prepared(
    profile: &Profile,
    source: &Path,
    folder_cover: Option<&Path>,
    covers: &mut Covers,
    work: &Path,
) -> Result<Option<PathBuf>, String> {
    if !edit::supported(source) {
        return Ok(None);
    }
    let version = edit::id3v2_version(source);
    let version = version.filter(|v| profile.id3v2 != 0 && *v != profile.id3v2);
    let cover = match profile.cover {
        0 => None,
        max => {
            let own = embedded_cover(source);
            let image = own.clone().or_else(|| fs::read(folder_cover?).ok());
            let image = image.map(|i| covers.smaller(&i, max)).transpose()?;
            image.filter(|i| own.as_ref() != Some(i))
        }
    };
    if version.is_none() && cover.is_none() {
        return Ok(None);
    }
    let path = working_copy(source, work).map_err(|e| e.to_string())?;
    let change = || -> Result<(), String> {
        if version.is_some() {
            let (_, new) = edit::converted(&path, profile.id3v2)?;
            edit::write_head(&path, 0, &new)?;
        }
        if let Some(image) = &cover {
            let raw = vec![edit::front(&path, image)?];
            // without the space the old cover has taken
            edit::write_pictures(&path, 0, &edit::Pictures { raw, area: Some(0) })?;
        }
        Ok(())
    };
    change().inspect_err(|_| {
        let _ = fs::remove_file(&path);
    })?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playlist::auto::{How, Rule, What};
    use crate::scan::scan;

    const MP3: &[u8] = include_bytes!("../../testlib/fixtures/silence.mp3");

    struct Setup {
        dir: tempfile::TempDir,
        db: Db,
        libraries: Vec<Library>,
        smart: Vec<Automatic>,
    }

    impl Setup {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            for d in ["music/A", "music/Lists", "stick", "work"] {
                fs::create_dir_all(dir.path().join(d)).unwrap();
            }
            let db = Db::in_memory().unwrap();
            let library = db.add_library(&dir.path().join("music")).unwrap();
            let s = Self {
                dir,
                db,
                libraries: vec![library],
                smart: Vec::new(),
            };
            s.file("A/1.mp3", "Größe", "Äther?", "Techno");
            s.file("A/2.mp3", "Größe", "Zwei", "Techno");
            s.file("b.mp3", "Wer", "", "House");
            let list = "#EXTM3U\n#EXTINF:1,Größe - Äther?\n../A/1.mp3\n../b.mp3\nweg.mp3\n";
            fs::write(s.at("music/Lists/Nacht.m3u8"), list).unwrap();
            s
        }

        fn smart(&self) -> Smart<'_> {
            Smart {
                lists: &self.smart,
                now: 0,
            }
        }

        fn at(&self, path: &str) -> PathBuf {
            self.dir.path().join(path)
        }

        fn file(&self, path: &str, artist: &str, title: &str, genre: &str) {
            let full = self.at("music").join(path);
            fs::write(&full, MP3).unwrap();
            let one = |v: &str| {
                Some(v.to_owned())
                    .filter(|v| !v.is_empty())
                    .into_iter()
                    .collect()
            };
            let tags: Fields = [
                (Field::Artist, one(artist)),
                (Field::Title, one(title)),
                (Field::Genre, one(genre)),
            ]
            .into();
            edit::write(&full, 1, &tags).unwrap();
        }

        fn go(&mut self, p: &Profile) -> (Plan, Outcome) {
            let library = self.libraries[0].clone();
            scan(&mut self.db, &library, false, |_, _| ()).unwrap();
            let lists = [(library.id, PathBuf::from("Lists/Nacht.m3u8"))];
            let get = |s: &Self| plan(&s.db, &s.libraries, p, &lists, &s.smart()).unwrap();
            let outcome = run(p, &self.libraries, get(self), &self.at("work"), |_| true).unwrap();
            assert_eq!(fs::read_dir(self.at("work")).unwrap().count(), 0);
            (get(self), outcome)
        }

        fn found(&self) -> Vec<String> {
            let all = walkdir::WalkDir::new(self.at("stick")).sort_by_file_name();
            let all = all
                .into_iter()
                .flatten()
                .filter(|e| e.file_type().is_file());
            let names = all.map(|e| {
                let p = e.path().strip_prefix(self.at("stick")).unwrap();
                p.to_str().unwrap().to_owned()
            });
            names.filter(|n| n != MANIFEST).collect()
        }

        fn profile(&self, preset: &str) -> Profile {
            Profile {
                name: "Stick".to_owned(),
                folder: self.at("stick").to_str().unwrap().to_owned(),
                ..Profile::preset(preset).unwrap()
            }
        }
    }

    #[test]
    fn copies_for_dj_software_stay_where_they_are() {
        let mut s = Setup::new();
        let mut p = s.profile("dj");
        p.playlists = None;
        assert!(p.keep);
        for f in ["A/1.mp3", "A/2.mp3", "b.mp3"] {
            let f = fs::File::options().write(true).open(s.at("music").join(f));
            let day = Duration::from_secs(86_400);
            f.unwrap().set_modified(SystemTime::now() - day).unwrap();
        }
        let (_, o) = s.go(&p);
        assert_eq!((o.copied, o.updated), (3, 0), "{o:?}");
        let was = s.found();
        let one = "stick/Techno/Größe/Größe - Äther.mp3";
        let root = s.dir.path().to_path_buf();
        let get = |path: &str, f: Field| {
            let mut all = edit::read(&root.join(path), [f].into_iter()).unwrap();
            all.remove(&f).unwrap_or_default().join(";")
        };
        let set = |path: &str, tags: &[(Field, &str)]| {
            let tags = tags.iter().map(|(f, v)| (*f, vec![(*v).to_owned()]));
            edit::write(&root.join(path), 1, &tags.collect()).unwrap();
        };
        // the software writes into its copy, and somebody corrects a title there
        let cue = Field::other("CUE").unwrap();
        let written = [(cue, "1:23"), (Field::Bpm, "128"), (Field::Title, "Dort")];
        set(one, &written);
        let (_, o) = s.go(&p);
        assert_eq!((o.copied, o.updated, o.same), (0, 0, 3), "{o:?}");

        // everything is somewhere else in the library, with new tags
        let new = [(Field::Genre, "Trance"), (Field::Bpm, "127")];
        set("music/A/1.mp3", &new);
        let library = s.libraries[0].clone();
        scan(&mut s.db, &library, false, |_, _| ()).unwrap();
        fs::create_dir(s.at("music/New")).unwrap();
        for (from, to) in [("A/1.mp3", "New/x.mp3"), ("A/2.mp3", "New/y.mp3")] {
            fs::rename(s.at("music").join(from), s.at("music").join(to)).unwrap();
        }
        scan(&mut s.db, &library, false, |_, _| ()).unwrap();
        // and there is another file under the old name
        s.file("A/1.mp3", "Größe", "Äther", "Techno");
        let (again, o) = s.go(&p);
        assert!(again.is_empty(), "{again:?}");
        assert_eq!((o.copied, o.updated, o.failed), (1, 1, 0), "{o:?}");
        assert_eq!(again.kept, 1);
        let found = s.found();
        assert!(was.iter().all(|f| found.contains(f)), "{found:?}");
        assert!(s.at("stick/Techno/Größe/Größe - Äther (2).mp3").exists());
        assert_eq!(get(one, Field::Genre), "Trance");
        // only what is new here has been written there
        assert_eq!(get(one, Field::Title), "Dort");
        assert_eq!(get(one, Field::Bpm), "128");
        assert_eq!(get(one, cue), "1:23");

        // what is gone here stays there
        fs::remove_file(s.at("music/b.mp3")).unwrap();
        let (again, _) = s.go(&p);
        assert_eq!(again.left, [Path::new("Other/b.mp3")]);
        assert!(s.at("stick/Other/b.mp3").exists());
        assert!(again.space.is_some() && !again.is_too_much());

        // another recording does not cost the cue points
        let mut other = MP3.to_vec();
        for b in other.iter_mut().skip(100) {
            *b = b.wrapping_mul(7).wrapping_add(91);
        }
        fs::write(s.at("music/New/x.mp3"), other).unwrap();
        let before = fs::read(s.at(one)).unwrap();
        let (_, o) = s.go(&p);
        assert_eq!((o.copied, o.updated), (0, 0), "{o:?}");
        assert!(
            o.notes.iter().any(|n| n.contains("another recording")),
            "{o:?}"
        );
        assert_eq!(fs::read(s.at(one)).unwrap(), before);
    }

    #[test]
    fn lists_of_older_versions() {
        let mut s = Setup::new();
        let mut p = s.profile("dj");
        p.keep = false;
        s.go(&p);
        let was = s.found();
        // without what has been added since
        let file = s.at("stick").join(MANIFEST);
        let mut all: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        for k in all["Stick"].as_object_mut().unwrap().values_mut() {
            k.as_object_mut().unwrap().remove("uid");
        }
        fs::write(&file, all.to_string()).unwrap();
        fs::rename(s.at("music/A/1.mp3"), s.at("music/neu.mp3")).unwrap();
        p.keep = true;
        p.template = "<title>".to_owned();
        let (_, o) = s.go(&p);
        assert_eq!((o.copied, o.updated, o.same), (0, 0, 3), "{o:?}");
        assert_eq!(s.found(), was);
    }

    #[test]
    fn smart_playlists() {
        let mut s = Setup::new();
        let mut p = s.profile("usb");
        p.what = Pick {
            kind: Kind::Smart,
            values: vec!["Nur Techno".to_owned()],
        };
        let plan = |s: &Setup| plan(&s.db, &s.libraries, &p, &[], &s.smart());
        assert!(plan(&s).unwrap_err().contains("unknown"));
        s.smart.push(Automatic {
            name: "Nur Techno".to_owned(),
            rules: vec![Rule {
                field: What::Genre,
                is: How::Equal,
                value: "techno".to_owned(),
            }],
            sort: crate::db::Column::Title,
            descending: true,
            ..Automatic::default()
        });
        let (again, o) = s.go(&p);
        assert!(again.is_empty(), "{again:?}");
        assert_eq!((o.copied, o.lists, o.failed), (2, 1, 0), "{o:?}");
        let lists = s
            .found()
            .into_iter()
            .filter(|f| f.starts_with("Playlists/"));
        let lists: Vec<String> = lists.collect();
        assert_eq!(lists, ["Playlists/Nur Techno.m3u8"]);
        let text = fs::read_to_string(s.at("stick").join(&lists[0])).unwrap();
        // in its own order
        assert!(text.find("Äther") < text.find("Zwei"), "{text}");
        assert_eq!(text.matches("\n../").count(), 2, "{text}");
    }

    #[test]
    fn copies_are_kept_up_to_date() {
        let mut s = Setup::new();
        let mut p = s.profile("dj");
        (p.delete, p.keep) = (true, false);
        let (again, o) = s.go(&p);
        assert!(again.is_empty(), "{again:?}");
        assert_eq!((o.copied, o.lists, o.failed), (3, 1, 0), "{o:?}");
        let there = [
            "Other/b.mp3",
            "Playlists/Nacht.m3u8",
            "Techno/Größe/Größe - Zwei.mp3",
            "Techno/Größe/Größe - Äther.mp3",
        ];
        assert_eq!(s.found(), there);
        // everything is the same as in the library
        let same = |a: &str, b: &str| fs::read(s.at(a)).unwrap() == fs::read(s.at(b)).unwrap();
        assert!(same(
            "music/A/1.mp3",
            "stick/Techno/Größe/Größe - Äther.mp3"
        ));
        let list = fs::read_to_string(s.at("stick/Playlists/Nacht.m3u8")).unwrap();
        assert!(
            list.contains("../Techno/Größe/Größe - Äther.mp3\n../Other/b.mp3\n"),
            "{list}"
        );
        assert!(!list.contains("weg"));

        // new tags move the copy, and what is gone here goes there
        s.file("A/1.mp3", "Neu", "Eins", "House");
        fs::remove_file(s.at("music/A/2.mp3")).unwrap();
        // files of others stay
        fs::write(s.at("stick/mine.mp3"), "x").unwrap();
        let (_, o) = s.go(&p);
        assert_eq!((o.copied, o.same, o.removed), (1, 1, 2), "{o:?}");
        let there = [
            "House/Neu/Neu - Eins.mp3",
            "Other/b.mp3",
            "Playlists/Nacht.m3u8",
            "mine.mp3",
        ];
        assert_eq!(s.found(), there);

        // damaged or deleted copies come back
        fs::write(s.at("stick/Other/b.mp3"), "x").unwrap();
        fs::remove_file(s.at("stick/House/Neu/Neu - Eins.mp3")).unwrap();
        assert_eq!(s.go(&p).1.copied, 2);
    }

    #[test]
    fn nothing_foreign_is_overwritten() {
        let mut s = Setup::new();
        let mut p = s.profile("dj");
        p.template = "<artist> - <title>".to_owned();
        fs::write(s.at("stick/Größe - Zwei.mp3"), "mine").unwrap();
        let (_, o) = s.go(&p);
        assert_eq!(o.copied, 2, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("another file")), "{o:?}");
        assert_eq!(fs::read(s.at("stick/Größe - Zwei.mp3")).unwrap(), b"mine");
        // the same folder for another export
        let other = Profile {
            name: "Second".to_owned(),
            delete: true,
            ..p.clone()
        };
        let (_, o) = s.go(&other);
        assert_eq!((o.copied, o.removed), (0, 0), "{o:?}");
    }

    #[test]
    fn for_old_cars() {
        let mut s = Setup::new();
        let mut image = image::RgbImage::new(900, 900);
        image.put_pixel(1, 1, image::Rgb([200, 0, 0]));
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        fs::write(s.at("music/A/cover.png"), png.into_inner()).unwrap();
        assert_eq!(edit::id3v2_version(&s.at("music/A/2.mp3")), Some(4));
        let before = fs::read(s.at("music/A/2.mp3")).unwrap();
        let mut p = s.profile("car");
        p.longest = 12;
        p.what = Pick {
            kind: Kind::Playlist,
            values: vec![format!("{}:Lists/Nacht.m3u8", s.libraries[0].id)],
        };
        s.go(&p);
        assert_eq!(
            s.found(),
            ["Groesse/Aether.mp3", "Other/b.mp3", "Playlists/Nacht.m3u"]
        );
        p.what = Pick::default();
        let (_, o) = s.go(&p);
        assert_eq!((o.copied, o.failed), (1, 0), "{o:?}");
        let copy = s.at("stick/Groesse/Zwei.mp3");
        assert_eq!(edit::id3v2_version(&copy), Some(3));
        let cover = embedded_cover(&copy).unwrap();
        assert_eq!(crate::cover::shorter_side(&cover), 300);
        assert_eq!(fs::read(s.at("music/A/2.mp3")).unwrap(), before);
        assert_eq!(
            p.clean(Path::new("Größe Größe Größe/01 - Abc Größe.FLAC")),
            Path::new("Groesse Groe/01 - Ab.flac")
        );
    }

    #[test]
    fn targets() {
        let s = Setup::new();
        let mut p = s.profile("usb");
        assert!(target(&p, &s.libraries).is_ok());
        for (folder, good) in [
            ("stick/new", true),
            ("nothing/new", false),
            ("music/x", false),
            ("music", false),
            ("", false),
        ] {
            p.folder = s
                .at(folder)
                .to_str()
                .unwrap()
                .trim_end_matches('/')
                .to_owned();
            assert_eq!(target(&p, &s.libraries).is_ok(), good, "{folder}");
        }
        p.folder = "/not-there".to_owned();
        assert!(target(&p, &s.libraries).is_err());
        for bad in ["", "/", "relative", "/a/../b"] {
            p.folder = bad.to_owned();
            assert!(p.check().is_err(), "{bad}");
        }
    }
}
