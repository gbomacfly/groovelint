//! Duplicates: listens to files in the background, shows what is the same, and looks after
//! the trash.

use super::analysis::{calm, threads, Job};
use super::files::store_plans;
use super::*;
use crate::online::Progress;
use groovelint_core::db::File;
use groovelint_core::duplicates::{
    self, candidates, Candidate, Duplicates, Goes, Group, Kind, Verdict,
};
use groovelint_core::quality::{self, Finding};
use groovelint_core::sound::supported;
use groovelint_core::trash::Item;
use groovelint_core::{t, text};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicUsize;

pub const GROUPS: usize = 50;
const DAY: i64 = 86_400;

fn can_hear(f: &File) -> bool {
    let long = f.track.as_ref().is_ok_and(|t| t.duration_ms >= 10_000);
    f.uid != 0 && long && supported(&f.path)
}

fn all_files(app: &App, db: &Db) -> Result<Vec<(i64, File)>> {
    let mut out = Vec::new();
    for l in &app.libraries {
        out.extend(db.files(l.id)?.into_iter().map(|f| (l.id, f)));
    }
    Ok(out)
}

fn lengths(files: &[(i64, File)]) -> HashMap<i64, i64> {
    let one = |(_, f): &(i64, File)| Some((f.uid, f.track.as_ref().ok()?.duration_ms));
    files.iter().filter_map(one).collect()
}

/// What was found, with the files it is about.
pub struct Found {
    pub files: Vec<(i64, File)>,
    pub quality: Vec<groovelint_core::sound::Quality>,
    pub fixed: Vec<bool>,
    /// What the check of quality has found.
    pub findings: Vec<Vec<Finding>>,
    pub groups: Vec<Group>,
    pub heard: usize,
    pub total: usize,
    /// Groups about which somebody has said that they are none.
    pub apart: usize,
}

fn find(app: &App, config: &Config) -> Result<Found> {
    let (files, sounds, verdicts, apart, checked, fine) = {
        let db = lock(&app.db);
        let files = all_files(app, &db)?;
        let sounds = db.prints(&lengths(&files))?;
        let checked = match config.has(Feature::Quality) {
            true => db.checked()?,
            false => HashMap::new(),
        };
        (
            files,
            sounds,
            db.verdicts()?,
            db.known_apart()?,
            checked,
            db.fine()?,
        )
    };
    let total = files.iter().filter(|(_, f)| can_hear(f)).count();
    let known = |f: &File| sounds.get(&f.uid);
    let heard = files
        .iter()
        .filter(|(_, f)| can_hear(f) && known(f).is_some());
    let heard = heard.count();
    let quality = files.iter().map(|(_, f)| known(f).map(|s| s.quality));
    let quality: Vec<_> = quality.map(Option::unwrap_or_default).collect();
    let root = |id: i64| app.libraries.iter().find(|l| l.id == id);
    let fixed = |(id, f): &(i64, File)| {
        root(*id).is_none_or(|l| config.is_fixed(&l.path, &f.path) || !config.may_write(&l.path))
    };
    let fixed: Vec<bool> = files.iter().map(fixed).collect();
    let findings = |(_, f): &(i64, File)| match fine.contains(&f.uid) {
        true => Vec::new(),
        false => quality::findings(f, checked.get(&f.uid), &config.quality),
    };
    let findings: Vec<Vec<Finding>> = files.iter().map(findings).collect();
    let fake = |f: &Finding| match f {
        Finding::Fake(rate) | Finding::Inflated(rate) => Some(*rate),
        _ => None,
    };
    let cut = |f: &File| {
        let known = checked.get(&f.uid).filter(|c| c.fits(f));
        known.map_or(0, |c| c.cut)
    };
    let all: Vec<Candidate<'_>> = files
        .iter()
        .enumerate()
        .map(|(i, (library, file))| Candidate {
            library: *library,
            file,
            quality: quality[i],
            fixed: fixed[i],
            fake: findings[i].iter().find_map(fake),
            cut: cut(file),
            broken: findings[i].iter().any(|f| f.is_damage()),
        })
        .collect();
    let groups = duplicates::groups(&all, &verdicts, &apart, &config.duplicates);
    Ok(Found {
        groups,
        heard,
        total,
        quality,
        fixed,
        findings,
        apart: apart.len(),
        files,
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Place {
    show: String,
    page: usize,
}

pub fn kind_of(name: &str) -> Kind {
    match name {
        "look" => Kind::Look,
        "albums" => Kind::Albums,
        _ => Kind::Same,
    }
}

pub struct Shown {
    pub found: Found,
    pub kind: Kind,
    pub page: usize,
    pub job: Job,
    /// Number and size of what is in the trash.
    pub trash: (usize, u64),
}

pub(super) async fn page(State(app): State<Arc<App>>, Query(q): Query<Place>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let found = find(&app, &view.config)?;
        let trash = lock(&app.db).trash()?;
        let shown = Shown {
            found,
            kind: kind_of(&q.show),
            page: q.page.min(1 << 32),
            job: lock(&app.duplicates).clone(),
            trash: (trash.len(), trash.iter().map(|i| i.size).sum()),
        };
        Ok(html(ui::duplicates::page(&app, &view, &shown)))
    })
    .await
}

fn lines(form: &[(String, String)], name: &str) -> Vec<String> {
    let text = field(form, name).unwrap_or_default();
    let all = text.split(['\n', ',']).map(|l| l.trim().trim_matches('/'));
    all.filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

fn settings(form: &[(String, String)]) -> Duplicates {
    let formats = lines(form, "formats").into_iter();
    let formats = formats.map(|f| f.trim_start_matches('.').to_lowercase());
    Duplicates {
        automatic: field(form, "automatic").is_some(),
        folders: lines(form, "folders"),
        formats: formats.collect(),
        trash_days: field(form, "trash_days")
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or(0),
    }
}

pub(super) async fn act(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let action = field(&form, "action").unwrap_or_default().to_owned();
    if matches!(action.as_str(), "chosen" | "all") {
        if let Some(r) = still_changing(&app) {
            return Ok(r);
        }
    }
    blocking(move || {
        let show = field(&form, "show").unwrap_or_default();
        let kind = kind_of(show);
        let back = ui::duplicates::url(kind, 0);
        if let Some(uids) = field(&form, "apart") {
            let uids: Vec<i64> = uids.split(',').filter_map(|u| u.parse().ok()).collect();
            lock(&app.db).no_duplicates(&uids)?;
            return Ok(Redirect::to(&back).into_response());
        }
        match action.as_str() {
            "stop" => lock(&app.duplicates).progress.stop = true,
            "listen" => start(&app)?,
            "forget" => lock(&app.db).forget_no_duplicates()?,
            "settings" => {
                let new = settings(&form);
                if let Err(e) = new.check() {
                    let page = html(ui::message(t!("Not saved."), &e));
                    return Ok((StatusCode::BAD_REQUEST, page).into_response());
                }
                app.change_config(|c| c.duplicates = new.clone())?;
            }
            // only where one is as good as the other
            "all" if kind == Kind::Same => return preview(&app, kind, None),
            "chosen" => {
                let chosen = form.iter().filter(|(n, _)| n == "f");
                let chosen = chosen.filter_map(|(_, v)| v.parse().ok()).collect();
                return preview(&app, kind, Some(&chosen));
            }
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(Redirect::to(&back).into_response())
    })
    .await
}

/// `chosen`: the uids that should go; `None`: everything but the best of each group.
fn preview(app: &App, kind: Kind, chosen: Option<&HashSet<i64>>) -> Result<Response> {
    let config = app.fresh_view()?.config.clone();
    let found = find(app, &config)?;
    let root = |i: usize| {
        let l = app.libraries.iter().find(|l| l.id == found.files[i].0);
        l.map_or(Path::new(""), |l| l.path.as_path())
    };
    let (mut goes, mut left) = (Vec::new(), Vec::new());
    for g in found.groups.iter().filter(|g| g.kind == kind) {
        let wanted = |place: usize, i: usize| {
            !found.fixed[i]
                && match chosen {
                    Some(c) => c.contains(&found.files[i].1.uid),
                    None => place > 0,
                }
        };
        let (mut gone, mut stay) = (Vec::new(), Vec::new());
        for (place, i) in g.files.iter().enumerate() {
            match wanted(place, *i) {
                true => gone.push(*i),
                false => stay.push(*i),
            }
        }
        let Some(best) = stay.first() else {
            let name = found.files[g.files[0]].1.path.display().to_string();
            left.push(t!("{}: one of them has to stay", name));
            continue;
        };
        let path = |i: usize| found.files[i].1.path.as_path();
        goes.extend(gone.into_iter().map(|i| Goes {
            library: root(i),
            path: path(i),
            stays: Some((root(*best), path(*best))),
        }));
    }
    // a file can be in two groups
    let mut seen = HashSet::new();
    goes.retain(|g| seen.insert((g.library, g.path)));
    if goes.is_empty() && left.is_empty() {
        let page = ui::message(
            t!("Nothing selected"),
            t!("Please select at least one file."),
        );
        return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
    }
    let name = crate::backup::now().strftime("%Y-%m-%d-%H%M%S").to_string();
    let (plans, more) = duplicates::plan(&goes, &name);
    left.extend(more);
    let title = t!("Duplicates to the trash").to_owned();
    Ok(match store_plans(app, title, &plans, &left)? {
        Err(e) => html(ui::message(t!("Nothing to do"), &e)),
        Ok(run) => to_run(Some(run)),
    })
}

/// New files, if that is wanted.
pub(super) fn after_scan(app: &Arc<App>) {
    let config = &app.view().config;
    if config.has(Feature::Duplicates) && config.duplicates.automatic {
        if let Err(e) = start(app) {
            eprintln!("groovelint: duplicates: {}", visible(&format!("{e:#}")));
        }
    }
}

/// Ends the job, also after a panic, or nobody could ever start it again.
struct Running<'a>(&'a App, Instant);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let p = {
            let mut job = lock(&self.0.duplicates);
            job.progress.running = false;
            job.progress.clone()
        };
        self.0
            .ended(text!("Find duplicates"), "/duplicates", self.1, p.error);
    }
}

struct Heard {
    uid: i64,
    path: PathBuf,
    duration: i64,
}

fn start(app: &Arc<App>) -> Result<()> {
    {
        let mut job = lock(&app.duplicates);
        if job.progress.running {
            return Ok(());
        }
        *job = Job {
            progress: Progress {
                running: true,
                ..Progress::default()
            },
            since: Some(Instant::now()),
        };
    }
    let (worker, language) = (app.clone(), i18n::current());
    let started = std::thread::Builder::new()
        .name("duplicates".into())
        .spawn(move || {
            i18n::set(language);
            let running = Running(&worker, Instant::now());
            if let Err(e) = work(&worker) {
                lock(&worker.duplicates).progress.error = Some(format!("{e:#}"));
            }
            drop(running);
        });
    if let Err(e) = started {
        lock(&app.duplicates).progress.running = false;
        return Err(e.into());
    }
    Ok(())
}

/// Several at once, as long as nobody stops it. `what` says by how many files it has moved on.
pub(super) fn together<T: Sync>(
    job: &Mutex<Job>,
    all: &[T],
    what: impl Fn(&T) -> Result<usize> + Sync,
) {
    let next = AtomicUsize::new(0);
    let language = i18n::current();
    std::thread::scope(|s| {
        for _ in 0..threads().min(all.len()) {
            s.spawn(|| {
                i18n::set(language);
                calm();
                while let Some(one) = all.get(next.fetch_add(1, Ordering::SeqCst)) {
                    if lock(job).progress.stop {
                        break;
                    }
                    let result = what(one);
                    let mut job = lock(job);
                    match result {
                        Ok(n) => job.progress.done += n,
                        Err(e) => {
                            job.progress.error = Some(format!("{e:#}"));
                            job.progress.stop = true;
                        }
                    }
                }
            });
        }
    });
}

fn work(app: &App) -> Result<()> {
    let (files, known) = {
        let db = lock(&app.db);
        let files = all_files(app, &db)?;
        let known = db.prints(&lengths(&files))?;
        (files, known)
    };
    let root: HashMap<i64, &Path> = app.libraries.iter().map(|l| (l.id, &*l.path)).collect();
    let heard: Vec<Heard> = files
        .iter()
        .filter(|(_, f)| can_hear(f))
        .filter_map(|(lib, f)| {
            Some(Heard {
                uid: f.uid,
                path: root.get(lib)?.join(&f.path),
                duration: f.track.as_ref().ok()?.duration_ms,
            })
        })
        .collect();
    let new: Vec<&Heard> = heard
        .iter()
        .filter(|h| !known.contains_key(&h.uid))
        .collect();
    lock(&app.duplicates).progress.total = new.len();
    together(&app.duplicates, &new, |h| {
        let sound = duplicates::listen(&h.path, h.duration);
        // moved or deleted meanwhile: the next scan knows more
        if h.path.exists() {
            lock(&app.db).remember_print(h.uid, &sound)?;
        }
        Ok(1)
    });
    drop(new);

    // now the ones that could be the same, from the beginning to the end
    let (sounds, verdicts) = {
        let db = lock(&app.db);
        (db.prints(&lengths(&files))?, db.verdicts()?)
    };
    let mut open = candidates(&sounds);
    open.retain(|p| !verdicts.contains_key(p));
    let path: HashMap<i64, &Path> = heard.iter().map(|h| (h.uid, &*h.path)).collect();
    let bundles = bundles(open);
    let count = |b: &Vec<(i64, i64)>| {
        b.iter()
            .flat_map(|p| [p.0, p.1])
            .collect::<HashSet<_>>()
            .len()
    };
    lock(&app.duplicates).progress.total += bundles.iter().map(count).sum::<usize>();
    together(&app.duplicates, &bundles, |b| {
        let mut whole: HashMap<i64, Option<Vec<u32>>> = HashMap::new();
        for uid in b.iter().flat_map(|p| [p.0, p.1]) {
            whole
                .entry(uid)
                .or_insert_with(|| path.get(&uid).and_then(|p| duplicates::whole(p)));
        }
        for p in b {
            let verdict = match (&whole[&p.0], &whole[&p.1]) {
                (Some(a), Some(b)) => duplicates::compare(a, b),
                _ => Verdict::Other,
            };
            lock(&app.db).remember_verdict(*p, verdict)?;
        }
        Ok(whole.len())
    });
    let p = lock(&app.duplicates).progress.clone();
    eprintln!(
        "groovelint: duplicates: listened to {} of {} files, compared {} groups",
        p.done.min(p.total),
        p.total,
        bundles.len()
    );
    Ok(())
}

/// Pairs with files in common, so that every file is read only once.
fn bundles(pairs: Vec<(i64, i64)>) -> Vec<Vec<(i64, i64)>> {
    let mut near: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, p) in pairs.iter().enumerate() {
        near.entry(p.0).or_default().push(i);
        near.entry(p.1).or_default().push(i);
    }
    let mut seen = vec![false; pairs.len()];
    let mut out = Vec::new();
    for i in 0..pairs.len() {
        let (mut open, mut one) = (vec![i], Vec::new());
        while let Some(i) = open.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            one.push(pairs[i]);
            open.extend(near[&pairs[i].0].iter().chain(&near[&pairs[i].1]));
        }
        if !one.is_empty() {
            out.push(one);
        }
    }
    out
}

/// What the page of the trash shows.
pub struct Trash {
    pub items: Vec<Item>,
    /// Asks whether these should really be deleted.
    pub asked: Option<Vec<i64>>,
}

pub(super) async fn trash(State(app): State<Arc<App>>) -> Reply {
    blocking(move || show_trash(&app, None)).await
}

fn show_trash(app: &App, asked: Option<Vec<i64>>) -> Result<Response> {
    let view = app.fresh_view()?;
    let items = lock(&app.db).trash()?;
    Ok(html(ui::duplicates::trash(
        app,
        &view,
        &Trash { items, asked },
    )))
}

pub(super) async fn empty(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = fields(&body);
    blocking(move || {
        let chosen: Vec<i64> = form
            .iter()
            .filter(|(n, _)| n == "c")
            .filter_map(|(_, v)| v.parse().ok())
            .collect();
        let items = lock(&app.db).trash()?;
        let chosen: Vec<&Item> = items
            .iter()
            .filter(|i| chosen.contains(&i.change))
            .collect();
        if chosen.is_empty() {
            let page = ui::message(
                t!("Nothing selected"),
                t!("Please select at least one file."),
            );
            return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
        }
        match field(&form, "action").unwrap_or_default() {
            "restore" => {
                for task in restoring(&app, &chosen)? {
                    app.request(task);
                }
                // the page that follows should already show it
                std::thread::sleep(Duration::from_millis(300));
            }
            "delete" => {
                let ids = chosen.iter().map(|i| i.change).collect();
                return show_trash(&app, Some(ids));
            }
            "sure" => {
                let chosen: Vec<Item> = chosen.into_iter().cloned().collect();
                let problems = delete(&app, &chosen)?;
                if let Some(e) = problems.first() {
                    let page = html(ui::message(t!("This does not work"), e));
                    return Ok((StatusCode::CONFLICT, page).into_response());
                }
            }
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(Redirect::to("/duplicates/trash").into_response())
    })
    .await
}

/// All files of a run in one go, which is much faster than one after the other.
fn restoring(app: &App, chosen: &[&Item]) -> Result<Vec<Task>> {
    use groovelint_core::journal::{Status, Values};
    let mut runs: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    for i in chosen {
        runs.entry(i.run).or_default().insert(i.change);
    }
    let mut out = Vec::new();
    for (run, changes) in runs {
        // playlists that had followed go back with the last file
        let whole = lock(&app.db)
            .changes_with(run, &[Status::Done])?
            .iter()
            .all(|c| changes.contains(&c.id) || matches!(c.plan.after, Values::File { .. }));
        match whole {
            true => out.push(Task::Undo(run, None)),
            false => out.extend(changes.into_iter().map(|c| Task::Undo(run, Some(c)))),
        }
    }
    Ok(out)
}

fn delete(app: &App, items: &[Item]) -> Result<Vec<String>> {
    // asked again right before: the permission may have been withdrawn since
    let config = Config::load(&app.config_file).map_err(anyhow::Error::msg)?;
    let (may, not): (Vec<Item>, Vec<Item>) = items
        .iter()
        .cloned()
        .partition(|i| config.may_write(&i.library));
    let (done, mut problems) = lock(&app.db).empty_trash(&may, now())?;
    eprintln!("groovelint: trash: {done} files deleted for good");
    if !not.is_empty() {
        problems.push(t!("changing files is not allowed for this music folder").to_owned());
    }
    Ok(problems)
}

/// Deletes what has been in the trash long enough, if somebody has set a time for it.
pub(super) fn expire(app: &App) {
    let config = app.view().config.clone();
    let days = i64::from(config.duplicates.trash_days);
    if days == 0 || !config.has(Feature::Duplicates) || app.busy() > 0 {
        return;
    }
    i18n::set(*lock(&app.language));
    let began = Instant::now();
    let result = || -> Result<Option<Vec<String>>> {
        let mut old = lock(&app.db).trash()?;
        old.retain(|i| now() - i.at >= days * DAY && config.may_write(&i.library));
        if old.is_empty() {
            return Ok(None);
        }
        delete(app, &old).map(Some)
    };
    let problem = match result() {
        Ok(None) => return,
        Ok(Some(problems)) => problems.into_iter().next(),
        Err(e) => Some(format!("{e:#}")),
    };
    app.ended(
        text!("Empty the trash"),
        "/duplicates/trash",
        began,
        problem,
    );
}

#[cfg(test)]
mod tests {
    use super::bundles;

    #[test]
    fn every_file_is_read_once() {
        let mut all = bundles(vec![(1, 2), (3, 4), (2, 5), (6, 7), (4, 6)]);
        all.iter_mut().for_each(|b| b.sort_unstable());
        assert_eq!(all, [vec![(1, 2), (2, 5)], vec![(3, 4), (4, 6), (6, 7)]]);
        assert!(bundles(Vec::new()).is_empty());
    }
}
