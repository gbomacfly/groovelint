//! Playlists: showing, changing and repairing them, and the automatic ones.

use super::*;
use groovelint_core::db::{Column, File};
use groovelint_core::journal::{hash, Status, Values};
use groovelint_core::playlist::auto::{Automatic, How, Rule, What};
use groovelint_core::playlist::{self, file_name, Entry, Format, Index, Place, Playlist};

/// Library and path of a playlist.
pub type Name = (i64, PathBuf);

pub struct Row {
    pub library: i64,
    pub path: PathBuf,
    pub entries: usize,
    pub missing: usize,
    pub automatic: bool,
    pub error: Option<String>,
}

/// All that are still there, by name.
pub(super) fn known(app: &App) -> Vec<Name> {
    let mut all = lock(&app.playlists).clone();
    let there = |(id, path): &Name| {
        let library = app.libraries.iter().find(|l| l.id == *id);
        library.is_some_and(|l| l.path.join(path).is_file())
    };
    all.retain(there);
    all.sort_by_cached_key(|(l, p)| (p.to_string_lossy().to_lowercase(), *l));
    all.dedup();
    all
}

/// For lists to choose from: "library:path" and the name.
pub(super) fn choices(app: &App) -> Vec<(String, String)> {
    let all = known(app).into_iter();
    all.map(|(l, p)| (format!("{l}:{}", p.to_string_lossy()), short(&p)))
        .collect()
}

pub fn short(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

fn is_missing(app: &App, db: &Db, library: &Library, folder: &Path, e: &Entry) -> bool {
    match e.place(&library.path, folder) {
        Place::Stream => false,
        Place::Library(p) => {
            !matches!(db.file(library.id, &p), Ok(Some(_))) && !library.path.join(p).is_file()
        }
        // perhaps in another music folder
        Place::Outside => {
            let path = Path::new(&e.location);
            let mut others = app.libraries.iter();
            !(others.any(|l| path.starts_with(&l.path)) && path.is_file())
        }
    }
}

fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new(""))
}

pub(super) async fn index(State(app): State<Arc<App>>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        let mut rows = Vec::new();
        for (id, path) in known(&app) {
            let Some(library) = app.libraries.iter().find(|l| l.id == id) else {
                continue;
            };
            let list = playlist::read(&library.path, &path);
            let db = lock(&app.db);
            let missing = list.as_ref().map_or(0, |l| {
                let folder = folder_of(&path);
                let all = l.entries.iter();
                all.filter(|e| is_missing(&app, &db, library, folder, e))
                    .count()
            });
            rows.push(Row {
                library: id,
                entries: list.as_ref().map_or(0, |l| l.entries.len()),
                missing,
                automatic: list.as_ref().is_ok_and(|l| l.automatic.is_some()),
                error: list.err(),
                path,
            });
        }
        // how many tracks the automatic ones have by now
        let mut counts = Vec::new();
        for a in &view.config.playlists.automatic {
            let mut n = 0;
            for l in &app.libraries {
                let files = lock(&app.db).files(l.id)?;
                n += a.files(&files).len();
            }
            counts.push(n);
        }
        Ok(ui::playlists::index(&app, &view, &rows, &counts))
    });
    Ok(html(page.await?))
}

#[derive(Deserialize)]
pub struct ListQuery {
    lib: i64,
    path: String,
    /// The change that has just been made.
    run: Option<i64>,
    format: Option<Format>,
}

pub struct Line {
    pub location: String,
    pub title: Option<String>,
    /// If it is in the library.
    pub file: Option<File>,
    pub missing: bool,
    pub stream: bool,
    /// What it could be instead, and whether the first is certain.
    pub found: Vec<String>,
    pub sure: bool,
}

pub struct Shown {
    pub library: Library,
    pub path: PathBuf,
    pub lines: Vec<Line>,
    pub automatic: Option<String>,
    /// Of the file, to notice changes in the meantime.
    pub hash: String,
    pub run: Option<i64>,
}

/// Library and path of a playlist that is named in a form or address.
fn named<'a>(app: &'a App, lib: i64, path: &str) -> Option<(&'a Library, PathBuf)> {
    let name = format!("{lib}:{path}");
    let found = groovelint_core::export::named_list(&name, &app.libraries);
    found.ok().map(|(l, p)| (l, p.to_path_buf()))
}

pub(super) async fn show(State(app): State<Arc<App>>, Query(q): Query<ListQuery>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let Some((library, path)) = named(&app, q.lib, &q.path) else {
            return Ok(not_found("There is no such playlist."));
        };
        let data = match edit::read_file(&library.path.join(&path)) {
            Ok(Some(d)) => d,
            _ => return Ok(not_found("There is no such playlist (any more).")),
        };
        let list = Playlist::parse(&data, Format::of(&path).unwrap_or(Format::M3u8));
        let folder = folder_of(&path);
        let files = lock(&app.db).files(library.id)?;
        let index = Index::new(&files);
        let line = |e: &Entry| {
            let place = e.place(&library.path, folder);
            let file = match &place {
                Place::Library(p) => index.file(p).cloned(),
                _ => None,
            };
            let missing = file.is_none() && is_missing(&app, &lock(&app.db), library, folder, e);
            let (found, sure) = match missing {
                true => index.find(e),
                false => (Vec::new(), false),
            };
            let text = |p: &&PathBuf| p.to_string_lossy().into_owned();
            Line {
                location: e.location.clone(),
                title: e.title.clone(),
                file,
                missing,
                stream: place == Place::Stream,
                found: found.iter().map(text).collect(),
                sure,
            }
        };
        let shown = Shown {
            lines: list.entries.iter().map(line).collect(),
            library: library.clone(),
            path,
            automatic: list.automatic,
            hash: hash(&data),
            run: q.run,
        };
        Ok(html(ui::playlists::show(&app, &view, &shown)))
    })
    .await
}

pub(super) async fn download(State(app): State<Arc<App>>, Query(q): Query<ListQuery>) -> Reply {
    let found = blocking(move || {
        let Some((library, path)) = named(&app, q.lib, &q.path) else {
            return Ok(None);
        };
        let format = q.format.or(Format::of(&path)).unwrap_or(Format::M3u8);
        let list = playlist::read(&library.path, &path);
        Ok(list.ok().map(|l| (short(&path), format, l.build(format))))
    });
    let Some((name, format, data)) = found.await? else {
        return Ok(not_found("There is no such playlist."));
    };
    Ok(attachment(
        &format!("{name}.{}", format.ending()),
        "audio/x-mpegurl",
        data,
    ))
}

/// A run with new contents of playlists.
struct Changes {
    plans: Vec<Plan>,
    data: Vec<Vec<u8>>,
}

impl Changes {
    fn new() -> Self {
        Self {
            plans: Vec::new(),
            data: Vec::new(),
        }
    }

    fn add(&mut self, library: &Library, path: &Path, old: Option<&[u8]>, new: Option<Vec<u8>>) {
        if old == new.as_deref() {
            return;
        }
        self.plans.push(Plan {
            library: library.path.clone(),
            path: path.to_path_buf(),
            before: Values::file(old),
            after: Values::file(new.as_deref()),
        });
        self.data.extend(old.map(<[u8]>::to_vec));
        self.data.extend(new);
    }

    /// `None`: there is nothing to change.
    fn store(self, app: &App, title: &str, apply: bool) -> Result<Option<i64>> {
        if self.plans.is_empty() {
            return Ok(None);
        }
        let mut db = lock(&app.db);
        let run = db.new_run(title, now(), &[])?;
        let data: Vec<&[u8]> = self.data.iter().map(Vec::as_slice).collect();
        db.extend_run(run, &self.plans, &data)?;
        drop(db);
        if apply {
            app.request(Task::Apply(run));
        }
        Ok(Some(run))
    }
}

fn locked(library: &Library) -> String {
    format!(
        "groovelint may not change files in {} yet. Allow it in the settings.",
        library.path.display()
    )
}

/// Files for a playlist from the file browser: a new one, or at the end of another.
pub(super) fn add(
    app: &App,
    form: &[(String, String)],
    files: &[(Library, File)],
) -> Result<std::result::Result<i64, String>> {
    let config = &app.fresh_view()?.config;
    if !config.has(Feature::Playlists) {
        return Ok(Err("Playlists are switched off.".to_owned()));
    }
    let Some((library, _)) = files.first() else {
        return Ok(Err("Choose files first.".to_owned()));
    };
    if files.iter().any(|(l, _)| l.id != library.id) {
        let text = "A playlist can only have files of one music folder.";
        return Ok(Err(text.to_owned()));
    }
    if !config.may_write(&library.path) {
        return Ok(Err(locked(library)));
    }
    let new = field(form, "pl.name")
        .map(str::trim)
        .filter(|n| !n.is_empty());
    let path = match new {
        Some(name) => match config.playlists.place(name) {
            Some(p) => p,
            None => return Ok(Err("The playlist needs another name.".to_owned())),
        },
        None => {
            let name = field(form, "pl.list").unwrap_or_default();
            match groovelint_core::export::named_list(name, &app.libraries) {
                Ok((l, p)) if l.id == library.id => p.to_path_buf(),
                Ok(_) => {
                    let text = "This playlist belongs to another music folder.";
                    return Ok(Err(text.to_owned()));
                }
                Err(_) => {
                    let text = "Choose a playlist or enter a name for a new one.";
                    return Ok(Err(text.to_owned()));
                }
            }
        }
    };
    let old = match edit::read_file(&library.path.join(&path)) {
        Ok(o) => o,
        Err(e) => return Ok(Err(e)),
    };
    if new.is_some() && old.is_some() {
        return Ok(Err(format!("{} already exists.", path.display())));
    }
    let format = Format::of(&path).unwrap_or(Format::M3u8);
    let mut list = old
        .as_deref()
        .map_or_else(Playlist::default, |d| Playlist::parse(d, format));
    if list.automatic.is_some() {
        return Ok(Err("This playlist fills itself by rules.".to_owned()));
    }
    let folder = folder_of(&path);
    let there: BTreeSet<PathBuf> = list
        .entries
        .iter()
        .filter_map(|e| match e.place(&library.path, folder) {
            Place::Library(p) => Some(p),
            _ => None,
        })
        .collect();
    let wanted = files.iter().filter(|(_, f)| !there.contains(&f.path));
    let before = list.entries.len();
    list.entries
        .extend(wanted.filter_map(|(_, f)| Entry::of(folder, f)));
    let n = list.entries.len() - before;
    if n == 0 {
        return Ok(Err(
            "All of these files are in the playlist already.".to_owned()
        ));
    }
    let mut changes = Changes::new();
    changes.add(library, &path, old.as_deref(), Some(list.build(format)));
    let title = match new {
        Some(_) => format!("New playlist {}", short(&path)),
        None => format!("Playlist {}: {n} files added", short(&path)),
    };
    let run = changes.store(app, &title, true)?;
    Ok(run.ok_or_else(|| "Nothing has to be changed.".to_owned()))
}

/// Replaces entries that lead nowhere if it is certain what they mean.
fn repair(
    app: &App,
    library: &Library,
    folder: &Path,
    index: &Index<'_>,
    list: &mut Playlist,
) -> usize {
    let mut n = 0;
    for e in &mut list.entries {
        if !is_missing(app, &lock(&app.db), library, folder, e) {
            continue;
        }
        if let (found, true) = index.find(e) {
            let done = found
                .first()
                .and_then(|p| e.lead_to(&library.path, folder, p));
            n += usize::from(done.is_some());
        }
    }
    n
}

/// A preview for all playlists at once.
pub(super) async fn repair_all(State(app): State<Arc<App>>) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let run = blocking(move || {
        let config = &app.fresh_view()?.config;
        let mut changes = Changes::new();
        let all = known(&app);
        let mut repaired = 0;
        for library in &app.libraries {
            if !config.may_write(&library.path) {
                continue;
            }
            let files = lock(&app.db).files(library.id)?;
            let index = Index::new(&files);
            for (_, path) in all.iter().filter(|(l, _)| *l == library.id) {
                let format = Format::of(path);
                let old = edit::read_file(&library.path.join(path)).ok().flatten();
                let (Some(format), Some(old)) = (format, old) else {
                    continue;
                };
                let mut list = Playlist::parse(&old, format);
                let n = repair(&app, library, folder_of(path), &index, &mut list);
                if n > 0 && list.automatic.is_none() {
                    repaired += n;
                    changes.add(library, path, Some(&old), Some(list.build(format)));
                }
            }
        }
        changes.store(
            &app,
            &format!("Repair playlists: {repaired} files found again"),
            false,
        )
    });
    match run.await? {
        Some(run) => Ok(to_run(Some(run))),
        None => Ok(html(ui::message(
            "Nothing to repair",
            "No playlist has missing files for which groovelint is sure what they are. \
             Open a playlist to choose by hand.",
        ))),
    }
}

/// The order, removed and replaced entries of the form.
fn rearranged(list: &mut Playlist, form: &[(String, String)], library: &Path, folder: &Path) {
    let get = |kind: &str, i: usize| field(form, &format!("{kind}.{i}"));
    let mut kept: Vec<(f64, usize, Entry)> = Vec::new();
    for (i, mut e) in std::mem::take(&mut list.entries).into_iter().enumerate() {
        if get("x", i).is_some() {
            continue;
        }
        if let Some(to) = get("to", i).map(Path::new) {
            let inside = |c| matches!(c, std::path::Component::Normal(_));
            if to.components().all(inside) {
                let _ = e.lead_to(library, folder, to);
            }
        }
        let at = get("at", i).and_then(|a| a.parse().ok());
        kept.push((at.unwrap_or(i as f64 + 1.0), i, e));
    }
    kept.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    list.entries = kept.into_iter().map(|(.., e)| e).collect();
}

pub(super) async fn change(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = fields(&body);
    let worker = app.clone();
    let done = blocking(move || store(&worker, &form)).await?;
    let (run, to) = match done {
        Ok(done) => done,
        Err(e) => {
            let page = html(ui::message("This does not work", &e));
            return Ok((StatusCode::BAD_REQUEST, page).into_response());
        }
    };
    // the page that follows should already show it
    if let Some(run) = run {
        for _ in 0..60 {
            if !app.pending(run) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    Ok(Redirect::to(&to).into_response())
}

type Stored = std::result::Result<(Option<i64>, String), String>;

fn store(app: &App, form: &[(String, String)]) -> Result<Stored> {
    let lib = field(form, "lib").and_then(|l| l.parse().ok());
    let path = field(form, "path").unwrap_or_default();
    let Some((library, path)) = lib.and_then(|l| named(app, l, path)) else {
        return Ok(Err("There is no such playlist.".to_owned()));
    };
    if !app.fresh_view()?.config.may_write(&library.path) {
        return Ok(Err(locked(library)));
    }
    let old = match edit::read_file(&library.path.join(&path)) {
        Ok(Some(o)) if Some(hash(&o).as_str()) == field(form, "hash") => o,
        Ok(_) => {
            let text = "The playlist has been changed in the meantime. Open it again.";
            return Ok(Err(text.to_owned()));
        }
        Err(e) => return Ok(Err(e)),
    };
    let format = Format::of(&path).unwrap_or(Format::M3u8);
    let mut list = Playlist::parse(&old, format);
    let folder = folder_of(&path);
    let name = short(&path);
    let action = field(form, "action").unwrap_or_default();
    if list.automatic.is_some() && matches!(action, "save" | "repair" | "delete") {
        return Ok(Err("This playlist fills itself by rules.".to_owned()));
    }
    let mut changes = Changes::new();
    let mut to = path.clone();
    let title = match action {
        "save" => {
            rearranged(&mut list, form, &library.path, folder);
            changes.add(library, &path, Some(&old), Some(list.build(format)));
            format!("Playlist {name}")
        }
        "repair" => {
            let files = lock(&app.db).files(library.id)?;
            let n = repair(app, library, folder, &Index::new(&files), &mut list);
            changes.add(library, &path, Some(&old), Some(list.build(format)));
            format!("Playlist {name}: {n} files found again")
        }
        "delete" => {
            changes.add(library, &path, Some(&old), None);
            format!("Delete playlist {name}")
        }
        "copy" => {
            let format = field(form, "format");
            let format = format.and_then(|f| Format::ALL.into_iter().find(|g| g.ending() == f));
            let Some(format) = format else {
                return Ok(Err("Choose a format.".to_owned()));
            };
            to = path.with_extension(format.ending());
            if library.path.join(&to).exists() {
                return Ok(Err(format!("{} already exists.", to.display())));
            }
            list.automatic = None;
            changes.add(library, &to, None, Some(list.build(format)));
            format!("Playlist {name} as {}", format.ending().to_uppercase())
        }
        _ => return Ok(Err("Choose what to do.".to_owned())),
    };
    let run = changes.store(app, &title, true)?;
    let to = match (action, run) {
        ("delete", Some(run)) => format!("/changes/{run}"),
        _ => ui::playlists::url(library.id, &to, run),
    };
    Ok(Ok((run, to)))
}

/// Folder and format for new playlists.
pub(super) async fn save_settings(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let answer = blocking(move || {
        let format = field(&form, "format");
        let format = format.and_then(|f| Format::ALL.into_iter().find(|g| g.ending() == f));
        let folder = folder_field(&form);
        app.change_config(|c| {
            c.playlists.folder = folder;
            c.playlists.format = format.unwrap_or(c.playlists.format);
        })?;
        app.request(Task::Lists);
        Ok(())
    });
    saved(answer.await)
}

fn saved(answer: Result<(), AppError>) -> Reply {
    match answer {
        Ok(()) => Ok(Redirect::to("/playlists").into_response()),
        Err(e) => {
            let page = html(ui::message("Not saved", &format!("{:#}", e.0)));
            Ok((StatusCode::BAD_REQUEST, page).into_response())
        }
    }
}

fn parse<T: serde::de::DeserializeOwned>(text: Option<&str>) -> Option<T> {
    serde_json::from_value(text?.into()).ok()
}

fn automatic_from(form: &[(String, String)]) -> Automatic {
    let all = |name: &str| -> Vec<&str> {
        let found = form.iter().filter(|(n, _)| n == name);
        found.map(|(_, v)| v.as_str()).collect()
    };
    let (what, how, value) = (all("field"), all("is"), all("value"));
    let rules = what.iter().zip(&how).zip(&value).filter_map(|((f, i), v)| {
        let is: How = parse(Some(i))?;
        let rule = Rule {
            field: parse::<What>(Some(f))?,
            is,
            value: v.trim().to_owned(),
        };
        // empty lines of the form
        (is == How::Missing || !rule.value.is_empty()).then_some(rule)
    });
    Automatic {
        name: field(form, "name").unwrap_or_default().trim().to_owned(),
        any: field(form, "any") == Some("any"),
        sort: parse::<Column>(field(form, "sort")).unwrap_or_default(),
        descending: field(form, "descending").is_some(),
        limit: field(form, "limit")
            .and_then(|l| l.trim().parse().ok())
            .unwrap_or(0),
        rules: rules.collect(),
    }
}

/// Saves or removes an automatic playlist.
pub(super) async fn save_automatic(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let answer = blocking(move || {
        let old = field(&form, "old").unwrap_or_default().to_owned();
        let new = automatic_from(&form);
        let remove = field(&form, "action") == Some("remove");
        app.change_config(|c| {
            let all = &mut c.playlists.automatic;
            let at = all.iter().position(|a| a.name == old);
            match (at, remove) {
                (Some(i), true) => {
                    all.remove(i);
                }
                (Some(i), false) => all[i] = new.clone(),
                (None, false) => all.push(new.clone()),
                (None, true) => {}
            }
        })?;
        if !old.is_empty() && (remove || file_name(&old) != file_name(&new.name)) {
            release(&app, &old)?;
        }
        app.request(Task::Lists);
        Ok(())
    });
    saved(answer.await)
}

/// The file of an automatic playlist that is no more becomes an ordinary one.
fn release(app: &App, name: &str) -> Result<()> {
    let config = &app.view().config;
    let Some(path) = config.playlists.place(name) else {
        return Ok(());
    };
    for l in app.libraries.iter().filter(|l| config.may_write(&l.path)) {
        if let Ok(mut list) = playlist::read(&l.path, &path) {
            if list.automatic.take().is_some() {
                let data = list.build(config.playlists.format);
                let written = edit::write_file(&l.path.join(&path), 0, Some(&data));
                written.map_err(anyhow::Error::msg)?;
            }
        }
    }
    Ok(())
}

/// Writes the automatic playlists whose contents have changed.
pub(super) fn write_automatic(app: &App, db: &Db) -> Vec<String> {
    let config = match Config::load(&app.config_file) {
        Ok(c) => c,
        Err(_) => return Vec::new(), // already reported
    };
    let lists = &config.playlists;
    if !config.has(Feature::Playlists) || lists.automatic.is_empty() {
        return Vec::new();
    }
    let mut errors = Vec::new();
    for l in app.libraries.iter().filter(|l| config.may_write(&l.path)) {
        let files = match db.files(l.id) {
            Ok(f) => f,
            Err(e) => return vec![e.to_string()],
        };
        for a in &lists.automatic {
            let Some(path) = lists.place(&a.name) else {
                continue;
            };
            let full = l.path.join(&path);
            let (data, n) = a.build(&files, folder_of(&path), lists.format);
            let result = edit::read_file(&full).and_then(|old| match old {
                Some(o) if o == data => Ok(()),
                Some(o) if Playlist::parse(&o, lists.format).automatic.is_none() => {
                    Err("there is another playlist with this name, which stays".to_owned())
                }
                None if n == 0 => Ok(()),
                _ => edit::write_file(&full, 0, Some(&data)),
            });
            match result {
                Ok(()) => remember(app, l.id, path),
                Err(e) => errors.push(format!("automatic playlist {:?}: {e}", a.name)),
            }
        }
    }
    errors
}

fn remember(app: &App, library: i64, path: PathBuf) {
    let mut all = lock(&app.playlists);
    if !all.iter().any(|(l, p)| *l == library && *p == path) {
        all.push((library, path));
    }
}

/// Playlists a run has created or moved.
pub(super) fn follow(app: &App, db: &Db, run: i64) -> Result<()> {
    for c in db.changes_with(run, &[Status::Done, Status::Undone])? {
        let Some(l) = app.libraries.iter().find(|l| l.path == c.plan.library) else {
            continue;
        };
        if Format::of(&c.plan.path).is_none() {
            continue;
        }
        if let Values::Place { place } = &c.plan.after {
            remember(app, l.id, PathBuf::from(place));
        }
        remember(app, l.id, c.plan.path);
    }
    Ok(())
}
