//! Media servers and others that use the same music: they are told what has changed, and
//! may ask for a scan.

use super::*;
use crate::server::notify::server as name_of;
use groovelint_core::connect::{Connect, Folder, Kind, Program};
use groovelint_core::journal::{Status, Values};
use groovelint_core::text;
use md5::{Digest, Md5};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};

/// From this number of folders on, a scan of everything is quicker.
const MANY: usize = 50;
/// So often the wait begins again if something else changes.
const LONGEST: u32 = 10;
/// When somebody who did not answer is asked again.
const AGAIN: [u64; 2] = [60, 10 * 60];
const PATIENCE: Duration = Duration::from_secs(30);
const AGENT: &str = concat!("groovelint/", env!("CARGO_PKG_VERSION"));

type Outcome<T = ()> = std::result::Result<T, String>;
/// How the last scan of each program went.
pub type Results = HashMap<String, (Instant, Outcome)>;

struct Order {
    program: String,
    folders: BTreeSet<PathBuf>,
    tries: usize,
    at: Instant,
}

impl App {
    /// After files have been changed or put back.
    pub(super) fn tell_programs(&self, db: &Db, run: i64) -> Result<()> {
        if self.view().config.connect.program.is_empty() {
            return Ok(());
        }
        let mut folders = BTreeSet::new();
        for c in db.changes_with(run, &[Status::Done, Status::Undone])? {
            let mut add = |p: &Path| {
                let file = c.plan.library.join(p);
                // one that is gone cannot be looked at, but the one around it can
                let mut around = file.ancestors().skip(1);
                let there = around.find(|f| f.is_dir() || *f == c.plan.library);
                folders.extend(there.map(Path::to_path_buf));
            };
            add(&c.plan.path);
            for v in [&c.plan.before, &c.plan.after] {
                if let Values::Place { place, .. } = v {
                    add(Path::new(place));
                }
            }
        }
        if !folders.is_empty() {
            let _ = self.changed.send(folders);
        }
        Ok(())
    }
}

pub(super) fn work(app: &App, queue: &mpsc::Receiver<BTreeSet<PathBuf>>) {
    let mut folders = BTreeSet::new();
    // when it has begun, and when it is over
    let mut due: Option<(Instant, Instant)> = None;
    let mut orders: Vec<Order> = Vec::new();
    loop {
        let next = orders.iter().map(|o| o.at).chain(due.map(|d| d.1)).min();
        let got = match next {
            Some(t) => queue.recv_timeout(t.saturating_duration_since(Instant::now())),
            None => queue.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let config = app.view().config.connect.clone();
        i18n::set(*lock(&app.language));
        let now = Instant::now();
        match got {
            Ok(new) => {
                folders.extend(new);
                let wait = Duration::from_secs(config.wait_seconds.into());
                let began = due.map_or(now, |d| d.0);
                due = Some((began, (now + wait).min(began + wait * LONGEST)));
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if due.is_some_and(|d| d.1 <= now) {
            due = None;
            let folders = std::mem::take(&mut folders);
            for p in &config.program {
                // one that still waits for its next try gets both
                match orders.iter_mut().find(|o| o.program == p.name) {
                    Some(o) => o.folders.extend(folders.iter().cloned()),
                    None => orders.push(Order {
                        program: p.name.clone(),
                        folders: folders.clone(),
                        tries: 0,
                        at: now,
                    }),
                }
            }
        }
        orders.retain_mut(|o| {
            if o.at > Instant::now() {
                return true;
            }
            // it may have been changed or removed meanwhile
            let Some(program) = config.program.iter().find(|p| p.name == o.program) else {
                return false;
            };
            let names = program.translate(o.folders.iter().map(PathBuf::as_path));
            if names.as_ref().is_some_and(Vec::is_empty) {
                return false;
            }
            let began = Instant::now();
            let result = ask(program, names.filter(|n| n.len() <= MANY).as_deref());
            let problem = result.as_ref().err().cloned();
            match &problem {
                None => eprintln!("groovelint: {} looks for changes", visible(&o.program)),
                Some(e) => eprintln!("groovelint: {}: {}", visible(&o.program), visible(e)),
            }
            lock(&app.asked).insert(o.program.clone(), (Instant::now(), result));
            let title = text!("Scan of {}", &o.program);
            app.ended(title, "/programs", began, problem.clone());
            let Some(e) = problem else { return false };
            let Some(wait) = AGAIN.get(o.tries) else {
                app.tell(Event::Problem, vec![format!("{}: {e}", o.program)]);
                return false;
            };
            o.tries += 1;
            o.at = Instant::now() + Duration::from_secs(*wait);
            true
        });
    }
}

struct Caller<'a> {
    program: &'a Program,
    agent: ureq::Agent,
}

/// Addresses can hold secrets, so messages only name the server.
impl Caller<'_> {
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.program.url.trim_end_matches('/'))
    }

    fn call(&self, url: &str, body: Option<&Value>) -> Outcome<Value> {
        let (kind, secret) = (self.program.kind, self.program.secret.as_str());
        let host = name_of(&self.program.url);
        let mut headers = vec![("accept", "application/json".to_owned())];
        match kind {
            _ if secret.is_empty() => {}
            Kind::Plex => headers.push(("x-plex-token", secret.to_owned())),
            Kind::Emby => headers.push(("x-emby-token", secret.to_owned())),
            Kind::Lidarr => headers.push(("x-api-key", secret.to_owned())),
            Kind::Jellyfin => {
                let value = format!("MediaBrowser Client=\"groovelint\", Token=\"{secret}\"");
                headers.push(("authorization", value));
            }
            Kind::MusicAssistant => headers.push(("authorization", format!("Bearer {secret}"))),
            Kind::Lyrion | Kind::Kodi | Kind::Webhook => {
                use base64::prelude::{Engine, BASE64_STANDARD};
                let value = match self.program.user.as_str() {
                    "" => format!("Bearer {secret}"),
                    user => {
                        let both = BASE64_STANDARD.encode(format!("{user}:{secret}"));
                        format!("Basic {both}")
                    }
                };
                headers.push(("authorization", value));
            }
            Kind::Subsonic | Kind::Mpd => {}
        }
        let answer = match body {
            None => {
                let start = self.agent.get(url);
                let request = headers.iter().fold(start, |r, (n, v)| r.header(*n, v));
                request.call()
            }
            Some(body) => {
                let start = self
                    .agent
                    .post(url)
                    .header("content-type", "application/json");
                let request = headers.iter().fold(start, |r, (n, v)| r.header(*n, v));
                request.send(body.to_string())
            }
        };
        let mut r = answer.map_err(|e| {
            let e = e.to_string().replace(url, host);
            t!("{} cannot be reached: {}", host, e)
        })?;
        match r.status().as_u16() {
            200..=299 => {}
            401 | 403 => return Err(t!("{} does not accept the key or password", host)),
            status => return Err(t!("{} answered with error {}", host, status)),
        }
        let mut text = Vec::new();
        let body = r.body_mut().as_reader();
        body.take(16 << 20)
            .read_to_end(&mut text)
            .map_err(|e| t!("reading from {}: {}", host, e))?;
        // many say nothing at all
        Ok(serde_json::from_slice(&text).unwrap_or(Value::Null))
    }

    fn get(&self, path: &str) -> Outcome<Value> {
        self.call(&self.url(path), None)
    }

    fn post(&self, path: &str, body: &Value) -> Outcome<Value> {
        self.call(&self.url(path), Some(body))
    }

    fn odd(&self) -> String {
        t!("{} sent something unexpected", name_of(&self.program.url))
    }

    fn plex(&self, folders: Option<&[String]>) -> Outcome {
        let all = self.get("/library/sections")?;
        let all = all["MediaContainer"]["Directory"].as_array().cloned();
        let all = all.unwrap_or_default();
        let music = all.iter().filter(|s| s["type"] == "artist");
        let mut found = false;
        for section in music {
            let Some(key) = section["key"].as_str() else {
                return Err(self.odd());
            };
            let path = format!("/library/sections/{}/refresh", in_url(key));
            let Some(folders) = folders else {
                self.get(&path)?;
                found = true;
                continue;
            };
            let places = section["Location"].as_array().into_iter().flatten();
            let places: Vec<&str> = places.filter_map(|l| l["path"].as_str()).collect();
            for f in folders
                .iter()
                .filter(|f| places.iter().any(|p| is_below(f, p)))
            {
                self.get(&format!("{path}?path={}", in_url(f)))?;
                found = true;
            }
        }
        match (found, folders) {
            (true, _) => Ok(()),
            (false, None) => Err(t!("Plex has no music library").to_owned()),
            (false, Some(f)) => Err(t!(
                "no music library of Plex has the folder {}; check the folders",
                f.first().map_or("", |f| f.as_str())
            )),
        }
    }

    fn jellyfin(&self, folders: Option<&[String]>) -> Outcome {
        if let Some(folders) = folders {
            // it says "fine" to every folder, also to one it does not know
            let mut folders: Vec<&String> = folders.iter().collect();
            let all = self.get("/Library/VirtualFolders");
            if let Some(all) = all.ok().as_ref().and_then(Value::as_array) {
                let places = all.iter().filter_map(|l| l["Locations"].as_array());
                let places: Vec<&str> = places.flatten().filter_map(Value::as_str).collect();
                let first = folders.first().map_or("", |f| f.as_str());
                folders.retain(|f| places.iter().any(|p| is_below(f, p) || is_below(p, f)));
                if folders.is_empty() {
                    return Err(t!(
                        "no library of {} has the folder {}; check the folders",
                        self.program.kind.title(),
                        first
                    ));
                }
            }
            let updates: Vec<Value> = folders
                .iter()
                .map(|f| json!({"Path": f, "UpdateType": "Modified"}))
                .collect();
            let updates = json!({ "Updates": updates });
            return self.post("/Library/Media/Updated", &updates).map(drop);
        }
        // "/Library/Refresh" would only answer after the scan
        let tasks = self.get("/ScheduledTasks")?;
        let tasks = tasks.as_array().ok_or_else(|| self.odd())?;
        let scan = tasks.iter().find(|t| t["Key"] == "RefreshLibrary");
        let id = scan.and_then(|t| t["Id"].as_str());
        let id = id.ok_or_else(|| self.odd())?;
        let last = |t: &Value| t["LastExecutionResult"]["EndTimeUtc"].clone();
        let before = scan.map(last);
        let path = format!("/ScheduledTasks/Running/{}", in_url(id));
        self.post(&path, &json!({}))?;
        // whether it really runs, or has even finished already
        for _ in 0..10 {
            let now = self.get(&format!("/ScheduledTasks/{}", in_url(id)))?;
            if now["State"] != "Idle" || Some(last(&now)) != before {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        Err(t!(
            "{} has accepted the request, but its scan does not run",
            name_of(&self.program.url)
        ))
    }

    /// The password is never sent as it is.
    fn subsonic(&self) -> Outcome {
        let mut salt = [0; 8];
        getrandom::fill(&mut salt).map_err(|e| e.to_string())?;
        let salt = hex(&salt);
        let token = hex(&Md5::digest(format!("{}{salt}", self.program.secret)));
        let query = form_urlencoded::Serializer::new(String::new())
            .append_pair("u", &self.program.user)
            .append_pair("t", &token)
            .append_pair("s", &salt)
            .append_pair("v", "1.15.0")
            .append_pair("c", "groovelint")
            .append_pair("f", "json")
            .finish();
        let answer = self.get(&format!("/rest/startScan?{query}"))?;
        let answer = &answer["subsonic-response"];
        match answer["status"].as_str() {
            Some("ok") => Ok(()),
            Some(_) => {
                let why = answer["error"]["message"].as_str().unwrap_or_default();
                Err(format!("{}: {why}", name_of(&self.program.url)))
            }
            None => Err(self.odd()),
        }
    }

    fn roots(&self) -> Outcome<Vec<String>> {
        let roots = self.get("/api/v1/rootfolder")?;
        let roots = roots.as_array().ok_or_else(|| self.odd())?;
        let roots = roots.iter().filter_map(|r| r["path"].as_str());
        Ok(roots.map(str::to_owned).collect())
    }

    /// Lidarr stops at the first folder that is not its own.
    fn lidarr(&self, folders: Option<&[String]>) -> Outcome {
        let mut command = json!({"name": "RescanFolders", "addNewArtists": false});
        if let Some(folders) = folders {
            let roots = self.roots()?;
            let own = |f: &&String| roots.iter().any(|r| is_below(f, r));
            let own: Vec<&String> = folders.iter().filter(own).collect();
            if own.is_empty() {
                return Ok(());
            }
            command["folders"] = json!(own);
        }
        self.post("/api/v1/command", &command).map(drop)
    }

    /// Only what comes from files, not streaming services.
    fn music_assistant(&self) -> Outcome {
        let command = |name: &str, args: Value| {
            let body = json!({"message_id": "groovelint", "command": name, "args": args});
            self.post("/api", &body)
        };
        let all = command("providers", json!({}))?;
        let all = all.as_array().or_else(|| all["result"].as_array()).cloned();
        let all = all.ok_or_else(|| self.odd())?;
        let files = all.iter().filter(|p| {
            let domain = p["domain"].as_str().unwrap_or_default();
            domain.starts_with("filesystem")
        });
        let files: Vec<&str> = files.filter_map(|p| p["instance_id"].as_str()).collect();
        let args = match files.is_empty() {
            true => json!({}),
            false => json!({ "providers": files }),
        };
        command("music/sync", args).map(drop)
    }

    fn lyrion(&self) -> Outcome {
        let body = json!({"id": 1, "method": "slim.request", "params": ["", ["rescan"]]});
        self.post("/jsonrpc.js", &body).map(drop)
    }

    fn kodi(&self, folders: Option<&[String]>) -> Outcome {
        let scan = |params: Value| {
            let method = "AudioLibrary.Scan";
            let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
            let answer = self.post("/jsonrpc", &body)?;
            match answer["error"]["message"].as_str() {
                Some(e) => Err(format!("{}: {e}", name_of(&self.program.url))),
                None if answer["result"].is_null() => Err(self.odd()),
                None => Ok(()),
            }
        };
        match folders {
            // it scans one folder at a time and forgets the others
            Some([one]) => scan(json!({ "directory": one })),
            _ => scan(json!({})),
        }
    }
}

fn mpd(program: &Program) -> Outcome {
    let host = program.url.as_str();
    let fail = |e: std::io::Error| t!("{} cannot be reached: {}", host, e);
    let address = match host.rsplit_once(':') {
        Some((_, port)) if port.parse::<u16>().is_ok() => host.to_owned(),
        _ => format!("{host}:6600"),
    };
    let mut all = address.to_socket_addrs().map_err(fail)?;
    let first = all.next().ok_or_else(|| self::odd(host))?;
    let stream = TcpStream::connect_timeout(&first, PATIENCE).map_err(fail)?;
    stream.set_read_timeout(Some(PATIENCE)).map_err(fail)?;
    let mut answers = BufReader::new(stream.try_clone().map_err(fail)?.take(1 << 16));
    let mut stream = stream;
    let mut answer = || -> Outcome {
        loop {
            let mut line = String::new();
            answers.read_line(&mut line).map_err(fail)?;
            match line.trim_end() {
                "" => return Err(odd(host)),
                l if l.starts_with("OK") => return Ok(()),
                l if l.starts_with("ACK") => return Err(format!("{host}: {l}")),
                _ => {}
            }
        }
    };
    answer()?;
    if !program.secret.is_empty() {
        let quoted = program.secret.replace('\\', "\\\\").replace('"', "\\\"");
        writeln!(stream, "password \"{quoted}\"").map_err(fail)?;
        answer()?;
    }
    writeln!(stream, "update").map_err(fail)?;
    answer()
}

fn odd(host: &str) -> String {
    t!("{} sent something unexpected", host)
}

/// Asks a program to look for changes. `folders`: as they are called there.
fn ask(program: &Program, folders: Option<&[String]>) -> Outcome {
    let caller = caller(program);
    match program.kind {
        Kind::Plex => caller.plex(folders),
        Kind::Jellyfin | Kind::Emby => caller.jellyfin(folders),
        Kind::Subsonic => caller.subsonic(),
        Kind::Lidarr => caller.lidarr(folders),
        Kind::MusicAssistant => caller.music_assistant(),
        Kind::Lyrion => caller.lyrion(),
        Kind::Kodi => caller.kodi(folders),
        Kind::Mpd => mpd(program),
        Kind::Webhook => {
            let body = json!({"event": "changed", "folders": folders.unwrap_or_default()});
            caller.call(&program.url, Some(&body)).map(drop)
        }
    }
}

fn caller(program: &Program) -> Caller<'_> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(PATIENCE))
        .user_agent(AGENT)
        // the key is meant for this server only
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    Caller {
        program,
        agent: config.into(),
    }
}

fn in_url(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

fn is_below(path: &str, folder: &str) -> bool {
    let folder = folder.trim_end_matches(['/', '\\']);
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '\\']))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Lidarr and others ask for a scan. There is no login here, the key is enough.
pub(super) async fn hook(
    State(app): State<Arc<App>>,
    UrlPath(key): UrlPath<String>,
    body: Bytes,
) -> Response {
    let right = app.view().config.connect.key.clone();
    let same = !right.is_empty()
        && right.len() == key.len()
        && right
            .bytes()
            .zip(key.bytes())
            .fold(0, |d, (a, b)| d | (a ^ b))
            == 0;
    if !same {
        // a guess costs time
        tokio::time::sleep(Duration::from_millis(500)).await;
        return StatusCode::NOT_FOUND.into_response();
    }
    let message: Value = serde_json::from_slice(&body).unwrap_or_default();
    // events of Lidarr that change no files
    let nothing = [
        "Test",
        "Grab",
        "DownloadFailure",
        "Health",
        "HealthRestored",
    ];
    let nothing = nothing.contains(&message["eventType"].as_str().unwrap_or_default());
    if !nothing {
        eprintln!("groovelint: another program asks for a scan");
        // not in the language of the other program
        let language = *lock(&app.language);
        i18n::within(language, || app.request(Task::Scan));
    }
    StatusCode::NO_CONTENT.into_response()
}

pub(super) async fn page(State(app): State<Arc<App>>, headers: HeaderMap) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let results = lock(&app.asked).clone();
        let at = address(&view.config, &headers, &app.base);
        Ok(html(ui::programs::page(&app, &view, &results, &at, None)))
    })
    .await
}

/// How others may reach this server.
pub(super) fn address(config: &Config, headers: &HeaderMap, base: &str) -> String {
    let own = config.notify.address.trim_end_matches('/');
    if !own.is_empty() {
        return own.to_owned();
    }
    format!("{}{base}", origin(headers))
}

/// Such as `https://example.org`, as the browser sees it.
fn origin(headers: &HeaderMap) -> String {
    let text = |name: &str| headers.get(name).and_then(|h| h.to_str().ok());
    let host = text("host").unwrap_or("groovelint:3230");
    // a proxy speaks HTTP with us; the browser tells the page it comes from
    let https = text("x-forwarded-proto").is_some_and(|p| p.starts_with("https"))
        || text("referer").is_some_and(|r| r.starts_with(&format!("https://{host}")));
    format!("{}://{host}", if https { "https" } else { "http" })
}

/// Folders here and in another program, from two fields each.
pub(super) fn pairs(form: &[(String, String)]) -> std::result::Result<Vec<Folder>, String> {
    let all = |name: &str| -> Vec<&str> {
        let found = form.iter().filter(|(n, _)| n == name);
        found.map(|(_, v)| v.trim()).collect()
    };
    let mut out = Vec::new();
    for (here, there) in all("here").into_iter().zip(all("there")) {
        match (here, there) {
            // the first one is filled in already
            (_, "") => {}
            ("", there) => {
                return Err(t!("Which folder of groovelint is “{}”?", there));
            }
            _ => out.push(Folder {
                here: here.to_owned(),
                there: there.to_owned(),
            }),
        }
    }
    Ok(out)
}

/// `old`: what is saved already, for the fields that are never shown.
fn typed(form: &[(String, String)], old: Option<&Program>) -> std::result::Result<Program, String> {
    let get = |name: &str| field(form, name).unwrap_or_default().trim().to_owned();
    let kind = Kind::from_id(&get("kind")).unwrap_or_default();
    let mut folders = pairs(form)?;
    if !kind.takes_folders() {
        folders.clear();
    }
    // a key belongs to its server, so it does not go to another one
    let url = get("url");
    let same = old.filter(|o| o.kind == kind && name_of(&o.url) == name_of(&url));
    let secret = match (get("secret"), same) {
        _ if field(form, "forget").is_some() => String::new(),
        (s, Some(o)) if s.is_empty() => o.secret.clone(),
        (s, _) => s,
    };
    Ok(Program {
        name: match get("name") {
            n if n.is_empty() => kind.title().to_owned(),
            n => n,
        },
        kind,
        url,
        user: get("user"),
        secret,
        folders,
    })
}

fn change(
    libraries: &[Library],
    form: &[(String, String)],
    new: &mut Connect,
    at: Option<usize>,
) -> std::result::Result<(), String> {
    match field(form, "action").unwrap_or_default() {
        "general" => {
            let wait = field(form, "wait").and_then(|m| m.trim().parse().ok());
            new.wait_seconds = wait.unwrap_or(new.wait_seconds).min(3600);
            let lines = field(form, "fixed").unwrap_or_default().lines();
            let lines = lines.map(str::trim).filter(|l| !l.is_empty());
            // the music folders are known by their real path, not by that of a link to them
            let real = |f: &str| {
                let real = Path::new(f).canonicalize().ok()?;
                let inside = libraries.iter().any(|l| real.starts_with(&l.path));
                inside.then(|| real.to_str().map(str::to_owned))?
            };
            let fixed: Vec<String> = lines
                .map(|f| match new.fixed.iter().any(|old| old == f) {
                    true => f.to_owned(),
                    false => real(f).unwrap_or_else(|| f.to_owned()),
                })
                .collect();
            // a typing error would leave the folder without protection, and nobody would know
            let protects = |f: &&String| {
                let path = Path::new(f);
                path.is_dir() && libraries.iter().any(|l| path.starts_with(&l.path))
            };
            let mut wrong = fixed
                .iter()
                .filter(|f| !new.fixed.contains(f) && !protects(f));
            if let Some(f) = wrong.next() {
                let root = libraries.first().map_or(Path::new("/music"), |l| &l.path);
                return Err(t!(
                    "There is no folder {} in your music. Write the whole path as groovelint sees it, beginning with {}.",
                    format!("“{f}”"),
                    root.display()
                ));
            }
            new.fixed = fixed;
        }
        "fix" => {
            let more = form.iter().filter(|(n, _)| n == "folder");
            for (_, f) in more {
                if !new.fixed.contains(f) {
                    new.fixed.push(f.clone());
                }
            }
        }
        "program" => {
            let program = typed(form, at.map(|i| &new.program[i]))?;
            match at {
                Some(i) => new.program[i] = program,
                None => new.program.push(program),
            }
        }
        "remove" => {
            if let Some(i) = at {
                new.program.remove(i);
            }
        }
        "key" => {
            let mut bytes = [0; 20];
            getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
            new.key = hex(&bytes);
        }
        "no-key" => new.key.clear(),
        other => return Err(format!("action {other}")),
    }
    new.check()
}

pub(super) async fn save(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let view = app.fresh_view()?;
        let old = field(&form, "old").unwrap_or_default();
        let mut new = view.config.connect.clone();
        let at = new.program.iter().position(|p| p.name == old);
        if field(&form, "action") == Some("scan") {
            let Some(i) = at else {
                return Ok(not_found(t!("There is no such program (any more).")));
            };
            return Ok(scan_now(&app, &view, &new.program[i]));
        }
        if let Err(e) = change(&app.libraries, &form, &mut new, at) {
            let results = lock(&app.asked).clone();
            let at = address(&view.config, &headers, &app.base);
            let page = ui::programs::page(&app, &view, &results, &at, Some(&e));
            return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
        }
        lock(&app.asked).retain(|name, _| new.program.iter().any(|p| p.name == *name));
        app.change_config(|c| c.connect = new.clone())?;
        Ok(Redirect::to("/programs").into_response())
    })
    .await
}

/// The best test: it uses everything that is needed later.
fn scan_now(app: &App, view: &View, program: &Program) -> Response {
    let all = app.libraries.iter().map(|l| l.path.as_path());
    let folders = program.translate(all);
    let result = ask(program, folders.as_deref());
    // Lidarr says which folders are its own
    let mut roots = Vec::new();
    if program.kind == Kind::Lidarr && result.is_ok() {
        for there in caller(program).roots().unwrap_or_default() {
            let here = match program.folders.is_empty() {
                true => Some(PathBuf::from(&there)),
                false => program.from_there(&there),
            };
            let known = |p: &PathBuf| {
                app.libraries
                    .iter()
                    .any(|l| p.starts_with(&l.path) || l.path.starts_with(p))
            };
            let here = here.filter(known);
            let here = here.map(|p| p.to_string_lossy().into_owned());
            let fixed = here.as_ref().is_some_and(|h| {
                let mut all = view.config.connect.fixed.iter();
                all.any(|f| Path::new(h).starts_with(f))
            });
            roots.push((there, here, fixed));
        }
    }
    let error = result.as_ref().err().cloned();
    lock(&app.asked).insert(program.name.clone(), (Instant::now(), result));
    html(ui::programs::scanned(program, error.as_deref(), &roots))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_things() {
        assert!(is_below("/data/a/b", "/data/a/"));
        assert!(is_below("/data/a", "/data/a"));
        assert!(is_below("M:\\a\\b", "M:\\a"));
        assert!(!is_below("/data/ab", "/data/a"));
        assert!(is_below("/x", "/"));
        assert_eq!(in_url("/ä b&c"), "/%C3%A4%20b%26c".replace('/', "%2F"));
        // the example of the documentation of Subsonic
        let token = hex(&Md5::digest("sesamec19b2d"));
        assert_eq!(token, "26719a1196d2a940705a59634eb18eab");
    }
}
