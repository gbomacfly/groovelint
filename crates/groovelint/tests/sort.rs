//! Sorting whole folders and taking it back, on generated music.

use groovelint_core::apply::{apply, recover, undo, Outcome};
use groovelint_core::db::{Db, Library};
use groovelint_core::edit::{self, id3v1::Sync, Field};
use groovelint_core::journal::{Plan, Status, Values};
use groovelint_core::scan::scan;
use groovelint_core::sort::{plan, Sort, Sorted, Which, PRESETS};
use groovelint_testlib::generate::{generate, Options};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

struct Music {
    _dir: tempfile::TempDir,
    root: PathBuf,
    db: Db,
    library: Library,
}

type Snapshot = BTreeMap<PathBuf, Option<Vec<u8>>>;

impl Music {
    fn new(seed: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("music");
        let opts = Options {
            tracks: 240,
            seed,
            defect_percent: 40,
        };
        generate(&root, &opts).unwrap();
        Self::of(dir, root)
    }

    fn of(dir: tempfile::TempDir, root: PathBuf) -> Self {
        let mut db = Db::in_memory().unwrap();
        let library = db.add_library(&root).unwrap();
        scan(&mut db, &library, false, |_, _| ()).unwrap();
        Self {
            _dir: dir,
            root,
            db,
            library,
        }
    }

    fn snapshot(&self) -> Snapshot {
        let all = walkdir::WalkDir::new(&self.root).min_depth(1);
        all.into_iter()
            .map(|e| {
                let e = e.unwrap();
                let path = e.path().strip_prefix(&self.root).unwrap().to_path_buf();
                let file = e.file_type().is_file();
                (path, file.then(|| fs::read(e.path()).unwrap()))
            })
            .collect()
    }

    fn plan(&self, sort: &Sort) -> Sorted {
        let files = self.db.files(self.library.id).unwrap();
        plan(&self.root, &files, sort, Which::Below(Path::new(""))).unwrap()
    }

    fn run(&mut self, plans: &[Plan]) -> i64 {
        self.db.add_run("test", 0, &[], plans).unwrap()
    }

    fn apply(&mut self, run: i64) -> Outcome {
        apply(&mut self.db, run, Sync::Off, |_| true, |_, _| ()).unwrap()
    }

    fn undo(&mut self, run: i64, only: Option<i64>) -> Outcome {
        undo(&mut self.db, run, only, |_| true, |_, _| ()).unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn text(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }
}

/// Contents of everything but playlists, without paths.
fn contents(s: &Snapshot) -> Vec<&[u8]> {
    let files = s
        .iter()
        .filter(|(p, _)| p.extension() != Some("m3u".as_ref()));
    let mut out: Vec<&[u8]> = files.filter_map(|(_, c)| c.as_deref()).collect();
    out.sort();
    out
}

/// The files a playlist leads to.
fn entries(root: &Path, list: &Path) -> Vec<Vec<u8>> {
    let folder = root.join(list).parent().unwrap().to_path_buf();
    let text = fs::read_to_string(root.join(list)).unwrap();
    let read = |l: &str| fs::read(folder.join(l)).unwrap_or_else(|e| panic!("{l}: {e}"));
    text.lines().map(read).collect()
}

#[test]
fn sorting_loses_nothing_and_can_be_undone() {
    for (seed, (preset, ..)) in (1..).zip(PRESETS.iter().cycle().take(8)) {
        let mut m = Music::new(seed);
        let sort = Sort::preset(preset).unwrap();
        let files = m.db.files(m.library.id).unwrap();
        // something beside every fifth track, and a playlist with everything
        for f in files.iter().step_by(5) {
            let path = f.path.with_extension("lrc");
            m.write(path.to_str().unwrap(), &format!("words of {path:?}"));
        }
        let all: Vec<_> = files.iter().map(|f| f.path.to_str().unwrap()).collect();
        m.write("all.m3u", &all.join("\n"));
        let up: Vec<_> = all.iter().map(|p| format!("../{p}")).collect();
        m.write("Lists/all.m3u", &up.join("\n"));
        let before = m.snapshot();
        let sounds = entries(&m.root, Path::new("all.m3u"));

        let sorted = m.plan(&sort);
        assert!(sorted.plans.len() > 40, "{}", sorted.plans.len());
        let run = m.run(&sorted.plans);
        let o = m.apply(run);
        assert_eq!(
            (o.failed, o.done),
            (0, sorted.plans.len() + 2),
            "{preset} {seed}"
        );
        let after = m.snapshot();
        assert_eq!(contents(&before), contents(&after));
        for list in ["all.m3u", "Lists/all.m3u"] {
            assert!(entries(&m.root, Path::new(list)) == sounds, "{list}");
        }
        // no empty folders are left
        for (dir, _) in after.iter().filter(|(_, c)| c.is_none()) {
            let used = after.iter().any(|(p, c)| c.is_some() && p.starts_with(dir));
            assert!(used, "{dir:?}");
        }
        // the database knows the new places, and everything is where it belongs
        let s = scan(&mut m.db, &m.library, false, |_, _| ()).unwrap();
        assert_eq!((s.read, s.removed), (0, 0));
        let again = m.plan(&sort);
        let moves: Vec<_> = again.plans.iter().map(|p| (&p.path, &p.after)).collect();
        assert!(moves.is_empty(), "{preset} {seed} {moves:?}");

        let o = m.undo(run, None);
        assert_eq!(o.failed, 0);
        assert!(m.snapshot() == before, "{preset} {seed}");
        let s = scan(&mut m.db, &m.library, false, |_, _| ()).unwrap();
        assert_eq!((s.read, s.removed), (0, 0));
    }
}

fn moving(m: &Music, from: &str, to: &str) -> Plan {
    let place = |p: &str| Values::Place {
        place: p.into(),
        instead: None,
    };
    Plan {
        library: m.root.clone(),
        path: from.into(),
        before: place(from),
        after: place(to),
    }
}

fn small() -> Music {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("music");
    fs::create_dir(&root).unwrap();
    let m = Music::of(dir, root);
    m.write("a.txt", "A");
    m.write("x/b.txt", "B");
    m.write("list.m3u", "a.txt\nx/b.txt\n");
    m
}

#[test]
fn single_steps_back() {
    let mut m = small();
    let before = m.snapshot();
    let plans = [
        moving(&m, "a.txt", "n/a.txt"),
        moving(&m, "x/b.txt", "a.txt"),
    ];
    let run = m.run(&plans);
    assert_eq!(m.apply(run).done, 3);
    assert_eq!(m.text("list.m3u"), "n/a.txt\na.txt\n");
    let changes = m.db.changes_with(run, &[Status::Done]).unwrap();
    // its old place is taken
    assert_eq!(m.undo(run, Some(changes[0].id)).failed, 1);
    assert_eq!(m.undo(run, Some(changes[1].id)).failed, 0);
    assert_eq!(m.text("list.m3u"), "n/a.txt\nx/b.txt\n");
    assert_eq!(m.undo(run, None).failed, 0);
    assert!(m.snapshot() == before);
}

#[test]
fn a_playlist_edited_since_still_follows() {
    let mut m = small();
    let plans = [moving(&m, "a.txt", "n/a.txt")];
    let run = m.run(&plans);
    m.apply(run);
    m.write("list.m3u", "n/a.txt\n#mine\n");
    // the old contents are not brought back, but the entry is right
    m.undo(run, None);
    assert_eq!(m.text("list.m3u"), "a.txt\n#mine\n");
}

#[test]
fn moved_twice() {
    let mut m = small();
    let before = m.snapshot();
    let plans = [moving(&m, "a.txt", "one/a.txt")];
    let first = m.run(&plans);
    m.apply(first);
    let plans = [moving(&m, "one/a.txt", "two/a.txt")];
    let second = m.run(&plans);
    m.apply(second);
    assert_eq!(m.undo(first, None).moved.len(), 0);
    assert_eq!(m.text("two/a.txt"), "A");
    m.undo(second, None);
    m.undo(first, None);
    assert!(m.snapshot() == before);
    // planned after the first move, carried out without it
    let plans = [moving(&m, "one/a.txt", "three/a.txt")];
    let third = m.run(&plans);
    assert_eq!(m.apply(third).failed, 0);
    assert_eq!(m.text("three/a.txt"), "A");
    m.undo(third, None);
    assert!(m.snapshot() == before);
}

#[test]
fn older_changes_find_the_file() {
    let mut m = Music::new(3);
    let files = m.db.files(m.library.id).unwrap();
    let mp3 = |p: &Path| p.extension() == Some("mp3".as_ref());
    let usable = files.iter().filter(|f| mp3(&f.path));
    let file = usable.into_iter().find(|f| {
        let title = f.track.as_ref().ok().and_then(|t| t.title.clone());
        title.is_some() && edit::read(&m.root.join(&f.path), [Field::Title].into_iter()).is_ok()
    });
    let path = file.unwrap().path.clone();
    let title = |v: &str| {
        let fields = [(Field::Title, vec![v.to_owned()])];
        Values::Tags(fields.into_iter().collect())
    };
    let (old, _) = title("").read(&m.root.join(&path)).unwrap();
    let before = m.snapshot();
    let tags = Plan {
        library: m.root.clone(),
        path: path.clone(),
        before: old,
        after: title("New title"),
    };
    let first = m.run(&[tags]);
    let plans = [moving(&m, path.to_str().unwrap(), "new/place.mp3")];
    let second = m.run(&plans);
    assert_eq!(m.apply(second).failed, 0);
    // planned before the move, made after it
    assert_eq!(m.apply(first).failed, 0);
    assert_eq!(m.undo(first, None).failed, 0);
    assert_eq!(m.undo(second, None).failed, 0);
    assert!(m.snapshot() == before);
}

#[test]
fn after_a_crash() {
    let mut m = small();
    let plans = [
        moving(&m, "a.txt", "n/a.txt"),
        moving(&m, "x/b.txt", "n/b.txt"),
    ];
    let run = m.run(&plans);
    let ids = m.db.changes_with(run, &[Status::Planned]).unwrap();
    let ids: Vec<i64> = ids.iter().map(|c| c.id).collect();
    for id in &ids {
        m.db.set_status(*id, Status::Writing, None).unwrap();
    }
    // the first one had already happened
    edit::move_file(&m.root, Path::new("a.txt"), Path::new("n/a.txt")).unwrap();
    recover(&m.db).unwrap();
    let state = |m: &Music, s| m.db.changes_with(run, &[s]).unwrap().len();
    assert_eq!(
        (state(&m, Status::Done), state(&m, Status::Planned)),
        (1, 1)
    );
    m.apply(run);
    m.db.set_status(ids[0], Status::Undoing, None).unwrap();
    m.db.set_status(ids[1], Status::Undoing, None).unwrap();
    edit::move_file(&m.root, Path::new("n/a.txt"), Path::new("a.txt")).unwrap();
    recover(&m.db).unwrap();
    let undone = m.db.changes_with(run, &[Status::Undone]).unwrap();
    assert_eq!(undone.iter().map(|c| c.id).collect::<Vec<_>>(), [ids[0]]);
}

#[test]
fn never_over_another_file() {
    let mut m = small();
    m.write("n/a.txt", "other");
    let plans = [
        moving(&m, "a.txt", "n/a.txt"),
        moving(&m, "x/b.txt", "../b.txt"),
    ];
    let run = m.run(&plans);
    assert_eq!(m.apply(run).done, 0);
    assert_eq!(m.text("n/a.txt"), "other");
    assert_eq!(m.text("a.txt"), "A");
    let paths: BTreeSet<_> = m.snapshot().into_keys().collect();
    assert!(paths.contains(Path::new("x/b.txt")));
}

/// Albums as a single file with a cue sheet: both stay together, as an album.
#[test]
fn albums_in_one_file() {
    const MP3: &[u8] = include_bytes!("../../testlib/fixtures/silence.mp3");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("music");
    let add = |path: &str, tags: &[(Field, &str)]| {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(&full, MP3).unwrap();
        let tags = tags.iter().map(|(f, v)| (*f, vec![(*v).to_owned()]));
        edit::write(&full, 1, &tags.collect()).unwrap();
    };
    let sheet = |path: &str, file: &str| {
        let text = format!(
            "PERFORMER \"Größe\"\r\nTITLE \"Live\"\r\nREM DATE 1999\r\nFILE \"{file}\" WAVE\r\n  \
             TRACK 01 AUDIO\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    INDEX 01 00:01:00\r\n"
        );
        fs::write(root.join(path), text).unwrap();
    };
    let album = |title| {
        [
            (Field::Artist, "Größe"),
            (Field::Album, title),
            (Field::Genre, "Techno"),
        ]
    };
    // several albums in one folder, with other names in the sheets
    add("Rips/a.mp3", &album("Eins"));
    sheet("Rips/a.cue", "a.wav");
    add("Rips/b.mp3", &album("Zwei"));
    sheet("Rips/Zwei (1999).cue", "b.mp3");
    // two discs
    add("Set/CD1.mp3", &album("Drei"));
    add("Set/CD2.mp3", &album("Drei"));
    sheet("Set/CD1.cue", "CD1.mp3");
    sheet("Set/CD2.cue", "CD2.mp3");
    fs::write(root.join("Set/cover.jpg"), "x").unwrap();
    // a sheet for single tracks is something else
    add(
        "Rips/01 c.mp3",
        &[
            (Field::Artist, "C"),
            (Field::Title, "C"),
            (Field::Genre, "House"),
        ],
    );
    sheet("Rips/c.cue", "gone.wav");

    let mut m = Music::of(dir, root);
    let files = m.db.files(m.library.id).unwrap();
    let images: Vec<_> = files.iter().filter(|f| f.sheet.is_some()).collect();
    assert_eq!(images.len(), 4);
    let config = groovelint_core::config::Config::default();
    let covers = groovelint_core::check::Covers::new(&[]);
    let albums = groovelint_core::album::group(&files);
    let found: Vec<String> = albums
        .iter()
        .flat_map(|a| groovelint_core::check::check(a, &covers, &config))
        .filter(|f| f.rule != "cover-missing")
        .map(|f| format!("{}: {}", f.rule, f.message))
        .collect();
    let wrong: Vec<_> = found
        .iter()
        .filter(|f| f.starts_with("cue-wrong"))
        .collect();
    assert_eq!(
        wrong,
        ["cue-wrong: \"a.cue\" names the file \"a.wav\", but it is \"a.mp3\""]
    );
    // neither a title nor a track number is missing in them
    let missing = found.iter().filter(|f| f.starts_with("tag-missing"));
    let text: Vec<_> = missing.cloned().collect();
    assert_eq!(text.len(), 4, "{text:?}");
    assert!(
        text.iter().filter(|t| t.contains("title")).count() == 0,
        "{text:?}"
    );
    assert!(
        text.iter().filter(|t| t.contains("track number")).count() == 0,
        "{text:?}"
    );
    // the sheet knows the year
    let all: Vec<_> = albums
        .iter()
        .map(|a| (a, groovelint_core::check::check(a, &covers, &config)))
        .collect();
    let fixed = groovelint_core::fixes::plan(&m.root, &all, "tag-missing", &config, true);
    let date = Values::Tags([(Field::Date, vec!["1999".to_owned()])].into());
    assert_eq!(
        fixed.0.iter().filter(|p| p.after == date).count(),
        4,
        "{:?}",
        fixed.0
    );

    let before = m.snapshot();
    let sorted = m.plan(&Sort::preset("genre").unwrap());
    assert!(sorted.left_out.is_empty(), "{:?}", sorted.left_out);
    let run = m.run(&sorted.plans);
    let o = m.apply(run);
    assert_eq!(o.failed, 0);
    let there: BTreeSet<String> = m
        .snapshot()
        .into_iter()
        .filter(|(_, c)| c.is_some())
        .map(|(p, _)| p.to_string_lossy().into_owned())
        .collect();
    let wanted = [
        "Rips/c.cue",
        "House/C/C - C.mp3",
        "Techno/Größe/Drei/CD 1/Größe - Drei (CD 1).cue",
        "Techno/Größe/Drei/CD 1/Größe - Drei (CD 1).mp3",
        "Techno/Größe/Drei/CD 2/Größe - Drei (CD 2).cue",
        "Techno/Größe/Drei/CD 2/Größe - Drei (CD 2).mp3",
        "Techno/Größe/Eins/Größe - Eins.cue",
        "Techno/Größe/Eins/Größe - Eins.mp3",
        "Techno/Größe/Zwei/Größe - Zwei.cue",
        "Techno/Größe/Zwei/Größe - Zwei.mp3",
    ];
    let wanted: BTreeSet<String> = wanted.iter().map(|w| (*w).to_owned()).collect();
    let extra: Vec<_> = there.difference(&wanted).collect();
    assert!(wanted.is_subset(&there), "{there:#?}");
    assert!(extra.iter().all(|e| e.ends_with("cover.jpg")), "{extra:?}");
    for name in ["Eins", "Zwei"] {
        let text = m.text(&format!("Techno/Größe/{name}/Größe - {name}.cue"));
        assert!(
            text.contains(&format!("FILE \"Größe - {name}.mp3\" WAVE")),
            "{text}"
        );
    }
    // the database knows it without a scan, and there is nothing left to do
    let files = m.db.files(m.library.id).unwrap();
    assert_eq!(files.iter().filter(|f| f.sheet.is_some()).count(), 4);
    assert_eq!(m.plan(&Sort::preset("genre").unwrap()).plans.len(), 0);
    let (library, again) = (m.library.clone(), files);
    scan(&mut m.db, &library, false, |_, _| ()).unwrap();
    let mut new = m.db.files(m.library.id).unwrap();
    assert!(new
        .iter()
        .filter_map(|f| f.sheet.as_ref().map(|s| (f, s)))
        .all(|(f, s)| s.is_right(&f.path)));
    for f in &mut new {
        f.sheet = None;
    }
    assert_eq!(new.len(), again.len());

    // one alone takes its sheet with it, whatever that was called
    let changes = m.db.changes_with(run, &[Status::Done]).unwrap();
    let b = changes
        .iter()
        .find(|c| c.plan.path == Path::new("Rips/b.mp3"))
        .unwrap()
        .id;
    m.undo(run, Some(b));
    assert!(m.root.join("Rips/b.mp3").exists() && m.root.join("Rips/Zwei (1999).cue").exists());
    m.undo(run, None);
    assert!(m.snapshot() == before);
}

/// Files whose genre changes, in one run: they are written side by side.
#[test]
fn many_tags_at_once() {
    let mut m = Music::new(11);
    let genre = |value: &str| Values::Tags([(Field::Genre, vec![value.to_owned()])].into());
    let files = m.db.files(m.library.id).unwrap();
    let tagged = files.iter().filter(|f| f.track.is_ok());
    let plans: Vec<Plan> = tagged
        .map(|f| Plan {
            library: m.root.clone(),
            path: f.path.clone(),
            before: genre("").read(&m.root.join(&f.path)).unwrap().0,
            after: genre("Changed"),
        })
        .collect();
    assert!(plans.len() > 100);
    let there = |m: &Music, p: &Plan| genre("").read(&m.root.join(&p.path)).unwrap().0;

    // one was changed by somebody else, one is gone, one appears twice
    let mut all = plans.clone();
    let (other, gone, twice) = (5, 9, 30);
    all.push(Plan {
        before: genre("Changed"),
        after: genre("Twice"),
        ..plans[twice].clone()
    });
    let run = m.run(&all);
    edit::write(
        &m.root.join(&plans[other].path),
        1,
        &[(Field::Genre, vec!["Mine".to_owned()])].into(),
    )
    .unwrap();
    let kept = fs::read(m.root.join(&plans[other].path)).unwrap();
    fs::remove_file(m.root.join(&plans[gone].path)).unwrap();
    let steps = std::cell::RefCell::new(Vec::new());
    let o = apply(
        &mut m.db,
        run,
        Sync::Off,
        |_| true,
        |n, _| steps.borrow_mut().push(n),
    )
    .unwrap();
    assert_eq!((o.done, o.failed), (all.len() - 2, 2));
    let steps = steps.into_inner();
    assert!(
        steps.is_sorted() && steps.last() == Some(&all.len()),
        "{steps:?}"
    );
    for (i, p) in plans.iter().enumerate().filter(|(i, _)| *i != gone) {
        let wanted = match i {
            _ if i == other => "Mine",
            _ if i == twice => "Twice",
            _ => "Changed",
        };
        assert!(there(&m, p).same(&genre(wanted)), "{}", p.path.display());
    }
    let failed = m.db.changes_with(run, &[Status::Failed]).unwrap();
    assert!(failed.iter().all(|c| c.message.is_some()));
    // the database knows them without another scan
    let known = m.db.files(m.library.id).unwrap();
    let changed = |f: &&groovelint_core::db::File| {
        let track = f.track.as_ref().ok();
        track.and_then(|t| t.genre.as_deref()) == Some("Changed")
    };
    assert_eq!(known.iter().filter(changed).count(), plans.len() - 3);
    let again = scan(&mut m.db, &m.library, false, |_, _| ()).unwrap();
    assert!(again.read <= 1, "{}", again.read);

    // interrupted in the middle: some are written already, some are not
    let done = m.db.changes_with(run, &[Status::Done]).unwrap();
    for c in done.iter().take(10) {
        m.db.set_status(c.id, Status::Undoing, None).unwrap();
    }
    for c in done.iter().take(4) {
        c.plan
            .before
            .write(&m.db, run, &m.root.join(&c.plan.path), c.id)
            .unwrap()
            .unwrap();
    }
    recover(&m.db).unwrap();
    assert_eq!(m.db.changes_with(run, &[Status::Undone]).unwrap().len(), 4);

    let o = m.undo(run, None);
    assert_eq!((o.done, o.failed), (done.len() - 4, 0));
    for (i, p) in plans.iter().enumerate().filter(|(i, _)| *i != gone) {
        let path = m.root.join(&p.path);
        if i == other {
            assert_eq!(fs::read(&path).unwrap(), kept);
        } else {
            assert!(there(&m, p).same(&p.before), "{}", path.display());
        }
    }
}
