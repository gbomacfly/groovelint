//! Carries out planned changes and takes them back.

use crate::db::{Db, Error, Library, Result};
use crate::edit::{self, Fields};
use crate::journal::{Change, Status};
use crate::read_track;
use crate::walk::{Entry, Stamp};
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
    writable: impl Fn(&Path) -> bool,
    progress: impl Fn(usize, usize),
) -> Result<Outcome> {
    let changes = db.changes_with(run, &[Status::Planned, Status::Failed])?;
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
    let current = match edit::read(&path, to.keys().copied()) {
        Ok(g) => g,
        Err(e) => {
            refuse(db, c, direction, &e)?;
            return Ok(false);
        }
    };
    if current != *to {
        // never overwrite what somebody has changed in the meantime
        if current != *from {
            let message = format!(
                "the file has other values by now ({}), so nothing was changed",
                describe(&current)
            );
            refuse(db, c, direction, &message)?;
            return Ok(false);
        }
        db.set_status(c.id, during, None)?;
        if let Err(e) = edit::write(&path, c.id, to) {
            refuse(db, c, direction, &e)?;
            return Ok(false);
        }
    }
    db.set_status(c.id, end, None)?;
    // spares the next scan from reading the file again
    if let Ok(stamp) = Stamp::of(&path) {
        let entry = Entry {
            path: c.plan.path.clone(),
            stamp,
        };
        db.save(library.id, &[(&entry, read_track(&path))])?;
    }
    Ok(true)
}

fn describe(fields: &Fields) -> String {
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
        let current = edit::read(&path, c.plan.after.keys().copied());
        let status = match (current, c.status) {
            (Ok(g), _) if g == c.plan.after => Status::Done,
            (Ok(_), Status::Undoing) => Status::Undone,
            // unreadable, perhaps not mounted: a second try will notice the real state
            (Err(_), Status::Undoing) => Status::Done,
            _ => Status::Planned,
        };
        db.set_status(
            c.id,
            status,
            Some("interrupted, state checked after the restart"),
        )?;
    }
    Ok(changes.len())
}
