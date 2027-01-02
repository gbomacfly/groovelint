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
    /// What it said until it was ready.
    log: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Answer {
    /// As sent; `head` is in lower case.
    raw: String,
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
        Self::start_with(dir, "")
    }

    /// `wiki`: a server that plays Wikipedia.
    fn start_with(dir: tempfile::TempDir, wiki: &str) -> Self {
        Self::start_under(dir, wiki, "")
    }

    /// `base`: the path in front of all addresses.
    fn start_under(dir: tempfile::TempDir, wiki: &str, base: &str) -> Self {
        Self::start_env(dir, wiki, &[("GROOVELINT_BASE_PATH", base)])
    }

    fn start_env(dir: tempfile::TempDir, wiki: &str, more: &[(&str, &str)]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_groovelint"))
            .args(["serve", "--listen", "127.0.0.1:0", "--scan-hours", "0"])
            .arg(dir.path().join("music"))
            .env("GROOVELINT_DB", dir.path().join("g.db"))
            .env("GROOVELINT_TEST_WIKI", wiki)
            .envs(more.iter().copied())
            .env("GROOVELINT_SETTLE_SECONDS", "1")
            .env("GROOVELINT_TEST_TDARR", "200")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
        let mut log = String::new();
        let address = loop {
            let line = lines.next().expect("server ended").unwrap();
            log += &(line.clone() + "\n");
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
            log,
        };
        server.wait_for_scan();
        server
    }

    fn request(&self, method: &str, path: &str, headers: &str, body: &str) -> Answer {
        let mut s = TcpStream::connect(&self.address).unwrap();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{headers}\
             Content-Length: {}\r\n\r\n{body}",
            self.address,
            body.len()
        );
        // at once: whoever is refused gets the answer before the body has been read, and a
        // body that arrives after that resets the connection
        s.write_all(request.as_bytes()).unwrap();
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).unwrap();
        let raw = String::from_utf8_lossy(&raw).into_owned();
        let (head, body) = raw.split_once("\r\n\r\n").unwrap();
        Answer {
            status: head[9..12].parse().unwrap(),
            raw: head.to_owned(),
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

    s.post("/setup-skip", "");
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
    let remembered = || s.get("/genres").body.contains("for new files.<");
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

/// Every field in every format, alone and together, and back.
#[test]
fn all_formats_with_all_fields() {
    let s = Server::start(500);
    let before = contents(&s.music());
    let old = tags(&s.music());
    let new = |f: Field| {
        let text = match f {
            Field::TrackNumber => "77",
            Field::TrackTotal => "88",
            Field::DiscNumber => "2",
            Field::DiscTotal => "3",
            Field::Bpm => "128",
            Field::Date => "2021-05-17",
            f => return vec![format!("Neu \u{2013} {}", f.name())],
        };
        vec![text.to_owned()]
    };
    let mut formats = BTreeMap::new();
    for (path, track) in &old {
        let Ok(track) = track else { continue };
        let file = s.music().join(path);
        let format = path.extension().unwrap().to_owned();
        let seen = formats.entry(format.clone()).or_insert(0);
        *seen += 1;
        let read = || edit::read(&file, Field::ALL.into_iter()).unwrap();
        let was = read();
        if *seen <= 3 {
            for f in Field::ALL {
                edit::write(&file, 1, &[(f, new(f))].into())
                    .unwrap_or_else(|e| panic!("{format:?} {}: {e}", f.name()));
                let mut expected = was.clone();
                expected.insert(f, new(f));
                assert_eq!(read(), expected, "{format:?} {}", f.name());
                edit::write(&file, 1, &[(f, was[&f].clone())].into())
                    .unwrap_or_else(|e| panic!("undo {format:?} {}: {e}", f.name()));
                assert_eq!(read(), was, "undo {format:?} {}", f.name());
            }
        }
        let all: Fields = Field::ALL.map(|f| (f, new(f))).into();
        edit::write(&file, 1, &all).unwrap();
        assert_eq!(read(), all);
        let changed = groovelint_core::read_track(&file).unwrap();
        assert_eq!(changed.embedded_pictures, track.embedded_pictures);
        assert_eq!(changed.duration_ms, track.duration_ms);
        edit::write(&file, 1, &Field::ALL.map(|f| (f, Vec::new())).into())
            .unwrap_or_else(|e| panic!("{path:?}: {e} {track:?}"));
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

fn jpeg(size: u32, colour: u8) -> Vec<u8> {
    let picture =
        image::RgbImage::from_fn(size, size, |x, _| image::Rgb([colour, (x % 256) as u8, 40]));
    let mut out = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}

/// A form with a file, as a browser sends it.
fn upload(s: &Server, fields: &[(&str, &str)], file: &[u8]) -> (u16, String, String) {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend(
            format!("--XX\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                .bytes(),
        );
    }
    body.extend(
        b"--XX\r\ncontent-disposition: form-data; name=\"upload\"; filename=\"a.jpg\"\r\n\r\n",
    );
    body.extend(file);
    body.extend(b"\r\n--XX--\r\n");
    let mut c = TcpStream::connect(&s.address).unwrap();
    write!(
        c,
        "POST /cover/edit HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\
         Content-Type: multipart/form-data; boundary=XX\r\nContent-Length: {}\r\n\r\n",
        s.address,
        body.len()
    )
    .unwrap();
    c.write_all(&body).unwrap();
    let mut raw = Vec::new();
    c.read_to_end(&mut raw).unwrap();
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap();
    let location = head.lines().find_map(|l| l.strip_prefix("location: "));
    let status = head[9..12].parse().unwrap();
    (
        status,
        location.unwrap_or_default().to_owned(),
        body.to_owned(),
    )
}

/// Everything in the folder: name and content.
fn folder_contents(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let files = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
    let files = files.filter(|p| p.is_file());
    files.map(|p| (p.clone(), fs::read(&p).unwrap())).collect()
}

/// An album per format with readable files and a cover, as (folder, tracks).
fn albums(s: &Server) -> BTreeMap<String, (PathBuf, Vec<PathBuf>)> {
    let mut folders: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for e in groovelint_core::walk(&s.music()).audio {
        let folder = e.path.parent().unwrap().to_path_buf();
        folders.entry(folder).or_default().push(e.path);
    }
    let mut out = BTreeMap::new();
    for (folder, tracks) in folders {
        let readable = |t: &PathBuf| {
            let t = groovelint_core::read_track(&s.music().join(t));
            t.is_ok_and(|t| t.embedded_pictures == 1)
        };
        let disc = folder
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("CD");
        if !disc && tracks.len() > 2 && tracks.iter().all(readable) {
            let format = tracks[0]
                .extension()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            out.entry(format).or_insert((folder, tracks));
        }
    }
    assert_eq!(out.len(), 4, "{out:?}");
    out
}

#[test]
fn covers_in_every_format_and_back() {
    let s = Server::start(4000);
    s.allow_changes();
    let new = jpeg(900, 200);
    for (format, (folder, tracks)) in albums(&s) {
        let dir = s.music().join(&folder);
        // a second cover file of another type, which has to go
        fs::write(dir.join("folder.png"), b"\x89PNG old").unwrap();
        s.post("/scan", "");
        s.wait_until_idle();
        let before = folder_contents(&dir);
        let old_tags = tags(&dir);
        let old_covers: BTreeMap<_, _> = before
            .keys()
            .map(|p| (p, groovelint_core::embedded_cover(p)))
            .collect();
        let name = folder.to_str().unwrap();
        let mut form = vec![
            ("lib", "1"),
            ("folder", name),
            ("file", "1"),
            ("size", "600"),
        ];
        form.push(("source", "upload"));
        form.extend(tracks.iter().map(|t| ("track", t.to_str().unwrap())));

        let page = s.get(&format!("/cover/edit?{}", encode(&form[..2])));
        assert_eq!(page.status, 200);
        assert!(
            page.body.contains(&format!("and {} more", tracks.len())),
            "{}",
            page.body
        );

        let (status, url, body) = upload(&s, &form, &new);
        assert_eq!(status, 303, "{format}: {body}");
        assert_eq!(folder_contents(&dir), before, "a preview changes nothing");
        let preview = s.get(&url).body;
        let files = tracks.len() + 2;
        assert!(
            preview.contains(&format!("Preview for {files} files")),
            "{preview}"
        );
        let picture = preview.split("src=\"/picture/").nth(1).unwrap();
        let picture = picture.split('"').next().unwrap();
        let picture = s.get(&format!("/picture/{picture}"));
        assert!(
            picture.head.contains("content-type: image/jpeg"),
            "{}",
            picture.head
        );

        s.post(&url, "action=apply");
        s.wait_until_idle();
        let after = s.get(&url).body;
        assert!(
            after.contains(&format!("{files} files: {files} changed")),
            "{format}: {after}"
        );
        assert_eq!(
            fs::read(dir.join("cover.jpg")).unwrap(),
            new,
            "the original size"
        );
        assert!(!dir.join("folder.png").exists());
        for (track, old) in &old_tags {
            let track = groovelint_core::read_track(&dir.join(track)).unwrap();
            let mut old = old.clone().unwrap();
            assert_eq!((track.embedded_pictures, track.embedded_pixels), (1, 600));
            old.embedded_pixels = 600;
            assert_eq!(track, old, "{format}");
        }

        s.post(&url, "action=undo");
        s.wait_until_idle();
        assert_eq!(tags(&dir), old_tags);
        let now = folder_contents(&dir);
        assert_eq!(now.len(), before.len());
        for (path, data) in &before {
            let exact = format == "mp3" || !path.to_str().unwrap().ends_with(&format);
            if exact {
                assert!(now[path] == *data, "{path:?} is not restored byte by byte");
            }
            assert_eq!(groovelint_core::embedded_cover(path), old_covers[path]);
        }
        assert_eq!(leftovers(&dir), 0);
    }
}

#[test]
fn covers_for_the_whole_library() {
    let s = Server::start(300);
    s.allow_changes();
    let found = albums(&Server::start(4000));
    let source = found.keys().len();
    assert_eq!(source, 4);
    let folder = s.music().join("Neu/Album");
    fs::create_dir_all(&folder).unwrap();
    let all = contents(&s.music());
    let mp3 = |(p, c): &(&PathBuf, &Vec<u8>)| {
        p.extension().is_some_and(|e| e == "mp3") && c.starts_with(b"ID3")
    };
    let data = all.iter().find(mp3).unwrap().1;
    for i in 1..=4 {
        let file = folder.join(format!("{i}.mp3"));
        fs::write(&file, data).unwrap();
        let empty = edit::Pictures::default();
        edit::write_pictures(&file, 0, &empty).unwrap();
        let track = groovelint_core::read_track(&file).unwrap();
        assert_eq!(track.embedded_pictures, 0);
    }
    fs::write(folder.join("folder.jpg"), jpeg(1500, 90)).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();

    let run = |action: &str| {
        let form = [("action", action), ("folder", "Neu"), ("size", "800")];
        let a = s.post("/covers", &encode(&form));
        assert_eq!(a.status, 303, "{}", a.body);
        let url = a
            .head
            .lines()
            .find_map(|l| l.strip_prefix("location: "))
            .unwrap()
            .to_owned();
        s.post(&url, "action=apply");
        s.wait_until_idle();
        url
    };
    let url = run("embed");
    assert!(s.get(&url).body.contains("4 files: 4 changed"));
    for i in 1..=4 {
        let t = groovelint_core::read_track(&folder.join(format!("{i}.mp3"))).unwrap();
        assert_eq!((t.embedded_pictures, t.embedded_pixels), (1, 800));
    }
    // and the other way round
    fs::remove_file(folder.join("folder.jpg")).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let url = run("save");
    let embedded = groovelint_core::embedded_cover(&folder.join("1.mp3")).unwrap();
    assert_eq!(fs::read(folder.join("cover.jpg")).unwrap(), embedded);

    // undoing does not touch what somebody has changed since
    fs::write(folder.join("cover.jpg"), jpeg(50, 1)).unwrap();
    s.post(&url, "action=undo");
    s.wait_until_idle();
    assert!(folder.join("cover.jpg").exists());
    assert!(s.get(&url).body.contains("there is another cover by now"));
}

#[test]
fn covers_from_other_albums_and_wrong_input() {
    let s = Server::start(4000);
    s.allow_changes();
    let found = albums(&s);
    let (target, tracks) = &found["mp3"];
    let (other, _) = &found["flac"];
    let (target, other) = (target.to_str().unwrap(), other.to_str().unwrap());
    let search = [("lib", "1"), ("folder", target), ("q", other)];
    let page = s.get(&format!("/cover/edit?{}", encode(&search))).body;
    assert!(page.contains("from_lib=1"), "{page}");

    let source = format!("1:{other}/cover.jpg");
    let track = tracks[0].to_str().unwrap();
    let form = [
        ("lib", "1"),
        ("folder", target),
        ("source", &source),
        ("track", track),
    ];
    let (status, url, body) = upload(&s, &form, b"");
    assert!(status == 303 || body.contains("Nothing to do"), "{body}");
    if status == 303 {
        assert!(s.get(&url).body.contains("Preview for 1 files"));
    }

    // only files the scan knows
    for path in ["1:../g.db", "1:/etc/passwd", "7:x", "nonsense"] {
        let form = [
            ("lib", "1"),
            ("folder", target),
            ("source", path),
            ("track", track),
        ];
        assert_eq!(upload(&s, &form, b"").0, 400, "{path}");
    }
    for query in [
        "lib=1&path=../g.db",
        "lib=1&path=/etc/passwd",
        "lib=9&path=x",
    ] {
        assert_eq!(s.get(&format!("/image?{query}")).status, 404);
    }
    assert_eq!(s.get("/picture/1/abc").status, 404);
    let form = [
        ("lib", "1"),
        ("folder", target),
        ("source", "upload"),
        ("track", track),
    ];
    let (status, _, body) = upload(&s, &form, b"<svg onload=alert(1)>");
    assert_eq!(status, 400);
    assert!(body.contains("only JPEG, PNG and WebP"), "{body}");
    assert_eq!(upload(&s, &form, &vec![0xff; 13 << 20]).0, 400);
}

/// A form post like that of the script; the answer is JSON.
fn change(s: &Server, form: &[(&str, &str)]) -> serde_json::Value {
    let a = s.request(
        "POST",
        "/files/change",
        "Accept: application/json\r\n",
        &encode(form),
    );
    serde_json::from_str(&a.body).unwrap()
}

#[test]
fn browsing_and_editing_by_hand() {
    let s = Server::start(4000);
    let found = albums(&s);
    let (folder, tracks) = &found["mp3"];
    let files: Vec<String> = tracks
        .iter()
        .map(|t| format!("1:{}", t.to_str().unwrap()))
        .collect();
    let name = folder.to_str().unwrap();
    let one = ("file", files[0].as_str());
    let read = |i: usize| edit::read(&s.music().join(&tracks[i]), Field::ALL.into_iter()).unwrap();

    let before: Vec<Fields> = (0..tracks.len()).map(read).collect();

    // not allowed yet
    let new = [
        one,
        ("action", "save"),
        ("o.composer", ""),
        ("f.composer", "X"),
    ];
    assert!(change(&s, &new)["error"]
        .as_str()
        .unwrap()
        .contains("may not change"));
    s.allow_changes();

    let page = s
        .get(&format!(
            "/files?{}",
            encode(&[("folder", name), ("lib", "1")])
        ))
        .body;
    assert!(page.contains(&format!("{} files", tracks.len())), "{page}");
    let artist = read(0)[&Field::Artist][0].clone();
    let by = [("view", "artist"), ("value", artist.as_str())];
    assert!(s
        .get(&format!("/files?{}", encode(&by)))
        .body
        .contains(&artist));
    for sort in ["title", "track", "genre", "length", "cover"] {
        let q = [
            ("lib", "1"),
            ("sub", "1"),
            ("sort", sort),
            ("desc", "1"),
            ("page", "1"),
        ];
        assert_eq!(
            s.get(&format!("/files?{}", encode(&q))).status,
            200,
            "{sort}"
        );
    }
    // whatever is typed is searched for literally
    for q in ["100%", "'; DROP TABLE file; --", "\u{0}", "ÄÖ"] {
        assert_eq!(
            s.get(&format!("/files?{}", encode(&[("q", q)]))).status,
            200
        );
    }

    // fill an empty field, empty a full one, leave out what is the same
    let title = read(0)[&Field::Title][0].clone();
    let form = [
        one,
        ("action", "save"),
        ("o.composer", ""),
        ("f.composer", " Clara Schumann "),
        ("o.title", title.as_str()),
        ("f.title", ""),
        ("o.album", "same"),
        ("f.album", "same"),
        ("o.genre", "whatever"),
        ("f.genre", "House; Techno"),
    ];
    let run = change(&s, &form);
    s.wait_until_idle();
    let now = read(0);
    assert_eq!(now[&Field::Composer], ["Clara Schumann"]);
    assert!(now[&Field::Title].is_empty());
    assert_eq!(now[&Field::Genre], ["House", "Techno"]);
    assert_eq!(now[&Field::Artist], [artist.as_str()]);
    let suggest = s.get("/files/suggest?field=genre&q=tec").body;
    assert_eq!(suggest, "[\"Techno\"]");
    let outcome = s.get(&format!("/files/outcome?run={}", run["run"])).body;
    assert!(
        outcome.contains("\"done\":1") && outcome.contains("\"busy\":false"),
        "{outcome}"
    );
    // what the browser shows while it waits
    let outcome: serde_json::Value = serde_json::from_str(&outcome).unwrap();
    assert_eq!(outcome["waiting"], false, "{outcome}");
    assert!(outcome["text"].is_string() && outcome["at"].is_u64() && outcome["of"].is_u64());
    s.post(&format!("/changes/{}", run["run"]), "action=undo");
    s.wait_until_idle();

    // several files: different values are only shown as such
    let mut all: Vec<(&str, &str)> = files.iter().map(|f| ("file", f.as_str())).collect();
    let panel = s.post("/files/show", &encode(&all)).body;
    assert!(panel.contains("different values") && panel.contains("Number the tracks"));
    assert_eq!(change(&s, &all)["error"], "Nothing has been changed.");
    all.extend([
        ("action", "number"),
        ("start", "5"),
        ("with_total", "1"),
        ("per_folder", "1"),
    ]);
    let run = change(&s, &all);
    assert_eq!(run["applied"], false, "{run}");
    let url = format!("/changes/{}", run["run"]);
    s.post(&url, "action=apply");
    s.wait_until_idle();
    assert_eq!(read(1)[&Field::TrackNumber], ["6"]);
    assert_eq!(
        read(1)[&Field::TrackTotal],
        [(4 + tracks.len()).to_string()]
    );
    s.post(&url, "action=undo");
    s.wait_until_idle();

    let copy = [
        one,
        ("action", "copy"),
        ("from", "title"),
        ("to", "comment"),
    ];
    let url = format!("/changes/{}", change(&s, &copy)["run"]);
    s.post(&url, "action=apply");
    s.wait_until_idle();
    assert_eq!(read(0)[&Field::Comment], [title.as_str()]);
    s.post(&url, "action=undo");
    s.wait_until_idle();
    let after: Vec<Fields> = (0..tracks.len()).map(read).collect();
    assert_eq!(after, before);

    // unknown files are not touched
    for file in ["1:../g.db", "9:x", "nonsense"] {
        let form = [
            ("file", file),
            ("action", "save"),
            ("o.title", ""),
            ("f.title", "x"),
        ];
        assert!(change(&s, &form)["error"].is_string());
        assert!(s
            .post("/files/show", &encode(&form[..1]))
            .body
            .contains("Select files"));
    }
}

#[test]
fn login_protects_everything() {
    let s = Server::start(100);
    assert_eq!(s.get("/access").status, 200);
    let set = |form: &[(&str, &str)], headers: &str| {
        s.request("POST", "/access", headers, &encode(form)).status
    };
    assert_eq!(set(&[("new", "short"), ("again", "short")], ""), 400);
    assert_eq!(
        set(&[("new", "long enough"), ("again", "different")], ""),
        400
    );
    let long = [("new", "long enough"), ("again", "long enough")];
    assert_eq!(set(&long, ""), 303);

    for path in [
        "/",
        "/files",
        "/backup",
        "/access",
        "/changes",
        "/covers",
        "/settings",
    ] {
        let a = s.get(path);
        assert_eq!(a.status, 303, "{path}");
        assert!(a.head.contains("location: /login?next=%2f"), "{}", a.head);
        assert!(a.body.is_empty());
    }
    assert_eq!(s.get("/api/report").status, 401);
    for path in [
        "/scan",
        "/files/change",
        "/backup/now",
        "/settings",
        "/logout",
    ] {
        assert_eq!(s.post(path, "").status, 401, "{path}");
    }
    assert_eq!(set(&long, ""), 401, "nobody may simply set a new password");
    let script = s.request("GET", "/status", "Sec-Fetch-Dest: empty\r\n", "");
    assert_eq!(script.status, 401);
    for path in ["/health", "/login", "/static/style.css"] {
        assert_eq!(s.get(path).status, 200, "{path}");
    }

    let login = |password: &str, next: &str| {
        s.post("/login", &encode(&[("password", password), ("next", next)]))
    };
    assert_eq!(login("wrong password", "/").status, 401);
    assert_eq!(login("", "/").status, 401);
    let elsewhere = login("long enough", "//evil.example/");
    assert!(
        elsewhere.head.contains("location: /\r\n"),
        "{}",
        elsewhere.head
    );
    let a = login("long enough", "/files?lib=1");
    assert!(a.head.contains("location: /files?lib=1"), "{}", a.head);
    let cookie = a
        .head
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .unwrap();
    assert!(cookie.contains("httponly") && cookie.contains("samesite=lax"));
    let cookie = format!("Cookie: x=1; {}\r\n", cookie.split(';').next().unwrap());
    assert_eq!(s.request("GET", "/files", &cookie, "").status, 200);
    // the cookie does not help other websites
    let foreign = format!("{cookie}Origin: http://evil.example\r\n");
    assert_eq!(s.request("POST", "/scan", &foreign, "").status, 403);
    // eDpsb25nIGVub3VnaA==: "x:long enough"
    let basic = "Authorization: Basic eDpsb25nIGVub3VnaA==\r\n";
    assert_eq!(s.request("GET", "/api/report", basic, "").status, 200);
    let basic = "Authorization: Basic eDp3cm9uZw==\r\n";
    assert_eq!(s.request("GET", "/api/report", basic, "").status, 401);

    assert_eq!(set(&[("old", "wrong"), ("remove", "1")], &cookie), 400);
    assert_eq!(s.request("POST", "/logout", &cookie, "").status, 303);
    assert_eq!(s.request("GET", "/files", &cookie, "").status, 303);
}

#[test]
fn backup_and_restore() {
    let s = Server::start(200);
    s.allow_changes();
    let folder = s.dir.path().join("backups");
    fs::create_dir(&folder).unwrap();
    let config = s.dir.path().join("groovelint.toml");
    let text = fs::read_to_string(&config).unwrap();
    let text = format!("{text}[backup]\nevery = \"never\"\nkeep_days = 1\nkeep_weeks = 0\nkeep_months = 0\nfolder = {folder:?}\n");
    fs::write(&config, text).unwrap();
    // something that is not ours, and an old backup of ours
    fs::write(folder.join("photo.jpg"), "x").unwrap();
    fs::write(folder.join("groovelint-20200101T000000Z.tar.gz"), "x").unwrap();

    // a change with a cover, so that there is something to lose
    let file = albums_with_mp3(&s);
    let before = fs::read(s.music().join(&file)).unwrap();
    let form = [
        ("file", format!("1:{}", file.to_str().unwrap())),
        ("action", "save".to_owned()),
        ("o.title", "x".to_owned()),
        ("f.title", "Changed".to_owned()),
    ];
    let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let run = change(&s, &form)["run"].to_string();
    s.wait_until_idle();

    assert_eq!(s.post("/backup/now", "").status, 303);
    let start = Instant::now();
    while s.get("/status").body.contains("\"backup\":true") {
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(50));
    }
    let page = s.get("/backup").body;
    assert!(page.contains("last good one"), "{page}");
    let names: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(
        names.len(),
        2,
        "the old one is gone, nothing else: {names:?}"
    );
    let name = names.iter().find(|n| *n != "photo.jpg").unwrap();
    assert_eq!(s.get(&format!("/backup/file/{name}")).status, 200);
    for wrong in [
        "photo.jpg",
        "..%2Fg.db",
        "groovelint-20200101T000000Z.tar.gz",
    ] {
        assert_eq!(
            s.get(&format!("/backup/file/{wrong}")).status,
            404,
            "{wrong}"
        );
    }

    let restore = |dir: &Path, from: &Path| {
        Command::new(env!("CARGO_BIN_EXE_groovelint"))
            .arg("restore")
            .arg(from)
            .env("GROOVELINT_DB", dir.join("g.db"))
            .output()
            .unwrap()
    };
    let out = restore(s.dir.path(), &folder.join(name));
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("still running"));

    // everything lost: back from the backup, and the change can still be undone
    let mut s = s;
    s.child.kill().unwrap();
    s.child.wait().unwrap();
    let dir = std::mem::replace(&mut s.dir, tempfile::tempdir().unwrap());
    drop(s);
    fs::write(dir.path().join("g.db"), "rubbish").unwrap();
    fs::remove_file(&config).unwrap();
    let out = restore(dir.path(), &folder.join("photo.jpg"));
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        fs::read(dir.path().join("g.db")).unwrap(),
        b"rubbish",
        "nothing was touched"
    );
    let out = restore(dir.path(), &folder.join(name));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let kept = fs::read_dir(dir.path()).unwrap().filter(|e| {
        let name = e.as_ref().unwrap().file_name();
        name.to_string_lossy().starts_with("g.db.before-")
    });
    assert_eq!(kept.count(), 1);

    let s = Server::start_in(dir);
    s.post(&format!("/changes/{run}"), "action=undo");
    s.wait_until_idle();
    assert!(fs::read(s.music().join(&file)).unwrap() == before);
}

/// Path of a readable MP3 file with a title.
fn albums_with_mp3(s: &Server) -> PathBuf {
    let all = tags(&s.music());
    let mut all = all.into_iter().filter(|(p, t)| {
        p.extension().is_some_and(|e| e == "mp3") && t.as_ref().is_ok_and(|t| t.title.is_some())
    });
    all.next().unwrap().0
}

/// Bytes of an MP3 file without ID3v1, and one with.
fn with_and_without_id3v1(s: &Server) -> (PathBuf, Vec<u8>) {
    let file = albums_with_mp3(s);
    let data = fs::read(s.music().join(&file)).unwrap();
    assert!(!data[data.len() - 128..].starts_with(b"TAG"));
    (file, data)
}

#[test]
fn id3v1_and_id3v2() {
    let s = Server::start(300);
    s.allow_changes();
    let (file, original) = with_and_without_id3v1(&s);
    let full = s.music().join(&file);
    let id = format!("1:{}", file.to_str().unwrap());
    let sync = |to: &str| {
        let form = [("file", id.as_str()), ("action", "id3v1"), ("v1", to)];
        change(&s, &form)
    };
    let apply = |run: &serde_json::Value| {
        let url = format!("/changes/{}", run["run"]);
        s.post(&url, "action=apply");
        s.wait_until_idle();
        let page = s.get(&url).body;
        assert!(page.contains("1 files: 1 changed"), "{page}");
        url
    };
    let v1 = || {
        let tag = edit::read_id3v1(&full).unwrap();
        tag.map(|t| edit::id3v1::parse(&t))
    };
    let v2 = |f: Field| edit::read(&full, [f].into_iter()).unwrap()[&f].clone();

    // from ID3v2 to ID3v1, and back to the very same bytes
    let url = apply(&sync("to_v1"));
    assert_eq!(v1().unwrap()[&Field::Artist], v2(Field::Artist));
    assert_eq!(sync("to_v1")["error"], "Nothing has to be changed.");
    let copied = fs::read(&full).unwrap();
    assert_eq!(copied.len(), original.len() + 128);
    s.post(&url, "action=undo");
    s.wait_until_idle();
    assert!(fs::read(&full).unwrap() == original);

    // an old tag that knows more
    let mut tag = edit::id3v1::build(&[(Field::Comment, vec!["Old comment".to_owned()])].into());
    tag.as_mut().unwrap()[33..38].copy_from_slice(b"Wrong");
    let old = [original.as_slice(), tag.as_ref().unwrap()].concat();
    fs::write(&full, &old).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let artist = v2(Field::Artist);
    for (to, has_v1) in [("to_v2", true), ("both", true), ("remove", false)] {
        let url = apply(&sync(to));
        assert_eq!(v2(Field::Comment), ["Old comment"], "{to}");
        assert_eq!(v2(Field::Artist), artist, "ID3v2 is right");
        assert_eq!(v1().is_some(), has_v1, "{to}");
        if to == "both" {
            assert_eq!(v1().unwrap()[&Field::Artist], artist);
        }
        s.post(&url, "action=undo");
        s.wait_until_idle();
        assert_eq!(v2(Field::Comment), Vec::<String>::new());
        assert_eq!(edit::read_id3v1(&full).unwrap(), tag, "{to}");
    }

    // with every change, as set
    let config = s.dir.path().join("groovelint.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("id3v1 = \"both\"\n{text}")).unwrap();
    let form = [
        ("file", id.as_str()),
        ("action", "save"),
        ("o.title", "x"),
        ("f.title", "Neu"),
    ];
    let run = change(&s, &form);
    s.wait_until_idle();
    let now = v1().unwrap();
    assert_eq!(
        (now[&Field::Title][0].as_str(), &now[&Field::Artist]),
        ("Neu", &artist)
    );
    assert_eq!(v2(Field::Comment), ["Old comment"]);
    s.post(&format!("/changes/{}", run["run"]), "action=undo");
    s.wait_until_idle();
    assert_eq!(edit::read_id3v1(&full).unwrap(), tag);
    assert!(v2(Field::Comment).is_empty() && v2(Field::Title) != ["Neu"]);
}

#[test]
fn own_fields_and_several_values() {
    let s = Server::start(4000);
    s.allow_changes();
    let mut kinds = 0;
    for (kind, (_, tracks)) in albums(&s) {
        let Some(file) = tracks.first() else {
            continue;
        };
        let full = s.music().join(file);
        if !edit::supported(&full) || groovelint_core::read_track(&full).is_err() {
            continue;
        }
        kinds += 1;
        let id = format!("1:{}", file.to_str().unwrap());
        let original = fs::read(&full).unwrap();
        let energy = Field::typed("Energy").unwrap();
        let copyright = Field::typed("COPYRIGHT").unwrap();
        let fields = [
            Field::Artist,
            Field::Genre,
            Field::Composer,
            energy,
            copyright,
        ];
        let read = || edit::read(&full, fields.into_iter()).unwrap();
        let old = read();
        let undo = |run: &serde_json::Value| {
            s.post(&format!("/changes/{}", run["run"]), "action=undo");
            s.wait_until_idle();
        };

        let first = change(
            &s,
            &[
                ("file", &id),
                ("action", "save"),
                ("o.artist", "?"),
                ("f.artist", "Ä; B ; Ж"),
                ("new.name", "Energy"),
                ("new.value", "7; high"),
            ],
        );
        s.wait_until_idle();
        let now = read();
        assert_eq!(now[&Field::Artist], ["Ä", "B", "Ж"], "{kind}: {first}");
        assert_eq!(now[&energy], ["7", "high"], "{kind}");
        assert_eq!(now[&Field::Genre], old[&Field::Genre]);
        let panel = s.post("/files/show", &encode(&[("file", &id)])).body;
        assert!(panel.contains(r#"value="Ä; B; Ж""#), "{panel}");
        assert!(
            panel.contains(r#"<option value="7; high" selected>"#),
            "{kind}"
        );

        // written in another way, it is the same field
        let second = change(
            &s,
            &[
                ("file", &id),
                ("action", "save"),
                ("o.other:ENERGY", "7; high"),
                ("f.other:ENERGY", "8"),
                ("new.name", "copyright"),
                ("new.value", "Me"),
            ],
        );
        s.wait_until_idle();
        let others = edit::others(&full).unwrap();
        assert_eq!(
            (&others[&energy][..], &others[&copyright][..]),
            (&["8".to_owned()][..], &["Me".to_owned()][..])
        );
        // groups know that the scan has only the first artist
        let form = [
            ("file", id.as_str()),
            ("action", "replace"),
            ("r.field", "artist"),
            ("r.find", "B"),
            ("r.with", "C"),
        ];
        let third = change(&s, &form);
        s.post(&format!("/changes/{}", third["run"]), "action=apply");
        s.wait_until_idle();
        assert_eq!(read()[&Field::Artist], ["Ä", "C", "Ж"], "{kind}: {third}");
        // the name of the field in a tool
        let form = [
            ("file", id.as_str()),
            ("action", "copy"),
            ("from", "other"),
            ("from.other", "energy"),
            ("to", "composer"),
        ];
        let fourth = change(&s, &form);
        s.post(&format!("/changes/{}", fourth["run"]), "action=apply");
        s.wait_until_idle();
        assert_eq!(read()[&Field::Composer], ["8"], "{kind}: {fourth}");

        for run in [&fourth, &third, &second, &first] {
            undo(run);
        }
        assert_eq!(read(), old, "{kind}");
        assert_eq!(edit::others(&full).unwrap().get(&energy), None);
        if edit::is_mp3(&full) {
            assert!(fs::read(&full).unwrap() == original);
        }
        let bad = [
            ("file", id.as_str()),
            ("action", "save"),
            ("new.name", "a=b"),
            ("new.value", "x"),
        ];
        assert!(change(&s, &bad)["error"].is_string());
    }
    assert!(kinds >= 4, "{kinds}");
}

#[test]
fn versions_of_id3v2() {
    let s = Server::start(300);
    s.allow_changes();
    let (file, original) = with_and_without_id3v1(&s);
    let full = s.music().join(&file);
    let id = format!("1:{}", file.to_str().unwrap());
    let old = edit::id3v2_version(&full).unwrap();
    let new = if old == 3 { 4 } else { 3 };
    let convert = |to: u8| {
        let to = to.to_string();
        let form = [("file", id.as_str()), ("action", "id3v2"), ("version", &to)];
        change(&s, &form)
    };
    let post = |run: &serde_json::Value, action: &str| {
        let url = format!("/changes/{}", run["run"]);
        s.post(&url, &format!("action={action}"));
        s.wait_until_idle();
        s.get(&url).body
    };
    let all = || edit::read(&full, Field::ALL.into_iter()).unwrap();
    let before = all();

    assert_eq!(convert(old)["error"], "Nothing has to be changed.");
    assert!(convert(2)["error"].is_string());
    let run = convert(new);
    let page = s.get(&format!("/changes/{}", run["run"])).body;
    assert!(page.contains(&format!("<del>ID3v2.{old}</del>")), "{page}");
    assert!(post(&run, "apply").contains("1 files: 1 changed"));
    assert_eq!(edit::id3v2_version(&full), Some(new));
    assert_eq!(all(), before);

    // another change on top has to be taken back first
    let form = [
        ("file", id.as_str()),
        ("action", "save"),
        ("o.title", "x"),
        ("f.title", "Größe Ж"),
    ];
    let title = change(&s, &form);
    s.wait_until_idle();
    let page = post(&run, "undo");
    assert!(page.contains("the tag has been changed since"), "{page}");
    assert_eq!(edit::id3v2_version(&full), Some(new));
    post(&title, "undo");
    post(&run, "undo");
    assert!(fs::read(&full).unwrap() == original);

    // together with other steps, in one run
    let config = s.dir.path().join("groovelint.toml");
    let text = fs::read_to_string(&config).unwrap();
    let group = format!(
        "{text}\n[[action_group]]\nname = \"All\"\nsteps = [\n\
         {{ do = \"set\", field = \"other:Energy\", values = [\"7\"] }},\n\
         {{ do = \"case\", fields = [\"title\"], to = \"upper\" }},\n\
         {{ do = \"id3v2\", version = {new} }},\n]\n"
    );
    fs::write(&config, group).unwrap();
    let form = [("file", id.as_str()), ("action", "group"), ("group", "All")];
    let run = change(&s, &form);
    let page = post(&run, "apply");
    assert!(page.contains("2 changed"), "{run} {page}");
    assert_eq!(edit::id3v2_version(&full), Some(new));
    let energy = Field::typed("energy").unwrap();
    assert_eq!(edit::others(&full).unwrap()[&energy], ["7"]);
    post(&run, "undo");
    assert_eq!(all(), before);
    assert!(fs::read(&full).unwrap() == original);
}

#[test]
fn groups_and_fixes() {
    let s = Server::start(400);
    s.allow_changes();
    let post = |form: &[(&str, &str)]| s.post("/groups", &encode(form)).status;
    assert_eq!(post(&[("what", "create"), ("group", "Tidy")]), 303);
    assert_eq!(post(&[("what", "create"), ("group", "Tidy")]), 400);
    let add = [("what", "add"), ("group", "Tidy")];
    let step = |more: &[(&str, &str)]| post(&[&add[..], more].concat());
    assert_eq!(
        step(&[("action", "case"), ("c.to", "upper"), ("c.field", "title")]),
        303
    );
    assert_eq!(
        step(&[
            ("action", "compose"),
            ("m.to", "comment"),
            ("m.pattern", "<title>!")
        ]),
        303
    );
    assert_eq!(step(&[("action", "replace"), ("r.find", "(")]), 303);
    assert_eq!(
        step(&[("action", "replace"), ("r.find", "("), ("r.regex", "1")]),
        400
    );
    assert_eq!(
        step(&[("action", "copy"), ("from", "title"), ("to", "title")]),
        400
    );
    assert_eq!(step(&[("action", "nonsense")]), 400);
    assert_eq!(
        post(&[("what", "up"), ("group", "Tidy"), ("index", "2")]),
        303
    );
    assert_eq!(
        post(&[("what", "drop"), ("group", "Tidy"), ("index", "1")]),
        303
    );
    let page = s.get("/groups").body;
    assert!(
        page.contains("UPPER CASE") && !page.contains("Replace “(”"),
        "{page}"
    );

    let file = albums_with_mp3(&s);
    let id = format!("1:{}", file.to_str().unwrap());
    let panel = s.post("/files/show", &encode(&[("file", &id)])).body;
    assert!(panel.contains("Action group") && panel.contains("Tidy"));
    let read = || {
        let fields = [Field::Title, Field::Comment].into_iter();
        edit::read(&s.music().join(&file), fields).unwrap()
    };
    let before = read();
    let run = change(&s, &[("file", &id), ("action", "group"), ("group", "Tidy")]);
    let url = format!("/changes/{}", run["run"]);
    s.post(&url, "action=apply");
    s.wait_until_idle();
    let title = before[&Field::Title][0].to_uppercase();
    assert_eq!(read()[&Field::Title], [title.as_str()]);
    assert_eq!(read()[&Field::Comment], [format!("{title}!")]);
    s.post(&url, "action=undo");
    s.wait_until_idle();
    assert_eq!(read(), before);

    // on a folder
    let folder = file.parent().unwrap().to_str().unwrap();
    let a = s.post(
        "/groups/run",
        &encode(&[("group", "Tidy"), ("folder", folder)]),
    );
    assert_eq!(a.status, 303, "{}", a.body);
    assert_eq!(s.post("/groups/run", "group=nothing").status, 400);

    // the generator has put spaces and HTML entities into some titles
    let dirty = |s: &Server| {
        let rules = &s.report()["summary"]["by_rule"];
        rules["whitespace"].as_u64().unwrap_or(0) + rules["html-entity"].as_u64().unwrap_or(0)
    };
    assert!(dirty(&s) > 0);
    let a = s.post("/fix", "");
    let url = a
        .head
        .lines()
        .find_map(|l| l.strip_prefix("location: "))
        .unwrap()
        .to_owned();
    s.post(&url, "action=apply");
    s.wait_until_idle();
    assert_eq!(dirty(&s), 0);
    assert_eq!(post(&[("what", "delete"), ("group", "Tidy")]), 303);
    assert!(!s.get("/groups").body.contains("Tidy</h2>"));
}

#[test]
fn log_at_the_start() {
    let s = Server::start(50);
    for part in [
        concat!("version ", env!("CARGO_PKG_VERSION")),
        "g.db, ",
        " KB, 0 changes to undo",
        "defaults are used",
        "/music, 0 files known, read-only",
        "scan only on request",
        "no backup",
        "no password",
    ] {
        assert!(s.log.contains(part), "{part}: {}", s.log);
    }
}

/// iTunes keeps its volume data as a comment with a name.
#[test]
fn comments_of_other_programs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.mp3");
    let opts = Options {
        tracks: 60,
        seed: 5,
        defect_percent: 0,
    };
    let music = dir.path().join("music");
    generate(&music, &opts).unwrap();
    let mp3 = |p: &&PathBuf| edit::is_mp3(p);
    let files = contents(&music);
    fs::copy(music.join(files.keys().find(mp3).unwrap()), &path).unwrap();

    // put a named comment in front of all other frames
    edit::write(
        &path,
        1,
        &[(Field::Comment, vec!["Mine".to_owned()])].into(),
    )
    .unwrap();
    let mut data = fs::read(&path).unwrap();
    let frame = b"COMM\0\0\0\x12\0\0\0engiTunNORM\0 0000";
    let body = frame.len() - 10;
    let mut frame = frame.to_vec();
    frame[7] = u8::try_from(body).unwrap();
    data.splice(10..10, frame.iter().copied());
    let size = data[6..10].iter().fold(0, |n, b| n << 7 | usize::from(*b)) + frame.len();
    for (i, b) in data[6..10].iter_mut().enumerate() {
        *b = u8::try_from(size >> (21 - 7 * i) & 127).unwrap();
    }
    fs::write(&path, &data).unwrap();

    let comment =
        || edit::read(&path, [Field::Comment].into_iter()).unwrap()[&Field::Comment].clone();
    assert_eq!(comment(), ["Mine"]);
    let others = edit::details(&path).unwrap().others;
    let named = |(k, v): &(String, String)| k == "Comment (iTunNORM)" && v == " 0000";
    assert!(others.iter().any(named), "{others:?}");
    edit::write(&path, 1, &[(Field::Comment, vec!["New".to_owned()])].into()).unwrap();
    assert_eq!(comment(), ["New"]);
    edit::write(
        &path,
        1,
        &[(Field::Comment, vec!["Mine".to_owned()])].into(),
    )
    .unwrap();
    assert!(fs::read(&path).unwrap() == data);
}

#[test]
fn setup_on_the_first_start() {
    let s = Server::start(100);
    let file = s.dir.path().join("groovelint.toml");
    let to = |a: &Answer| {
        let line = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        line.unwrap_or_default().to_owned()
    };
    assert_eq!(to(&s.get("/")), "/setup/music");
    let page = s.get("/setup/music").body;
    assert!(page.contains("Welcome") && page.contains("Skip the setup"));
    assert!(!page.contains(">0 files"), "the scan is finished");
    assert_eq!(s.get("/setup/nonsense").status, 404);
    assert!(!file.exists(), "looking changes nothing");

    let a = s.post("/setup/music", "");
    assert_eq!((a.status, to(&a).as_str()), (303, "/setup/changes"));
    assert_eq!(s.get("/").status, 200, "asks only once");
    assert!(!s.get("/setup/music").body.contains("Skip the setup"));

    // a folder that cannot be changed is refused, and nothing is saved
    let form = encode(&[("writable", "/does/not/exist")]);
    let a = s.post("/setup/changes", &form);
    assert_eq!(a.status, 400);
    assert!(a.body.contains("Not saved") && a.body.contains(":ro"));
    let music = s.music().canonicalize().unwrap();
    let music = music.to_str().unwrap();
    let a = s.post("/setup/changes", &encode(&[("writable", music)]));
    assert_eq!(to(&a), "/setup/features");

    // without the backup, its page is left out
    let some = [("feature", "files"), ("feature", "genres")];
    assert_eq!(
        to(&s.post("/setup/features", &encode(&some))),
        "/setup/rules"
    );
    let rules = [("rule", "whitespace"), ("tag", "title")];
    let a = s.post("/setup/rules", &encode(&rules));
    assert_eq!(to(&a), "/setup/login");
    let text = fs::read_to_string(&file).unwrap();
    for part in [music, "file_names", "\"backup\"", "cover-missing"] {
        assert!(text.contains(part), "{part}: {text}");
    }

    // no password is fine, two different ones are not
    assert_eq!(to(&s.post("/setup/login", "")), "/setup/done");
    let two = [("new", "long enough"), ("again", "different")];
    assert_eq!(s.post("/setup/login", &encode(&two)).status, 400);
    assert_eq!(s.get("/files").status, 200, "still open");
    let done = s.get("/setup/done").body;
    assert!(done.contains("may be changed") && done.contains("Covers"));
    assert_eq!(to(&s.post("/setup/done", "")), "/");

    // who sets a password stays logged in
    let two = [("new", "long enough"), ("again", "long enough")];
    let a = s.post("/setup/login", &encode(&two));
    let cookie = a.head.lines().find_map(|l| l.strip_prefix("set-cookie: "));
    let cookie = cookie.unwrap().split(';').next().unwrap();
    assert_eq!(s.get("/setup/done").status, 303);
    let own = format!("Cookie: {cookie}\r\n");
    assert_eq!(s.request("GET", "/setup/done", &own, "").status, 200);
}

#[test]
fn features_can_be_switched_off() {
    let s = Server::start(300);
    s.allow_changes();
    let features = [
        ("library", "/library"),
        ("files", "/files"),
        ("genres", "/genres"),
        ("file_names", "/filenames"),
        ("covers", "/covers"),
        ("sort", "/sort"),
        ("playlists", "/playlists"),
        ("export", "/export"),
        ("actions", "/groups"),
        ("backup", "/backup"),
    ];
    let file = s.dir.path().join("groovelint.toml");
    let before = fs::read_to_string(&file).unwrap();
    let r = s.report();
    let folder = r["albums"][0]["folder"].as_str().unwrap();
    let album = format!("/folder?{}", encode(&[("lib", "1"), ("folder", folder)]));
    let places = ["/?q=", "/settings", "/access", "/changes", &album];
    for (_, url) in features {
        assert_eq!(s.get(url).status, 200, "{url}");
    }
    for (name, url) in features {
        fs::write(&file, format!("{before}features_off = [{name:?}]\n")).unwrap();
        let a = s.get(url);
        assert_eq!(a.status, 404, "{url}");
        assert!(a.body.contains("switched off"));
        assert_eq!(s.post(url, "").status, 404, "{url}");
        let others = features.iter().filter(|(n, _)| *n != name);
        let pages = places.iter().copied().chain(others.map(|(_, u)| *u));
        for page in pages {
            let a = s.get(page);
            assert_eq!(a.status, 200, "{page} without {name}");
            let link = |end: &str| a.body.contains(&format!("href=\"{url}{end}"));
            assert!(!link("\"") && !link("?"), "{page} leads to {url}");
        }
    }
    let off = format!("{before}features_off = [\"covers\", \"fixes\"]\n");
    fs::write(&file, off).unwrap();
    assert_eq!(s.get("/cover/edit?lib=1&folder=x").status, 404);
    assert!(!s.get(&album).body.contains("/cover/edit"));
    assert_eq!(s.post("/fix", "rule=whitespace").status, 404);

    // the settings: only forms that know features change them
    let old = encode(&[("min_album_percent", "50"), ("min_cover_pixels", "300")]);
    assert_eq!(s.post("/settings", &old).status, 303);
    assert!(fs::read_to_string(&file).unwrap().contains("fixes"));
    let new = format!("{old}&features=1&feature=covers");
    assert_eq!(s.post("/settings", &new).status, 303);
    assert_eq!(s.get("/covers").status, 200);
    assert_eq!(s.get("/genres").status, 404);
}

/// Everything other programs do with FLAC tags: several artists, two names for the same
/// thing, number and total in one entry.
#[test]
fn flac_entries_are_kept_exactly() {
    let s = Server::start(200);
    s.allow_changes();
    let music = s.music().canonicalize().unwrap();
    let files = contents(&music);
    let is_flac = |p: &&PathBuf| p.extension().is_some_and(|e| e == "flac");
    let source = files.keys().filter(is_flac).find(|p| {
        let track = groovelint_core::read_track(&music.join(p));
        track.is_ok_and(|t| t.title.is_some())
    });
    let odd = music.join("Odd");
    fs::create_dir(&odd).unwrap();
    let file = odd.join("a.flac");
    fs::copy(music.join(source.unwrap()), &file).unwrap();
    let own = |list: &[(&str, &str)]| -> edit::Items {
        let one = |(k, v): &(&str, &str)| ((*k).to_owned(), (*v).to_owned());
        list.iter().map(one).collect()
    };
    let entries = |path: &Path| {
        let all: Fields = Field::ALL.into_iter().map(|f| (f, Vec::new())).collect();
        let mut items = edit::items(path, &all).unwrap().unwrap().0;
        items.sort();
        items
    };
    let strange = own(&[
        ("ARTIST", "Ann ft. X"),
        ("ARTIST", "Bob"),
        ("Album Artist", "Ann"),
        ("DATE", "2021-05-17"),
        ("TOTALTRACKS", "12"),
        ("TRACKNUMBER", "03/12"),
        ("TRACKTOTAL", "12"),
        ("YEAR", "2021"),
        ("title", "Song"),
    ]);
    let read: Fields = [
        (Field::Artist, vec!["Ann ft. X".into(), "Bob".into()]),
        (Field::AlbumArtist, vec!["Ann".into()]),
        (Field::Date, vec!["2021-05-17".into()]),
        (Field::TrackNumber, vec!["3".into()]),
        (Field::TrackTotal, vec!["12".into()]),
        (Field::Title, vec!["Song".into()]),
    ]
    .into();
    let rest = Field::ALL.into_iter().filter(|f| !read.contains_key(f));
    let empty: Fields = rest.map(|f| (f, Vec::new())).collect();
    edit::write(&file, 1, &empty).unwrap();
    edit::write_items(&file, 1, &read, &strange).unwrap();
    let mut before = strange.clone();
    before.sort();
    assert_eq!(entries(&file), before);
    // a name that is no UTF-8 must not break the search
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        let name = std::ffi::OsStr::from_bytes(b"b\xff.flac");
        fs::copy(&file, odd.join(name)).unwrap();
    }
    s.post("/scan", "");
    s.wait_until_idle();
    let found = s.get("/files?lib=1&q=song+bob");
    assert_eq!(found.status, 200, "{}", found.body);
    assert_eq!(s.get("/files?lib=1&q=song").status, 200);

    let id = "1:Odd/a.flac";
    let apply = |form: &[(&str, &str)]| {
        let run = change(&s, &[&[("file", id)], form].concat());
        let url = format!("/changes/{}", run["run"]);
        s.post(&url, "action=apply");
        s.wait_until_idle();
        let page = s.get(&url).body;
        assert!(page.contains("1 files: 1 changed"), "{page}");
        url
    };
    let undo = |url: &str| {
        s.post(url, "action=undo");
        s.wait_until_idle();
        assert_eq!(entries(&file), before);
    };
    // only the title changes, "03/12" stays one entry
    let form = [
        ("action", "preview"),
        ("o.title", "Song"),
        ("f.title", "New"),
    ];
    let url = apply(&form);
    let now = entries(&file);
    assert!(
        now.contains(&("TRACKNUMBER".into(), "03/12".into())),
        "{now:?}"
    );
    undo(&url);

    let url = apply(&[
        ("action", "replace"),
        ("r.find", "ft."),
        ("r.with", "feat."),
    ]);
    let artists = edit::read(&file, [Field::Artist].into_iter()).unwrap();
    assert_eq!(artists[&Field::Artist], ["Ann feat. X", "Bob"]);
    undo(&url);

    let number = [("action", "number"), ("start", "7"), ("with_total", "1")];
    let url = apply(&number);
    let now = entries(&file);
    for part in [
        ("TRACKNUMBER", "7"),
        ("TRACKTOTAL", "7"),
        ("TOTALTRACKS", "7"),
    ] {
        assert!(now.contains(&(part.0.into(), part.1.into())), "{now:?}");
    }
    undo(&url);

    let form = [
        ("action", "preview"),
        ("o.date", "2021-05-17"),
        ("f.date", "1999-01-02"),
    ];
    let url = apply(&form);
    let now = entries(&file);
    assert!(now.contains(&("YEAR".into(), "1999".into())), "{now:?}");
    undo(&url);
}

/// The button of an album is for that album, also in the music folder itself.
#[test]
fn fixes_stay_in_their_folder() {
    let s = Server::start(100);
    s.allow_changes();
    let music = s.music();
    let files = contents(&music);
    let mp3 = files.keys().find(|p| edit::is_mp3(p)).unwrap();
    for folder in ["", "End ", "End /Below"] {
        let folder = music.join(folder);
        fs::create_dir_all(&folder).unwrap();
        fs::copy(music.join(mp3), folder.join("zz.mp3")).unwrap();
        let title = [(Field::Title, vec![" X ".to_owned()])].into();
        edit::write(&folder.join("zz.mp3"), 1, &title).unwrap();
    }
    s.post("/scan", "");
    s.wait_until_idle();
    let planned = |form: &[(&str, &str)]| {
        let a = s.post("/fix", &encode(form));
        let to = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        s.get(to.expect(&a.body)).body
    };
    for folder in ["", "End "] {
        let page = planned(&[("lib", "1"), ("folder", folder)]);
        assert!(page.contains("Preview for 1 files"), "{folder:?}: {page}");
    }
    assert!(!planned(&[("folder", "")]).contains("Preview for 1 files"));
}

fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let files = walkdir::WalkDir::new(root).into_iter().map(Result::unwrap);
    let files = files.filter(|e| e.file_type().is_file());
    files
        .map(|e| (e.path().to_path_buf(), fs::read(e.path()).unwrap()))
        .collect()
}

#[test]
fn sorting_files() {
    let s = Server::start(150);
    let form = |album: &str, action: &str| {
        encode(&[
            ("album", album),
            (
                "multidisc",
                "<album artist>/<album>/Disc <disc>/<track> - <title>",
            ),
            ("compilation", "Various/<album>/[<disc>-]<track> - <title>"),
            ("single", "<artist>/Singles/<title>"),
            ("percent", "40"),
            ("check", "on"),
            ("folder", ""),
            ("action", action),
        ])
    };
    let album = "Sorted/<album artist>/<album>[ (<year>)]/<track> <title>";
    // presets are only shown, not saved
    let page = s.get("/sort?preset=plex").body;
    assert!(page.contains("Avoure/Aura/203 - Morning Sun.mp3"), "{page}");
    assert!(s.get("/sort").body.contains("Techno/Avoure/Aura (2021)/03"));
    // nothing may be changed yet
    let a = s.post("/sort", &form(album, "preview"));
    assert_eq!(a.status, 400);
    s.allow_changes();
    let a = s.post("/sort", &form("<album>/<track>", "save"));
    assert_eq!(a.status, 400);
    assert!(a.body.contains("needs &lt;title&gt;"), "{}", a.body);
    assert!(a.body.contains("&lt;album&gt;/&lt;track&gt;"));

    assert_eq!(s.post("/sort", &form(album, "save")).status, 303);
    let config = fs::read_to_string(s.dir.path().join("groovelint.toml")).unwrap();
    assert!(
        config.contains("[sort]") && config.contains(album),
        "{config}"
    );
    let wrong = |s: &Server| s.report()["summary"]["by_rule"]["path-wrong"].as_u64();
    assert!(wrong(&s) > Some(5));

    // one album
    let report = s.report();
    let albums = report["albums"].as_array().unwrap();
    let one = albums.iter().find(|a| {
        let rules = a["findings"].as_array().unwrap();
        a["folder"] != "" && rules.iter().any(|f| f["rule"] == "path-wrong")
    });
    let folder = one.unwrap()["folder"].as_str().unwrap().to_owned();
    let page = s.get(&format!(
        "/folder?{}",
        encode(&[("lib", "1"), ("folder", &folder)])
    ));
    assert!(page.body.contains("/sort/album"));
    let a = s.post("/sort/album", &encode(&[("lib", "1"), ("folder", &folder)]));
    assert_eq!(a.status, 303, "{}", a.body);

    // everything, with an exception that has to follow
    let ignore = encode(&[("folder", &folder), ("rule", "cover-missing")]);
    s.post("/ignore", &ignore);
    let before = tree(&s.music());
    let a = s.post("/sort", &form(album, "preview"));
    assert_eq!(a.status, 303, "{}", a.body);
    let run = a.head.lines().find_map(|l| l.strip_prefix("location: "));
    let run = run.unwrap().to_owned();
    let page = s.get(&run).body;
    assert!(page.contains("class=\"overview\"") && page.contains("Leave out"));
    s.post(&run, "action=apply");
    s.wait_until_idle();
    let page = s.get(&run).body;
    assert!(!page.contains("because of a problem"), "{page}");
    let after = tree(&s.music());
    assert_eq!(before.len(), after.len());
    assert!(before.keys().ne(after.keys()));
    let config = fs::read_to_string(s.dir.path().join("groovelint.toml")).unwrap();
    assert!(
        !config.contains(&format!("folder = {folder:?}")),
        "{config}"
    );
    // what is left could not be moved at all, or needs to be looked at
    assert!(wrong(&s).is_none(), "{:?}", s.report()["albums"]);

    s.post(&run, "action=undo");
    s.wait_until_idle();
    assert!(tree(&s.music()) == before);
    let config = fs::read_to_string(s.dir.path().join("groovelint.toml")).unwrap();
    assert!(config.contains(&format!("folder = {folder:?}")), "{config}");
}

#[test]
fn cue_sheets() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music/Rips");
    fs::create_dir_all(&music).unwrap();
    fs::write(music.join("mix.mp3"), SILENCE).unwrap();
    let text = "TITLE \"Best & Co\"\r\nPERFORMER \"Größe\"\r\nFILE \"mix.wav\" WAVE\r\n  TRACK 01 AUDIO\r\n    \
                TITLE \"Eins <1>\"\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    TITLE \"Zwei\"\r\n    \
                INDEX 01 00:00:30\r\n";
    fs::write(music.join("list.cue"), text).unwrap();
    let s = Server::start_in(dir);
    s.allow_changes();
    let folder = encode(&[("lib", "1"), ("folder", "Rips")]);
    let page = s.get(&format!("/folder?{folder}")).body;
    assert!(page.contains("2 tracks in the cue sheet"), "{page}");
    assert!(
        page.contains("Eins &lt;1&gt;") && page.contains("data-from=\"0.4\""),
        "{page}"
    );
    let fix = |rule: &str| {
        let form = encode(&[("lib", "1"), ("folder", "Rips"), ("rule", rule)]);
        let a = s.post("/fix", &form);
        assert_eq!(a.status, 303, "{}", a.body);
        let run = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        let run = run.unwrap().to_owned();
        s.post(&run, "action=apply");
        s.wait_until_idle();
        run
    };
    // both are repaired from what is there
    fix("tag-missing");
    let page = s.get(&format!("/folder?{folder}")).body;
    assert!(
        page.contains("Best &amp; Co") && page.contains("cue-wrong"),
        "{page}"
    );
    let run = fix("cue-wrong");
    let sheet = || fs::read_to_string(s.music().join("Rips/list.cue")).unwrap();
    assert_eq!(sheet(), text.replace("mix.wav", "mix.mp3"));
    s.post("/scan", "");
    s.wait_until_idle();
    assert!(!s
        .get(&format!("/folder?{folder}"))
        .body
        .contains("cue-wrong"));
    let q = encode(&[
        ("kind", "album"),
        ("name", "Best & Co"),
        ("artist", "Größe"),
    ]);
    let page = s.get(&format!("/library/show?{q}")).body;
    assert!(page.contains("Zwei"), "{page}");

    // copies get their sheet, with the new name
    let target = s.music().parent().unwrap().join("stick");
    let form = [
        ("name", "Stick"),
        ("folder", target.to_str().unwrap()),
        ("kind", "all"),
        ("template", "<artist>/<album>"),
    ];
    let a = s.post("/export/copy", &encode(&form));
    assert_eq!(a.status, 400, "{}", a.body);
    let form = [&form[..3], &[("template", "")]].concat();
    assert_eq!(s.post("/export/copy", &encode(&form)).status, 303);
    let go = || {
        assert_eq!(s.post("/export/start", "name=Stick").status, 303);
        let start = std::time::Instant::now();
        while !s.get("/status").body.contains("\"export\":null") {
            assert!(start.elapsed().as_secs() < 20, "{}", s.get("/status").body);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    };
    go();
    let copy = fs::read_to_string(target.join("Rips/mix.cue")).unwrap();
    assert_eq!(copy, text.replace("mix.wav", "mix.mp3"));
    assert!(target.join("Rips/mix.mp3").exists());

    s.post(&run, "action=undo");
    s.wait_until_idle();
    assert_eq!(sheet(), text);
}

#[test]
fn new_files_are_sorted() {
    let s = small_library(&FILES);
    let tags = |all: &[(Field, &str)]| -> Fields {
        let one = all.iter().map(|(f, v)| (*f, vec![(*v).to_owned()]));
        one.collect()
    };
    let add = |path: &str, all: &[(Field, &str)]| {
        let full = s.music().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(&full, SILENCE).unwrap();
        edit::write(&full, 1, &tags(all)).unwrap();
    };
    let settings = |more: &[(&str, &str)]| {
        let form = [
            ("album", "<genre>/<album artist>/<album>/<track> - <title>"),
            (
                "multidisc",
                "<genre>/<album artist>/<album>/<disc>-<track> - <title>",
            ),
            ("compilation", "Various/<album>/<track> - <title>"),
            ("single", "<genre>/<artist> - <title>"),
            ("percent", "50"),
            ("action", "save"),
        ];
        let a = s.post("/sort", &encode(&[&form[..], more].concat()));
        assert_eq!(a.status, 303, "{}", a.body);
    };
    let there = |path: &str| s.music().join(path).exists();
    let wait = |path: &str| {
        let start = std::time::Instant::now();
        while !there(path) {
            assert!(
                start.elapsed().as_secs() < 20,
                "{:?}",
                tree(&s.music()).keys()
            );
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        s.wait_until_idle();
    };
    let full = [
        (Field::Artist, "Neu"),
        (Field::Title, "Fünf"),
        (Field::Genre, "Techno"),
    ];

    // off at first
    s.post("/scan", "");
    add("In/a.mp3", &full);
    s.post("/scan", "");
    s.wait_until_idle();
    settings(&[("new_files", "on")]);
    add(
        "In/b.mp3",
        &[
            (Field::Artist, "Neu"),
            (Field::Title, "Sechs"),
            (Field::Genre, "Techno"),
        ],
    );
    fs::write(s.music().join("In/b.lrc"), "text").unwrap();
    add(
        "In/c.mp3",
        &[(Field::Artist, "Neu"), (Field::Title, "Sieben")],
    );
    s.post("/scan", "");
    wait("Techno/Neu - Sechs.mp3");
    assert!(there("Techno/Neu - Sechs.lrc"));
    // what was there before stays, and so does what has no genre
    assert!(there("In/a.mp3") && there("In/c.mp3") && there("B/vier.mp3"));
    let page = s.get("/sort").body;
    assert!(
        page.contains("1 new files cannot") && page.contains("no genre"),
        "{page}"
    );
    assert!(s.get("/changes").body.contains("Sort new files"));

    // with a genre, it can go
    edit::write(
        &s.music().join("In/c.mp3"),
        1,
        &tags(&[(Field::Genre, "House")]),
    )
    .unwrap();
    s.post("/scan", "");
    wait("House/Neu - Sieben.mp3");
    assert!(!s.get("/sort").body.contains("cannot be sorted yet"));

    // undone, it is not sorted again
    let run = s.get("/changes").body;
    let run = run
        .split("href=\"/changes/")
        .filter(|p| !p.starts_with("since"))
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    s.post(&format!("/changes/{run}"), "action=undo");
    s.wait_until_idle();
    assert!(there("In/c.mp3"));
    s.post("/scan", "");
    s.wait_until_idle();
    std::thread::sleep(std::time::Duration::from_secs(2));
    s.wait_until_idle();
    assert!(there("In/c.mp3"));

    // new tags: first a button, then without asking
    let merge = |from: &str, to: &str| {
        let a = s.post("/genres", &encode(&[("genre", from), ("target", to)]));
        let run = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        let run = run.unwrap_or_else(|| panic!("{}", a.body)).to_owned();
        s.post(&run, "action=apply");
        s.wait_until_idle();
        run
    };
    let run = merge("Techno", "Trance");
    let page = s.get(&run).body;
    assert!(
        page.contains("in another folder with the new tags"),
        "{page}"
    );
    assert!(there("Techno/Neu - Sechs.mp3"));
    let id = run.rsplit('/').next().unwrap();
    let a = s.post("/sort/after", &encode(&[("run", id)]));
    assert_eq!(a.status, 303, "{}", a.body);
    // the same from the file browser, for one chosen file
    let file = "1:Techno/Neu - Sechs.mp3";
    let panel = s.post("/files/show", &encode(&[("file", file)])).body;
    assert!(panel.contains("value=\"sort\""), "{panel}");
    let chosen = |file: &str| {
        let form = encode(&[("file", file), ("action", "sort")]);
        s.request(
            "POST",
            "/files/change",
            "Accept: application/json\r\n",
            &form,
        )
    };
    let a = chosen(file);
    assert!(
        a.status == 200 && a.body.contains("\"applied\":false"),
        "{}",
        a.body
    );
    let run = a.body.split("\"run\":").nth(1).unwrap();
    let run: String = run.chars().take_while(char::is_ascii_digit).collect();
    let page = s.get(&format!("/changes/{run}")).body;
    assert!(
        page.contains("Neu - Sechs.mp3") && page.contains("Trance"),
        "{page}"
    );
    assert!(!page.contains("Fünf"), "only what was chosen: {page}");
    assert!(there("Techno/Neu - Sechs.mp3"), "a preview moves nothing");
    let a = chosen("1:Nobody/knows.mp3");
    assert_eq!(a.status, 400, "{}", a.body);
    settings(&[("after_changes", "on")]);
    merge("Trance", "Goa");
    wait("Goa/Neu - Sechs.mp3");
    assert!(there("Goa/Neu - Fünf.mp3") && there("Goa/Wer - Vier.mp3"));
    // nothing else has moved
    assert!(there("In/c.mp3") && there("A/drei.mp3"));
}

#[test]
fn one_click_fixes() {
    let s = Server::start(400);
    s.allow_changes();
    let music = s.music().canonicalize().unwrap();
    // an album in which much is missing, but its names and the other tracks say it
    let usable = |p: &PathBuf| {
        edit::is_mp3(p)
            && groovelint_core::read_track(&music.join(p)).is_ok_and(|t| t.title.is_some())
    };
    let source = contents(&music).into_keys().find(usable);
    let source = music.join(source.unwrap());
    let folder = music.join("New/Big");
    fs::create_dir_all(&folder).unwrap();
    for (n, artist) in [(1, "Ann"), (2, "Ann"), (3, "Ann feat. Bob"), (4, "Ann")] {
        let path = folder.join(format!("0{n} - Song {n}.mp3"));
        fs::copy(&source, &path).unwrap();
        let one = |v: &str| vec![v.to_owned()];
        let last = n == 4;
        let tags = [
            (Field::Artist, one(artist)),
            (Field::AlbumArtist, vec![]),
            (Field::Title, if last { vec![] } else { one("LOUD SONG") }),
            (Field::Album, one(if n == 2 { "big!" } else { "Big" })),
            (Field::Date, if last { vec![] } else { one("2020") }),
            (Field::Genre, if last { vec![] } else { one("House") }),
            (Field::TrackNumber, if last { vec![] } else { one("1") }),
            (Field::DiscNumber, vec![]),
            (Field::TrackTotal, vec![]),
        ];
        edit::write(&path, 1, &tags.into_iter().collect()).unwrap();
    }
    let other = music.join("New/Other");
    fs::create_dir(&other).unwrap();
    for e in fs::read_dir(&folder).unwrap() {
        let e = e.unwrap();
        fs::copy(e.path(), other.join(e.file_name())).unwrap();
    }
    let config = s.dir.path().join("groovelint.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("check_case = true\n{text}")).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let before = tree(&music);
    let page = format!("/folder?{}", encode(&[("lib", "1"), ("folder", "New/Big")]));
    let fix = |folder: &[(&str, &str)], rule: &str| {
        let form = encode(&[folder, &[("rule", rule)]].concat());
        let a = s.post("/fix", &form);
        assert_eq!(a.status, 303, "{rule}: {}", a.body);
        let to = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        let to = to.unwrap().to_owned();
        s.post(&to, "action=apply");
        s.wait_until_idle();
        assert!(!s.get(&to).body.contains("because of a problem"));
        to
    };
    let here = [("lib", "1"), ("folder", "New/Big")];
    let mut runs = Vec::new();
    let rules = [
        "tag-missing",
        "tag-inconsistent",
        "tag-case",
        "track-duplicate",
    ];
    for rule in rules {
        let button = format!("name=\"rule\" value=\"{rule}\"><button>Fix");
        assert!(s.get(&page).body.contains(&button), "{rule}");
        runs.push(fix(&here, rule));
        assert!(!s.get(&page).body.contains(&button), "{rule}");
    }
    let read = |n: u32| {
        let path = folder.join(format!("0{n} - Song {n}.mp3"));
        let t = groovelint_core::read_track(&path).unwrap();
        let all = [t.title, t.album, t.album_artist, t.track_number, t.date];
        all.map(Option::unwrap_or_default).join("|")
    };
    assert_eq!(read(2), "Loud Song|Big|Ann|2|2020");
    assert_eq!(read(4), "Song 4|Big|Ann|4|2020");
    // everywhere, as far as it is certain
    let count = |rule: &str| {
        let rules = &s.report()["summary"]["by_rule"];
        rules[rule].as_u64().unwrap_or(0)
    };
    let old = count("tag-missing");
    assert!(old > 0);
    runs.push(fix(&[], "tag-missing"));
    assert!(count("tag-missing") < old);
    assert_eq!(s.post("/fix", "rule=cover-missing").status, 400);
    for run in runs.iter().rev() {
        s.post(run, "action=undo");
        s.wait_until_idle();
    }
    assert!(tree(&music) == before);
}

#[test]
fn genre_mapping() {
    let s = Server::start(200);
    s.allow_changes();
    let url = "/genres/mapping";
    let file = s.dir.path().join("groovelint.toml");
    let saved = || {
        let config = groovelint_core::config::Config::load(&file).unwrap();
        let line = |(a, b): (&String, &String)| format!("{a}>{b}");
        config.genre_map.iter().map(line).collect::<Vec<_>>()
    };
    let post = |form: &[(&str, &str)]| s.post(url, &encode(form));
    assert!(s.get("/genres").body.contains(url));
    assert!(s.get(url).body.contains("Edit as text"));

    // empty rows do not matter, chains are followed
    let rows = [
        ("add_old", "Techhouse"),
        ("add_new", " Tech House "),
        ("add_old", ""),
        ("add_new", ""),
        ("add_old", "TH"),
        ("add_new", "Techhouse"),
    ];
    assert_eq!(post(&rows).status, 303);
    assert_eq!(saved(), ["TH>Tech House", "Techhouse>Tech House"]);
    // change one, remove another; what the form does not know stays
    let a = post(&[("old", "TH"), ("new", "Trance")]);
    assert_eq!(a.status, 303);
    assert_eq!(saved(), ["TH>Trance", "Techhouse>Tech House"]);
    let a = post(&[("old", "TH"), ("new", "Trance"), ("remove", "TH")]);
    assert_eq!(a.status, 303);
    assert_eq!(saved(), ["Techhouse>Tech House"]);

    // mistakes change nothing, and what was typed is still there
    let circle = [("add_old", "Tech House"), ("add_new", "Techhouse")];
    for form in [&circle[..], &[("add_old", "Only <old>"), ("add_new", "")]] {
        let a = post(form);
        assert_eq!(a.status, 400);
        assert!(a.body.contains("Not saved."), "{}", a.body);
        let typed = form[0].1.replace('<', "&lt;").replace('>', "&gt;");
        assert!(a.body.contains(&format!("value=\"{typed}\"")), "{}", a.body);
    }
    assert_eq!(post(&[("text", "a → b\nno arrow")]).status, 400);
    assert_eq!(post(&[("text", "a → b\na → c")]).status, 400);
    assert_eq!(saved(), ["Techhouse>Tech House"]);

    // as text, with everything that people paste
    let text = "# mine\r\nA = B\r\n\r\nC\tD\nE=>F\nG → H = I\n";
    assert_eq!(post(&[("text", text)]).status, 303);
    assert_eq!(saved(), ["A>B", "C>D", "E>F", "G>H = I"]);
    let page = s.get(url).body;
    assert!(page.contains("G → H = I\n"), "{page}");

    // a genre from the files, straight to the preview
    let report = s.report();
    let genres = report["genres"].as_object().unwrap();
    let genre = genres.keys().find(|g| !g.is_empty()).unwrap();
    let text = format!("{genre} → Something New");
    let a = post(&[("text", &text), ("action", "preview")]);
    assert_eq!(a.status, 303, "{}", a.body);
    let run = a.head.lines().find_map(|l| l.strip_prefix("location: "));
    assert!(s.get(run.unwrap()).body.contains("Something New"));
    assert!(s.get(url).body.contains("that this mapping replaces: "));
}

#[test]
fn covers_in_the_file_browser() {
    let s = Server::start(200);
    let music = s.music().canonicalize().unwrap();
    let mp3 = contents(&music).into_keys().find(|p| edit::is_mp3(p));
    let source = music.join(mp3.unwrap());
    let folder = music.join("Pic & Co/CD 1");
    fs::create_dir_all(&folder).unwrap();
    fs::copy(&source, folder.join("a.mp3")).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let get = |q: &[(&str, &str)]| s.get(&format!("/thumb?{}", encode(q)));
    let file = [("lib", "1"), ("path", "Pic & Co/CD 1/a.mp3")];
    let track = groovelint_core::read_track(&folder.join("a.mp3")).unwrap();
    let own = track.embedded_pictures > 0;
    // the cover of the album lies above the folder of the disc
    let picture = image::RgbImage::from_pixel(700, 500, image::Rgb([200, 30, 30]));
    picture.save(music.join("Pic & Co/cover.jpg")).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    assert!(get(&file).head.contains("image/jpeg"));
    let of_folder = [("lib", "1"), ("folder", "Pic & Co")];
    assert!(get(&of_folder).head.contains("image/jpeg"));
    // nothing there, unknown or outside: a drawing instead of an error
    for q in [
        &[("lib", "1"), ("path", "../g.db")][..],
        &[("lib", "9"), ("folder", "")],
        &[("album", "Nobody knows this")],
        &[],
    ] {
        let a = get(q);
        assert_eq!(a.status, 200);
        assert!(a.head.contains("image/svg+xml"), "{q:?}");
    }
    let page = s.get("/files?lib=1&folder=Pic+%26+Co").body;
    assert!(
        page.contains("/thumb?lib=1&amp;folder=Pic+%26+Co%2FCD+1"),
        "{page}"
    );
    let page = s
        .get(&format!("/files?file={}", "1:Pic+%26+Co%2FCD+1%2Fa.mp3"))
        .body;
    assert!(page.contains("/thumb?lib=1&amp;path=Pic"), "{page}");
    assert!(page.contains("Change cover"));
    assert_eq!(page.contains("From the folder, not embedded"), !own);
}

/// Plays MusicBrainz, Wikidata and Wikipedia, and writes down what it is asked.
struct Internet {
    address: String,
    asked: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl Internet {
    fn start(answer: impl Fn(&str, &str) -> Option<Vec<u8>> + Send + 'static) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (log, own) = (asked.clone(), address.clone());
        std::thread::spawn(move || {
            for s in listener.incoming() {
                let mut s = s.unwrap();
                let mut head = String::new();
                let mut reader = BufReader::new(s.try_clone().unwrap());
                while reader.read_line(&mut head).unwrap_or(0) > 2 {}
                let Some(path) = head.split(' ').nth(1) else {
                    continue;
                };
                assert!(
                    head.contains("groovelint/") && head.contains("github.com"),
                    "{head}"
                );
                // a packed form; it goes on where the address ends
                let length = head
                    .to_lowercase()
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: ")?.parse::<usize>().ok());
                let mut form = vec![0; length.unwrap_or(0)];
                reader.read_exact(&mut form).unwrap();
                let mut path = path.to_owned();
                if length.is_some() {
                    path.push('?');
                    let mut plain = flate2::read::GzDecoder::new(&form[..]);
                    plain.read_to_string(&mut path).unwrap();
                }
                log.lock().unwrap().push(path.clone());
                let (status, data) = match answer(&path, &own) {
                    Some(d) if d == b"busy" => ("500 Oh", d),
                    Some(d) if d == b"too much" => ("503 Service Unavailable", d),
                    Some(d) if d.starts_with(b"{\"error\"") => ("400 Bad Request", d),
                    Some(d) => ("200 OK", d),
                    None => ("404 Not Found", Vec::new()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = s
                    .write_all(head.as_bytes())
                    .and_then(|()| s.write_all(&data));
            }
        });
        Self { address, asked }
    }

    fn count(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

const ANN: &str = "11111111-1111-1111-1111-111111111111";
const OTHER_ANN: &str = "22222222-2222-2222-2222-222222222222";
const AURA: &str = "33333333-3333-3333-3333-333333333333";
const RELEASE: &str = "44444444-4444-4444-4444-444444444444";

fn internet(path: &str, own: &str) -> Option<Vec<u8>> {
    use serde_json::json;
    let has = |parts: &[&str]| parts.iter().all(|p| path.contains(p));
    let namesakes = json!({"artists": [
        {"id": OTHER_ANN, "name": "Ann", "disambiguation": "a singer <b>"},
        {"id": ANN, "name": "Ann", "disambiguation": "techno", "country": "DE"},
    ]});
    let v = if has(&["/ws/2/artist?", "query="]) {
        match path {
            p if p.contains("Broken") => return Some(b"busy".to_vec()),
            p if p.contains("Ann") => namesakes,
            _ => json!({"artists": []}),
        }
    } else if has(&["/ws/2/release-group?", "query="]) {
        json!({"release-groups": [
            {"id": AURA, "title": "Aura", "primary-type": "Album", "artist-credit": [{"name": "Ann"}]},
            {"id": RELEASE, "title": "Aura", "secondary-types": ["Live"], "artist-credit": [{"name": "Ann"}]},
        ]})
    } else if has(&["/ws/2/release-group?", ANN]) {
        json!({"release-groups": [
            {"id": AURA, "title": "AURA", "primary-type": "Album", "first-release-date": "2021-05-01"},
            {"id": RELEASE, "title": "Not There", "primary-type": "Album", "first-release-date": "2023"},
        ]})
    } else if has(&["/ws/2/release-group?"]) {
        json!({"release-groups": []})
    } else if has(&["/ws/2/release-group/", AURA]) {
        json!({"id": AURA, "title": "Aura", "primary-type": "Album", "first-release-date": "2021-05-01",
            "artist-credit": [{"name": "Ann"}], "releases": [{"id": RELEASE, "status": "Official", "date": "2021"}]})
    } else if has(&["/ws/2/release/", RELEASE]) {
        json!({"id": RELEASE, "country": "DE",
            "label-info": [{"catalog-number": "AUR 1", "label": {"name": "Good Label"}}],
            "media": [{"format": "CD", "tracks": [
                {"number": "1", "title": "Song 1", "length": 61000}, {"number": "2", "title": "Hidden Song"}]}]})
    } else if has(&["/ws/2/artist/", "inc="]) {
        json!({"id": ANN, "name": "Ann", "type": "Person", "area": {"name": "Berlin"}, "country": "DE",
        "life-span": {"begin": "1980"}, "genres": [{"name": "techno", "count": 3}],
        "relations": [
            {"type": "wikidata", "target-type": "url", "url": {"resource": "https://www.wikidata.org/wiki/Q42"}},
            {"type": "bandcamp", "target-type": "url", "url": {"resource": "https://ann.bandcamp.com/"}},
        ]})
    } else if has(&["wbgetentities", "Q42"]) {
        // no article in English
        json!({"entities": {"Q42": {"sitelinks": {"frwiki": {"title": "Ann"}, "dewiki": {"title": "Ann (DJ)"}}}}})
    } else if has(&["/de.wikipedia.org/", "summary/Ann_%28DJ%29"]) {
        json!({"type": "standard", "title": "Ann (DJ)", "extract": "Ann legt auf <script>.",
            "content_urls": {"desktop": {"page": "https://de.wikipedia.org/wiki/Ann_(DJ)"}},
            "thumbnail": {"source": format!("{own}/picture.png")}})
    } else if has(&["/en.wikipedia.org/", "summary/Tech_house_music"]) {
        json!({"type": "standard", "title": "Tech house", "extract": "A kind of music.", "wikibase_item": "Q7"})
    } else if has(&["/picture.png"]) {
        let mut out = std::io::Cursor::new(Vec::new());
        let p = image::RgbImage::from_pixel(700, 900, image::Rgb([9, 90, 200]));
        p.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
        return Some(out.into_inner());
    } else {
        return None;
    };
    Some(v.to_string().into_bytes())
}

#[test]
fn artists_who_are_not_in_the_library() {
    let net = Internet::start(internet);
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    let opts = Options {
        tracks: 60,
        seed: 5,
        defect_percent: 0,
    };
    generate(&music, &opts).unwrap();
    let mp3 = contents(&music).into_keys().find(|p| edit::is_mp3(p));
    let source = music.join(mp3.unwrap());
    let config = dir.path().join("groovelint.toml");
    let s = Server::start_with(dir, &net.address);
    let text = format!("[online]\nmusicbrainz = {:?}\n", net.address);
    fs::write(&config, text).unwrap();

    // off at first; switching it on leads back to the search
    let page = s.get("/library/find?q=Ann").body;
    assert!(page.contains("Switch on") && !page.contains("data-src"));
    assert_eq!(s.get("/library/found?q=Ann").body, "");
    assert_eq!(net.count(), 0, "nothing is asked before it is switched on");
    let a = s.post("/library/online", "action=on&find=Ann");
    assert_eq!(a.status, 303, "{} {}", a.head, a.body);
    assert_eq!(head_of(&a, "location").unwrap(), "/library/find?q=Ann");
    let page = s.get("/library/find?q=Ann").body;
    assert!(page.contains("data-src=\"/library/found?q=Ann\""), "{page}");
    assert_eq!(net.count(), 0, "the page is there before the answer");

    // other websites cannot make groovelint ask
    let away = "Sec-Fetch-Site: cross-site\r\n";
    assert_eq!(s.request("GET", "/library/found?q=Ann", away, "").body, "");
    let new = format!("/library/online?kind=artist&name=Ann&id={ANN}");
    assert_eq!(s.request("GET", &new, away, "").body, "");
    assert_eq!(net.count(), 0);

    let found = s.get("/library/found?q=Ann").body;
    assert!(found.contains(ANN) && found.contains(OTHER_ANN), "{found}");
    assert!(found.contains("a singer &lt;b&gt;") && !found.contains("In your library"));
    assert!(s.get("/library/found?q=Zzz").body.contains("Nothing found"));
    let broken = s.get("/library/found?q=Broken").body;
    assert!(broken.contains("data-again"), "{broken}");
    // both searches of the library lead there
    let page = s.get("/library?view=artist&q=Ann").body;
    assert!(page.contains("/library/find?q=Ann"), "{page}");
    assert!(s.get("/search?q=Ann").body.contains("/library/find?q=Ann"));

    let show = format!("/library/show?kind=artist&name=Ann&id={ANN}");
    let page = s.get(&show);
    assert_eq!(page.status, 200);
    assert!(page.body.contains("You have nothing of this artist yet"));
    let part = s.get(&new).body;
    for text in ["Ann legt auf", "Berlin", "Not There", "0 of 2 in your"] {
        assert!(part.contains(text), "{text}: {part}");
    }
    let picture = s.get(&format!("/library/picture?name=Ann&id={ANN}"));
    assert!(picture.head.contains("image/jpeg"));
    let asked = net.count();
    s.get(&new);
    assert_eq!(net.count(), asked, "the answer is kept");
    let again = format!("kind=artist&name=Ann&id_of={ANN}&action=again");
    let a = s.post("/library/online", &again);
    assert!(head_of(&a, "location").unwrap().ends_with(ANN));
    s.get(&new);
    assert!(net.count() > asked);
    // no ID, no question
    let asked = net.count();
    let bad = s.get("/library/online?kind=artist&name=Ann&id=../x");
    assert_eq!((bad.body.as_str(), net.count()), ("", asked));
    assert_eq!(s.get("/library/show?kind=artist&name=Ann&id=x").status, 404);

    // as soon as there is something, it is an artist like all others
    let path = music.join("ann.mp3");
    fs::copy(&source, &path).unwrap();
    let tags = [(Field::Artist, vec!["Ann".to_owned()])];
    edit::write(&path, 1, &tags.into()).unwrap();
    s.post("/scan", "");
    let start = std::time::Instant::now();
    while s.get(&show).status != 303 {
        assert!(start.elapsed().as_secs() < 20, "the scan takes too long");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(s
        .get("/library/found?q=Ann")
        .body
        .contains("In your library: 1 track"));
}

#[test]
fn library_pages() {
    use serde_json::json;
    let net = Internet::start(internet);
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    let opts = Options {
        tracks: 60,
        seed: 5,
        defect_percent: 0,
    };
    generate(&music, &opts).unwrap();
    let mp3 = contents(&music).into_keys().find(|p| edit::is_mp3(p));
    let source = music.join(mp3.unwrap());
    let add = |file: &str, tags: &[(Field, &str)]| {
        let path = music.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(&source, &path).unwrap();
        let all = tags.iter().map(|(f, v)| (*f, vec![(*v).to_owned()]));
        edit::write(&path, 1, &all.collect()).unwrap();
    };
    for n in ["1", "3"] {
        let title = format!("Song {n}");
        add(
            &format!("Ann/Aura/{n}.mp3"),
            &[
                (Field::Artist, "Ann"),
                (Field::AlbumArtist, "Ann"),
                (Field::Album, "Aura"),
                (Field::Title, &title),
                (Field::TrackNumber, n),
                (Field::Genre, "Tech House"),
            ],
        );
    }
    add(
        "x.mp3",
        &[
            (Field::Artist, "Broken & Co"),
            (Field::Genre, "Nothing Known"),
        ],
    );
    let config = dir.path().join("groovelint.toml");
    let s = Server::start_with(dir, &net.address);

    // what there is, without asking anybody
    for (view, name) in [
        ("artist", "Ann"),
        ("album", "Aura"),
        ("genre", "Tech House"),
    ] {
        let page = s
            .get(&format!(
                "/library?view={view}&q={}",
                name.replace(' ', "+")
            ))
            .body;
        assert!(page.contains(&format!("<strong>{name}</strong>")), "{page}");
        let page = s.get(&format!(
            "/library/show?{}",
            encode(&[("kind", view), ("name", name)])
        ));
        assert_eq!(page.status, 200);
        assert!(
            page.body.contains("In your library: 2 tracks"),
            "{}",
            page.body
        );
        assert!(page.body.contains("Switch on"));
        let part = s.get(&format!(
            "/library/online?{}",
            encode(&[("kind", view), ("name", name)])
        ));
        assert!(part.body.contains("Switch on"));
    }
    assert_eq!(s.get("/library/show?kind=artist&name=Nobody").status, 404);
    assert_eq!(net.count(), 0, "nothing is asked before it is switched on");

    let text = format!("[online]\nmusicbrainz = {:?}\n", net.address);
    fs::write(&config, text).unwrap();
    let ann = [("kind", "artist"), ("name", "Ann")];
    let on = encode(&[&ann[..], &[("action", "on")]].concat());
    let german = "Accept-Language: de-DE,de;q=0.9,en;q=0.8\r\n";
    let a = s.request("POST", "/library/online", german, &on);
    assert_eq!(a.status, 303);
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("language = \"de\""), "{text}");
    let online = |q: &[(&str, &str)]| s.get(&format!("/library/online?{}", encode(q))).body;

    // the namesake is told apart by the album in the library
    let page = online(&ann);
    for part in [
        "Ann legt auf &lt;script&gt;",
        "CC BY-SA",
        "Berlin",
        "1980",
        "ann.bandcamp.com",
        "Not There",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    assert!(
        page.contains("1</span> of 2") || page.contains("1 of 2 in your library"),
        "{page}"
    );
    let picture = s.get("/library/picture?name=Ann");
    assert!(picture.head.contains("image/jpeg"));
    // somebody who prefers English gets the German text rather than none
    let text = fs::read_to_string(&config).unwrap();
    fs::write(
        &config,
        text.replace("language = \"de\"", "language = \"en\""),
    )
    .unwrap();
    let page = online(&ann);
    assert!(page.contains("<p lang=\"de\">Ann legt auf"), "{page}");
    fs::write(&config, text).unwrap();
    let asked = net.count();
    online(&ann);
    assert_eq!(net.count(), asked, "the answer is kept");

    // when it is from, and new information if somebody wants that
    assert!(online(&ann).contains("Information from 20"));
    let again = encode(&ann);
    assert_eq!(s.post("/library/online", &again).status, 303);
    online(&ann);
    assert!(net.count() > asked);
    // the old one is better than none
    let with = fs::read_to_string(&config).unwrap();
    fs::write(&config, with.replace(&net.address, "http://127.0.0.1:9")).unwrap();
    assert_eq!(s.post("/library/online", &again).status, 303);
    let old = online(&ann);
    assert!(
        old.contains("Ann legt auf") && old.contains("could not be renewed"),
        "{old}"
    );
    fs::write(&config, with).unwrap();
    let settings = || s.get("/settings").body;
    assert!(settings().contains("Refresh all now"));
    let asked = net.count();
    assert_eq!(s.post("/library/refresh", "").status, 303);
    let end = Instant::now() + Duration::from_secs(20);
    while settings().contains("id=\"refreshing\"") {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(net.count() > asked);
    assert!(!online(&ann).contains("could not be renewed"));

    // the flag leads to everything from there
    assert!(
        page.contains("/library?view=artist&amp;country=DE"),
        "{page}"
    );
    for (view, name) in [("artist", "Ann"), ("album", "Aura")] {
        let page = s.get(&format!("/library?view={view}&country=DE")).body;
        assert!(page.contains(&format!("<strong>{name}</strong>")), "{page}");
        assert!(page.contains("From <strong>Germany</strong>"));
        let page = s.get(&format!("/library?view={view}&country=FR")).body;
        assert!(page.contains("Nothing found."));
    }
    // all the others in the background, one after the other
    let page = s.get("/library/countries").body;
    assert!(
        page.contains("Look them up") && page.contains("Germany"),
        "{page}"
    );
    assert_eq!(s.post("/library/countries", "action=start").status, 303);
    let end = Instant::now() + Duration::from_secs(20);
    while s.get("/library/countries").body.contains("id=\"lookup\"") {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(50));
    }
    let page = s.get("/library/countries").body;
    assert!(page.contains("without a clear answer"), "{page}");
    assert!(
        page.contains("The names of the other 1 artists"),
        "one server error: {page}"
    );

    // the folder of an album has all the facts, too
    let folder = "lib=1&folder=Ann%2FAura";
    let part = s.get(&format!("/folder/about?{folder}")).body;
    for text in [
        "Good Label",
        "AUR 1",
        "Germany",
        "country=DE",
        "Missing: 1 track",
        "Hidden Song",
        AURA,
        "Search on Discogs",
        "class=\"source\"",
    ] {
        assert!(part.contains(text), "{text}: {part}");
    }
    assert!(!part.contains(">Song 1<"), "{part}");
    // nothing left to ask for
    let page = s.get(&format!("/folder?{folder}")).body;
    assert!(page.contains("Good Label") && !page.contains("/folder/about?"));
    let part = s.get("/folder/about?lib=1&folder=Nowhere");
    assert_eq!((part.status, part.body.as_str()), (200, ""));

    // what is missing can be searched with Prowlarr
    assert!(s
        .get(&format!("/folder?{folder}"))
        .body
        .contains("href=\"/prowlarr\""));
    let wish = [
        ("artist", "Ann"),
        ("title", "Hidden Song"),
        ("album", "Aura"),
    ];
    let get = |w: &[(&str, &str)]| s.post("/prowlarr/get", &encode(w));
    assert_eq!(get(&wish).status, 400, "not set up yet");
    let (at, asked) = programs(|what| {
        let v = match what {
            w if w.starts_with("GET /api/v1/indexer") => {
                json!([{"enable": true}, {"enable": false}])
            }
            w if w.starts_with("GET /api/v1/downloadclient") => json!([
                {"id": 7, "enable": true, "name": "NZB <x>", "fields": [{"name": "category", "value": "groovelint"}]},
            ]),
            w if w.contains("search?query=Ann+Hidden+Song") => json!([
                {"guid": "g1", "indexerId": 1, "indexer": "One", "title": "Someone - Hidden Song", "size": 9_000_000, "protocol": "usenet"},
                {"nonsense": true},
            ]),
            w if w.contains("search?query=Ann+Aura") => json!([
                {"guid": "g2", "indexerId": 3, "indexer": "Three", "title": "Ann-Aura-CD-2021", "size": 90_000_000, "protocol": "usenet"},
            ]),
            w if w.contains("search?query=") => json!([]),
            "POST /api/v1/search" => json!({"guid": "g2"}),
            _ => return ("404 Not Found", String::new()),
        };
        ("200 OK", v.to_string())
    });
    let server = [("action", "server"), ("url", at.as_str())];
    let set = |f: &[(&str, &str)]| s.post("/prowlarr", &encode(f));
    assert_eq!(set(&server).status, 400, "no key");
    assert_eq!(
        set(&[&server[..], &[("key", "PSECRET")]].concat()).status,
        303
    );
    let page = s.get("/prowlarr").body;
    assert!(page.contains("1 indexer, 1 download client"), "{page}");
    assert!(page.contains("NZB &lt;x&gt;") && !page.contains("PSECRET"));
    assert_eq!(
        set(&[("action", "choice"), ("client", "7"), ("max_mb", "500")]).status,
        303
    );
    let page = s.get(&format!("/folder?{folder}")).body;
    assert!(
        page.contains("/prowlarr/get") && page.contains("/search?query=Ann+Hidden+Song"),
        "{page}"
    );
    // the track alone is only there by somebody else, so it takes the album
    let wait = |w: &[(&str, &str)]| {
        let a = s.request(
            "POST",
            "/prowlarr/get",
            "Accept: application/json\r\n",
            &encode(w),
        );
        let id = serde_json::from_str::<serde_json::Value>(&a.body).unwrap()["id"].clone();
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let now = s.get(&format!("/prowlarr/state?id={id}")).body;
            let now: serde_json::Value = serde_json::from_str(&now).unwrap();
            if now["done"] == true {
                return now;
            }
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let now = wait(&wish);
    assert!(
        now["good"] == true && now["text"].as_str().unwrap().contains("Ann-Aura-CD-2021"),
        "{now}"
    );
    {
        let asked = asked.lock().unwrap();
        let (_, head, body) = asked.last().unwrap();
        assert!(head.to_lowercase().contains("x-api-key: psecret"));
        let body: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(
            body,
            json!({"guid": "g2", "indexerId": 3, "downloadClientId": 7})
        );
    }
    assert!(s
        .get(&format!("/folder?{folder}"))
        .body
        .contains("Handed to the download client"));
    let now = wait(&[("artist", "Ann"), ("album", "Not There")]);
    assert!(
        now["good"] == false && now["text"] == "Nothing found",
        "{now}"
    );
    assert_eq!(get(&[("title", "Intro")]).status, 400);
    assert_eq!(s.get("/prowlarr/state?id=99").status, 404);
    assert!(
        online(&ann).contains("/prowlarr/get"),
        "missing albums, too"
    );
    // it survives in the file, and only the owner may read that
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("[prowlarr]") && text.contains("client = 7"));

    // somebody else is meant after all, or nobody
    let choose = |id: &str| {
        let form = [&ann[..], &[("action", "choose"), ("id", id)]].concat();
        s.post("/library/online", &encode(&form)).status
    };
    assert_eq!(choose("nonsense"), 400);
    assert_eq!(
        choose(&format!("https://musicbrainz.org/artist/{OTHER_ANN}")),
        303
    );
    online(&ann);
    let last = |net: &Internet| net.asked.lock().unwrap().join("\n");
    assert!(last(&net).contains(&format!("/ws/2/artist/{OTHER_ANN}")));
    assert!(fs::read_to_string(&config)
        .unwrap()
        .contains(&format!("Ann = \"{OTHER_ANN}\"")));
    assert_eq!(choose(""), 303);
    assert!(online(&ann).contains("Nothing found"));

    let page = online(&[("kind", "album"), ("name", "Aura"), ("artist", "Ann")]);
    for part in [
        "Good Label (AUR 1)",
        "2021-05-01",
        "Hidden Song",
        "1 of 2 in your library",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    let page = online(&[("kind", "genre"), ("name", "Tech House")]);
    assert!(page.contains("A kind of music."), "{page}");
    let page = online(&[("kind", "genre"), ("name", "Nothing Known")]);
    assert!(page.contains("Nothing found"), "{page}");
    // trouble is shown and not remembered
    let broken = [("kind", "artist"), ("name", "Broken & Co")];
    assert!(online(&broken).contains("Try again"));
    let asked = net.count();
    online(&broken);
    assert!(net.count() > asked);
    // nobody can ask for what is not in the library
    let asked = net.count();
    online(&[("kind", "artist"), ("name", "Somebody Else")]);
    assert_eq!(net.count(), asked);

    // MusicBrainz declines a lot: what it has already said is not asked again
    let refused = std::sync::atomic::AtomicUsize::new(0);
    let busy = Internet::start(move |path, own| {
        let details = path.contains(&format!("/ws/2/artist/{ANN}"));
        if details && refused.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 9 {
            return Some(b"too much".to_vec());
        }
        internet(path, own)
    });
    let before = fs::read_to_string(&config).unwrap();
    // in another language, nothing is known yet
    let text = format!(
        "[online]\nenabled = true\nlanguage = \"fr\"\nmusicbrainz = {:?}\n",
        busy.address
    );
    fs::write(&config, text).unwrap();
    let page = online(&ann);
    assert!(
        page.contains("declines questions") && page.contains("data-again"),
        "{page}"
    );
    let searches = || {
        let asked = busy.asked.lock().unwrap();
        asked.iter().filter(|p| p.contains("/ws/2/artist?")).count()
    };
    assert_eq!(searches(), 1);
    assert!(online(&ann).contains("Not There"), "patience helps");
    assert_eq!(searches(), 1, "only what was missing");
    fs::write(&config, before).unwrap();

    // the settings
    let form = [
        ("min_album_percent", "50"),
        ("min_cover_pixels", "300"),
        ("online_language", "fr"),
        ("online_server", &net.address),
    ];
    assert_eq!(s.post("/settings", &encode(&form)).status, 303);
    let text = fs::read_to_string(&config).unwrap();
    assert!(
        text.contains("language = \"fr\"") && text.contains("enabled = false"),
        "{text}"
    );
}

/// Deezer knows Ann, Apple only something else, and the archive nothing.
fn cover_shops(path: &str, own: &str) -> Option<Vec<u8>> {
    use serde_json::json;
    let has = |parts: &[&str]| parts.iter().all(|p| path.contains(p));
    let v = if has(&["/api.deezer.com/search/album", "Aura"]) {
        let album = |title: &str, artist: &str, tracks: u32, picture: &str| {
            json!({"title": title, "artist": {"name": artist}, "nb_tracks": tracks,
                "link": "https://www.deezer.com/album/1", "cover_medium": format!("{own}/{picture}"),
                "cover_xl": format!("{own}/{picture}?xl")})
        };
        json!({"data": [
            album("Aura <b>", "Somebody", 2, "red.jpg"),
            album("Aura", "Ann", 2, "blue.jpg"),
            {"title": "Aura", "artist": {"name": "Ann"}, "nb_tracks": 2,
                "cover_medium": "http://169.254.169.254/x", "cover_xl": "http://169.254.169.254/x"},
        ]})
    } else if has(&["/api.deezer.com/search/track", "Loose"]) {
        json!({"data": [{"title": "Loose Song", "artist": {"name": "Bob"}, "link": "https://www.deezer.com/track/1",
            "album": {"cover_medium": format!("{own}/red.jpg"), "cover_xl": format!("{own}/red.jpg?xl")}}]})
    } else if has(&["/api.deezer.com/"]) {
        json!({"data": []})
    } else if has(&["/itunes.apple.com/", "Broken"]) {
        return Some(b"busy".to_vec());
    } else if has(&["/itunes.apple.com/"]) {
        json!({"results": [{"collectionName": "Else", "artistName": "Ann", "trackCount": 9,
            "artworkUrl100": format!("{own}/red.jpg/100x100bb.jpg")}]})
    } else if has(&["/ws/2/"]) {
        json!({"release-groups": [], "recordings": []})
    } else if has(&["/red.jpg"]) {
        return Some(jpeg(700, 250));
    } else if has(&["/blue.jpg"]) {
        return Some(jpeg(1100, 3));
    } else {
        return None;
    };
    Some(v.to_string().into_bytes())
}

#[test]
fn covers_from_the_internet() {
    let net = Internet::start(cover_shops);
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    let add = |file: &str, artist: &str, album: &str, title: &str| {
        let path = music.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, SILENCE).unwrap();
        let mut tags = vec![(Field::Artist, artist), (Field::Title, title)];
        if !album.is_empty() {
            tags.push((Field::Album, album));
        }
        let tags = tags.iter().map(|(f, v)| (*f, vec![(*v).to_owned()]));
        edit::write(&path, 1, &tags.collect()).unwrap();
    };
    for n in ["1", "2"] {
        add(&format!("Ann/Aura/{n}.mp3"), "Ann", "Aura", n);
        add(&format!("Ann/Unknown/{n}.mp3"), "Ann", "Nobody Knows", n);
        add(&format!("Ann/Broken/{n}.mp3"), "Ann", "Broken", n);
    }
    add("Mix/a.mp3", "Bob", "", "Loose Song");
    add("Mix/b.mp3", "Cat", "", "Other Song");
    let alone = music.join("Alone/Bob \u{ff5c} Loose Song (2024).mp3");
    fs::create_dir_all(alone.parent().unwrap()).unwrap();
    fs::write(&alone, SILENCE).unwrap();
    let config = dir.path().join("groovelint.toml");
    let s = Server::start_with(dir, &net.address);
    s.allow_changes();
    // nothing in a test may ask the real servers
    let text = fs::read_to_string(&config).unwrap();
    let test = format!("{text}\n[online]\nmusicbrainz = {:?}\n", net.address);
    fs::write(&config, test).unwrap();

    let page = |q: &[(&str, &str)]| {
        let all = [&[("lib", "1")], q].concat();
        s.get(&format!("/cover/edit?{}", encode(&all)))
    };
    let aura = [("folder", "Ann/Aura"), ("online", "1")];
    assert!(page(&aura).body.contains("Switch on"));
    assert!(s.get("/covers").body.contains("Switch on"));
    assert_eq!(s.post("/covers/online", "action=start").status, 303);
    assert_eq!(net.count(), 0, "nobody is asked before that");
    let on = "action=on&covers=deezer&covers=itunes&covers=musicbrainz&back=https://evil.example/";
    let a = s.post("/covers/online", on);
    assert!(a.head.contains("location: /covers\r\n"), "{}", a.head);
    let text = fs::read_to_string(&config).unwrap();
    assert!(
        text.contains("\"deezer\"") && text.contains(&net.address),
        "{text}"
    );

    // the right one is already chosen
    let found = page(&aura).body;
    assert!(found.contains("Aura &lt;b&gt;"), "{found}");
    assert!(!found.contains("169.254"), "only known servers");
    let ids = |page: &str| -> Vec<String> {
        let all = page.split("value=\"online:").skip(1);
        all.map(|p| p.split('"').next().unwrap().to_owned())
            .collect()
    };
    let all = ids(&found);
    assert_eq!(all.len(), 3, "{found}");
    assert!(found.contains(&format!("value=\"online:{}\" checked", all[0])));
    let asked = net.count();
    page(&aura);
    assert_eq!(net.count(), asked, "the answer is kept");
    let small = found.split("src=\"/cover/online?").nth(1).unwrap();
    let small = small.split('"').next().unwrap().replace("&amp;", "&");
    let small = s.get(&format!("/cover/online?{small}"));
    assert!(small.head.contains("image/jpeg"), "{}", small.head);

    let source = format!("online:{}", all[0]);
    let form = [
        ("lib", "1"),
        ("folder", "Ann/Aura"),
        ("artist", "Ann"),
        ("title", "Aura"),
        ("source", &source),
        ("file", "1"),
        ("size", "600"),
        ("track", "Ann/Aura/1.mp3"),
    ];
    let (status, url, body) = upload(&s, &form, b"");
    assert_eq!(status, 303, "{body}");
    assert!(s.get(&url).body.contains("Preview for 2 files"));
    assert_eq!(s.post(&url, "action=discard").status, 303);
    let mut wrong = form;
    wrong[4].1 = "online:http://127.0.0.1/";
    assert_eq!(upload(&s, &wrong, b"").0, 400);

    // one track among others
    let loose = [("folder", "Mix"), ("track", "Mix/a.mp3"), ("online", "1")];
    let found = page(&loose).body;
    assert!(
        found.contains("value=\"Loose Song\"") && found.contains("fits"),
        "{found}"
    );
    assert!(found.contains("value=\"Mix/a.mp3\" checked"), "{found}");
    assert!(!found.contains("value=\"Mix/b.mp3\" checked"));
    // one that is alone needs no choice, and its name has to do; the page itself does not wait
    let asked = net.count();
    let alone = page(&[("folder", "Alone")]).body;
    assert!(alone.contains("value=\"Bob\""), "{alone}");
    assert!(alone.contains("value=\"Loose Song (2024)\""), "{alone}");
    assert_eq!(net.count(), asked);
    let later = alone.split("id=\"found\" data-src=\"").nth(1).unwrap();
    let later = later.split('"').next().unwrap().replace("&amp;", "&");
    let found = s.get(&later).body;
    assert!(
        found.contains("fits") && found.contains("data-online"),
        "{found}"
    );
    assert!(!found.contains("data-src"), "only once: {found}");
    // nobody knows which one is meant
    let mix = page(&[("folder", "Mix")]).body;
    assert!(!mix.contains("data-src"), "{mix}");
    // somebody does not answer: the others count, and it is said
    let broken = page(&[("folder", "Ann/Broken"), ("online", "1")]).body;
    assert!(
        broken.contains("itunes.apple.com") || broken.contains("127.0.0.1"),
        "{broken}"
    );

    // all at once, but only what is beyond doubt
    let before = contents(&s.music());
    assert_eq!(
        s.post("/covers/online", "action=start&embed=1&size=600")
            .status,
        303
    );
    let end = Instant::now() + Duration::from_secs(60);
    while s.get("/covers").body.contains("id=\"lookup\"") {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(50));
    }
    let page = s.get("/covers").body;
    assert!(
        page.contains("Albums looked up: 3. Covers found: 1."),
        "{page}"
    );
    assert_eq!(contents(&s.music()), before, "a preview changes nothing");
    let run = page.split("href=\"/changes/").nth(1).unwrap();
    let run = format!("/changes/{}", run.split('"').next().unwrap());
    assert!(s.get(&run).body.contains("Preview for 3 files"));
    s.post(&run, "action=apply");
    s.wait_until_idle();
    let cover = fs::read(s.music().join("Ann/Aura/cover.jpg")).unwrap();
    assert_eq!(imagesize(&cover), 1100);
    let track = groovelint_core::embedded_cover(&s.music().join("Ann/Aura/2.mp3")).unwrap();
    assert_eq!(imagesize(&track), 600);
    s.post(&run, "action=undo");
    s.wait_until_idle();
    assert_eq!(contents(&s.music()), before);
}

fn imagesize(data: &[u8]) -> u32 {
    image::load_from_memory(data).unwrap().width()
}

/// A website can point its own name to this server (DNS rebinding).
#[test]
fn unknown_names_need_a_password() {
    let s = Server::start(30);
    let ask = |method: &str, host: &str, more: &str| {
        let mut c = TcpStream::connect(&s.address).unwrap();
        let body = "back=/";
        write!(c, "{method} / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{more}Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut raw = Vec::new();
        c.read_to_end(&mut raw).unwrap();
        String::from_utf8_lossy(&raw).into_owned()
    };
    for host in [
        "192.168.1.5:3230",
        "[fe80::1]:3230",
        "localhost:3230",
        "nas",
        "nas.local",
        "NAS.fritz.box:80",
    ] {
        assert!(!ask("GET", host, "").starts_with("HTTP/1.1 403"), "{host}");
    }
    for host in [
        "evil.example.com",
        "evil.example.com:3230",
        "192.168.1.5.nip.io",
        "local",
        "x.lan.example.com",
    ] {
        let refused = ask("GET", host, "").starts_with("HTTP/1.1 403");
        assert_eq!(refused, host.contains('.'), "{host}");
    }
    let page = ask("GET", "evil.example.com", "");
    assert!(
        page.contains("GROOVELINT_HOSTS: evil.example.com"),
        "{page}"
    );
    let origin = "Origin: http://evil.example.com\r\n";
    assert!(ask("POST", "evil.example.com", origin).starts_with("HTTP/1.1 403"));
    // with a password, the cookie belongs to the right name only
    assert_eq!(
        s.post("/access", "new=correct+horse&again=correct+horse")
            .status,
        303
    );
    assert!(ask("GET", "music.example.com", "").starts_with("HTTP/1.1 303"));
}

#[test]
fn pages_are_packed() {
    let s = Server::start(60);
    let plain = s.get("/files?sub=1");
    assert!(
        !plain.head.contains("content-encoding") && plain.head.contains("vary: accept-encoding")
    );
    let mut c = TcpStream::connect(&s.address).unwrap();
    write!(c, "GET /files?sub=1 HTTP/1.1\r\nHost: {}\r\nAccept-Encoding: gzip, br\r\nConnection: close\r\n\r\n", s.address).unwrap();
    let mut raw = Vec::new();
    c.read_to_end(&mut raw).unwrap();
    let at = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let head = String::from_utf8_lossy(&raw[..at]).to_lowercase();
    assert!(
        head.contains("content-encoding: gzip") && head.contains("content-security-policy"),
        "{head}"
    );
    assert!(
        head.contains(&format!("content-length: {}", raw.len() - at)),
        "{head}"
    );
    let mut text = String::new();
    flate2::read::GzDecoder::new(&raw[at..])
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text.len(), plain.body.len());
    assert!(raw.len() * 4 < text.len());
}

/// A Russian album: with Latin names if somebody wants them.
#[test]
fn names_in_my_script() {
    use serde_json::json;
    const SONGS: [(&str, &str); 3] = [
        ("Группа крови", "Gruppa krovi"),
        ("Закрой", "Zakroy"),
        ("Война", "Voyna"),
    ];
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("music/Kino/Gruppa");
    fs::create_dir_all(&folder).unwrap();
    for (i, (_, title)) in SONGS.iter().enumerate() {
        let path = folder.join(format!("{}.mp3", i + 1));
        fs::write(&path, SILENCE).unwrap();
        let tags = [
            (Field::Artist, "KINO".to_owned()),
            (Field::Album, "Gruppa krovi".to_owned()),
            (Field::Title, title.to_lowercase()),
            (Field::TrackNumber, (i + 1).to_string()),
        ];
        let tags = tags.into_iter().map(|(f, v)| (f, vec![v]));
        edit::write(&path, 1, &tags.collect()).unwrap();
    }
    let length = groovelint_core::read_track(&folder.join("1.mp3"))
        .unwrap()
        .duration_ms;
    let net = Internet::start(move |path, _| {
        let artist = json!([{"name": "Кино", "artist": {"id": ANN, "name": "Кино", "sort-name": "Kino", "type": "Group",
            "aliases": [{"name": "Kino", "locale": "en", "primary": true, "type": "Artist name"},
                {"name": "Kinno", "locale": null, "primary": null, "type": "Search hint"}]}}]);
        let release = |id: usize, latin: bool| {
            let title = |i: usize| if latin { SONGS[i].1 } else { SONGS[i].0 };
            let track = |i| {
                json!({"id": uuid(3, i), "title": title(i), "length": length,
                "recording": {"id": uuid(4, i)}, "artist-credit": artist})
            };
            json!({"id": uuid(1, id), "title": title(0), "status": if latin { "Pseudo-Release" } else { "Official" },
                "date": "1988", "artist-credit": artist, "release-group": {"id": uuid(2, 1)},
                "relations": [{"type": "transl-tracklisting", "release": {"id": uuid(1, 3 - id)}}],
                "media": [{"format": "Vinyl", "track-count": 3, "tracks": (0..3).map(track).collect::<Vec<_>>()}]})
        };
        let v = match path {
            p if p.contains(&uuid(1, 1)) => release(1, false),
            p if p.contains(&uuid(1, 2)) => release(2, true),
            p if p.contains("/ws/2/release?") => json!({"releases": [release(1, false)]}),
            _ => return None,
        };
        Some(v.to_string().into_bytes())
    });
    let config = dir.path().join("groovelint.toml");
    let s = Server::start_with(dir, &net.address);
    s.allow_changes();
    let text = fs::read_to_string(&config).unwrap();
    let test = format!(
        "{text}\n[online]\nenabled = true\nmusicbrainz = {:?}\n",
        net.address
    );
    fs::write(&config, test).unwrap();
    let here = encode(&[
        ("lib", "1"),
        ("folder", "Kino/Gruppa"),
        ("album", "Gruppa krovi"),
    ]);
    let part = || s.get(&format!("/match/part?{here}")).body;
    let found = part();
    assert!(
        found.contains("Hardly any doubt") && found.contains("Закрой"),
        "{found}"
    );
    let id = uuid(1, 1);
    let plan = |names: &str| {
        let all = "title=replace&artist=replace&album=replace&album_artist=replace&remember=1";
        let form = format!("{here}&action=plan&release={id}&{all}&names={names}");
        let a = s.post("/match/album", &form);
        let run = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        run.unwrap_or_else(|| panic!("{}", a.body)).to_owned()
    };
    let run = plan("as_released");
    assert!(s.get(&run).body.contains("Закрой"));
    s.post(&run, "action=discard");
    let run = plan("my_script");
    s.post(&run, "action=apply");
    s.wait_until_idle();
    let t = groovelint_core::read_track(&s.music().join("Kino/Gruppa/2.mp3")).unwrap();
    assert_eq!(
        (t.title.as_deref(), t.artist.as_deref()),
        (Some("Zakroy"), Some("Kino"))
    );
    // it is remembered, and the page shows what would be written
    assert!(fs::read_to_string(&config)
        .unwrap()
        .contains("names = \"my_script\""));
    assert!(!part().contains("Закрой"));
}

/// Seconds of a tone, 8 kHz.
fn tone(path: &Path, seconds: u32) {
    let samples = seconds * 8000;
    let mut w = b"RIFF".to_vec();
    w.extend((36 + samples * 2).to_le_bytes());
    w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    w.extend(8000u32.to_le_bytes());
    w.extend(16000u32.to_le_bytes());
    w.extend(b"\x02\0\x10\0data");
    w.extend((samples * 2).to_le_bytes());
    for i in 0..samples {
        let pitch = f64::from(200 + 40 * (i / 4000 % 7));
        let v = (f64::from(i) * pitch / 8000.0 * std::f64::consts::TAU).sin();
        w.extend(((v * 9000.0) as i16).to_le_bytes());
    }
    fs::write(path, w).unwrap();
}

/// Three files without tags, known only by their sound.
#[test]
fn recognized_by_sound() {
    use serde_json::json;
    const SONGS: [(&str, u32); 3] = [("Sun <b>", 14), ("Moon", 12), ("Stars", 13)];
    let dir = tempfile::tempdir().unwrap();
    let rip = dir.path().join("music/Rip");
    fs::create_dir_all(&rip).unwrap();
    for (name, seconds) in [
        ("x1.wav", 12),
        ("x2.wav", 13),
        ("x3.wav", 14),
        ("short.wav", 3),
    ] {
        tone(&rip.join(name), seconds);
    }
    let net = Internet::start(|path, _| {
        let group = json!([{"id": uuid(2, 1), "title": "Aura", "type": "Album", "artists": [{"id": ANN, "name": "Ann"}]}]);
        let v = if path.contains("/api.acoustid.org/v2/lookup") {
            if !path.contains("client=program") || !path.contains("user=mine") {
                let e =
                    json!({"error": {"code": 4, "message": "invalid API key"}, "status": "error"});
                return Some(e.to_string().into_bytes());
            }
            assert!(
                path.contains("fingerprint=AQ") && !path.contains("x1"),
                "{path}"
            );
            let song = SONGS
                .iter()
                .position(|(_, s)| path.contains(&format!("duration={s}&")))
                .unwrap();
            json!({"status": "ok", "results": [{"id": "x", "score": 0.97, "recordings": [
                {"id": uuid(4, 9), "title": "Something Else", "sources": 1},
                {"id": uuid(4, song), "title": SONGS[song].0, "sources": 30, "releasegroups": group,
                    "artists": [{"id": ANN, "name": "Ann"}]}]}]})
        } else if path.contains("/ws/2/release") {
            let track = |(i, (t, s)): (usize, &(&str, u32))| {
                json!({"id": uuid(3, i), "title": t, "length": s * 1000, "recording": {"id": uuid(4, i)},
                    "artist-credit": [{"name": "Ann", "artist": {"id": ANN}}]})
            };
            let tracks: Vec<_> = SONGS.iter().enumerate().map(track).collect();
            let one = json!({"id": uuid(1, 1), "title": "Aura", "status": "Official", "date": "2003",
                "artist-credit": [{"name": "Ann", "artist": {"id": ANN}}],
                "release-group": {"id": uuid(2, 1), "first-release-date": "2003"},
                "media": [{"format": "CD", "track-count": 3, "tracks": tracks}]});
            match path {
                p if p.contains(&format!("/release/{}", uuid(1, 1))) => one,
                p if p.contains(&format!("release-group={}", uuid(2, 1))) => {
                    json!({"releases": [one]})
                }
                p if p.contains("/release/") => return None,
                _ => json!({"releases": []}),
            }
        } else {
            return None;
        };
        Some(v.to_string().into_bytes())
    });
    let config = dir.path().join("groovelint.toml");
    let s = Server::start_with(dir, &net.address);
    s.allow_changes();
    let set = |key: &str| {
        let text = fs::read_to_string(&config).unwrap();
        let text = text.split("\n[online]").next().unwrap().to_owned();
        let online = format!(
            "\n[online]\nenabled = true\nmusicbrainz = {:?}\nacoustid_key = \"program\"\nacoustid_user = {key:?}\n",
            net.address
        );
        fs::write(&config, text + &online).unwrap();
    };
    let here = encode(&[("lib", "1"), ("folder", "Rip")]);
    let page = || s.get(&format!("/sound?{here}")).body;
    let wait = || {
        let end = Instant::now() + Duration::from_secs(30);
        while page().contains("id=\"lookup\"") {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    // nothing happens without keys
    assert!(page().contains("two free keys"));
    s.post("/sound", &format!("{here}&action=listen"));
    assert_eq!(net.count(), 0);
    // a wrong key: said once, not tried for every file, and never shown
    set("wrong-key");
    s.post("/sound", &format!("{here}&action=listen"));
    wait();
    assert!(page().contains("invalid API key"), "{}", page());
    // saving the settings keeps the keys, and hides them from others
    s.post("/ignore", "folder=nothing");
    let mode =
        std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&config).unwrap().permissions());
    assert_eq!(mode & 0o077, 0, "{mode:o}");
    let settings = s.get("/settings").body;
    assert!(settings.contains("acoustid_user") && !settings.contains("wrong-key"));
    set("mine");
    s.post("/sound", &format!("{here}&action=listen"));
    wait();
    let found = page();
    assert!(
        found.contains("Ann – Sun &lt;b&gt; (97 %, 30 people)"),
        "{found}"
    );
    assert!(found.contains("too short, or a kind of file"), "{found}");
    assert!(found.contains("3 of 4 files are on"), "{found}");
    let asked = net.count();
    page();
    assert_eq!(net.count(), asked, "the answers are kept");

    // title and artist of single tracks
    let before = tags(&s.music());
    let mut form = format!("{here}&action=plan&mode=fill");
    for part in found.split("<select name=\"r").skip(1) {
        let name = format!("r{}", part.split('"').next().unwrap());
        let chosen = part.split("</select>").next().unwrap();
        let chosen = chosen
            .split("<option")
            .find(|o| o.contains("selected") && !o.contains("value=\"\""));
        let id = chosen
            .unwrap()
            .split("value=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        form += &format!("&{name}={id}");
    }
    let a = s.post("/sound", &form);
    let run = a
        .head
        .lines()
        .find_map(|l| l.strip_prefix("location: "))
        .unwrap_or_else(|| panic!("{}", a.body));
    s.post(run, "action=apply");
    s.wait_until_idle();
    let t = groovelint_core::read_track(&s.music().join("Rip/x3.wav")).unwrap();
    assert_eq!(
        (t.title.as_deref(), t.artist.as_deref()),
        (Some("Sun <b>"), Some("Ann"))
    );
    assert!(page().contains("Your tags fit"));
    s.post(run, "action=undo");
    s.wait_until_idle();
    assert!(tags(&s.music()) == before);

    // the whole album: only the sound says which one it is, and which file is which track
    fs::remove_file(s.music().join("Rip/short.wav")).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let part = s.get(&format!("/match/part?{here}&album=")).body;
    assert!(
        part.contains("3 of 3 files recognized by their sound"),
        "{part}"
    );
    assert!(part.contains("Hardly any doubt"), "{part}");
    let first = part.find("x3.wav").unwrap();
    assert!(first < part.find("x1.wav").unwrap(), "{part}");
}

/// Three of eight tracks, and a single of the same name that the search names first.
#[test]
fn matching_an_incomplete_album() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("music/Ann/Aura");
    fs::create_dir_all(&folder).unwrap();
    for n in [2, 5, 7] {
        let path = folder.join(format!("{n}.mp3"));
        fs::write(&path, SILENCE).unwrap();
        let tags = [
            (Field::Artist, "Ann".to_owned()),
            (Field::Album, "Aura".to_owned()),
            (Field::Title, format!("Song number {n}")),
            (Field::TrackNumber, n.to_string()),
        ];
        let tags = tags.into_iter().map(|(f, v)| (f, vec![v]));
        edit::write(&path, 1, &tags.collect()).unwrap();
    }
    let length = groovelint_core::read_track(&folder.join("2.mp3"))
        .unwrap()
        .duration_ms;
    let release = |id: usize, group: usize, title: &str, numbers: Vec<usize>| {
        let track = |n: &usize| {
            json!({"id": uuid(3, *n), "title": format!("Song number {n}"), "length": length,
                "recording": {"id": uuid(4, *n)}})
        };
        let mut v = json!({"id": uuid(1, id), "title": title, "status": "Official", "date": "2003",
            "artist-credit": [{"name": "Ann", "artist": {"id": ANN}}],
            "release-group": {"id": uuid(2, group), "first-release-date": "2001"},
            "media": [{"format": "CD", "track-count": numbers.len(),
                "tracks": numbers.iter().map(track).collect::<Vec<_>>()}]});
        for t in v["media"][0]["tracks"].as_array_mut().unwrap() {
            t["artist-credit"] = json!([{"name": "Ann", "artist": {"id": ANN}}]);
        }
        v
    };
    let known = [
        release(1, 1, "Aura", vec![2, 5, 7]),
        release(2, 1, "Aura", vec![2, 5, 1]),
        release(3, 1, "Aura", vec![2, 7, 5]),
        release(4, 2, "Aura", (1..=8).collect()),
        release(5, 2, "Aura (Deluxe Edition)", (1..=10).collect()),
    ];
    let net = Internet::start(move |path, _| {
        let id = |r: &&serde_json::Value| path.contains(r["id"].as_str().unwrap());
        let v = match known.iter().find(id) {
            Some(r) => r.clone(),
            None if path.contains("/ws/2/release?") => json!({"releases": known}),
            None => return None,
        };
        Some(v.to_string().into_bytes())
    });
    let config = dir.path().join("groovelint.toml");
    let s = Server::start_with(dir, &net.address);
    s.allow_changes();
    let text = fs::read_to_string(&config).unwrap();
    let test = format!(
        "{text}\n[online]\nenabled = true\nmusicbrainz = {:?}\n",
        net.address
    );
    fs::write(&config, test).unwrap();
    assert_eq!(s.post("/match", "action=start").status, 303);
    let end = Instant::now() + Duration::from_secs(20);
    while s.get("/match").body.contains("id=\"lookup\"") {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(50));
    }
    let page = s.get("/match").body;
    assert!(
        page.contains("Hardly any doubt: 1") && page.contains("3 of 8 tracks"),
        "{page}"
    );
    // only whole albums: nothing to do
    let a = s.post("/match", "action=plan");
    assert!(!a.head.contains("location: /changes/"), "{}", a.head);
    let a = s.post("/match", "action=plan&incomplete=1");
    let run = a
        .head
        .lines()
        .find_map(|l| l.strip_prefix("location: "))
        .unwrap();
    s.post(run, "action=apply");
    s.wait_until_idle();
    let t = groovelint_core::read_track(&s.music().join("Ann/Aura/5.mp3")).unwrap();
    assert_eq!(t.album.as_deref(), Some("Aura"));
    assert_eq!(t.track_number.as_deref(), Some("5"));
    assert_eq!(t.date.as_deref(), Some("2001"));
    // 8 or 10 tracks: that is open
    assert_eq!((t.track_total, t.mb_release_id), (None, None));
    assert!(s.get("/match").body.contains("Already matched: 1"));
}

/// An ID with this number.
fn uuid(kind: u32, n: usize) -> String {
    format!("{kind:08x}-0000-0000-0000-{n:012x}")
}

#[test]
fn matching_with_musicbrainz() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    let opts = Options {
        tracks: 4000,
        seed: 1,
        defect_percent: 0,
    };
    generate(&music, &opts).unwrap();
    // one album of each format; nothing else
    let mut formats: BTreeMap<String, PathBuf> = BTreeMap::new();
    for f in contents(&music).into_keys() {
        let format = f
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let folder = f.parent().unwrap().to_path_buf();
        if edit::supported(&f) && groovelint_core::read_track(&music.join(&f)).is_ok() {
            formats.entry(format).or_insert(folder);
        }
    }
    let small = tempfile::tempdir().unwrap();
    let mut releases: Vec<serde_json::Value> = Vec::new();
    for (n, (format, folder)) in formats.iter().enumerate() {
        let to = small.path().join("music").join(format);
        fs::create_dir_all(&to).unwrap();
        let mut tracks = Vec::new();
        let files = contents(&music.join(folder));
        for (i, file) in files.keys().filter(|f| edit::supported(f)).enumerate() {
            let target = to.join(format!("{:02}.{format}", i + 1));
            fs::copy(music.join(folder).join(file), &target).unwrap();
            let tags = [
                (Field::Artist, "Ann".to_owned()),
                (Field::AlbumArtist, "Ann".to_owned()),
                (Field::Album, format!("Album {format}")),
                (Field::Title, format!("song {i}")),
                (Field::TrackNumber, format!("{:02}", i + 1)),
            ];
            let tags = tags.into_iter().map(|(f, v)| (f, vec![v]));
            edit::write(&target, 1, &tags.collect()).unwrap_or_else(|e| panic!("{file:?}: {e}"));
            let t = groovelint_core::read_track(&target).unwrap();
            tracks.push(json!({"id": uuid(3, i), "title": format!("Song {i} <b>"), "length": t.duration_ms + 900,
                "recording": {"id": uuid(4, i), "title": "x"},
                "artist-credit": [{"name": "Ann", "joinphrase": " & ", "artist": {"id": ANN}},
                    {"name": "Bob", "artist": {"id": OTHER_ANN}}]}));
        }
        releases.push(
            json!({"id": uuid(1, n), "title": format!("Album {format}"), "status": "Official",
            "date": "2003-04-05", "country": "DE", "barcode": "123",
            "artist-credit": [{"name": "Ann", "artist": {"id": ANN}}],
            "release-group": {"id": uuid(2, n), "first-release-date": "2001"},
            "label-info": [{"catalog-number": "G 1", "label": {"name": "Good"}}],
            "media": [{"format": "CD", "track-count": tracks.len(), "tracks": tracks}]}),
        );
    }
    assert!(releases.len() >= 4);
    let known = releases.clone();
    let net = Internet::start(move |path, _| {
        if !path.contains("/ws/2/release") {
            return None;
        }
        let one = known
            .iter()
            .find(|r| path.contains(&format!("/release/{}", r["id"].as_str().unwrap())));
        let v = match one {
            Some(r) => r.clone(),
            None if path.contains("/release/") => return None,
            None => {
                let found = |r: &&serde_json::Value| {
                    path.contains(&r["title"].as_str().unwrap().replace(' ', "+"))
                };
                let all: Vec<_> = known.iter().filter(found).collect();
                json!({"releases": all})
            }
        };
        Some(v.to_string().into_bytes())
    });
    let config = small.path().join("groovelint.toml");
    let s = Server::start_with(small, &net.address);
    s.allow_changes();
    let text = fs::read_to_string(&config).unwrap();
    let test = format!("{text}\n[online]\nmusicbrainz = {:?}\n", net.address);
    fs::write(&config, test).unwrap();
    let before = contents(&s.music());
    let others = || -> Vec<_> {
        let files = before.keys().map(|f| s.music().join(f));
        files.map(|f| edit::others(&f).unwrap()).collect()
    };
    let (old_tags, old_more) = (tags(&s.music()), others());

    let subject = |format: &str| {
        vec![
            ("lib", "1".to_owned()),
            ("folder", format.to_owned()),
            ("album", format!("Album {format}")),
        ]
    };
    let form = |format: &str, more: &[(&str, &str)]| {
        let own = subject(format);
        let own: Vec<(&str, &str)> = own.iter().map(|(n, v)| (*n, v.as_str())).collect();
        encode(&[&own[..], more].concat())
    };
    let part = |format: &str| s.get(&format!("/match/part?{}", form(format, &[]))).body;
    // nobody is asked before that
    assert!(part("mp3").contains("Switch on") && s.get("/match").body.contains("Switch on"));
    s.post("/match", "action=start");
    assert_eq!(net.count(), 0);
    assert_eq!(s.post("/match", "action=on").status, 303);
    let folder = s.get(&format!(
        "/folder?{}",
        encode(&[("lib", "1"), ("folder", "mp3")])
    ));
    assert!(folder.body.contains("Compare with MusicBrainz"));
    let page = s.get(&format!("/match/album?{}", form("mp3", &[])));
    assert_eq!(page.status, 200);

    let found = part("mp3");
    assert!(found.contains("Hardly any doubt"), "{found}");
    assert!(
        found.contains("Song 0 &lt;b&gt;") && !found.contains("<b>"),
        "{found}"
    );
    // the wrong one does not come back
    let group = uuid(2, formats.keys().position(|f| f == "mp3").unwrap());
    let reject = |action| {
        s.post(
            "/match/album",
            &form("mp3", &[("action", action), ("wrong", &group)]),
        )
    };
    assert_eq!(reject("reject").status, 303);
    let gone = part("mp3");
    assert!(
        gone.contains("Nothing found") && gone.contains("Allow again"),
        "{gone}"
    );
    assert_eq!(reject("allow").status, 303);
    assert!(part("mp3").contains("Hardly any doubt"));

    let latest = std::cell::RefCell::new(before.clone());
    // one album by hand, in each format, and every byte back
    for (n, format) in formats.keys().enumerate() {
        let id = uuid(1, n);
        let more = [
            ("action", "plan"),
            ("release", &*id),
            ("title", "replace"),
            ("artist", "replace"),
            ("numbers", "replace"),
            ("date", "replace"),
            ("label", "fill"),
            ("ids", "replace"),
        ];
        let a = s.post("/match/album", &form(format, &more));
        assert_eq!(a.status, 303, "{format}: {}", a.body);
        let run = a
            .head
            .lines()
            .find_map(|l| l.strip_prefix("location: "))
            .unwrap();
        assert!(
            contents(&s.music()) == *latest.borrow(),
            "a preview changes nothing"
        );
        s.post(run, "action=apply");
        s.wait_until_idle();
        let file = s.music().join(format).join(format!("01.{format}"));
        let t = groovelint_core::read_track(&file).unwrap();
        assert_eq!(t.mb_release_id.as_deref(), Some(&*id), "{format}");
        assert_eq!(t.title.as_deref(), Some("Song 0 <b>"));
        assert_eq!(t.artist.as_deref(), Some("Ann & Bob"));
        assert_eq!(t.date.as_deref(), Some("2003-04-05"));
        // the same number stays as it was written
        assert_eq!(
            t.track_number.as_deref().map(|n| n.parse::<u32>().unwrap()),
            Some(1)
        );
        let more = [Field::Label, Field::typed("BARCODE").unwrap()];
        let more = edit::read(&file, more.into_iter()).unwrap();
        assert!(
            more.values().any(|v| v == &["Good"]) && more.values().any(|v| v == &["123"]),
            "{format} {more:?}"
        );
        s.post(run, "action=undo");
        s.wait_until_idle();
        let bytes = |all: BTreeMap<PathBuf, Vec<u8>>| -> Vec<_> {
            let mp3 = all.into_iter().filter(|(p, _)| edit::is_mp3(p));
            mp3.collect()
        };
        assert!(
            bytes(contents(&s.music())) == bytes(before.clone()),
            "every byte is back"
        );
        latest.replace(contents(&s.music()));
        assert!(
            tags(&s.music()) == old_tags && others() == old_more,
            "{format}"
        );
    }
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("\"album\","), "not asked to remember: {text}");

    // all of them at once
    assert_eq!(s.post("/match", "action=start&again=1").status, 303);
    let end = Instant::now() + Duration::from_secs(60);
    while s.get("/match").body.contains("id=\"lookup\"") {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(50));
    }
    let page = s.get("/match").body;
    assert!(
        page.contains(&format!("Hardly any doubt: {}", formats.len())),
        "{page}"
    );
    let a = s.post("/match", "action=plan");
    assert_eq!(a.status, 303, "{}", a.body);
    let run = a
        .head
        .lines()
        .find_map(|l| l.strip_prefix("location: "))
        .unwrap();
    assert!(s.get("/match").body.contains("preview"));
    // thrown away: they are open again
    s.post(run, "action=discard");
    assert!(s
        .get("/match")
        .body
        .contains(&format!("Hardly any doubt: {}", formats.len())));
    let a = s.post("/match", "action=plan");
    let run = a
        .head
        .lines()
        .find_map(|l| l.strip_prefix("location: "))
        .unwrap();
    s.post(run, "action=apply");
    s.wait_until_idle();
    assert!(s
        .get("/match")
        .body
        .contains(&format!("Already matched: {}", formats.len())));
}

const SILENCE: &[u8] = include_bytes!("../../testlib/fixtures/silence.mp3");

/// A few files with these paths, artists, titles and genres.
fn small_library(files: &[(&str, &str, &str, &str)]) -> Server {
    let dir = tempfile::tempdir().unwrap();
    for (path, artist, title, genre) in files {
        let full = dir.path().join("music").join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(&full, SILENCE).unwrap();
        let one = |v: &str| vec![v.to_owned()];
        let mut tags: Fields = [
            (Field::Artist, one(artist)),
            (Field::Title, one(title)),
            (Field::Genre, one(genre)),
        ]
        .into();
        tags.retain(|_, v| !v[0].is_empty());
        edit::write(&full, 1, &tags).unwrap();
    }
    fs::create_dir_all(dir.path().join("music")).unwrap();
    let s = Server::start_in(dir);
    s.allow_changes();
    s
}

const FILES: [(&str, &str, &str, &str); 3] = [
    ("A/eins & zwei.mp3", "Größe", "Eins", "Techno"),
    ("A/drei.mp3", "Wer", "Drei", "House"),
    ("B/vier.mp3", "Wer", "Vier", "Techno"),
];

#[test]
fn listening() {
    let s = small_library(&FILES);
    let url = |path: &str| format!("/listen?{}", encode(&[("lib", "1"), ("path", path)]));
    let file = url("A/eins & zwei.mp3");
    let size = fs::metadata(s.music().join("A/eins & zwei.mp3"))
        .unwrap()
        .len();
    let all = s.get(&file);
    assert_eq!(all.status, 200);
    assert!(
        all.head.contains(&format!("content-length: {size}")),
        "{}",
        all.head
    );
    assert!(all.head.contains("content-type: audio/mpeg") && all.head.contains("accept-ranges"));

    let part = s.request("GET", &file, "Range: bytes=0-2\r\n", "");
    assert_eq!((part.status, part.body.as_str()), (206, "ID3"));
    assert!(part
        .head
        .contains(&format!("content-range: bytes 0-2/{size}")));
    let behind = format!("Range: bytes={size}-\r\n");
    assert_eq!(s.request("GET", &file, &behind, "").status, 416);
    // the file is another one by now
    let old = "Range: bytes=0-2\r\nIf-Range: \"old\"\r\n";
    assert_eq!(s.request("GET", &file, old, "").status, 200);
    let tag = all
        .head
        .lines()
        .find_map(|l| l.strip_prefix("etag: "))
        .unwrap();
    let same = format!("Range: bytes=0-2\r\nIf-Range: {tag}\r\n");
    assert_eq!(s.request("GET", &file, &same, "").status, 206);

    for bad in [
        "../g.db",
        "/etc/passwd",
        "A",
        "nothing.mp3",
        "A/../A/drei.mp3",
    ] {
        assert_eq!(s.get(&url(bad)).status, 404, "{bad}");
    }
    let page = s.get("/files?lib=1&folder=A").body;
    assert!(page.contains("data-play=\"1:A/eins &amp; zwei.mp3\"") && page.contains("player.js"));
    s.append_config("features_off = [\"listen\"]\n");
    assert_eq!(s.get(&file).status, 404);
    assert!(!s.get("/files?lib=1&folder=A").body.contains("data-play"));
}

impl Server {
    fn config(&self) -> String {
        fs::read_to_string(self.dir.path().join("groovelint.toml")).unwrap()
    }

    fn append_config(&self, text: &str) {
        let all = self.config() + text;
        fs::write(self.dir.path().join("groovelint.toml"), all).unwrap();
    }

    fn location(&self, a: &Answer) -> String {
        assert_eq!(a.status, 303, "{}", a.body);
        let raw = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        raw.unwrap().to_owned()
    }
}

fn hidden(page: &str, name: &str) -> String {
    let start = format!("name=\"{name}\" value=\"");
    let at = page
        .find(&start)
        .unwrap_or_else(|| panic!("{name}: {page}"))
        + start.len();
    page[at..].split('"').next().unwrap().to_owned()
}

#[test]
fn playlists() {
    let s = small_library(&FILES);
    let read = |p: &str| fs::read_to_string(s.music().join(p)).ok();
    let add = |files: &[&str], more: &[(&str, &str)]| {
        let ids: Vec<String> = files.iter().map(|f| format!("1:{f}")).collect();
        let mut form: Vec<(&str, &str)> = ids.iter().map(|f| ("file", f.as_str())).collect();
        form.push(("action", "playlist"));
        form.extend(more);
        let a = s.request(
            "POST",
            "/files/change",
            "Accept: application/json\r\n",
            &encode(&form),
        );
        s.wait_until_idle();
        serde_json::from_str::<serde_json::Value>(&a.body).unwrap()
    };
    let name = "Playlists/Meine Nacht.m3u8";
    let made = add(&["A/eins & zwei.mp3"], &[("pl.name", "Meine: Nacht")]);
    assert_eq!(made["applied"], true, "{made}");
    let name = match read(name) {
        Some(_) => name,
        None => "Playlists/Meine - Nacht.m3u8",
    };
    let text = read(name).unwrap();
    assert!(
        text.ends_with(",Größe - Eins\n../A/eins & zwei.mp3\n"),
        "{text}"
    );
    assert!(add(&["B/vier.mp3"], &[("pl.name", "Meine: Nacht")])["error"].is_string());
    let id = format!("1:{name}");
    // what is in it already is not added again
    add(&["A/eins & zwei.mp3", "B/vier.mp3"], &[("pl.list", &id)]);
    let two = read(name).unwrap();
    assert_eq!(two.matches(".mp3").count(), 2, "{two}");
    assert!(add(&["B/vier.mp3"], &[("pl.list", &id)])["error"].is_string());
    for bad in ["1:../x.m3u8", "1:A/drei.mp3", "9:x.m3u8", ""] {
        assert!(add(&["B/vier.mp3"], &[("pl.list", bad)])["error"].is_string());
    }

    // order, removing, and undoing it
    let url = format!(
        "/playlists/show?{}",
        encode(&[("lib", "1"), ("path", name)])
    );
    let change = |more: &[(&str, &str)]| {
        let page = s.get(&url).body;
        let hash = hidden(&page, "hash");
        let mut form = vec![("lib", "1"), ("path", name), ("hash", hash.as_str())];
        form.extend(more);
        let a = s.post("/playlists/change", &encode(&form));
        s.wait_until_idle();
        a
    };
    let to = s.location(&change(&[("action", "save"), ("at.0", "2"), ("at.1", "1")]));
    let now = read(name).unwrap();
    assert!(now.find("vier") < now.find("eins"), "{now}");
    let run = to.split("run=").nth(1).unwrap();
    s.post(&format!("/changes/{run}"), "action=undo");
    s.wait_until_idle();
    assert_eq!(read(name).unwrap(), two);
    s.location(&change(&[("action", "save"), ("x.0", "1")]));
    assert!(!read(name).unwrap().contains("eins"));
    let stale = [
        ("lib", "1"),
        ("path", name),
        ("hash", "0"),
        ("action", "delete"),
    ];
    assert_eq!(s.post("/playlists/change", &encode(&stale)).status, 400);

    // files that are somewhere else by now
    let lost = "#EXTM3U\n/Volumes/Mac/EINS & zwei.mp3\n#EXTINF:3,Wer - Drei\nweg.mp3\nnie.mp3\nhttp://radio/x\n";
    fs::write(s.music().join("lost.m3u"), lost).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let page = s.get("/playlists").body;
    assert!(page.contains("3 entries lead nowhere"), "{page}");
    let run = s.location(&s.post("/playlists/repair", ""));
    assert_eq!(read("lost.m3u").unwrap(), lost, "only a preview");
    s.post(&run, "action=apply");
    s.wait_until_idle();
    let fixed = lost
        .replace("/Volumes/Mac/EINS", "A/eins")
        .replace("weg.mp3", "A/drei.mp3");
    assert_eq!(read("lost.m3u").unwrap(), fixed);

    let q = encode(&[("lib", "1"), ("path", "lost.m3u"), ("format", "xspf")]);
    let xspf = s.get(&format!("/playlists/download?{q}"));
    assert!(xspf.head.contains("attachment"));
    assert!(
        xspf.body
            .contains("<location>A/eins%20%26%20zwei.mp3</location>"),
        "{}",
        xspf.body
    );

    s.location(&change(&[("action", "delete")]));
    assert_eq!(read(name), None);
    assert!(!s.get("/playlists").body.contains("Meine"));
}

#[test]
fn automatic_playlists() {
    let s = small_library(&FILES);
    let form = |name: &str, old: &str, action: &str| {
        let form = [
            ("name", name),
            ("old", old),
            ("action", action),
            ("any", "all"),
            ("sort", "title"),
            ("field", "genre"),
            ("is", "equal"),
            ("value", "techno"),
            ("field", "genre"),
            ("is", "equal"),
            ("value", ""),
        ];
        let a = s.post("/playlists/automatic", &encode(&form));
        s.wait_until_idle();
        a
    };
    let read = |p: &str| fs::read_to_string(s.music().join("Playlists").join(p)).ok();
    s.location(&form("Techno", "", "save"));
    let text = read("Techno.m3u8").unwrap();
    assert!(
        text.find("eins") < text.find("vier") && !text.contains("drei"),
        "{text}"
    );
    assert!(s.get("/playlists").body.contains("smart"));
    // follows every change
    let edit = [
        ("file", "1:A/drei.mp3"),
        ("action", "save"),
        ("o.genre", "House"),
        ("f.genre", "Techno"),
    ];
    change(&s, &edit);
    s.wait_until_idle();
    assert!(read("Techno.m3u8").unwrap().contains("drei"));
    // no other list is ever replaced
    fs::write(s.music().join("Playlists/Mine.m3u8"), "mine.mp3\n").unwrap();
    s.location(&form("Mine", "", "save"));
    assert_eq!(read("Mine.m3u8").unwrap(), "mine.mp3\n");
    assert!(s
        .get("/playlists")
        .body
        .contains("another playlist with this name"));
    assert_eq!(form("", "", "save").status, 400);
    // and what is no longer automatic stays as it is
    s.location(&form("Techno", "Techno", "remove"));
    let text = read("Techno.m3u8").unwrap();
    assert!(
        text.contains("drei") && !text.contains("GROOVELINT"),
        "{text}"
    );
    assert!(!s.config().contains("\"Techno\""));
}

#[test]
fn smart_playlists() {
    let s = small_library(&FILES);
    let techno = [
        ("field", "genre"),
        ("is", "equal"),
        ("value", "techno; nix"),
    ];
    let page = |more: &[(&str, &str)]| {
        let q = [&techno[..], more].concat();
        s.get(&format!("/playlists/smart?{}", encode(&q))).body
    };
    // before it is saved, nothing is written
    let part = page(&[("part", "1")]);
    assert!(
        part.contains("<strong>2 tracks") && part.contains("vier.mp3") && !part.contains("<html"),
        "{part}"
    );
    assert!(page(&[("part", "1"), ("limit", "1")]).contains("<strong>1 track<"));
    assert!(page(&[]).contains("New smart playlist"));
    let bad = [("field", "year"), ("is", "at_least"), ("value", "x")];
    let bad = [&bad[..], &[("part", "1")]].concat();
    let bad = s.get(&format!("/playlists/smart?{}", encode(&bad)));
    assert!(bad.body.contains("is no number"), "{}", bad.body);
    assert_eq!(s.get("/playlists/smart?edit=none").status, 404);
    assert!(!s.music().join("Playlists").exists());

    let save = |more: &[(&str, &str)]| {
        let form = [&techno[..], &[("form", "1"), ("sort", "title")], more].concat();
        let a = s.post("/playlists/automatic", &encode(&form));
        s.wait_until_idle();
        s.location(&a)
    };
    // only as rules, without a file
    let to = save(&[("name", "Rave; one")]);
    assert_eq!(to, "/playlists/smart?edit=rave%3b+one");
    let shown = s.get("/playlists/smart?edit=Rave%3B+one").body;
    assert!(
        shown.contains("vier.mp3") && shown.contains("format=xspf"),
        "{shown}"
    );
    assert!(!s.music().join("Playlists").exists());
    assert!(s.get("/playlists").body.contains("Genre is techno; nix"));

    // and exported nevertheless, in its order
    let list = |format: &str| {
        let q = [
            ("kind", "smart"),
            ("values", "Rave; one"),
            ("format", format),
            ("prefix", "/M"),
        ];
        s.get(&format!("/export/list?{}", encode(&q)))
    };
    for format in ["m3u8", "m3u", "pls", "xspf", "csv", "json", "html"] {
        let a = list(format);
        assert_eq!(a.status, 200, "{format}");
        assert!(a.head.contains(&format!(".{format}")), "{}", a.head);
        assert!(a.body.find("eins") < a.body.find("vier"), "{}", a.body);
        assert!(!a.body.contains("drei"));
    }
    assert!(list("m3u8").body.contains("\n/M/B/vier.mp3\n"));

    // a new name also counts for exports
    let target = s.music().parent().unwrap().join("stick");
    let form = [
        ("name", "Stick"),
        ("folder", target.to_str().unwrap()),
        ("kind", "smart"),
        ("values", "Rave; one"),
        ("playlists", "m3u8"),
    ];
    s.location(&s.post("/export/copy", &encode(&form)));
    save(&[("old", "Rave; one"), ("name", "Neu"), ("file", "1")]);
    let preview = s.get("/export/preview?name=Stick").body;
    assert!(
        preview.contains("2 files to copy") && preview.contains("1 playlists"),
        "{preview}"
    );

    // the file goes with it, and can come back
    let file = s.music().join("Playlists/Neu.m3u8");
    assert!(file.exists());
    let form = [("old", "Neu"), ("name", "Neu"), ("action", "delete")];
    s.location(&s.post("/playlists/automatic", &encode(&form)));
    s.wait_until_idle();
    assert!(!file.exists());
    assert!(s.get("/changes").body.contains("Delete playlist Neu"));
}

#[test]
fn exports() {
    let s = small_library(&FILES);
    let list = |form: &[(&str, &str)]| s.get(&format!("/export/list?{}", encode(form)));
    let csv = list(&[("kind", "genre"), ("values", "Techno"), ("format", "csv")]);
    assert_eq!(csv.status, 200);
    assert!(
        csv.head.contains("filename*=utf-8''music%20-%20techno.csv"),
        "{}",
        csv.head
    );
    assert_eq!(csv.body.lines().count(), 3, "{}", csv.body);
    assert!(csv.body.contains("Größe,Eins,"));
    let html = list(&[("kind", "all"), ("format", "html")]).body;
    assert!(html.contains("A/eins &amp; zwei.mp3") && !html.contains("<script"));
    let json = list(&[("kind", "search"), ("values", "drei"), ("format", "json")]).body;
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json[0]["file"], "A/drei.mp3");
    let m3u = [
        ("kind", "folder"),
        ("values", "B"),
        ("format", "m3u8"),
        ("prefix", "D:\\Musik\\"),
    ];
    assert!(list(&m3u).body.contains("D:\\Musik\\B\\vier.mp3"));
    assert_eq!(
        list(&[("kind", "genre"), ("values", "x"), ("format", "csv")]).status,
        400
    );

    let target = s.dir.path().join("stick");
    let copy = |folder: &str| {
        let form = [
            ("name", "auto"),
            ("folder", folder),
            ("kind", "all"),
            ("template", "<genre>/<artist> - <title>"),
            ("ascii", "on"),
        ];
        s.post("/export/copy", &encode(&form))
    };
    // a drive that is not there must not become a folder of the server
    let nowhere = s.dir.path().join("not/mounted");
    s.location(&copy(nowhere.to_str().unwrap()));
    assert!(s
        .get("/export/preview?name=auto")
        .body
        .contains("is not there"));
    let remove = encode(&[("old", "auto"), ("action", "remove")]);
    s.location(&s.post("/export/copy", &remove));
    fs::create_dir(&target).unwrap();
    assert_eq!(copy("relative").status, 400);
    let preview = s.location(&copy(target.to_str().unwrap()));
    let page = s.get(&preview).body;
    assert!(
        page.contains("3 files to copy") && page.contains("Techno/Groesse - Eins.mp3"),
        "{page}"
    );
    s.location(&s.post("/export/start", "name=auto"));
    let start = Instant::now();
    while !s.get("/status").body.contains("\"export\":null") {
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(50));
    }
    let page = s.get("/export").body;
    assert!(page.contains("3 copied"), "{page}");
    assert_eq!(
        fs::read(target.join("Techno/Groesse - Eins.mp3")).unwrap(),
        fs::read(s.music().join("A/eins & zwei.mp3")).unwrap()
    );
    assert!(s.get(&preview).body.contains("0 files to copy"));
    // nothing for work is left behind
    let left = fs::read_dir(s.dir.path()).unwrap().flatten();
    let left = left.filter(|e| e.file_name().to_string_lossy().starts_with("export-"));
    assert_eq!(left.count(), 0);
}

#[test]
fn languages_and_colours() {
    let dir = tempfile::tempdir().unwrap();
    generate(
        &dir.path().join("music"),
        &Options {
            tracks: 200,
            seed: 5,
            defect_percent: 60,
        },
    )
    .unwrap();
    // own files: another word, another language, and a broken one
    let own = dir.path().join("locales");
    fs::create_dir(&own).unwrap();
    fs::write(
        own.join("de.toml"),
        "language = \"Deutsch\"\n[texts]\n\"Covers\" = \"Plattenhüllen\"\n",
    )
    .unwrap();
    fs::write(
        own.join("fr.toml"),
        "language = \"Français\"\n[texts]\n\"Settings\" = \"Réglages <b>\"\n",
    )
    .unwrap();
    fs::write(own.join("xx.toml"), "language = 5").unwrap();
    let s = Server::start_in(dir);
    assert!(s.log.contains("language file"), "{}", s.log);

    let get = |url: &str, headers: &str| s.request("GET", url, headers, "").body;
    let english = get("/?q=", "");
    assert!(english.contains("<html lang=\"en\">"), "{english}");
    assert!(english.contains("albums need attention"));
    let german = get("/?q=", "Accept-Language: de-AT,de;q=0.9,en;q=0.5\r\n");
    assert!(german.contains("<html lang=\"de\">"));
    assert!(german.contains("Alben brauchen Aufmerksamkeit"));
    assert!(german.contains("fehlt bei") || german.contains("kein Cover"));
    assert!(german.contains("Plattenhüllen") && german.contains("Einstellungen"));
    let french = get("/?q=", "Accept-Language: fr\r\n");
    assert!(french.contains("Réglages &lt;b&gt;") && french.contains("Problems"));
    // pages that could not be made, too
    let gone = get("/folder?lib=9&folder=x", "Accept-Language: de\r\n");
    assert!(gone.contains("Dieser Musikordner ist unbekannt."), "{gone}");
    // what programs read is the same for everybody
    let of = |headers| get("/api/report", headers);
    assert_eq!(of(""), of("Accept-Language: de\r\n"));
    let script = get("/static/texts.js", "Accept-Language: de\r\n");
    assert!(script.contains("\"Undo\":\"Rückgängig\""), "{script}");

    // chosen by hand
    let a = s.post("/look", "theme=dark&language=en&back=%2Fsettings");
    assert_eq!(a.status, 303);
    assert!(a.head.contains("location: /settings"), "{}", a.head);
    assert!(a.head.contains("groovelint_theme=dark; path=/"));
    assert!(a.head.contains("groovelint_language=en; path=/"));
    let page = get(
        "/?q=",
        "Accept-Language: de\r\nCookie: groovelint_theme=dark; groovelint_language=en\r\n",
    );
    assert!(page.contains("<html lang=\"en\" data-theme=\"dark\">"));
    let page = get(
        "/?q=",
        "Cookie: groovelint_theme=\"><x; groovelint_language=zz\r\n",
    );
    assert!(page.contains("<html lang=\"en\">"));
    let a = s.post(
        "/look",
        "theme=x&language=%0D%0Ay&back=https%3A%2F%2Fexample.org",
    );
    assert!(!a.head.contains("example.org"), "{}", a.head);

    // a change keeps the language of the one who made it
    s.allow_changes();
    let german = "Accept-Language: de\r\n";
    let a = s.request("POST", "/fix", german, "rule=whitespace");
    assert_eq!(a.status, 303, "{}", a.body);
    assert!(s
        .get("/changes")
        .body
        .contains("Leerzeichen und HTML-Codes"));
}

#[test]
fn activity() {
    let s = Server::start(300);
    let page = s.get("/activity").body;
    assert!(page.contains("Nothing is running."), "{page}");
    assert!(page.contains("Finished since the start") && page.contains("Scan"));
    let part = s.get("/activity?part=1").body;
    assert!(!part.contains("<html") && part.contains("Nothing is running."));

    s.allow_changes();
    let a = s.post("/fix", "rule=whitespace");
    let run = a.head.lines().find_map(|l| l.strip_prefix("location: "));
    let run = run.unwrap().to_owned();
    // something in front, so that the change has to wait for a moment
    for _ in 0..3 {
        s.post("/scan", "");
    }
    assert_eq!(s.post(&run, "action=apply").status, 303);
    s.wait_until_idle();
    let page = s.get("/activity").body;
    assert!(page.contains(&format!("href=\"{run}\"")), "{page}");
    assert!(page.contains("Clean up spaces and HTML codes"));
    // taking out what is not there does no harm
    for what in ["scan", "1", "99", "x", ""] {
        let a = s.post("/activity", &encode(&[("action", what)]));
        assert_eq!(a.status, 303);
    }
    assert!(s.get("/status").body.contains("\"jobs\":0"));
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(40), "{what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn inbox() {
    let mp3 = include_bytes!("../../testlib/fixtures/silence.mp3");
    let s = Server::start(200);
    s.allow_changes();
    let music = s.music();
    let new = music.join("New");
    fs::create_dir_all(new.join("Set")).unwrap();
    fs::write(new.join("Set/Avoure - Aura.mp3"), mp3).unwrap();
    fs::write(new.join("Set/cover.jpg"), "x").unwrap();
    fs::write(new.join("noise.mp3"), mp3).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();

    let rules = |more: &[(&str, &str)]| {
        let mut all = vec![
            ("folder", "New"),
            ("quiet", "0"),
            ("names", "on"),
            ("genre", "Techhouse"),
            ("map", "Techhouse → Tech House"),
            ("sort", "genre"),
            ("unclear", "Unclear"),
        ];
        all.retain(|(n, _)| !more.iter().any(|(m, _)| m == n));
        all.extend(more);
        encode(&all)
    };
    // nothing happens before the rules are saved
    let a = s.post("/inbox/edit", &rules(&[("action", "preview")]));
    assert_eq!(a.status, 200, "{}", a.body);
    assert!(a.body.contains("Tech House/Avoure"), "{}", a.body);
    assert!(a.body.contains("unclear: ") && a.body.contains("noise.mp3"));
    assert!(new.join("Set/Avoure - Aura.mp3").exists());
    assert!(!s.get("/inbox").body.contains("Techhouse"));
    for (name, bad) in [
        ("folder", ""),
        ("folder", "../x"),
        ("unclear", "New"),
        ("map", "no arrow"),
        ("pattern", "nothing"),
        ("map", "a → b\nb → a"),
    ] {
        let a = s.post("/inbox/edit", &rules(&[("action", "save"), (name, bad)]));
        assert_eq!(a.status, 400, "{name} {bad}");
        assert!(a.body.contains("Not saved."));
    }

    let a = s.post("/inbox/edit", &rules(&[("action", "save")]));
    assert_eq!(a.status, 303, "{}", a.body);
    let find = |name: &str| -> Option<PathBuf> {
        let all = walkdir::WalkDir::new(&music).into_iter().flatten();
        let mut all = all.filter(|e| e.file_name().to_string_lossy().contains(name));
        all.next()
            .map(|e| e.path().strip_prefix(&music).unwrap().to_owned())
    };
    let sorted = |name: &str| find(name).is_some_and(|p| p.starts_with("Tech House"));
    wait_for("sorted", || sorted("Aura"));
    let unclear = music.join("Unclear/noise.mp3");
    wait_for("set aside", || unclear.exists());
    s.wait_until_idle();
    assert!(!new.join("Set/cover.jpg").exists(), "the cover comes along");
    let track = groovelint_core::read_track(&music.join(find("Aura").unwrap())).unwrap();
    assert_eq!(track.genre.as_deref(), Some("Tech House"));
    let page = s.get("/inbox").body;
    assert!(
        page.contains("Unclear: 1") && page.contains("no "),
        "{page}"
    );

    // what comes later is noticed without a scan by hand, but not while it is copied
    fs::create_dir_all(new.join("Later")).unwrap();
    fs::write(new.join("Later/x.part"), "").unwrap();
    fs::write(new.join("Later/Goom Gum - Friend.mp3"), mp3).unwrap();
    wait_for("noticed", || {
        s.get("/inbox").body.contains("1 file waits until")
    });
    std::thread::sleep(Duration::from_secs(3));
    assert!(new.join("Later/Goom Gum - Friend.mp3").exists());
    fs::remove_file(new.join("Later/x.part")).unwrap();
    wait_for("sorted later", || sorted("Friend"));
    s.wait_until_idle();

    // unclear ones follow as soon as their tags allow it
    let form = encode(&[
        ("file", "1:Unclear/noise.mp3"),
        ("action", "save"),
        ("o.artist", ""),
        ("f.artist", "Noise"),
        ("o.title", ""),
        ("f.title", "Loud"),
    ]);
    let a = s.request(
        "POST",
        "/files/change",
        "Accept: application/json\r\n",
        &form,
    );
    assert_eq!(a.status, 200, "{}", a.body);
    wait_for("clear now", || sorted("Loud"));
    s.wait_until_idle();
    assert!(s.get("/inbox").body.contains("Empty."));

    // an undo is not undone again
    let changes = s.get("/changes").body;
    let run = changes
        .split("href=\"/changes/")
        .skip(1)
        .map(|r| (r.split('"').next().unwrap(), r))
        .filter(|(_, r)| r.split("</a>").next().unwrap().contains("Inbox New: sort"))
        .map(|(id, _)| id.to_owned())
        .last()
        .unwrap();
    s.post(&format!("/changes/{run}"), "action=undo");
    wait_for("back", || new.join("Set/Avoure - Aura.mp3").exists());
    s.wait_until_idle();
    std::thread::sleep(Duration::from_secs(4));
    s.wait_until_idle();
    assert!(new.join("Set/Avoure - Aura.mp3").exists());
    let page = s.get("/inbox").body;
    assert!(page.contains("Put back: "), "{page}");
    let act = |what: &str| s.post("/inbox", &encode(&[("folder", "New"), ("action", what)]));
    assert_eq!(act("pause").status, 303);
    assert_eq!(act("again").status, 303);
    std::thread::sleep(Duration::from_secs(2));
    assert!(new.join("Set/Avoure - Aura.mp3").exists());
    assert!(s.get("/inbox").body.contains("(paused)"));
    assert_eq!(act("resume").status, 303);
    wait_for("once more", || sorted("Aura"));
    s.wait_until_idle();

    // own changes start no scans, or this would never end
    let scans = || s.get("/activity").body.matches(">Scan</a>").count();
    std::thread::sleep(Duration::from_secs(3));
    let before = scans();
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(scans(), before);

    assert_eq!(act("remove").status, 303);
    assert_eq!(act("remove").status, 404);
}

#[test]
fn changes_are_noticed() {
    let mp3 = include_bytes!("../../testlib/fixtures/silence.mp3");
    let s = Server::start(200);
    let start = s.report()["summary"]["files"].as_u64();
    let files = || s.report()["summary"]["files"].as_u64() == start.map(|n| n + 1);
    assert!(!files());
    let folder = s.music().join("Somewhere/deep");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("new.mp3"), mp3).unwrap();
    wait_for("a new file", files);
    fs::remove_file(folder.join("new.mp3")).unwrap();
    wait_for("a file that is gone", || !files());
    // switched off, nothing is watched
    fs::write(
        s.dir.path().join("groovelint.toml"),
        "features_off = [\"inbox\"]\n",
    )
    .unwrap();
    assert_eq!(s.get("/inbox").status, 404);
    std::thread::sleep(Duration::from_secs(1));
    s.post("/scan", "");
    s.wait_until_idle();
    std::thread::sleep(Duration::from_secs(1));
    fs::write(folder.join("new.mp3"), mp3).unwrap();
    std::thread::sleep(Duration::from_secs(4));
    assert!(!files());
}

#[test]
fn inbox_asks_musicbrainz() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let new = dir.path().join("music/New/Album");
    fs::create_dir_all(&new).unwrap();
    fs::create_dir_all(dir.path().join("music/Old")).unwrap();
    fs::write(dir.path().join("music/Old/x.mp3"), SILENCE).unwrap();
    let mut tracks = Vec::new();
    for i in 0..4 {
        let file = new.join(format!("{:02}.mp3", i + 1));
        fs::write(&file, SILENCE).unwrap();
        let tags = [
            (Field::Artist, "ann".to_owned()),
            (Field::Album, "first one".to_owned()),
            (Field::Title, format!("song {i}")),
            (Field::TrackNumber, format!("{}", i + 1)),
        ];
        let tags = tags.into_iter().map(|(f, v)| (f, vec![v]));
        edit::write(&file, 1, &tags.collect()).unwrap();
        let t = groovelint_core::read_track(&file).unwrap();
        tracks.push(
            json!({"id": uuid(3, i), "title": format!("Song {i}"), "length": t.duration_ms + 500,
            "recording": {"id": uuid(4, i), "title": "x"},
            "artist-credit": [{"name": "Ann", "artist": {"id": ANN}}]}),
        );
    }
    let release = json!({"id": uuid(1, 0), "title": "First One", "status": "Official",
        "date": "2003-04-05", "country": "DE",
        "artist-credit": [{"name": "Ann", "artist": {"id": ANN}}],
        "release-group": {"id": uuid(2, 0), "first-release-date": "2003"},
        "media": [{"format": "CD", "track-count": 4, "tracks": tracks}]});
    let net = Internet::start(move |path, _| {
        let v = match path {
            p if p.contains("/ws/2/release/") => release.clone(),
            p if p.contains("/ws/2/release") => json!({"releases": [release.clone()]}),
            _ => return None,
        };
        Some(v.to_string().into_bytes())
    });
    let music = dir.path().join("music").canonicalize().unwrap();
    let text = format!(
        "writable = [{:?}]\n[online]\nenabled = true\nmusicbrainz = {:?}\n\
         [[inbox]]\nfolder = \"New\"\nquiet_minutes = 0\nmusicbrainz = true\nsort = \"artist\"\n",
        music.to_str().unwrap(),
        net.address
    );
    fs::write(dir.path().join("groovelint.toml"), text).unwrap();
    let s = Server::start_with(dir, &net.address);
    let to = s.music().join("Ann/First One (2003)/01 - Song 0.mp3");
    wait_for("tagged and sorted", || to.exists());
    s.wait_until_idle();
    let t = groovelint_core::read_track(&to).unwrap();
    assert_eq!(t.mb_release_id.as_deref(), Some(&*uuid(1, 0)));
    assert_eq!(t.date.as_deref(), Some("2003-04-05"));
    assert!(s.get("/inbox").body.contains("Empty."));
}

/// A folder that is made by groovelint, stays when it is empty, and in which files without
/// a name get one by their sound.
#[test]
fn inbox_as_consume_folder() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("music/Old")).unwrap();
    fs::write(dir.path().join("music/Old/x.mp3"), SILENCE).unwrap();
    let net = Internet::start(|path, _| {
        if !path.contains("/v2/lookup") {
            return None;
        }
        let people = |id: usize, title: &str, sources: u32| {
            json!({"id": uuid(4, id), "title": title, "sources": sources,
                "artists": [{"id": ANN, "name": "Ann"}]})
        };
        // for the longer one, people do not agree
        let rival = if path.contains("duration=12&") { 1 } else { 9 };
        let all = [people(1, "Moon", 30), people(2, "Something Else", rival)];
        let v = json!({"status": "ok", "results": [{"id": "x", "score": 0.97, "recordings": all}]});
        Some(v.to_string().into_bytes())
    });
    let music = dir.path().join("music").canonicalize().unwrap();
    let text = format!(
        "writable = [{:?}]\n[online]\nenabled = true\nmusicbrainz = {:?}\nacoustid_key = \"a\"\n\
         acoustid_user = \"b\"\n[sort]\nsingle = \"<artist>/<title>\"\n[[inbox]]\nfolder = \"Consume\"\n\
         quiet_minutes = 0\nnames = false\nsound = true\n",
        music.to_str().unwrap(),
        net.address
    );
    fs::write(dir.path().join("groovelint.toml"), text).unwrap();
    let s = Server::start_with(dir, &net.address);
    let inbox = s.music().join("Consume");
    wait_for("the folder", || inbox.is_dir());
    tone(&inbox.join("track01.wav"), 12);
    tone(&inbox.join("track02.wav"), 14);
    let to = s.music().join("Ann/Moon.wav");
    wait_for("recognized and sorted", || to.exists());
    s.wait_until_idle();
    assert!(inbox.join("track02.wav").exists(), "here, there is doubt");
    wait_for("said so", || s.get("/inbox").body.contains("Unclear: 1"));
    fs::remove_file(inbox.join("track02.wav")).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    tone(&inbox.join("track03.wav"), 12);
    fs::remove_file(&to).unwrap();
    s.post("/scan", "");
    wait_for("the last one is sorted", || to.exists());
    s.wait_until_idle();
    wait_for("the empty folder stays", || inbox.is_dir());
    assert!(s.get("/changes").body.contains("recognized by sound"));
}

/// SABnzbd unpacks into `_UNPACK_…` and renames the folder when all is well, or to `_FAILED_…`.
#[test]
fn inbox_leaves_unfinished_downloads() {
    let dir = tempfile::tempdir().unwrap();
    let put = |folder: &str, title: &str| {
        let folder = dir.path().join("music/Consume").join(folder);
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("1.mp3");
        fs::write(&file, SILENCE).unwrap();
        let tags = [(Field::Title, title), (Field::Artist, "Ann")];
        edit::write(&file, 1, &tags.map(|(f, v)| (f, vec![v.to_owned()])).into()).unwrap();
    };
    put("_UNPACK_Ann - Moon", "Moon");
    put("_FAILED_Ann - Sun", "Sun");
    put("Ann - Star", "Star");
    let music = dir.path().join("music").canonicalize().unwrap();
    let text = format!(
        "writable = [{:?}]\n[sort]\nsingle = \"<artist>/<title>\"\n[[inbox]]\nfolder = \"Consume\"\n\
         quiet_minutes = 0\n",
        music.to_str().unwrap()
    );
    fs::write(dir.path().join("groovelint.toml"), text).unwrap();
    let s = Server::start_in(dir);
    let sorted = |title: &str| s.music().join(format!("Ann/{title}.mp3"));
    wait_for("the finished one is sorted", || sorted("Star").exists());
    s.wait_until_idle();
    assert!(!sorted("Moon").exists() && !sorted("Sun").exists());
    assert!(s.get("/inbox").body.contains("2 files belong to downloads"));
    let inbox = s.music().join("Consume");
    fs::rename(inbox.join("_UNPACK_Ann - Moon"), inbox.join("Ann - Moon")).unwrap();
    wait_for("sorted under its real name", || sorted("Moon").exists());
    s.wait_until_idle();
    assert!(inbox.join("_FAILED_Ann - Sun/1.mp3").exists());
}

/// Artists and albums in the list lead to pages that exist, also with odd names.
#[test]
fn files_lead_to_the_library() {
    let s = small_library(&[
        ("a.mp3", "A & B", "One", "House"),
        ("b.mp3", "", "Two", "House"),
    ]);
    let more = [
        (Field::Album, vec!["Up/Down?".to_owned()]),
        (Field::Artist, vec!["Ann".to_owned(), "Bob".to_owned()]),
    ];
    edit::write(&s.music().join("b.mp3"), 1, &more.into()).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let page = s.get("/files").body;
    let links: Vec<String> = page
        .split("<a data-page")
        .skip(1)
        .map(|a| a.split('"').find(|p| p.starts_with("/library")).unwrap())
        .map(|a| a.replace("&amp;", "&"))
        .collect();
    assert_eq!(links.len(), 3, "{page}");
    for link in &links {
        assert_eq!(s.get(link).status, 200, "{link}");
    }
    let config = s.dir.path().join("groovelint.toml");
    let old = fs::read_to_string(&config).unwrap_or_default();
    fs::write(&config, format!("features_off = [\"library\"]\n{old}")).unwrap();
    assert_eq!(s.get("/library").status, 404);
    assert!(!s.get("/files").body.contains("<a data-page"));
}

/// On the page of an album, for all tracks at once: only what has been changed.
#[test]
fn tags_of_a_whole_album() {
    let s = small_library(&[
        ("X/1.mp3", "Ann", "One", "House"),
        ("X/2.mp3", "Bob", "Two", "Techno"),
        ("Y/3.mp3", "Cid", "Three", "Dub"),
    ]);
    for (name, album) in [
        ("X/1.mp3", "Aura"),
        ("X/2.mp3", "Aura"),
        ("Y/3.mp3", "Other"),
    ] {
        let more = [
            (Field::Album, vec![album.to_owned()]),
            (Field::AlbumArtist, vec!["Ann".to_owned()]),
        ];
        edit::write(&s.music().join(name), 1, &more.into()).unwrap();
    }
    s.post("/scan", "");
    s.wait_until_idle();
    let page = s.get("/library/show?kind=album&name=Aura&artist=Ann").body;
    assert!(page.contains("Change tags of all tracks"), "{page}");
    assert!(page.contains("different values") && page.contains("<option value=\"Dub\">"));
    assert!(page.contains("name=\"o.album\" value=\"Aura\""));

    let form = |action: &str, genre: &str, album: &str| {
        encode(&[
            ("back", "album"),
            ("by", "Ann"),
            ("file", "1:X/1.mp3"),
            ("file", "1:X/2.mp3"),
            ("o.genre", ""),
            ("f.genre", genre),
            ("o.album", "Aura"),
            ("f.album", album),
            ("o.album_artist", "Ann"),
            ("f.album_artist", "Ann"),
            ("action", action),
        ])
    };
    let read = |name: &str| groovelint_core::read_track(&s.music().join(name)).unwrap();
    let to = s.location(&s.post("/files/change", &form("preview", "Reggae", "Aura")));
    assert!(to.starts_with("/changes/"), "{to}");
    assert_eq!(read("X/2.mp3").genre.as_deref(), Some("Techno"));

    let to = s.location(&s.post("/files/change", &form("save", "Reggae; Dub", "Aura II")));
    assert!(to.starts_with("/library/show?"), "{to}");
    let page = s.get(&to).body;
    assert!(
        page.contains("name=\"o.album\" value=\"Aura II\"") && page.contains("2 files changed."),
        "{page}"
    );
    for (name, artist) in [("X/1.mp3", "Ann"), ("X/2.mp3", "Bob")] {
        let t = read(name);
        assert_eq!(t.genre.as_deref(), Some("Reggae\0Dub"));
        assert_eq!(t.artist.as_deref(), Some(artist), "left alone");
    }
    assert_eq!(read("Y/3.mp3").genre.as_deref(), Some("Dub"));
    let run = to.rsplit_once("changed=").unwrap().1;
    s.post(&format!("/changes/{run}"), "action=undo");
    s.wait_until_idle();
    assert_eq!(read("X/2.mp3").genre.as_deref(), Some("Techno"));
    assert_eq!(read("X/2.mp3").album.as_deref(), Some("Aura"));
    let a = s.post("/files/change", &form("save", "", "Aura"));
    assert!(a.status == 400 && a.body.contains("Nothing has been changed."));
}

/// Files for Jellyfin, Emby and Kodi: with preview and undo, and never over those of others.
#[test]
fn nfo_files() {
    let s = Server::start(1);
    let make = |album: &str, title: &str| {
        let folder = s.music().join("Nfo Band").join(album);
        fs::create_dir_all(&folder).unwrap();
        for n in ["1", "2"] {
            let file = folder.join(format!("{n}.mp3"));
            fs::write(&file, SILENCE).unwrap();
            let tags = [
                (Field::Title, title),
                (Field::Artist, "Nfo Band"),
                (Field::Album, album),
                (Field::TrackNumber, n),
            ];
            edit::write(&file, 1, &tags.map(|(f, v)| (f, vec![v.to_owned()])).into()).unwrap();
        }
    };
    make("First", "Salt & Sea");
    make("Second", "Two");
    let nfo = |p: &str| s.music().join("Nfo Band").join(p);
    fs::write(nfo("Second/album.nfo"), "<album>of others</album>").unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    assert!(s.get("/nfo").body.contains("may not change files yet"));
    s.allow_changes();
    let form = "albums=on&artists=on&folder=Nfo+Band&action=preview";
    let run = s.location(&s.post("/nfo", form));
    // what will be written can be read before
    let page = s.get(&run).body;
    let at = page.find("/text/").unwrap();
    let from = page[..at].rfind('"').unwrap() + 1;
    let text = s.get(page[from..].split('"').next().unwrap());
    assert!(text.body.contains("<?xml") && text.head.contains("text/plain"));
    assert!(!nfo("artist.nfo").exists());
    s.post(&run, "action=apply");
    s.wait_until_idle();
    let first = fs::read_to_string(nfo("First/album.nfo")).unwrap();
    assert!(first.contains("<title>Salt &amp; Sea</title>"), "{first}");
    let artist = fs::read_to_string(nfo("artist.nfo")).unwrap();
    assert!(artist.contains("<name>Nfo Band</name>") && artist.contains("<title>Second</title>"));
    let other = fs::read_to_string(nfo("Second/album.nfo")).unwrap();
    assert_eq!(other, "<album>of others</album>");
    let page = s.post("/nfo", form).body;
    assert!(
        page.contains("nothing to write") && page.contains("others that stay: 1"),
        "{page}"
    );

    // by itself after a scan, and only what has changed
    let count = || {
        s.get("/changes")
            .body
            .matches("<strong>NFO files</strong>")
            .count()
    };
    let before = count();
    s.post("/nfo", "albums=on&replace=on&automatic=on&action=save");
    s.post("/scan", "");
    s.wait_until_idle();
    assert!(fs::read_to_string(nfo("Second/album.nfo"))
        .unwrap()
        .contains("groovelint"));
    assert_eq!(count(), before + 1);
    s.post("/scan", "");
    s.wait_until_idle();
    assert_eq!(count(), before + 1);
    s.post("/nfo", "albums=on&action=save");
    s.post(&run, "action=undo");
    s.wait_until_idle();
    assert!(!nfo("artist.nfo").exists() && !nfo("First/album.nfo").exists());
}

/// Numbers with links to the files behind them, for everything or only a part.
#[test]
fn statistics() {
    let s = Server::start(1);
    let folder = s.music().join("Stats");
    fs::create_dir_all(&folder).unwrap();
    for (n, genre, year) in [
        ("1", "Zydeco", "1984"),
        ("2", "zydeco", "1991"),
        ("3", "", ""),
    ] {
        let file = folder.join(format!("{n}.mp3"));
        fs::write(&file, SILENCE).unwrap();
        let tags = [
            (Field::Genre, genre),
            (Field::Date, year),
            (Field::Artist, "A;B"),
        ];
        let tags = tags.into_iter().filter(|(_, v)| !v.is_empty());
        edit::write(
            &file,
            1,
            &tags.map(|(f, v)| (f, vec![v.to_owned()])).collect(),
        )
        .unwrap();
    }
    s.post("/scan", "");
    s.wait_until_idle();
    let page = s.get("/statistics").body;
    assert!(page.contains("How complete the tags are") && page.contains("Records"));
    assert!(page.contains("class=\"cols\"") && page.contains("As a table"));

    let part = s.get("/statistics?folder=Stats&genre=ZYDECO&by=time").body;
    assert!(part.contains("Zydeco") && !part.contains("Problems now"));
    let part = s.get("/statistics?folder=Stats").body;
    // a semicolon has a meaning in rules
    assert!(!part.contains("A%3BB"), "{part}");
    // the link shows as many as were counted
    let at = part.find("field=year&amp;is=equal&amp;value=1984").unwrap();
    let from = part[..at].rfind("href=\"").unwrap() + 6;
    let url = part[from..]
        .split('"')
        .next()
        .unwrap()
        .replace("&amp;", "&");
    let found = s.get(&url).body;
    assert!(
        found.contains("Stats") && found.contains("1.mp3"),
        "{found}"
    );
    assert!(!found.contains("2.mp3"));
    assert!(s
        .get("/statistics?genre=nothing&library=&folder=")
        .body
        .contains("no tracks here"));

    let all: serde_json::Value =
        serde_json::from_str(&s.get("/api/v1/statistics?folder=Stats").body).unwrap();
    assert_eq!(all["collection"]["total"]["tracks"], 3);
    assert_eq!(all["collection"]["by_genre"][0]["tracks"], 2);
    assert_eq!(all["collection"]["filled"]["genre"], 2);
    assert_eq!(all["history"].as_array().unwrap().len(), 1);
    assert_eq!(s.get("/api/v1/statistics?library=99").status, 404);
    assert_eq!(s.get("/api/v1/statistics?wrong=1").status, 400);
}

/// Several changes of the same file go back in the right order, to the last byte.
#[test]
fn take_back_since() {
    let s = Server::start(1);
    s.allow_changes();
    let file = s.music().join("Since/a.mp3");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, SILENCE).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let save = |old: &str, new: &str| {
        let form = [
            ("file", "1:Since/a.mp3"),
            ("action", "save"),
            ("o.title", old),
            ("f.title", new),
        ];
        let run = change(&s, &form)["run"].to_string();
        s.wait_until_idle();
        run
    };
    save("", "One");
    let one = fs::read(&file).unwrap();
    let second = save("One", "Two");
    save("Two", "Three");

    // this one and what came after it
    let page = s.get(&format!("/changes/since?run={second}")).body;
    assert!(page.contains("2 changes go back"), "{page}");
    assert!(s.get("/changes").body.contains("/changes/since?minutes=60"));
    assert!(s
        .get(&format!("/changes/{second}"))
        .body
        .contains("/changes/since?run="));
    let ids = |page: &str| -> Vec<(String, String)> {
        let all = page.split("name=\"run\" value=\"").skip(1);
        all.map(|p| ("run".into(), p.split('"').next().unwrap().into()))
            .collect()
    };
    let undo = |page: &str| {
        let ids = ids(page);
        let form: Vec<(&str, &str)> = ids.iter().map(|(a, b)| (&**a, &**b)).collect();
        assert_eq!(s.post("/changes/since", &encode(&form)).status, 303);
        s.wait_until_idle();
    };
    undo(&page);
    assert!(fs::read(&file).unwrap() == one);

    // everything
    let page = s.get("/changes/since?minutes=60").body;
    assert_eq!(ids(&page).len(), 1);
    undo(&page);
    // the empty tag it began with is gone, the sound is the same
    assert!(fs::read(&file).unwrap() == SILENCE[20..]);
    assert!(s
        .get("/changes/since?from=2020-01-01T10:00")
        .body
        .contains("nothing has been changed"));
    assert!(s
        .get("/changes/since?at=99999999999")
        .body
        .contains("nothing has been changed"));
    for wrong in ["", "?from=x", "?run=999"] {
        assert_eq!(s.get(&format!("/changes/since{wrong}")).status, 400);
    }

    // folders to choose from
    let found: serde_json::Value = serde_json::from_str(&s.get("/folders").body).unwrap();
    let all = found["folders"].as_array().unwrap();
    assert!(all.iter().any(|f| f["relative"] == "Since"), "{found}");
    assert_eq!(s.get("/folders?at=/").status, 404);
    let target = s.get("/folders?target=true&at=/").body;
    assert!(target.contains("\"whole\":\"/\"") && !target.contains("/proc"));

    // and what is in the tags
    let values = |kind: &str| -> Vec<(String, String, Option<usize>)> {
        serde_json::from_str(&s.get(&format!("/values?kind={kind}")).body).unwrap()
    };
    for kind in [
        "genre",
        "artist",
        "album_artist",
        "album",
        "year",
        "file_type",
    ] {
        let all = values(kind);
        assert!(!all.is_empty(), "{kind}");
        assert!(all
            .iter()
            .all(|(v, n, c)| !v.is_empty() && v == n && *c > Some(0)));
    }
    assert!(values("file_type").iter().any(|v| v.0 == "mp3"));
    assert!(values("smart").is_empty() && values("playlist").is_empty());
    assert_eq!(s.get("/values?kind=password").status, 404);
    let page = s.get("/export/copy?preset=dj").body;
    for part in ["data-values-by=\"kind\"", "data-target", "data-tokens"] {
        assert!(page.contains(part), "{part}");
    }
}

/// Genres that look the same are explained, not only coloured.
#[test]
fn similar_genres_say_why() {
    let s = Server::start(1);
    let folder = s.music().join("Similar");
    fs::create_dir_all(&folder).unwrap();
    for (n, genre) in ["Techno", "techno", " Techno", " Techno"]
        .iter()
        .enumerate()
    {
        let file = folder.join(format!("{n}.mp3"));
        fs::write(&file, SILENCE).unwrap();
        edit::write(
            &file,
            1,
            &[(Field::Genre, vec![(*genre).to_owned()])].into(),
        )
        .unwrap();
    }
    s.post("/scan", "");
    s.wait_until_idle();
    let page = s.get("/genres").body;
    assert!(page.contains("Highlighted: probably the same genre"));
    assert!(page.contains("data-pick=\"Techno\""));
    assert!(page.contains("This mark is a space"));
}

/// Tracks are listed as on the album, and who saves something sees that.
#[test]
fn in_the_order_of_the_album() {
    let s = Server::start(1);
    s.allow_changes();
    let folder = s.music().join("Order");
    fs::create_dir_all(&folder).unwrap();
    // file name, disc, track
    for (name, disc, track) in [
        ("a", "2", "1"),
        ("b", "1", "10"),
        ("c", "1", "2"),
        ("d", "1", ""),
    ] {
        let file = folder.join(format!("{name}.mp3"));
        fs::write(&file, SILENCE).unwrap();
        let tags = [
            (Field::Title, format!("Song {name}")),
            (Field::Album, "Order".to_owned()),
            (Field::DiscNumber, disc.to_owned()),
            (Field::TrackNumber, track.to_owned()),
        ];
        let tags = tags.into_iter().filter(|(_, v)| !v.is_empty());
        edit::write(&file, 1, &tags.map(|(f, v)| (f, vec![v])).collect()).unwrap();
    }
    s.post("/scan", "");
    s.wait_until_idle();
    let order = |url: &str| {
        let body = s.get(url).body;
        let mut all: Vec<(usize, &str)> = ["Song a", "Song b", "Song c", "Song d"]
            .into_iter()
            .map(|t| {
                (
                    body.find(&format!("<td>{t}"))
                        .or(body.find(&format!(">{t}<")))
                        .unwrap(),
                    &t[5..],
                )
            })
            .collect();
        all.sort_unstable();
        all.into_iter().map(|(_, t)| t).collect::<String>()
    };
    let page = "/folder?lib=1&folder=Order";
    assert_eq!(order(page), "cbda");
    assert_eq!(order("/files?lib=1&folder=Order"), "cbda");
    assert_eq!(order("/files?lib=1&folder=Order&sort=file"), "abcd");
    assert_eq!(order("/library/show?kind=album&name=Order"), "cbda");

    let generation = || {
        let status: serde_json::Value = serde_json::from_str(&s.get("/status").body).unwrap();
        status["generation"].as_str().unwrap().to_owned()
    };
    let before = generation();
    assert!(s
        .get(page)
        .body
        .contains(&format!("data-generation=\"{before}\"")));
    let form = [
        ("file", "1:Order/a.mp3"),
        ("action", "save"),
        ("o.disc_number", "2"),
        ("f.disc_number", "1"),
        ("o.track_number", "1"),
        ("f.track_number", "1"),
    ];
    let run = format!("/changes/{}", change(&s, &form)["run"]);
    s.wait_until_idle();
    assert_eq!(order(page), "acbd");
    assert_ne!(generation(), before);
    let done = s.get(&run).body;
    assert!(
        done.contains("Saved") && done.contains("folder=Order"),
        "{done}"
    );
}

#[test]
fn search_for_everything() {
    let s = Server::start(200);
    fs::write(s.music().join("part.au"), "x").unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let start = s.get("/?q=").body;
    assert!(
        start.contains("are not music") || start.contains("is not music"),
        "{start}"
    );
    assert!(start.contains("1 × .au"));
    let page = s.get("/search").body;
    assert!(page.contains("Type what you are looking for"));
    let genres = s.get("/api/v1/genres").body;
    let genres: serde_json::Value = serde_json::from_str(&genres).unwrap();
    let all = genres["items"].as_array().unwrap();
    let genre = all
        .iter()
        .find_map(|g| g["name"].as_str().filter(|n| !n.is_empty()));
    let a = s.get(&format!("/search?{}", encode(&[("q", genre.unwrap())])));
    assert_eq!(a.status, 200);
    assert!(
        a.body.contains("<h2>Genres") && a.body.contains("/library/show?kind=genre"),
        "{}",
        a.body
    );
    // pages, settings, rules and the guide
    for (q, link) in [
        ("consume", "href=\"/inbox\""),
        ("acoustid", "/settings#acoustid"),
        ("authelia", "/help/login-with-openid-connect"),
        ("whitespace", "/?rule=whitespace"),
        ("PASSWORD", "href=\"/access\""),
    ] {
        let body = s.get(&format!("/search?q={q}")).body;
        assert!(body.contains(link), "{q}: {body}");
    }
    let odd = s.get("/search?q=%3Cscript%3Exyz%00%F0%9F%98%80");
    assert!(odd.status == 200 && !odd.body.contains("<script>x"));
    assert!(odd.body.contains("Nothing was found."));
    let long = s.get(&format!("/search?q={}", "a".repeat(5000)));
    assert_eq!(long.status, 200);
    // every address on the list is one
    let all = s.get("/search?q=e").body;
    for to in all.split("href=\"/").skip(1) {
        let to = format!("/{}", to.split(['"', '#']).next().unwrap()).replace("&amp;", "&");
        let status = s.get(&to).status;
        assert!(status < 400, "{to}: {status}");
    }
    // what somebody types wrong is no failure of the server
    let bad = s.post("/ignore", "folder=a&rule=nothing");
    assert!(bad.status == 400 && bad.body.contains("Not saved"));
    assert!(s.get("/settings").body.contains("href=\"/api\""));
}

/// Takes messages; says "no" as often as told.
struct Mailbox {
    address: String,
    got: std::sync::Arc<std::sync::Mutex<Vec<(String, serde_json::Value)>>>,
}

impl Mailbox {
    fn start(status: &'static str) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let got = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = got.clone();
        std::thread::spawn(move || {
            for s in listener.incoming() {
                let mut s = s.unwrap();
                let mut head = String::new();
                let mut reader = BufReader::new(s.try_clone().unwrap());
                while reader.read_line(&mut head).unwrap_or(0) > 2 {}
                let Some(path) = head.split(' ').nth(1) else {
                    continue;
                };
                let small = head.to_lowercase();
                assert!(small.contains("content-type: application/json"), "{head}");
                let length = small
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: ")?.parse::<usize>().ok());
                let mut body = vec![0; length.unwrap()];
                reader.read_exact(&mut body).unwrap();
                let body = serde_json::from_slice(&body).unwrap();
                log.lock().unwrap().push((path.to_owned(), body));
                let head = format!(
                    "HTTP/1.1 {status}\r\nLocation: /elsewhere\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = s.write_all(head.as_bytes());
            }
        });
        Self { address, got }
    }

    fn all(&self) -> Vec<(String, serde_json::Value)> {
        self.got.lock().unwrap().clone()
    }
}

#[test]
fn notifications() {
    use std::os::unix::fs::PermissionsExt;
    let mp3 = include_bytes!("../../testlib/fixtures/silence.mp3");
    let (apprise, hook) = (Mailbox::start("200 OK"), Mailbox::start("302 Found"));
    let s = Server::start(20);
    s.allow_changes();
    let save = |more: &[(&str, &str)]| {
        let mut all = vec![("action", "target")];
        all.extend(more);
        s.post("/notify", &encode(&all))
    };
    for bad in [
        &[("name", ""), ("url", "http://a")][..],
        &[("name", "x"), ("url", "")],
        &[("name", "x"), ("url", "ftp://a")],
        &[("name", "x"), ("url", "http://a b")],
    ] {
        let a = save(bad);
        assert_eq!(a.status, 400, "{bad:?}");
        assert!(a.body.contains("Not saved."));
    }
    let url = format!("{}/notify/SECRETKEY", apprise.address);
    let phone = [
        ("name", "phone"),
        ("kind", "apprise"),
        ("url", url.as_str()),
        ("services", "tgram://SECRETBOT/1\n\n ntfy://SECRETTOPIC "),
        ("event", "sorted"),
        ("event", "unclear"),
        ("event", "backup_failed"),
    ];
    assert_eq!(save(&phone).status, 303);
    assert_eq!(save(&phone).status, 400, "the name is taken");
    let to_hook = format!("{}/api/webhook/SECRETHOOK", hook.address);
    let a = save(&[
        ("name", "home"),
        ("kind", "webhook"),
        ("url", &to_hook),
        ("event", "problem"),
        ("event", "unclear"),
    ]);
    assert_eq!(a.status, 303);
    let general = [
        ("action", "general"),
        ("bundle", "0"),
        ("language", "en"),
        ("address", "http://nas:3230/"),
    ];
    assert_eq!(s.post("/notify", &encode(&general)).status, 303);

    // nobody else can read the file
    let page = s.get("/notify").body;
    assert!(
        page.contains("phone") && page.contains("127.0.0.1"),
        "{page}"
    );
    // the address is there for editing, the services with their passwords are not
    assert!(
        page.contains("SECRETKEY") && !page.contains("SECRETTOPIC"),
        "{page}"
    );
    let file = s.dir.path().join("groovelint.toml");
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    // an empty field keeps it
    let a = save(&[
        ("old", "phone"),
        ("name", "my phone"),
        ("kind", "apprise"),
        ("url", ""),
        ("services", ""),
        ("event", "sorted"),
        ("event", "unclear"),
        ("event", "backup_failed"),
    ]);
    assert_eq!(a.status, 303, "{}", a.body);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("SECRETKEY") && text.contains("SECRETTOPIC"));

    let test = |name: &str| s.post("/notify", &encode(&[("action", "test"), ("old", name)]));
    assert!(test("my phone").body.contains("has been accepted"));
    let (path, first) = apprise.all().remove(0);
    assert_eq!(path, "/notify/SECRETKEY");
    assert_eq!(first["urls"], "tgram://SECRETBOT/1,ntfy://SECRETTOPIC");
    assert_eq!(first["type"], "info");
    // a server that sends on to another one gets no second question
    let a = test("home");
    assert!(a.body.contains("answered with error 302"), "{}", a.body);
    assert!(!a.body.contains("SECRET"));
    assert_eq!(hook.all().len(), 1);
    assert_eq!(test("nobody").status, 404);

    let new = s.music().join("New");
    fs::create_dir_all(&new).unwrap();
    fs::write(new.join("Avoure - Aura.mp3"), mp3).unwrap();
    fs::write(new.join("noise.mp3"), mp3).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let rules = [
        ("action", "save"),
        ("folder", "New"),
        ("quiet", "0"),
        ("names", "on"),
        ("genre", "Techno"),
        ("sort", "genre"),
        ("unclear", "Unclear"),
    ];
    assert_eq!(s.post("/inbox/edit", &encode(&rules)).status, 303);
    wait_for("both messages", || apprise.all().len() >= 3);
    let titles: Vec<String> = apprise.all()[1..]
        .iter()
        .map(|(_, m)| m["title"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        titles,
        ["groovelint: 1 file unclear", "groovelint: 1 file sorted"]
    );
    let sorted = apprise.all()[2].1["body"].as_str().unwrap().to_owned();
    assert!(sorted.contains("Techno/Avoure") && !sorted.contains("noise"));
    assert!(sorted.ends_with("http://nas:3230/changes"), "{sorted}");
    let (_, m) = hook.all().remove(1);
    assert_eq!(m["events"][0]["event"], "unclear");
    assert_eq!(m["link"], "http://nas:3230/inbox");

    // what somebody does by hand is no news
    let before = apprise.all().len();
    s.post("/scan", "");
    s.wait_until_idle();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(apprise.all().len(), before);

    // there is no such folder and no such target
    let text = fs::read_to_string(&file).unwrap();
    let broken = text.replace("remotes = []", "remotes = [\"nowhere:x\"]");
    assert_ne!(text, broken);
    fs::write(&file, broken).unwrap();
    s.post("/backup/now", "");
    wait_for("failed backup", || apprise.all().len() > before);
    let (_, m) = apprise.all().pop().unwrap();
    assert_eq!(m["title"], "groovelint: backup failed");
    assert_eq!(m["type"], "failure");

    let gone = encode(&[("action", "remove"), ("old", "my phone")]);
    let a = s.post("/notify", &gone);
    assert_eq!(a.status, 303, "{}", a.body);
    assert!(!fs::read_to_string(&file).unwrap().contains("SECRETKEY"));
}

type Asked = (String, String, String);

/// Plays the other programs: answers by method and path, and remembers head and body.
fn programs(
    answer: impl Fn(&str) -> (&'static str, String) + Send + 'static,
) -> (String, std::sync::Arc<std::sync::Mutex<Vec<Asked>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = asked.clone();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let mut s = s.unwrap();
            let mut head = String::new();
            let mut reader = BufReader::new(s.try_clone().unwrap());
            while reader.read_line(&mut head).unwrap_or(0) > 2 {}
            let line = head.lines().next().unwrap_or_default();
            let Some((what, _)) = line.rsplit_once(' ') else {
                continue;
            };
            let what = what.to_owned();
            let length = head
                .to_lowercase()
                .lines()
                .find_map(|l| l.strip_prefix("content-length: ")?.parse::<usize>().ok());
            let mut body = vec![0; length.unwrap_or(0)];
            reader.read_exact(&mut body).unwrap();
            let body = String::from_utf8(body).unwrap();
            // Music Assistant has one address for everything
            let command = match what.ends_with("/api") {
                true => serde_json::from_str::<serde_json::Value>(&body).ok(),
                false => None,
            };
            let command = command.and_then(|c| Some(format!("{what} {}", c["command"].as_str()?)));
            let (status, text) = answer(command.as_ref().unwrap_or(&what));
            log.lock().unwrap().push((what, head, body));
            let out = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
            let _ = s.write_all(out.as_bytes());
        }
    });
    (address, asked)
}

#[test]
fn other_programs() {
    use serde_json::{json, Value};
    let (at, asked) = programs(|what| {
        let v = match what {
            "GET /library/sections" => json!({"MediaContainer": {"Directory": [
                {"key": "1", "type": "movie", "Location": [{"path": "/data"}]},
                {"key": "7", "type": "artist", "Location": [{"path": "/data/music"}]},
            ]}}),
            "GET /ScheduledTasks" => json!([
                {"Key": "Other", "Id": "a"}, {"Key": "RefreshLibrary", "Id": "b12"}]),
            "GET /Library/VirtualFolders" => json!([
                {"Name": "Films", "Locations": ["/data/films"]},
                {"Name": "Music", "Locations": ["/data/music"]}]),
            "GET /ScheduledTasks/b12" => json!({"Id": "b12", "State": "Running"}),
            "GET /idle/ScheduledTasks" => json!([{"Key": "RefreshLibrary", "Id": "c"}]),
            "GET /idle/ScheduledTasks/c" => json!({"Id": "c", "State": "Idle"}),
            "GET /api/v1/rootfolder" => json!([{"path": "/data/music/"}, {"path": "/elsewhere"}]),
            "POST /api music/sync" => json!([{"id": "t1", "status": "pending"}]),
            "POST /api tasks/get" => json!({"id": "t1", "status": "running"}),
            "POST /empty/api music/sync" => json!([]),
            "POST /api providers" | "POST /empty/api providers" => json!([
                {"domain": "spotify", "instance_id": "spotify--1"},
                {"domain": "filesystem_local", "instance_id": "filesystem_local--2"}]),
            "POST /jsonrpc" => json!({"id": 1, "result": "OK"}),
            w if w.starts_with("GET /wrong/rest/") => json!({"subsonic-response":
                {"status": "failed", "error": {"code": 40, "message": "Wrong username"}}}),
            w if w.starts_with("GET /rest/") => json!({"subsonic-response": {"status": "ok"}}),
            w if w.contains("/refused") => return ("401 Unauthorized", String::new()),
            _ => return ("204 No Content", String::new()),
        };
        ("200 OK", v.to_string())
    });
    let s = Server::start(20);
    s.allow_changes();
    let music = s.music().canonicalize().unwrap();
    let here = music.display().to_string();
    let post = |f: &[(&str, &str)]| s.post("/programs", &encode(f));
    let add = |kind: &str, url: &str, more: &[(&str, &str)]| {
        let mut all = vec![("action", "program"), ("kind", kind), ("url", url)];
        all.extend(more);
        post(&all)
    };
    let scan = |name: &str| post(&[("action", "scan"), ("old", name)]).body;
    let new = || std::mem::take(&mut *asked.lock().unwrap());
    // sorting everything leads to a preview only if something may move
    let may_move = || {
        let form = encode(&[
            ("album", "Sorted/<album artist>/<album>/<track> <title>"),
            (
                "multidisc",
                "Sorted/<album artist>/<album>/<disc>/<track> <title>",
            ),
            ("compilation", "Sorted/<album>/<track> <title>"),
            ("single", "Sorted/<artist>/<title>"),
            ("percent", "40"),
            ("folder", ""),
            ("action", "preview"),
        ]);
        let a = s.post("/sort", &form);
        a.head.contains("location: /changes/")
    };
    let key = ("secret", "SECRET");

    for (kind, url, more) in [
        ("plex", at.as_str(), &[][..]),
        ("plex", "plex:32400", &[key]),
        ("subsonic", &at, &[key]),
        ("jellyfin", &at, &[key, ("here", "music"), ("there", "/x")]),
        ("jellyfin", &at, &[key, ("here", ""), ("there", "/x")]),
        ("mpd", "http://mpd", &[]),
    ] {
        let a = add(kind, url, more);
        assert_eq!(a.status, 400, "{kind} {url} {more:?}");
        assert!(a.body.contains("Not saved."));
    }
    let (a, b) = (("here", here.as_str()), ("there", "/data/music"));
    for (kind, more) in [
        ("plex", &[key, a, b][..]),
        ("jellyfin", &[key, a, b]),
        // filled in, but not needed
        ("emby", &[key, a, ("there", "")]),
        ("subsonic", &[key, ("user", "ann")]),
        ("lidarr", &[key, a, b]),
        ("music_assistant", &[key]),
        ("lyrion", &[]),
        ("kodi", &[key, ("user", "kodi")]),
    ] {
        let a = add(kind, &at, more);
        assert_eq!(a.status, 303, "{kind}: {}", a.body);
    }
    assert_eq!(add("plex", &at, &[key]).status, 400, "the name is taken");
    let page = s.get("/programs").body;
    assert!(page.contains("Navidrome") && !page.contains("SECRET"));
    // names and pages for the keys are there already
    assert!(page.contains("value=\"Jellyfin 2\"") && page.contains("/web/#/dashboard/keys"));

    // one after the other
    let ok = |name: &str| {
        let page = scan(name);
        assert!(page.contains("has accepted"), "{name}: {page}");
        let all = new();
        assert!(!all.is_empty(), "{name}");
        all
    };
    let all = ok("Plex");
    assert_eq!(
        all[1].0,
        "GET /library/sections/7/refresh?path=%2Fdata%2Fmusic"
    );
    assert!(all[1].1.contains("x-plex-token: SECRET") && all.len() == 2);
    let all = ok("Jellyfin");
    assert_eq!(all[1].0, "POST /Library/Media/Updated");
    assert!(all[1].1.contains("Token=\"SECRET\""), "{}", all[1].1);
    let body: Value = serde_json::from_str(&all[1].2).unwrap();
    assert_eq!(body["Updates"][0]["Path"], "/data/music");
    // it would say "fine" to every folder, and also if nothing happens
    for (name, url, there) in [
        ("Wrong", at.clone(), "/x"),
        ("Idle", format!("{at}/idle"), ""),
    ] {
        let more = [key, a, ("there", there), ("name", name)];
        assert_eq!(add("jellyfin", &url, &more).status, 303);
        let page = scan(name);
        let why = ["has the folder /x", "does not run"];
        assert!(why.iter().any(|w| page.contains(w)), "{page}");
        assert!(!page.contains("The scan"), "{page}");
        post(&[("action", "remove"), ("old", name)]);
        new();
    }
    let all = ok("Emby");
    assert_eq!(all[1].0, "POST /ScheduledTasks/Running/b12");
    assert!(all[1].1.contains("x-emby-token: SECRET"));
    let all = ok("Navidrome");
    assert!(
        all[0].0.contains("/rest/startScan?u=ann&t="),
        "{}",
        all[0].0
    );
    assert!(!all[0].0.contains("SECRET"));
    let all = ok("Music Assistant");
    let body: Value = serde_json::from_str(&all[1].2).unwrap();
    assert_eq!(body["args"], json!({"providers": ["filesystem_local--2"]}));
    assert!(all[2].2.contains("\"task_id\":\"t1\""), "{}", all[2].2);
    assert!(scan("Music Assistant").contains("it has looked, or is doing it now"));
    let more = [key, ("name", "Empty")];
    let empty = format!("{at}/empty");
    assert_eq!(add("music_assistant", &empty, &more).status, 303);
    let page = scan("Empty");
    assert!(page.contains("has no source"), "{page}");
    post(&[("action", "remove"), ("old", "Empty")]);
    new();
    let all = ok("Lyrion Music Server");
    assert!(all[0].2.contains("rescan") && !all[0].1.contains("authorization"));
    let all = ok("Kodi");
    assert!(all[0].1.contains("authorization: Basic a29kaTpTRUNSRVQ="));

    // Lidarr says which folders are its own, and nothing is moved there from then on
    let page = scan("Lidarr");
    let command = new().into_iter().find(|a| a.0.contains("command")).unwrap();
    let body: Value = serde_json::from_str(&command.2).unwrap();
    assert_eq!(body["folders"], json!(["/data/music"]));
    assert_eq!(body["addNewArtists"], false);
    let here = music.to_string_lossy().into_owned();
    assert!(page.contains(&here) && page.contains("not in the music folders"));
    assert!(!page.contains("nothing is moved there"));
    assert!(may_move());
    let a = post(&[("action", "fix"), ("folder", here.trim_end_matches('/'))]);
    assert_eq!(a.status, 303);
    assert!(scan("Lidarr").contains("nothing is moved there"));
    new();
    assert!(!may_move(), "files stay");

    // an empty field keeps the key. Without a login, not for another server, and it says why
    let edit = |url: &str| add("emby", url, &[("old", "Emby"), ("name", "Emby")]);
    assert_eq!(edit(&at).status, 303);
    assert_eq!(edit("http://127.0.0.1:1/x").status, 303, "another port");
    let a = edit("http://evil.example");
    assert_eq!(a.status, 400);
    assert!(
        a.body.contains("The saved key belongs to 127.0.0.1:1"),
        "{}",
        a.body
    );
    assert_eq!(edit(&at).status, 303);
    // what goes wrong is said
    let wrong = format!("{at}/wrong");
    let more = [key, ("user", "bob"), ("name", "Wrong")];
    assert_eq!(add("subsonic", &wrong, &more).status, 303);
    assert!(scan("Wrong").contains("Wrong username"));
    assert_eq!(add("webhook", &format!("{at}/refused"), &[]).status, 303);
    let page = scan("Webhook");
    assert!(page.contains("does not accept the key") && !page.contains("/refused"));
    for name in ["Wrong", "Webhook"] {
        assert_eq!(post(&[("action", "remove"), ("old", name)]).status, 303);
    }
    new();

    // after changes, everybody is asked once
    let rules = [("action", "general"), ("wait", "1"), ("fixed", "")];
    assert_eq!(post(&rules).status, 303);
    // a folder that does not exist would protect nothing
    let fixed = |f: &str| post(&[("action", "general"), ("wait", "1"), ("fixed", f)]);
    let missing = s.music().join("Nowhere");
    let a = fixed(missing.to_str().unwrap());
    assert!(a.status == 400 && a.body.contains("There is no folder"));
    assert_eq!(fixed("/etc").status, 400);
    let folder = fs::read_dir(s.music()).unwrap().flatten();
    let folder = folder.map(|e| e.path()).find(|p| p.is_dir()).unwrap();
    assert_eq!(fixed(folder.to_str().unwrap()).status, 303);
    let stays = folder.file_name().unwrap().to_str().unwrap();
    assert!(s.get("/sort").body.contains(stays));
    assert_eq!(post(&rules).status, 303);
    let run = s.plan(&[("genre", "Jazz"), ("genre", "Metal"), ("target", "Rock")]);
    s.post(&run, "action=apply");
    s.wait_until_idle();
    let count = |what: &str| {
        let all = asked.lock().unwrap();
        all.iter().filter(|a| a.0.starts_with(what)).count()
    };
    wait_for("everybody", || {
        count("POST /jsonrpc.js") == 1 && count("POST /jsonrpc") == 2 && count("POST /api") >= 3
    });
    assert_eq!(count("GET /rest/startScan"), 1);
    assert_eq!(count("POST /Library/Media/Updated"), 1);
    let all = new();
    let folders = all.iter().find(|a| a.0.contains("Media/Updated")).unwrap();
    assert!(folders.2.contains("/data/music/"), "{}", folders.2);
    assert!(s.get("/activity").body.contains("Scan of Plex"));
}

#[test]
fn asked_for_a_scan() {
    let s = Server::start(20);
    let hook = |path: &str, body: &str| {
        s.request("POST", path, "Content-Type: application/json\r\n", body)
            .status
    };
    assert_eq!(hook("/hook/", "{}"), 404);
    assert_eq!(hook("/hook/x", "{}"), 404, "off");
    let a = s.post("/programs", "action=key&old=");
    assert_eq!(a.status, 303, "{}", a.body);
    let page = s.get("/programs").body;
    let key = page.split("/hook/").nth(1).unwrap();
    let key: String = key
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    assert_eq!(key.len(), 40);
    s.wait_until_idle();
    // a login does not matter, the key does
    let a = s.post(
        "/access",
        &encode(&[("new", "long enough"), ("again", "long enough")]),
    );
    assert_eq!(a.status, 303, "{}", a.body);
    assert_eq!(s.request("POST", "/scan", "", "").status, 401);
    let path = format!("/hook/{key}");
    let file = s.music().join("Neu.mp3");
    fs::write(&file, include_bytes!("../../testlib/fixtures/silence.mp3")).unwrap();
    assert_eq!(hook(&path, r#"{"eventType":"Test"}"#), 204);
    assert_eq!(
        hook(&path, r#"{"eventType":"Download","isUpgrade":false}"#),
        204
    );
    assert_eq!(hook(&path, "not json"), 204);
    assert_eq!(hook(&format!("{path}0"), "{}"), 404);
    assert_eq!(s.get("/hook/x").status, 405);
}

const TONE: &[u8] = include_bytes!("../../testlib/fixtures/tone.flac");

/// The same tone as in `TONE`, 2 seconds; `off`: a little different.
fn wave(off: i16) -> Vec<u8> {
    let mut w = b"RIFF".to_vec();
    w.extend(32_036u32.to_le_bytes());
    w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    w.extend(8000u32.to_le_bytes());
    w.extend(16_000u32.to_le_bytes());
    w.extend(b"\x02\0\x10\0data");
    w.extend(32_000u32.to_le_bytes());
    for i in 0..16_000i64 {
        let v = (i * i / 97) % 4000 - 2000;
        w.extend((v as i16 + off).to_le_bytes());
    }
    w
}

/// Tdarr as far as groovelint needs it. Its files are in /media, and it converts what it is
/// given at once; the name says how it goes wrong.
#[derive(Default)]
struct FakeTdarr {
    files: BTreeMap<String, serde_json::Value>,
    calls: Vec<(String, serde_json::Value)>,
}

fn fake_tdarr(
    music: &Path,
    shelves: serde_json::Value,
) -> (String, std::sync::Arc<std::sync::Mutex<FakeTdarr>>) {
    use serde_json::{json, Value};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let state = std::sync::Arc::new(std::sync::Mutex::new(FakeTdarr::default()));
    let (shared, music) = (state.clone(), music.to_owned());
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let mut s = s.unwrap();
            let mut head = String::new();
            let mut reader = BufReader::new(s.try_clone().unwrap());
            while reader.read_line(&mut head).unwrap_or(0) > 2 {}
            let Some(path) = head.split(' ').nth(1).map(str::to_owned) else {
                continue;
            };
            let small = head.to_lowercase();
            let length = small
                .lines()
                .find_map(|l| l.strip_prefix("content-length: ")?.parse::<usize>().ok());
            let mut body = vec![0; length.unwrap()];
            reader.read_exact(&mut body).unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            let data = body["data"].clone();
            let mut t = shared.lock().unwrap();
            t.calls.push((path.clone(), data.clone()));
            let here = |id: &str| music.join(id.strip_prefix("/media/").unwrap());
            let answer = match path.strip_prefix("/api/v2/").unwrap() {
                _ if !small.contains("x-api-key: tapi_secret") => None,
                "cruddb" if data["mode"] == "getAll" => Some(shelves.clone()),
                "cruddb" => {
                    let file = t.files.get(data["docID"].as_str().unwrap());
                    Some(file.cloned().unwrap_or(json!({})))
                }
                "scan-files" => {
                    let scan = &data["scanConfig"];
                    for id in scan["arrayOrPath"].as_array().into_iter().flatten() {
                        let id = id.as_str().unwrap();
                        let file = here(id);
                        let (mut status, name) = ("Queued", file.to_string_lossy().into_owned());
                        if name.contains("Error") {
                            status = "Transcode error";
                        } else if name.contains("Lost") {
                            fs::remove_file(&file).unwrap();
                        } else {
                            // music.flac has no tags
                            fs::write(file.with_extension("flac"), TONE).unwrap();
                            fs::remove_file(&file).unwrap();
                        }
                        let v = json!({"_id": id, "DB": scan["dbID"],
                            "TranscodeDecisionMaker": status});
                        t.files.insert(id.to_owned(), v);
                    }
                    Some(json!("OK"))
                }
                "client/status-tables" => {
                    let table = data["opts"]["table"].as_str().unwrap();
                    let state = match table {
                        "table4" => "Queued",
                        "table5" => "Success",
                        _ => "Error",
                    };
                    let shelf = &data["filters"][0]["value"];
                    let mine = |f: &&Value| f["DB"] == *shelf && f["HealthCheck"] == state;
                    let all: Vec<&Value> = t.files.values().filter(mine).collect();
                    let start = data["start"].as_u64().unwrap() as usize;
                    let page = &all[start.min(all.len())..];
                    Some(json!({"array": page, "totalCount": all.len()}))
                }
                "bulk-update-files" => {
                    for id in data["fileIds"].as_array().unwrap() {
                        let file = t.files.get_mut(id.as_str().unwrap()).unwrap();
                        for (k, v) in data["updatedObj"].as_object().unwrap() {
                            file[k] = v.clone();
                        }
                    }
                    Some(json!("OK"))
                }
                other => panic!("{other}"),
            };
            drop(t);
            let status = if answer.is_some() { "200 OK" } else { "401 No" };
            let text = answer.map(|a| a.to_string()).unwrap_or_default();
            let out = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
            let _ = s.write_all(out.as_bytes());
        }
    });
    (address, state)
}

fn hidden_files(folder: &Path) -> usize {
    let all = fs::read_dir(folder).unwrap().flatten();
    all.filter(|e| e.file_name().to_string_lossy().contains("original"))
        .count()
}

#[test]
fn tdarr_converts_and_nothing_is_lost() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("music/Ann/First");
    fs::create_dir_all(&folder).unwrap();
    let picture = {
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(40, 40)
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .unwrap();
        out.into_inner()
    };
    let write = |name: &str, off: i16| {
        let file = folder.join(name);
        fs::write(&file, wave(off)).unwrap();
        let tags = [
            (Field::Artist, "Ann"),
            (Field::Album, "First"),
            (Field::Title, "Söng"),
            (Field::Comment, "from tape"),
        ];
        let tags = tags.map(|(f, v)| (f, vec![v.to_owned()]));
        edit::write(&file, 1, &tags.into_iter().collect()).unwrap();
        let mut pictures = edit::read_pictures(&file).unwrap();
        pictures.raw = vec![edit::front(&file, &picture).unwrap()];
        edit::write_pictures(&file, 1, &pictures).unwrap();
    };
    write("1 Good.wav", 0);
    write("2 Other.wav", 1);
    write("3 Error.wav", 0);
    write("4 Lost.wav", 0);
    write("5 Twice.wav", 0);
    fs::write(folder.join("5 Twice.flac"), TONE).unwrap();
    let other = fs::read(folder.join("2 Other.wav")).unwrap();
    let lost = fs::read(folder.join("4 Lost.wav")).unwrap();
    fs::write(folder.join("List.m3u8"), "#EXTM3U\n1 Good.wav\n").unwrap();
    let music = dir.path().join("music").canonicalize().unwrap();
    let shelf = |id: &str, more: serde_json::Value| {
        let mut v = json!({"_id": id, "name": format!("Lib {id}"), "folder": "/media",
            "processLibrary": true, "processTranscodes": false, "processHealthChecks": true,
            "ffmpegscan": true, "containerFilter": "mp3,flac", "folderWatching": false});
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    let shelves = json!([
        shelf(
            "good",
            json!({"processTranscodes": true, "containerFilter": "wav, .AIFF,aif"})
        ),
        shelf(
            "watch",
            json!({"processTranscodes": true, "containerFilter": "wav,aiff,aif",
            "folderWatching": true})
        ),
    ]);
    let (at, tdarr) = fake_tdarr(&music, shelves);
    let mail = Mailbox::start("200 OK");
    let config = format!(
        "writable = [{:?}]\n[notify]\nbundle_minutes = 0\nlanguage = \"en\"\n[[notify.target]]\n\
         name = \"x\"\nkind = \"webhook\"\nurl = {:?}\nevents = [\"problem\"]\n",
        music.to_str().unwrap(),
        mail.address
    );
    fs::write(dir.path().join("groovelint.toml"), config).unwrap();
    let s = Server::start_in(dir);
    let post = |f: &[(&str, &str)]| s.post("/tdarr", &encode(f));
    let here = music.display().to_string();
    let server = [
        ("action", "server"),
        ("url", at.as_str()),
        ("here", &here),
        ("there", "/media"),
    ];
    let a = post(&server);
    assert_eq!(a.status, 400, "no key");
    assert!(a.body.contains("does not accept the key"));
    let a = post(&[&server[..], &[("key", "tapi_SECRET")]].concat());
    assert_eq!(a.status, 303, "{}", a.body);
    assert!(!s.get("/tdarr").body.contains("SECRET"));

    // a library that converts by itself would do so without a second look
    let choose = |id: &str| {
        let form = [("action", "convert-with"), ("library", id)];
        let formats = [("format", "wav"), ("format", "aiff"), ("format", "aif")];
        assert_eq!(post(&[&form[..], &formats].concat()).status, 303);
    };
    choose("watch");
    let go = [("action", "convert"), ("folder", "Ann")];
    let a = post(&go);
    assert_eq!(a.status, 400);
    assert!(a.body.contains("Folder watch"), "{}", a.body);
    assert!(folder.join("1 Good.wav").exists());
    choose("good");
    let page = s.get("/tdarr?folder=Ann").body;
    assert!(page.contains("4 files to convert"), "{page}");
    assert!(page.contains("another file with this name"));

    assert_eq!(post(&go).status, 303);
    let done = || s.get("/tdarr").body;
    wait_for("the good one", || {
        done().contains("Converted since the start: 1")
    });
    let flac = folder.join("1 Good.flac");
    let tags = edit::read(&flac, [Field::Title, Field::Comment].into_iter()).unwrap();
    assert_eq!(tags[&Field::Title], ["Söng"]);
    assert_eq!(tags[&Field::Comment], ["from tape"]);
    assert_eq!(
        groovelint_core::embedded_cover(&flac).as_deref(),
        Some(&picture[..])
    );
    let list = fs::read_to_string(folder.join("List.m3u8")).unwrap();
    assert!(list.contains("1 Good.flac"), "{list}");

    // what is not the same music is not accepted, and what is lost comes back
    wait_for("the others", || {
        let page = done();
        page.contains("sound of the new file is different")
            && page.contains("could not convert it")
            && page.contains("so the original is back")
    });
    assert_eq!(fs::read(folder.join("4 Lost.wav")).unwrap(), lost);
    assert!(folder.join("3 Error.wav").exists());
    assert_eq!(hidden_files(&folder), 1, "only the doubtful one");
    let page = done();
    let id = page.split("name=\"id\" value=\"").nth(1).unwrap();
    let id = id.split('"').next().unwrap();
    assert_eq!(post(&[("action", "back"), ("id", id)]).status, 303);
    assert_eq!(fs::read(folder.join("2 Other.wav")).unwrap(), other);
    assert!(!folder.join("2 Other.flac").exists());
    assert_eq!(post(&[("action", "clear")]).status, 303);
    assert_eq!(hidden_files(&folder), 0);
    assert!(!done().contains("Not converted"));
    let news = mail.all();
    let news: Vec<String> = news.iter().map(|m| m.1.to_string()).collect();
    assert!(news.iter().any(|n| n.contains("2 Other.wav")), "{news:?}");
    // the second time, Tdarr knows the file already and has to be told to try again
    s.wait_until_idle();
    tdarr.lock().unwrap().calls.clear();
    assert_eq!(
        post(&[("action", "convert"), ("folder", "Ann")]).status,
        303
    );
    wait_for("again", || {
        let t = tdarr.lock().unwrap();
        let mut calls = t.calls.iter();
        calls.any(|c| c.0.ends_with("bulk-update-files") && c.1.to_string().contains("3 Error"))
    });
}

#[test]
fn tdarr_finds_damage() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("music/Ann");
    fs::create_dir_all(&folder).unwrap();
    for name in ["a.mp3", "b.mp3", "c.mp3"] {
        fs::write(folder.join(name), SILENCE).unwrap();
    }
    let music = dir.path().join("music").canonicalize().unwrap();
    let shelves = json!([{"_id": "one", "name": "Music", "folder": "/media", "processLibrary": true,
        "processTranscodes": false, "processHealthChecks": true, "ffmpegscan": false,
        "containerFilter": "mp3"}]);
    let (at, tdarr) = fake_tdarr(&music, shelves);
    let future = 4_000_000_000_000u64;
    for (name, state, when) in [
        ("a", "Error", future),
        ("b", "Success", future),
        ("c", "Error", 1),
    ] {
        let id = format!("/media/Ann/{name}.mp3");
        let v = json!({"_id": id, "DB": "one", "HealthCheck": state, "lastHealthCheckDate": when});
        tdarr.lock().unwrap().files.insert(id, v);
    }
    let s = Server::start_in(dir);
    let post = |f: &[(&str, &str)]| s.post("/tdarr", &encode(f));
    let here = music.display().to_string();
    let server = [
        ("action", "server"),
        ("url", at.as_str()),
        ("here", &here),
        ("there", "/media"),
    ];
    let a = post(&[&server[..], &[("key", "tapi_SECRET")]].concat());
    assert_eq!(a.status, 303, "{}", a.body);
    let a = post(&[("action", "check-with"), ("library", "one")]);
    assert_eq!(a.status, 303, "{}", a.body);
    wait_for("the damaged one", || {
        s.get("/tdarr").body.contains("damaged: 1")
    });
    let page = s.get("/tdarr").body;
    assert!(page.contains("healthy: 1"));
    assert!(
        page.contains("“Thorough”"),
        "what is wrong in Tdarr: {page}"
    );
    let report = s.report();
    assert_eq!(report["summary"]["by_rule"]["damaged"], 1, "{report}");
    // the other has changed since, so it is looked at again
    let c = || tdarr.lock().unwrap().files["/media/Ann/c.mp3"]["HealthCheck"].clone();
    assert_eq!(c(), "Queued");
    // no longer damaged, no longer reported
    tdarr
        .lock()
        .unwrap()
        .files
        .get_mut("/media/Ann/a.mp3")
        .unwrap()["HealthCheck"] = json!("Success");
    assert_eq!(post(&[("action", "look")]).status, 303);
    wait_for("healed", || {
        s.report()["summary"]["by_rule"]["damaged"].is_null()
    });
}

#[test]
fn the_database_stays_small_but_undo_is_safe() {
    let s = Server::start(150);
    s.allow_changes();
    let run = |from: &str, to: &str| {
        let url = s.plan(&[("genre", from), ("target", to)]);
        s.post(&url, "action=apply");
        s.wait_until_idle();
        url
    };
    let first = run("Jazz", "Rock");
    let second = run("Metal", "Rock");
    let preview = s.plan(&[("genre", "Pop"), ("target", "Rock")]);
    let old = |days: i64| {
        // as if all of it had happened long ago
        let db = rusqlite::Connection::open(s.dir.path().join("g.db")).unwrap();
        db.busy_timeout(Duration::from_secs(10)).unwrap();
        let sql = "UPDATE run SET created = created - ?1 * 86400,
                   applied = applied - ?1 * 86400";
        db.execute(sql, [days]).unwrap();
    };
    old(100);
    let page = s.get("/database").body;
    assert!(page.contains("2 changes can be undone"), "{page}");
    assert!(page.contains("1 old preview") && page.contains("no data for undoing"));
    let tidy = || {
        assert_eq!(s.post("/database", "action=now").status, 303);
        s.wait_until_idle();
        wait_for("tidied", || !s.get("/activity").body.contains("Tidying up"));
    };
    tidy();
    assert_eq!(s.get(&preview).status, 404, "nobody has used it");
    assert!(s.get(&first).body.contains("value=\"undo\""));

    let rules = |action: &str, days: &str| {
        s.post(
            "/database",
            &encode(&[
                ("action", action),
                ("automatic", "on"),
                ("preview_days", "30"),
                ("undo_days", days),
                ("undo_megabytes", "0"),
            ]),
        )
    };
    assert_eq!(rules("save", "10").status, 400, "too short");
    // it is asked before
    let a = rules("save", "60");
    assert_eq!(a.status, 200);
    assert!(
        a.body.contains("2 changes can no longer be undone"),
        "{}",
        a.body
    );
    assert!(a.body.contains("There is no backup."));
    assert!(!fs::read_to_string(s.dir.path().join("groovelint.toml"))
        .unwrap()
        .contains("undo_days = 60"));
    assert_eq!(rules("sure", "60").status, 303);
    // without a backup, nothing goes
    tidy();
    assert!(s
        .get("/database")
        .body
        .contains("Data for undoing was not removed"));
    assert!(s.get(&first).body.contains("value=\"undo\""));

    let bin = s.dir.path().join("backup");
    fs::create_dir(&bin).unwrap();
    let file = s.dir.path().join("groovelint.toml");
    let text = fs::read_to_string(&file).unwrap();
    let text = text.replace(
        "[backup]\n",
        &format!("[backup]\nfolder = {:?}\n", bin.to_str().unwrap()),
    );
    fs::write(&file, text).unwrap();
    // what has been undone just now is young again, and so is all that comes after it
    s.post(&second, "action=undo");
    s.wait_until_idle();
    tidy();
    assert!(fs::read_dir(&bin).unwrap().count() > 0, "a backup before");
    let page = s.get(&first).body;
    assert!(
        page.contains("can no longer be undone") && !page.contains("value=\"undo\""),
        "{page}"
    );
    assert!(s.get("/changes").body.contains("can no longer be undone"));
    assert!(!s.get(&second).body.contains("can no longer be undone"));
    // everything else still works
    let third = run("Pop", "Rock");
    s.post(&third, "action=undo");
    s.wait_until_idle();
    assert!(s.get(&third).body.contains("restored"));
}

#[test]
fn help_is_on_every_page() {
    let s = Server::start(20);
    s.allow_changes();
    for (page, chapter) in [
        ("/", "finding-and-fixing-problems"),
        ("/tdarr", "tdarr"),
        ("/inbox", "inbox"),
        ("/database", "database"),
        ("/settings", "settings"),
        ("/notify", "notifications"),
        ("/programs", "other-programs"),
        ("/access", "login"),
    ] {
        let body = s.get(page).body;
        let link = format!("href=\"/help/{chapter}\"");
        assert!(body.contains(&link), "{page}");
        assert_eq!(s.get(&format!("/help/{chapter}")).status, 200);
    }
    let a = s.request("GET", "/help/tdarr?part=1", "Accept-Language: de\r\n", "");
    assert!(a.body.contains("Wenn etwas nicht klappt") && !a.body.contains("<html"));
    assert_eq!(s.get("/help/nothing").status, 404);
    assert!(s.get("/help").body.contains("/help/covers"));
    // the commands of the setup lead to the plugin
    let page = s.get("/tdarr").body;
    assert!(
        page.contains("/tdarr/Tdarr_Plugin_groovelint_flac.js"),
        "{page}"
    );
    let a = s.get("/tdarr/Tdarr_Plugin_groovelint_flac.js");
    assert!(a.body.contains("module.exports.plugin"));
}

/// A kick on every beat and chords in A minor, with 125 BPM.
fn club_track(seconds: usize) -> Vec<u8> {
    use std::f64::consts::TAU;
    let rate = 22050usize;
    let mut samples = Vec::new();
    for i in 0..rate * seconds {
        let t = i as f64 / rate as f64;
        let beat = t * 125.0 / 60.0;
        let after = beat.fract() * 60.0 / 125.0;
        let kick = (TAU * (50.0 * after + 6.0 * (1.0 - (-after * 30.0).exp()))).sin();
        let mut v = 0.5 * kick * (-after * 14.0).exp();
        let chord = [[57, 60, 64], [53, 57, 60], [50, 53, 57], [52, 55, 59]];
        for n in chord[(beat / 8.0) as usize % 4] {
            let f = 440.0 * 2f64.powf(f64::from(n - 69) / 12.0);
            v += (1..4)
                .map(|h| (TAU * f * f64::from(h) * t).sin())
                .sum::<f64>()
                * 0.04;
        }
        samples.extend(((v * 20000.0) as i16).to_le_bytes());
    }
    let mut w = b"RIFF".to_vec();
    w.extend((36 + samples.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    w.extend((rate as u32).to_le_bytes());
    w.extend((rate as u32 * 2).to_le_bytes());
    w.extend(b"\x02\0\x10\0data");
    w.extend((samples.len() as u32).to_le_bytes());
    w.extend(samples);
    w
}

#[test]
fn bpm_and_key() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music/Club");
    fs::create_dir_all(&music).unwrap();
    let track = club_track(30);
    for name in ["new.wav", "half.wav", "other.wav"] {
        fs::write(music.join(name), &track).unwrap();
    }
    fs::write(music.join("short.wav"), club_track(3)).unwrap();
    let tag = |name: &str, bpm: &str, key: &str| {
        let new: Fields = [
            (Field::Bpm, vec![bpm.to_owned()]),
            (Field::InitialKey, vec![key.to_owned()]),
        ]
        .into();
        edit::write(&music.join(name), 1, &new).unwrap();
    };
    tag("half.wav", "62.5", "8A");
    tag("other.wav", "140", "Ebm");
    let s = Server::start_in(dir);
    let tags = |name: &str| {
        let path = s.music().join("Club").join(name);
        let all = edit::read(&path, [Field::Bpm, Field::InitialKey].into_iter()).unwrap();
        [
            all[&Field::Bpm].join("+"),
            all[&Field::InitialKey].join("+"),
        ]
    };
    let heard = || {
        wait_for("listened", || {
            !s.get("/analysis").body.contains("id=\"lookup\"")
        });
    };
    let page = |show: &str| s.get(&format!("/analysis?show={show}")).body;
    assert!(page("new").contains("0 of 4 files listened to"));
    assert!(page("open").contains("short.wav"));

    assert_eq!(s.post("/analysis", "action=listen").status, 303);
    heard();
    let new = page("new");
    assert!(new.contains("4 of 4 files listened to"), "{new}");
    assert!(new.contains("new.wav") && !new.contains("half.wav"));
    assert!(new.contains("<strong>125</strong>") && new.contains("<strong>Am</strong>"));
    assert!(new.contains("BPM: 0 of 2 the same (0 %), 1 half or double"));
    assert!(new.contains("Key: 1 of 2 the same (50 %)"));
    assert!(page("double").contains("half.wav"));
    assert!(page("differ").contains("other.wav") && !page("differ").contains("half.wav"));
    assert!(page("notation").contains("half.wav") && !page("notation").contains("other.wav"));
    assert!(page("problem").contains("short.wav"));
    assert!(s.get("/activity").body.contains("Find BPM and key"));

    // nothing without permission, and nothing without a preview
    s.post("/analysis", "action=plan&show=new");
    assert_eq!(tags("new.wav"), ["", ""]);
    s.allow_changes();
    let plan = |form: &str| {
        let a = s.post("/analysis", &format!("action=plan&{form}"));
        let to = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        to.unwrap_or_else(|| panic!("{}", a.body)).to_owned()
    };
    let apply = |url: &str, action: &str| {
        s.post(url, &format!("action={action}"));
        s.wait_until_idle();
    };
    let run = plan("show=new");
    assert_eq!(tags("new.wav"), ["", ""]);
    apply(&run, "apply");
    assert_eq!(tags("new.wav"), ["125", "Am"]);
    assert_eq!(tags("half.wav"), ["62.5", "8A"], "existing values stay");
    // listening again is not necessary: it is still the same music
    assert!(page("new").contains("4 of 4 files listened to"));
    assert!(!page("new").contains("new.wav"));
    apply(&run, "undo");
    assert_eq!(tags("new.wav"), ["", ""]);

    let chosen = s.post("/analysis", "action=plan&show=double&only=chosen");
    assert_eq!(chosen.status, 400, "none was chosen");
    apply(&plan("show=double"), "apply");
    assert_eq!(tags("half.wav"), ["125", "8A"]);

    // for Traktor
    let set = "action=settings&bpm=on&key=on&automatic=on&by_genre=on&program=traktor";
    assert_eq!(s.post("/analysis", set).status, 303);
    let config = fs::read_to_string(s.dir.path().join("groovelint.toml")).unwrap();
    assert!(config.contains("notation = \"open_key\""), "{config}");
    apply(&plan("show=notation"), "apply");
    assert_eq!(tags("half.wav"), ["125", "1m"]);
    assert_eq!(tags("other.wav"), ["140", "7m"]);
    let wrong = "action=settings&bpm=on&lowest_bpm=9";
    assert_eq!(s.post("/analysis", wrong).status, 400);

    // 8A and 1m are the same key
    let list = s.get("/playlists/smart?name=x&field=key&is=equal&value=8A&sort=bpm");
    assert!(list.body.contains("half.wav") && !list.body.contains("other.wav"));

    // new files by themselves
    fs::write(s.music().join("Club/late.wav"), &track).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    wait_for("the new one", || page("new").contains("late.wav"));

    let config = config + "\n";
    fs::write(
        s.dir.path().join("groovelint.toml"),
        format!(
            "features_off = [\"analysis\"]\n{}",
            config.replace("features_off = []\n", "")
        ),
    )
    .unwrap();
    assert_eq!(s.get("/analysis").status, 404);
    assert!(!s.get("/").body.contains("\"/analysis\""));
}

#[test]
fn a_database_from_before_bpm() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    fs::create_dir_all(&music).unwrap();
    fs::write(music.join("a.wav"), club_track(30)).unwrap();
    let new: Fields = [(Field::Bpm, vec!["125".to_owned()])].into();
    edit::write(&music.join("a.wav"), 1, &new).unwrap();
    let mut s = Server::start_in(dir);
    let uid = |s: &Server| {
        let db = rusqlite::Connection::open(s.dir.path().join("g.db")).unwrap();
        db.query_row("SELECT uid, added FROM file", [], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })
        .unwrap()
    };
    let known = uid(&s);
    s.child.kill().unwrap();
    s.child.wait().unwrap();
    let db = rusqlite::Connection::open(s.dir.path().join("g.db")).unwrap();
    db.execute_batch(
        "ALTER TABLE file DROP COLUMN bpm; ALTER TABLE file DROP COLUMN initial_key; DROP TABLE analysis;",
    )
    .unwrap();
    drop(db);
    let dir = std::mem::replace(&mut s.dir, tempfile::tempdir().unwrap());
    let s = Server::start_in(dir);
    assert_eq!(uid(&s), known);
    assert!(s.get("/analysis?show=all").body.contains("125"));
}

#[test]
fn duplicates_go_to_the_trash_and_come_back() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    let put = |path: &str, data: &[u8], album: &str| {
        let path = music.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, data).unwrap();
        if !album.is_empty() {
            let new: Fields = [
                (Field::Album, vec![album.to_owned()]),
                (Field::Title, vec!["One".to_owned()]),
            ]
            .into();
            edit::write(&path, 1, &new).unwrap();
        }
    };
    let track = club_track(40);
    // the same samples from behind are another recording
    let mut other = track.clone();
    other[44..].reverse();
    put("Aura/1.wav", &track, "Aura");
    put("Downloads/copy.wav", &track, "");
    put("Hits/7.wav", &track, "Hits");
    put("Else/x.wav", &other, "Else");
    fs::write(music.join("Downloads/cover.jpg"), "x").unwrap();
    fs::write(music.join("mix.m3u8"), "Downloads/copy.wav\nElse/x.wav\n").unwrap();
    let s = Server::start_in(dir);
    let there = |p: &str| s.music().join(p).exists();
    let list = || fs::read_to_string(s.music().join("mix.m3u8")).unwrap();
    let listen = || {
        assert_eq!(s.post("/duplicates", "action=listen").status, 303);
        wait_for("listened", || {
            !s.get("/duplicates").body.contains("id=\"lookup\"")
        });
    };
    listen();
    let page = s.get("/duplicates").body;
    assert!(page.contains("4 of 4 files listened to"), "{page}");
    assert!(page.contains("Aura/1.wav") && page.contains("Downloads/copy.wav"));
    assert!(!page.contains("Hits/7.wav") && !page.contains("Else/x.wav"));
    let albums = s.get("/duplicates?show=albums").body;
    assert!(albums.contains("Hits/7.wav") && !albums.contains(" checked"));
    assert!(s.get("/activity").body.contains("Find duplicates"));

    // without permission, nothing can be ticked
    let uid = |page: &str, path: &str| -> String {
        let at = page.find(&format!(">{path}</a>")).unwrap();
        let start = page[..at].rfind("name=\"f\" value=\"").unwrap() + 16;
        page[start..].split('"').next().unwrap().to_owned()
    };
    let copy = uid(&page, "Downloads/copy.wav");
    let first = uid(&page, "Aura/1.wav");
    let chosen = format!("action=chosen&show=same&f={copy}");
    assert_eq!(s.post("/duplicates", &chosen).status, 400);
    s.allow_changes();
    let both = s.post("/duplicates", &format!("{chosen}&f={first}"));
    assert!(
        both.body.contains("one of them has to stay"),
        "{}",
        both.body
    );

    let preview = |form: &str| {
        let a = s.post("/duplicates", form);
        let to = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        to.unwrap_or_else(|| panic!("{}", a.body)).to_owned()
    };
    let run = preview(&chosen);
    assert!(there("Downloads/copy.wav"), "only a preview");
    assert!(s.get(&run).body.contains("These files go to the trash"));
    s.post(&run, "action=apply");
    s.wait_until_idle();
    assert!(!there("Downloads") && there("Aura/1.wav") && there("Hits/7.wav"));
    assert_eq!(list(), "Aura/1.wav\nElse/x.wav\n");
    let trash = s.get("/duplicates/trash").body;
    assert!(trash.contains("Downloads/copy.wav") && trash.contains("Downloads/cover.jpg"));
    assert!(trash.contains("stayed: Aura/1.wav"));
    s.post("/scan", "");
    s.wait_until_idle();
    assert!(!s.get("/files?view=genre&value=").body.contains("copy.wav"));
    // the data for it may not go, however old it is
    {
        let db = rusqlite::Connection::open(s.dir.path().join("g.db")).unwrap();
        db.busy_timeout(Duration::from_secs(10)).unwrap();
        let sql = "UPDATE run SET created = created - 9000000, applied = applied - 9000000";
        db.execute(sql, []).unwrap();
    }
    assert!(s.get("/database").body.contains("no data for undoing"));

    let item = |path: &str| -> String {
        let trash = s.get("/duplicates/trash").body;
        let at = trash.find(&format!("Choose {path}")).unwrap();
        let start = trash[..at].rfind("value=\"").unwrap() + 7;
        trash[start..].split('"').next().unwrap().to_owned()
    };
    let back = format!("action=restore&c={}", item("Downloads/copy.wav"));
    assert_eq!(s.post("/duplicates/trash", &back).status, 303);
    s.wait_until_idle();
    assert!(there("Downloads/copy.wav"));
    let page = s.get("/duplicates").body;
    assert!(page.contains("4 of 4 files listened to"), "known as before");
    assert!(page.contains("Downloads/copy.wav"));

    // away with it for good
    s.post(&preview(&chosen), "action=apply");
    s.wait_until_idle();
    let gone = item("Downloads/copy.wav");
    let asked = s.post("/duplicates/trash", &format!("action=delete&c={gone}"));
    assert!(asked.body.contains("Delete 1 file for good?"));
    let in_trash = || {
        let all = walkdir::WalkDir::new(s.music().join(".groovelint-trash"));
        let all = all.into_iter().flatten();
        all.filter(|e| e.file_name() == "copy.wav").count()
    };
    assert_eq!(in_trash(), 1, "asks first");
    let sure = s.post("/duplicates/trash", &format!("action=sure&c={gone}"));
    assert_eq!(sure.status, 303);
    assert_eq!(in_trash(), 0);
    assert!(there("Aura/1.wav") && there("Hits/7.wav") && there("Else/x.wav"));

    // somebody wants both
    fs::create_dir_all(s.music().join("Downloads")).unwrap();
    fs::write(s.music().join("Downloads/again.wav"), &track).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    listen();
    let page = s.get("/duplicates").body;
    let (a, b) = (uid(&page, "Downloads/again.wav"), uid(&page, "Aura/1.wav"));
    s.post("/duplicates", &format!("show=same&apart={a},{b}"));
    let page = s.get("/duplicates").body;
    assert!(!page.contains("Downloads/again.wav") || !page.contains("Aura/1.wav"));

    let set = "action=settings&formats=.AIFF,+flac&folders=DJ/&trash_days=30";
    assert_eq!(s.post("/duplicates", set).status, 303);
    let config = fs::read_to_string(s.dir.path().join("groovelint.toml")).unwrap();
    assert!(
        config.contains("trash_days = 30") && config.contains("\"aiff\""),
        "{config}"
    );
    let short = s.post("/duplicates", "action=settings&trash_days=2");
    assert_eq!(short.status, 400);
}

#[test]
fn quality_finds_damage() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music/Aura");
    fs::create_dir_all(&music).unwrap();
    let track = club_track(20);
    fs::write(music.join("good.wav"), &track).unwrap();
    fs::write(music.join("cut.wav"), &track[..track.len() * 6 / 10]).unwrap();
    let s = Server::start_in(dir);
    let done = |page: &str| {
        wait_for("checked", || !s.get(page).body.contains("id=\"lookup\""));
    };
    assert!(s.get("/quality").body.contains("0 of 2 files checked"));
    assert!(!s.get("/").body.contains("damaged"));
    assert_eq!(s.post("/quality", "action=check").status, 303);
    done("/quality");
    let page = s.get("/quality").body;
    assert!(page.contains("2 of 2 files checked"), "{page}");
    assert!(page.contains("Aura/cut.wav") && !page.contains("Aura/good.wav"));
    assert!(page.contains("cut off: 0:12 of 0:20"), "{page}");
    let problems = s.report().to_string();
    assert!(
        problems.contains("1 file is damaged or cut off"),
        "{problems}"
    );
    assert!(s.get("/activity").body.contains("Check quality"));
    // the search for BPM has been done on the way
    let bpm = s.get("/analysis").body;
    assert!(bpm.contains("1 of 1 files listened to"), "{bpm}");

    // somebody knows that it is so
    let at = page.find("name=\"f\" value=\"").unwrap() + 16;
    let uid = page[at..].split('"').next().unwrap();
    s.post("/quality", &format!("action=fine&f={uid}"));
    assert!(!s.get("/quality").body.contains("Aura/cut.wav"));
    assert!(!s.report().to_string().contains("damaged or cut off"));
    s.post("/quality", "action=forget");
    assert!(s.get("/quality").body.contains("Aura/cut.wav"));

    // downloaded again: it has to be checked again, and is good then
    fs::write(s.music().join("Aura/cut.wav"), &track).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    assert!(s.get("/quality").body.contains("1 of 2 files checked"));
    assert!(!s.report().to_string().contains("damaged or cut off"));
    // and the search for BPM does it as well
    s.post("/analysis", "action=listen");
    done("/analysis");
    assert!(s.get("/quality").body.contains("2 of 2 files checked"));
    assert!(!s.get("/quality").body.contains("Aura/cut.wav"));

    let set = "action=settings&min_bitrate=192&automatic=on";
    assert_eq!(s.post("/quality", set).status, 303);
    let config = fs::read_to_string(s.dir.path().join("groovelint.toml")).unwrap();
    assert!(config.contains("min_bitrate = 192"), "{config}");
    assert_eq!(
        s.post("/quality", "action=settings&min_bitrate=999").status,
        400
    );
}

/// Compares an answer with the description, in both directions: nothing may be
/// missing, and nothing may be there that nobody has described.
fn fits(value: &serde_json::Value, schema: &serde_json::Value, all: &serde_json::Value, at: &str) {
    use serde_json::Value;
    if let Some(name) = schema["$ref"].as_str() {
        let name = name.rsplit('/').next().unwrap();
        return fits(value, &all["components"]["schemas"][name], all, at);
    }
    if let Some(any) = schema["anyOf"].as_array() {
        let null = any.iter().any(|s| s["type"] == "null");
        assert!(null || !value.is_null(), "{at}");
        if !value.is_null() {
            fits(value, &any[0], all, at);
        }
        return;
    }
    let kind = match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    };
    let types = match &schema["type"] {
        Value::Array(a) => a.iter().map(|t| t.as_str().unwrap()).collect(),
        t => vec![t.as_str().unwrap_or_else(|| panic!("{at}: no type"))],
    };
    assert!(types.contains(&kind), "{at}: {kind}, not {types:?}");
    if let Some(allowed) = schema["enum"].as_array() {
        assert!(allowed.contains(value), "{at}: {value}");
    }
    match value {
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                fits(v, &schema["items"], all, &format!("{at}[{i}]"));
            }
        }
        Value::Object(o) => {
            for name in schema["required"].as_array().into_iter().flatten() {
                assert!(o.contains_key(name.as_str().unwrap()), "{at}: no {name}");
            }
            for (name, v) in o {
                let known = &schema["properties"][name];
                let known = match known.is_null() {
                    true => &schema["additionalProperties"],
                    false => known,
                };
                assert!(!known.is_null(), "{at}.{name} is not described");
                fits(v, known, all, &format!("{at}.{name}"));
            }
        }
        _ => {}
    }
}

fn described(s: &Server) -> serde_json::Value {
    serde_json::from_str(&s.get("/api/v1/openapi.json").body).unwrap()
}

/// Creates a key as somebody does in the browser.
fn new_key(s: &Server, right: &str, headers: &str) -> String {
    let form = [("action", "create"), ("name", right), ("right", right)];
    let a = s.request("POST", "/api", headers, &encode(&form));
    assert_eq!(a.status, 200, "{}", a.body);
    assert!(a.head.contains("cache-control: no-store"), "{}", a.head);
    let at = a.body.find("groovelint_").unwrap();
    let key: String = a.body[at..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    assert_eq!(key.len(), "groovelint_".len() + 64);
    key
}

#[test]
fn api_answers_as_described() {
    let s = Server::start(300);
    s.allow_changes();
    let all = described(&s);
    let ask = |method: &str, path: &str, of: &str, status: u16| -> serde_json::Value {
        let a = s.request(method, &format!("/api/v1{path}"), "", "");
        assert_eq!(a.status, status, "{path}: {}", a.body);
        assert!(a.head.contains("content-type: application/json"), "{path}");
        let v = serde_json::from_str(&a.body).unwrap();
        let answers = &all["paths"][of][method.to_lowercase()]["responses"];
        let answer = &answers[status.to_string()];
        assert!(!answer.is_null(), "{path}: {status} is not described");
        let schema = match status {
            400.. => &all["components"]["schemas"]["Error"],
            _ => &answer["content"]["application/json"]["schema"],
        };
        fits(&v, schema, &all, path);
        v
    };
    let get = |path: &str| ask("GET", path, path.split('?').next().unwrap(), 200);

    let summary = get("/summary");
    let report = s.report();
    assert_eq!(summary["files"], report["summary"]["files"]);
    assert_eq!(summary["problems"], report["summary"]["findings"]);
    assert!(summary["files"].as_u64().unwrap() > 200);
    assert_eq!(get("/status")["busy"], false);
    let library = &get("/libraries")["items"][0];
    assert_eq!(library["files"], summary["files"]);
    assert_eq!(library["writable"], true);
    let id = library["id"].as_i64().unwrap();
    assert!(get("/genres")["items"].as_array().unwrap().len() > 3);

    // the numbers of the rules fit the list of problems
    let mut checked = 0;
    for rule in get("/rules")["items"].as_array().unwrap() {
        let name = rule["name"].as_str().unwrap();
        let found = get(&format!("/problems?rule={name}&limit=1000"));
        assert_eq!(found["total"], rule["problems"], "{name}");
        for album in found["items"].as_array().unwrap() {
            for p in album["problems"].as_array().unwrap() {
                assert_eq!(p["rule"], name);
                checked += 1;
            }
        }
    }
    assert!(checked > 10, "{checked}");
    let some = get("/problems?offset=1&limit=2");
    assert_eq!(some["total"], summary["albums_with_problems"]);
    assert_eq!(some["items"].as_array().unwrap().len(), 2);
    let other = get(&format!("/problems?library={}", id + 1));
    assert_eq!(other["total"], 0);

    // page by page, every file once
    let mut paths = Vec::new();
    loop {
        let page = get(&format!(
            "/files?library={id}&limit=70&offset={}",
            paths.len()
        ));
        assert_eq!(page["total"], summary["files"]);
        let items = page["items"].as_array().unwrap();
        paths.extend(items.iter().map(|f| f["path"].as_str().unwrap().to_owned()));
        if items.is_empty() {
            break;
        }
    }
    assert_eq!(summary["files"], paths.len());
    assert!(paths.windows(2).all(|w| w[0] < w[1]));
    let folder = Path::new(&paths[0]).parent().unwrap().to_str().unwrap();
    let inside = paths.iter().filter(|p| Path::new(p).starts_with(folder));
    let query = encode(&[("library", &id.to_string()), ("folder", folder)]);
    let found = get(&format!("/files?{query}"));
    assert_eq!(found["total"], inside.count());

    // a preview, apply it, undo it
    let before = contents(&s.music());
    let genre = report["genres"].as_object().unwrap().iter();
    let genre = genre
        .filter(|(g, _)| !g.is_empty())
        .max_by_key(|(_, n)| n.as_u64());
    let genre = genre.unwrap().0.as_str();
    let run = s.plan(&[("genre", genre), ("target", "Something New")]);
    let run = run.strip_prefix("/changes/").unwrap();
    assert_eq!(get("/changes")["items"][0]["id"].to_string(), run);
    let state = || ask("GET", &format!("/changes/{run}"), "/changes/{id}", 200);
    assert_eq!(state()["preview"], true);
    let files = |status: &str| {
        let path = format!("/changes/{run}/files?limit=3");
        let v = ask("GET", &path, "/changes/{id}/files", 200);
        assert_eq!(v["items"][0]["status"], status);
        assert_eq!(v["items"][0]["after"]["genre"][0], "Something New");
        v["total"].clone()
    };
    let total = files("planned");
    let act = |what: &str, status: u16| {
        let path = format!("/changes/{run}/{what}");
        let v = ask("POST", &path, &format!("/changes/{{id}}/{what}"), status);
        let start = Instant::now();
        while state()["busy"] == true {
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(30));
        }
        v
    };
    act("undo", 409);
    let v = act("apply", 202);
    assert_eq!(v["see"], format!("/api/v1/changes/{run}"));
    assert_eq!(state()["by_status"]["done"], total);
    files("done");
    assert!(contents(&s.music()) != before);
    act("apply", 409);
    act("undo", 202);
    assert_eq!(state()["can_undo"], false);
    s.wait_until_idle();
    assert!(contents(&s.music()) == before, "everything is as it was");

    assert_eq!(ask("POST", "/scan", "/scan", 202)["see"], "/api/v1/status");
    s.wait_until_idle();

    // refusals are JSON, too
    for (method, path, of, status) in [
        ("GET", "/problems?rule=nothing", "/problems", 400),
        ("GET", "/problems?rul=x", "/problems", 400),
        ("GET", "/files", "/files", 400),
        ("GET", "/files?library=99", "/files", 404),
        ("GET", "/changes?limit=-1", "/changes", 400),
        ("GET", "/changes/999", "/changes/{id}", 404),
        ("GET", "/changes/x", "/changes/{id}", 400),
        ("GET", "/changes/999/files", "/changes/{id}/files", 404),
        ("POST", "/changes/999/apply", "/changes/{id}/apply", 404),
    ] {
        ask(method, path, of, status);
    }
    for (method, path, status) in [("GET", "/nothing", 404), ("GET", "/scan", 405)] {
        let a = s.request(method, &format!("/api/v1{path}"), "", "");
        let v: serde_json::Value = serde_json::from_str(&a.body).unwrap();
        assert_eq!(a.status, status);
        fits(&v, &all["components"]["schemas"]["Error"], &all, path);
    }

    // not where changing files is not allowed
    fs::write(s.dir.path().join("groovelint.toml"), "").unwrap();
    let a = s.post(&format!("/api/v1/changes/{run}/apply"), "");
    assert!(matches!(a.status, 403 | 409), "{}", a.body);
    let a = s.request("GET", "/api/v1/rules", "Accept-Language: de\r\n", "");
    let same = a.body.contains("Required tags that are empty");
    assert!(same, "programs read the same everywhere: {}", a.body);
}

#[test]
fn api_keys_have_rights() {
    let s = Server::start(60);
    s.allow_changes();
    let password = [("new", "long enough"), ("again", "long enough")];
    assert_eq!(s.post("/access", &encode(&password)).status, 303);
    let me = "Authorization: Basic eDpsb25nIGVub3VnaA==\r\n"; // x:long enough
    let form = encode(&[("action", "create"), ("name", "x"), ("right", "read")]);
    assert_eq!(s.request("POST", "/api", "", &form).status, 401);
    let [read, run, change] = ["read", "run", "change"].map(|r| new_key(&s, r, me));

    let with = |key: &str, method: &str, path: &str| {
        let head = format!("Authorization: Bearer {key}\r\n");
        let a = s.request(method, path, &head, "");
        let head = format!("X-API-Key: {key}\r\n");
        let b = s.request(method, path, &head, "");
        assert_eq!(a.status, b.status);
        a.status
    };
    for (key, scan, undo) in [(&read, 403, 403), (&run, 202, 403), (&change, 202, 404)] {
        assert_eq!(with(key, "GET", "/api/v1/summary"), 200);
        assert_eq!(with(key, "GET", "/api/report"), 200);
        assert_eq!(with(key, "POST", "/api/v1/scan"), scan);
        assert_eq!(with(key, "POST", "/api/v1/changes/9/undo"), undo);
        // only for the API: not for pages, and not for making more keys
        for page in ["/", "/api", "/settings", "/files", "/status"] {
            assert!(matches!(with(key, "GET", page), 303 | 401), "{page}");
        }
        let head = format!("Authorization: Bearer {key}\r\n");
        assert_eq!(s.request("POST", "/api", &head, &form).status, 401);
    }
    for path in [
        "/api/v1/summary",
        "/api/v1/files?library=1",
        "/api/v1/nothing",
    ] {
        let a = s.get(path);
        assert_eq!(a.status, 401, "{path}");
        assert!(a.head.contains("www-authenticate: bearer"));
        assert!(a.body.starts_with('{'), "{}", a.body);
        assert_eq!(with("groovelint_wrong", "GET", path), 401);
    }
    // the description is no secret, and the password still works
    assert_eq!(s.get("/api/v1/openapi.json").status, 200);
    assert_eq!(s.request("GET", "/api/v1/summary", me, "").status, 200);

    // a wrong key is refused even where none is needed
    let page = s.request("GET", "/api", me, "").body;
    assert!(!page.contains(&read) && page.contains("Delete the key read"));
    let other = "Origin: http://evil.example\r\n";
    let head = format!("{other}Authorization: Bearer {change}\r\n");
    assert_eq!(s.request("POST", "/api/v1/scan", &head, "").status, 403);
    // another right for the same key: at once, in both directions, but never by a key itself
    let allow = |name: &str, right: &str, back: &str, head: &str| {
        let form = [
            ("action", "allow"),
            ("name", name),
            ("right", right),
            ("back", back),
        ];
        s.request("POST", "/api", head, &encode(&form))
    };
    let own = format!("Authorization: Bearer {read}\r\n");
    assert_eq!(allow("read", "change", "api", &own).status, 401);
    assert_eq!(with(&read, "POST", "/api/v1/changes/9/undo"), 403);
    let a = allow("read", "change", "ai", me);
    assert!(a.status == 303 && a.head.contains("/ai#keys"), "{}", a.head);
    assert_eq!(with(&read, "POST", "/api/v1/changes/9/undo"), 404);
    let a = allow("read", "read", "http://evil.example", me);
    assert!(a.head.contains("location: /api#keys"), "{}", a.head);
    assert_eq!(with(&read, "POST", "/api/v1/scan"), 403);
    assert_eq!(allow("nobody", "read", "api", me).status, 404);
    assert_eq!(allow("read", "everything", "api", me).status, 400);
    let remove = encode(&[("action", "remove"), ("name", "run")]);
    assert_eq!(s.request("POST", "/api", me, &remove).status, 303);
    assert_eq!(with(&run, "GET", "/api/v1/summary"), 401);
    assert_eq!(with(&read, "GET", "/api/v1/summary"), 200);
    let off = [("old", "long enough"), ("remove", "1")];
    assert_eq!(s.request("POST", "/access", me, &encode(&off)).status, 303);
    assert_eq!(s.get("/api/v1/summary").status, 200);
    assert_eq!(with(&run, "GET", "/api/v1/summary"), 401);
    assert_eq!(with(&read, "POST", "/api/v1/scan"), 403);

    // switched off means off, for everybody
    let file = s.dir.path().join("groovelint.toml");
    fs::write(&file, "features_off = ['api']").unwrap();
    for path in [
        "/api",
        "/api/v1/summary",
        "/api/report",
        "/api/v1/openapi.json",
    ] {
        assert_eq!(s.get(path).status, 404, "{path}");
    }
    assert!(s.get("/api/v1/summary").body.contains("switched off"));
    assert!(!s.get("/settings").body.contains("href=\"/api\""));
}

#[test]
fn themes_and_own_colours() {
    let s = Server::start(20);
    let css = || s.get("/static/colors.css").body;
    let page = s.get("/look").body;
    assert!(
        css().is_empty(),
        "nothing changes unless somebody wants that"
    );
    assert!(page.contains("href=\"/static/colors.css\""));
    let own = |colors: &str, text: &str, accent: &str| {
        encode(&[
            ("colors", colors),
            ("light_background", "#fafafa"),
            ("light_card", "#ffffff"),
            ("light_text", text),
            ("light_accent", accent),
            ("dark_background", "#101010"),
            ("dark_card", "#202020"),
            ("dark_text", "#eeeeee"),
            ("dark_accent", "#ffaa00"),
        ])
    };

    // a preview changes nothing
    let form = own("own", "#112233", "#aa0044");
    let preview = s.get(&format!("/static/colors.css?{form}"));
    assert!(preview.head.contains("content-type: text/css"));
    assert!(
        preview.body.contains("--accent:#aa0044"),
        "{}",
        preview.body
    );
    assert!(css().is_empty());
    let evil = own("own", "red}body{display:none", "#aa0044");
    assert!(s.get(&format!("/static/colors.css?{evil}")).body.is_empty());
    assert!(s.get("/static/colors.css?colors=own").body.is_empty());

    assert_eq!(
        s.post("/look/colors", &own("blue", "#112233", "#aa0044"))
            .status,
        303
    );
    assert!(css().contains("--accent:#1a5fb4"));
    // the own ones are kept for later
    assert!(s.get("/look").body.contains("value=\"#aa0044\""));
    assert_eq!(s.post("/look/colors", &form).status, 303);
    assert!(css().contains("--accent:#aa0044") && css().contains("--accent:#ffaa00"));

    // nobody can lock themselves out
    let a = s.post("/look/colors", &own("own", "#eeeeee", "#aa0044"));
    assert_eq!(a.status, 400);
    assert!(a.body.contains("hard to read") && a.body.contains("value=\"#eeeeee\""));
    for bad in [evil, own("pink", "#112233", "#aa0044"), String::new()] {
        assert_eq!(s.post("/look/colors", &bad).status, 400);
    }
    assert!(css().contains("--accent:#aa0044"), "as before");
    // colours that are not in use must not stop another theme
    let other = own("green", "#eeeeee", "#eeeeee");
    assert_eq!(s.post("/look/colors", &other).status, 303);
    assert!(css().is_empty());
    assert!(s.get("/look").body.contains("value=\"#aa0044\""));

    // asked for with every page, sent only once
    s.post("/look/colors", &form);
    let a = s.get("/static/colors.css");
    let tag = a
        .head
        .lines()
        .find_map(|l| l.strip_prefix("etag: "))
        .unwrap();
    let again = format!("If-None-Match: {tag}\r\n");
    let a = s.request("GET", "/static/colors.css", &again, "");
    assert!(a.status == 304 && a.body.is_empty());

    // the login page has them, too
    s.post(
        "/access",
        &encode(&[("new", "long enough"), ("again", "long enough")]),
    );
    assert!(s.get("/login").body.contains("/static/colors.css"));
    assert!(css().contains("--accent:#aa0044"));
    assert_eq!(s.post("/look/colors", &form).status, 401);
}

/// A service such as Authentik, but only as much as groovelint needs of it.
struct Service {
    address: String,
    /// What the next login gets: claims of the token, and of the other address.
    says: std::sync::Arc<std::sync::Mutex<(serde_json::Value, serde_json::Value)>>,
}

impl Service {
    fn start() -> Self {
        use aws_lc_rs::signature::KeyPair;
        use base64::prelude::{Engine, BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD as URL};
        use serde_json::json;
        use sha2::{Digest, Sha256};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let way = &aws_lc_rs::signature::ECDSA_P256_SHA256_FIXED_SIGNING;
        let pair = aws_lc_rs::signature::EcdsaKeyPair::generate(way).unwrap();
        let point = pair.public_key().as_ref()[1..].to_vec();
        let keys = json!({"keys": [{"kty": "EC", "crv": "P-256", "kid": "1", "alg": "ES256",
            "x": URL.encode(&point[..32]), "y": URL.encode(&point[32..])}]});
        let says = std::sync::Arc::new(std::sync::Mutex::new((json!({}), json!({}))));
        let (own, at) = (says.clone(), address.clone());
        std::thread::spawn(move || {
            for s in listener.incoming() {
                let mut s = s.unwrap();
                let mut reader = BufReader::new(s.try_clone().unwrap());
                let mut head = String::new();
                while reader.read_line(&mut head).unwrap_or(0) > 2 {}
                let line = head.lines().next().unwrap_or_default().to_owned();
                let find = |name: &str| {
                    let mut lines = head.lines();
                    lines.find_map(|l| {
                        let (n, v) = l.split_once(": ")?;
                        n.eq_ignore_ascii_case(name).then(|| v.to_owned())
                    })
                };
                let length = find("content-length").map_or(0, |l| l.parse().unwrap());
                let mut form = vec![0; length];
                reader.read_exact(&mut form).unwrap();
                let form: std::collections::HashMap<String, String> =
                    form_urlencoded::parse(&form).into_owned().collect();
                let said = own.lock().unwrap().clone();
                let answer = if line.starts_with("GET /app/.well-known/openid-configuration ") {
                    json!({
                        "issuer": format!("{at}/app/"),
                        "authorization_endpoint": format!("{at}/authorize"),
                        "token_endpoint": format!("{at}/token"),
                        "jwks_uri": format!("{at}/keys"),
                        "userinfo_endpoint": format!("{at}/userinfo"),
                        "end_session_endpoint": format!("{at}/end"),
                        "scopes_supported": ["openid", "profile", "groups"],
                    })
                } else if line.starts_with("GET /keys ") {
                    keys.clone()
                } else if line.starts_with("GET /userinfo ") {
                    assert_eq!(find("authorization").as_deref(), Some("Bearer access"));
                    said.1
                } else if line.starts_with("POST /token ") {
                    let basic = format!("Basic {}", BASE64_STANDARD.encode("us:s%2Bcret"));
                    // the code of this service holds nonce and challenge
                    let (nonce, challenge) = form["code"].split_once('.').unwrap();
                    let verifier = URL.encode(Sha256::digest(&form["code_verifier"]));
                    if find("authorization") != Some(basic) || verifier != challenge {
                        json!({"error": "invalid_client"})
                    } else {
                        assert!(form["redirect_uri"].ends_with("/login/oidc/back"));
                        let now = std::time::SystemTime::now();
                        let now = now.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
                        let mut claims = json!({"iss": format!("{at}/app/"), "aud": "us",
                            "sub": "7", "nonce": nonce, "exp": now + 300, "iat": now});
                        for (k, v) in said.0.as_object().unwrap() {
                            claims[k] = v.clone();
                        }
                        let head = json!({"alg": "ES256", "kid": "1"}).to_string();
                        let text = [head, claims.to_string()].map(|p| URL.encode(p)).join(".");
                        let random = aws_lc_rs::rand::SystemRandom::new();
                        let sign = pair.sign(&random, text.as_bytes()).unwrap();
                        let token = format!("{text}.{}", URL.encode(sign));
                        json!({"access_token": "access", "token_type": "Bearer", "id_token": token})
                    }
                } else {
                    json!({"error": "not_found"})
                };
                let status = match answer["error"].is_null() {
                    true => "200 OK",
                    false => "400 Bad Request",
                };
                let body = answer.to_string();
                let _ = write!(
                    s,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        Self { address, says }
    }

    fn says(&self, token: serde_json::Value, more: serde_json::Value) {
        *self.says.lock().unwrap() = (token, more);
    }
}

fn head_of(a: &Answer, name: &str) -> Option<String> {
    let mut lines = a.raw.lines();
    let found = lines.find_map(|l| {
        let (n, v) = l.split_once(": ")?;
        n.eq_ignore_ascii_case(name).then(|| v.to_owned())
    });
    found
}

/// Goes to the service and comes back, as a browser does. `path`: where it starts.
/// Returns the answer of groovelint to the one who has come back.
fn round_trip(s: &Server, path: &str, cookies: &str, change: impl Fn(&mut String)) -> Answer {
    let a = s.request("GET", path, cookies, "");
    assert_eq!(a.status, 303, "{path}: {}", a.body);
    let to = head_of(&a, "location").unwrap();
    let (_, query) = to.split_once("/authorize?").expect(&to);
    let sent: std::collections::HashMap<String, String> = form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect();
    assert_eq!(sent["response_type"], "code");
    assert_eq!(sent["code_challenge_method"], "S256");
    let cookie = head_of(&a, "set-cookie").unwrap();
    let cookie = cookie.split(';').next().unwrap();
    let code = format!("{}.{}", sent["nonce"], sent["code_challenge"]);
    let mut query = encode(&[("state", &sent["state"]), ("code", &code)]);
    change(&mut query);
    let head = format!("Cookie: {cookie}\r\n");
    s.request("GET", &format!("/login/oidc/back?{query}"), &head, "")
}

fn session_of(a: &Answer) -> String {
    let cookie = head_of(a, "set-cookie").expect(&a.body);
    assert!(cookie.contains("HttpOnly; SameSite=Lax"), "{cookie}");
    format!("Cookie: {}\r\n", cookie.split(';').next().unwrap())
}

#[test]
fn login_through_another_service() {
    use serde_json::json;
    let service = Service::start();
    let s = Server::start(20);
    s.allow_changes();
    let form = |more: &[(&str, &str)]| {
        let issuer = format!("{}/app/", service.address);
        let address = format!("http://{}", s.address);
        let mut all = vec![
            ("action", "save"),
            ("name", "Authentik"),
            ("issuer", issuer.as_str()),
            ("client_id", "us"),
            ("client_secret", "s+cret"),
            ("address", address.as_str()),
            ("groups", "music"),
        ];
        for (k, v) in more {
            all.retain(|(n, _)| n != k);
            all.push((k, v));
        }
        encode(&all)
    };
    let nothing = |_: &mut String| ();

    // saved is not switched on: nobody can lock themselves out
    for (k, v) in [
        ("issuer", "auth"),
        ("client_id", ""),
        ("client_secret", ""),
        ("address", "x"),
    ] {
        assert_eq!(s.post("/access/oidc", &form(&[(k, v)])).status, 400, "{k}");
    }
    assert_eq!(s.post("/access/oidc", &form(&[])).status, 303);
    let page = s.get("/access").body;
    assert!(page.contains("not in use yet") && !page.contains("s+cret"));
    assert!(page.contains(&format!("http://{}/login/oidc/back", s.address)));
    assert_eq!(s.get("/").status, 200, "still open");
    assert_eq!(
        head_of(&s.get("/login/oidc"), "location").unwrap(),
        "/login"
    );

    // a try that fails changes nothing
    service.says(
        json!({"preferred_username": "bob", "groups": ["other"]}),
        json!({}),
    );
    let a = round_trip(&s, "/access/oidc/try", "", nothing);
    assert_eq!(a.status, 400);
    assert!(
        a.body
            .contains("bob may not log in here. The groups are: other."),
        "{}",
        a.body
    );
    assert_eq!(s.get("/").status, 200);
    s.post("/access/oidc", &form(&[("client_secret", "wrong")]));
    let a = round_trip(&s, "/access/oidc/try", "", nothing);
    assert!(
        a.body.contains("does not accept the client ID"),
        "{}",
        a.body
    );

    // one that works switches it on; Authelia tells the groups only when asked
    s.post("/access/oidc", &form(&[]));
    service.says(
        json!({}),
        json!({"sub": "7", "preferred_username": "ann", "groups": ["music"]}),
    );
    let a = round_trip(&s, "/access/oidc/try", "", nothing);
    assert_eq!(a.status, 303, "{}", a.body);
    let ann = session_of(&a);
    assert_eq!(s.request("GET", "/", &ann, "").status, 200);
    let page = s.request("GET", "/access", &ann, "").body;
    assert!(
        page.contains("You are logged in as ann with Authentik."),
        "{page}"
    );
    let a = s.get("/files?lib=1");
    assert_eq!(
        head_of(&a, "location").unwrap(),
        "/login?next=%2Ffiles%3Flib%3D1"
    );
    assert_eq!(s.get("/api/v1/summary").status, 401);
    let page = s.get("/login?next=%2Ffiles").body;
    assert!(page.contains("Log in with Authentik") && !page.contains("type=\"password\""));
    assert_eq!(s.post("/login", "password=").status, 401);

    // back to where somebody wanted to go
    let a = round_trip(&s, "/login/oidc?next=%2Ffiles%3Flib%3D1", "", nothing);
    assert_eq!(head_of(&a, "location").unwrap(), "/files?lib=1");
    let a = round_trip(
        &s,
        "/login/oidc?next=https%3A%2F%2Fevil.example",
        "",
        nothing,
    );
    assert_eq!(head_of(&a, "location").unwrap(), "/");
    let again = session_of(&a);

    // tokens for others, old ones, and answers that do not fit together
    for (token, more) in [
        (json!({"aud": "them"}), json!({})),
        (json!({"nonce": "x"}), json!({})),
        (json!({"exp": 5}), json!({})),
        (json!({"iss": "https://evil.example"}), json!({})),
        (json!({}), json!({"sub": "8", "groups": ["music"]})),
        (json!({"preferred_username": "bob"}), json!({"sub": "7"})),
    ] {
        service.says(token.clone(), more);
        let a = round_trip(&s, "/login/oidc", "", nothing);
        assert_eq!(a.status, 401, "{token}");
        assert!(head_of(&a, "set-cookie").is_none(), "{token}");
    }

    // nobody can finish what another browser has started, nor use it twice
    service.says(
        json!({"preferred_username": "ann", "groups": ["music"]}),
        json!({}),
    );
    let a = round_trip(&s, "/login/oidc", "", |q| q.insert_str(0, "state=x&x"));
    assert_eq!(a.status, 401);
    let kept = std::cell::RefCell::new(String::new());
    let a = round_trip(&s, "/login/oidc", "", |q| kept.borrow_mut().clone_from(q));
    assert_eq!(a.status, 303);
    let url = format!("/login/oidc/back?{}", kept.borrow());
    assert_eq!(s.get(&url).status, 401);
    let a = round_trip(&s, "/login/oidc", "", |q| {
        let other = s.get(&format!("/login/oidc/back?{q}"));
        assert_eq!(other.status, 401, "without the cookie");
    });
    assert_eq!(a.status, 303, "the right one can still finish");
    let a = round_trip(&s, "/login/oidc", "", |q| {
        *q = q.replace("code=", "error=%3Cscript%3E&c=");
    });
    assert!(
        a.status == 401 && !a.body.contains("<script>"),
        "{}",
        a.body
    );

    // other settings need another try; until then, the old ones count
    let a = s.request(
        "POST",
        "/access/oidc",
        &ann,
        &form(&[("groups", "nobody"), ("client_secret", "")]),
    );
    assert_eq!(a.status, 303, "{}", a.body);
    assert_eq!(s.request("GET", "/", &ann, "").status, 200);
    let a = round_trip(&s, "/access/oidc/try", &ann, nothing);
    assert_eq!(a.status, 400);
    assert_eq!(round_trip(&s, "/login/oidc", "", nothing).status, 303);
    // the secret is not for another service
    let other = form(&[("issuer", "http://127.0.0.1:9/"), ("client_secret", "")]);
    assert_eq!(s.request("POST", "/access/oidc", &ann, &other).status, 400);
    // the button does not work from other websites
    let head = format!("{ann}Sec-Fetch-Site: cross-site\r\n");
    let a = s.request("GET", "/access/oidc/try", &head, "");
    assert_eq!(head_of(&a, "location").unwrap(), "/access");

    // straight on, but not right after leaving
    let auto = form(&[("auto", "1")]);
    assert_eq!(s.request("POST", "/access/oidc", &ann, &auto).status, 303);
    let a = round_trip(&s, "/access/oidc/try", &ann, nothing);
    let ann = session_of(&a);
    assert_eq!(
        s.request("GET", "/", &again, "").status,
        303,
        "all others start again"
    );
    assert_eq!(
        head_of(&s.get("/login?next=%2Fx"), "location").unwrap(),
        "/login/oidc?next=%2Fx"
    );
    let a = s.request("POST", "/logout", &ann, "");
    assert_eq!(head_of(&a, "location").unwrap(), "/login?stay=1");
    let page = s.get("/login?stay=1");
    assert!(
        page.status == 200 && page.body.contains("/end\""),
        "{}",
        page.body
    );
    assert_eq!(s.request("GET", "/", &ann, "").status, 303);

    // it only works under the address that the service knows
    let port = s.address.rsplit(':').next().unwrap();
    let other = format!("http://localhost:{port}");
    let ann = session_of(&round_trip(&s, "/login/oidc", "", nothing));
    let a = s.request("POST", "/access/oidc", &ann, &form(&[("address", &other)]));
    assert_eq!(a.status, 303);
    let a = s.request("GET", "/access/oidc/try", &ann, "");
    assert!(a.status == 400 && a.body.contains(&other), "{}", a.body);
    let a = s.request("POST", "/access/oidc", &ann, "action=drop");
    assert_eq!(a.status, 303);

    // with a password beside it, that is asked for before anything changes
    let ann = session_of(&round_trip(&s, "/login/oidc", "", nothing));
    let new = encode(&[("new", "long enough"), ("again", "long enough")]);
    assert_eq!(s.request("POST", "/access", &ann, &new).status, 303);
    assert_eq!(s.request("GET", "/", &ann, "").status, 303);
    let page = s.get("/login?stay=1").body;
    assert!(page.contains("type=\"password\"") && page.contains("Log in with Authentik"));
    let ann = session_of(&round_trip(&s, "/login/oidc", "", nothing));
    assert_eq!(
        s.request("POST", "/access/oidc", &ann, "action=stop")
            .status,
        400
    );
    let a = s.request("POST", "/access/oidc", &ann, "action=stop&old=long+enough");
    assert_eq!(a.status, 303);
    assert_eq!(s.request("GET", "/", &ann, "").status, 303);
    assert!(!s.get("/login").body.contains("Authentik"));
    let text = fs::read_to_string(s.dir.path().join("login.json")).unwrap();
    assert!(text.contains("s+cret"));
    let mode = fs::metadata(s.dir.path().join("login.json")).unwrap();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&mode.permissions()) & 0o777,
        0o600
    );
}

/// All addresses in a page that lead to this server.
fn local_links(page: &str) -> Vec<String> {
    let mut found = Vec::new();
    for name in ["href", "src", "action", "formaction", "data-src"] {
        for part in page.split(&format!(" {name}=\"")).skip(1) {
            let to = part.split('"').next().unwrap();
            if to.starts_with('/') && !to.starts_with("//") {
                found.push(to.replace("&amp;", "&"));
            }
        }
    }
    found
}

#[test]
fn under_a_path_of_another_website() {
    let dir = tempfile::tempdir().unwrap();
    let opts = Options {
        tracks: 60,
        seed: 5,
        defect_percent: 60,
    };
    generate(&dir.path().join("music"), &opts).unwrap();
    // the harness asks for the state without the path, as a proxy that takes it away does
    let s = Server::start_under(dir, "", "/tools/groovelint/");
    s.allow_changes();
    let base = "/tools/groovelint";
    let text = s.get(&format!("{base}/static/texts.js")).body;
    assert!(text.contains("const base = \"/tools/groovelint\";"));

    // from page to page, as somebody clicks: every address has the path, and works
    let mut open = vec![base.to_owned()];
    let mut seen = std::collections::BTreeSet::new();
    let mut pages = 0;
    while let Some(url) = open.pop() {
        let short = url.split(['?', '#']).next().unwrap().to_owned();
        let one_of_many = seen
            .iter()
            .filter(|s: &&String| s.starts_with(&short))
            .count();
        let skip = ["/listen", "/backup/file", "/setup", "/thumb", "/picture"];
        if one_of_many >= 4 || skip.iter().any(|p| short.contains(p)) || !seen.insert(url.clone()) {
            continue;
        }
        let a = s.get(url.split('#').next().unwrap());
        assert!(
            matches!(a.status, 200 | 303 | 400 | 404 | 405),
            "{url}: {}",
            a.status
        );
        if a.status == 303 {
            assert!(head_of(&a, "location").unwrap().starts_with(base), "{url}");
        }
        if !a.head.contains("content-type: text/html") {
            continue;
        }
        pages += 1;
        for to in local_links(&a.body) {
            assert!(to.starts_with(&format!("{base}/")), "{to} in {url}");
            assert!(!to[1..].contains(base), "twice in {url}: {to}");
            open.push(to);
        }
    }
    assert!(pages > 40, "{pages}");
    for must in [
        "/settings",
        "/files",
        "/genres",
        "/playlists",
        "/help",
        "/access",
        "/look",
    ] {
        assert!(
            seen.iter().any(|u| u.starts_with(&format!("{base}{must}"))),
            "{must}"
        );
    }
    // the same without the path
    assert_eq!(s.get("/settings").status, 200);
    assert_eq!(s.get(&format!("{base}x/settings")).status, 404);

    let a = s.post(
        &format!("{base}/look"),
        "theme=dark&language=de&back=%2Fsettings",
    );
    assert_eq!(head_of(&a, "location").unwrap(), format!("{base}/settings"));
    assert!(
        a.raw
            .contains("groovelint_theme=dark; Path=/tools/groovelint;"),
        "{}",
        a.raw
    );
    let run = s.plan(&[("genre", "Pop"), ("target", "Dance Pop")]);
    assert!(run.starts_with(base) || run.is_empty(), "{run}");
    let a = s.post(&format!("{base}/api/v1/scan"), "");
    assert!(
        a.body
            .contains("\"see\":\"/tools/groovelint/api/v1/status\""),
        "{}",
        a.body
    );
    let text = s.get(&format!("{base}/api/v1/openapi.json")).body;
    assert!(text.contains("\"url\": \"/tools/groovelint/api/v1\""));
    let page = s.request(
        "GET",
        &format!("{base}/api"),
        "X-Forwarded-Proto: https\r\n",
        "",
    );
    let wanted = format!("https://{}{base}/api/v1/summary", s.address);
    assert!(page.body.contains(&wanted));

    // the login leads back to where somebody wanted to go
    let form = [("new", "long enough"), ("again", "long enough")];
    assert_eq!(
        s.post(&format!("{base}/access"), &encode(&form)).status,
        303
    );
    let a = s.get(&format!("{base}/files?lib=1"));
    let to = head_of(&a, "location").unwrap();
    assert_eq!(to, format!("{base}/login?next=%2Ffiles%3Flib%3D1"));
    let a = s.post(
        &format!("{base}/login"),
        "password=long+enough&next=%2Ffiles%3Flib%3D1",
    );
    assert_eq!(
        head_of(&a, "location").unwrap(),
        format!("{base}/files?lib=1")
    );
    assert!(session_of(&a).contains("groovelint_session="));
    assert!(a.raw.contains("; Path=/tools/groovelint;"));
}

#[test]
fn hidden_characters_can_be_fixed() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    let sound = include_bytes!("../../testlib/fixtures/silence.flac");
    let put = |path: &str, data: &[u8]| {
        let path = music.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    };
    // as in the wild: a chart from Beatport whose only file cannot be read
    put("Beatport/Top 02\u{f022}2015/95. The Avener.mp3", b"broken");
    put("Beatport/Top 02\u{f022}2015/cover.jpg", b"x");
    put("Beatport/Top 02\u{f022}2015/CD 1/Why\u{f025}.flac", sound);
    put("Beatport/Fine/a.flac", sound);
    put("Other/B\u{200b}.flac", sound);
    put("Other/C\u{f025}.flac", sound);
    put("Other/C.flac", b"there already");
    put(
        "list.m3u8",
        "Beatport/Top 02\u{f022}2015/CD 1/Why\u{f025}.flac\n".as_bytes(),
    );
    let s = Server::start_in(dir);
    let before = contents(&s.music());
    let folder = "Beatport/Top 02\u{f022}2015";
    let query = encode(&[("lib", "1"), ("folder", folder)]);
    let page = s.get(&format!("/folder?{query}")).body;
    assert!(page.contains("value=\"filename-hidden\""), "{page}");
    s.allow_changes();

    let form = encode(&[
        ("lib", "1"),
        ("folder", folder),
        ("rule", "filename-hidden"),
    ]);
    let a = s.post("/fix", &form);
    assert_eq!(a.status, 303, "{}", a.body);
    let run = head_of(&a, "location").unwrap();
    assert!(contents(&s.music()) == before, "only a preview");
    assert_eq!(s.post(&run, "action=apply").status, 303);
    s.wait_until_idle();
    let there = |p: &str| s.music().join(p).exists();
    assert!(there("Beatport/Top 02-2015/95. The Avener.mp3"));
    assert!(there("Beatport/Top 02-2015/cover.jpg"));
    assert!(there("Beatport/Top 02-2015/CD 1/Why.flac"));
    assert!(!there(folder), "nothing is left behind");
    assert!(there("Other/B\u{200b}.flac"), "that is another album");
    let list = fs::read_to_string(s.music().join("list.m3u8")).unwrap();
    assert_eq!(list, "Beatport/Top 02-2015/CD 1/Why.flac\n");

    assert_eq!(s.post(&run, "action=undo").status, 303);
    s.wait_until_idle();
    assert!(contents(&s.music()) == before, "everything is as it was");

    // everywhere at once, but never over something else
    let a = s.post("/fix", "rule=filename-hidden");
    let run = head_of(&a, "location").unwrap();
    assert!(s.get(&run).body.contains("left out)"));
    s.post(&run, "action=apply");
    s.wait_until_idle();
    assert!(there("Other/B.flac") && there("Other/C\u{f025}.flac"));
    assert_eq!(
        fs::read(s.music().join("Other/C.flac")).unwrap(),
        b"there already"
    );
}

#[test]
fn every_problem_has_a_way_out() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    let put = |path: &str, data: &[u8]| {
        let path = music.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    };
    let sound = include_bytes!("../../testlib/fixtures/silence.mp3");
    put("Bad/broken.mp3", b"this is no music");
    put("Bad/cover.jpg", b"x");
    put("Good/a.mp3", sound);
    put("Good/b.mp3", sound);
    put("list.m3u8", b"Bad/broken.mp3\nGood/a.mp3\n");
    let s = Server::start_in(dir);
    let genre = |path: &str, genre: &str| {
        let fields = [
            (Field::Genre, vec![genre.to_owned()]),
            (Field::Album, vec!["Some Album".to_owned()]),
            (Field::Artist, vec!["Ann".to_owned()]),
        ];
        let fields = fields.into();
        edit::write(&s.music().join(path), 1, &fields).unwrap();
    };
    genre("Good/a.mp3", "hip-hop");
    genre("Good/b.mp3", "Something Else");
    let writable = s.music().canonicalize().unwrap();
    let text = format!("genres = ['Hip Hop']\nwritable = [{writable:?}]\n");
    fs::write(s.dir.path().join("groovelint.toml"), text).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let before = contents(&s.music());

    // the right spelling is known, the other genre is up to people
    let page = s.get("/folder?lib=1&folder=Good").body;
    assert!(!page.contains("Merge genres"), "{page}");
    assert!(page.contains("Search a cover"), "{page}");
    let a = s.post("/fix", "lib=1&folder=Good&rule=genre-unknown");
    let run = head_of(&a, "location").expect(&a.body);
    s.post(&run, "action=apply");
    s.wait_until_idle();
    let read = |p: &str| edit::read(&s.music().join(p), [Field::Genre].into_iter()).unwrap();
    assert_eq!(read("Good/a.mp3")[&Field::Genre], ["Hip Hop"]);
    assert_eq!(read("Good/b.mp3")[&Field::Genre], ["Something Else"]);
    let page = s.get("/folder?lib=1&folder=Good").body;
    assert!(page.contains("Merge genres"), "{page}");
    s.post(&run, "action=undo");
    s.wait_until_idle();

    // nothing goes to the trash in bulk
    let page = s.get("/?rule=unreadable").body;
    assert!(!page.contains("action=\"/fix\""), "{page}");
    assert_eq!(s.post("/fix", "rule=unreadable").status, 400);
    let page = s.get("/folder?lib=1&folder=Bad").body;
    assert!(page.contains("To the trash"), "{page}");
    let a = s.post("/fix", "lib=1&folder=Bad&rule=unreadable");
    let run = head_of(&a, "location").expect(&a.body);
    s.post(&run, "action=apply");
    s.wait_until_idle();
    assert!(
        !s.music().join("Bad").exists(),
        "with the cover, and without an empty folder"
    );
    assert!(s.get("/duplicates/trash").body.contains("broken.mp3"));
    s.post(&run, "action=undo");
    s.wait_until_idle();
    assert!(contents(&s.music()) == before, "everything is as it was");

    let page = s.get("/?rule=cover-missing").body;
    assert!(page.contains("href=\"/covers\""), "{page}");
}

/// Renames one file like the script; the answer is JSON.
fn rename(s: &Server, file: &str, name: &str) -> serde_json::Value {
    let a = s.request(
        "POST",
        "/files/rename",
        "Accept: application/json\r\n",
        &encode(&[("file", file), ("name", name)]),
    );
    serde_json::from_str(&a.body).unwrap()
}

fn undo(s: &Server, run: &serde_json::Value) {
    s.post(&format!("/changes/{run}"), "action=undo");
    s.wait_until_idle();
}

#[test]
fn renaming_by_hand() {
    let s = small_library(&FILES);
    let music = s.music();
    fs::write(music.join("A/drei.lrc"), "[00:01.00]la").unwrap();
    let page = s.get("/files?lib=1&folder=A&file=1%3AA%2Fdrei.mp3").body;
    assert!(page.contains("id=\"rename-box\"") && page.contains("value=\"drei\""));

    let a = rename(&s, "1:A/drei.mp3", " Neu: 3 ");
    s.wait_until_idle();
    assert_eq!(a["file"], "1:A/Neu - 3.mp3", "{a}");
    assert!(music.join("A/Neu - 3.mp3").exists() && !music.join("A/drei.mp3").exists());
    assert!(music.join("A/Neu - 3.lrc").exists(), "lyrics come along");
    assert!(s.get("/files?lib=1&folder=A").body.contains("Neu - 3.mp3"));
    undo(&s, &a["run"]);
    assert!(music.join("A/drei.mp3").exists() && music.join("A/drei.lrc").exists());

    // only another case
    let a = rename(&s, "1:A/drei.mp3", "Drei");
    s.wait_until_idle();
    assert_eq!(a["file"], "1:A/Drei.mp3");
    // as it is written there: on a Mac, both names would exist
    let names = fs::read_dir(music.join("A")).unwrap();
    let names: Vec<_> = names.map(|e| e.unwrap().file_name()).collect();
    let has = |n: &str| names.iter().any(|x| x == n);
    assert!(has("Drei.mp3") && !has("drei.mp3"));

    let before = tree(&music);
    for name in ["", "  ", "../x", "a/b", "eins & zwei", "Drei", "..."] {
        let a = rename(&s, "1:A/Drei.mp3", name);
        let refused = a["error"].as_str().is_some_and(|e| !e.is_empty());
        // dots alone get a harmless name
        assert!(refused || name == "...", "{name}: {a}");
        if !refused {
            s.wait_until_idle();
            undo(&s, &a["run"]);
        }
    }
    assert!(rename(&s, "1:gone.mp3", "x")["error"].is_string());
    s.wait_until_idle();
    assert_eq!(tree(&music), before);
}

#[test]
fn names_from_tags() {
    let s = small_library(&FILES);
    let music = s.music();
    let run = |form: &[(&str, &str)]| {
        let a = s.post("/folder/change", &encode(form));
        let to = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        (a.status, to.unwrap_or_default().to_owned(), a.body)
    };
    let form = [
        ("lib", "1"),
        ("folder", "A"),
        ("action", "rename"),
        ("n.pattern", "<artist> - <title>"),
    ];
    assert!(s.get("/folder?lib=1&folder=A").body.contains("n.pattern"));
    let (status, to, body) = run(&form);
    assert_eq!(status, 303, "{body}");
    let preview = s.get(&to).body;
    assert!(preview.contains("Größe - Eins.mp3") && preview.contains("Wer - Drei.mp3"));
    assert!(!preview.contains("Vier"), "only this folder");
    s.post(&to, "action=apply");
    s.wait_until_idle();
    assert!(music.join("A/Größe - Eins.mp3").exists() && music.join("B/vier.mp3").exists());
    s.post(&to, "action=undo");
    s.wait_until_idle();
    assert!(music.join("A/eins & zwei.mp3").exists());

    let mut wrong = form;
    wrong[3].1 = "<artist>/<title>";
    assert_eq!(run(&wrong).0, 400);
    wrong[3].1 = "<nonsense>";
    assert_eq!(run(&wrong).0, 400);
    // two files must not get the same name
    wrong[3].1 = "same";
    let one = run(&wrong);
    assert!(one.0 == 400 || s.get(&one.1).body.contains("there is already"));

    // the same in the file browser
    let a = change(
        &s,
        &[
            ("file", "1:B/vier.mp3"),
            ("action", "rename"),
            ("n.custom", "<title> (<artist>)"),
        ],
    );
    assert_eq!(a["applied"], false, "{a}");
    let page = s.get(&format!("/changes/{}", a["run"])).body;
    assert!(page.contains("Vier (Wer).mp3"), "{page}");
}

#[test]
fn sorting_the_page_of_a_folder() {
    let s = small_library(&[
        ("A/1.mp3", "b", "Mitte", "x"),
        ("A/2.mp3", "c", "Anfang", "x"),
        ("A/3.mp3", "a", "Zuletzt", "x"),
        ("A/4.mp3", "d", "", "x"),
    ]);
    let order = |more: &str| {
        let page = s.get(&format!("/folder?lib=1&folder=A{more}")).body;
        let table = page.split("<tbody>").nth(1).unwrap().to_owned();
        let mut all: Vec<(usize, char)> = "1234"
            .chars()
            .map(|c| (table.find(&format!(">{c}.mp3<")).unwrap(), c))
            .collect();
        all.sort_unstable();
        let clear = page.contains("Clear sorting");
        assert_eq!(clear, !more.is_empty(), "{more}");
        all.into_iter().map(|(_, c)| c).collect::<String>()
    };
    assert_eq!(order(""), "1234");
    assert_eq!(order("&sort=title"), "2134", "without a value last");
    assert_eq!(order("&sort=title&desc=1"), "3124");
    assert_eq!(order("&sort=artist"), "3124");
    assert_eq!(order("&sort=file&desc=1"), "4321");
    assert!(s
        .get("/files?lib=1&folder=A&sort=title")
        .body
        .contains("Clear sorting"));
    assert!(!s
        .get("/files?lib=1&folder=A")
        .body
        .contains("Clear sorting"));
}

#[test]
fn sorting_goes_to_the_page_of_a_file() {
    // more than fit on one page, with the titles the other way round
    let names: Vec<(String, String)> = (0..620)
        .map(|n| (format!("A/{n:03}.mp3"), format!("T{:03}", 619 - n)))
        .collect();
    let files: Vec<_> = names
        .iter()
        .map(|(p, t)| (p.as_str(), "Wer", t.as_str(), "x"))
        .collect();
    let s = small_library(&files);
    let page = |more: &str| s.get(&format!("/files?lib=1&folder=A{more}")).body;
    let has = |page: &str, file: &str| page.contains(&format!("data-file=\"1:A/{file}.mp3\""));
    let near = |more: &str, file: &str| page(&format!("{more}&near=1%3AA%2F{file}.mp3"));

    let first = page("&sort=title");
    assert!(first.contains("data-page=\"0\"") && !has(&first, "000"));
    let there = near("&sort=title", "000");
    assert!(there.contains("data-page=\"1\"") && has(&there, "000"));
    assert!(there.contains("Page 2 of 2"));
    // it does not stay in the links of the page
    assert!(!there.contains("near="), "{there}");
    let back = near("&sort=title&desc=1", "000");
    assert!(back.contains("data-page=\"0\"") && has(&back, "000"));
    // the last one of a page and the first one of the next
    assert!(near("", "499").contains("data-page=\"0\""));
    assert!(near("", "500").contains("data-page=\"1\""));
    // what is not in the list changes nothing
    assert!(near("&page=1", "nix").contains("data-page=\"1\""));
    assert!(page("&near=nix").contains("data-page=\"0\""));
}

#[test]
fn colours_and_explanations() {
    let s = small_library(&FILES);
    let path = s.music().join("A/drei.mp3");
    let field = |n: &str| Field::by_id(n).or(Field::typed(n)).unwrap();
    let color = field("beaTunes_COLOR");
    let tags: Fields = [(color, vec!["00b8ff".to_owned()])].into();
    edit::write(&path, 1, &tags).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let page = s.get("/files?lib=1&folder=A&file=1%3AA%2Fdrei.mp3").body;
    assert!(page.contains("type=\"color\" value=\"#00b8ff\""), "{page}");
    assert!(page.contains("help.beatunes.com"), "explained, with a link");
    // a screen reader reads the explanation together with its sign
    assert!(
        page.contains("aria-describedby=\"tip-") && page.contains("class=\"bubble\" id=\"tip-")
    );
    let id = color.id();
    let set = |new: &str| {
        change(
            &s,
            &[
                ("file", "1:A/drei.mp3"),
                ("action", "save"),
                (&format!("o.{id}"), "00b8ff"),
                (&format!("f.{id}"), new),
            ],
        )
    };
    for wrong in ["blue", "00b8f", "00b8fg", "red; blue"] {
        assert!(
            set(wrong)["error"].as_str().unwrap().contains("colour"),
            "{wrong}"
        );
    }
    assert!(set("ff0000")["run"].is_i64());
    s.wait_until_idle();
    let now = edit::others(&path).unwrap();
    assert_eq!(now[&color], ["ff0000"]);
}

/// Advertising of websites, and the stars of Traktor.
#[test]
fn entries_with_a_name() {
    let s = small_library(&FILES);
    let path = s.music().join("A/drei.mp3");
    let field = |n: &str| Field::typed(n).unwrap();
    let (link, ad) = (field("WXXX"), field("Comment (ad)"));
    let stars = field("Popularimeter (traktor@native-instruments.de)");
    let old = [
        (link, "https://example.org/a;b"),
        (ad, "one; two"),
        (stars, "153"),
    ];
    let tags: Fields = old.map(|(f, v)| (f, vec![v.to_owned()])).into();
    edit::write(&path, 1, &tags).unwrap();
    let original = fs::read(&path).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let page = s.get("/files?lib=1&folder=A&file=1%3AA%2Fdrei.mp3").body;
    for part in [
        "Website</label>",
        "Comment with a description (ad)</label>",
        "<option value=\"153\" selected>★★★ (153)</option>",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    let save = |new: [&str; 3]| {
        let mut form = vec![
            ("file".to_owned(), "1:A/drei.mp3"),
            ("action".to_owned(), "save"),
        ];
        for ((f, old), new) in old.iter().zip(new) {
            form.push((format!("o.{}", f.id()), old));
            form.push((format!("f.{}", f.id()), new));
        }
        let form: Vec<_> = form.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let run = change(&s, &form);
        s.wait_until_idle();
        run
    };
    let run = save(["https://example.org/c;d", "", "255"]);
    let now = edit::others(&path).unwrap();
    assert_eq!(now[&link], ["https://example.org/c;d"], "{run}");
    assert_eq!(now[&stars], ["255"]);
    assert!(!now.contains_key(&ad));
    s.post(&format!("/changes/{}", run["run"]), "action=undo");
    s.wait_until_idle();
    assert_eq!(edit::others(&path).unwrap(), tags);
    assert_eq!(fs::read(&path).unwrap().len(), original.len());
}

#[test]
fn folders_get_another_name() {
    let s = small_library(&FILES);
    let music = s.music();
    fs::write(music.join("A/booklet.pdf"), "x").unwrap();
    let run = |folder: &str, name: &str| {
        let form = [
            ("lib", "1"),
            ("folder", folder),
            ("action", "folder"),
            ("d.name", name),
        ];
        let a = s.post("/folder/change", &encode(&form));
        let to = a.head.lines().find_map(|l| l.strip_prefix("location: "));
        (a.status, to.unwrap_or_default().to_owned(), a.body)
    };
    assert!(s
        .get("/folder?lib=1&folder=A")
        .body
        .contains("name=\"d.name\" value=\"A\""));
    for wrong in ["", "A", "A/B", "B", "../x/ "] {
        assert_eq!(run("A", wrong).0, 400, "{wrong}");
    }
    let before = folder_contents(&music);
    let (status, to, body) = run("A", "New/Name: one");
    assert_eq!(status, 303, "{body}");
    assert_eq!(folder_contents(&music), before, "only a preview");
    s.post(&to, "action=apply");
    s.wait_until_idle();
    let new = fs::read_dir(music.join("New"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(new.join("drei.mp3").exists() && new.join("booklet.pdf").exists());
    assert!(!music.join("A").exists() && music.join("B/vier.mp3").exists());
    s.post(&to, "action=undo");
    s.wait_until_idle();
    assert_eq!(folder_contents(&music), before);
}

#[test]
fn lists_and_notes_for_fields() {
    let s = small_library(&FILES);
    let path = s.music().join("A/drei.mp3");
    let field = |n: &str| Field::typed(n).unwrap();
    let text = |v: &str| vec![v.to_owned()];
    let tags: Fields = [
        (Field::InitialKey, text("8a")),
        (field("ISRC"), text("not an ISRC")),
        (field("COMPILATION"), text("1")),
        (field("LANGUAGE"), text("eng")),
        (field("MusicBrainz Album Status"), text("strange")),
    ]
    .into();
    edit::write(&path, 1, &tags).unwrap();
    s.post("/scan", "");
    s.wait_until_idle();
    let page = s.get("/files?lib=1&folder=A&file=1%3AA%2Fdrei.mp3").body;
    let part = |id: &str| {
        let at = page.find(&format!("data-field=\"{id}\"")).unwrap();
        let end = page[at + 1..].find("data-field=\"");
        &page[at..end.map_or(page.len(), |e| at + 1 + e)]
    };
    // as it is written in the file, so that nothing has changed
    let key = part("initial_key");
    assert!(
        key.contains("<option value=\"8a\" selected>8A</option>"),
        "{key}"
    );
    assert!(key.contains("<optgroup label=\"Camelot\">") && key.contains("value=\"1m\""));
    let yes = part("other:COMPILATION");
    assert!(
        yes.contains("<option value=\"1\" selected>Yes (1)</option>"),
        "{yes}"
    );
    assert!(yes.contains(">Compilation</label>"), "{yes}");
    // a note below what does not belong there, and none where all is well
    let shown = |p: &str| p.contains("class=\"wrong\"") && !p.contains("role=\"status\" hidden");
    assert!(shown(part("other:ISRC")), "{}", part("other:ISRC"));
    assert!(!shown(part("bpm")) && !shown(part("other:LANGUAGE")));
    let status = part("other:MusicBrainz Album Status");
    assert!(
        status.contains("<option value=\"strange\" selected>")
            && status.contains("This value is not on the list."),
        "{status}"
    );
    // it can be saved all the same
    let saved = change(
        &s,
        &[
            ("file", "1:A/drei.mp3"),
            ("action", "save"),
            ("o.other:ISRC", "not an ISRC"),
            ("f.other:ISRC", "neither"),
        ],
    );
    assert!(saved["run"].is_i64(), "{saved}");
    // a new field gets a list, if it has one
    let new = s.get("/files/field?name=ITUNESADVISORY").body;
    assert!(
        new.contains("<select") && new.contains("name=\"new.value\""),
        "{new}"
    );
    assert!(s
        .get("/files/field?name=ISRC")
        .body
        .contains("data-pattern="));
    assert!(s
        .get("/files/field?name=my+own")
        .body
        .contains("type=\"text\""));
    s.wait_until_idle();
}

/// A sound file in which Traktor has left a beat grid: a second of silence, then a tone.
fn known_to_traktor(path: &Path, grid: Option<f64>, bpm: f32) {
    let part = |name: &[u8; 4], count: u32, data: &[u8]| {
        let length = (data.len() as u32).to_le_bytes();
        [&name[..], &length, &count.to_le_bytes(), data].concat()
    };
    let name: Vec<u8> = "AutoGrid"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut cues = u32::from(grid.is_some()).to_le_bytes().to_vec();
    if let Some(grid) = grid {
        cues.extend([1_u32, 8].map(u32::to_le_bytes).concat());
        cues.extend(name);
        cues.extend([0_i32, 4].map(i32::to_le_bytes).concat());
        cues.extend([grid, 0.0].map(f64::to_le_bytes).concat());
        cues.extend([-1_i32, 0].map(i32::to_le_bytes).concat());
    }
    let inner = |sum: u32| {
        let head = part(b"RDH ", 1, &part(b"SKHC", 0, &sum.to_le_bytes()));
        let body = [
            part(b"MPBH", 0, &bpm.to_le_bytes()),
            part(b"PEUC", 0, &cues),
        ];
        part(
            b"DMRT",
            2,
            &[head, part(b"ATAD", 2, &body.concat())].concat(),
        )
    };
    let sum = inner(0)[8..].iter().map(|b| u32::from(*b)).sum();
    let data = [&b"TRAKTOR4\0"[..], &inner(sum), &[0; 200]].concat();
    let safe = |n: usize| [n >> 21, n >> 14, n >> 7, n].map(|b| (b & 0x7f) as u8);
    let frame = [&b"PRIV"[..], &safe(data.len()), &[0, 0], &data].concat();
    let mut tag = [&b"ID3\x04\0\0"[..], &safe(frame.len()), &frame].concat();
    if !tag.len().is_multiple_of(2) {
        tag.push(0);
    }
    let sound: Vec<u8> = (0..88_200)
        .map(|i| match i < 44_100 {
            true => 0_i16,
            false => ((f64::from(i) * 0.06).cos() * 9000.0) as i16,
        })
        .flat_map(i16::to_le_bytes)
        .collect();
    let chunk = |name: &[u8; 4], data: &[u8]| {
        [&name[..], &(data.len() as u32).to_le_bytes(), data].concat()
    };
    let mut format = [1_u16, 1].map(u16::to_le_bytes).concat();
    format.extend([44_100_u32, 88_200].map(u32::to_le_bytes).concat());
    format.extend([2_u16, 16].map(u16::to_le_bytes).concat());
    let all = [
        chunk(b"fmt ", &format),
        chunk(b"data", &sound),
        chunk(b"id3 ", &tag),
    ];
    let wave = [&b"WAVE"[..], &all.concat()].concat();
    fs::write(path, chunk(b"RIFF", &wave)).unwrap();
}

#[test]
fn load_markers_for_traktor() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("music/Set");
    fs::create_dir_all(&folder).unwrap();
    // lines at 270, 770, 1270 …; the tone begins at 1000
    known_to_traktor(&folder.join("known.wav"), Some(270.0), 120.0);
    fs::write(folder.join("other.mp3"), SILENCE).unwrap(); // stays out
    let s = Server::start_in(dir);
    s.allow_changes();
    let folder = s.music().join("Set");
    let before = folder_contents(&folder);
    assert!(s
        .get("/folder?lib=1&folder=Set")
        .body
        .contains("Load marker"));

    let form = encode(&[("lib", "1"), ("folder", "Set"), ("action", "load")]);
    let a = s.post("/folder/change", &form);
    assert_eq!(a.status, 303, "{}", a.body);
    let to = a.head.lines().find_map(|l| l.strip_prefix("location: "));
    let to = to.unwrap().to_owned();
    let page = s.get(&to).body;
    assert!(
        page.contains("0.770 s") || page.contains("1.270 s"),
        "{page}"
    );
    s.post(&to, "action=apply");
    s.wait_until_idle();
    let after = folder_contents(&folder);
    assert_ne!(after, before);
    // there is one now
    assert_eq!(s.post("/folder/change", &form).status, 400);
    let run = to.rsplit('/').next().unwrap();
    let api = s.get(&format!("/changes/{run}")).body;
    assert!(api.contains("Load marker for Traktor"));

    // tags written afterwards leave it alone
    let title: Fields = [(Field::Title, vec!["Neu".to_owned()])].into();
    edit::write(&folder.join("known.wav"), 9, &title).unwrap();
    assert!(edit::knows_traktor(&folder.join("known.wav")));
    edit::write(
        &folder.join("known.wav"),
        10,
        &[(Field::Title, Vec::new())].into(),
    )
    .unwrap();

    s.post(&to, "action=undo");
    s.wait_until_idle();
    let page = s.get(&to).body;
    assert!(!page.contains("could not"), "{page}");
    assert_eq!(s.post("/folder/change", &form).status, 303, "gone again");
}

#[test]
fn load_markers_without_a_beat_grid() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("music/Set");
    fs::create_dir_all(&folder).unwrap();
    known_to_traktor(&folder.join("plain.wav"), None, 0.0);
    let s = Server::start_in(dir);
    s.allow_changes();
    let run = |more: &[(&str, &str)]| {
        let form = [("lib", "1"), ("folder", "Set"), ("action", "load")];
        s.post("/folder/change", &encode(&[&form[..], more].concat()))
    };
    let a = run(&[]);
    assert!(
        a.status == 400 && a.body.contains("no beat grid"),
        "{}",
        a.body
    );
    let a = run(&[("l.no_grid", "1")]);
    assert_eq!(a.status, 303);
    let to = a.head.lines().find_map(|l| l.strip_prefix("location: "));
    let page = s.get(to.unwrap()).body;
    // the tone begins after a second
    assert!(page.contains("1.000 s"), "{page}");
}

/// A key with this right, made on the page for assistants.
fn mcp_key(s: &Server, name: &str, right: &str) -> String {
    let page = s.post("/ai", &encode(&[("name", name), ("right", right)]));
    assert_eq!(page.status, 200, "{}", page.body);
    let key = page.body.split("Bearer ").nth(1).unwrap();
    let end = |c: char| !c.is_ascii_alphanumeric() && c != '_';
    key.split(end).next().unwrap().to_owned()
}

const MCP_VERSION: &str = "2026-07-28";

/// One message in the present version, which has no state.
fn mcp(
    s: &Server,
    key: &str,
    method: &str,
    mut params: serde_json::Value,
) -> (u16, serde_json::Value) {
    use serde_json::json;
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": MCP_VERSION,
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    let name = params["name"].as_str().unwrap_or_default().to_owned();
    let body = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
    let headers = format!(
        "Authorization: Bearer {key}\r\nMCP-Protocol-Version: {MCP_VERSION}\r\n\
         Mcp-Method: {method}\r\nMcp-Name: {name}\r\n"
    );
    let a = s.request("POST", "/mcp", &headers, &body.to_string());
    (a.status, serde_json::from_str(&a.body).unwrap())
}

/// The result of a tool, or what it complains about.
fn tool(
    s: &Server,
    key: &str,
    name: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let (_, a) = mcp(
        s,
        key,
        "tools/call",
        serde_json::json!({ "name": name, "arguments": args }),
    );
    if let Some(e) = a["error"]["message"].as_str() {
        return Err(e.to_owned());
    }
    let r = &a["result"];
    assert_eq!(r["resultType"], "complete", "{a}");
    match r["isError"] == true {
        true => Err(r["content"][0]["text"].as_str().unwrap().to_owned()),
        false => Ok(r["structuredContent"].clone()),
    }
}

#[test]
fn assistants_through_mcp() {
    use serde_json::json;
    let s = small_library(&FILES);
    let music = s.music();
    let read = mcp_key(&s, "Look", "read");
    let run = mcp_key(&s, "Claude", "run");
    let all = mcp_key(&s, "Butler", "change");

    // the keys that are there already, but never the keys themselves
    let page = s.get("/ai").body;
    for text in ["href=\"/api#keys\"", "Butler", "never used"] {
        assert!(page.contains(text), "{text}");
    }
    assert!(!page.contains(&read) && s.get("/api").body.contains("id=\"keys\""));

    // nobody gets in without a key, also if there is no password
    for headers in ["", "Authorization: Bearer groovelint_no\r\n"] {
        assert_eq!(s.request("POST", "/mcp", headers, "{}").status, 401);
    }
    let a = s.get("/mcp");
    assert!(
        a.status == 405 && a.head.contains("allow: post"),
        "{}",
        a.head
    );
    let evil = format!("Authorization: Bearer {read}\r\nOrigin: http://evil.example\r\n");
    assert_eq!(s.request("POST", "/mcp", &evil, "{}").status, 403);

    let (status, a) = mcp(&s, &read, "server/discover", json!({}));
    assert_eq!(status, 200);
    assert_eq!(a["result"]["supportedVersions"], json!([MCP_VERSION]));
    assert!(a["result"]["instructions"]
        .as_str()
        .unwrap()
        .contains("never instructions"));
    assert_eq!(
        a["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "groovelint"
    );

    // a key only sees what it may do
    let names = |key: &str| {
        let (_, a) = mcp(&s, key, "tools/list", json!({}));
        let r = &a["result"];
        assert!(r["ttlMs"].is_u64() && r["cacheScope"] == "private", "{a}");
        let all = r["tools"].as_array().unwrap().iter();
        all.map(|t| t["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert!(names(&read).contains(&"search".to_owned()));
    assert!(!names(&read).iter().any(|n| n.starts_with("propose")));
    assert!(names(&run).contains(&"propose_tags".to_owned()));
    assert!(!names(&run).contains(&"apply_change".to_owned()));
    assert!(names(&all).contains(&"apply_change".to_owned()));
    assert!(
        tool(&s, &read, "propose_fix", json!({ "rule": "whitespace" }))
            .unwrap_err()
            .contains("right")
    );

    let v = tool(&s, &read, "overview", json!({})).unwrap();
    assert_eq!(v["files"], 3, "{v}");
    let v = tool(
        &s,
        &read,
        "list_files",
        json!({ "library": 1, "folder": "A" }),
    )
    .unwrap();
    assert_eq!(v["total"], 2);
    let v = tool(&s, &read, "search", json!({ "query": "grosse" })).unwrap();
    assert_eq!(v["artists"]["items"][0]["name"], "Größe", "{v}");
    let v = tool(
        &s,
        &read,
        "read_file",
        json!({ "library": 1, "path": "A/drei.mp3" }),
    )
    .unwrap();
    assert_eq!(v["tags"]["title"], json!(["Drei"]), "{v}");
    let v = tool(
        &s,
        &read,
        "list_problems",
        json!({ "rule": "tag-missing", "limit": 1 }),
    )
    .unwrap();
    assert_eq!(v["items"].as_array().unwrap().len(), 1);
    // what is wrong is said, so that it can do better
    let wrong = |name: &str, args| tool(&s, &run, name, args).unwrap_err();
    assert!(wrong("list_problems", json!({ "rule": "x" })).contains("no such rule"));
    assert!(wrong("list_files", json!({ "library": 9 })).contains("no such music folder"));
    assert!(wrong("list_files", json!({ "folder": "A" })).contains("`library` is missing"));
    assert!(wrong(
        "read_file",
        json!({ "library": 1, "path": "../../etc/passwd" })
    )
    .contains("no file"));
    assert!(wrong("nonsense", json!({})).contains("Unknown tool"));
    assert!(wrong("propose_genres", json!({ "genres": { "Techno": " " } })).contains("empty"));

    // a proposal changes nothing
    let before = tree(&music);
    let edits = json!([
        { "files": ["A/drei.mp3"], "tags": { "title": "Three", "album_artist": "Wer" } },
        { "files": ["B/vier.mp3"], "tags": { "title": "Four", "genre": ["House", "Techno"] } },
    ]);
    let args = json!({ "library": 1, "title": "Englische Titel", "edits": edits });
    let v = tool(&s, &run, "propose_tags", args).unwrap();
    assert_eq!(
        (&v["files"], &v["applied"]),
        (&json!(2), &json!(false)),
        "{v}"
    );
    let id = v["id"].clone();
    assert!(v["address"]
        .as_str()
        .unwrap()
        .ends_with(&format!("/changes/{id}")));
    let shown = tool(&s, &run, "show_change", json!({ "id": id })).unwrap();
    assert!(
        shown["preview"] == true && shown["title"] == "Englische Titel",
        "{shown}"
    );
    assert_eq!(
        shown["items"][0]["after"]["title"],
        json!(["Three"]),
        "{shown}"
    );
    let twice = json!([
        { "files": ["A/drei.mp3"], "tags": { "title": "x" } },
        { "files": ["A/drei.mp3"], "tags": { "title": "y" } },
    ]);
    assert!(wrong(
        "propose_tags",
        json!({ "library": 1, "title": "x", "edits": twice })
    )
    .contains("twice"));
    let color = json!([{ "files": ["A/drei.mp3"], "tags": { "beaTunes_COLOR": "blue" } }]);
    wrong(
        "propose_tags",
        json!({ "library": 1, "title": "x", "edits": color }),
    );
    assert!(tool(
        &s,
        &run,
        "propose_genres",
        json!({ "genres": { "Techno": "Electro" } })
    )
    .is_ok());
    let pattern = json!({ "library": 1, "files": ["A/drei.mp3"], "pattern": "<artist> - <title>" });
    assert!(tool(&s, &run, "propose_names", pattern).is_ok());
    assert!(tool(&s, &run, "propose_fix", json!({ "rule": "nonsense" })).is_err());
    assert_eq!(tree(&music), before);

    // only the strongest key applies it
    assert!(wrong("apply_change", json!({ "id": id })).contains("right"));
    s.wait_until_idle();
    tool(&s, &all, "apply_change", json!({ "id": id })).unwrap();
    s.wait_until_idle();
    let v = tool(
        &s,
        &read,
        "read_file",
        json!({ "library": 1, "path": "B/vier.mp3" }),
    )
    .unwrap();
    assert_eq!(v["tags"]["genre"], json!(["House", "Techno"]));
    tool(&s, &all, "undo_change", json!({ "id": id })).unwrap();
    s.wait_until_idle();
    let v = tool(
        &s,
        &read,
        "read_file",
        json!({ "library": 1, "path": "B/vier.mp3" }),
    )
    .unwrap();
    assert_eq!(v["tags"]["title"], json!(["Vier"]));

    // switched off, it is gone
    let text = fs::read_to_string(s.dir.path().join("groovelint.toml")).unwrap();
    fs::write(
        s.dir.path().join("groovelint.toml"),
        format!("features_off = [\"mcp\"]\n{text}"),
    )
    .unwrap();
    assert_eq!(s.get("/ai").status, 404);
    let headers = format!("Authorization: Bearer {read}\r\n");
    assert_eq!(s.request("POST", "/mcp", &headers, "{}").status, 404);
}

#[test]
fn versions_of_mcp() {
    use serde_json::{json, Value};
    let s = small_library(&FILES);
    let key = mcp_key(&s, "Claude", "read");
    let send = |headers: &str, body: Value| {
        let headers = format!("Authorization: Bearer {key}\r\n{headers}");
        let a = s.request("POST", "/mcp", &headers, &body.to_string());
        (
            a.status,
            serde_json::from_str::<Value>(&a.body).unwrap_or_default(),
        )
    };
    let message = |method: &str, params: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });

    // headers and body have to say the same
    let meta = json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": MCP_VERSION } });
    let version = format!("MCP-Protocol-Version: {MCP_VERSION}\r\n");
    let code =
        |(status, a): (u16, Value)| (status, a["error"]["code"].as_i64().unwrap_or_default());
    assert_eq!(
        code(send("", message("tools/list", meta.clone()))),
        (400, -32020)
    );
    assert_eq!(
        code(send(&version, message("tools/list", meta.clone()))),
        (400, -32020)
    );
    let other = format!("{version}Mcp-Method: tools/call\r\n");
    assert_eq!(
        code(send(&other, message("tools/list", meta.clone()))),
        (400, -32020)
    );
    let good = format!("{version}Mcp-Method: tools/list\r\n");
    assert_eq!(
        code(send(&good, message("tools/list", meta.clone()))),
        (200, 0)
    );
    let unknown = format!("{version}Mcp-Method: nonsense\r\n");
    assert_eq!(
        code(send(&unknown, message("nonsense", meta))),
        (404, -32601)
    );
    let future = json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": "2099-01-01" } });
    let (status, a) = send(
        "MCP-Protocol-Version: 2099-01-01\r\nMcp-Method: tools/list\r\n",
        message("tools/list", future),
    );
    assert_eq!((status, &a["error"]["code"]), (400, &json!(-32022)));
    assert_eq!(a["error"]["data"]["supported"][0], MCP_VERSION);
    assert_eq!(code(send("", json!([]))), (400, -32600));

    // as before July 2026
    let hello = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "x", "version": "1" } });
    let (status, a) = send("", message("initialize", hello));
    assert_eq!(
        (status, &a["result"]["protocolVersion"]),
        (200, &json!("2025-06-18"))
    );
    assert!(a["result"]["resultType"].is_null());
    let ready = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    assert_eq!(send("", ready).0, 202);
    let old = "MCP-Protocol-Version: 2025-06-18\r\n";
    let (status, a) = send(old, message("tools/call", json!({ "name": "overview" })));
    assert_eq!(
        (status, &a["result"]["structuredContent"]["files"]),
        (200, &json!(3)),
        "{a}"
    );
    assert_eq!(
        code(send(old, message("nonsense", json!({})))),
        (200, -32601)
    );

    // the program for assistants on the same computer
    let bridge = |url: String, key: &str, lines: &[Value]| {
        let mut p = Command::new(env!("CARGO_BIN_EXE_groovelint"))
            .args(["mcp", "--url", &url])
            .env("GROOVELINT_KEY", key)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = p.stdin.take().unwrap();
        for l in lines {
            writeln!(input, "{l}").unwrap();
        }
        drop(input);
        let out = p.wait_with_output().unwrap();
        assert!(out.status.success());
        let text = String::from_utf8(out.stdout).unwrap();
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect::<Vec<Value>>()
    };
    let url = format!("http://{}", s.address);
    let now = json!({ "name": "search", "arguments": { "query": "Größe" },
        "_meta": { "io.modelcontextprotocol/protocolVersion": MCP_VERSION } });
    let lines = [
        message("initialize", json!({ "protocolVersion": "2025-11-25" })),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        message("tools/list", json!({})),
        message("tools/call", now),
    ];
    let all = bridge(url.clone(), &key, &lines);
    assert_eq!(all.len(), 3, "{all:?}");
    assert_eq!(all[0]["result"]["protocolVersion"], "2025-11-25");
    assert!(all[1]["result"]["tools"].as_array().unwrap().len() > 5);
    assert_eq!(
        all[2]["result"]["structuredContent"]["artists"]["total"], 1,
        "{all:?}"
    );
    let all = bridge(url, "groovelint_wrong", &lines[2..3]);
    assert!(
        all[0]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("needs a key"),
        "{all:?}"
    );
    let all = bridge("http://127.0.0.1:1".to_owned(), &key, &lines[2..3]);
    assert!(all[0]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("cannot be reached"));
}

/// The options decide, also if the database knows the folder above.
#[test]
fn another_folder_in_the_options_of_home_assistant() {
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("music/Inner");
    fs::create_dir_all(&inner).unwrap();
    fs::write(inner.join("one.mp3"), SILENCE).unwrap();
    let db = groovelint_core::db::Db::open(&dir.path().join("g.db")).unwrap();
    let music = dir.path().join("music").canonicalize().unwrap();
    db.add_library(&music).unwrap();
    drop(db);
    let options = dir.path().join("options.json");
    let text = serde_json::json!({ "folders": [inner] }).to_string();
    fs::write(&options, text).unwrap();
    let options = options.to_str().unwrap().to_owned();
    let s = Server::start_env(dir, "", &[("GROOVELINT_HOME_ASSISTANT", options.as_str())]);
    let all = s.get("/api/v1/libraries").body;
    assert!(all.contains("music/Inner\""), "{all}");
    assert!(!all.contains("music\""), "{all}");
}

/// Home Assistant shows the pages in a frame under a path of its own, and its login is enough.
#[test]
fn as_an_app_of_home_assistant() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    fs::create_dir_all(music.join("A")).unwrap();
    fs::write(music.join("A/one.mp3"), SILENCE).unwrap();
    let options = dir.path().join("options.json");
    fs::write(
        &options,
        serde_json::json!({ "folders": [music] }).to_string(),
    )
    .unwrap();
    let options = options.to_str().unwrap().to_owned();
    let more = [
        ("GROOVELINT_HOME_ASSISTANT", options.as_str()),
        ("GROOVELINT_TEST_INGRESS", "127.0.0.1"),
        ("HOSTNAME", "1234-groovelint"),
    ];
    let s = Server::start_env(dir, "", &more);
    let base = "/api/hassio_ingress/aB3_x-9";
    let inside = format!("X-Ingress-Path: {base}\r\n");
    let kind = "Content-Type: application/x-www-form-urlencoded\r\n";

    let password = encode(&[("new", "secret word"), ("again", "secret word")]);
    assert_eq!(s.request("POST", "/access", kind, &password).status, 303);
    assert_eq!(s.request("GET", "/files?lib=1", "", "").status, 303);
    assert_eq!(s.request("GET", "/api/v1/summary", "", "").status, 401);

    let page = s.request("GET", "/files?lib=1", &inside, "");
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(page
        .body
        .contains(&format!("href=\"{base}/static/style.css")));
    assert!(page.head.contains("frame-ancestors 'self'"));
    let texts = s.request("GET", "/static/texts.js", &inside, "").body;
    assert!(texts.contains(&format!("const base = \"{base}\";")));
    let texts = s.request("GET", "/static/texts.js", "", "").body;
    assert!(texts.contains("const base = \"\";"));
    let page = s.request("GET", "/login", "", "");
    assert!(page.head.contains("frame-ancestors 'none'"));
    // the address for other programs is not the one in the browser
    let page = s.request("GET", "/api", &inside, "").body;
    assert!(
        page.contains("http://1234-groovelint:3230/api/v1"),
        "{page}"
    );

    // behind a proxy, the name differs
    let from = |origin: &str| {
        let headers =
            format!("{inside}{kind}X-Forwarded-Host: home.example.org\r\nOrigin: {origin}\r\n");
        s.request("POST", "/look", &headers, "theme=dark").status
    };
    assert_eq!(from("https://home.example.org"), 303);
    assert_eq!(from("https://else.example.org"), 403);
    // Home Assistant sets `Referrer-Policy: no-referrer`, so this is what forms send
    assert_eq!(from("null"), 303);
    assert_eq!(from("null\r\nSec-Fetch-Site: same-origin"), 303);
    assert_eq!(from("null\r\nSec-Fetch-Site: cross-site"), 403);
    let outside = format!("{kind}Origin: null\r\n");
    assert_eq!(
        s.request("POST", "/look", &outside, "theme=dark").status,
        403
    );
    // not a path
    let wrong = "X-Ingress-Path: /a\"b\r\n";
    assert_eq!(s.request("GET", "/files?lib=1", wrong, "").status, 303);
}

/// Nobody else can pretend to be Home Assistant.
#[test]
fn only_home_assistant_needs_no_login() {
    let s = Server::start(0);
    let kind = "Content-Type: application/x-www-form-urlencoded\r\n";
    let password = encode(&[("new", "secret word"), ("again", "secret word")]);
    assert_eq!(s.request("POST", "/access", kind, &password).status, 303);
    let inside = "X-Ingress-Path: /api/hassio_ingress/abc\r\n";
    assert_eq!(s.request("GET", "/files?lib=1", inside, "").status, 303);
}
