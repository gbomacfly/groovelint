//! Moving files to the places that their tags and the path templates name.

use super::*;
use groovelint_core::db::File;
use groovelint_core::journal::{Run, Status};
use groovelint_core::sort::{self as core, Sort, Which};
use groovelint_core::t;
use groovelint_core::{is_audio, Stamp};
use std::collections::HashSet;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct SortQuery {
    folder: String,
    preset: String,
}

pub(super) async fn page(State(app): State<Arc<App>>, Query(q): Query<SortQuery>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        let mut sort = view.config.sort.clone();
        if let Some(preset) = Sort::preset(&q.preset) {
            (sort.album, sort.multidisc) = (preset.album, preset.multidisc);
            (sort.compilation, sort.single) = (preset.compilation, preset.single);
        }
        let waiting = waiting(&app, &view.config)?;
        Ok(ui::sort::page(
            &app, &view, &sort, &q.folder, None, &waiting,
        ))
    });
    Ok(html(page.await?))
}

/// The form, and what is wrong with it.
fn typed(form: &[(String, String)]) -> (Sort, Option<String>) {
    let get = |name: &str| field(form, name).unwrap_or_default().trim().to_owned();
    let percent = get("percent").parse::<u8>().ok().filter(|p| *p <= 100);
    let sort = Sort {
        album: get("album"),
        multidisc: get("multidisc"),
        compilation: get("compilation"),
        single: get("single"),
        album_from_percent: percent.unwrap_or(50),
        check: field(form, "check").is_some(),
        new_files: field(form, "new_files").is_some(),
        after_changes: field(form, "after_changes").is_some(),
    };
    let checked = match percent {
        None => Err(t!("Please enter a whole number of percent up to 100.").to_owned()),
        Some(_) => sort.check(),
    };
    (sort, checked.err())
}

/// Keeps the templates and, if wished, shows what they would do.
pub(super) async fn save(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let preview = field(&form, "action") == Some("preview");
    if let Some(r) = still_changing(&app).filter(|_| preview) {
        return Ok(r);
    }
    blocking(move || {
        let folder = folder_field(&form);
        let (sort, error) = typed(&form);
        if error.is_some() {
            let view = app.fresh_view()?;
            let page = ui::sort::page(&app, &view, &sort, &folder, error.as_deref(), &[]);
            return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
        }
        let new_files = sort.new_files;
        app.change_config(|c| c.sort = sort)?;
        if !new_files {
            lock(&app.db).clean_arrivals(true)?;
        }
        if !preview {
            return Ok(Redirect::to("/sort").into_response());
        }
        plan(
            &app,
            &title(&folder),
            None,
            Which::Below(Path::new(&folder)),
        )
    })
    .await
}

/// The button next to an album.
pub(super) async fn album(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = fields(&body);
    blocking(move || {
        // as it is: names can begin or end with a space
        let folder = field(&form, "folder").unwrap_or_default();
        let library = field(&form, "lib").and_then(|l| l.parse::<i64>().ok());
        plan(
            &app,
            &title(folder),
            library,
            Which::Below(Path::new(folder)),
        )
    })
    .await
}

fn title(folder: &str) -> String {
    match folder {
        "" => t!("Sort files").to_owned(),
        f => t!("Sort files in {}", f),
    }
}

/// The button below a change of tags.
pub(super) async fn after_run(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = fields(&body);
    let run = field(&form, "run").and_then(|r| r.parse::<i64>().ok());
    blocking(move || {
        let changed = with_new_tags(&app, run.unwrap_or(0))?;
        // files of different music folders can have the same path: a preview follows
        let all = changed.into_values().flatten().collect();
        plan(
            &app,
            t!("Sort files with new tags"),
            None,
            Which::Changed(&all),
        )
    })
    .await
}

/// Files whose tags a run has changed, by music folder.
fn with_new_tags(app: &App, run: i64) -> Result<BTreeMap<i64, HashSet<PathBuf>>> {
    let mut out: BTreeMap<i64, HashSet<PathBuf>> = BTreeMap::new();
    for c in lock(&app.db).changes_with(run, &[Status::Done])? {
        let lib = app.libraries.iter().find(|l| l.path == c.plan.library);
        if let (Some(lib), Some(_)) = (lib, c.plan.after.tags()) {
            out.entry(lib.id).or_default().insert(c.plan.path);
        }
    }
    Ok(out)
}

/// Files in places that the user wants to keep as they are.
pub(super) fn exceptions(
    rule: &str,
    config: &Config,
    lib: &Library,
    files: &[File],
) -> HashSet<PathBuf> {
    let fixed = files.iter().map(|f| &f.path);
    let fixed = fixed.filter(|p| config.is_fixed(&lib.path, p)).cloned();
    let mut kept: HashSet<PathBuf> = fixed.collect();
    if !config.ignore.is_empty() {
        let albums = group(files);
        let albums = albums
            .iter()
            .filter(|a| config.ignore.iter().any(|i| i.matches(rule, a)));
        kept.extend(albums.flat_map(|a| a.files.iter().map(|f| f.path.clone())));
    }
    kept
}

/// Whether new files of a music folder are to be sorted.
pub(super) fn wants_new(config: &Config, lib: &Library) -> bool {
    config.has(Feature::Sort) && config.sort.new_files && config.may_write(&lib.path)
}

/// How many files belong elsewhere after a run has changed their tags.
pub(super) fn elsewhere(app: &App, config: &Config, run: &Run) -> Result<usize> {
    if !config.has(Feature::Sort) || !run.started || run.count(Status::Done) == 0 {
        return Ok(0);
    }
    let mut n = 0;
    for (id, mut changed) in with_new_tags(app, run.id)? {
        let Some(lib) = app.libraries.iter().find(|l| l.id == id) else {
            continue;
        };
        let files = lock(&app.db).files(id)?;
        let kept = exceptions("path-wrong", config, lib, &files);
        changed.retain(|p| !kept.contains(p));
        let wrong = core::misplaced(&files, &config.sort);
        n += changed.iter().filter(|p| wrong.contains_key(*p)).count();
    }
    Ok(n)
}

/// Sorts right after a change of tags, if the user wants that.
pub(super) fn after(app: &App, run: i64) -> Result<()> {
    let config = Config::load(&app.config_file).map_err(anyhow::Error::msg)?;
    if !config.has(Feature::Sort) || !config.sort.after_changes {
        return Ok(());
    }
    let mut plans = Vec::new();
    for (id, mut changed) in with_new_tags(app, run)? {
        let lib = app.libraries.iter().find(|l| l.id == id);
        let Some(lib) = lib.filter(|l| config.may_write(&l.path)) else {
            continue;
        };
        let files = lock(&app.db).files(id)?;
        let kept = exceptions("path-wrong", &config, lib, &files);
        changed.retain(|p| !kept.contains(p) && !inbox::is_in(&config, p));
        let sorted = core::plan_but(
            &lib.path,
            &files,
            &config.sort,
            Which::Changed(&changed),
            |p| config.is_fixed(&lib.path, p),
        );
        plans.extend(sorted.map_err(anyhow::Error::msg)?.plans);
    }
    start(app, t!("Sort files with new tags"), &plans).map(drop)
}

fn start(app: &App, title: &str, plans: &[Plan]) -> Result<Option<i64>> {
    if plans.is_empty() {
        return Ok(None);
    }
    let run = lock(&app.db).add_run(title, now(), &[], plans)?;
    app.request(Task::Apply(run));
    Ok(Some(run))
}

/// When to look after new files again.
pub(super) enum Next {
    Nothing,
    In(Duration),
    Scan,
}

/// Sorts new files that are complete. Those without the needed tags wait until they have
/// them. After that, a file is not new any more: if somebody moves it, it stays there.
/// `scanned`: right after a scan, another one would not help.
pub(super) fn arrivals(app: &App, settle: Duration, scanned: bool) -> Result<Next> {
    let config = &app.view().config;
    let mut next = Next::Nothing;
    lock(&app.db).clean_arrivals(false)?;
    let mut plans = Vec::new();
    for lib in app.libraries.iter().filter(|l| wants_new(config, l)) {
        let mut new = lock(&app.db).arrivals(lib.id)?;
        new.retain(|p| !inbox::is_in(config, p));
        if new.is_empty() {
            continue;
        }
        // what Tdarr makes has to stay until it has been checked
        let busy = tdarr::busy(app)?;
        new.retain(|p| !busy.contains(&(lib.id, p.with_extension(""))));
        if new.is_empty() {
            continue;
        }
        let known = lock(&app.db).stamps(lib.id)?;
        // the files of an album come one after the other
        let mut unfinished: HashSet<&Path> = HashSet::new();
        let folder = |p: &'_ PathBuf| p.parent().map(Path::to_path_buf).unwrap_or_default();
        let time = SystemTime::now().duration_since(UNIX_EPOCH)?;
        for p in &new {
            let stamp = Stamp::of(&lib.path.join(p)).ok();
            let changed = stamp.map_or(0, |s| s.ctime_ns.max(0) as u64);
            // a clock that is wrong must not keep a file waiting forever
            let age = time
                .checked_sub(Duration::from_nanos(changed))
                .unwrap_or(settle);
            if age < settle {
                let wait = settle.saturating_sub(age) + Duration::from_millis(100);
                next = match next {
                    Next::In(t) => Next::In(t.max(wait)),
                    Next::Nothing => Next::In(wait),
                    Next::Scan => Next::Scan,
                };
            } else if stamp.as_ref() != known.get(p) {
                next = match scanned {
                    true => Next::In(settle * 10),
                    false => Next::Scan,
                };
            } else {
                continue;
            }
            unfinished.insert(p.parent().unwrap_or(Path::new("")));
        }
        let ready: Vec<&PathBuf> = new
            .iter()
            .filter(|p| !unfinished.contains(folder(p).as_path()))
            .collect();
        if ready.is_empty() {
            continue;
        }
        let files = lock(&app.db).files(lib.id)?;
        let kept = exceptions("path-wrong", config, lib, &files);
        let some: HashSet<PathBuf> = ready
            .iter()
            .filter(|p| !kept.contains(**p))
            .map(|p| (*p).clone())
            .collect();
        let sorted = core::plan_but(&lib.path, &files, &config.sort, Which::New(&some), |p| {
            config.is_fixed(&lib.path, p)
        });
        let sorted = sorted.map_err(anyhow::Error::msg)?;
        let waiting: HashSet<&PathBuf> = sorted.left_out.iter().map(|(p, _)| p).collect();
        let done = ready.into_iter().filter(|p| !waiting.contains(p));
        let done: Vec<PathBuf> = done.cloned().collect();
        lock(&app.db).forget_arrivals(lib.id, &done)?;
        plans.extend(sorted.plans);
    }
    if let Some(run) = start(app, t!("Sort new files"), &plans)? {
        lock(&app.automatic).insert(run);
    }
    Ok(next)
}

/// New files that cannot be sorted yet, and why.
fn waiting(app: &App, config: &Config) -> Result<Vec<(i64, PathBuf, String)>> {
    let mut out = Vec::new();
    for lib in app.libraries.iter().filter(|l| wants_new(config, l)) {
        let new = lock(&app.db).arrivals(lib.id)?.into_iter();
        let new: HashSet<PathBuf> = new.filter(|p| !inbox::is_in(config, p)).collect();
        if new.is_empty() {
            continue;
        }
        let files = lock(&app.db).files(lib.id)?;
        let sorted = core::plan_but(&lib.path, &files, &config.sort, Which::New(&new), |p| {
            config.is_fixed(&lib.path, p)
        });
        let left = sorted.map_err(anyhow::Error::msg)?.left_out.into_iter();
        out.extend(left.map(|(p, why)| (lib.id, p, why)));
    }
    Ok(out)
}

/// Moves in several music folders, and what stays in each of them, and why.
type Moves<'a> = (Vec<Plan>, Vec<(&'a Library, Vec<(PathBuf, String)>)>);

/// `which`: what is to be sorted in a music folder, if anything.
fn moves<'a, 'w>(
    app: &'a App,
    config: &Config,
    which: impl Fn(&Library) -> Option<Which<'w>>,
) -> Result<Moves<'a>> {
    let mut plans = Vec::new();
    let mut left_out = Vec::new();
    for lib in app.libraries.iter().filter(|l| config.may_write(&l.path)) {
        let Some(which) = which(lib) else {
            continue;
        };
        let files = lock(&app.db).files(lib.id)?;
        let sorted = core::plan_but(&lib.path, &files, &config.sort, which, |p| {
            config.is_fixed(&lib.path, p)
        });
        let sorted = sorted.map_err(anyhow::Error::msg)?;
        plans.extend(sorted.plans);
        left_out.push((lib, sorted.left_out));
    }
    Ok((plans, left_out))
}

fn store(app: &App, title: &str, (plans, left_out): Moves<'_>) -> Result<i64> {
    let mut db = lock(&app.db);
    let run = db.add_run(title, now(), &[], &plans)?;
    for (lib, files) in left_out {
        db.add_left_out(run, &lib.path, &files)?;
    }
    Ok(run)
}

/// The files chosen in the file browser and the rest of their albums: the preview, or why
/// there is none.
pub(super) fn chosen(
    app: &App,
    files: &[(Library, File)],
) -> Result<std::result::Result<i64, String>> {
    let config = &app.fresh_view()?.config;
    if !config.has(Feature::Sort) {
        return Ok(Err(t!("This is switched off in the settings.").to_owned()));
    }
    let mut chosen: BTreeMap<i64, HashSet<PathBuf>> = BTreeMap::new();
    for (lib, f) in files {
        if !config.may_write(&lib.path) {
            return Ok(Err(t!(
                "groovelint may not change files in {} yet. Allow it in the settings.",
                lib.path.to_string_lossy()
            )));
        }
        chosen.entry(lib.id).or_default().insert(f.path.clone());
    }
    let found = moves(app, config, |l| chosen.get(&l.id).map(Which::Changed))?;
    if found.0.is_empty() {
        let stay: Vec<_> = found.1.iter().flat_map(|(_, files)| files).collect();
        let Some((path, why)) = stay.first() else {
            return Ok(Err(t!("Everything is in its place").to_owned()));
        };
        let mut text = format!("{}: {why}", path.display());
        if stay.len() > 1 {
            text += &format!(" {}", t!("({} files left out)", stay.len()));
        }
        return Ok(Err(text));
    }
    store(app, t!("Sort chosen files"), found).map(Ok)
}

fn plan(app: &App, title: &str, only: Option<i64>, which: Which<'_>) -> Result<Response> {
    let config = &app.fresh_view()?.config;
    let wanted = |l: &Library| only.is_none_or(|id| id == l.id);
    let mut all = app.libraries.iter();
    if !all.any(|l| wanted(l) && config.may_write(&l.path)) {
        let text = t!("groovelint may not change files yet. Allow it in the settings.");
        let page = html(ui::message(t!("Not possible yet"), text));
        return Ok((StatusCode::BAD_REQUEST, page).into_response());
    }
    let found = moves(app, config, |l| wanted(l).then_some(which))?;
    if found.0.is_empty() {
        let stay: Vec<_> = found
            .1
            .iter()
            .flat_map(|(lib, files)| files.iter().map(|(f, why)| (lib.id, f, why)))
            .collect();
        return Ok(html(ui::sort::nothing(config, &stay)));
    }
    Ok(to_run(Some(store(app, title, found)?)))
}

/// Exceptions for a folder stay with its music.
pub(super) fn exceptions_follow(
    app: &App,
    db: &Db,
    moved: &[(PathBuf, PathBuf, PathBuf)],
) -> Result<()> {
    let config = Config::load(&app.config_file).map_err(anyhow::Error::msg)?;
    let mut new: BTreeMap<String, String> = BTreeMap::new();
    for folder in config.ignore.iter().filter_map(|i| i.folder.as_ref()) {
        for lib in &app.libraries {
            let went: Vec<&Path> = moved
                .iter()
                .filter(|(l, from, to)| *l == lib.path && from.starts_with(folder) && is_audio(to))
                .map(|(.., to)| to.as_path())
                .collect();
            let Some(target) = common_folder(&went) else {
                continue;
            };
            // nothing is left behind, and nothing else is there
            let there = db.files_below(lib.id, &target)?;
            if db.files_below(lib.id, Path::new(folder))?.is_empty() && there.len() == went.len() {
                new.insert(folder.clone(), target.to_string_lossy().into_owned());
            }
        }
    }
    if new.is_empty() {
        return Ok(());
    }
    app.change_config(|c| {
        for folder in c.ignore.iter_mut().filter_map(|i| i.folder.as_mut()) {
            if let Some(target) = new.get(folder) {
                folder.clone_from(target);
            }
        }
    })
}

fn common_folder(files: &[&Path]) -> Option<PathBuf> {
    let mut folder = files.first()?.parent()?;
    while !files.iter().all(|f| f.starts_with(folder)) {
        folder = folder.parent()?;
    }
    (!folder.as_os_str().is_empty()).then(|| folder.to_path_buf())
}
