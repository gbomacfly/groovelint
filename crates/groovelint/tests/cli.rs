use groovelint_testlib::generate::{generate, Defect, Kind, Manifest, Options};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn music(&self) -> std::path::PathBuf {
        self.dir.path().join("music")
    }

    fn library(&self, tracks: usize, defect_percent: u8) -> Manifest {
        let opts = Options {
            tracks,
            seed: 11,
            defect_percent,
        };
        generate(&self.music(), &opts).unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_groovelint"))
            .args(args)
            .env("GROOVELINT_DB", self.dir.path().join("test.db"))
            .output()
            .unwrap()
    }

    fn json(&self, args: &[&str]) -> (i32, serde_json::Value) {
        let o = self.run(args);
        let code = o.status.code().unwrap();
        assert!(code < 2, "{}", String::from_utf8_lossy(&o.stderr));
        (code, serde_json::from_slice(&o.stdout).unwrap())
    }
}

fn snapshot(root: &Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
    let found = groovelint_core::walk(root);
    assert!(found.errors.is_empty());
    let files = found.audio.into_iter().chain(found.covers);
    files
        .map(|e| (e.path.clone(), fs::read(root.join(e.path)).unwrap()))
        .collect()
}

/// The core promise: every known defect is found, nothing else is reported, and
/// no music file is touched.
#[test]
fn check_finds_exactly_the_known_defects() {
    let env = Env::new();
    let m = env.library(4000, 60);
    let before = snapshot(&env.music());
    let (code, r) = env.json(&["check", "--json", env.music().to_str().unwrap()]);
    assert_eq!(code, 1);
    assert!(before == snapshot(&env.music()));

    assert_eq!(r["summary"]["files"], m.tracks);
    assert_eq!(r["summary"]["albums"], m.albums.len());
    let mut found: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    for a in r["albums"].as_array().unwrap() {
        for f in a["findings"].as_array().unwrap() {
            found
                .entry(a["folder"].as_str().unwrap())
                .or_default()
                .push((f["rule"].as_str().unwrap(), f["message"].as_str().unwrap()));
        }
    }
    for a in &m.albums {
        let got = found.remove(a.path.as_str()).unwrap_or_default();
        let (rule, text) = match a.defect {
            None => {
                assert!(got.is_empty(), "{}: {got:?}", a.path);
                continue;
            }
            // the artist is a good enough album artist unless there are several
            Some(Defect::AlbumArtistMissing) if a.kind != Kind::Compilation => {
                assert!(got.is_empty(), "{}: {got:?}", a.path);
                continue;
            }
            Some(Defect::CoverTooSmall) => ("cover-small", "120"),
            Some(Defect::CoverMissing) => ("cover-missing", ""),
            Some(Defect::AlbumArtistMissing) => ("tag-missing", "album artist"),
            Some(Defect::DateMissing) => ("tag-missing", "date"),
            Some(Defect::GenreMissing) => ("tag-missing", "genre"),
            Some(Defect::GenreVariant) => ("whitespace", "genre"),
            Some(Defect::TitleWhitespace) => ("whitespace", "title"),
            Some(Defect::TitleHtmlEntity) => ("html-entity", "title"),
            Some(Defect::TrackGap) => ("track-missing", ": 2"),
            Some(Defect::AlbumTitleInconsistent) => ("tag-inconsistent", "album"),
            Some(Defect::CorruptFile) => ("unreadable", ""),
        };
        assert_eq!(got.len(), 1, "{:?} in {}: {got:?}", a.defect, a.path);
        assert_eq!(got[0].0, rule, "{}", a.path);
        assert!(got[0].1.contains(text), "{}: {}", a.path, got[0].1);
    }
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn clean_library_exits_with_0() {
    let env = Env::new();
    env.library(300, 0);
    let o = env.run(&["check", env.music().to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0));
}

#[test]
fn second_scan_reads_only_changes() {
    let env = Env::new();
    let m = env.library(300, 0);
    let music = env.music();
    let (_, first) = env.json(&["scan", "--json", music.to_str().unwrap()]);
    assert_eq!(first[0]["read"], m.tracks);

    let files: Vec<_> = snapshot(&music).into_keys().collect();
    let audio: Vec<_> = files
        .iter()
        .filter(|p| groovelint_core::is_audio(p))
        .collect();
    fs::remove_file(music.join(audio[0])).unwrap();
    // same size, mtime put back: only ctime gives it away
    let changed = music.join(audio[1]);
    let mtime = fs::metadata(&changed).unwrap().modified().unwrap();
    fs::write(&changed, fs::read(&changed).unwrap()).unwrap();
    let f = fs::File::options().write(true).open(&changed).unwrap();
    f.set_modified(mtime).unwrap();

    // no folder given: the known one is used
    let (_, second) = env.json(&["scan", "--json"]);
    assert_eq!(second[0]["read"], 1);
    assert_eq!(second[0]["removed"], 1);
    assert_eq!(second[0]["unchanged"], m.tracks - 2);
}

/// A missing mount must not wipe the database.
#[test]
fn empty_folder_keeps_the_database() {
    let env = Env::new();
    let m = env.library(100, 0);
    let music = env.music();
    env.json(&["scan", "--json", music.to_str().unwrap()]);
    let away = env.dir.path().join("away");
    fs::rename(&music, &away).unwrap();

    assert_eq!(env.run(&["scan"]).status.code(), Some(2)); // folder is gone
    fs::create_dir(&music).unwrap();
    let o = env.run(&["scan"]); // empty mount point
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("mounted"));
    let list = String::from_utf8(env.run(&["libraries"]).stdout).unwrap();
    assert!(list.contains(&format!("({} files)", m.tracks)), "{list}");

    let (_, r) = env.json(&["scan", "--json", "--allow-empty"]);
    assert_eq!(r[0]["removed"], m.tracks);
}

#[test]
fn several_libraries() {
    let env = Env::new();
    env.library(100, 0);
    let other = env.dir.path().join("other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("broken.mp3"), b"nothing").unwrap();
    let (music, other) = (env.music(), other.to_str().unwrap().to_owned());
    let music = music.to_str().unwrap();

    let (code, r) = env.json(&["check", "--json", music, &other]);
    assert_eq!(code, 1);
    assert_eq!(r["summary"]["findings"], 1);
    // overlapping folders would count everything twice
    let parent = env.dir.path().to_str().unwrap();
    assert_eq!(env.run(&["scan", parent]).status.code(), Some(2));

    assert_eq!(env.run(&["forget", &other]).status.code(), Some(0));
    assert_eq!(env.run(&["forget", &other]).status.code(), Some(2));
    assert!(Path::new(&other).join("broken.mp3").exists());
    assert_eq!(env.run(&["check"]).status.code(), Some(0));
}

#[test]
fn errors_exit_with_2() {
    let env = Env::new();
    for args in [&["check"][..], &["scan", "/does/not/exist"], &["bogus"]] {
        assert_eq!(env.run(args).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn configuration_file() {
    let env = Env::new();
    env.library(600, 100);
    let music = env.music();
    let music = music.to_str().unwrap();
    let (_, all) = env.json(&["check", "--json", music]);
    assert!(all["summary"]["by_rule"]["cover-small"].as_u64() > Some(0));

    let file = env.dir.path().join("groovelint.toml");
    fs::write(&file, "disabled = ['cover-small']").unwrap();
    let (_, some) = env.json(&["check", "--json", "--no-scan"]);
    assert_eq!(some["summary"]["by_rule"]["cover-small"].as_u64(), None);

    fs::write(&file, "disabled = ['cover-smal']").unwrap();
    let o = env.run(&["check", "--no-scan"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("cover-smal"));
}

/// Copies for DJ software from the command line, without anything set up before.
#[test]
fn export_for_dj_software() {
    let env = Env::new();
    env.library(30, 0);
    let music = env.music();
    env.json(&["scan", "--json", music.to_str().unwrap()]);
    let drive = env.dir.path().join("drive");
    fs::create_dir(&drive).unwrap();
    let before = snapshot(&music);
    let go = |more: &[&str]| {
        let args = ["export", "--preset", "dj", "--to", drive.to_str().unwrap()];
        let o = env.run(&[&args[..], more].concat());
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    };
    let n = groovelint_core::walk(&music).audio.len();
    let plan = go(&["--dry-run"]);
    assert!(plan.contains(&format!("{n} to copy")), "{plan}");
    assert_eq!(fs::read_dir(&drive).unwrap().count(), 0);
    let done = go(&[]);
    assert!(
        done.contains(&format!("{n} copied, 0 with new tags, 0 up")),
        "{done}"
    );
    // the library is somewhere else now, the copies are not
    let there = snapshot(&drive);
    for (i, p) in before.keys().enumerate() {
        let ending = p.extension().unwrap().to_str().unwrap();
        fs::rename(music.join(p), music.join(format!("{i}.{ending}"))).unwrap();
    }
    let done = go(&[]);
    assert!(
        done.contains(&format!("0 copied, 0 with new tags, {n} up")),
        "{done}"
    );
    assert_eq!(snapshot(&drive), there);

    let wrong = env.run(&["export", "Nope"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(env.run(&["export"]).status.success());
}

#[test]
fn config_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("groovelint.toml");
    let check = || {
        let out = Command::new(env!("CARGO_BIN_EXE_groovelint"))
            .env("GROOVELINT_DB", dir.path().join("g.db"))
            .arg("config")
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.code().unwrap(), String::from_utf8(text).unwrap())
    };
    let (code, text) = check();
    assert!(code == 0 && text.contains("defaults"), "{text}");
    std::fs::write(&file, "min_cover_pixels = 500\n").unwrap();
    let (code, text) = check();
    assert!(code == 0 && text.contains("is fine"), "{text}");
    std::fs::write(&file, "\nmin_cover_pixel = 500\n").unwrap();
    let (code, text) = check();
    assert!(
        code == 2 && text.contains("line 2") && text.contains("min_cover_pixel"),
        "{text}"
    );
    assert!(!dir.path().join("g.db").exists(), "it only looks");
}
