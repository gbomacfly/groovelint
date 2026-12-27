//! Tdarr looks for damaged files and converts others. groovelint checks what comes back.

use super::*;
use crate::server::notify::server as name_of;
use groovelint_core::connect::Folder;
use groovelint_core::conversion::{Conversion, State as Step};
use groovelint_core::cover::Plans;
use groovelint_core::journal::{Status, Values};
use groovelint_core::sort::lists;
use groovelint_core::tdarr::{self as core, Before, Tdarr};
use groovelint_core::{text, Stamp};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;

/// How often it is asked while it converts, and otherwise.
pub const SOON: Duration = Duration::from_secs(30);
const LATER: Duration = Duration::from_secs(600);
/// So often it is asked before a file counts as lost or not taken: 10 minutes.
const TRIES: u32 = 20;
const PATIENCE: Duration = Duration::from_secs(20);
const PAGE: usize = 500;
/// Files that are sent to Tdarr at once.
const BATCH: usize = 50;
/// For Tdarr, so that it converts without loss.
pub const PLUGIN: &str = include_str!("../../../../docs/tdarr/Tdarr_Plugin_groovelint_flac.js");
const AGENT: &str = concat!("groovelint/", env!("CARGO_PKG_VERSION"));

type Outcome<T = ()> = std::result::Result<T, String>;

pub enum Wake {
    Look,
    /// Tdarr should look for files it does not know yet.
    Check,
    Convert(Vec<(i64, PathBuf)>),
}

/// A library of Tdarr, with what is wrong about its settings.
#[derive(Clone)]
pub struct Shelf {
    pub id: String,
    pub name: String,
    pub folder: String,
    settings: Value,
}

#[derive(Clone, Default)]
pub struct Now {
    /// When it has last answered, or why not.
    pub reached: Option<(Instant, Outcome)>,
    pub shelves: Vec<Shelf>,
    /// Waiting for a check, healthy, damaged.
    pub checked: Option<[u64; 3]>,
    /// Files that are being got ready for Tdarr.
    pub preparing: Option<(usize, usize)>,
    /// Converted since the start.
    pub done: usize,
    /// Since when neither the original nor a new file is there.
    gone: HashMap<i64, Instant>,
    /// Files of the last order that were not sent, and why.
    pub refused: Vec<(PathBuf, String)>,
}

struct Caller<'a> {
    config: &'a Tdarr,
    agent: ureq::Agent,
}

impl<'a> Caller<'a> {
    fn new(config: &'a Tdarr) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(PATIENCE))
            .user_agent(AGENT)
            .max_redirects(0)
            .http_status_as_error(false)
            .build();
        Self {
            config,
            agent: agent.into(),
        }
    }

    /// The key is never part of a message.
    fn call(&self, path: &str, data: &Value) -> Outcome<Value> {
        let host = name_of(&self.config.url);
        let url = format!("{}/api/v2/{path}", self.config.url.trim_end_matches('/'));
        let mut request = self
            .agent
            .post(&url)
            .header("content-type", "application/json");
        if !self.config.key.is_empty() {
            request = request.header("x-api-key", &self.config.key);
        }
        let answer = request.send(json!({ "data": data }).to_string());
        let mut r = answer.map_err(|e| {
            let e = e.to_string().replace(&url, host);
            t!("{} cannot be reached: {}", host, e)
        })?;
        match r.status().as_u16() {
            200..=299 => {}
            401 | 403 => return Err(t!("{} does not accept the key or password", host)),
            status => return Err(t!("{} answered with error {}", host, status)),
        }
        let body = r.body_mut().with_config().limit(64 << 20).read_to_vec();
        let body = body.map_err(|e| t!("reading from {}: {}", host, e))?;
        // some only say "OK"
        Ok(serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    fn shelves(&self) -> Outcome<Vec<Shelf>> {
        let ask = json!({"collection": "LibrarySettingsJSONDB", "mode": "getAll"});
        let all = self.call("cruddb", &ask)?;
        let all = all
            .as_array()
            .ok_or_else(|| t!("{} sent something unexpected", name_of(&self.config.url)))?;
        let text = |v: &Value, name: &str| v[name].as_str().unwrap_or_default().to_owned();
        let one = |v: &Value| Shelf {
            id: text(v, "_id"),
            name: text(v, "name"),
            folder: text(v, "folder"),
            settings: v.clone(),
        };
        Ok(all.iter().map(one).filter(|s| !s.id.is_empty()).collect())
    }

    /// `None`: it does not know the file.
    fn record(&self, file: &str) -> Outcome<Option<Value>> {
        let ask = json!({"collection": "FileJSONDB", "mode": "getById", "docID": file});
        let found = self.call("cruddb", &ask)?;
        Ok(Some(found).filter(|f| f["_id"].is_string()))
    }

    fn update(&self, files: &[&str], new: &Value) -> Outcome {
        for some in files.chunks(PAGE) {
            let ask = json!({"fileIds": some, "updatedObj": new});
            self.call("bulk-update-files", &ask)?;
        }
        Ok(())
    }

    fn scan(&self, shelf: &str, mode: &str, what: &Value) -> Outcome {
        let ask = json!({"scanConfig": {"dbID": shelf, "mode": mode, "arrayOrPath": what}});
        self.call("scan-files", &ask).map(drop)
    }

    fn table(&self, table: &str, shelf: &str, start: usize, size: usize) -> Outcome<Value> {
        let ask = json!({
            "start": start,
            "pageSize": size,
            "filters": [{"id": "DB", "value": shelf}],
            "sorts": [],
            "opts": {"table": table},
        });
        self.call("client/status-tables", &ask)
    }
}

/// What a library of Tdarr is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Check,
    Convert,
}

impl Shelf {
    fn yes(&self, name: &str) -> bool {
        self.settings[name].as_bool().unwrap_or(false)
    }

    fn endings(&self) -> Vec<String> {
        let all = self.settings["containerFilter"].as_str();
        let all = all.unwrap_or_default().split(',');
        let all = all.map(|e| e.trim().trim_start_matches('.').to_lowercase());
        all.filter(|e| !e.is_empty()).collect()
    }

    /// What has to be different before groovelint sends anything there.
    pub fn trouble(&self, for_what: Use, app: &App, config: &Tdarr) -> Vec<String> {
        let mut out = Vec::new();
        let mut unless = |good: bool, text: String| {
            if !good {
                out.push(text);
            }
        };
        let ends = self.endings();
        let has = |e: &str| ends.iter().any(|x| x == e);
        unless(
            self.yes("processLibrary"),
            t!("“{}” has to be on", "Process Library"),
        );
        let ours = app.libraries.iter().any(|l| {
            let there = config.there(&l.path);
            there.is_some_and(|t| below(&self.folder, &t) || below(&t, &self.folder))
        });
        unless(
            ours,
            t!(
                "its folder {} is not in the music folders of groovelint; check the folders",
                self.folder
            ),
        );
        match for_what {
            Use::Check => {
                unless(
                    self.yes("processHealthChecks"),
                    t!("“{}” has to be on", "Process health checks"),
                );
                unless(
                    !self.yes("processTranscodes"),
                    t!(
                        "“{}” has to be off, or it converts your music",
                        "Process transcodes"
                    ),
                );
                unless(
                    self.yes("ffmpegscan"),
                    t!("The health check has to be “Thorough”; “Quick” cannot read music")
                        .to_owned(),
                );
                unless(
                    ["mp3", "flac"].iter().any(|e| has(e)),
                    t!("The file types to scan need yours, such as mp3,flac,m4a,ogg,opus")
                        .to_owned(),
                );
                let both: Vec<&String> = config.formats.iter().filter(|f| has(f)).collect();
                unless(
                    config.convert.is_empty() || both.is_empty(),
                    t!("The file types to scan must not have what is to be converted: a file can only be in one library of Tdarr").to_owned(),
                );
            }
            Use::Convert => {
                unless(
                    self.yes("processTranscodes"),
                    t!("“{}” has to be on", "Process transcodes"),
                );
                let missing = config.formats.iter().find(|f| !has(f));
                unless(
                    missing.is_none(),
                    t!(
                        "The file types to scan lack {}",
                        missing.map_or("", |m| m.as_str())
                    ),
                );
                unless(
                    !self.yes("folderToFolderConversion"),
                    t!("The new file has to replace the old one, so no output folder").to_owned(),
                );
                let alone = ["folderWatching", "scanOnStart", "scheduledScanFindNew"];
                unless(
                    alone.iter().all(|a| !self.yes(a)),
                    t!("Folder watch, scan on start and scheduled scans have to be off: otherwise Tdarr converts files on its own, and nobody checks them").to_owned(),
                );
                unless(
                    !self.yes("filterHardlinked"),
                    t!(
                        "“{}” has to be off: groovelint keeps the original with a hard link",
                        "Skip hard linked files"
                    ),
                );
            }
        }
        out
    }
}

fn below(path: &str, folder: &str) -> bool {
    let folder = folder.trim_end_matches(['/', '\\']);
    path.trim_end_matches(['/', '\\'])
        .strip_prefix(folder)
        .is_some_and(|r| r.is_empty() || r.starts_with(['/', '\\']))
}

/// Files that Tdarr has, as folder and name without the ending: until they are finished,
/// nobody else should move them.
pub(super) fn busy(app: &App) -> Result<HashSet<(i64, PathBuf)>> {
    let all = lock(&app.db).conversions()?;
    let all = all.into_iter().filter(|c| c.state != Step::Failed);
    Ok(all
        .map(|c| (c.library, c.path.with_extension("")))
        .collect())
}

pub(super) fn work(app: &App, queue: &mpsc::Receiver<Wake>) {
    let mut wait = Duration::from_secs(1);
    loop {
        let wake = match queue.recv_timeout(wait) {
            Ok(w) => w,
            Err(RecvTimeoutError::Timeout) => Wake::Look,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        i18n::set(*lock(&app.language));
        let config = app.view().config.clone();
        if !config.tdarr.on() {
            wait = LATER;
            continue;
        }
        let result = match wake {
            Wake::Look => Ok(()),
            Wake::Check => check(app, &config.tdarr),
            Wake::Convert(files) => {
                let began = Instant::now();
                let result = convert(app, &config, &files);
                lock(&app.tdarr).preparing = None;
                let problem = result.as_ref().err().cloned();
                app.ended(text!("Files for Tdarr"), "/tdarr", began, problem);
                result
            }
        };
        let result = result.and_then(|()| look(app, &config));
        if let Err(e) = &result {
            eprintln!("groovelint: Tdarr: {}", visible(e));
        }
        let old = lock(&app.tdarr)
            .reached
            .replace((Instant::now(), result.clone()));
        if let (Err(e), false) = (&result, old.is_some_and(|o| o.1.is_err())) {
            app.tell(Event::Problem, vec![format!("Tdarr: {e}")]);
        }
        let waiting = busy(app).is_ok_and(|b| !b.is_empty());
        let checking = lock(&app.tdarr).checked.is_some_and(|c| c[0] > 0);
        wait = if waiting || checking {
            app.tdarr_pause
        } else {
            LATER
        };
    }
}

fn plain(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn shelf(app: &App, config: &Tdarr, for_what: Use) -> Outcome<Shelf> {
    let id = match for_what {
        Use::Check => &config.check,
        Use::Convert => &config.convert,
    };
    let all = Caller::new(config).shelves()?;
    lock(&app.tdarr).shelves.clone_from(&all);
    let found = all.into_iter().find(|s| s.id == *id);
    let found = found.ok_or_else(|| t!("Choose a library of Tdarr first.").to_owned())?;
    match found.trouble(for_what, app, config).first() {
        Some(t) => Err(t!(
            "The library “{}” in Tdarr is not ready: {}",
            found.name,
            t
        )),
        None => Ok(found),
    }
}

fn check(app: &App, config: &Tdarr) -> Outcome {
    let shelf = shelf(app, config, Use::Check)?;
    Caller::new(config).scan(&shelf.id, "scanFindNew", &json!(shelf.folder))
}

fn look(app: &App, config: &Config) -> Outcome {
    let caller = Caller::new(&config.tdarr);
    let shelves = caller.shelves()?;
    lock(&app.tdarr).shelves = shelves;
    if !config.tdarr.check.is_empty() {
        damage(app, &config.tdarr, &caller)?;
    }
    returned(app, config, &caller).map_err(|e| format!("{e:#}"))
}

/// Which files Tdarr calls damaged. If one has changed since, it is looked at again.
fn damage(app: &App, config: &Tdarr, caller: &Caller<'_>) -> Outcome {
    let shelf = config.check.as_str();
    let count = |table: &str| -> Outcome<u64> {
        let all = caller.table(table, shelf, 0, 1)?;
        Ok(all["totalCount"].as_u64().unwrap_or(0))
    };
    let mut all = Vec::new();
    loop {
        let page = caller.table("table6", shelf, all.len(), PAGE)?;
        let rows = page["array"].as_array().cloned().unwrap_or_default();
        let last = rows.len() < PAGE;
        all.extend(rows);
        if last {
            break;
        }
    }
    let mut damaged = HashSet::new();
    let mut again = Vec::new();
    for v in all.iter().filter(|v| v["DB"] == shelf) {
        let Some(id) = v["_id"].as_str() else {
            continue;
        };
        let Some(path) = config.here(id) else {
            continue;
        };
        let lib = app.libraries.iter().find(|l| path.starts_with(&l.path));
        let (Some(lib), Ok(meta)) = (lib, path.metadata()) else {
            continue;
        };
        let changed = meta.modified().ok();
        let changed = changed.and_then(|m| m.duration_since(UNIX_EPOCH).ok());
        let looked = v["lastHealthCheckDate"].as_u64().unwrap_or(u64::MAX);
        if changed.is_some_and(|m| m.as_millis() as u64 > looked) {
            again.push(id);
            continue;
        }
        if let Ok(p) = path.strip_prefix(&lib.path) {
            damaged.insert((lib.id, p.to_path_buf()));
        }
    }
    if !again.is_empty() {
        caller.update(&again, &json!({"HealthCheck": "Queued"}))?;
    }
    let numbers = [count("table4")?, count("table5")?, damaged.len() as u64];
    lock(&app.tdarr).checked = Some(numbers);
    let before: usize = {
        let db = lock(&app.db);
        let of = |l: &Library| db.damaged(l.id).map_or(0, |d| d.len());
        app.libraries.iter().map(of).sum()
    };
    let new = damaged.len().saturating_sub(before);
    let changed = lock(&app.db).set_damaged(&damaged).map_err(plain)?;
    if changed {
        app.rebuild().map_err(|e| format!("{e:#}"))?;
        if new > 0 {
            let line = t!(
                "Tdarr has found damage in {} file|Tdarr has found damage in {} files",
                new
            );
            app.tell(Event::Problem, vec![line]);
        }
    }
    Ok(())
}

/// Why a file does not go to Tdarr.
fn refusal(app: &App, config: &Config, lib: &Library, path: &Path) -> Option<String> {
    let whole = lib.path.join(path);
    match () {
        () if !config.may_write(&lib.path) => {
            Some(t!("groovelint may not change files in this folder").to_owned())
        }
        () if config.is_fixed(&lib.path, path) => {
            Some(t!("another program manages this folder, see Other programs").to_owned())
        }
        () if inbox::is_in(config, path) => Some(t!("it is in an inbox").to_owned()),
        () if core::successor(&whole).is_some() => {
            Some(t!("there is another file with this name and another ending").to_owned())
        }
        () if config.tdarr.there(&whole).is_none() => {
            Some(t!("Tdarr has no name for this folder; check the folders").to_owned())
        }
        () if busy(app).is_ok_and(|b| b.contains(&(lib.id, path.with_extension("")))) => {
            Some(t!("Tdarr has it already").to_owned())
        }
        () => None,
    }
}

fn convert(app: &App, config: &Config, files: &[(i64, PathBuf)]) -> Outcome {
    let shelf = shelf(app, &config.tdarr, Use::Convert)?;
    let caller = Caller::new(&config.tdarr);
    let mut refused = Vec::new();
    let mut result = Ok(());
    let mut done = 0;
    for some in files.chunks(BATCH) {
        // what is sent, and what Tdarr has to forget about an earlier try
        let (mut new, mut known) = (Vec::new(), Vec::new());
        for (id, path) in some {
            lock(&app.tdarr).preparing = Some((done, files.len()));
            done += 1;
            let Some(lib) = app.libraries.iter().find(|l| l.id == *id) else {
                continue;
            };
            let there = match refusal(app, config, lib, path) {
                Some(why) => Err(why),
                None => Ok(config.tdarr.there(&lib.path.join(path)).unwrap_or_default()),
            };
            let one = there.and_then(|there| {
                let record = caller.record(&there)?;
                if record
                    .as_ref()
                    .is_some_and(|r| r["DB"] != shelf.id.as_str())
                {
                    return Err(t!("it belongs to another library in Tdarr").to_owned());
                }
                begin(app, lib, path)?;
                Ok((there, record.is_some()))
            });
            match one {
                Ok((there, true)) => known.push(there),
                Ok((there, false)) => new.push(there),
                Err(e) => refused.push((path.clone(), e)),
            }
        }
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        result = match new.is_empty() {
            true => Ok(()),
            false => caller.scan(&shelf.id, "scanFolderWatcher", &json!(new)),
        };
        result = result
            .and_then(|()| caller.update(&known, &json!({"TranscodeDecisionMaker": "Queued"})));
        if result.is_err() {
            // perhaps it has some of them, so the originals are kept until that is clear
            break;
        }
    }
    lock(&app.tdarr).refused = refused;
    result
}

/// Notes everything about a file and keeps the original.
fn begin(app: &App, lib: &Library, path: &Path) -> Outcome {
    let whole = lib.path.join(path);
    let file = lock(&app.db).file(lib.id, path).map_err(plain)?;
    let file = file.ok_or_else(|| t!("There is no such file (any more).").to_owned())?;
    let c = Conversion {
        id: 0,
        library: lib.id,
        uid: file.uid,
        path: path.to_path_buf(),
        created: now(),
        added: file.added,
        before: Before::of(&whole)?,
        state: Step::Waiting,
        run: 0,
        note: String::new(),
    };
    let picture = groovelint_core::embedded_cover(&whole);
    let id = lock(&app.db).add_conversion(&c, picture.as_deref());
    let id = id.map_err(plain)?;
    if let Err(e) = core::keep(&whole, id) {
        lock(&app.db).end_conversion(id).map_err(plain)?;
        return Err(t!("the original cannot be kept: {}", e));
    }
    Ok(())
}

/// Looks at everything that Tdarr has.
fn returned(app: &App, config: &Config, caller: &Caller<'_>) -> Result<()> {
    let all = lock(&app.db).conversions()?;
    let mut stamps: HashMap<i64, HashMap<PathBuf, Stamp>> = HashMap::new();
    let mut plans: Plans = Plans::default();
    let mut good: Vec<(i64, i64, PathBuf, PathBuf)> = Vec::new();
    let mut problems = Vec::new();
    let mut scan = false;
    for c in &all {
        let Some(lib) = app.libraries.iter().find(|l| l.id == c.library) else {
            continue;
        };
        let whole = lib.path.join(&c.path);
        match c.state {
            Step::Failed | Step::Doubtful => continue,
            Step::Restoring => {
                if let Some(e) = finish(app, lib, c)? {
                    problems.push(e);
                }
                continue;
            }
            Step::Waiting => {}
        }
        if whole.exists() {
            if let Some(why) = refused_there(app, config, caller, c, &whole)? {
                fs::remove_file(core::original(&whole, c.id)).ok();
                lock(&app.db).set_conversion(c.id, Step::Failed, 0, &why)?;
                problems.push(format!("{}: {why}", c.path.display()));
            }
            continue;
        }
        let Some(new) = core::successor(&whole) else {
            // somebody has moved it, so there is nothing to wait for
            let place = lock(&app.db).place_of(c.uid)?;
            if place.is_some_and(|(l, p)| {
                p != c.path
                    && app
                        .libraries
                        .iter()
                        .any(|x| x.id == l && x.path.join(&p).exists())
            }) {
                fs::remove_file(core::original(&whole, c.id)).ok();
                lock(&app.db).end_conversion(c.id)?;
            } else if gone_for(app, c.id) > app.tdarr_pause * TRIES {
                let why = match core::put_back(&whole, c.id) {
                    Ok(()) => t!("Tdarr has left no file, so the original is back").to_owned(),
                    Err(e) => t!(
                        "Tdarr has left no file, and the original cannot be put back: {}",
                        e
                    ),
                };
                lock(&app.db).set_conversion(c.id, Step::Failed, 0, &why)?;
                problems.push(format!("{}: {why}", c.path.display()));
                scan = true;
            }
            continue;
        };
        // it may still be written
        let known = match stamps.entry(lib.id) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert(lock(&app.db).stamps(lib.id)?),
        };
        let Ok(relative) = new.strip_prefix(&lib.path) else {
            continue;
        };
        if Stamp::of(&new).ok().as_ref() != known.get(relative) {
            scan = true;
            continue;
        }
        let judged = c
            .before
            .same_sound(&new)
            .and_then(|()| c.before.lost_tags(&new));
        let lost = match judged {
            Ok(l) => l,
            Err(why) => {
                lock(&app.db).set_conversion(c.id, Step::Doubtful, 0, &why)?;
                problems.push(format!("{}: {why}", c.path.display()));
                continue;
            }
        };
        if let Some((there, wanted)) = lost {
            plans.plans.push(Plan {
                library: lib.path.clone(),
                path: relative.to_path_buf(),
                before: Values::Tags(there),
                after: Values::Tags(wanted),
            });
        }
        let picture = lock(&app.db).picture_of_conversion(c.id)?;
        if let (Some(p), None) = (picture, groovelint_core::embedded_cover(&new)) {
            plans.embed(&lib.path, relative, true, &p);
        }
        // it is not new, so it stays where it is
        lock(&app.db).forget_arrivals(lib.id, &[relative.to_path_buf()])?;
        lock(&app.db).set_added(lib.id, relative, c.added)?;
        good.push((c.id, lib.id, c.path.clone(), relative.to_path_buf()));
    }
    if !good.is_empty() {
        restore(app, plans, &good)?;
    }
    if !problems.is_empty() {
        app.tell(Event::Problem, problems);
    }
    if scan {
        app.request(Task::Scan);
    }
    Ok(())
}

/// Why nothing will come of a file that is still there.
fn refused_there(
    app: &App,
    config: &Config,
    caller: &Caller<'_>,
    c: &Conversion,
    whole: &Path,
) -> Result<Option<String>> {
    let there = config.tdarr.there(whole).unwrap_or_default();
    let record = caller.record(&there).map_err(anyhow::Error::msg)?;
    let Some(record) = record else {
        let patience = (app.tdarr_pause * TRIES).as_secs();
        let late = now() - c.created > i64::try_from(patience).unwrap_or(i64::MAX);
        return Ok(late.then(|| t!("Tdarr has not taken it").to_owned()));
    };
    Ok(match record["TranscodeDecisionMaker"].as_str() {
        Some("Transcode error") => {
            Some(t!("Tdarr could not convert it, see its job report").to_owned())
        }
        Some("Transcode cancelled") => Some(t!("it was cancelled in Tdarr").to_owned()),
        Some("Not required") => Some(
            t!("Tdarr says that there is nothing to do; check the plugins of its library")
                .to_owned(),
        ),
        Some(s) if s.starts_with("Ignored") => Some(
            t!("Tdarr says that there is nothing to do; check the plugins of its library")
                .to_owned(),
        ),
        _ => None,
    })
}

/// Tdarr may be between removing the old and writing the new file.
fn gone_for(app: &App, id: i64) -> Duration {
    let mut state = lock(&app.tdarr);
    let since = state.gone.entry(id).or_insert_with(Instant::now);
    since.elapsed()
}

/// Writes what has been lost, and leads playlists and cue sheets to the new files.
fn restore(app: &App, plans: Plans, good: &[(i64, i64, PathBuf, PathBuf)]) -> Result<()> {
    let pictures: Vec<&[u8]> = plans.pictures.iter().map(Vec::as_slice).collect();
    let mut lists = Vec::new();
    for lib in &app.libraries {
        let here = good.iter().filter(|g| g.1 == lib.id);
        let map: HashMap<PathBuf, PathBuf> = here
            .map(|(.., old, new)| (old.clone(), new.clone()))
            .collect();
        if !map.is_empty() {
            let changed = lists::adapt(&lib.path, &map, &HashSet::new(), None);
            lists.extend(changed.into_iter().map(|l| (lib.path.clone(), l)));
        }
    }
    let mut run = 0;
    if !plans.plans.is_empty() || !lists.is_empty() {
        let mut db = lock(&app.db);
        run = db.new_run(t!("After converting"), now(), &[])?;
        db.extend_run(run, &plans.plans, &pictures)?;
        for (library, (path, old, new)) in &lists {
            let plan = Plan {
                library: library.clone(),
                path: path.clone(),
                before: Values::file(Some(old)),
                after: Values::file(Some(new)),
            };
            db.extend_run(run, &[plan], &[old, new])?;
        }
    }
    let refused: HashMap<&PathBuf, &String> = plans.refused.iter().map(|(p, e)| (p, e)).collect();
    for (id, _, _, new) in good {
        let note = refused.get(new).map_or("", |e| e.as_str());
        lock(&app.db).set_conversion(*id, Step::Restoring, run, note)?;
    }
    if run > 0 {
        lock(&app.automatic).insert(run);
        app.request(Task::Apply(run));
    }
    Ok(())
}

/// The original goes only after everything has been written.
fn finish(app: &App, lib: &Library, c: &Conversion) -> Result<Option<String>> {
    let whole = lib.path.join(&c.path);
    let mut why = (!c.note.is_empty()).then(|| c.note.clone());
    if c.run > 0 {
        let run = lock(&app.db).run(c.run)?;
        if run.is_none_or(|r| r.count(Status::Planned) + r.count(Status::Writing) > 0) {
            // it is not its turn yet; after a restart, it has to be asked for again
            if !app.is_pending(c.run) {
                app.request(Task::Apply(c.run));
            }
            return Ok(None);
        }
        let failed = lock(&app.db).changes_with(c.run, &[Status::Failed])?;
        let mine = failed.into_iter().find(|f| {
            f.plan.library == lib.path
                && f.plan.path.with_extension("") == c.path.with_extension("")
        });
        why = why.or(mine.map(|m| m.message.unwrap_or_default()));
    }
    if let Some(e) = why {
        let why = t!("tags or cover could not be restored: {}", e);
        lock(&app.db).set_conversion(c.id, Step::Doubtful, c.run, &why)?;
        return Ok(Some(format!("{}: {why}", c.path.display())));
    }
    if core::successor(&whole).is_none() {
        let why = t!("the new file is gone again").to_owned();
        lock(&app.db).set_conversion(c.id, Step::Doubtful, c.run, &why)?;
        return Ok(Some(format!("{}: {why}", c.path.display())));
    }
    match fs::remove_file(core::original(&whole, c.id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(anyhow::anyhow!(t!(
                "the kept original cannot be removed: {}",
                e
            )))
        }
        _ => {}
    }
    lock(&app.db).end_conversion(c.id)?;
    lock(&app.tdarr).done += 1;
    let folder = whole.parent().map(Path::to_path_buf);
    let _ = app.changed.send(folder.into_iter().collect());
    Ok(None)
}

/// What could be converted below a folder.
pub struct Offer {
    pub folder: String,
    pub files: Vec<(i64, PathBuf, i64)>,
    pub refused: Vec<(PathBuf, String)>,
}

fn offer(app: &App, config: &Config, folder: &str) -> Result<Offer> {
    let folder = folder.trim().trim_matches('/');
    let mut out = Offer {
        folder: folder.to_owned(),
        files: Vec::new(),
        refused: Vec::new(),
    };
    for lib in &app.libraries {
        let files = lock(&app.db).files_below(lib.id, Path::new(folder))?;
        for f in files.into_iter().filter(|f| config.tdarr.wants(&f.path)) {
            match refusal(app, config, lib, &f.path) {
                Some(why) => out.refused.push((f.path, why)),
                None => out.files.push((lib.id, f.path, f.size)),
            }
        }
    }
    Ok(out)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct TdarrQuery {
    folder: Option<String>,
}

pub(super) async fn page(
    State(app): State<Arc<App>>,
    Query(q): Query<TdarrQuery>,
    headers: HeaderMap,
) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let at = programs::address(&view.config, &headers, &app.base);
        let offer = q
            .folder
            .map(|f| offer(&app, &view.config, &f))
            .transpose()?;
        show(&app, &view, offer.as_ref(), &at, None)
    })
    .await
}

fn show(
    app: &App,
    view: &View,
    offer: Option<&Offer>,
    address: &str,
    error: Option<&str>,
) -> Result<Response> {
    let state = lock(&app.tdarr).clone();
    let all = lock(&app.db).conversions()?;
    let page = ui::tdarr::page(app, view, &state, &all, offer, address, error);
    Ok(match error {
        None => html(page),
        Some(_) => (StatusCode::BAD_REQUEST, html(page)).into_response(),
    })
}

fn typed(form: &[(String, String)], old: &Tdarr) -> Outcome<Tdarr> {
    let get = |name: &str| field(form, name).unwrap_or_default().trim().to_owned();
    let mut new = old.clone();
    match field(form, "action").unwrap_or_default() {
        "server" => {
            new.url = get("url");
            // a key belongs to its server
            let same = name_of(&new.url) == name_of(&old.url);
            new.key = match get("key") {
                _ if field(form, "forget").is_some() => String::new(),
                k if k.is_empty() && same => old.key.clone(),
                k => k,
            };
            new.folders = Vec::new();
            let lines = get("folders");
            for line in lines.lines().map(str::trim).filter(|l| !l.is_empty()) {
                let pair = mapping::ARROWS.iter().find_map(|a| line.split_once(a));
                let (here, there) = pair.ok_or_else(|| t!("There is no arrow in “{}”.", line))?;
                new.folders.push(Folder {
                    here: here.trim().to_owned(),
                    there: there.trim().to_owned(),
                });
            }
        }
        "check-with" => {
            new.check = get("library");
            new.check_new = field(form, "check_new").is_some();
        }
        _ => {
            new.convert = get("library");
            let formats = form.iter().filter(|(n, _)| n == "format");
            new.formats = formats.map(|(_, v)| v.clone()).collect();
        }
    }
    new.check_all()?;
    Ok(new)
}

/// A file of its own, for the commands in the setup.
pub(super) async fn plugin() -> Response {
    let headers = [(header::CONTENT_TYPE, "text/javascript")];
    (headers, PLUGIN).into_response()
}

pub(super) async fn save(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let view = app.fresh_view()?;
        let at = programs::address(&view.config, &headers, &app.base);
        let action = field(&form, "action").unwrap_or_default();
        let id = field(&form, "id").and_then(|i| i.parse::<i64>().ok());
        let language = i18n::current();
        let wake = |w: Wake| {
            *lock(&app.language) = language;
            let _ = app.tdarr_wake.send(w);
        };
        match action {
            "server" | "check-with" | "convert-with" => {
                let new = match typed(&form, &view.config.tdarr) {
                    Ok(n) => n,
                    Err(e) => return show(&app, &view, None, &at, Some(&e)),
                };
                if action == "server" && new.on() {
                    // the page needs its libraries at once
                    match Caller::new(&new).shelves() {
                        Ok(s) => lock(&app.tdarr).shelves = s,
                        Err(e) => return show(&app, &view, None, &at, Some(&e)),
                    }
                }
                lock(&app.tdarr).checked = None;
                app.change_config(|c| c.tdarr = new.clone())?;
                wake(Wake::Look);
            }
            "look" => wake(Wake::Look),
            "check" => wake(Wake::Check),
            "again" => {
                let config = &view.config.tdarr;
                let mut all = Vec::new();
                for lib in &app.libraries {
                    let some = lock(&app.db).damaged(lib.id)?;
                    all.extend(some.iter().filter_map(|p| config.there(&lib.path.join(p))));
                }
                let all: Vec<&str> = all.iter().map(String::as_str).collect();
                let queued = json!({"HealthCheck": "Queued"});
                if let Err(e) = Caller::new(config).update(&all, &queued) {
                    return show(&app, &view, None, &at, Some(&e));
                }
                wake(Wake::Look);
            }
            "convert" => {
                let folder = field(&form, "folder").unwrap_or_default();
                let offer = offer(&app, &view.config, folder)?;
                let shelf = shelf(&app, &view.config.tdarr, Use::Convert);
                if let Err(e) = shelf {
                    return show(&app, &view, Some(&offer), &at, Some(&e));
                }
                let files: Vec<_> = offer.files.into_iter().map(|(l, p, _)| (l, p)).collect();
                lock(&app.tdarr).preparing = Some((0, files.len()));
                wake(Wake::Convert(files));
            }
            "back" | "keep" | "clear" => decide(&app, action, id)?,
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(Redirect::to("/tdarr").into_response())
    })
    .await
}

/// What becomes of a file that is not as it should be.
fn decide(app: &App, action: &str, id: Option<i64>) -> Result<()> {
    let all = lock(&app.db).conversions()?;
    for c in all.iter().filter(|c| id.is_none_or(|i| i == c.id)) {
        let Some(lib) = app.libraries.iter().find(|l| l.id == c.library) else {
            continue;
        };
        let whole = lib.path.join(&c.path);
        match (action, c.state) {
            ("clear", Step::Failed) => lock(&app.db).end_conversion(c.id)?,
            ("keep", Step::Doubtful) => {
                fs::remove_file(core::original(&whole, c.id)).ok();
                lock(&app.db).end_conversion(c.id)?;
            }
            ("back", Step::Doubtful) => {
                core::put_back(&whole, c.id)
                    .with_context(|| t!("putting the original back").to_owned())?;
                if let Some(new) = core::successor(&whole) {
                    fs::remove_file(new)?;
                }
                lock(&app.db).end_conversion(c.id)?;
                app.request(Task::Scan);
            }
            _ => {}
        }
    }
    Ok(())
}
