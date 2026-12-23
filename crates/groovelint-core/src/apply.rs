//! Carries out planned changes and takes them back.

use crate::db::{Db, Error, Library, Result};
use crate::edit::{self, id3v1, Fields};
use crate::journal::{Change, Status, Values};
use crate::walk::{Entry, Stamp};
use crate::{cover_size, read_track};
use std::path::Path;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub done: usize,
    pub failed: usize,
}

/// Applies everything that is planned or has failed before.
pub fn apply(
    db: &mut Db,
    run: i64,
    sync: id3v1::Sync,
    writable: impl Fn(&Path) -> bool,
    progress: impl Fn(usize, usize),
) -> Result<Outcome> {
    let mut changes = db.changes_with(run, &[Status::Planned, Status::Failed])?;
    for c in &mut changes {
        extend(db, c, sync)?;
    }
    db.start_run(run)?;
    process(db, &changes, Direction::Apply, writable, progress)
}

/// Takes back a whole run or a single change of it.
pub fn undo(
    db: &mut Db,
    run: i64,
    only: Option<i64>,
    writable: impl Fn(&Path) -> bool,
    progress: impl Fn(usize, usize),
) -> Result<Outcome> {
    let mut changes = db.changes_with(run, &[Status::Done])?;
    changes.retain(|c| only.is_none_or(|id| c.id == id));
    process(db, &changes, Direction::Undo, writable, progress)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Apply,
    Undo,
}

fn process(
    db: &mut Db,
    changes: &[Change],
    direction: Direction,
    writable: impl Fn(&Path) -> bool,
    progress: impl Fn(usize, usize),
) -> Result<Outcome> {
    let libraries = db.libraries()?;
    let mut outcome = Outcome::default();
    db.durable(true)?;
    let result = changes.iter().enumerate().try_for_each(|(i, c)| {
        progress(i, changes.len());
        let library = libraries.iter().find(|l| l.path == c.plan.library);
        let checked = match library {
            None => Err("this music folder is no longer known".to_owned()),
            Some(l) if !writable(&l.path) => {
                Err("changing files is not allowed for this music folder".to_owned())
            }
            Some(l) => Ok(l),
        };
        let ok = match checked {
            Ok(library) => one(db, library, c, direction)?,
            Err(message) => {
                refuse(db, c, direction, &message)?;
                false
            }
        };
        if ok {
            outcome.done += 1;
        } else {
            outcome.failed += 1;
        }
        Ok::<_, Error>(())
    });
    db.durable(false)?;
    result?;
    Ok(outcome)
}

/// Adds to a change of tags what only the file itself knows: ID3v1 as wished, and the
/// exact entries of FLAC and Ogg files, so that undoing restores them. If that fails, so
/// will the change itself, which then says why.
fn extend(db: &Db, c: &mut Change, sync: id3v1::Sync) -> Result<()> {
    let Values::Tags(tags) = &c.plan.after else {
        return Ok(());
    };
    let path = c.plan.library.join(&c.plan.path);
    let mp3 = edit::is_mp3(&path);
    if mp3 && sync == id3v1::Sync::Off {
        return Ok(());
    }
    // a file that has changed since the preview must be refused as always
    let as_planned = c
        .plan
        .before
        .read(&path)
        .is_ok_and(|(v, _)| v.same(&c.plan.before));
    if !as_planned {
        return Ok(());
    }
    let extended = if mp3 {
        id3v1::extend(&path, tags, sync).ok().flatten()
    } else {
        items(&c.plan.before, tags, &path)
    };
    if let Some((before, after)) = extended {
        db.set_plan(c.id, &before, &after)?;
        (c.plan.before, c.plan.after) = (before, after);
    }
    Ok(())
}

fn items(before: &Values, after: &Fields, path: &Path) -> Option<(Values, Values)> {
    let (old, new) = edit::items(path, after).ok()??;
    let with = |tags: &Fields, items| Values::Items {
        tags: tags.clone(),
        items,
    };
    Some((with(before.tags()?, old), with(after, new)))
}

/// A change that could not be undone is still applied.
fn refuse(db: &Db, c: &Change, direction: Direction, message: &str) -> Result<()> {
    let status = match direction {
        Direction::Apply => Status::Failed,
        Direction::Undo => Status::Done,
    };
    db.set_status(c.id, status, Some(message))
}

fn one(db: &mut Db, library: &Library, c: &Change, direction: Direction) -> Result<bool> {
    let (from, to, during, end) = match direction {
        Direction::Apply => (&c.plan.before, &c.plan.after, Status::Writing, Status::Done),
        Direction::Undo => (
            &c.plan.after,
            &c.plan.before,
            Status::Undoing,
            Status::Undone,
        ),
    };
    let path = library.path.join(&c.plan.path);
    let (current, pictures) = match to.read(&path) {
        Ok(c) => c,
        Err(e) => {
            refuse(db, c, direction, &e)?;
            return Ok(false);
        }
    };
    if !current.same(to) {
        // never overwrite what somebody has changed in the meantime
        if !current.same(from) {
            let message = match &current {
                v if v.tags().is_some() => format!(
                    "the file has other values by now ({}), so nothing was changed",
                    describe(&current)
                ),
                _ => "there is another cover by now, so nothing was changed".to_owned(),
            };
            refuse(db, c, direction, &message)?;
            return Ok(false);
        }
        match direction {
            Direction::Apply => db.set_before(c, &current, &pictures)?,
            Direction::Undo => db.set_status(c.id, during, None)?,
        }
        if let Err(e) = to.write(db, c.run, &path, c.id)? {
            refuse(db, c, direction, &e)?;
            return Ok(false);
        }
    }
    db.set_status(c.id, end, None)?;
    // spares the next scan from reading the file again
    if let Values::File { file } = to {
        let cover = file.as_ref().and_then(|_| Stamp::of(&path).ok());
        db.save_cover(library.id, &c.plan.path, cover, cover_size(&path))?;
    } else if let Ok(stamp) = Stamp::of(&path) {
        let entry = Entry {
            path: c.plan.path.clone(),
            stamp,
        };
        db.save(library.id, &[(&entry, read_track(&path))])?;
    }
    Ok(true)
}

fn describe(values: &Values) -> String {
    let Some(fields) = values.tags() else {
        return String::new();
    };
    let parts = fields
        .iter()
        .map(|(f, v)| format!("{}: {:?}", f.name(), v.join(", ")));
    parts.collect::<Vec<_>>().join(", ")
}

/// Cleans up after a crash: a file is either still the old one or already the new
/// one, because it is replaced in a single step.
pub fn recover(db: &Db) -> Result<usize> {
    let changes = db.interrupted()?;
    for c in &changes {
        let path = c.plan.library.join(&c.plan.path);
        let _ = std::fs::remove_file(edit::temp_file(&path, c.id));
        let current = c.plan.after.read(&path).map(|(v, _)| v);
        let status = match (current, c.status) {
            (Ok(v), _) if v.same(&c.plan.after) => Status::Done,
            (Ok(_), Status::Undoing) => Status::Undone,
            // unreadable, perhaps not mounted: a second try will notice the real state
            (Err(_), Status::Undoing) => Status::Done,
            _ => Status::Planned,
        };
        db.set_status(c.id, status, Some("interrupted, state checked afterwards"))?;
    }
    Ok(changes.len())
}
