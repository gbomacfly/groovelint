use crate::playlist::Format;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use walkdir::os::unix::MetadataExt;
use walkdir::{DirEntry, WalkDir};

/// Extensions treated as audio, lower case.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "aac", "aif", "aiff", "ape", "dff", "dsf", "flac", "m4a", "m4b", "mp3", "mpc", "oga", "ogg",
    "opus", "wav", "wv",
];
const COVER_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];
const COVER_NAMES: &[&str] = &["cover", "folder", "front", "album"];

fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|e| list.iter().any(|l| e.eq_ignore_ascii_case(l)))
}

pub fn is_audio(path: &Path) -> bool {
    has_extension(path, AUDIO_EXTENSIONS)
}

pub fn is_cover(path: &Path) -> bool {
    has_extension(path, COVER_EXTENSIONS)
        && path
            .file_stem()
            .and_then(OsStr::to_str)
            .is_some_and(|s| COVER_NAMES.iter().any(|n| s.eq_ignore_ascii_case(n)))
}

/// Other files that a scan looks at.
pub fn is_related(path: &Path) -> bool {
    is_cover(path) || has_extension(path, &["cue"]) || Format::of(path).is_some()
}

/// What identifies an unchanged file.
///
/// ctime is part of it because taggers can rewrite tags inside the padding (same
/// size) and then restore mtime. The inode is not: some network and union file
/// systems hand out new ones after every mount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub size: i64,
    pub mtime_ns: i64,
    pub ctime_ns: i64,
}

impl Stamp {
    pub fn of(path: &Path) -> std::io::Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(path)?;
        Ok(Self {
            size: m.size() as i64,
            mtime_ns: nanos(m.mtime(), m.mtime_nsec()),
            ctime_ns: nanos(m.ctime(), m.ctime_nsec()),
        })
    }
}

impl Entry {
    /// When the file was changed, in seconds since 1970.
    pub fn time(&self) -> i64 {
        self.stamp.mtime_ns.div_euclid(1_000_000_000)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Relative to the library root.
    pub path: PathBuf,
    pub stamp: Stamp,
}

#[derive(Debug, Clone)]
pub struct WalkError {
    /// Relative to the library root; `None` if unknown.
    pub path: Option<PathBuf>,
    pub message: String,
}

/// Result of walking a library. A broken directory never aborts the walk.
#[derive(Debug, Default)]
pub struct Walk {
    pub audio: Vec<Entry>,
    pub covers: Vec<Entry>,
    pub playlists: Vec<PathBuf>,
    pub cues: Vec<Entry>,
    pub errors: Vec<WalkError>,
    /// How many files of other kinds there are, by their endings in lower case.
    pub others: BTreeMap<String, usize>,
}

/// Lists audio and cover files below `root`. Symlinks are not followed. Hidden
/// entries are skipped, among them the `._*` files macOS leaves on shares.
pub fn walk(root: &Path) -> Walk {
    let mut out = Walk::default();
    let relative = |p: &Path| p.strip_prefix(root).unwrap_or(p).to_path_buf();
    let visible =
        |e: &DirEntry| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.');
    for entry in WalkDir::new(root).into_iter().filter_entry(visible) {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                out.errors.push(WalkError {
                    path: e.path().map(relative),
                    message: e.to_string(),
                });
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let list = if is_audio(entry.path()) {
            &mut out.audio
        } else if is_cover(entry.path()) {
            &mut out.covers
        } else if has_extension(entry.path(), &["cue"]) {
            &mut out.cues
        } else if Format::of(entry.path()).is_some() {
            out.playlists.push(relative(entry.path()));
            continue;
        } else {
            let ending = entry.path().extension().unwrap_or_default();
            let ending = ending.to_string_lossy().to_lowercase();
            *out.others.entry(ending).or_default() += 1;
            continue;
        };
        match entry.metadata() {
            Ok(m) => list.push(Entry {
                path: relative(entry.path()),
                stamp: Stamp {
                    size: m.size() as i64,
                    mtime_ns: nanos(m.mtime(), m.mtime_nsec()),
                    ctime_ns: nanos(m.ctime(), m.ctime_nsec()),
                },
            }),
            Err(e) => out.errors.push(WalkError {
                path: Some(relative(entry.path())),
                message: e.to_string(),
            }),
        }
    }
    out.playlists.sort();
    out.cues.sort_by(|a, b| a.path.cmp(&b.path));
    out.audio.sort_by(|a, b| a.path.cmp(&b.path));
    out.covers.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn nanos(seconds: i64, nanos: i64) -> i64 {
    seconds.saturating_mul(1_000_000_000).saturating_add(nanos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn extensions_ignore_case() {
        assert!(is_audio(Path::new("a/01 - Title.FLAC")));
        assert!(!is_audio(Path::new("cover.jpg")));
        assert!(!is_audio(Path::new("mp3")));
        assert!(is_cover(Path::new("x/Folder.JPG")));
        assert!(!is_cover(Path::new("x/booklet.jpg")));
    }

    #[test]
    fn missing_root_is_reported() {
        let w = walk(Path::new("/does/not/exist"));
        assert!(w.audio.is_empty());
        assert_eq!(w.errors.len(), 1);
    }

    #[test]
    fn hidden_entries_are_skipped() {
        let d = tempfile::tempdir().unwrap(); // its own name starts with a dot
        fs::create_dir(d.path().join(".Trash")).unwrap();
        for f in ["a.mp3", "._a.mp3", ".Trash/b.mp3"] {
            fs::write(d.path().join(f), b"x").unwrap();
        }
        let w = walk(d.path());
        assert_eq!(w.audio.len(), 1);
        assert_eq!(w.audio[0].path, Path::new("a.mp3"));
    }
}
