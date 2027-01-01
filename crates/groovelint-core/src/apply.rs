//! Carries out planned changes and takes them back.

mod together;

use crate::db::{Db, Error, Library, Result};
use crate::edit::{self, id3v1, Fields};
use crate::journal::{Change, Plan, Status, Values};
use crate::sort::lists;
use crate::t;
use crate::trash;
use crate::walk::{Entry, Stamp};
use crate::{cover_size, is_cover, read_track};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub done: usize,
    pub failed: usize,
    /// Library, old and new place of files that were moved.
    pub moved: Vec<(PathBuf, PathBuf, PathBuf)>,
    /// Library, old place, and the file that takes its place, for what is in the trash now.
    pub replaced: Vec<(PathBuf, PathBuf, PathBuf)>,
}

/// Playlists and cue sheets by music folder, as the last scan has found them.
pub type Lists = HashMap<PathBuf, Vec<PathBuf>>;

/// How far a run is: how many of how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<'a> {
    /// Files are looked at before the first one is written.
    Checking(usize, usize),
    /// With the file that is done last or next.
    Changing(usize, usize, Option<&'a Path>),
}

/// Only what is being written counts.
fn writing(progress: impl Fn(usize, usize)) -> impl Fn(Step<'_>) {
    move |step| {
        if let Step::Changing(done, total, _) = step {
            progress(done, total);
        }
    }
}

/// Applies everything that is planned or has failed before. If files move, the whole
/// library is searched for playlists that name them.
pub fn apply(
    db: &mut Db,
    run: i64,
    sync: id3v1::Sync,
    writable: impl Fn(&Path) -> bool,
    progress: impl Fn(usize, usize),
) -> Result<Outcome> {
    let progress = writing(progress);
    apply_with(db, run, sync, &Lists::new(), |_| false, writable, progress)
}

/// The same without searching in the folders that are in `lists`. Files of other users become
/// ours if `adopts` says so for their path in the music folder.
pub fn apply_with(
    db: &mut Db,
    run: i64,
    sync: id3v1::Sync,
    lists: &Lists,
    adopts: impl Fn(&Path) -> bool,
    writable: impl Fn(&Path) -> bool,
    progress: impl Fn(Step<'_>),
) -> Result<Outcome> {
    let mut changes = db.changes_with(run, &[Status::Planned, Status::Failed])?;
    let moves = Moves::new(db)?;
    for c in &changes {
        let path = moves.present(c);
        if adopts(&path) && writable(&c.plan.library) {
            // if that fails, so will the change itself, which then says why
            let _ = edit::adopt(&c.plan.library.join(path));
        }
    }
    let total = changes.len();
    for (i, c) in changes.iter_mut().enumerate() {
        progress(Step::Checking(i, total));
        extend(db, c, sync, &moves)?;
    }
    db.start_run(run)?;
    process(
        db,
        run,
        &changes,
        Direction::Apply,
        lists,
        writable,
        progress,
    )
}

/// Takes back a whole run or a single change of it.
pub fn undo(
    db: &mut Db,
    run: i64,
    only: Option<i64>,
    writable: impl Fn(&Path) -> bool,
    progress: impl Fn(usize, usize),
) -> Result<Outcome> {
    let progress = writing(progress);
    undo_with(db, run, only, &Lists::new(), writable, progress)
}

/// The same without searching in the folders that are in `lists`.
pub fn undo_with(
    db: &mut Db,
    run: i64,
    only: Option<i64>,
    lists: &Lists,
    writable: impl Fn(&Path) -> bool,
    progress: impl Fn(Step<'_>),
) -> Result<Outcome> {
    let mut changes = db.changes_with(run, &[Status::Done])?;
    if let Some(id) = only {
        // its lyrics and cue sheet go back with it
        let near = db.beside_track(id)?;
        changes.retain(|c| c.id == id || near.contains(&c.id));
    }
    // it is young again
    db.start_run(run)?;
    // the last move may have taken the place the first one left
    changes.reverse();
    process(
        db,
        run,
        &changes,
        Direction::Undo,
        lists,
        writable,
        progress,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Apply,
    Undo,
}

fn process(
    db: &mut Db,
    run: i64,
    changes: &[Change],
    direction: Direction,
    lists: &Lists,
    writable: impl Fn(&Path) -> bool,
    progress: impl Fn(Step<'_>),
) -> Result<Outcome> {
    let libraries = db.libraries()?;
    let mut moves = Moves::new(db)?;
    let mut outcome = Outcome::default();
    db.durable(true)?;
    let known = |c: &Change| libraries.iter().find(|l| l.path == c.plan.library);
    // files that have been changed together with an earlier one
    let mut together = 0;
    let result = changes.iter().enumerate().try_for_each(|(i, c)| {
        if together > 0 {
            together -= 1;
            return Ok(());
        }
        let place = moves.present(c);
        progress(Step::Changing(i, changes.len(), Some(&place)));
        let group = together::group(&changes[i..], &moves, |c| {
            known(c).filter(|l| writable(&l.path))
        });
        if !group.is_empty() {
            let mut at = i;
            let done = together::change(db, &group, direction, |place| {
                at += 1;
                progress(Step::Changing(at, changes.len(), Some(place)));
            })?;
            outcome.done += done;
            outcome.failed += group.len() - done;
            together = group.len() - 1;
            return Ok(());
        }
        let library = known(c);
        let checked = match library {
            None => Err(t!("this music folder is no longer known").to_owned()),
            Some(l) if !writable(&l.path) => {
                Err(t!("changing files is not allowed for this music folder").to_owned())
            }
            Some(l) => Ok(l),
        };
        let ok = match checked {
            Ok(library) => match &c.plan.after {
                Values::Place { place, .. } => {
                    let new = Path::new(place);
                    let went = relocate(db, library, c, new, direction, &mut moves)?;
                    let ok = went.is_some();
                    let bin = trash::is_in(new);
                    if let (
                        Some((from, _)),
                        Values::Place { instead, .. },
                        true,
                        Direction::Apply,
                    ) = (&went, &c.plan.after, bin, direction)
                    {
                        // playlists name the file that stays, and never one in the trash
                        let stays = instead.as_ref().map(PathBuf::from);
                        let stays = stays.filter(|i| i.is_relative());
                        let library = || library.path.clone();
                        outcome
                            .replaced
                            .extend(stays.map(|i| (library(), from.clone(), i)));
                    }
                    let moved = went.filter(|_| !bin);
                    outcome
                        .moved
                        .extend(moved.map(|(from, to)| (library.path.clone(), from, to)));
                    ok
                }
                Values::Version { .. } if direction == Direction::Apply => {
                    let mut c = c.clone();
                    with_heads(db, &mut c, &moves)?;
                    one(db, library, &c, direction, &moves)?
                }
                _ => one(db, library, c, direction, &moves)?,
            },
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
    let result =
        result.and_then(|()| lists_follow(db, run, changes, direction, lists, &mut outcome));
    db.durable(false)?;
    result?;
    Ok(outcome)
}

/// Playlists and cue sheets get the new paths of what has really been moved. That is a
/// change of its own, at the end of the run.
fn lists_follow(
    db: &mut Db,
    run: i64,
    changes: &[Change],
    direction: Direction,
    known_lists: &Lists,
    outcome: &mut Outcome,
) -> Result<()> {
    for library in db.libraries()? {
        let all = outcome.moved.iter().chain(&outcome.replaced);
        let here = all.filter(|m| m.0 == library.path);
        let map: HashMap<PathBuf, PathBuf> = here.map(|(_, a, b)| (a.clone(), b.clone())).collect();
        if map.is_empty() {
            continue;
        }
        let known = Moves::new(db)?;
        // undoing has already restored these to what they were before the moves
        let mut restored = HashSet::new();
        if direction == Direction::Undo {
            let undone = db.changes_with(run, &[Status::Undone])?;
            let undone = undone.iter().filter(|c| {
                c.plan.library == library.path
                    && matches!(c.plan.after, Values::File { .. })
                    && changes.iter().any(|d| d.id == c.id)
            });
            restored.extend(undone.map(|c| known.present(c)));
        }
        let last = db.last_change()?;
        let here = known_lists.get(&library.path).map(Vec::as_slice);
        for (path, old, new) in lists::adapt(&library.path, &map, &restored, here) {
            let plan = Plan {
                library: library.path.clone(),
                path,
                before: Values::file(Some(&old)),
                after: Values::file(Some(&new)),
            };
            db.extend_run(run, &[plan], &[&old, &new])?;
        }
        let new = db.changes_with(run, &[Status::Planned])?;
        for c in new.iter().filter(|c| c.id > last) {
            if one(db, &library, c, Direction::Apply, &known)? {
                outcome.done += 1;
            } else {
                outcome.failed += 1;
            }
        }
    }
    Ok(())
}

/// Adds to a change of tags what only the file itself knows: ID3v1 as wished, and the
/// exact entries of FLAC and Ogg files, so that undoing restores them. If that fails, so
/// will the change itself, which then says why.
fn extend(db: &Db, c: &mut Change, sync: id3v1::Sync, moves: &Moves) -> Result<()> {
    let Values::Tags(tags) = &c.plan.after else {
        return Ok(());
    };
    let path = c.plan.library.join(moves.present(c));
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

/// The old and the new tag, so that undoing restores every byte. Another change of this
/// run may have come before, so this waits until it is the turn of the file.
fn with_heads(db: &Db, c: &mut Change, moves: &Moves) -> Result<()> {
    let (Values::Version { id3v2: old, .. }, Values::Version { id3v2: new, .. }) =
        (&c.plan.before, &c.plan.after)
    else {
        return Ok(());
    };
    let path = c.plan.library.join(moves.present(c));
    if edit::id3v2_version(&path) != Some(*old) {
        return Ok(());
    }
    if let Ok((a, b)) = edit::converted(&path, *new) {
        let with = |id3v2: &u8, head| Values::Version {
            id3v2: *id3v2,
            head: Some(Box::new(head)),
        };
        let (before, after) = (with(old, a), with(new, b));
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
fn refused(direction: Direction) -> Status {
    match direction {
        Direction::Apply => Status::Failed,
        Direction::Undo => Status::Done,
    }
}

fn refuse(db: &Db, c: &Change, direction: Direction, message: &str) -> Result<()> {
    db.set_status(c.id, refused(direction), Some(message))
}

/// Where files have been moved to. A change knows the path its file had at that time.
struct Moves {
    /// In their order: number of the change, library, old and new place, still valid.
    all: Vec<(i64, PathBuf, PathBuf, PathBuf, bool)>,
    known: HashMap<i64, usize>,
    from: HashMap<PathBuf, Vec<usize>>,
    to: HashMap<PathBuf, Vec<usize>>,
}

impl Moves {
    fn new(db: &Db) -> Result<Self> {
        let mut out = Self {
            all: Vec::new(),
            known: HashMap::new(),
            from: HashMap::new(),
            to: HashMap::new(),
        };
        for c in db.moves()? {
            if let Values::Place { place, .. } = &c.plan.after {
                out.set(&c, &c.plan.path, Path::new(place), c.status == Status::Done);
            }
        }
        Ok(out)
    }

    fn set(&mut self, c: &Change, old: &Path, new: &Path, valid: bool) {
        if let Some(i) = self.known.get(&c.id) {
            self.all[*i].4 = valid;
            return;
        }
        let i = self.all.len();
        self.known.insert(c.id, i);
        let (library, old) = (c.plan.library.clone(), old.to_path_buf());
        self.from.entry(old.clone()).or_default().push(i);
        self.to.entry(new.to_path_buf()).or_default().push(i);
        self.all
            .push((c.id, library, old, new.to_path_buf(), valid));
    }

    /// The next move of the file that was here when change `since` was made.
    fn onward(&self, library: &Path, at: &Path, since: i64) -> Option<(i64, &Path)> {
        let all = self.from.get(at)?.iter().map(|i| &self.all[*i]);
        let mut later = all.filter(|m| m.4 && m.0 > since && m.1 == library);
        later.next().map(|m| (m.0, m.3.as_path()))
    }

    /// Where the file of this change is by now.
    fn present(&self, c: &Change) -> PathBuf {
        let library = &c.plan.library;
        let (mut at, mut since) = (c.plan.path.clone(), c.id);
        // more steps than anybody sorts, but no endless loop
        for _ in 0..1000 {
            while let Some((id, new)) = self.onward(library, &at, since) {
                (at, since) = (new.to_path_buf(), id);
            }
            if library.join(&at).symlink_metadata().is_ok() {
                break;
            }
            // the move that had brought it here has been undone since
            let undone = self.to.get(&at).into_iter().flatten().rev();
            let undone = undone.map(|i| &self.all[*i]);
            let mut undone = undone.filter(|m| !m.4 && m.0 < since && &m.1 == library);
            match undone.next() {
                Some(m) => at.clone_from(&m.2),
                // or the change was planned before the move and is made after it
                None => match self.onward(library, &at, 0) {
                    Some((id, new)) => (at, since) = (new.to_path_buf(), id),
                    None => break,
                },
            }
        }
        at
    }
}

/// Moves a file to its new place, or back.
fn relocate(
    db: &mut Db,
    library: &Library,
    c: &Change,
    new: &Path,
    direction: Direction,
    moves: &mut Moves,
) -> Result<Option<(PathBuf, PathBuf)>> {
    let (from, to, during, end) = match direction {
        Direction::Apply => (
            moves.present(c),
            new.to_path_buf(),
            Status::Writing,
            Status::Done,
        ),
        Direction::Undo => {
            if moves.onward(&library.path, new, c.id).is_some() {
                let message = t!("the file has been moved again since; undo that first");
                refuse(db, c, direction, message)?;
                return Ok(None);
            }
            let from = new.to_path_buf();
            (from, c.plan.path.clone(), Status::Undoing, Status::Undone)
        }
    };
    let bin = trash::is_in(new);
    if bin {
        let problem = match (direction, &c.plan.after) {
            (
                Direction::Apply,
                Values::Place {
                    instead: Some(stays),
                    ..
                },
            ) => trash::stays(&library.path.join(stays)).err(),
            (Direction::Undo, _) if db.is_deleted(c.id)? => {
                Some(t!("the file was deleted from the trash for good").to_owned())
            }
            _ => None,
        };
        if let Some(e) = problem {
            refuse(db, c, direction, &e)?;
            return Ok(None);
        }
        if direction == Direction::Apply {
            // before the move, so that a crash cannot lose it
            db.remember_trashed(c.id, library.id, &from)?;
        }
    }
    db.set_status(c.id, during, None)?;
    if let Err(e) = edit::move_file(&library.path, &from, &to) {
        refuse(db, c, direction, &e)?;
        return Ok(None);
    }
    db.set_status(c.id, end, None)?;
    if direction == Direction::Apply && from != c.plan.path {
        db.set_source(c.id, &from)?;
    }
    moves.set(c, &from, new, direction == Direction::Apply);
    match (bin, direction) {
        (true, Direction::Apply) => db.forget_file(library.id, &from)?,
        (true, Direction::Undo) => db.back_from_trash(library, c.id, &to)?,
        _ => {
            if let Ok(stamp) = Stamp::of(&library.path.join(&to)) {
                db.move_file(library.id, &from, &to, stamp)?;
            }
        }
    }
    Ok(Some((from, to)))
}

fn one(
    db: &mut Db,
    library: &Library,
    c: &Change,
    direction: Direction,
    moves: &Moves,
) -> Result<bool> {
    let (from, to, during, end) = match direction {
        Direction::Apply => (&c.plan.before, &c.plan.after, Status::Writing, Status::Done),
        Direction::Undo => (
            &c.plan.after,
            &c.plan.before,
            Status::Undoing,
            Status::Undone,
        ),
    };
    let place = moves.present(c);
    if trash::is_in(&place) {
        let message = t!("the file is in the trash; restore it first");
        refuse(db, c, direction, message)?;
        return Ok(false);
    }
    let path = library.path.join(&place);
    let (current, pictures) = match to.read(&path) {
        Ok(c) => c,
        Err(e) => {
            refuse(db, c, direction, &e)?;
            return Ok(false);
        }
    };
    let (current, pictures) = match &current {
        // only the expected tag itself can tell whether the file still has it
        Values::Version { .. } if !current.same(to) => match from.read(&path) {
            Ok(c) => c,
            Err(e) => {
                refuse(db, c, direction, &e)?;
                return Ok(false);
            }
        },
        _ => (current, pictures),
    };
    if let (true, Direction::Apply, Values::Version { .. }) = (current.same(to), direction, to) {
        // without the old tag, this could never be undone
        let message = t!("the file has this version already");
        db.set_status(c.id, Status::Skipped, Some(message))?;
        return Ok(true);
    }
    if !current.same(to) {
        // never overwrite what somebody has changed in the meantime
        if !current.same(from) {
            let message = differs(&current, &place);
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
        if is_cover(&place) {
            let cover = file.as_ref().and_then(|_| Stamp::of(&path).ok());
            db.save_cover(library.id, &place, cover, cover_size(&path))?;
        }
    } else if let Ok(stamp) = Stamp::of(&path) {
        let entry = Entry { path: place, stamp };
        db.save(library.id, &[(&entry, read_track(&path))], |e| {
            (e.time(), None)
        })?;
    }
    Ok(true)
}

/// Why a file is left alone that is neither as before nor as planned.
fn differs(current: &Values, place: &Path) -> String {
    match current {
        v if v.tags().is_some() => t!(
            "the file has other values by now ({}), so nothing was changed",
            describe(current)
        ),
        Values::Version { .. } => {
            t!("the tag has been changed since, so nothing was changed").to_owned()
        }
        _ if !is_cover(place) => {
            t!("the file has other contents by now, so nothing was changed").to_owned()
        }
        _ => t!("there is another cover by now, so nothing was changed").to_owned(),
    }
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
    let moves = Moves::new(db)?;
    for c in &changes {
        if let Values::Place { place, .. } = &c.plan.after {
            let new = Path::new(place);
            match c.status {
                Status::Undoing => edit::repair(&c.plan.library, new, &c.plan.path),
                _ => {
                    edit::repair(&c.plan.library, &c.plan.path, new);
                    edit::repair(&c.plan.library, &moves.present(c), new);
                }
            }
            let there = |p: &Path| c.plan.library.join(p).symlink_metadata().is_ok();
            // where it came from; its old name, if nothing else was moved since
            let old = match c.status {
                Status::Undoing => c.plan.path.clone(),
                _ => moves.present(c),
            };
            let status = match (there(&old), there(new), c.status) {
                (true, _, Status::Undoing) => Status::Undone,
                (_, _, Status::Undoing) => Status::Done,
                (false, true, _) => Status::Done,
                _ => Status::Planned,
            };
            db.set_status(
                c.id,
                status,
                Some(t!("interrupted, state checked afterwards")),
            )?;
            continue;
        }
        let path = c.plan.library.join(moves.present(c));
        let _ = std::fs::remove_file(edit::temp_file(&path, c.id));
        let current = c.plan.after.read(&path).map(|(v, _)| v);
        let status = match (current, c.status) {
            (Ok(v), _) if v.same(&c.plan.after) => Status::Done,
            (Ok(_), Status::Undoing) => Status::Undone,
            // unreadable, perhaps not mounted: a second try will notice the real state
            (Err(_), Status::Undoing) => Status::Done,
            _ => Status::Planned,
        };
        db.set_status(
            c.id,
            status,
            Some(t!("interrupted, state checked afterwards")),
        )?;
    }
    Ok(changes.len())
}
