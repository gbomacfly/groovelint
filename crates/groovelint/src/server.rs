//! The web server. Pages are built in `ui.rs`; this file holds state, routes and
//! the background scan.

pub mod about;
pub mod access;
pub mod activity;
pub mod analysis;
pub mod api;
pub mod backups;
mod colors;
pub mod covers;
pub mod duplicates;
pub mod export;
pub mod files;
mod folders;
pub mod groups;
pub mod help;
pub mod home_assistant;
pub mod inbox;
pub mod library;
mod listen;
mod mapping;
pub mod matching;
pub mod mcp;
pub mod nfo;
pub mod notify;
mod oidc;
mod online_covers;
mod pack;
pub mod place;
pub mod playlists;
pub mod programs;
pub mod prowlarr;
pub mod quality;
mod rename;
pub mod search;
pub mod setup;
pub mod since;
pub mod smart;
pub mod sort;
pub mod sound;
pub mod stats;
pub mod tdarr;
mod thumbs;
pub mod tidy;
mod values;

use crate::backup::Paths;
use crate::keys::Keys;
use crate::login::Login;
use crate::look::{self, Theme};
use crate::report::{report, Misplaced, Report};
use crate::ui;
use anyhow::{bail, Context, Result};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, RawQuery, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use groovelint_core::album::group;
use groovelint_core::check::{check, Covers, REQUIRED, RULES};
use groovelint_core::config::{Config, CoverSource, Feature, Ignore, Online};
use groovelint_core::cover::image_type;
use groovelint_core::db::{Column, Db, Library};
use groovelint_core::i18n::{self, Language};
use groovelint_core::journal::Plan;
use groovelint_core::notify::Event;
use groovelint_core::scan::scan;
use groovelint_core::t;
use groovelint_core::text::visible;
use groovelint_core::{apply, edit, embedded_cover, filename, genre};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tower::ServiceExt;

pub struct Options {
    pub db: Db,
    pub db_file: PathBuf,
    pub config_file: PathBuf,
    pub libraries: Vec<Library>,
    pub listen: SocketAddr,
    pub scan_hours: u32,
    /// How long a new file must be unchanged before it is sorted.
    pub settle: Duration,
    /// How often inboxes are looked at, for drives that do not report changes.
    pub inbox_poll: Duration,
    /// Names under which it may be opened without a password.
    pub hosts: Vec<String>,
    /// The path in front of all addresses, such as `/groovelint`, or empty.
    pub base: String,
    /// It runs as an app of Home Assistant.
    pub home_assistant: bool,
}

/// Everything the pages show. Replaced as a whole, never changed.
pub struct View {
    pub report: Report,
    pub config: Config,
    /// The file is broken: the last good configuration stays in use.
    pub config_error: Option<String>,
    config_time: Option<SystemTime>,
}

#[derive(Default, Clone)]
pub struct ScanState {
    pub running: bool,
    /// What is counted, such as "Reading".
    pub activity: &'static str,
    pub done: usize,
    pub total: usize,
    /// The file that was written last or is the next one.
    pub file: Option<String>,
    /// The run that is being applied or undone.
    pub run: Option<i64>,
    pub finished: Option<Instant>,
    pub errors: Vec<String>,
}

pub struct App {
    db: Mutex<Db>,
    config_file: PathBuf,
    pub libraries: Vec<Library>,
    view: RwLock<Arc<View>>,
    generation: AtomicU64,
    scan: Mutex<ScanState>,
    tasks: Sender<Task>,
    /// Runs that are being applied or undone, or wait for their turn.
    pending: Mutex<Vec<i64>>,
    /// What waits, in this order.
    queue: Mutex<Vec<Task>>,
    ended: Mutex<VecDeque<activity::Ended>>,
    news: Sender<notify::News>,
    /// Folders in which groovelint has changed something.
    changed: Sender<BTreeSet<PathBuf>>,
    asked: Mutex<programs::Results>,
    pub tdarr: Mutex<tdarr::Now>,
    pub prowlarr: Mutex<prowlarr::Now>,
    prowlarr_turn: Mutex<()>,
    pub analysis: Mutex<analysis::Job>,
    pub duplicates: Mutex<analysis::Job>,
    pub quality: Mutex<analysis::Job>,
    tdarr_wake: Sender<tdarr::Wake>,
    tdarr_pause: Duration,
    told: Mutex<notify::Results>,
    /// Runs that groovelint has started itself.
    automatic: Mutex<BTreeSet<i64>>,
    pub inbox: Mutex<inbox::Now>,
    wake: Sender<inbox::Wake>,
    /// Folders of inboxes that were there once.
    inbox_folders: Mutex<BTreeSet<PathBuf>>,
    /// When the last task ran: what has changed then is the work of groovelint.
    own: Mutex<Option<(SystemTime, SystemTime)>>,
    /// Between two scans; zero for none by themselves.
    pause: Duration,
    /// Of the last one who changed something; the threads speak it, too.
    language: Mutex<Option<&'static Language>>,
    thumbs: Mutex<thumbs::Thumbs>,
    /// Found by the last scan or created since; some may be gone.
    playlists: Mutex<Vec<playlists::Name>>,
    /// Playlists and cue sheets since the last scan, so that nobody has to search for them.
    lists: Mutex<apply::Lists>,
    /// By library: how many files the last scan has left alone, by their endings.
    pub others: Mutex<BTreeMap<i64, BTreeMap<String, usize>>>,
    exports: Mutex<export::Exports>,
    pub(crate) online: crate::online::Service,
    /// Several requests for a scan are one.
    scan_queued: AtomicBool,
    /// Only one change of the configuration or the view at a time.
    changes: Mutex<()>,
    pub login: Login,
    pub keys: Keys,
    pub oidc: crate::oidc::Client,
    /// One request to change files at a time.
    api: Mutex<()>,
    /// How often assistants call.
    calls: mcp::Calls,
    paths: Paths,
    backups: Mutex<backups::Backups>,
    backup_now: Sender<()>,
    /// The wizard was skipped, even if that could not be written down.
    welcomed: AtomicBool,
    hosts: Vec<String>,
    pub base: String,
    /// From where the pages of Home Assistant come, if it runs as its app.
    ingress: Option<std::net::IpAddr>,
}

/// Scans and changes run one after the other in a single thread, so a scan never
/// sees half of a change.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Task {
    Scan,
    Apply(i64),
    Undo(i64, Option<i64>),
    /// Writes the smart playlists.
    Lists,
    /// Keeps the database small.
    Tidy,
}

/// A panic in one request must not take down all others.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl App {
    pub fn view(&self) -> Arc<View> {
        self.view
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn progress(&self, done: usize, total: usize) {
        let mut s = lock(&self.scan);
        (s.done, s.total) = (done, total);
    }

    /// Another number whenever something has changed, so that open pages can tell.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn scan_state(&self) -> ScanState {
        let mut s = lock(&self.scan).clone();
        // also in the moment between two tasks
        if !s.running && !lock(&self.pending).is_empty() {
            s = ScanState {
                running: true,
                activity: "Changing",
                ..s
            };
        }
        s
    }

    pub fn backups(&self) -> backups::Backups {
        lock(&self.backups).clone()
    }

    pub fn exporting(&self) -> bool {
        lock(&self.exports).running.is_some()
    }

    pub fn pending(&self, run: i64) -> bool {
        lock(&self.pending).contains(&run)
    }

    fn request(&self, task: Task) {
        if matches!(task, Task::Scan) && self.scan_queued.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Task::Apply(run) | Task::Undo(run, _) = task {
            lock(&self.pending).push(run);
        }
        *lock(&self.language) = i18n::current();
        lock(&self.queue).push(task);
        // fails only if the thread is gone, which ends the program anyway
        let _ = self.tasks.send(task);
    }

    fn is_pending(&self, run: i64) -> bool {
        lock(&self.pending).contains(&run)
    }

    fn no_longer_pending(&self, run: i64) {
        let mut pending = lock(&self.pending);
        if let Some(i) = pending.iter().position(|r| *r == run) {
            pending.remove(i);
        }
    }

    /// Whether a task that was sent is still wanted.
    fn take(&self, task: Task) -> bool {
        let mut queue = lock(&self.queue);
        let at = queue.iter().position(|t| *t == task);
        at.map(|i| queue.remove(i)).is_some()
    }

    fn rebuild(&self) -> Result<()> {
        let _guard = lock(&self.changes);
        self.rebuild_locked()
    }

    fn rebuild_locked(&self) -> Result<()> {
        let old = self.view().config.clone();
        let view = build(&lock(&self.db), &self.libraries, &self.config_file, old)?;
        *self.view.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(view);
        self.generation.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// The current view; picks up a configuration edited by hand.
    fn fresh_view(&self) -> Result<Arc<View>> {
        if self.view().config_time != modified(&self.config_file) {
            self.rebuild()?;
        }
        Ok(self.view())
    }

    fn change_config(&self, change: impl FnOnce(&mut Config)) -> Result<()> {
        let _guard = lock(&self.changes);
        // read again: the file may have been edited since the page was loaded
        let mut config = Config::load(&self.config_file).map_err(anyhow::Error::msg)?;
        change(&mut config);
        config
            .validate()
            .map_err(|e| anyhow::Error::new(Refused(e)))?;
        config.save(&self.config_file).map_err(anyhow::Error::msg)?;
        self.rebuild_locked()
    }
}

fn modified(file: &Path) -> Option<SystemTime> {
    file.metadata().and_then(|m| m.modified()).ok()
}

fn build(db: &Db, libraries: &[Library], file: &Path, fallback: Config) -> Result<View> {
    let config_time = modified(file);
    let (config, config_error) = match Config::load(file) {
        Ok(c) => (c, None),
        Err(e) => (fallback, Some(e)),
    };
    Ok(View {
        report: report(db, libraries, &config)?,
        config,
        config_error,
        config_time,
    })
}

pub fn serve(o: Options) -> Result<()> {
    let folder = o.config_file.with_file_name("locales");
    for problem in i18n::load(&folder) {
        eprintln!("groovelint: language file {}", visible(&problem));
    }
    let view = build(&o.db, &o.libraries, &o.config_file, Config::default())?;
    if let Some(e) = &view.config_error {
        bail!("{e}");
    }
    let paths = Paths {
        db: o.db_file.clone(),
        config: o.config_file.clone(),
    };
    let _lock = crate::backup::lock(&paths)?;
    if _lock.is_none() {
        eprintln!("groovelint: another groovelint uses the same database");
    } else {
        crate::backup::clean_workspaces(&paths);
    }
    let login = Login::load(&o.db_file)?;
    let keys = Keys::load(&o.db_file)?;
    introduce(&o, &view.config, &login, &paths)?;
    let interrupted = apply::recover(&o.db)?;
    if interrupted > 0 {
        eprintln!("groovelint: checked {interrupted} changes that were interrupted");
    }
    o.db.resume_inbox()?;
    let pause = Duration::from_secs(u64::from(o.scan_hours) * 3600);
    let (tasks, queue) = mpsc::channel();
    let (backup_now, backup_queue) = mpsc::channel();
    let (wake, wakes) = mpsc::channel();
    let (news, new) = mpsc::channel();
    let (changed, changes) = mpsc::channel();
    let (tdarr_wake, tdarr_wakes) = mpsc::channel();
    // tests cannot wait half a minute
    let test_pause = std::env::var("GROOVELINT_TEST_TDARR").ok();
    let test_pause = test_pause.and_then(|t| t.parse().ok());
    // the threads begin before anybody has opened a page
    let language = view.config.notify.language();
    let app = Arc::new(App {
        login,
        keys,
        oidc: crate::oidc::Client::new()?,
        api: Mutex::new(()),
        calls: mcp::Calls::default(),
        backups: Mutex::new(backups::Backups {
            running: false,
            state: crate::backup::State::load(&paths),
        }),
        paths,
        backup_now,
        db: Mutex::new(o.db),
        config_file: o.config_file,
        libraries: o.libraries,
        view: RwLock::new(Arc::new(view)),
        // not the same as before a restart
        generation: AtomicU64::new(now().unsigned_abs() << 16),
        scan: Mutex::default(),
        tasks,
        pending: Mutex::default(),
        queue: Mutex::default(),
        ended: Mutex::default(),
        news,
        changed,
        asked: Mutex::default(),
        tdarr: Mutex::default(),
        prowlarr: Mutex::default(),
        prowlarr_turn: Mutex::default(),
        analysis: Mutex::default(),
        duplicates: Mutex::default(),
        quality: Mutex::default(),
        tdarr_wake,
        tdarr_pause: test_pause.map_or(tdarr::SOON, Duration::from_millis),
        told: Mutex::default(),
        automatic: Mutex::default(),
        inbox: Mutex::default(),
        inbox_folders: Mutex::default(),
        wake,
        own: Mutex::default(),
        pause,
        language: Mutex::new(language),
        thumbs: Mutex::default(),
        playlists: Mutex::default(),
        lists: Mutex::default(),
        others: Mutex::default(),
        exports: Mutex::default(),
        online: crate::online::Service::new(&o.db_file),
        scan_queued: AtomicBool::new(false),
        changes: Mutex::new(()),
        welcomed: AtomicBool::new(false),
        hosts: o.hosts,
        base: o.base,
        ingress: home_assistant::gate(o.home_assistant),
    });
    // its own connection, so that pages stay available during a scan
    let scan_db = Db::open(&o.db_file)?;
    let scanner = app.clone();
    let settle = o.settle;
    std::thread::Builder::new()
        .name("scan".into())
        .spawn(move || work(&scanner, scan_db, &queue, pause, settle))?;

    let fresh = app.clone();
    std::thread::Builder::new()
        .name("fresh".into())
        .spawn(move || library::keep_fresh(&fresh))?;

    let teller = app.clone();
    std::thread::Builder::new()
        .name("notify".into())
        .spawn(move || notify::work(&teller, &new))?;

    let cleaner = app.clone();
    std::thread::Builder::new()
        .name("tidy".into())
        .spawn(move || tidy::work(&cleaner))?;

    let converter = app.clone();
    std::thread::Builder::new()
        .name("tdarr".into())
        .spawn(move || tdarr::work(&converter, &tdarr_wakes))?;

    let programs = app.clone();
    std::thread::Builder::new()
        .name("programs".into())
        .spawn(move || programs::work(&programs, &changes))?;

    let watcher = app.clone();
    let poll = o.inbox_poll;
    std::thread::Builder::new()
        .name("inbox".into())
        .spawn(move || inbox::work(&watcher, &wakes, settle, poll))?;

    let backup_db = Db::open(&o.db_file)?;
    let keeper = app.clone();
    std::thread::Builder::new()
        .name("backup".into())
        .spawn(move || backups::work(&keeper, &backup_db, &backup_queue))?;

    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(async move {
            let listener = tokio::net::TcpListener::bind(o.listen)
                .await
                .with_context(|| format!("listening on {}", o.listen))?;
            eprintln!("groovelint: ready on http://{}", listener.local_addr()?);
            if o.home_assistant {
                let port = listener.local_addr()?.port();
                std::thread::spawn(move || home_assistant::announce(port));
            }
            tokio::select! {
                r = async { axum::serve(
                    listener,
                    outer(app).into_make_service_with_connect_info::<SocketAddr>(),
                ).await } => r?,
                () = stop_signal() => {}
            }
            Ok(())
        })
}

/// What helps to understand a log: which version, which files, which settings.
fn introduce(o: &Options, config: &Config, login: &Login, paths: &Paths) -> Result<()> {
    let say = |text: String| eprintln!("groovelint: {}", visible(&text));
    let size = |end: &str| {
        let mut path = o.db_file.as_os_str().to_owned();
        path.push(end);
        std::fs::metadata(PathBuf::from(path)).map_or(0, |m| m.len())
    };
    say(format!(
        "version {} ({} {})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    // recent changes are still in the second file
    let bytes = size("") + size("-wal");
    say(format!(
        "database {}, {}, {} changes to undo",
        o.db_file.display(),
        ui::bytes(bytes),
        o.db.undoable()?
    ));
    let found = if o.config_file.exists() {
        ""
    } else {
        " (not there yet, defaults are used)"
    };
    say(format!("configuration {}{found}", o.config_file.display()));
    for lib in &o.libraries {
        let access = if config.may_write(&lib.path) {
            "changes allowed"
        } else {
            "read-only"
        };
        let n = o.db.file_count(lib.id)?;
        say(format!(
            "music folder {}, {n} files known, {access}",
            lib.path.display()
        ));
    }
    say(match o.scan_hours {
        0 => "scan only on request".to_owned(),
        n => format!("scan every {n} hours"),
    });
    let backup = &config.backup;
    let now = crate::backup::now();
    let folder = crate::backup::folder(backup).map(|f| f.display().to_string());
    let targets: Vec<String> = folder.into_iter().chain(backup.remotes.clone()).collect();
    say(match crate::backup::next(backup, &now) {
        _ if !config.has(Feature::Backup) => "backup is switched off".to_owned(),
        Some(next) => format!(
            "backup to {}, next {}, time zone {}",
            targets.join(", "),
            next.strftime("%Y-%m-%d %H:%M"),
            now.time_zone().iana_name().unwrap_or("UTC")
        ),
        None if targets.is_empty() => "no backup: there is no target".to_owned(),
        None => "backup only by hand".to_owned(),
    });
    let last = crate::backup::State::load(paths);
    if last.failed_for(backup) && config.has(Feature::Backup) {
        say("the last backup failed, see the page for backups".to_owned());
    }
    let told: Vec<&str> = config.notify.target.iter().map(|t| &*t.name).collect();
    if !told.is_empty() {
        say(format!("notifications to {}", told.join(", ")));
    }
    let programs: Vec<&str> = config.connect.program.iter().map(|p| &*p.name).collect();
    if !programs.is_empty() {
        say(format!("tells about changes: {}", programs.join(", ")));
    }
    if config.prowlarr.on() {
        say(format!(
            "Prowlarr on {}",
            notify::server(&config.prowlarr.url)
        ));
    }
    if config.tdarr.on() {
        say(format!("Tdarr on {}", notify::server(&config.tdarr.url)));
    }
    if !backup.remotes.is_empty() && !crate::backup::has_rclone() {
        say("rclone is missing for external backups, use the image with \"-rclone\"".to_owned());
    }
    if let Some(o) = login.oidc() {
        say(format!("login through {}", o.title()));
    }
    if login.has_password() {
        say("login with password".to_owned());
    }
    if !login.needed() {
        say("no password set, everybody who reaches the port has access".to_owned());
    }
    Ok(())
}

/// As process 1 in a container, SIGTERM does nothing without a handler.
async fn stop_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let terminate = async {
        match signal(SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    tokio::select! {
        () = terminate => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

const YEAR: Duration = Duration::from_secs(365 * 86_400);

fn work(
    app: &Arc<App>,
    mut db: Db,
    queue: &mpsc::Receiver<Task>,
    pause: Duration,
    settle: Duration,
) {
    let mut task = Task::Scan;
    let mut last_scan = Instant::now();
    loop {
        let old = app.scan_state();
        let began = Instant::now();
        *lock(&app.own) = Some((SystemTime::now(), SystemTime::now() + YEAR));
        // what a scan finds is stored in English and translated when it is shown
        i18n::set(match task {
            Task::Scan => None,
            _ => *lock(&app.language),
        });
        *lock(&app.scan) = ScanState {
            running: true,
            activity: match task {
                Task::Scan => "Reading",
                Task::Apply(_) => "Changing",
                Task::Undo(..) => "Undoing",
                Task::Lists => "Changing",
                Task::Tidy => "Tidying up",
            },
            run: match task {
                Task::Scan | Task::Lists | Task::Tidy => None,
                Task::Apply(run) | Task::Undo(run, _) => Some(run),
            },
            ..ScanState::default()
        };
        let mut errors = match task {
            Task::Scan => {
                app.scan_queued.store(false, Ordering::SeqCst);
                scan_all(app, &mut db)
            }
            Task::Apply(run) => change_files(app, &mut db, run, None),
            Task::Undo(run, change) => change_files(app, &mut db, run, Some(change)),
            Task::Lists => Vec::new(),
            Task::Tidy => tidy::perform(app, &mut db),
        };
        if let Task::Apply(run) | Task::Undo(run, _) = task {
            {
                let mut s = lock(&app.scan);
                (s.activity, s.done, s.total, s.file) = ("Finishing", 0, 0, None);
            }
            let followed = playlists::follow(app, &db, run);
            errors.extend(followed.err().map(|e| format!("{e:#}")));
        }
        if let Task::Apply(run) = task {
            let sorted = sort::after(app, run);
            errors.extend(sorted.err().map(|e| format!("{e:#}")));
        }
        errors.extend(smart::write_all(app, &db));
        if let Err(e) = app.rebuild() {
            errors.push(format!("{e:#}"));
        }
        if matches!(task, Task::Scan) {
            errors.extend(nfo::automatic(app).err().map(|e| format!("{e:#}")));
        }
        let problems = app.view().report.summary.findings;
        errors.extend(
            db.remember_day(now(), problems)
                .err()
                .map(|e| e.to_string()),
        );
        for e in &errors {
            eprintln!("groovelint: {}", visible(e));
        }
        let scanned = matches!(task, Task::Scan);
        if let Task::Apply(run) = task {
            let told = app.tell_about(&db, run, &errors);
            errors.extend(told.err().map(|e| format!("{e:#}")));
        }
        if let Task::Apply(run) | Task::Undo(run, _) = task {
            let told = app.tell_programs(&db, run);
            errors.extend(told.err().map(|e| format!("{e:#}")));
        }
        // the same problem every six hours is no news
        if scanned && errors != old.errors {
            app.tell(Event::Problem, errors.clone());
        }
        let (title, link) = activity::about(app, task);
        app.ended(title, &link, began, errors.first().cloned());
        if let Task::Apply(run) | Task::Undo(run, _) = task {
            app.no_longer_pending(run);
        }
        if scanned {
            last_scan = Instant::now();
        }
        *lock(&app.scan) = ScanState {
            finished: if scanned {
                Some(last_scan)
            } else {
                old.finished
            },
            errors: if scanned || !errors.is_empty() {
                errors
            } else {
                old.errors
            },
            ..ScanState::default()
        };
        if let Some(own) = &mut *lock(&app.own) {
            own.1 = SystemTime::now();
        }
        let _ = app.wake.send(inbox::Wake::Look);
        if scanned {
            analysis::after_scan(app);
            duplicates::after_scan(app);
            quality::after_scan(app);
        }
        let mut fresh = scanned;
        task = loop {
            let next = sort::arrivals(app, settle, fresh).unwrap_or_else(|e| {
                eprintln!("groovelint: new files: {}", visible(&format!("{e:#}")));
                sort::Next::Nothing
            });
            let look = match next {
                sort::Next::Scan => break Task::Scan,
                sort::Next::In(time) => Some(time),
                sort::Next::Nothing => None,
            };
            let scan = (!pause.is_zero()).then(|| pause.saturating_sub(last_scan.elapsed()));
            let next = match look.into_iter().chain(scan).min() {
                Some(time) => queue.recv_timeout(time),
                None => queue.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match next {
                Ok(t) if app.take(t) => break t,
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    if !pause.is_zero() && last_scan.elapsed() >= pause {
                        break Task::Scan;
                    }
                    fresh = false;
                }
            }
        };
    }
}

fn scan_all(app: &App, db: &mut Db) -> Vec<String> {
    let mut errors = Vec::new();
    for lib in &app.libraries {
        match scan(db, lib, false, |done, total| app.progress(done, total)) {
            Ok(s) => {
                eprintln!(
                    "groovelint: {}: {} files, {} read, {} removed",
                    visible(&lib.path.to_string_lossy()),
                    s.files,
                    s.read,
                    s.removed
                );
                errors.extend(s.errors);
                let t = &app.view().config.tdarr;
                if t.on() && t.check_new && !t.check.is_empty() && !s.new.is_empty() {
                    let _ = app.tdarr_wake.send(tdarr::Wake::Check);
                }
                if sort::wants_new(&app.view().config, lib) {
                    errors.extend(db.add_arrivals(lib.id, &s.new).err().map(|e| e.to_string()));
                }
                let found = s.playlists.iter().chain(&s.cues).cloned().collect();
                lock(&app.lists).insert(lib.path.clone(), found);
                lock(&app.others).insert(lib.id, s.others);
                let mut all = lock(&app.playlists);
                all.retain(|(l, _)| *l != lib.id);
                all.extend(s.playlists.into_iter().map(|p| (lib.id, p)));
            }
            Err(e) => errors.push(e.to_string()),
        }
    }
    errors
}

/// `undo`: a single change or, with `Some(None)`, the whole run.
fn change_files(app: &App, db: &mut Db, run: i64, undo: Option<Option<i64>>) -> Vec<String> {
    // asked again right before: the permission may have been withdrawn since
    let config = match Config::load(&app.config_file) {
        Ok(c) => c,
        Err(e) => return vec![e],
    };
    let writable = |library: &Path| config.may_write(library);
    let adopts = |path: &Path| {
        config.has(Feature::Inbox) && groovelint_core::inbox::is_handed_over(&config.inbox, path)
    };
    let doing = if undo.is_none() {
        "Changing"
    } else {
        "Undoing"
    };
    let progress = |step: apply::Step<'_>| {
        let mut s = lock(&app.scan);
        (s.activity, s.done, s.total, s.file) = match step {
            apply::Step::Checking(done, total) => ("Checking", done, total, None),
            apply::Step::Changing(done, total, file) => {
                let file = file.map(|f| f.to_string_lossy().into_owned());
                (doing, done, total, file)
            }
        };
    };
    let lists = playlists::and_cues(app);
    let (name, result) = match undo {
        None => (
            "changed",
            apply::apply_with(db, run, config.id3v1, &lists, adopts, writable, progress),
        ),
        Some(only) => (
            "restored",
            apply::undo_with(db, run, only, &lists, writable, progress),
        ),
    };
    match result {
        Ok(o) => {
            eprintln!("groovelint: {} files {name}, {} failed", o.done, o.failed);
            for (library, from, to) in &o.moved {
                if let Some(all) = lock(&app.lists).get_mut(library) {
                    let own = all.iter_mut().filter(|p| *p == from);
                    own.for_each(|p| p.clone_from(to));
                }
            }
            let remembered = match undo {
                Some(Some(_)) => Ok(()), // a single file says nothing about the rule
                _ if o.done == 0 => Ok(()),
                _ => remember_genres(app, db, run, undo.is_none()),
            };
            let followed = sort::exceptions_follow(app, db, &o.moved);
            let errors = remembered.err().into_iter().chain(followed.err());
            errors.map(|e| format!("{e:#}")).collect()
        }
        Err(e) => {
            // the file in progress must not be stuck until the next start
            let mut errors = vec![e.to_string()];
            errors.extend(apply::recover(db).err().map(|e| e.to_string()));
            errors
        }
    }
}

fn remember_genres(app: &App, db: &Db, run: i64, applied: bool) -> Result<()> {
    let Some(run) = db.run(run)? else {
        return Ok(());
    };
    let Some((target, sources)) = run.remember.split_last() else {
        return Ok(());
    };
    app.change_config(|c| {
        if applied {
            genre::remember(&mut c.genre_map, sources, target);
        } else {
            genre::forget(&mut c.genre_map, sources, target);
        }
    })
}

/// Under a path, that has to be gone before the routes are looked up.
fn outer(app: Arc<App>) -> Router {
    let inner = router(app.clone());
    if app.base.is_empty() && app.ingress.is_none() {
        return inner;
    }
    Router::new().fallback(move |request: Request| {
        let (inner, request) = (inner.clone(), place::enter(&app, request));
        async move { inner.oneshot(request).await }
    })
}

fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/folder", get(folder))
        .route("/folder/about", get(about::online))
        .route("/folders", get(folders::list))
        .route("/values", get(values::list))
        .route("/folder/change", post(rename::in_folder))
        .route("/cover", get(cover))
        .route("/covers", get(covers::overview).post(covers::plan_all))
        .route("/covers/online", post(online_covers::change))
        .route("/match", get(matching::overview).post(matching::change))
        .route("/match/album", get(matching::album).post(matching::decide))
        .route("/match/part", get(matching::part))
        .route("/sound", get(sound::show).post(sound::change))
        .route("/cover/online", get(online_covers::picture))
        .route(
            "/cover/edit",
            get(covers::edit)
                .post(covers::plan)
                .layer(DefaultBodyLimit::max(covers::MAX_UPLOAD)),
        )
        .route("/image", get(covers::image))
        .route("/thumb", get(thumbs::show))
        .route("/listen", get(listen::listen))
        .route("/library", get(library::index))
        .route("/library/show", get(library::show))
        .route("/library/find", get(library::find))
        .route("/library/found", get(library::found))
        .route(
            "/library/countries",
            get(library::countries).post(library::look_up),
        )
        .route(
            "/library/online",
            get(library::online).post(library::change),
        )
        .route("/library/picture", get(library::picture))
        .route("/library/refresh", post(library::refresh))
        .route("/files", get(files::browse))
        .route("/files/show", post(files::show))
        .route("/files/change", post(files::change))
        .route("/files/outcome", get(files::outcome))
        .route("/files/suggest", get(files::suggest))
        .route("/files/field", get(files::new_field))
        .route("/files/name", post(files::from_name))
        .route("/files/rename", post(rename::one))
        .route("/picture/{run}/{hash}", get(covers::picture))
        .route("/search", get(search::page))
        .route("/settings", get(settings).post(save_settings))
        .route("/ignore", post(ignore))
        .route("/unignore", post(unignore))
        .route("/scan", post(start_scan))
        .route("/genres", get(genres).post(plan_genres))
        .route("/statistics", get(stats::page))
        .route("/nfo", get(nfo::page).post(nfo::act))
        .route("/genres/mapping", get(mapping::page).post(mapping::save))
        .route("/genres/again", post(plan_known_genres))
        .route("/filenames", get(filenames).post(plan_filenames))
        .route("/groups", get(groups::page).post(groups::save))
        .route("/groups/run", post(groups::run))
        .route("/analysis", get(analysis::page).post(analysis::act))
        .route("/quality", get(quality::page).post(quality::act))
        .route("/duplicates", get(duplicates::page).post(duplicates::act))
        .route(
            "/duplicates/trash",
            get(duplicates::trash).post(duplicates::empty),
        )
        .route("/database", get(tidy::page).post(tidy::save))
        .route("/help", get(help::index))
        .route("/help/{chapter}", get(help::chapter))
        .route("/tdarr/Tdarr_Plugin_groovelint_flac.js", get(tdarr::plugin))
        .route("/prowlarr", get(prowlarr::page).post(prowlarr::save))
        .route("/prowlarr/get", post(prowlarr::get))
        .route("/prowlarr/state", get(prowlarr::state))
        .route("/tdarr", get(tdarr::page).post(tdarr::save))
        .route("/programs", get(programs::page).post(programs::save))
        .route("/hook/{key}", post(programs::hook).put(programs::hook))
        .route("/notify", get(notify::page).post(notify::save))
        .route("/inbox", get(inbox::page).post(inbox::act))
        .route("/inbox/edit", get(inbox::edit).post(inbox::save))
        .route("/fix", post(groups::fix))
        .route("/sort", get(sort::page).post(sort::save))
        .route("/sort/album", post(sort::album))
        .route("/sort/after", post(sort::after_run))
        .route("/playlists", get(playlists::index))
        .route("/playlists/show", get(playlists::show))
        .route("/playlists/download", get(playlists::download))
        .route("/playlists/change", post(playlists::change))
        .route("/playlists/repair", post(playlists::repair_all))
        .route("/playlists/automatic", post(smart::save))
        .route("/playlists/smart", get(smart::page))
        .route("/playlists/settings", post(playlists::save_settings))
        .route("/export", get(export::page))
        .route("/export/list", get(export::list))
        .route("/export/copy", get(export::edit).post(export::save))
        .route("/export/preview", get(export::preview))
        .route("/export/start", post(export::start))
        .route("/export/stop", post(export::stop))
        .route("/changes", get(runs))
        .route("/changes/since", get(since::page).post(since::undo))
        .route("/changes/{run}", get(run).post(run_action))
        .route("/changes/{run}/text/{hash}", get(nfo::text))
        .route("/status", get(status))
        .route("/activity", get(activity::page).post(activity::drop))
        .route("/look", get(colors::page).post(change_look))
        .route("/login", get(access::login_page).post(access::login))
        .route("/login/oidc", get(oidc::start))
        .route("/login/oidc/back", get(oidc::back))
        .route("/access/oidc", post(oidc::save))
        .route("/access/oidc/try", get(oidc::attempt))
        .route("/logout", post(access::logout))
        .route("/access", get(access::page).post(access::set_password))
        .route("/backup", get(backups::page).post(backups::save))
        .route("/backup/now", post(backups::start))
        .route("/backup/add", post(backups::add))
        .route("/backup/remove", post(backups::remove))
        .route("/backup/test", post(backups::test))
        .route("/backup/file/{name}", get(backups::download))
        .route("/api", get(api::page).post(api::save))
        .route("/ai", get(mcp::page).post(mcp::save))
        .route("/mcp", post(mcp::answer).fallback(mcp::only_post))
        .route("/api/report", get(api_report))
        .nest(api::ROOT, api::routes())
        .route("/health", get(|| async { "ok" }))
        .route("/static/colors.css", get(colors::css))
        .route("/look/colors", post(colors::save))
        .route("/static/{file}", get(static_file))
        .route("/setup", get(setup::start))
        .route("/setup/{step}", get(setup::page).post(setup::save))
        .route("/setup-skip", post(setup::skip))
        .layer(middleware::from_fn_with_state(
            app.clone(),
            setup::only_wanted,
        ))
        // before everything else but packing
        .layer(middleware::from_fn_with_state(app.clone(), access::protect))
        .layer(middleware::from_fn(look::choose))
        .layer(middleware::from_fn(place::leave))
        .layer(middleware::from_fn(pack::pack))
        .with_state(app)
}

struct AppError(anyhow::Error);

/// What somebody has typed is not possible. That is no failure of groovelint.
#[derive(Debug)]
struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let Some(Refused(why)) = self.0.downcast_ref() {
            let page = html(ui::message(t!("Not saved"), why));
            return (StatusCode::BAD_REQUEST, page).into_response();
        }
        let text = format!("{:#}", self.0);
        eprintln!("groovelint: {}", visible(&text));
        let page = Html(ui::message(t!("Something went wrong"), &text).into_string());
        (StatusCode::INTERNAL_SERVER_ERROR, page).into_response()
    }
}

type Reply = Result<Response, AppError>;

/// Database and disk work must not block the few async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T, AppError> {
    let look = look::now();
    Ok(tokio::task::spawn_blocking(move || look::within(look, work)).await??)
}

fn html(page: maud::Html) -> Response {
    Html(page.into_string()).into_response()
}

fn not_found(text: &str) -> Response {
    let page = Html(ui::message(t!("Not found"), text).into_string());
    (StatusCode::NOT_FOUND, page).into_response()
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Filter {
    pub rule: String,
    pub q: String,
    pub page: usize,
}

async fn index(State(app): State<Arc<App>>, uri: Uri, Query(filter): Query<Filter>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        if setup::is_new(&app, &view, &uri) {
            return Ok(Redirect::to("/setup/music").into_response());
        }
        Ok(html(ui::index(&app, &view, &filter)))
    })
    .await
}

#[derive(Deserialize)]
struct FolderQuery {
    lib: i64,
    folder: String,
    #[serde(default)]
    sort: Column,
    desc: Option<String>,
}

async fn folder(State(app): State<Arc<App>>, Query(q): Query<FolderQuery>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let Some(lib) = app.libraries.iter().find(|l| l.id == q.lib) else {
            return Ok(not_found(t!("This music folder is unknown.")));
        };
        let path = Path::new(&q.folder);
        let (files, covers, misplaced) = {
            let db = lock(&app.db);
            // whether a place is free depends on all files
            let all = match view.config.sort.check {
                true => db.files(lib.id)?,
                false => Vec::new(),
            };
            let misplaced = Misplaced::new(&lib.path, &all, &view.config);
            (db.files_below(lib.id, path)?, db.covers(lib.id)?, misplaced)
        };
        let covers = Covers::new(&covers);
        // subfolders are albums of their own
        let albums: Vec<_> = group(&files)
            .into_iter()
            .filter(|a| a.folder == path)
            .map(|a| {
                let mut findings = check(&a, &covers, &view.config);
                findings.extend(misplaced.finding(&a, &view.config));
                (a, findings)
            })
            .collect();
        if albums.is_empty() {
            return Ok(not_found(t!(
                "There is no music in this folder (any more)."
            )));
        }
        // a look into a few files is enough to know who works with them
        let some = albums.iter().flat_map(|(a, _)| &a.files).take(5);
        let place = ui::FolderPlace {
            lib,
            folder: &q.folder,
            sort: q.sort,
            desc: q.desc.is_some(),
            locked: !view.config.may_write(&lib.path),
            traktor: some
                .into_iter()
                .any(|f| edit::knows_traktor(&lib.path.join(&f.path))),
        };
        Ok(html(ui::folder(&app, &view, &place, &albums)))
    })
    .await
}

/// Only sends pictures the scan has found, so no path from outside is opened.
async fn cover(State(app): State<Arc<App>>, Query(q): Query<FolderQuery>) -> Reply {
    blocking(move || {
        let Some(lib) = app.libraries.iter().find(|l| l.id == q.lib) else {
            return Ok(StatusCode::NOT_FOUND.into_response());
        };
        let folder = Path::new(&q.folder);
        let (files, covers) = {
            let db = lock(&app.db);
            (db.files_below(lib.id, folder)?, db.covers(lib.id)?)
        };
        let file = covers
            .iter()
            .filter(|c| c.path.parent() == Some(folder))
            .max_by_key(|c| c.pixels);
        let data = match file {
            Some(c) => std::fs::read(lib.path.join(&c.path)).ok(),
            None => files
                .iter()
                .find(|f| f.track.as_ref().is_ok_and(|t| t.embedded_pictures > 0))
                .and_then(|f| embedded_cover(&lib.path.join(&f.path))),
        };
        Ok(send_image(data, "no-cache"))
    })
    .await
}

/// A file for the visitor to keep.
fn attachment(name: &str, kind: &'static str, data: Vec<u8>) -> Response {
    // old browsers get a plain name, all others the real one
    let plain = |c: char| {
        if c.is_ascii_alphanumeric() || " .-_()".contains(c) {
            c
        } else {
            '_'
        }
    };
    let simple: String = name.chars().map(plain).collect();
    let encoded: String = name
        .bytes()
        .map(|b| match b {
            b if b.is_ascii_alphanumeric() || b".-_".contains(&b) => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect();
    let headers = [
        (header::CONTENT_TYPE, kind.to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{simple}\"; filename*=UTF-8''{encoded}"),
        ),
    ];
    (headers, data).into_response()
}

/// Only what is a picture is sent as one.
fn send_image(data: Option<Vec<u8>>, cache: &'static str) -> Response {
    match data.and_then(|d| Some((image_type(&d)?, d))) {
        Some((kind, data)) => {
            let headers = [(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, cache)];
            (headers, data).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn settings(State(app): State<Arc<App>>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        Ok(ui::settings(&app, &view))
    });
    Ok(html(page.await?))
}

fn fields(body: &Bytes) -> Vec<(String, String)> {
    form_urlencoded::parse(body).into_owned().collect()
}

fn field<'a>(form: &'a [(String, String)], name: &str) -> Option<&'a str> {
    form.iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
        .filter(|v| !v.is_empty())
}

fn unticked<'a>(
    form: &[(String, String)],
    name: &str,
    all: impl Iterator<Item = &'a str>,
) -> Vec<&'a str> {
    let ticked = |value: &str| form.iter().any(|(n, v)| n == name && v == value);
    all.filter(|v| !ticked(v)).collect()
}

fn rules_from(form: &[(String, String)]) -> Vec<String> {
    let off = unticked(form, "rule", RULES.iter().map(|(rule, _)| *rule));
    off.into_iter().map(str::to_owned).collect()
}

fn tags_from(form: &[(String, String)]) -> Vec<String> {
    let off = unticked(form, "tag", REQUIRED.iter().map(|(tag, _)| *tag));
    let tags = REQUIRED.iter().map(|(tag, _)| *tag);
    tags.filter(|t| !off.contains(t))
        .map(str::to_owned)
        .collect()
}

fn features_from(form: &[(String, String)]) -> Vec<Feature> {
    let off = unticked(form, "feature", Feature::ALL.iter().map(|f| f.name()));
    let mut all = Feature::ALL.to_vec();
    all.retain(|f| off.contains(&f.name()));
    all
}

fn writable_from(form: &[(String, String)]) -> Vec<String> {
    let chosen = form.iter().filter(|(n, _)| n == "writable");
    chosen.map(|(_, v)| v.clone()).collect()
}

/// Why one of the newly allowed folders cannot be changed.
fn refused_folder(app: &App, writable: &[String]) -> Option<String> {
    let allowed = &app.view().config.writable;
    let mut new = writable.iter().filter(|w| !allowed.contains(w));
    new.find_map(|folder| {
        let e = edit::folder_writable(Path::new(folder)).err()?;
        Some(t!("{}: {}. In Docker, the folder must be mounted without :ro and the user in docker-compose.yaml needs write permission.", folder, e))
    })
}

async fn save_settings(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let has = |name: &str, value: &str| form.iter().any(|(n, v)| n == name && v == value);
    let number = |name: &str| field(&form, name).and_then(|v| v.parse::<u32>().ok());
    let (Some(percent), Some(pixels)) = (
        number("min_album_percent").filter(|p| *p <= 100),
        number("min_cover_pixels"),
    ) else {
        let page = ui::message(
            t!("Not saved"),
            t!("Please enter whole numbers, percent up to 100."),
        );
        return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
    };
    let disabled = rules_from(&form);
    let required_tags = tags_from(&form);
    // forms of scripts from before there were features
    let features = field(&form, "features").map(|_| features_from(&form));
    let genres = field(&form, "genres")
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .map(str::to_owned)
        .collect();
    let check_case = has("check_case", "on");
    let always_album_artist = has("always_album_artist", "on");
    let writable = writable_from(&form);
    // the same for what comes from the internet
    let online = field(&form, "online_language").map(|language| {
        let server = field(&form, "online_server").unwrap_or("https://musicbrainz.org");
        let on = has("online", "on");
        let days = field(&form, "refresh_days").and_then(|d| d.trim().parse().ok());
        let refresh = has("refresh", "on");
        let covers = CoverSource::ALL.into_iter();
        let covers: Vec<_> = covers.filter(|s| has("covers", s.id())).collect();
        let (language, server) = (language.trim().to_lowercase(), server.trim().to_owned());
        let forget = has("acoustid_off", "on");
        // an empty field means: as it was
        let key = |name| {
            let new = field(&form, name).unwrap_or_default().trim();
            (!new.is_empty()).then(|| new.to_owned())
        };
        let (program, user) = (key("acoustid_key"), key("acoustid_user"));
        move |o: &mut Online| {
            for (to, new) in [(&mut o.acoustid_key, program), (&mut o.acoustid_user, user)] {
                match new {
                    _ if forget => to.clear(),
                    Some(new) => *to = new,
                    None => {}
                }
            }
            o.enabled = on;
            o.language = language;
            o.musicbrainz = server;
            o.refresh_days = days.unwrap_or(o.refresh_days).min(3650);
            o.refresh = refresh;
            o.covers = covers;
        }
    });
    let sync = field(&form, "id3v1").unwrap_or("off").to_owned();
    let sync = serde_json::from_value(sync.into()).unwrap_or_default();
    let refused = blocking(move || {
        if let Some(e) = refused_folder(&app, &writable) {
            return Ok(Some(e));
        }
        app.change_config(|c| {
            c.writable = writable;
            c.id3v1 = sync;
            if let Some(off) = features {
                c.features_off = off;
            }
            if let Some(set) = online {
                set(&mut c.online);
            }
            c.disabled = disabled;
            c.required_tags = required_tags;
            c.genres = genres;
            c.always_album_artist = always_album_artist;
            c.check_case = check_case;
            c.min_album_percent = percent as u8;
            c.min_cover_pixels = pixels;
        })?;
        Ok(None)
    })
    .await?;
    if let Some(e) = refused {
        return Ok((
            StatusCode::BAD_REQUEST,
            html(ui::message(t!("Not saved"), &e)),
        )
            .into_response());
    }
    Ok(Redirect::to("/settings").into_response())
}

fn exception(form: &[(String, String)]) -> Ignore {
    let get = |name| field(form, name).map(str::to_owned);
    Ignore {
        rule: get("rule"),
        folder: get("folder"),
        artist: get("artist"),
    }
}

/// Only back to our own pages.
fn back(form: &[(String, String)]) -> Response {
    let to = field(form, "back").unwrap_or("/");
    Redirect::to(access::local(to)).into_response()
}

async fn ignore(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let entry = exception(&form);
    if entry.folder.is_none() && entry.artist.is_none() {
        return Ok(StatusCode::BAD_REQUEST.into_response());
    }
    blocking(move || {
        app.change_config(|c| {
            if !c.ignore.contains(&entry) {
                c.ignore.push(entry);
            }
        })
    })
    .await?;
    Ok(back(&form))
}

async fn unignore(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let entry = exception(&form);
    blocking(move || app.change_config(|c| c.ignore.retain(|i| *i != entry))).await?;
    Ok(back(&form))
}

async fn start_scan(State(app): State<Arc<App>>, body: Bytes) -> Response {
    app.request(Task::Scan);
    // the page that follows should already show it
    tokio::time::sleep(Duration::from_millis(100)).await;
    back(&fields(&body))
}

async fn genres(State(app): State<Arc<App>>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        Ok(ui::genres(&app, &view))
    });
    Ok(html(page.await?))
}

fn now() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed.map_or(0, |d| d.as_secs() as i64)
}

/// Creates the preview. Nothing is changed yet.
fn plan(
    app: &App,
    map: &BTreeMap<String, String>,
    keep_others: bool,
    folder: &str,
    title: &str,
    remember: &[String],
) -> Result<Option<i64>> {
    let mut plans: Vec<Plan> = Vec::new();
    let mut db = lock(&app.db);
    for lib in &app.libraries {
        let files = db.files(lib.id)?;
        plans.extend(genre::plan(
            &lib.path,
            &files,
            Path::new(folder),
            map,
            keep_others,
        ));
    }
    if plans.is_empty() {
        return Ok(None);
    }
    Ok(Some(db.add_run(title, now(), remember, &plans)?))
}

fn to_run(run: Option<i64>) -> Response {
    match run {
        Some(id) => Redirect::to(&format!("/changes/{id}")).into_response(),
        None => html(ui::message(
            t!("Nothing to do"),
            t!("No file needs this change (any more)."),
        )),
    }
}

/// A preview made while files are changing would list only those not done yet.
fn still_changing(app: &App) -> Option<Response> {
    let run = *lock(&app.pending).first()?;
    Some((StatusCode::CONFLICT, html(ui::still_changing(run))).into_response())
}

async fn plan_genres(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = fields(&body);
    let target = field(&form, "target").unwrap_or_default().trim().to_owned();
    let sources: BTreeSet<String> = form
        .iter()
        .filter(|(n, v)| n == "genre" && *v != target)
        // stands for tracks without a genre
        .map(|(_, v)| v.clone())
        .collect();
    if target.is_empty() || target.chars().any(char::is_control) || sources.is_empty() {
        let page = ui::message(
            t!("Nothing selected"),
            t!("Please select at least one genre and enter the genre they should get."),
        );
        return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
    }
    let keep_others = field(&form, "others") != Some("replace");
    let remember = field(&form, "remember").is_some();
    let folder = folder_field(&form);
    let run = blocking(move || {
        let sources: Vec<String> = sources.into_iter().collect();
        let map = sources.iter().map(|s| (s.clone(), target.clone()));
        let names = sources.iter().map(|s| match s.as_str() {
            "" => t!("no genre"),
            s => s,
        });
        let mut title = format!("{} → {target}", names.collect::<Vec<_>>().join(", "));
        if !folder.is_empty() {
            title += &format!(" {}", t!("in {}", folder));
        }
        let map = map.collect();
        let mut remembered = Vec::new();
        if remember {
            remembered = sources;
            remembered.push(target);
        }
        plan(&app, &map, keep_others, &folder, &title, &remembered)
    })
    .await?;
    Ok(to_run(run))
}

/// Merged genres that have come back with new files.
async fn plan_known_genres(State(app): State<Arc<App>>) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let run = blocking(move || {
        let map = app.fresh_view()?.config.genre_map.clone();
        plan(&app, &map, true, "", t!("Genres merged before"), &[])
    });
    Ok(to_run(run.await?))
}

/// Relative to the music folder, without slashes at the ends.
fn folder_field(form: &[(String, String)]) -> String {
    let folder = field(form, "folder").unwrap_or_default();
    folder.trim().trim_matches('/').to_owned()
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FilenamesQuery {
    folder: String,
}

async fn filenames(State(app): State<Arc<App>>, Query(q): Query<FilenamesQuery>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        let mut unmatched = Vec::new();
        let db = lock(&app.db);
        for lib in &app.libraries {
            let files = db.files(lib.id)?;
            let options = filename::Options::default();
            let found = filename::plan(&lib.path, &files, Path::new(""), &options);
            unmatched.extend(found.unmatched.into_iter().map(|f| (lib.id, f)));
        }
        drop(db);
        Ok(ui::filenames(&app, &view, &q.folder, &unmatched))
    });
    Ok(html(page.await?))
}

async fn plan_filenames(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = fields(&body);
    let folder = folder_field(&form);
    let custom = field(&form, "custom")
        .map(str::trim)
        .filter(|c| !c.is_empty());
    let text = custom.or(field(&form, "pattern")).unwrap_or_default();
    let pattern = match text {
        "" => None,
        text => match filename::Pattern::parse(text) {
            Ok(p) => Some(p),
            Err(e) => {
                let page = ui::message(t!("This pattern does not work"), &e);
                return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
            }
        },
    };
    let options = filename::Options {
        pattern,
        overwrite: field(&form, "overwrite").is_some(),
        drop_brackets: field(&form, "brackets").is_some(),
    };
    let mut title = match text {
        "" => t!("Tags from file names").to_owned(),
        text => t!("Tags from {}", text),
    };
    if !folder.is_empty() {
        title += &format!(" {}", t!("in {}", folder));
    }
    let config = app.view().config.clone();
    let (run, unmatched) = blocking(move || {
        let mut plans = Vec::new();
        let mut unmatched = Vec::new();
        for lib in &app.libraries {
            let files = lock(&app.db).files(lib.id)?;
            let o = filename::plan(&lib.path, &files, Path::new(&folder), &options);
            plans.extend(o.plans);
            unmatched.extend(o.unmatched.into_iter().map(|f| (lib.id, f)));
        }
        if !unmatched.is_empty() {
            title += &format!(" {}", t!("({} names do not fit)", unmatched.len()));
        }
        let run = match plans.is_empty() {
            true => None,
            false => Some(lock(&app.db).add_run(&title, now(), &[], &plans)?),
        };
        Ok((run, unmatched))
    })
    .await?;
    if run.is_none() && !unmatched.is_empty() {
        return Ok(html(ui::no_name_fits(&config, &unmatched)));
    }
    Ok(to_run(run))
}

async fn runs(State(app): State<Arc<App>>, Query(q): Query<PageQuery>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        let db = lock(&app.db);
        let pages = db.run_count()?.div_ceil(ui::PER_PAGE).max(1);
        let page = q.page.min(pages - 1);
        let runs = db.runs(page * ui::PER_PAGE, ui::PER_PAGE)?;
        drop(db);
        Ok(ui::runs(&app, &view, &runs, page, pages))
    });
    Ok(html(page.await?))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PageQuery {
    page: usize,
}

async fn run(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<i64>,
    Query(q): Query<PageQuery>,
) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let db = lock(&app.db);
        let Some(run) = db.run(id)? else {
            return Ok(not_found(t!("This change does not exist (any more).")));
        };
        let changes = db.changes(id, q.page.saturating_mul(ui::PER_PAGE), ui::PER_PAGE)?;
        let folders = db.new_folders(id)?;
        let later = run.started && db.runs_since(run.applied)?.iter().any(|r| r.id != id);
        // older ones do not say what is where now
        let newest = db.runs(0, 1)?.first().is_some_and(|r| r.id == id);
        drop(db);
        let elsewhere = match newest && !app.scan_state().running {
            true => sort::elsewhere(&app, &view.config, &run)?,
            false => 0,
        };
        let around = ui::Around { elsewhere, later };
        let page = ui::run(&app, &view, &run, &changes, &folders, q.page, &around);
        Ok(html(page))
    })
    .await
}

async fn run_action(State(app): State<Arc<App>>, UrlPath(id): UrlPath<i64>, body: Bytes) -> Reply {
    let form = fields(&body);
    let change = field(&form, "change").and_then(|c| c.parse().ok());
    let here = format!("/changes/{id}");
    if online_covers::fills(&app, id) {
        let text = t!("groovelint is still looking for covers for this preview. Wait until it is done, or stop it on the page “Covers”.");
        let page = html(ui::message(t!("Not finished yet"), text));
        return Ok((StatusCode::CONFLICT, page).into_response());
    }
    let to = match (field(&form, "action"), change) {
        (Some("apply"), _) => {
            // a double click is one request
            if !app.pending(id) {
                app.request(Task::Apply(id));
            }
            here
        }
        (Some("undo"), change) => {
            app.request(Task::Undo(id, change));
            here
        }
        (Some("toggle"), Some(change)) => {
            blocking(move || Ok(lock(&app.db).toggle_change(change)?)).await?;
            return Ok(back(&form));
        }
        (Some("discard"), _) => {
            blocking(move || Ok(lock(&app.db).discard_run(id)?)).await?;
            "/changes".to_owned()
        }
        _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
    };
    // the page that follows should already show it
    tokio::time::sleep(Duration::from_millis(100)).await;
    Ok(Redirect::to(&to).into_response())
}

fn json(value: &impl serde::Serialize) -> Reply {
    let kind = [(header::CONTENT_TYPE, "application/json")];
    Ok((kind, serde_json::to_vec(value)?).into_response())
}

async fn status(State(app): State<Arc<App>>) -> Reply {
    let s = app.scan_state();
    json(&serde_json::json!({
        "running": s.running,
        // as text: JavaScript rounds large numbers
        "generation": app.generation().to_string(),
        "done": s.done,
        "total": s.total,
        "text": ui::scan_text(&s),
        "run": s.run,
        "jobs": app.busy(),
        "pending": *lock(&app.pending),
        "backup": app.backups().running,
        "export": lock(&app.exports).text(),
        "errors": s.errors,
    }))
}

async fn api_report(State(app): State<Arc<App>>) -> Reply {
    let view = blocking(move || app.fresh_view()).await?;
    json(&view.report)
}

/// The texts the scripts need, with a function to get them.
fn script_texts(base: &str) -> String {
    let scripts = SCRIPTS.iter().flat_map(|(_, s)| s.split("_(\"").skip(1));
    let keys: BTreeSet<&str> = scripts.filter_map(|s| Some(s.split_once('"')?.0)).collect();
    let texts: BTreeMap<&str, &str> = keys.into_iter().map(|k| (k, i18n::tr(k))).collect();
    let texts = serde_json::to_string(&texts).unwrap_or_else(|_| "{}".to_owned());
    include_str!("texts.js")
        .replace("\"\"/*base*/", &format!("\"{base}\""))
        .replace("{}/*texts*/", &texts)
}

async fn change_look(body: Bytes) -> Response {
    let form = fields(&body);
    let theme = Theme::parse(field(&form, "theme").unwrap_or_default());
    // empty: the one of the browser
    let language = field(&form, "language").and_then(i18n::find);
    let mut answer = back(&form);
    for (name, value) in [
        (look::THEME, theme.id()),
        (look::LANGUAGE, language.map_or("", |l| &l.code)),
    ] {
        let cookie = format!("{name}={value}; Path=/; SameSite=Lax; Max-Age=31536000");
        if let Ok(v) = HeaderValue::from_str(&cookie) {
            answer.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    answer
}

const SCRIPTS: [(&str, &str); 5] = [
    ("app.js", include_str!("app.js")),
    ("files.js", include_str!("files.js")),
    ("playlist.js", include_str!("playlist.js")),
    ("smart.js", include_str!("smart.js")),
    ("player.js", include_str!("player.js")),
];

async fn static_file(
    place: Option<Extension<place::Place>>,
    UrlPath(file): UrlPath<String>,
) -> Response {
    let script = SCRIPTS.iter().find(|(name, _)| *name == file);
    let texts;
    let (kind, text) = match file.as_str() {
        "style.css" => ("text/css", include_str!("style.css")),
        "texts.js" => {
            texts = script_texts(place.as_ref().map_or("", |p| &p.base));
            ("text/javascript", texts.as_str())
        }
        _ if script.is_some() => ("text/javascript", script.map_or("", |s| s.1)),
        "icon.svg" => ("image/svg+xml", include_str!("icon.svg")),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "max-age=3600"),
    ];
    (headers, text.to_owned()).into_response()
}

pub fn health(listen: SocketAddr) -> Result<ExitCode> {
    // if it only listens on one address, it does not answer on any other
    let address = match listen.ip().is_unspecified() {
        true => SocketAddr::from(([127, 0, 0, 1], listen.port())),
        false => listen,
    };
    let timeout = Duration::from_secs(3);
    let mut s = TcpStream::connect_timeout(&address, timeout)?;
    s.set_read_timeout(Some(timeout))?;
    s.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut answer = String::new();
    s.read_to_string(&mut answer)?;
    if !answer.starts_with("HTTP/1.1 200") {
        bail!("unexpected answer from {address}");
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_websites_are_refused() {
        let check = |origin: Option<&'static str>, host: &'static str| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, HeaderValue::from_static(host));
            if let Some(o) = origin {
                h.insert(header::ORIGIN, HeaderValue::from_static(o));
            }
            access::same_origin(&h)
        };
        assert!(check(Some("http://nas:3230"), "nas:3230"));
        assert!(check(
            Some("https://music.example.org"),
            "music.example.org"
        ));
        assert!(check(
            Some("https://music.example.org"),
            "music.example.org:3230"
        ));
        assert!(check(Some("http://[::1]:3230"), "[::1]:3230"));
        assert!(check(None, "nas:3230"));
        assert!(!check(Some("https://evil.example"), "nas:3230"));
        assert!(!check(Some("null"), "nas:3230"));
    }

    #[test]
    fn redirects_stay_here() {
        let to = |b: &str| {
            let r = back(&[("back".into(), b.into())]);
            r.headers()[header::LOCATION].to_str().unwrap().to_owned()
        };
        assert_eq!(to("/folder?lib=1&folder=a"), "/folder?lib=1&folder=a");
        for bad in ["https://evil.example", "//evil.example", "/\\evil.example"] {
            assert_eq!(to(bad), "/");
        }
    }
}
