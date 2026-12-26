//! Moves files within a library. Never overwrites anything.

use super::{context, sync_folder, Result};
use crate::t;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

/// Moves a file to another place below `root`; both paths are relative to it. Creates
/// folders as needed and removes those that are empty afterwards.
pub fn move_file(root: &Path, from: &Path, to: &Path) -> Result<()> {
    if from == to {
        return Ok(());
    }
    let inside = |p: &Path| p.components().all(|c| matches!(c, Component::Normal(_)));
    if !inside(from) || !inside(to) {
        return Err(t!("the path leads out of the music folder").to_owned());
    }
    let (source, target) = (root.join(from), root.join(to));
    let old = context(t!("reading the file"), fs::symlink_metadata(&source))?;
    if !old.is_file() {
        return Err(t!("not a regular file").to_owned());
    }
    if let Ok(there) = fs::symlink_metadata(&target) {
        // only upper and lower case differ, on a drive that ignores them
        let same = there.ino() == old.ino()
            && there.dev() == old.dev()
            && from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
        if !same {
            return Err(t!("{} already exists", to.display()));
        }
    }
    let new = create_folders(root, &source, &target)?;
    if let Err(e) = fs::rename(&source, &target) {
        for dir in new.iter().rev() {
            let _ = fs::remove_dir(dir);
        }
        return Err(match e.kind() {
            std::io::ErrorKind::CrossesDevices => {
                t!("the new folder is on another drive, which is not possible yet").to_owned()
            }
            _ => t!("moving the file: {}", e),
        });
    }
    sync_folder(&target);
    sync_folder(&source);
    remove_empty(root, from);
    Ok(())
}

/// Creates the folder for a new file, like the one above it.
pub(super) fn folder_for(path: &Path) -> Result<()> {
    let there = path.ancestors().skip(1).find(|d| d.is_dir());
    let there = there.ok_or(t!("there is no folder for it"))?;
    create_folders(there, &there.join("x"), path).map(drop)
}

/// New folders get the owner and permissions of the one the file comes from.
fn create_folders(root: &Path, source: &Path, target: &Path) -> Result<Vec<PathBuf>> {
    let model = context(
        t!("reading the folder"),
        source.parent().unwrap_or(root).metadata(),
    )?;
    let mut missing = Vec::new();
    let mut dir = target.parent();
    while let Some(d) = dir.filter(|d| d.starts_with(root) && !d.exists()) {
        missing.push(d.to_path_buf());
        dir = d.parent();
    }
    missing.reverse();
    let mut done: Vec<PathBuf> = Vec::new();
    for d in missing {
        if let Err(e) = fs::create_dir(&d) {
            for d in done.iter().rev() {
                let _ = fs::remove_dir(d);
            }
            return Err(t!("creating the folder {}: {}", d.display(), e));
        }
        // only root may give folders away; then the present user keeps them
        let _ = std::os::unix::fs::chown(&d, Some(model.uid()), Some(model.gid()));
        let _ = fs::set_permissions(&d, model.permissions());
        sync_folder(&d);
        done.push(d);
    }
    Ok(done)
}

fn remove_empty(root: &Path, from: &Path) {
    let mut dir = from.parent();
    while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
        // fails if there is anything left in it, which is what we want
        if fs::remove_dir(root.join(d)).is_err() {
            return;
        }
        sync_folder(&root.join(d));
        dir = d.parent();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = |p: &str| root.join(p);
        fs::create_dir_all(path("a/b")).unwrap();
        fs::write(path("a/b/1"), "one").unwrap();
        fs::write(path("a/b/2"), "two").unwrap();
        let go = |from: &str, to: &str| move_file(root, Path::new(from), Path::new(to));

        assert!(go("a/b/1", "a/b/2").unwrap_err().contains("exists"));
        assert_eq!(fs::read(path("a/b/2")).unwrap(), b"two");
        assert!(go("a/b/nothing", "x/y/z").is_err());
        assert!(!path("x").exists());
        // a file is in the way of a folder
        assert!(go("a/b/1", "a/b/2/3").is_err());

        go("a/b/1", "c/d/e/1").unwrap();
        assert!(path("a/b").exists(), "still holds a file");
        go("a/b/2", "c/2").unwrap();
        assert!(!path("a").exists());
        assert_eq!(fs::read(path("c/d/e/1")).unwrap(), b"one");
        go("c/d/e/1", "1").unwrap();
        assert!(!path("c/d").exists() && path("c/2").exists());
        assert!(root.exists());
    }
}
