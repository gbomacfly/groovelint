//! Notices changes in the music folders, and tags and sorts what lands in an inbox.
//!
//! All of this happens in one thread of its own. It only plans; files are changed by the
//! same runs as everywhere else, one after the other, and each can be undone.

use super::*;
use crate::ui::inbox as page_of;
use ::notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use groovelint_core::db::{File, Stage};
use groovelint_core::inbox::{self as core, Inbox, Outcome, Target};
use groovelint_core::sort::{self as sorting, Which};
use groovelint_core::{is_audio, is_related, matching as matcher, walk, Stamp};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// A long copy is not worth more than one look per minute.
const LONGEST: Duration = Duration::from_secs(60);
/// Files are often written in several steps, even with no time to be quiet.
const SHORTEST: Duration = Duration::from_secs(5);
/// If MusicBrainz does not answer.
const AGAIN: Duration = Duration::from_secs(15 * 60);
/// Paths that are looked at one by one; with more, a scan is as fast.
const MOST_PATHS: usize = 5_000;
/// Files in the preview of an inbox.
const SHOWN: usize = 300;
/// Endings of files that are still on their way.
const PARTIAL: [&str; 7] = [
    "part",
    "crdownload",
    "tmp",
    "!qb",
    "aria2",
    "partial",
    "download",
];

pub(crate) enum Wake {
    /// A task has ended, or the rules have changed.
    Look,
    /// Something has happened to these.
    Files(Vec<PathBuf>),
}

#[derive(Debug, Clone, Default)]
pub enum Watching {
    #[default]
    Off,
    On,
    /// Not everything can be watched, and why.
    Partly(String),
}

#[derive(Clone, Default)]
pub struct Now {
    pub watching: Watching,
    /// When files will have been quiet for long enough.
    pub next: Option<Instant>,
    /// Asking MusicBrainz: albums done and all.
    pub asking: Option<(usize, usize)>,
    pub problem: Option<String>,
}

/// Whether the rules of an inbox hold for a file.
pub(super) fn is_in(config: &Config, path: &Path) -> bool {
    config.has(Feature::Inbox) && core::of(&config.inbox, path).is_some_and(|i| !i.paused)
}

pub(super) fn work(app: &Arc<App>, queue: &mpsc::Receiver<Wake>, settle: Duration, poll: Duration) {
    let mut watcher: Option<RecommendedWatcher> = None;
    let mut seen: HashSet<PathBuf> = HashSet::new();
    // the first and the last change that has not been looked at
    let mut since: Option<(Instant, Instant)> = None;
    let mut look = true;
    let mut polled = Instant::now();
    let quiet = settle.min(Duration::from_secs(10));
    loop {
        i18n::set(*lock(&app.language));
        let on = app.view().config.has(Feature::Inbox);
        if on && watcher.is_none() {
            let (new, state) = watch(app);
            watcher = new;
            lock(&app.inbox).watching = state;
        } else if !on && watcher.is_some() {
            watcher = None;
            *lock(&app.inbox) = Now::default();
        }

        let next = lock(&app.inbox).next;
        let now = Instant::now();
        let due = since.map(|(first, last)| (last + quiet).min(first + LONGEST));
        let wait = [due, next, (!poll.is_zero()).then(|| polled + poll)]
            .into_iter()
            .flatten()
            .min()
            .map_or(LONGEST, |t| t.saturating_duration_since(now).min(LONGEST));
        let first = match queue.recv_timeout(wait) {
            Ok(w) => Some(w),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        for w in first.into_iter().chain(queue.try_iter()) {
            match w {
                Wake::Look => look = true,
                Wake::Files(files) => {
                    let now = Instant::now();
                    since = Some((since.map_or(now, |s| s.0), now));
                    if seen.len() < MOST_PATHS {
                        seen.extend(files);
                    }
                }
            }
        }
        if !on {
            (since, look) = (None, false);
            seen.clear();
            continue;
        }
        // a task that runs changes files itself; it wakes this thread when it is done
        if app.scan_state().running || !lock(&app.queue).is_empty() {
            continue;
        }
        let now = Instant::now();
        let ripe = |(first, last): (Instant, Instant)| (last + quiet).min(first + LONGEST) <= now;
        if since.is_some_and(ripe) {
            since = None;
            let paths = std::mem::take(&mut seen);
            if paths.len() >= MOST_PATHS || is_news(app, &paths) {
                app.request(Task::Scan);
                continue;
            }
        }
        if !poll.is_zero() && polled.elapsed() >= poll {
            polled = Instant::now();
            if has_news(app) {
                app.request(Task::Scan);
                continue;
            }
        }
        if look || next.is_some_and(|t| t <= now) {
            look = false;
            let result = pass(app, settle);
            let mut state = lock(&app.inbox);
            state.asking = None;
            let old = state.problem.take();
            match result {
                Ok(p) => (state.next, state.problem) = (p.next.map(|d| now + d), p.problem),
                Err(e) => {
                    let e = format!("{e:#}");
                    eprintln!("groovelint: inbox: {}", visible(&e));
                    (state.next, state.problem) = (Some(now + AGAIN), Some(e));
                }
            }
            if let Some(p) = state.problem.clone().filter(|p| Some(p) != old.as_ref()) {
                app.tell(Event::Problem, vec![format!("{}: {p}", t!("Inbox"))]);
            }
        }
    }
}

/// The system reports changes in all music folders. It cannot for network drives, and
/// only for a limited number of folders.
fn watch(app: &Arc<App>) -> (Option<RecommendedWatcher>, Watching) {
    let wake = app.wake.clone();
    let made = ::notify::recommended_watcher(move |event: ::notify::Result<::notify::Event>| {
        let Ok(event) = event else { return };
        if !matches!(event.kind, EventKind::Access(_)) {
            let _ = wake.send(Wake::Files(event.paths));
        }
    });
    let mut watcher = match made {
        Ok(w) => w,
        Err(e) => return (None, Watching::Partly(e.to_string())),
    };
    let mut state = Watching::On;
    for lib in &app.libraries {
        if let Err(e) = watcher.watch(&lib.path, RecursiveMode::Recursive) {
            let why = match e.kind {
                ::notify::ErrorKind::MaxFilesWatch => {
                    t!("this system allows too few watched folders (fs.inotify.max_user_watches)")
                        .to_owned()
                }
                _ => e.to_string(),
            };
            let path = lib.path.to_string_lossy();
            eprintln!(
                "groovelint: not everything in {} can be watched: {}",
                visible(&path),
                visible(&why)
            );
            state = Watching::Partly(format!("{path}: {why}"));
        }
    }
    (Some(watcher), state)
}

/// Whether something has changed that the database does not know. Changes by groovelint
/// itself are in there already.
fn is_news(app: &App, paths: &HashSet<PathBuf>) -> bool {
    let own = *lock(&app.own);
    let by_us = |p: &Path| {
        let Ok(s) = Stamp::of(p) else { return false };
        let at = UNIX_EPOCH + Duration::from_nanos(s.ctime_ns.max(0) as u64);
        // file systems are not exact to the millisecond
        let margin = Duration::from_secs(1);
        own.is_some_and(|(from, to)| at + margin >= from && at <= to + margin)
    };
    for lib in &app.libraries {
        let hidden = |p: &Path| p.iter().any(|c| c.to_string_lossy().starts_with('.'));
        let here: Vec<&Path> = paths
            .iter()
            .filter_map(|p| p.strip_prefix(&lib.path).ok())
            .filter(|p| !hidden(p))
            .collect();
        if here.is_empty() {
            continue;
        }
        let Ok(known) = lock(&app.db).stamps(lib.id) else {
            return true;
        };
        let news = |p: &&Path| {
            let full = lib.path.join(p);
            if full.is_dir() {
                // the folder itself is reported for every change in it, so only what is
                // directly in there counts; a new folder may hold more
                let inside = walk(&full).audio;
                return inside
                    .iter()
                    .any(|e| known.get(&p.join(&e.path)) != Some(&e.stamp));
            }
            match Stamp::of(&full) {
                Ok(s) if is_audio(p) => known.get(*p) != Some(&s),
                Ok(_) => is_related(p) && !by_us(&full),
                // gone: a file, or a folder with files
                Err(_) => known.contains_key(*p) || known.keys().any(|k| k.starts_with(p)),
            }
        };
        if here.iter().any(news) {
            return true;
        }
    }
    false
}

/// The same for the inboxes by looking, as network drives report nothing.
fn has_news(app: &App) -> bool {
    let config = &app.view().config;
    app.libraries.iter().any(|lib| {
        config.inbox.iter().filter(|i| !i.paused).any(|i| {
            let folder = Path::new(&i.folder);
            let root = lib.path.join(folder);
            if !root.is_dir() {
                return false;
            }
            let Ok(known) = lock(&app.db).files_below(lib.id, folder) else {
                return false;
            };
            let found = walk(&root);
            let there: HashMap<PathBuf, Stamp> = found
                .audio
                .into_iter()
                .map(|e| (folder.join(e.path), e.stamp))
                .collect();
            let stamps = lock(&app.db).stamps(lib.id).unwrap_or_default();
            there.len() != known.len() || there.iter().any(|(p, s)| stamps.get(p) != Some(s))
        })
    })
}

#[derive(Default)]
struct Pass {
    next: Option<Duration>,
    problem: Option<String>,
}

impl Pass {
    fn wait(&mut self, d: Duration) {
        self.next = Some(self.next.map_or(d, |n| n.min(d)));
    }
}

/// Files of an inbox in a music folder.
struct Here<'a> {
    inbox: &'a Inbox,
    lib: &'a Library,
    /// All files of the music folder.
    all: Rc<Vec<File>>,
}

impl Here<'_> {
    /// In the inbox itself, without what a download client has not finished.
    fn inside(&self, config: &Config) -> Vec<File> {
        let mine = |f: &&File| {
            core::of(&config.inbox, &f.path) == Some(self.inbox) && !core::is_unfinished(&f.path)
        };
        self.all.iter().filter(mine).cloned().collect()
    }

    /// In the folder for unclear ones, where this inbox has put them.
    fn aside(&self, stages: &Stages) -> Vec<File> {
        let unclear = &self.inbox.unclear;
        let mine = |f: &&File| {
            !unclear.is_empty()
                && f.path.starts_with(unclear)
                && stages.get(&f.uid).is_some_and(|s| s.0 == Stage::Unclear)
        };
        self.all.iter().filter(mine).cloned().collect()
    }
}

type Stages = HashMap<i64, (Stage, String)>;

fn each_inbox<'a>(app: &'a App, config: &'a Config) -> Result<Vec<Here<'a>>> {
    let mut out = Vec::new();
    for lib in app.libraries.iter().filter(|l| config.may_write(&l.path)) {
        let mut all: Option<Rc<Vec<File>>> = None;
        for inbox in config.inbox.iter().filter(|i| !i.paused) {
            let db = lock(&app.db);
            let empty = |folder: &str| -> Result<bool> {
                Ok(folder.is_empty() || db.files_below(lib.id, Path::new(folder))?.is_empty())
            };
            if empty(&inbox.folder)? && empty(&inbox.unclear)? {
                continue;
            }
            let all = match &all {
                Some(a) => a.clone(),
                None => all.insert(Rc::new(db.files(lib.id)?)).clone(),
            };
            out.push(Here { inbox, lib, all });
        }
    }
    Ok(out)
}

/// How long nothing has changed in the folder of an album; zero if something in there is
/// still being written.
fn quiet_for(folder: &Path, deep: bool) -> Duration {
    let depth = if deep { usize::MAX } else { 1 };
    let now = SystemTime::now();
    let mut least = Duration::MAX;
    for e in walkdir::WalkDir::new(folder).min_depth(1).max_depth(depth) {
        let Ok(e) = e else { return Duration::ZERO };
        if !e.file_type().is_file() {
            continue;
        }
        let ending = e.path().extension().unwrap_or_default().to_string_lossy();
        if PARTIAL.contains(&&*ending.to_lowercase()) {
            return Duration::ZERO;
        }
        let Ok(s) = Stamp::of(e.path()) else {
            return Duration::ZERO;
        };
        let at = UNIX_EPOCH + Duration::from_nanos(s.ctime_ns.max(0) as u64);
        // a clock that is wrong must not keep a file waiting forever
        least = least.min(now.duration_since(at).unwrap_or(Duration::MAX));
    }
    least
}

fn needed(inbox: &Inbox, settle: Duration) -> Duration {
    let minutes = Duration::from_secs(u64::from(inbox.quiet_minutes) * 60);
    minutes.max(settle.min(SHORTEST))
}

/// One look at all inboxes. At most one run begins; it wakes the thread again.
fn pass(app: &App, settle: Duration) -> Result<Pass> {
    let mut out = Pass::default();
    // read again: the permission may have been withdrawn
    let config = Config::load(&app.config_file).map_err(anyhow::Error::msg)?;
    if config.inbox.iter().all(|i| i.paused) {
        return Ok(out);
    }
    keep_folders(app, &config);
    lock(&app.db).clean_inbox()?;
    let stages = lock(&app.db).inbox()?;
    for here in each_inbox(app, &config)? {
        if one(app, &config, &here, &stages, settle, &mut out)? {
            break;
        }
    }
    Ok(out)
}

/// An empty folder goes when its last file has been sorted. An inbox has to stay, or
/// nobody could put anything in there again.
fn keep_folders(app: &App, config: &Config) {
    let only = app.libraries.len() == 1;
    let mut known = lock(&app.inbox_folders);
    for lib in app.libraries.iter().filter(|l| config.may_write(&l.path)) {
        // not on a drive that is not there right now
        let there = std::fs::read_dir(&lib.path).is_ok_and(|mut d| d.next().is_some());
        for i in config.inbox.iter().filter(|i| !i.paused && there) {
            let folder = lib.path.join(&i.folder);
            if folder.is_dir() {
                known.insert(folder);
            } else if only || known.contains(&folder) {
                if let Err(e) = groovelint_core::edit::new_folder(&lib.path, &folder) {
                    eprintln!("groovelint: inbox: {}", visible(&e));
                }
            }
        }
    }
}

/// Whether a run or a scan has been asked for.
fn one(
    app: &App,
    config: &Config,
    here: &Here<'_>,
    stages: &Stages,
    settle: Duration,
    out: &mut Pass,
) -> Result<bool> {
    let (inbox, lib) = (here.inbox, here.lib);
    let stage = |f: &File| stages.get(&f.uid).map(|s| s.0);
    let mut inside = here.inside(config);
    // what has been put back stays
    inside.retain(|f| stage(f) != Some(Stage::Done));
    let known = lock(&app.db).stamps(lib.id)?;
    let mut ready: Vec<File> = Vec::new();
    for a in &group(&inside) {
        let folder = lib.path.join(&a.folder);
        let quiet = quiet_for(&folder, a.folder != Path::new(&inbox.folder));
        // in the middle of the work, only groovelint itself has changed something
        let begun = |f: &&File| matches!(stage(f), Some(Stage::Tagged | Stage::Matched));
        let needed = match a.files.iter().all(begun) {
            true => Duration::ZERO,
            false => needed(inbox, settle),
        };
        if quiet < needed {
            out.wait((needed - quiet).max(Duration::from_secs(1)));
            continue;
        }
        let same =
            |f: &&File| Stamp::of(&lib.path.join(&f.path)).ok().as_ref() == known.get(&f.path);
        if !a.files.iter().all(same) {
            app.request(Task::Scan);
            return Ok(true);
        }
        ready.extend(a.files.iter().map(|f| (*f).clone()));
    }

    // first the tags
    let new: Vec<&File> = ready.iter().filter(|f| stage(f).is_none()).collect();
    if !new.is_empty() {
        let plans = core::tags(&lib.path, &new, inbox, config);
        mark(app, &new, Stage::Tagged)?;
        if start(app, &t!("Inbox {}: tags", inbox.folder), &plans)? {
            return Ok(true);
        }
    }

    // then the sound, for those that have no name
    if inbox.sound && config.online.can_listen() && config.has(Feature::Matching) {
        let nameless = |f: &&File| {
            let empty = |v: &Option<String>| v.as_ref().is_none_or(|v| v.trim().is_empty());
            let open = stage(f).is_none_or(|s| s < Stage::Matched);
            let track = f.track.as_ref();
            open && track.is_ok_and(|t| empty(&t.title) || empty(&t.artist)) && sound::can_hear(f)
        };
        let open: Vec<&File> = ready.iter().filter(nameless).collect();
        let mut plans = Vec::new();
        let mut failed = false;
        for (n, f) in open.iter().enumerate() {
            lock(&app.inbox).asking = Some((n, open.len()));
            match sound::sure_names(app, config, &lib.path, f) {
                Ok(p) => plans.extend(p),
                Err(e) => {
                    out.problem = Some(e);
                    out.wait(AGAIN);
                    failed = true;
                    break;
                }
            }
        }
        lock(&app.inbox).asking = None;
        if start(
            app,
            &t!("Inbox {}: recognized by sound", inbox.folder),
            &plans,
        )? {
            return Ok(true);
        }
        if failed {
            // those with a name need not wait for the others
            ready.retain(|f| !nameless(&f));
        }
    }

    // then MusicBrainz, which can add more
    let asks = inbox.musicbrainz && config.online.enabled && config.has(Feature::Matching);
    if asks {
        let open: Vec<File> = ready
            .iter()
            .filter(|f| stage(f).is_none_or(|s| s < Stage::Matched))
            .cloned()
            .collect();
        let albums = group(&open);
        let mut plans = Vec::new();
        for (n, a) in albums.iter().enumerate() {
            lock(&app.inbox).asking = Some((n, albums.len()));
            if matching::possible(a) && !matcher::is_matched(a) {
                let folder = a.folder.to_string_lossy();
                let title = a.title.as_deref().unwrap_or_default();
                match matching::sure_tags(app, config, (lib.id, &folder, title)) {
                    Ok(p) => plans.extend(p),
                    Err(e) => {
                        out.problem = Some(e);
                        out.wait(AGAIN);
                        // the others would only fail as well
                        ready.retain(|f| stage(f).is_some_and(|s| s >= Stage::Matched));
                        break;
                    }
                }
            }
            mark(app, &a.files, Stage::Matched)?;
        }
        lock(&app.inbox).asking = None;
        if start(
            app,
            &t!("Inbox {}: tags of MusicBrainz", inbox.folder),
            &plans,
        )? {
            return Ok(true);
        }
    }

    // and to their places
    let aside = here.aside(stages);
    let Some(sort) = inbox.templates(config) else {
        let all: Vec<&File> = ready.iter().collect();
        mark(app, &all, Stage::Done)?;
        return Ok(false);
    };
    let some: HashSet<PathBuf> = ready.iter().chain(&aside).map(|f| f.path.clone()).collect();
    if some.is_empty() {
        return Ok(false);
    }
    let sorted = sorting::plan_but(&lib.path, &here.all, &sort, Which::New(&some), |p| {
        config.is_fixed(&lib.path, p)
    });
    let sorted = sorted.map_err(anyhow::Error::msg)?;
    let why: HashMap<&PathBuf, &String> = sorted.left_out.iter().map(|(p, w)| (p, w)).collect();
    let (stay, go): (Vec<&File>, Vec<&File>) = ready
        .iter()
        .chain(&aside)
        .partition(|f| why.contains_key(&f.path));
    let paths: Vec<PathBuf> = go.iter().map(|f| f.path.clone()).collect();
    lock(&app.db).forget_arrivals(lib.id, &paths)?;
    mark(app, &go, Stage::Done)?;
    let notes: Vec<(i64, &str)> = stay
        .iter()
        .map(|f| (f.uid, why[&f.path].as_str()))
        .filter(|(uid, w)| {
            let old = stages.get(uid);
            old.is_none_or(|(s, note)| *s != Stage::Unclear || note != w)
        })
        .collect();
    lock(&app.db).set_inbox(&notes, Stage::Unclear)?;
    // another reason is no news, the file was unclear before
    let first: Vec<(&File, &str)> = stay
        .iter()
        .filter(|f| stage(f) != Some(Stage::Unclear))
        .map(|f| (*f, why[&f.path].as_str()))
        .collect();
    app.tell_unclear(&first);
    let mut plans = sorted.plans;
    if !inbox.unclear.is_empty() {
        let stay: Vec<PathBuf> = stay
            .iter()
            .filter(|f| inbox.holds(&f.path))
            .map(|f| f.path.clone())
            .collect();
        plans.extend(core::set_aside(&lib.path, &here.all, &stay, inbox));
    }
    start(app, &t!("Inbox {}: sort", inbox.folder), &plans)
}

fn mark(app: &App, files: &[&File], stage: Stage) -> Result<()> {
    let files: Vec<(i64, &str)> = files.iter().map(|f| (f.uid, "")).collect();
    Ok(lock(&app.db).set_inbox(&files, stage)?)
}

fn start(app: &App, title: &str, plans: &[Plan]) -> Result<bool> {
    if plans.is_empty() {
        return Ok(false);
    }
    let run = lock(&app.db).add_run(title, now(), &[], plans)?;
    lock(&app.automatic).insert(run);
    app.request(Task::Apply(run));
    Ok(true)
}

/// What the page shows of an inbox.
#[derive(Default)]
pub struct Content {
    pub waiting: usize,
    /// In folders of downloads that are not finished or have failed.
    pub unfinished: usize,
    /// Library, path and reason.
    pub unclear: Vec<(i64, PathBuf, String)>,
    pub back: Vec<(i64, PathBuf)>,
}

fn contents(app: &App, config: &Config) -> Result<Vec<Content>> {
    let stages = lock(&app.db).inbox()?;
    let mut out = Vec::new();
    for inbox in &config.inbox {
        let mut c = Content::default();
        for lib in &app.libraries {
            let db = lock(&app.db);
            let mut files = db.files_below(lib.id, Path::new(&inbox.folder))?;
            files.retain(|f| core::of(&config.inbox, &f.path) == Some(inbox));
            if !inbox.unclear.is_empty() {
                let aside = db.files_below(lib.id, Path::new(&inbox.unclear))?;
                let mine = |f: &File| stages.get(&f.uid).is_some_and(|s| s.0 == Stage::Unclear);
                files.extend(aside.into_iter().filter(mine));
            }
            for f in files {
                if core::is_unfinished(&f.path) {
                    c.unfinished += 1;
                    continue;
                }
                match stages.get(&f.uid) {
                    Some((Stage::Unclear, why)) => c.unclear.push((lib.id, f.path, why.clone())),
                    Some((Stage::Done, _)) if inbox.sort == Target::Stay => {}
                    Some((Stage::Done, _)) => c.back.push((lib.id, f.path)),
                    _ => c.waiting += 1,
                }
            }
        }
        out.push(c);
    }
    Ok(out)
}

pub(super) async fn page(State(app): State<Arc<App>>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let contents = contents(&app, &view.config)?;
        let state = lock(&app.inbox).clone();
        Ok(html(page_of::page(&app, &view, &contents, &state)))
    })
    .await
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Edit {
    folder: String,
}

pub(super) async fn edit(State(app): State<Arc<App>>, Query(q): Query<Edit>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let old = view.config.inbox.iter().find(|i| i.folder == q.folder);
        if old.is_none() && !q.folder.is_empty() {
            return Ok(not_found(t!("This inbox does not exist (any more).")));
        }
        let inbox = old.cloned().unwrap_or_default();
        let map = mapping::to_text(&inbox.genre_map);
        let form = page_of::Form {
            old: &q.folder,
            map: &map,
            error: None,
            preview: None,
        };
        Ok(html(page_of::edit(&app, &view, &inbox, &form)))
    })
    .await
}

type Typed = (Inbox, Option<String>);

fn typed(form: &[(String, String)], old: Option<&Inbox>, view: &View) -> Typed {
    let get = |name: &str| field(form, name).unwrap_or_default().trim().to_owned();
    let on = |name: &str| field(form, name).is_some();
    let path = |name: &str| get(name).trim_matches('/').to_owned();
    let map = mapping::from_text(&get("map"), view);
    let inbox = Inbox {
        folder: path("folder"),
        paused: old.is_some_and(|o| o.paused),
        quiet_minutes: get("quiet").parse::<u32>().unwrap_or(5).min(10_000),
        names: on("names"),
        pattern: get("pattern"),
        drop_brackets: on("brackets"),
        genre: get("genre"),
        genre_map: map.clone().unwrap_or_default(),
        group: get("group"),
        musicbrainz: on("musicbrainz"),
        sound: on("sound"),
        sort: Target::ALL
            .into_iter()
            .find(|t| t.id() == get("sort"))
            .unwrap_or_default(),
        unclear: path("unclear"),
    };
    let error = map.err().or_else(|| inbox.check().err());
    (inbox, error)
}

/// Saves the rules, or shows what they would do.
pub(super) async fn save(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let view = app.fresh_view()?;
        let name = field(&form, "old").unwrap_or_default().to_owned();
        let old = view.config.inbox.iter().position(|i| i.folder == name);
        let (inbox, mut error) = typed(&form, old.map(|i| &view.config.inbox[i]), &view);
        let taken = |c: &Config| {
            let others = c.inbox.iter().filter(|i| i.folder != name);
            others.into_iter().any(|i| i.folder == inbox.folder)
        };
        if error.is_none() && taken(&view.config) {
            error = Some(t!(
                "there are two inboxes {}",
                format!("{:?}", inbox.folder)
            ));
        }
        let preview = match (&error, field(&form, "action")) {
            (None, Some("save")) => None,
            (None, _) => Some(show(&app, &view.config, &inbox)?),
            _ => None,
        };
        if error.is_some() || preview.is_some() {
            let map = field(&form, "map").unwrap_or_default();
            let status = match error {
                Some(_) => StatusCode::BAD_REQUEST,
                None => StatusCode::OK,
            };
            let form = page_of::Form {
                old: &name,
                map,
                error: error.as_deref(),
                preview: preview.as_deref(),
            };
            let page = page_of::edit(&app, &view, &inbox, &form);
            return Ok((status, html(page)).into_response());
        }
        app.change_config(|c| match c.inbox.iter_mut().find(|i| i.folder == name) {
            Some(i) => *i = inbox,
            None => c.inbox.push(inbox),
        })?;
        let _ = app.wake.send(Wake::Look);
        Ok(Redirect::to("/inbox").into_response())
    })
    .await
}

/// What the rules would do with what is in the folder now.
fn show(app: &App, config: &Config, inbox: &Inbox) -> Result<Vec<(i64, Outcome)>> {
    let mut out = Vec::new();
    let mut inboxes = config.inbox.clone();
    inboxes.retain(|i| i.folder != inbox.folder);
    inboxes.push(inbox.clone());
    for lib in &app.libraries {
        let all = lock(&app.db).files(lib.id)?;
        let mine =
            |f: &&File| core::of(&inboxes, &f.path) == Some(inbox) && !core::is_unfinished(&f.path);
        let some: HashSet<PathBuf> = all
            .iter()
            .filter(mine)
            .take(SHOWN)
            .map(|f| f.path.clone())
            .collect();
        if some.is_empty() {
            continue;
        }
        let found = core::preview(&lib.path, &all, &some, inbox, config);
        let found = found.map_err(anyhow::Error::msg)?;
        out.extend(found.into_iter().map(|o| (lib.id, o)));
    }
    Ok(out)
}

/// The buttons beside an inbox.
pub(super) async fn act(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let folder = field(&form, "folder").unwrap_or_default().to_owned();
        let view = app.fresh_view()?;
        let Some(inbox) = view.config.inbox.iter().find(|i| i.folder == folder) else {
            return Ok(not_found(t!("This inbox does not exist (any more).")));
        };
        match field(&form, "action").unwrap_or_default() {
            "remove" => app.change_config(|c| c.inbox.retain(|i| i.folder != folder))?,
            action @ ("pause" | "resume") => app.change_config(|c| {
                for i in c.inbox.iter_mut().filter(|i| i.folder == folder) {
                    i.paused = action == "pause";
                }
            })?,
            "again" => {
                let mut db = lock(&app.db);
                let mut uids = Vec::new();
                for lib in &app.libraries {
                    let mut files = db.files_below(lib.id, Path::new(&folder))?;
                    files.retain(|f| core::of(&view.config.inbox, &f.path) == Some(inbox));
                    uids.extend(files.iter().map(|f| f.uid));
                }
                db.forget_inbox(&uids)?;
            }
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        let _ = app.wake.send(Wake::Look);
        Ok(Redirect::to("/inbox").into_response())
    })
    .await
}
