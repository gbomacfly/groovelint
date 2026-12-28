//! Folders for new music. What lands in one gets its tags and goes to its place by the
//! rules of that folder; what is unclear stays or goes to a folder of its own.

use crate::config::Config;
use crate::db::File;
use crate::edit::{Field, Fields};
use crate::journal::{Plan, Values};
use crate::sort::{self, Sort, Which};
use crate::steps::{self, Step};
use crate::t;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Inbox {
    /// Relative to the music folder.
    pub folder: String,
    pub paused: bool,
    /// How long nothing must have changed in a folder before its files are touched.
    pub quiet_minutes: u32,
    /// Fill in missing tags from the names of the files.
    pub names: bool,
    /// Empty: automatic.
    pub pattern: String,
    /// "Title [Label]" becomes "Title".
    pub drop_brackets: bool,
    /// For files without one.
    pub genre: String,
    /// Old name = new name, before those that hold everywhere.
    pub genre_map: BTreeMap<String, String>,
    /// Name of an action group.
    pub group: String,
    /// Take over the tags of MusicBrainz where there is no doubt.
    pub musicbrainz: bool,
    /// Recognize files without a title or an artist by their sound, where there is no doubt.
    pub sound: bool,
    pub sort: Target,
    /// Where files go that cannot be sorted; empty: they stay.
    pub unclear: String,
}

/// Which templates name the place.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    /// Those of the page "Sort".
    #[default]
    Own,
    Genre,
    Artist,
    Plex,
    Lidarr,
    /// The files stay where they are.
    Stay,
}

impl Target {
    pub const ALL: [Self; 6] = [
        Self::Own,
        Self::Genre,
        Self::Artist,
        Self::Plex,
        Self::Lidarr,
        Self::Stay,
    ];

    pub fn id(&self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Genre => "genre",
            Self::Artist => "artist",
            Self::Plex => "plex",
            Self::Lidarr => "lidarr",
            Self::Stay => "stay",
        }
    }
}

impl Default for Inbox {
    fn default() -> Self {
        Self {
            folder: String::new(),
            paused: false,
            quiet_minutes: 5,
            names: true,
            pattern: String::new(),
            drop_brackets: false,
            genre: String::new(),
            genre_map: BTreeMap::new(),
            group: String::new(),
            musicbrainz: false,
            sound: false,
            sort: Target::Own,
            unclear: String::new(),
        }
    }
}

/// A folder below the music folder, not the music folder itself.
fn is_below(folder: &str) -> bool {
    let mut parts = Path::new(folder).components().peekable();
    parts.peek().is_some() && parts.all(|c| matches!(c, Component::Normal(_)))
}

impl Inbox {
    pub fn check(&self) -> Result<(), String> {
        if !is_below(&self.folder) {
            return Err(t!("an inbox needs a folder below the music folder").to_owned());
        }
        if !self.unclear.is_empty() {
            if !is_below(&self.unclear) {
                return Err(t!("the folder for unclear files is below the music folder").to_owned());
            }
            if Path::new(&self.folder).starts_with(&self.unclear) {
                return Err(
                    t!("unclear files need another folder than the inbox itself").to_owned(),
                );
            }
        }
        if self.names {
            let names = Step::Names {
                pattern: self.pattern.clone(),
                overwrite: false,
                drop_brackets: self.drop_brackets,
            };
            names.check()?;
        }
        crate::genre::tidy(&self.genre_map).map(drop)
    }

    /// Whether a file lies in here, not in the folder for unclear ones.
    pub fn holds(&self, path: &Path) -> bool {
        path.starts_with(&self.folder)
            && (self.unclear.is_empty() || !path.starts_with(&self.unclear))
    }

    /// Everything that happens to the tags, in this order.
    pub fn steps(&self, config: &Config) -> Vec<Step> {
        let mut out = Vec::new();
        if self.names {
            out.push(Step::Names {
                pattern: self.pattern.clone(),
                overwrite: false,
                drop_brackets: self.drop_brackets,
            });
        }
        if let Some(g) = config.action_group.iter().find(|g| g.name == self.group) {
            out.extend(g.steps.iter().cloned());
        }
        let mut map = config.genre_map.clone();
        map.extend(self.genre_map.clone());
        if !self.genre.is_empty() {
            let genre = map.get(&self.genre).unwrap_or(&self.genre).clone();
            map.insert(String::new(), genre);
        }
        if !map.is_empty() {
            out.push(Step::Genres { map });
        }
        out
    }

    pub fn templates(&self, config: &Config) -> Option<Sort> {
        let sort = match self.sort {
            Target::Stay => return None,
            Target::Own => return Some(config.sort.clone()),
            _ => Sort::preset(self.sort.id())?,
        };
        Some(Sort {
            album_from_percent: config.sort.album_from_percent,
            ..sort
        })
    }
}

/// The inbox in which a file lies: the deepest one, if one is in another.
pub fn of<'a>(inboxes: &'a [Inbox], path: &Path) -> Option<&'a Inbox> {
    let all = inboxes.iter().filter(|i| i.holds(path));
    all.max_by_key(|i| Path::new(&i.folder).components().count())
}

/// Whether a file lies in an inbox or its folder for unclear ones. What arrives there is for
/// groovelint, whoever has put it there.
pub fn is_handed_over(inboxes: &[Inbox], path: &Path) -> bool {
    let unclear = |i: &Inbox| !i.unclear.is_empty() && path.starts_with(&i.unclear);
    inboxes
        .iter()
        .any(|i| path.starts_with(&i.folder) || unclear(i))
}

/// Whether a file lies in a folder in which a download client is still at work, or has given
/// up: `_UNPACK_…` and `_FAILED_…` of SABnzbd, `_unpack` of NZBGet. SABnzbd takes the
/// beginning away when all is well.
pub fn is_unfinished(path: &Path) -> bool {
    let folders = path.parent().into_iter().flatten();
    folders.into_iter().any(|c| {
        let name = c.to_string_lossy();
        name.starts_with("_UNPACK_") || name.starts_with("_FAILED_") || name == "_unpack"
    })
}

/// Changes of the tags of these files. Those that cannot be changed are left alone: the
/// place may still be clear.
pub fn tags(library: &Path, files: &[&File], inbox: &Inbox, config: &Config) -> Vec<Plan> {
    let steps = inbox.steps(config);
    let files: Vec<(&Path, &File)> = files.iter().map(|f| (library, *f)).collect();
    match steps.is_empty() {
        true => Vec::new(),
        // the steps have been checked with the configuration
        false => steps::plan(&files, &steps).map_or_else(|_| Vec::new(), |p| p.0),
    }
}

/// What would happen to a file.
pub struct Outcome {
    pub path: PathBuf,
    pub before: Fields,
    pub after: Fields,
    /// `None`: it stays. The error says why the place is unclear.
    pub place: Option<Result<PathBuf, String>>,
}

/// The whole way of these files, without MusicBrainz. `all`: of the library.
pub fn preview(
    library: &Path,
    all: &[File],
    some: &HashSet<PathBuf>,
    inbox: &Inbox,
    config: &Config,
) -> Result<Vec<Outcome>, String> {
    let here: Vec<&File> = all.iter().filter(|f| some.contains(&f.path)).collect();
    let mut changes: HashMap<PathBuf, (Fields, Fields)> = HashMap::new();
    for p in tags(library, &here, inbox, config) {
        if let (Some(b), Some(a)) = (p.before.tags(), p.after.tags()) {
            changes.insert(p.path, (b.clone(), a.clone()));
        }
    }
    let mut new = all.to_vec();
    for f in &mut new {
        if let (Some((_, after)), Ok(t)) = (changes.get(&f.path), f.track.as_mut()) {
            for (field, values) in after {
                field.set(t, values);
            }
        }
    }
    let sorted = match inbox.templates(config) {
        Some(sort) => Some(sort::plan(library, &new, &sort, Which::New(some))?),
        None => None,
    };
    let mut places: HashMap<PathBuf, Result<PathBuf, String>> = HashMap::new();
    if let Some(s) = sorted {
        for p in s.plans {
            if let Values::Place { place, .. } = p.after {
                places.insert(p.path, Ok(place.into()));
            }
        }
        places.extend(s.left_out.into_iter().map(|(p, why)| (p, Err(why))));
    }
    Ok(here
        .iter()
        .map(|f| {
            let (before, after) = changes.remove(&f.path).unwrap_or_default();
            Outcome {
                path: f.path.clone(),
                before,
                after,
                place: places.remove(&f.path),
            }
        })
        .collect())
}

/// Moves files with what belongs to them to the folder for unclear ones. They keep their
/// folders below the inbox.
pub fn set_aside(library: &Path, all: &[File], some: &[PathBuf], inbox: &Inbox) -> Vec<Plan> {
    let moves = some.iter().filter_map(|p| {
        let rest = p.strip_prefix(&inbox.folder).ok()?;
        Some((p.clone(), Path::new(&inbox.unclear).join(rest)))
    });
    sort::relocate(library, all, moves.collect())
}

/// Names of fields that the preview shows.
pub fn changed(o: &Outcome) -> impl Iterator<Item = (&Field, &[String], &[String])> {
    o.after.iter().map(|(f, new)| {
        let old = o.before.get(f).map_or(&[][..], Vec::as_slice);
        (f, old, new.as_slice())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::scan::scan;
    use std::fs;

    const MP3: &[u8] = include_bytes!("../../testlib/fixtures/silence.mp3");

    fn inbox(more: &str) -> Inbox {
        toml::from_str(&format!("folder = \"New\"\n{more}")).unwrap()
    }

    #[test]
    fn rules() {
        assert!(inbox("").check().is_ok());
        for bad in [
            "unclear = \"New\"",
            "unclear = \"../x\"",
            "unclear = \"/x\"",
            "pattern = \"no field\"",
        ] {
            assert!(inbox(bad).check().is_err(), "{bad}");
        }
        for folder in ["", ".", "/", "/New", "../New", "a/../.."] {
            let i = Inbox {
                folder: folder.to_owned(),
                ..Inbox::default()
            };
            assert!(i.check().is_err(), "{folder}");
        }
        let two = [inbox("unclear = \"New/_unclear\""), {
            let mut i = inbox("");
            i.folder = "New/Techno".to_owned();
            i
        }];
        let at = |p: &str| of(&two, Path::new(p)).map(|i| i.folder.as_str());
        assert_eq!(at("New/a.mp3"), Some("New"));
        assert_eq!(at("New/Techno/a.mp3"), Some("New/Techno"));
        assert_eq!(at("New/_unclear/a.mp3"), None);
        assert_eq!(at("Newer/a.mp3"), None);
        for (path, yes) in [
            ("New/_UNPACK_Ann - Moon/a.mp3", true),
            ("New/_FAILED_Ann - Moon/CD 1/a.mp3", true),
            ("New/_unpack/a.mp3", true),
            ("New/Ann - Moon/a.mp3", false),
            ("New/_unpacked/a.mp3", false),
            ("New/_FAILED_a.mp3", false),
        ] {
            assert_eq!(is_unfinished(Path::new(path)), yes, "{path}");
        }
    }

    #[test]
    fn the_whole_way() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("New/Techno");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("Avoure - Aura [Label].mp3"), MP3).unwrap();
        fs::write(folder.join("noise.mp3"), MP3).unwrap();
        fs::write(folder.join("noise.jpg"), "x").unwrap();
        let mut db = Db::in_memory().unwrap();
        let library = db.add_library(dir.path()).unwrap();
        scan(&mut db, &library, false, |_, _| ()).unwrap();
        let all = db.files(library.id).unwrap();
        let some: HashSet<PathBuf> = all.iter().map(|f| f.path.clone()).collect();
        let i = inbox(
            "drop_brackets = true\ngenre = \"techno\"\nsort = \"genre\"\nunclear = \"Unclear\"",
        );
        let mut config = Config::default();
        config.genre_map.insert("Rock".into(), "Pop".into());
        let out = preview(dir.path(), &all, &some, &i, &config).unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].after[&Field::Title], ["Aura"]);
        assert_eq!(out[0].after[&Field::Genre], ["techno"]);
        let place = out[0].place.as_ref().unwrap().as_ref().unwrap();
        assert!(place.starts_with("techno/Avoure"), "{place:?}");
        assert!(out[1].place.as_ref().unwrap().is_err());

        let unclear = [PathBuf::from("New/Techno/noise.mp3")];
        let plans = set_aside(dir.path(), &all, &unclear, &i);
        let to: Vec<_> = plans.iter().map(|p| p.after.clone()).collect();
        let at = |p: &str| Values::Place {
            place: p.into(),
            instead: None,
        };
        assert_eq!(
            to,
            [
                at("Unclear/Techno/noise.mp3"),
                at("Unclear/Techno/noise.jpg")
            ]
        );
        // never onto something else
        fs::create_dir_all(dir.path().join("Unclear/Techno")).unwrap();
        fs::write(dir.path().join("Unclear/Techno/noise.mp3"), "x").unwrap();
        assert!(set_aside(dir.path(), &all, &unclear, &i).is_empty());
    }
}
