use groovelint_core::edit::{self, Field, Fields};
use groovelint_testlib::generate::{generate, Options};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    address: String,
    dir: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Answer {
    status: u16,
    head: String,
    body: String,
}

impl Server {
    fn start(tracks: usize) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let opts = Options {
            tracks,
            seed: 5,
            defect_percent: 60,
        };
        generate(&dir.path().join("music"), &opts).unwrap();
        Self::start_in(dir)
    }

    fn start_in(dir: tempfile::TempDir) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_groovelint"))
            .args(["serve", "--listen", "127.0.0.1:0", "--scan-hours", "0"])
            .arg(dir.path().join("music"))
            .env("GROOVELINT_DB", dir.path().join("g.db"))
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
        let address = loop {
            let line = lines.next().expect("server ended").unwrap();
            if let Some((_, a)) = line.split_once("http://") {
                break a.to_owned();
            }
        };
        // keep reading, or the server blocks once the pipe is full
        std::thread::spawn(move || lines.for_each(drop));
        let server = Self {
            child,
            address,
            dir,
        };
        server.wait_for_scan();
        server
    }

    fn request(&self, method: &str, path: &str, headers: &str, body: &str) -> Answer {
        let mut s = TcpStream::connect(&self.address).unwrap();
        write!(
            s,
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{headers}\
             Content-Length: {}\r\n\r\n{body}",
            self.address,
            body.len()
        )
        .unwrap();
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).unwrap();
        let raw = String::from_utf8_lossy(&raw).into_owned();
        let (head, body) = raw.split_once("\r\n\r\n").unwrap();
        Answer {
            status: head[9..12].parse().unwrap(),
            head: head.to_lowercase(),
            body: body.to_owned(),
        }
    }

    fn get(&self, path: &str) -> Answer {
        self.request("GET", path, "", "")
    }

    fn post(&self, path: &str, body: &str) -> Answer {
        self.request("POST", path, "", body)
    }

    fn report(&self) -> serde_json::Value {
        serde_json::from_str(&self.get("/api/report").body).unwrap()
    }

    fn music(&self) -> PathBuf {
        self.dir.path().join("music")
    }

    fn allow_changes(&self) {
        let music = self.music().canonicalize().unwrap();
        let text = format!("writable = [{:?}]\n", music.to_str().unwrap());
        fs::write(self.dir.path().join("groovelint.toml"), text).unwrap();
    }

    /// Creates a preview and returns its address.
    fn plan(&self, form: &[(&str, &str)]) -> String {
        let a = self.post("/genres", &encode(form));
        assert_eq!(a.status, 303, "{}", a.body);
        let location = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        location.unwrap().to_owned()
    }

    fn wait_until_idle(&self) {
        std::thread::sleep(Duration::from_millis(50));
        self.wait_for_scan();
    }

    fn wait_for_scan(&self) {
        let start = Instant::now();
        loop {
            let s = self.get("/status").body;
            if s.contains("Scanned") {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "{s}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Content of all audio files, damaged ones included.
fn contents(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let found = groovelint_core::walk(root).audio;
    let read = |p: &Path| fs::read(root.join(p)).unwrap();
    found
        .iter()
        .map(|e| (e.path.clone(), read(&e.path)))
        .collect()
}

/// All tags, for formats that are not restored byte for byte.
fn tags(root: &Path) -> BTreeMap<PathBuf, Result<groovelint_core::Track, String>> {
    let found = groovelint_core::walk(root).audio;
    let read = |p: &Path| groovelint_core::read_track(&root.join(p));
    found
        .iter()
        .map(|e| (e.path.clone(), read(&e.path)))
        .collect()
}

/// Nothing but the genre may differ.
fn assert_only_genre_differs(old: &Path, new: &Path) {
    let (old, new) = (tags(old), tags(new));
    assert_eq!(old.len(), new.len());
    for (path, before) in old {
        let (Ok(mut before), Ok(mut after)) = (before, new[&path].clone()) else {
            assert!(new[&path].is_err(), "{path:?}");
            continue;
        };
        before.genre = None;
        after.genre = None;
        assert_eq!(before, after, "{path:?}");
    }
}

fn set_genre(path: &Path, genre: &str) {
    let fields = [(Field::Genre, vec![genre.to_owned()])].into();
    edit::write(path, 0, &fields).unwrap();
}

fn leftovers(root: &Path) -> usize {
    let mut n = 0;
    for e in fs::read_dir(root).unwrap().map(Result::unwrap) {
        if e.file_type().unwrap().is_dir() {
            n += leftovers(&e.path());
        } else if e.file_name().to_string_lossy().starts_with(".groovelint") {
            n += 1;
        }
    }
    n
}

fn encode(pairs: &[(&str, &str)]) -> String {
    form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish()
}

#[test]
fn pages_and_exceptions() {
    let s = Server::start(3000);
    let r = s.report();
    let count = r["albums"].as_array().unwrap().len();
    assert!(count > 100);

    let index = s.get("/");
    assert_eq!(index.status, 200);
    assert!(index.body.contains(&format!("{count} of ")));
    let version = concat!(">v", env!("CARGO_PKG_VERSION"), "</a>");
    assert!(index.body.contains(version));
    assert!(index.body.contains("Page 1 of 2"));
    assert!(index.head.contains("content-security-policy"));
    // one rule only
    let filtered = s.get("/?rule=unreadable").body;
    assert!(filtered.contains("cannot read tags"));
    assert!(!filtered.contains("no genre on"));
    assert!(s.get("/?q=does-not-exist").body.contains("Nothing matches"));

    let album = &r["albums"][0];
    let folder = album["folder"].as_str().unwrap();
    let rule = album["findings"][0]["rule"].as_str().unwrap();
    let url = format!("/folder?{}", encode(&[("lib", "1"), ("folder", folder)]));
    let page = s.get(&url);
    assert_eq!(page.status, 200);
    assert!(page.body.contains(rule));

    let entry = encode(&[("rule", rule), ("folder", folder), ("back", &url)]);
    let answer = s.post("/ignore", &entry);
    assert_eq!(answer.status, 303);
    let now = s.report();
    assert_eq!(now["albums"].as_array().unwrap().len(), count - 1);
    let file = s.dir.path().join("groovelint.toml");
    assert!(fs::read_to_string(&file).unwrap().contains(folder));
    assert!(s.get("/settings").body.contains("Remove"));

    s.post("/unignore", &entry);
    assert_eq!(s.report(), r);
}

#[test]
fn settings_and_editing_by_hand() {
    let s = Server::start(600);
    let file = s.dir.path().join("groovelint.toml");
    let form = encode(&[
        ("rule", "whitespace"),
        ("tag", "title"),
        ("genres", "Rock\r\n\r\n Jazz \r\n"),
        ("min_album_percent", "40"),
        ("min_cover_pixels", "700"),
    ]);
    assert_eq!(s.post("/settings", &form).status, 303);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("700") && text.contains("Jazz\""), "{text}");
    let rules = s.report()["summary"]["by_rule"].clone();
    let rules: Vec<_> = rules.as_object().unwrap().keys().cloned().collect();
    assert_eq!(rules, ["whitespace"]);
    let wrong = encode(&[("min_album_percent", "400"), ("min_cover_pixels", "1")]);
    assert_eq!(s.post("/settings", &wrong).status, 400);

    // a broken file is reported, never overwritten, and does not stop anything
    fs::write(&file, "disabled = [\"oops\"]").unwrap();
    let page = s.get("/");
    assert_eq!(page.status, 200);
    assert!(page.body.contains("oops"));
    assert_eq!(s.post("/settings", &form).status, 500);
    assert_eq!(fs::read_to_string(&file).unwrap(), "disabled = [\"oops\"]");

    fs::write(&file, "disabled = [\"whitespace\"]").unwrap();
    let rules = s.report()["summary"]["by_rule"].clone();
    assert!(rules.get("whitespace").is_none() && rules.get("unreadable").is_some());
}

#[test]
fn covers_and_foreign_requests() {
    let s = Server::start(400);
    let lib: groovelint_testlib::generate::Manifest =
        serde_json::from_slice(&fs::read(s.dir.path().join("music/manifest.json")).unwrap())
            .unwrap();
    let clean = lib.albums.iter().find(|a| a.defect.is_none()).unwrap();
    let cover = |folder: &str| {
        s.get(&format!(
            "/cover?{}",
            encode(&[("lib", "1"), ("folder", folder)])
        ))
    };
    let found = cover(&clean.path);
    assert_eq!(found.status, 200);
    assert!(found.head.contains("image/jpeg"));
    // nothing outside of the scanned music is ever served
    fs::write(s.dir.path().join("cover.jpg"), b"\xff\xd8\xff secret").unwrap();
    for bad in ["..", "../", "/etc", "x"] {
        assert_eq!(cover(bad).status, 404, "{bad}");
        let page = format!("/folder?{}", encode(&[("lib", "1"), ("folder", bad)]));
        assert_eq!(s.get(&page).status, 404);
    }

    let evil = "Origin: https://evil.example\r\n";
    let body = encode(&[("folder", "x")]);
    assert_eq!(s.request("POST", "/ignore", evil, &body).status, 403);
    assert!(!s.dir.path().join("groovelint.toml").exists());

    // names and tags are foreign data
    let hostile = s.dir.path().join("music/<script>alert(1)<");
    fs::create_dir(&hostile).unwrap();
    fs::write(hostile.join("<img src=x>.mp3"), b"broken").unwrap();
    s.post("/scan", "");
    std::thread::sleep(Duration::from_millis(300));
    s.wait_for_scan();
    let page = s.get("/?q=script").body;
    assert!(page.contains("&lt;script&gt;alert"), "{page}");
    assert!(!page.contains("<script>alert"));
}

#[test]
fn stops_on_sigterm() {
    let mut s = Server::start(20);
    let health = Command::new(env!("CARGO_BIN_EXE_groovelint"))
        .args(["health", "--listen", &s.address])
        .status()
        .unwrap();
    assert!(health.success());
    let start = Instant::now();
    Command::new("kill")
        .arg(s.child.id().to_string())
        .status()
        .unwrap();
    assert!(s.child.wait().unwrap().success());
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[test]
fn merging_genres_and_undoing() {
    let s = Server::start(800);
    let copy = s.dir.path().join("copy");
    let status = Command::new("cp")
        .args(["-a"])
        .arg(s.music())
        .arg(&copy)
        .status();
    assert!(status.unwrap().success());
    let count = |genre: &str| s.report()["genres"][genre].as_u64().unwrap_or(0);
    let (jazz, metal, rock) = (count("Jazz"), count("Metal"), count("Rock"));
    assert!(jazz > 0 && metal > 0);

    let form = [("genre", "Jazz"), ("genre", "Metal"), ("target", "Rock")];
    let url = s.plan(&[&form[..], &[("remember", "on")]].concat());
    let preview = s.get(&url).body;
    assert!(preview.contains(&format!("Preview for {} files", jazz + metal)));
    // not allowed yet: neither offered nor carried out
    assert!(preview.contains("may not change files here yet"));
    let remembered = || s.get("/genres").body.contains("Remembered");
    assert!(!remembered());
    s.post(&url, "action=apply");
    s.wait_until_idle();
    assert_eq!(count("Jazz"), jazz);
    assert!(contents(&s.music()) == contents(&copy));

    s.allow_changes();
    s.post(&url, "action=apply");
    s.wait_until_idle();
    assert_eq!((count("Jazz"), count("Metal")), (0, 0));
    assert_eq!(count("Rock"), rock + jazz + metal);
    assert!(remembered());
    assert_only_genre_differs(&copy, &s.music());
    assert_eq!(leftovers(&s.music()), 0);
    let done = s.get(&url).body;
    assert!(
        done.contains(&format!("{} changed", jazz + metal)),
        "{done}"
    );

    // somebody else changes a file: undoing must not touch it
    let changed = tags(&copy)
        .into_iter()
        .find(|(_, t)| t.as_ref().is_ok_and(|t| t.genre.as_deref() == Some("Jazz")))
        .unwrap()
        .0;
    let foreign = s.music().join(&changed);
    set_genre(&foreign, "Mine");
    s.post(&url, "action=undo");
    s.wait_until_idle();
    let genre = groovelint_core::read_track(&foreign).unwrap().genre;
    assert_eq!(genre.as_deref(), Some("Mine"));
    assert!(!remembered());
    assert!(s.get(&url).body.contains("nothing was changed"));
    set_genre(&foreign, "Jazz");
    assert_eq!(tags(&copy), tags(&s.music()));
}

#[test]
fn remembered_genres_come_back_as_findings() {
    let s = Server::start(500);
    s.allow_changes();
    let url = s.plan(&[
        ("genre", "Pop"),
        ("target", "Dance Pop"),
        ("remember", "on"),
    ]);
    s.post(&url, "action=apply");
    s.wait_until_idle();
    assert!(s.report()["summary"]["by_rule"]["genre-merged"].is_null());

    let (path, _) = tags(&s.music())
        .into_iter()
        .find(|(_, t)| {
            t.as_ref()
                .is_ok_and(|t| t.genre.as_deref() == Some("Dance Pop"))
        })
        .unwrap();
    set_genre(&s.music().join(path), "Pop");
    s.post("/scan", "");
    s.wait_until_idle();
    assert_eq!(s.report()["summary"]["by_rule"]["genre-merged"], 1);
    assert!(s.get("/genres").body.contains("Merge them again"));
    assert_eq!(s.post("/genres/again", "").status, 303);
}

/// Killed at several moments in the middle of the work: every file is either the
/// old or the new one, and afterwards everything can be finished and undone.
#[test]
fn survives_being_killed() {
    let mut s = Server::start(2500);
    s.allow_changes();
    let copy = s.dir.path().join("copy");
    let status = Command::new("cp")
        .args(["-a"])
        .arg(s.music())
        .arg(&copy)
        .status();
    assert!(status.unwrap().success());
    let genres = ["Rock", "Electronic", "Hip Hop", "Jazz", "Pop"];
    let mut form: Vec<_> = genres.iter().map(|g| ("genre", *g)).collect();
    form.push(("target", "Größe & Co."));
    let url = s.plan(&form);

    for wait in [30, 90, 170] {
        s.post(&url, "action=apply");
        std::thread::sleep(Duration::from_millis(wait));
        s.child.kill().unwrap(); // SIGKILL
        s.child.wait().unwrap();
        assert_only_genre_differs(&copy, &s.music());
        let dir = std::mem::replace(&mut s.dir, tempfile::tempdir().unwrap());
        s = Server::start_in(dir);
        assert_eq!(leftovers(&s.music()), 0);
    }
    s.post(&url, "action=apply");
    s.wait_until_idle();
    assert_eq!(s.report()["genres"]["Jazz"].as_u64(), None);
    s.post(&url, "action=undo");
    s.wait_until_idle();
    assert_eq!(tags(&copy), tags(&s.music()));
    // MP3 files are even the same byte for byte
    let (old, new) = (contents(&copy), contents(&s.music()));
    let mp3 = |p: &Path| p.extension().is_some_and(|e| e == "mp3");
    let different = old.iter().filter(|(p, c)| mp3(p) && new[*p] != **c);
    assert_eq!(different.count(), 0);
}

#[test]
fn tags_from_file_names() {
    let s = Server::start(200);
    s.allow_changes();
    let folder = s.music().join("Techno/2021 [neu]");
    fs::create_dir_all(&folder).unwrap();
    let audio = contents(&s.music());
    let mp3 = audio
        .iter()
        .find(|(p, c)| p.extension().is_some_and(|e| e == "mp3") && c.starts_with(b"ID3"))
        .unwrap()
        .1;
    // the same audio data without any tag
    let size = mp3[6..10].iter().fold(0, |n, b| n << 7 | usize::from(*b));
    let bare = &mp3[10 + size..];
    // and with an old tag only
    let mut id3v1 = b"TAGOld Title".to_vec();
    id3v1.resize(63, 0);
    id3v1.extend(b"Old Album");
    id3v1.resize(93, 0);
    id3v1.extend(b"1999A comment");
    id3v1.resize(126, 0);
    id3v1.extend([4, 18]);
    let files = [
        (
            "Avoure - Aura (Grigor\u{e9} Remix) [Label].mp3",
            bare.to_vec(),
        ),
        ("Goom Gum \u{2014} Like A Friend.mp3", bare.to_vec()),
        ("Somebody - Something.mp3", [bare, &id3v1].concat()),
        ("Untitled.mp3", bare.to_vec()),
    ];
    for (name, data) in &files {
        fs::write(folder.join(name), data).unwrap();
    }
    s.post("/scan", "");
    s.wait_until_idle();

    let form = encode(&[("folder", "Techno/2021 [neu]/"), ("brackets", "on")]);
    let a = s.post("/filenames", &form);
    let url = a
        .head
        .lines()
        .find_map(|l| l.strip_prefix("location: "))
        .unwrap()
        .to_owned();
    let preview = s.get(&url).body;
    assert!(preview.contains("Preview for 3 files"), "{preview}");
    assert!(preview.contains("(1 names do not fit)"));
    s.post(&url, "action=apply");
    s.wait_until_idle();

    let read = |name: &str| groovelint_core::read_track(&folder.join(name)).unwrap();
    let aura = read(files[0].0);
    assert_eq!(aura.artist.as_deref(), Some("Avoure"));
    assert_eq!(aura.title.as_deref(), Some("Aura (Grigor\u{e9} Remix)"));
    assert_eq!(read(files[1].0).artist.as_deref(), Some("Goom Gum"));
    // what the old tag knew is still there, only the gap was filled
    let old = read(files[2].0);
    assert_eq!(old.artist.as_deref(), Some("Somebody"));
    assert_eq!(old.title.as_deref(), Some("Old Title"));
    assert_eq!(old.album.as_deref(), Some("Old Album"));
    assert_eq!(old.date.as_deref(), Some("1999"));
    assert_eq!(old.track_number.as_deref(), Some("4"));
    assert!(old.genre.is_some());

    // the one that is left is named, and the folder can stand for the artist
    assert!(s
        .get("/filenames")
        .body
        .contains("Techno/2021 [neu]/Untitled.mp3"));
    let answer = s.post("/filenames", &form).body;
    assert!(
        answer.contains("Techno/2021 [neu]/Untitled.mp3"),
        "{answer}"
    );
    let pattern = ("pattern", "<artist>/<title>");
    let by_folder = s.post("/filenames", &encode(&[("folder", "Techno"), pattern]));
    assert!(by_folder.head.contains("location: /changes/"));

    s.post(&url, "action=undo");
    s.wait_until_idle();
    // files that had no tag have none again
    for (name, data) in &files[..2] {
        assert!(fs::read(folder.join(name)).unwrap() == *data, "{name}");
    }
    assert_eq!(read(files[2].0).artist, None);
}

/// Several fields at once in every format, and back.
#[test]
fn all_formats_with_all_fields() {
    let s = Server::start(500);
    let before = contents(&s.music());
    let old = tags(&s.music());
    let new = |f: Field| match f {
        Field::TrackNumber => vec!["77".to_owned()],
        f => vec![format!("Neu \u{2013} {}", f.name())],
    };
    let mut formats = std::collections::BTreeSet::new();
    for (path, track) in &old {
        let Ok(track) = track else { continue };
        let file = s.music().join(path);
        formats.insert(path.extension().unwrap().to_owned());
        let after = Field::ALL.map(|f| (f, new(f))).into();
        let was = edit::read(&file, Field::ALL.into_iter()).unwrap();
        edit::write(&file, 1, &after).unwrap();
        let changed = groovelint_core::read_track(&file).unwrap();
        assert_eq!(changed.track_number.as_deref(), Some("77"));
        assert_eq!(changed.track_total, track.track_total);
        assert_eq!(changed.date, track.date);
        assert_eq!(changed.embedded_pictures, track.embedded_pictures);
        // empty the fields, then restore them
        let mut none: Fields = Field::ALL.map(|f| (f, Vec::new())).into();
        if path.extension().is_some_and(|e| e == "mp3") {
            // "77/12" is one field: without the number, the total would be lost
            assert!(edit::write(&file, 1, &none).is_err());
            none.remove(&Field::TrackNumber);
        }
        edit::write(&file, 1, &none).unwrap();
        edit::write(&file, 1, &was).unwrap();
    }
    assert_eq!(formats.len(), 4);
    assert_eq!(tags(&s.music()), old);
    let now = contents(&s.music());
    let damaged = old.iter().filter(|(_, t)| t.is_err());
    for (path, _) in damaged {
        assert!(now[path] == before[path]);
    }
}

/// Large files take a while; until then, the page must say so.
#[test]
fn shows_that_files_are_being_changed() {
    let s = Server::start(200);
    s.allow_changes();
    let folder = s.music().join("large");
    fs::create_dir_all(&folder).unwrap();
    let audio = contents(&s.music());
    let is_mp3 =
        |p: &Path, c: &[u8]| p.extension().is_some_and(|e| e == "mp3") && c.starts_with(b"ID3");
    let mp3 = audio.iter().find(|(p, c)| is_mp3(p, c)).unwrap().1;
    let size = mp3[6..10].iter().fold(0, |n, b| n << 7 | usize::from(*b));
    let bare = &mp3[10 + size..];
    let large = bare.repeat((60 << 20) / bare.len());
    for i in 1..=6 {
        fs::write(folder.join(format!("Artist {i} - Title {i}.mp3")), &large).unwrap();
    }
    s.post("/scan", "");
    s.wait_until_idle();
    let form = encode(&[("folder", "large")]);
    let a = s.post("/filenames", &form);
    let url = a
        .head
        .lines()
        .find_map(|l| l.strip_prefix("location: "))
        .unwrap()
        .to_owned();

    // behind a scan, and clicked twice
    s.post("/scan", "");
    s.post(&url, "action=apply");
    s.post(&url, "action=apply");
    let page = s.get(&url).body;
    assert!(page.contains("id=\"progress\""), "{page}");
    assert!(!page.contains("Change the other"));
    assert_eq!(s.post("/filenames", &form).status, 409);
    s.wait_until_idle();
    let page = s.get(&url).body;
    assert!(!page.contains("id=\"progress\""));
    assert!(page.contains("6 files: 6 changed"), "{page}");
    assert!(page.contains("Undo all 6"));
}
