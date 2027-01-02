//! Moves files within a library. Never overwrites anything.
//!
//! A part of the library can be on another drive, such as a folder for new music that is
//! mounted into it. Then the file is copied, and there is always a whole one, whatever
//! happens on the way:
//!
//! 1. The copy gets a hidden name beside its place, and is written to the disk.
//! 2. The original gets a hidden name: from now on, the copy is complete.
//! 3. The copy gets its name, and the original is deleted.
//!
//! [`repair`] can tell from the hidden files how far that has come.

use super::{context, copy_mode, copy_xattrs, sync_folder, Result, TEMP_PREFIX};
use crate::t;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::os::unix::fs::{fchown, MetadataExt};
use std::path::{Component, Path, PathBuf};

/// New files in such a folder get its group.
const SETGID: u32 = 0o2000;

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
    let moved = match fs::rename(&source, &target) {
        Err(e) if e.kind() == ErrorKind::CrossesDevices => across(&source, &target),
        r => r.map_err(|e| t!("moving the file: {}", e)),
    };
    if let Err(e) = moved {
        for dir in new.iter().rev() {
            let _ = fs::remove_dir(dir);
        }
        return Err(e);
    }
    sync_folder(&target);
    sync_folder(&source);
    remove_empty(root, from);
    Ok(())
}

/// The name of a file on its way, beside it. Its own name could be too long for more.
fn hidden(path: &Path, what: &str) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    let name = path.file_name().unwrap_or_default().as_bytes();
    // FNV-1a: it has to be the same after an update
    let hash = name.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    });
    path.with_file_name(format!("{TEMP_PREFIX}{what}-{hash:016x}.tmp"))
}

fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// To another drive.
fn across(source: &Path, target: &Path) -> Result<()> {
    let (copy, aside) = (hidden(target, "copy"), hidden(source, "moved"));
    let result = copy_to(source, &copy).and_then(|()| {
        context(t!("moving the file"), fs::rename(source, &aside))?;
        sync_folder(source);
        let named = match exists(target) {
            true => Err(t!("{} already exists", target.display())),
            false => context(t!("moving the file"), fs::rename(&copy, target)),
        };
        if named.is_err() {
            // before the copy goes, or it would look as if everything was done
            context(t!("moving the file"), fs::rename(&aside, source))?;
        }
        named
    });
    if result.is_err() {
        if !exists(&aside) {
            let _ = fs::remove_file(&copy);
        }
        return result;
    }
    sync_folder(target);
    // if that fails, the file is there twice, but one of them is hidden
    let _ = fs::remove_file(&aside);
    Ok(())
}

fn copy_to(source: &Path, copy: &Path) -> Result<()> {
    let mut old = context(t!("reading the file"), File::open(source))?;
    let was = context(t!("reading the file"), old.metadata())?;
    let mut new = context(t!("creating the new file"), File::create(copy))?;
    let size = context(t!("copying the file"), std::io::copy(&mut old, &mut new))?;
    copy_mode(&was, &new)?;
    // another drive may know neither owners nor attributes
    if fchown(&new, Some(was.uid()), Some(was.gid())).is_err() {
        // only root may give files away, but the group may still be ours
        let _ = fchown(&new, None, Some(was.gid()));
        copy_mode(&was, &new)?;
    }
    let _ = copy_xattrs(source, &old, &new);
    if let Ok(time) = was.modified() {
        let _ = new.set_times(fs::FileTimes::new().set_modified(time));
    }
    context(t!("writing to disk"), new.sync_all())?;
    let is = context(t!("reading the file"), fs::symlink_metadata(source))?;
    let same = |a: &fs::Metadata| (a.ino(), a.size(), a.mtime(), a.mtime_nsec());
    if size != was.size() || same(&is) != same(&was) {
        return Err(t!("another program is changing the file right now").to_owned());
    }
    Ok(())
}

/// A file of another user that we cannot give back to them becomes ours, with the same
/// content, group and permissions. Then it can be changed like any other.
pub fn adopt(path: &Path) -> Result<()> {
    let was = context(t!("reading the file"), fs::symlink_metadata(path))?;
    // with hard links, it would be there twice
    if !was.is_file() || was.nlink() > 1 {
        return Ok(());
    }
    let copy = hidden(path, "own");
    let probe = context(t!("creating the new file"), File::create(&copy))?;
    let ours = probe.metadata().is_ok_and(|m| m.uid() == was.uid());
    let result = match ours || fchown(&probe, Some(was.uid()), Some(was.gid())).is_ok() {
        true => context(t!("removing the file"), fs::remove_file(&copy)),
        false => take(path, &copy),
    };
    if result.is_err() {
        let _ = fs::remove_file(&copy);
    }
    result
}

fn take(path: &Path, copy: &Path) -> Result<()> {
    copy_to(path, copy)?;
    context(t!("replacing the file"), fs::rename(copy, path))?;
    sync_folder(path);
    Ok(())
}

/// After a crash: finishes a move to another drive, or takes it back.
pub fn repair(root: &Path, from: &Path, to: &Path) {
    let (source, target) = (root.join(from), root.join(to));
    let (copy, aside) = (hidden(&target, "copy"), hidden(&source, "moved"));
    if exists(&aside) {
        if exists(&target) && !exists(&copy) {
            let _ = fs::remove_file(&aside);
        } else if !exists(&source) {
            let _ = fs::rename(&aside, &source);
            sync_folder(&source);
        }
    }
    if !exists(&aside) {
        let _ = fs::remove_file(&copy);
    }
}

/// Creates the folder for a new file, like the one above it.
pub(super) fn folder_for(path: &Path) -> Result<()> {
    let there = path.ancestors().skip(1).find(|d| d.is_dir());
    let there = there.ok_or(t!("there is no folder for it"))?;
    create_folders(there, &there.join("x"), path).map(drop)
}

/// A folder in the library, with the owner and permissions of `root`.
pub fn new_folder(root: &Path, folder: &Path) -> Result<()> {
    create_folders(root, &root.join("x"), &folder.join("x")).map(drop)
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
        like(&d, &model);
        sync_folder(&d);
        done.push(d);
    }
    Ok(done)
}

/// Gives a new, empty folder the owner and permissions of another one, as far as possible.
fn like(dir: &Path, model: &fs::Metadata) {
    // only root may give folders away; then the present user keeps them
    let _ = std::os::unix::fs::chown(dir, Some(model.uid()), Some(model.gid()));
    let mode = || dir.metadata().map_or(0, |m| m.mode());
    let before = mode();
    if before == model.mode() {
        return;
    }
    let _ = fs::set_permissions(dir, model.permissions());
    // That new files inherit the group of the folder gets lost if we are not in that group.
    // Without it, no file in there could be changed. Only a new folder gets it back.
    if before & model.mode() & SETGID != 0 && mode() & SETGID == 0 && fs::remove_dir(dir).is_ok() {
        let _ = fs::create_dir(dir);
    }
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
    fn a_file_of_somebody_else_is_replaced_by_an_equal_one() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.mp3");
        fs::write(&file, "music").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o664)).unwrap();
        let old = fs::metadata(&file).unwrap();
        // our own stays as it is
        adopt(&file).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().ino(), old.ino());
        take(&file, &hidden(&file, "own")).unwrap();
        let new = fs::metadata(&file).unwrap();
        assert_ne!(new.ino(), old.ino());
        assert_eq!((new.mode(), new.gid()), (old.mode(), old.gid()));
        assert_eq!(new.modified().unwrap(), old.modified().unwrap());
        assert_eq!(fs::read(&file).unwrap(), b"music");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// Says most in a folder that hands on a group the user is not in:
    /// `mkdir -m 2777 t && chgrp 100 t`, then as somebody else with `TMPDIR=t`.
    #[test]
    fn new_folders_hand_on_the_group_like_the_old_ones() {
        use std::os::unix::fs::DirBuilderExt;
        for mode in [0o777, 0o700] {
            let dir = tempfile::tempdir().unwrap();
            let of = |p: &str| {
                let m = dir.path().join(p).metadata().unwrap();
                (m.gid(), m.mode() & SETGID)
            };
            let old = dir.path().join("Old");
            fs::DirBuilder::new().mode(mode).create(&old).unwrap();
            fs::write(old.join("1.mp3"), "music").unwrap();
            let was = of("Old");
            move_file(dir.path(), "Old/1.mp3".as_ref(), "A/New/1.mp3".as_ref()).unwrap();
            assert_eq!((of("A"), of("A/New")), (was, was), "{mode:o}");
        }
    }

    #[test]
    fn to_another_drive() {
        let dir = tempfile::tempdir().unwrap();
        // the tests of the CI may have only one drive, so this calls the part itself
        let path = |p: &str| dir.path().join(p);
        fs::create_dir_all(path("in")).unwrap();
        fs::create_dir_all(path("out")).unwrap();
        let (a, b) = (path("in/a.mp3"), path("out/b.mp3"));
        let files = || {
            let all = walkdir::WalkDir::new(dir.path()).into_iter().flatten();
            all.filter(|e| e.file_type().is_file()).count()
        };
        fs::write(&a, "music").unwrap();
        let old = fs::metadata(&a).unwrap();
        across(&a, &b).unwrap();
        let new = fs::metadata(&b).unwrap();
        assert_eq!(fs::read(&b).unwrap(), b"music");
        assert_eq!((old.mode(), old.mtime()), (new.mode(), new.mtime()));
        assert_eq!(files(), 1);

        // never over another file, and then everything is as it was
        fs::write(&a, "other").unwrap();
        assert!(across(&a, &b).is_err());
        assert_eq!(fs::read(&a).unwrap(), b"other");
        assert_eq!(fs::read(&b).unwrap(), b"music");
        assert_eq!(files(), 2);
    }

    /// Wherever it stops, there is one whole file afterwards.
    #[test]
    fn interrupted() {
        let dir = tempfile::tempdir().unwrap();
        let (root, from, to) = (dir.path(), Path::new("in/a"), Path::new("out/a"));
        let (source, target) = (root.join(from), root.join(to));
        let (copy, aside) = (hidden(&target, "copy"), hidden(&source, "moved"));
        for (there, done) in [
            (vec![(&source, "whole"), (&copy, "wh")], false),
            (vec![(&aside, "whole"), (&copy, "whole")], false),
            (vec![(&aside, "whole"), (&target, "whole")], true),
            (vec![(&target, "whole")], true),
            (vec![(&source, "whole")], false),
            // somebody else has taken the place in the meantime
            (
                vec![(&aside, "whole"), (&copy, "whole"), (&target, "other")],
                false,
            ),
        ] {
            let _ = fs::remove_dir_all(root.join("in"));
            let _ = fs::remove_dir_all(root.join("out"));
            fs::create_dir_all(root.join("in")).unwrap();
            fs::create_dir_all(root.join("out")).unwrap();
            for (path, text) in &there {
                fs::write(path, text).unwrap();
            }
            repair(root, from, to);
            let whole = if done { &target } else { &source };
            assert_eq!(fs::read(whole).unwrap(), b"whole", "{there:?}");
            assert!(!exists(&copy) && !exists(&aside), "{there:?}");
            assert_eq!(exists(&source), !done);
        }
    }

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
