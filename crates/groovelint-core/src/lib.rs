//! Finding audio files and reading their tags. Strictly read-only.

mod track;

pub use track::{read_track, Track};

use std::path::{Path, PathBuf};

/// Extensions treated as audio, lower case.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "aac", "aif", "aiff", "ape", "flac", "m4a", "m4b", "mp3", "mpc", "oga", "ogg", "opus", "wav",
    "wv",
];

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Result of walking a library: the audio files, sorted, plus everything that
/// could not be read. A broken directory never aborts the walk.
#[derive(Debug, Default)]
pub struct Walk {
    pub files: Vec<PathBuf>,
    pub errors: Vec<String>,
}

/// Lists all audio files below `root`. Symlinks are not followed.
pub fn walk(root: &Path) -> Walk {
    let mut out = Walk::default();
    for entry in walkdir::WalkDir::new(root) {
        match entry {
            Ok(e) if e.file_type().is_file() && is_audio(e.path()) => {
                out.files.push(e.into_path());
            }
            Ok(_) => {}
            Err(e) => out.errors.push(e.to_string()),
        }
    }
    out.files.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_extensions_ignore_case() {
        assert!(is_audio(Path::new("a/01 - Title.FLAC")));
        assert!(is_audio(Path::new("x.mp3")));
        assert!(!is_audio(Path::new("cover.jpg")));
        assert!(!is_audio(Path::new("mp3")));
    }

    #[test]
    fn missing_root_is_reported() {
        let w = walk(Path::new("/does/not/exist"));
        assert!(w.files.is_empty());
        assert_eq!(w.errors.len(), 1);
    }
}
