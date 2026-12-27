//! The folders in the music, to choose one instead of typing it.

use super::*;
use serde::Serialize;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct At {
    /// The whole path; empty for the beginning.
    at: String,
    /// Any folder of the server, for copies.
    target: bool,
}

#[derive(Serialize)]
struct Folder {
    name: String,
    /// As groovelint sees it.
    whole: String,
    /// In the music folder.
    relative: String,
}

#[derive(Serialize)]
struct Listing {
    /// From the music folder down to this one.
    way: Vec<Folder>,
    folders: Vec<Folder>,
}

fn entry(library: &Path, path: &Path) -> Option<Folder> {
    // what is not UTF-8 could not be typed either
    let relative = path.strip_prefix(library).ok()?.to_str()?;
    Some(Folder {
        name: match relative {
            "" => path.to_str()?,
            _ => path.file_name()?.to_str()?,
        }
        .to_owned(),
        whole: path.to_str()?.to_owned(),
        relative: relative.to_owned(),
    })
}

/// Below here are no files to keep.
const SYSTEM: [&str; 4] = ["/dev", "/proc", "/run", "/sys"];

/// Folders for copies. A path that does not exist (yet) leads to the next one above it.
fn targets(at: &str) -> Option<Listing> {
    let at = Path::new(at);
    let real = |p: &&Path| p.is_absolute() && p.canonicalize().is_ok_and(|c| c.is_dir());
    let path = at.ancestors().find(real).unwrap_or(Path::new("/"));
    let path = path.canonicalize().ok()?;
    let entry = |p: &Path| {
        let whole = p.to_str()?.to_owned();
        let name = p.file_name().and_then(|n| n.to_str());
        Some(Folder {
            name: name.unwrap_or("/").to_owned(),
            relative: whole.clone(),
            whole,
        })
    };
    let mut folders: Vec<Folder> = std::fs::read_dir(&path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| !SYSTEM.iter().any(|s| p == Path::new(s)))
        .filter_map(|p| entry(&p))
        .collect();
    folders.sort_by_cached_key(|f| f.name.to_lowercase());
    let mut way: Vec<Folder> = path.ancestors().filter_map(entry).collect();
    way.reverse();
    Some(Listing { way, folders })
}

fn listing(libraries: &[&Path], at: &str) -> Option<Listing> {
    if at.is_empty() && libraries.len() != 1 {
        let folders = libraries.iter().filter_map(|l| entry(l, l)).collect();
        return Some(Listing {
            way: Vec::new(),
            folders,
        });
    }
    let path = match at {
        "" => libraries.first()?.to_path_buf(),
        _ => PathBuf::from(at),
    };
    let library = libraries.iter().find(|l| path.starts_with(l))?;
    // never out of the music, not by ".." and not by a link either
    let inside = library.canonicalize().ok()?;
    if !path.canonicalize().ok()?.starts_with(inside) {
        return None;
    }
    let mut folders: Vec<Folder> = std::fs::read_dir(&path)
        .ok()?
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| entry(library, &e.path()))
        .collect();
    folders.sort_by_cached_key(|f| f.name.to_lowercase());
    let mut way: Vec<Folder> = path
        .ancestors()
        .take_while(|p| p.starts_with(library))
        .filter_map(|p| entry(library, p))
        .collect();
    way.reverse();
    Some(Listing { way, folders })
}

pub(super) async fn list(State(app): State<Arc<App>>, Query(q): Query<At>) -> Reply {
    let found = blocking(move || {
        if q.target {
            // nobody needs it without the only page that asks for it
            let on = app.fresh_view()?.config.has(Feature::Export);
            return Ok(on.then(|| targets(&q.at)).flatten());
        }
        let libraries: Vec<&Path> = app.libraries.iter().map(|l| l.path.as_path()).collect();
        Ok(listing(&libraries, &q.at))
    });
    match found.await? {
        Some(l) => json(&serde_json::to_value(l)?),
        None => Ok(StatusCode::NOT_FOUND.into_response()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_in_the_music() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for f in ["music/b/c", "music/A", "music/.hidden", "secret"] {
            std::fs::create_dir_all(root.join(f)).unwrap();
        }
        std::os::unix::fs::symlink(root.join("secret"), root.join("music/link")).unwrap();
        let music = root.join("music");
        let names = |at: &str| {
            let l = listing(&[&music], at)?;
            Some(
                l.folders
                    .into_iter()
                    .map(|f| f.relative)
                    .collect::<Vec<_>>(),
            )
        };
        let at = |p: &str| names(root.join(p).to_str().unwrap());
        assert_eq!(names("").unwrap(), ["A", "b"]);
        assert_eq!(at("music/b").unwrap(), ["b/c"]);
        let way = listing(&[&music], music.join("b/c").to_str().unwrap())
            .unwrap()
            .way;
        assert_eq!(way.len(), 3);
        for no in ["", "secret", "music/../secret", "music/link", "music/none"] {
            assert!(at(no).is_none(), "{no}");
        }
        let target = targets(root.join("music/none/x").to_str().unwrap()).unwrap();
        assert_eq!(target.way.last().unwrap().name, "music");
        assert_eq!(target.way[0].whole, "/");
        assert_eq!(target.folders.len(), 2);
        for at in ["", "music", "/none"] {
            let top = targets(at).unwrap();
            assert_eq!(top.way.len(), 1);
            assert!(top.folders.iter().all(|f| f.whole != "/proc"));
        }
        let both = listing(&[&music, &root.join("secret")], "").unwrap();
        assert_eq!(both.folders.len(), 2);
    }
}
