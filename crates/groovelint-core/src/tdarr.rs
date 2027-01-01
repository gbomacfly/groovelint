//! Tdarr looks for damaged files and converts others. What it has made of a file is only
//! kept if the sound is the same; until then, the original stays.

use crate::connect::{self, Folder};
use crate::edit::{self, Field, Fields};
use crate::{is_audio, sound, t};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Endings of files without loss, which can become FLAC and lose nothing.
pub const FORMATS: [&str; 5] = ["wav", "aiff", "aif", "ape", "wv"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tdarr {
    /// Empty: not used.
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// Empty: it has the same names for folders.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<Folder>,
    /// Its library that looks for damage; empty: none.
    pub check: String,
    /// New files are looked at without asking.
    pub check_new: bool,
    /// Its library that converts; empty: none.
    pub convert: String,
    /// Endings of the files that are to be converted.
    pub formats: Vec<String>,
}

impl Default for Tdarr {
    fn default() -> Self {
        Self {
            url: String::new(),
            key: String::new(),
            folders: Vec::new(),
            check: String::new(),
            check_new: true,
            convert: String::new(),
            formats: vec!["wav".into(), "aiff".into(), "aif".into()],
        }
    }
}

impl Tdarr {
    pub fn on(&self) -> bool {
        !self.url.is_empty()
    }

    pub fn there(&self, path: &Path) -> Option<String> {
        match self.folders.is_empty() {
            true => Some(path.to_str()?.to_owned()),
            false => connect::there(&self.folders, path),
        }
    }

    pub fn here(&self, path: &str) -> Option<PathBuf> {
        match self.folders.is_empty() {
            true => Some(path.into()),
            false => connect::here(&self.folders, path),
        }
    }

    /// Whether a file is one of those to be converted.
    pub fn wants(&self, path: &Path) -> bool {
        let e = path.extension().unwrap_or_default().to_string_lossy();
        self.formats.iter().any(|f| f.eq_ignore_ascii_case(&e))
    }

    pub fn check_all(&self) -> Result<(), String> {
        if self.on() && !crate::notify::is_web(&self.url) {
            return Err(t!("the address has to begin with https:// or http://").to_owned());
        }
        if self.key.chars().any(char::is_control) {
            return Err(t!("the key or password has characters that cannot be right").to_owned());
        }
        if let Some(f) = self.formats.iter().find(|f| !FORMATS.contains(&f.as_str())) {
            return Err(t!("“{}” cannot be converted without loss", f));
        }
        if !self.check.is_empty() && self.check == self.convert {
            return Err(
                t!("checking and converting need two different libraries in Tdarr").to_owned(),
            );
        }
        connect::check_folders(&self.folders)
    }
}

/// What a file says about itself, to find out later whether something has been lost.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Before {
    pub milliseconds: i64,
    pub tags: Fields,
    /// MD5 of the samples, as FLAC notes it as well. `None`: nobody can say.
    pub sound: Option<String>,
}

impl Before {
    pub fn of(path: &Path) -> Result<Self, String> {
        Ok(Self {
            milliseconds: crate::read_track(path)
                .map_err(|e| e.to_string())?
                .duration_ms,
            tags: all_tags(path)?,
            sound: sound::digest(path),
        })
    }

    /// `Err`: this is not the same music.
    pub fn same_sound(&self, new: &Path) -> Result<(), String> {
        let track = crate::read_track(new).map_err(|e| e.to_string())?;
        let off = (track.duration_ms - self.milliseconds).abs();
        if off > 500 {
            return Err(t!(
                "the new file is {} seconds longer or shorter",
                format!("{:.1}", off as f64 / 1000.0)
            ));
        }
        let flac = new.extension().unwrap_or_default();
        if !flac.eq_ignore_ascii_case("flac") {
            // an MP3 would have lost something for good
            return Err(t!(
                "the new file is not FLAC, so nobody can say whether the sound is still the same"
            )
            .to_owned());
        }
        match (&self.sound, sound::flac_digest(new)) {
            (Some(old), new) if new.as_ref() != Some(old) => {
                Err(t!("the sound of the new file is different").to_owned())
            }
            _ => Ok(()),
        }
    }

    /// Tags that the new file lacks or has otherwise: how they are there, and how they
    /// should be.
    pub fn lost_tags(&self, new: &Path) -> Result<Option<(Fields, Fields)>, String> {
        let there = edit::read(new, self.tags.keys().copied())?;
        let wrong: Vec<Field> = self
            .tags
            .iter()
            .filter(|(f, v)| there.get(f) != Some(v))
            .map(|(f, _)| *f)
            .collect();
        if wrong.is_empty() {
            return Ok(None);
        }
        let of = |all: &Fields| -> Fields {
            let one = |f: &Field| (*f, all.get(f).cloned().unwrap_or_default());
            wrong.iter().map(one).collect()
        };
        Ok(Some((of(&there), of(&self.tags))))
    }
}

fn all_tags(path: &Path) -> Result<Fields, String> {
    let mut all = edit::read(path, Field::ALL.into_iter())?;
    all.extend(edit::others(path).unwrap_or_default());
    // stars, addresses and numbers of stores have no place in a FLAC file
    all.retain(|f, v| f.portable() && !v.is_empty());
    Ok(all)
}

/// Where the original waits. Hidden, and with an ending that nobody takes for music.
pub fn original(path: &Path, id: i64) -> PathBuf {
    path.with_file_name(format!(".groovelint-original-{id}"))
}

/// A second name for the same data, or a copy where that is not possible.
pub fn keep(path: &Path, id: i64) -> io::Result<()> {
    let to = original(path, id);
    match fs::hard_link(path, &to) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => {
            let copied = fs::copy(path, &to).and_then(|_| fs::File::open(&to)?.sync_all());
            if copied.is_err() {
                let _ = fs::remove_file(&to);
            }
            copied
        }
        ok => ok,
    }
}

/// Puts the original back, unless something else is there.
pub fn put_back(path: &Path, id: i64) -> io::Result<()> {
    let from = original(path, id);
    // fails if there is a file already, unlike renaming
    match fs::hard_link(&from, path) {
        Ok(()) => fs::remove_file(&from),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) if path.symlink_metadata().is_ok() => Err(io::ErrorKind::AlreadyExists.into()),
        Err(_) => fs::rename(&from, path),
    }
}

/// The file that has come in place of this one: same name, another ending.
pub fn successor(path: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?;
    let all = fs::read_dir(path.parent()?).ok()?.flatten();
    let mut all = all.map(|e| e.path()).filter(|p| {
        p != path && is_audio(p) && p.file_stem() == Some(stem) && p.extension() != path.extension()
    });
    let one = all.next()?;
    // two would be a guess
    all.next().is_none().then_some(one)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn originals_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        fs::write(&wav, "old").unwrap();
        keep(&wav, 7).unwrap();
        assert!(keep(&wav, 7).is_err(), "only once");
        assert!(put_back(&wav, 7).is_err(), "it is still there");
        assert_eq!(successor(&wav), None);
        fs::remove_file(&wav).unwrap();
        let flac = dir.path().join("a.flac");
        fs::write(&flac, "new").unwrap();
        assert_eq!(successor(&wav), Some(flac));
        put_back(&wav, 7).unwrap();
        assert_eq!(fs::read(&wav).unwrap(), b"old");
        assert!(!original(&wav, 7).exists());
        fs::write(dir.path().join("a.mp3"), "x").unwrap();
        assert_eq!(successor(&wav), None, "nobody knows which");
    }

    #[test]
    fn settings() {
        let mut t = Tdarr::default();
        assert!(t.check_all().is_ok() && !t.on());
        t.url = "tdarr:8265".into();
        assert!(t.check_all().is_err());
        t.url = "http://tdarr:8265".into();
        t.formats = vec!["mp3".into()];
        assert!(t.check_all().is_err());
        t.formats = vec!["wav".into()];
        (t.check, t.convert) = ("a".into(), "a".into());
        assert!(t.check_all().is_err());
        t.convert = "b".into();
        assert!(t.check_all().is_ok());
        assert!(t.wants(Path::new("x/A.WAV")) && !t.wants(Path::new("x/a.flac")));
        assert_eq!(t.there(Path::new("/m/a")).as_deref(), Some("/m/a"));
    }
}
