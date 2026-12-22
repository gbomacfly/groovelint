use groovelint_testlib::generate::{generate, Options};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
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
