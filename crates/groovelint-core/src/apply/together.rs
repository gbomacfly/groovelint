//! Changes the tags of several files at once.
//!
//! A drive that is busy lets everybody wait who wants to be sure that something is on it.
//! One file after the other, that adds up to several waits for each. So a group of files is
//! noted in the journal once, written side by side, and noted as done once. After a crash,
//! [`super::recover`] looks at each of them, as it does for a single one.

use super::{differs, refused, Direction, Moves};
use crate::db::{Db, Library, Result};
use crate::journal::{Change, Status, Values};
use crate::track::Track;
use crate::walk::{Entry, Stamp};
use crate::{i18n, read_track, trash};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

/// So many are noted at once. More would leave more to look at after a crash.
const GROUP: usize = 24;
/// So many are written at the same time.
const WRITERS: usize = 8;

pub(super) struct Item<'a> {
    change: &'a Change,
    library: &'a Library,
    place: PathBuf,
}

impl Item<'_> {
    fn path(&self) -> PathBuf {
        self.library.path.join(&self.place)
    }
}

/// The changes at the start of the list that can be made together: of tags, and of
/// different files.
pub(super) fn group<'a>(
    changes: &'a [Change],
    moves: &Moves,
    library: impl Fn(&Change) -> Option<&'a Library>,
) -> Vec<Item<'a>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for change in changes.iter().take(GROUP) {
        let Some(library) = library(change).filter(|_| change.plan.after.tags().is_some()) else {
            break;
        };
        let place = moves.present(change);
        if trash::is_in(&place) || !seen.insert((library.id, place.clone())) {
            break;
        }
        out.push(Item {
            change,
            library,
            place,
        });
    }
    out
}

/// Runs `work` on all items side by side; `step` hears which one is done.
fn each<T: Sync, R: Send>(
    items: &[T],
    mut step: impl FnMut(&T),
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let language = i18n::current();
    let mut out: Vec<Option<R>> = items.iter().map(|_| None).collect();
    let (sender, results) = mpsc::channel();
    std::thread::scope(|s| {
        for _ in 0..WRITERS.min(items.len()) {
            let (sender, next, work) = (sender.clone(), &next, &work);
            s.spawn(move || {
                i18n::set(language);
                while let Some((i, item)) = {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    items.get(i).map(|item| (i, item))
                } {
                    if sender.send((i, work(item))).is_err() {
                        return;
                    }
                }
            });
        }
        drop(sender);
        for (i, r) in results {
            out[i] = Some(r);
            step(&items[i]);
        }
    });
    // a thread that has panicked ends the scope with its panic, so nothing is missing here
    out.into_iter().flatten().collect()
}

/// How many have worked.
pub(super) fn change(
    db: &mut Db,
    items: &[Item<'_>],
    direction: Direction,
    mut step: impl FnMut(&Path),
) -> Result<usize> {
    let sides = |c: &'_ Change| match direction {
        Direction::Apply => (c.plan.before.clone(), c.plan.after.clone()),
        Direction::Undo => (c.plan.after.clone(), c.plan.before.clone()),
    };
    let (during, end) = match direction {
        Direction::Apply => (Status::Writing, Status::Done),
        Direction::Undo => (Status::Undoing, Status::Undone),
    };
    // what is in the files now, or why one is left alone
    let present = each(
        items,
        |_| {},
        |i| {
            let (from, to) = sides(i.change);
            let (current, _) = to.read(&i.path())?;
            // never overwrite what somebody has changed in the meantime
            match current.same(&to) || current.same(&from) {
                true => Ok(current),
                false => Err(differs(&current, &i.place)),
            }
        },
    );
    let ready: Vec<(&Item<'_>, std::result::Result<Values, String>)> =
        items.iter().zip(present).collect();
    let begun = ready.iter().filter_map(|(i, current)| {
        let current = current.as_ref().ok()?;
        let write = !current.same(&sides(i.change).1);
        let before = (direction == Direction::Apply).then_some(current);
        write.then_some((i.change.id, before))
    });
    db.begin(&begun.collect::<Vec<_>>(), during)?;
    let written = each(
        &ready,
        |(i, _)| step(&i.place),
        |(i, current)| {
            let (_, to) = sides(i.change);
            let path = i.path();
            if !current.as_ref().map_err(Clone::clone)?.same(&to) {
                to.write_tags(&path, i.change.id)
                    .unwrap_or_else(|| Err("not a change of tags".to_owned()))?;
            }
            // spares the next scan from reading the file again
            let entry = Stamp::of(&path).ok().map(|stamp| Entry {
                path: i.place.clone(),
                stamp,
            });
            Ok(entry.map(|e| (e, read_track(&path))))
        },
    );
    let mut ended: Vec<(i64, Status, Option<String>)> = Vec::new();
    let mut read: Vec<(i64, Entry, std::result::Result<Track, String>)> = Vec::new();
    for (item, result) in items.iter().zip(written) {
        let result: std::result::Result<_, String> = result;
        match result {
            Ok(file) => {
                ended.push((item.change.id, end, None));
                read.extend(file.map(|(e, t)| (item.library.id, e, t)));
            }
            Err(e) => ended.push((item.change.id, refused(direction), Some(e))),
        }
    }
    db.finish(&ended, &read)?;
    Ok(ended.iter().filter(|e| e.2.is_none()).count())
}
