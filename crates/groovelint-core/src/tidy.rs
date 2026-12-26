//! Keeps the database small. What can still be undone is only given up if somebody has
//! chosen that, never what is young, and never so that something younger cannot be undone.

use crate::db::{Db, Error, Result};
use crate::t;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

const DAY: i64 = 86_400;
/// What has been applied since is never given up, whatever the settings say.
pub const YOUNG_DAYS: u32 = 7;
/// Less is not worth writing the whole file again.
const WORTH: i64 = 16 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tidy {
    /// Once a day.
    pub automatic: bool,
    /// Previews that nobody has applied go after so many days; 0: never.
    pub preview_days: u32,
    /// After so many days, changes can no longer be undone; 0: always.
    pub undo_days: u32,
    /// If the data for undoing is larger, the oldest goes; 0: no limit.
    pub undo_megabytes: u32,
}

impl Default for Tidy {
    fn default() -> Self {
        Self {
            automatic: true,
            preview_days: 30,
            undo_days: 0,
            undo_megabytes: 0,
        }
    }
}

impl Tidy {
    pub fn check(&self) -> std::result::Result<(), String> {
        if self.undo_days != 0 && self.undo_days < 30 {
            return Err(t!("data for undoing has to stay for at least 30 days").to_owned());
        }
        if self.undo_megabytes != 0 && self.undo_megabytes < 50 {
            return Err(t!("the limit for undo data has to be at least 50 MB").to_owned());
        }
        Ok(())
    }

    pub fn gives_up_undo(&self) -> bool {
        self.undo_days > 0 || self.undo_megabytes > 0
    }
}

/// How many bytes each part has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Usage {
    /// What a scan would find again.
    pub music: i64,
    pub undo: i64,
    pub undo_runs: usize,
    pub previews: i64,
    pub preview_runs: usize,
    /// Kept by the file, but empty.
    pub free: i64,
    pub total: i64,
}

/// A run that goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Old {
    pub id: i64,
    pub title: String,
    pub created: i64,
    pub bytes: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub previews: Vec<Old>,
    /// Can no longer be undone afterwards.
    pub undo: Vec<Old>,
}

/// What has been done, for showing it later.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Done {
    pub at: i64,
    pub previews: usize,
    pub undo: usize,
    pub answers: usize,
    /// Of all files of the database together.
    pub before: u64,
    pub after: u64,
    pub problem: Option<String>,
}

struct Row {
    old: Old,
    started: bool,
    applied: i64,
    cleaned: i64,
    open: bool,
}

impl Db {
    /// Reads the size of every page, which takes a moment for large files.
    pub fn usage(&self) -> Result<Usage> {
        let one = |sql: &str| -> Result<i64> { Ok(self.conn.query_row(sql, [], |r| r.get(0))?) };
        let page = one("PRAGMA page_size")?;
        let mut out = Usage {
            free: one("PRAGMA freelist_count")? * page,
            total: one("PRAGMA page_count")? * page,
            ..Usage::default()
        };
        for r in self.weighed()? {
            if r.started {
                out.undo += r.old.bytes;
                out.undo_runs += usize::from(r.cleaned == 0);
            } else {
                out.previews += r.old.bytes;
                out.preview_runs += 1;
            }
        }
        out.music = (out.total - out.free - out.undo - out.previews).max(0);
        Ok(out)
    }

    /// All runs in their order, with their weight.
    fn weighed(&self) -> Result<Vec<Row>> {
        let mut q = self.conn.prepare(
            "SELECT r.id, r.title, r.created, r.started, r.applied, r.cleaned,
                coalesce((SELECT sum(length(library) + length(path) + length(before)
                    + length(after) + 60) FROM change WHERE run_id = r.id), 0)
                + coalesce((SELECT sum(length(data) + 80) FROM picture WHERE run_id = r.id), 0),
                EXISTS (SELECT 1 FROM change WHERE run_id = r.id
                    AND status IN ('planned', 'writing', 'undoing'))
             FROM run r ORDER BY r.id",
        )?;
        let rows = q.query_map([], |r| {
            Ok(Row {
                old: Old {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    created: r.get(2)?,
                    bytes: r.get(6)?,
                },
                started: r.get(3)?,
                applied: r.get(4)?,
                cleaned: r.get(5)?,
                open: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What would go now. `keep`: runs that somebody still works on.
    ///
    /// To undo a change, groovelint follows the file through all later moves. So only the
    /// beginning of the history may go: everything after the first run that stays, stays.
    pub fn plan_tidy(&self, tidy: &Tidy, now: i64, keep: &HashSet<i64>) -> Result<Plan> {
        let mut out = Plan::default();
        let all = self.weighed()?;
        let before = |days: u32| now - i64::from(days) * DAY;
        let is_old_preview = |r: &Row| {
            !r.started
                && tidy.preview_days > 0
                && r.old.created < before(tidy.preview_days)
                && !keep.contains(&r.old.id)
        };
        let mut left: i64 = all.iter().filter(|r| r.started).map(|r| r.old.bytes).sum();
        let limit = i64::from(tidy.undo_megabytes) << 20;
        let mut beginning = true;
        for r in all {
            if is_old_preview(&r) {
                out.previews.push(r.old);
                continue;
            }
            if r.cleaned > 0 || !beginning {
                continue;
            }
            let too_old = tidy.undo_days > 0 && r.applied < before(tidy.undo_days);
            let too_much = limit > 0 && left > limit;
            let goes = r.started
                && !r.open
                && !keep.contains(&r.old.id)
                && r.applied < before(YOUNG_DAYS)
                && (too_old || too_much);
            if goes {
                left -= r.old.bytes;
                out.undo.push(r.old);
            } else {
                beginning = false;
            }
        }
        Ok(out)
    }

    /// The runs stay in the list, so that nobody wonders. All or nothing.
    pub fn tidy(&mut self, plan: &Plan, now: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        for p in &plan.previews {
            // never what has been started meanwhile
            tx.execute("DELETE FROM run WHERE id = ?1 AND started = 0", [p.id])?;
        }
        for u in &plan.undo {
            // where a file has gone back to is needed by later changes
            tx.execute(
                "DELETE FROM change WHERE run_id = ?1
                 AND NOT (status = 'undone' AND after LIKE '{\"place%')",
                [u.id],
            )?;
            tx.execute("DELETE FROM picture WHERE run_id = ?1", [u.id])?;
            tx.execute("UPDATE run SET cleaned = ?2 WHERE id = ?1", [u.id, now])?;
        }
        tx.execute(
            "UPDATE match_result SET run = 0 WHERE run != 0
             AND run NOT IN (SELECT id FROM run WHERE cleaned = 0)",
            [],
        )?;
        tx.commit()?;
        self.tidy_heard()?;
        self.tidy_prints()?;
        self.tidy_checked()?;
        Ok(())
    }

    /// `Err`: the file is damaged, so nothing in it should be touched.
    pub fn healthy(&self) -> Result<()> {
        let sql = "PRAGMA quick_check(1)";
        let answer: String = self.conn.query_row(sql, [], |r| r.get(0))?;
        match answer.as_str() {
            "ok" => Ok(()),
            e => Err(Error::Message(t!("the database is damaged: {}", e))),
        }
    }

    pub fn remember_tidy(&self, done: &Done) -> Result<()> {
        let text = serde_json::to_string(done).map_err(|e| Error::Message(e.to_string()))?;
        let sql = "INSERT INTO tidied (at, text) VALUES (?1, ?2)";
        self.conn.execute(sql, params![done.at, text])?;
        let sql = "DELETE FROM tidied WHERE id NOT IN
                   (SELECT id FROM tidied ORDER BY id DESC LIMIT 20)";
        self.conn.execute(sql, [])?;
        Ok(())
    }

    /// The last ones, newest first.
    pub fn tidied(&self) -> Result<Vec<Done>> {
        let mut q = self
            .conn
            .prepare("SELECT text FROM tidied ORDER BY id DESC")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        let texts = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(texts
            .iter()
            .filter_map(|t| serde_json::from_str(t).ok())
            .collect())
    }

    pub fn last_tidy(&self) -> Result<Option<i64>> {
        let sql = "SELECT max(at) FROM tidied";
        let last: Option<Option<i64>> = self.conn.query_row(sql, [], |r| r.get(0)).optional()?;
        Ok(last.flatten())
    }
}

/// Writes the file again without its empty pages, if that is worth it. SQLite does it so
/// that the old contents are still there if the power fails. `room`: free on the disk.
/// Returns whether it has done something.
pub fn give_back(file: &Path, room: u64) -> Result<bool> {
    let c = Connection::open(file)?;
    c.busy_timeout(Duration::from_secs(30))?;
    // next to the database, see the start of the program; in memory it could be too large
    c.pragma_update(None, "temp_store", "FILE")?;
    let one = |sql: &str| -> Result<i64> { Ok(c.query_row(sql, [], |r| r.get(0))?) };
    let page = one("PRAGMA page_size")?;
    let (free, total) = (
        one("PRAGMA freelist_count")? * page,
        one("PRAGMA page_count")? * page,
    );
    if free < WORTH || free < total / 10 {
        return Ok(false);
    }
    // a new copy, and the log of the same size
    let needed = u64::try_from(total - free).unwrap_or(0) * 2 + (64 << 20);
    if room < needed {
        return Err(Error::Message(t!(
            "there is too little space on the disk to make the database smaller: {} MB are needed",
            needed >> 20
        )));
    }
    c.execute_batch("VACUUM")?;
    // the log becomes empty as well
    c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    let answer: String = c.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    match answer.as_str() {
        "ok" => Ok(true),
        e => Err(Error::Message(t!("the database is damaged: {}", e))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{Field, Fields};
    use crate::journal::{Plan as Change, Status, Values};

    const NOW: i64 = 2_000_000_000;

    fn tags(path: &str) -> Change {
        let of = |v: &str| Values::Tags(Fields::from([(Field::Title, vec![v.to_owned()])]));
        Change {
            library: "/music".into(),
            path: path.into(),
            before: of("old"),
            after: of("new"),
        }
    }

    /// Applied so many days ago, with so many bytes of pictures.
    fn run(db: &mut Db, title: &str, days: i64, bytes: usize, status: Status) -> i64 {
        let run = db.new_run(title, NOW - days * DAY, &[]).unwrap();
        let picture = vec![run as u8; bytes];
        db.extend_run(run, &[tags("a.mp3")], &[&picture]).unwrap();
        db.start_run(run).unwrap();
        let sql = "UPDATE run SET applied = ?2 WHERE id = ?1";
        db.conn
            .execute(sql, params![run, NOW - days * DAY])
            .unwrap();
        let sql = "UPDATE change SET status = ?2 WHERE run_id = ?1";
        db.conn.execute(sql, params![run, status.name()]).unwrap();
        run
    }

    fn titles(all: &[Old]) -> Vec<&str> {
        all.iter().map(|o| o.title.as_str()).collect()
    }

    fn rules(preview_days: u32, undo_days: u32, undo_megabytes: u32) -> Tidy {
        Tidy {
            automatic: true,
            preview_days,
            undo_days,
            undo_megabytes,
        }
    }

    #[test]
    fn nothing_that_can_be_undone_goes_by_itself() {
        let mut db = Db::in_memory().unwrap();
        run(&mut db, "ancient", 5000, 1 << 20, Status::Done);
        db.new_run("old preview", NOW - 31 * DAY, &[]).unwrap();
        db.new_run("new preview", NOW - 29 * DAY, &[]).unwrap();
        let busy = db.new_run("busy preview", NOW - 90 * DAY, &[]).unwrap();
        let plan = db
            .plan_tidy(&Tidy::default(), NOW, &HashSet::from([busy]))
            .unwrap();
        assert_eq!(titles(&plan.previews), ["old preview"]);
        assert!(plan.undo.is_empty());
        let plan = db.plan_tidy(&rules(0, 0, 0), NOW, &HashSet::new()).unwrap();
        assert_eq!(plan, Plan::default());
    }

    #[test]
    fn only_the_beginning_goes() {
        let mut db = Db::in_memory().unwrap();
        let none = HashSet::new();
        run(&mut db, "a", 100, 10, Status::Done);
        run(&mut db, "b", 90, 10, Status::Undone);
        // applied late, although it was planned early
        run(&mut db, "late", 3, 10, Status::Done);
        run(&mut db, "c", 80, 10, Status::Done);
        let plan = db.plan_tidy(&rules(30, 60, 0), NOW, &none).unwrap();
        assert_eq!(
            titles(&plan.undo),
            ["a", "b"],
            "c needs the history before it"
        );

        let mut db = Db::in_memory().unwrap();
        run(&mut db, "interrupted", 100, 10, Status::Writing);
        run(&mut db, "x", 90, 10, Status::Done);
        let plan = db.plan_tidy(&rules(30, 60, 0), NOW, &none).unwrap();
        assert!(plan.undo.is_empty());

        // a preview that stays may name files that later runs have moved
        let mut db = Db::in_memory().unwrap();
        db.new_run("preview", NOW - 20 * DAY, &[]).unwrap();
        run(&mut db, "x", 90, 10, Status::Done);
        let plan = db.plan_tidy(&rules(30, 60, 0), NOW, &none).unwrap();
        assert!(plan.undo.is_empty());
    }

    #[test]
    fn too_large() {
        let mut db = Db::in_memory().unwrap();
        for (title, days) in [("a", 50), ("b", 40), ("c", 30), ("d", 2)] {
            run(&mut db, title, days, 40 << 20, Status::Done);
        }
        let plan = db.plan_tidy(&rules(0, 0, 100), NOW, &HashSet::new());
        assert_eq!(titles(&plan.unwrap().undo), ["a", "b"]);
        let plan = db.plan_tidy(&rules(0, 0, 50), NOW, &HashSet::new());
        // the young one stays, however large it is
        assert_eq!(titles(&plan.unwrap().undo), ["a", "b", "c"]);
    }

    #[test]
    fn what_goes_stays_in_the_list_and_gives_its_space_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("g.db");
        let mut db = Db::open(&file).unwrap();
        let first = run(&mut db, "a", 100, 30 << 20, Status::Done);
        let second = run(&mut db, "b", 1, 10, Status::Done);
        let place = |p: &str| Values::Place {
            place: p.into(),
            instead: None,
        };
        let back = Change {
            before: place("a.mp3"),
            after: place("b.mp3"),
            ..tags("a.mp3")
        };
        db.extend_run(first, &[back], &[]).unwrap();
        let sql = "UPDATE change SET status = 'undone' WHERE status = 'planned'";
        db.conn.execute(sql, []).unwrap();
        let before = db.usage().unwrap();
        assert!(
            before.undo > 30 << 20 && before.undo_runs == 2,
            "{before:?}"
        );
        let plan = db.plan_tidy(&rules(30, 60, 0), NOW, &HashSet::new());
        db.tidy(&plan.unwrap(), NOW).unwrap();
        let after = db.usage().unwrap();
        assert!(after.undo < 10_000 && after.undo_runs == 1, "{after:?}");
        assert!(after.free > 29 << 20);
        let run = db.run(first).unwrap().unwrap();
        assert_eq!((run.title.as_str(), run.cleaned), ("a", NOW));
        // later changes find their file by this
        assert_eq!(run.count(Status::Undone), 1);
        assert_eq!(db.run(second).unwrap().unwrap().cleaned, 0);

        assert!(give_back(&file, 1000).is_err(), "too little space");
        assert!(give_back(&file, u64::MAX).unwrap());
        assert!(!give_back(&file, u64::MAX).unwrap(), "not worth it");
        assert!(file.metadata().unwrap().len() < 1 << 20);
        db.healthy().unwrap();
        assert_eq!(db.run(first).unwrap().unwrap().title, "a");
    }

    #[test]
    fn older_databases() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("g.db");
        let mut db = Db::open(&file).unwrap();
        run(&mut db, "a", 100, 10, Status::Done);
        db.conn
            .execute_batch(
                "ALTER TABLE run DROP COLUMN applied; ALTER TABLE run DROP COLUMN cleaned;",
            )
            .unwrap();
        drop(db);
        let db = Db::open(&file).unwrap();
        let applied: i64 = db
            .conn
            .query_row("SELECT applied - unixepoch() FROM run", [], |r| r.get(0))
            .unwrap();
        assert!(applied.abs() < 60, "nobody knows, so it counts as new");
    }

    #[test]
    fn limits() {
        assert!(Tidy::default().check().is_ok());
        assert!(!Tidy::default().gives_up_undo());
        assert!(rules(1, 5, 0).check().is_err());
        assert!(rules(1, 0, 5).check().is_err());
        assert!(rules(1, 30, 50).check().is_ok());
        let mut db = Db::in_memory().unwrap();
        let done = Done {
            at: 5,
            undo: 2,
            ..Done::default()
        };
        for _ in 0..25 {
            db.remember_tidy(&done).unwrap();
        }
        assert_eq!(db.tidied().unwrap().len(), 20);
        assert_eq!(db.last_tidy().unwrap(), Some(5));
        db.tidy(&Plan::default(), 1).unwrap();
    }
}
