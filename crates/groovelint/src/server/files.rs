//! The file browser and editing by hand.

use super::*;
use groovelint_core::about;
use groovelint_core::cue::Song;
use groovelint_core::db::{Browse, Column, File, Group};
use groovelint_core::edit::{Details, Field, Fields};
use groovelint_core::i18n::tr;
use groovelint_core::journal::Status;
use groovelint_core::overview::Kind;
use groovelint_core::steps::{current, plan, Step};
use groovelint_core::t;

/// Rows per page.
pub const ROWS: usize = 500;
/// Entries of the list on the left.
const ENTRIES: usize = 500;
/// Files changed at once.
pub const MAX_FILES: usize = 5000;
/// Above this, only what the scan knows is shown for several files.
const READ_ALL: usize = 40;
const SUGGESTIONS: usize = 12;
/// Between several values of a field.
const BETWEEN: &str = "; ";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Place {
    /// A `Group`, or empty for folders.
    pub view: String,
    pub lib: Option<i64>,
    pub folder: String,
    pub value: Option<String>,
    pub sub: Option<String>,
    pub q: String,
    pub sort: Column,
    pub desc: Option<String>,
    pub page: usize,
    /// Filter for the list on the left.
    pub find: String,
    /// The file to show, as "library:path".
    pub file: String,
    /// Opens the page of the list that holds this file, also as "library:path".
    pub near: String,
}

impl Place {
    pub fn group(&self) -> Option<Group> {
        serde_json::from_value(self.view.clone().into()).ok()
    }
}

pub struct Entry {
    pub library: i64,
    /// Folder or value.
    pub value: String,
    pub name: String,
    pub count: usize,
}

pub struct Listing {
    pub place: Place,
    pub entries: Vec<Entry>,
    pub more_entries: usize,
    pub files: Vec<(i64, File)>,
    pub total: usize,
    pub panel: Panel,
}

/// The right side.
#[derive(Default)]
pub struct Panel {
    /// "library:path" and name.
    pub files: Vec<(String, String)>,
    pub values: Vec<(Field, Shown)>,
    /// Fields that are not on the list.
    pub others: Vec<(Field, Shown)>,
    /// Whether fields can be added.
    pub own: bool,
    pub details: Option<Details>,
    /// Path of the picture, and whether it is embedded.
    pub picture: Option<(String, bool)>,
    /// The file for the player.
    pub listen: Option<(i64, File, Config)>,
    /// The tracks in its cue sheet.
    pub songs: Vec<Song>,
    /// The page for changing it.
    pub covers: bool,
    pub sound: bool,
    pub analysis: bool,
    pub locked: bool,
    pub problem: Option<String>,
    pub mp3: bool,
    /// Whether a file has the tags of MP3 files.
    pub id3v2: bool,
    /// Whether Traktor knows a file.
    pub traktor: bool,
    pub groups: Vec<String>,
    /// The tool that reads file names.
    pub file_names: bool,
    /// Sorting by path templates is switched on.
    pub sort: bool,
    /// To add files to, if that is possible.
    pub playlists: Option<Vec<(String, String)>>,
}

pub enum Shown {
    Same(String),
    Different,
}

pub(super) async fn browse(State(app): State<Arc<App>>, Query(place): Query<Place>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let listing = list(&app, place)?;
        Ok(html(ui::files::browse(&app, &view, &listing)))
    })
    .await
}

fn list(app: &App, mut place: Place) -> Result<Listing> {
    let group = place.group();
    if place.lib.is_none() && group.is_none() && app.libraries.len() == 1 {
        place.lib = Some(app.libraries[0].id);
    }
    // a link to a file opens its folder
    if let (Some((lib, path)), None, "") = (place.file.split_once(':'), group, &*place.folder) {
        place.lib = lib.parse().ok();
        let folder = Path::new(path).parent().unwrap_or(Path::new(""));
        place.folder = folder.to_string_lossy().into_owned();
    }
    let db = lock(&app.db);
    let mut entries = match group {
        Some(g) => values(&db, g, &place.find)?,
        None => folders(app, &db, &place)?,
    };
    let more_entries = entries.len().saturating_sub(ENTRIES);
    entries.truncate(ENTRIES);
    let filter = Browse {
        folder: match (group, place.lib) {
            (None, Some(lib)) => Some((lib, PathBuf::from(&place.folder))),
            _ => None,
        },
        subfolders: place.sub.is_some() || !place.q.trim().is_empty(),
        value: group.and_then(|g| Some((g, place.value.clone()?))),
        search: place.q.clone(),
        sort: place.sort,
        descending: place.desc.is_some(),
        offset: place.page.min(1 << 32) * ROWS,
        limit: ROWS,
        near: (place.near.split_once(':'))
            .and_then(|(lib, path)| Some((lib.parse().ok()?, PathBuf::from(path)))),
    };
    // without a choice on the left, everything would be listed
    let nothing = filter.value.is_none() && filter.folder.is_none() && place.q.trim().is_empty();
    let (files, total) = match nothing {
        true => (Vec::new(), 0),
        false => {
            let found = db.browse(&filter)?;
            place.page = found.offset / ROWS;
            (found.files, found.total)
        }
    };
    drop(db);
    let panel = match place.file.is_empty() {
        true => Panel::default(),
        false => panel(app, &[place.file.clone()])?,
    };
    Ok(Listing {
        place,
        entries,
        more_entries,
        files,
        total,
        panel,
    })
}

fn folders(app: &App, db: &Db, place: &Place) -> Result<Vec<Entry>> {
    let Some(library) = place.lib else {
        let all = app.libraries.iter().map(|l| {
            Ok(Entry {
                library: l.id,
                value: String::new(),
                name: l.path.to_string_lossy().into_owned(),
                count: db.file_count(l.id)? as usize,
            })
        });
        return all.collect();
    };
    let find = place.find.to_lowercase();
    let all = db.subfolders(library, Path::new(&place.folder))?;
    let all = all
        .into_iter()
        .filter(|(n, _)| n.to_lowercase().contains(&find));
    Ok(all
        .map(|(name, count)| Entry {
            library,
            value: match place.folder.as_str() {
                "" => name.clone(),
                folder => format!("{folder}/{name}"),
            },
            name,
            count,
        })
        .collect())
}

fn values(db: &Db, group: Group, find: &str) -> Result<Vec<Entry>> {
    let find = find.to_lowercase();
    let all = db.values(group)?.into_iter();
    let mut all: Vec<Entry> = all
        .filter(|(v, _)| v.to_lowercase().contains(&find))
        .map(|(value, count)| Entry {
            library: 0,
            name: value.clone(),
            value,
            count,
        })
        .collect();
    all.sort_by_cached_key(|e| (e.name.to_lowercase(), e.name.clone()));
    if group == Group::Year {
        all.reverse();
    }
    Ok(all)
}

/// The files that are named in a form and known to the scan.
pub(super) fn known(app: &App, names: &[String]) -> Result<Vec<(Library, File)>> {
    let db = lock(&app.db);
    let mut out = Vec::new();
    for name in names.iter().take(MAX_FILES) {
        let Some((id, path)) = name.split_once(':') else {
            continue;
        };
        let library = app.libraries.iter().find(|l| l.id.to_string() == id);
        if let Some(l) = library {
            let file = db.file(l.id, Path::new(path))?;
            out.extend(file.map(|f| (l.clone(), f)));
        }
    }
    Ok(out)
}

/// What these files have in common, as far as the scan knows it.
pub fn shared(files: &[&File], fields: &[Field]) -> Vec<(Field, Shown)> {
    let tracks: Vec<_> = files.iter().filter_map(|f| f.track.as_ref().ok()).collect();
    let shown = |f: Field| {
        let mut all = tracks.iter().map(|t| f.of(t).unwrap_or_default());
        let first = all.next().unwrap_or_default();
        match all.all(|v| v == first) {
            true => Shown::Same(first.split('\0').collect::<Vec<_>>().join(BETWEEN)),
            false => Shown::Different,
        }
    };
    fields.iter().map(|f| (*f, shown(*f))).collect()
}

fn panel(app: &App, names: &[String]) -> Result<Panel> {
    let files = known(app, names)?;
    let config = app.fresh_view()?;
    let mut panel = Panel {
        locked: files.iter().any(|(l, _)| !config.config.may_write(&l.path)),
        mp3: files.iter().any(|(_, f)| edit::is_mp3(&f.path)),
        id3v2: files.iter().any(|(_, f)| edit::has_id3v2(&f.path)),
        groups: config
            .config
            .action_group
            .iter()
            .filter(|_| config.config.has(Feature::Actions))
            .map(|g| g.name.clone())
            .collect(),
        file_names: config.config.has(Feature::FileNames),
        sort: config.config.has(Feature::Sort),
        playlists: (config.config.has(Feature::Playlists) && !files.is_empty()).then(|| {
            let lib = format!("{}:", files[0].0.id);
            let mut all = playlists::choices(app);
            all.retain(|(id, _)| id.starts_with(&lib));
            all
        }),
        ..Panel::default()
    };
    let fields: Vec<Field> = match files.len() > READ_ALL {
        true => Field::ALL.into_iter().filter(|f| f.scanned()).collect(),
        false => Field::ALL.to_vec(),
    };
    let mut all: Option<Fields> = None;
    let mut different: BTreeSet<Field> = BTreeSet::new();
    for (library, file) in &files {
        let path = file.path.to_string_lossy();
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        panel.files.push((format!("{}:{path}", library.id), name));
        let values = match current(&library.path, file, &fields) {
            Ok(v) if edit::supported(&file.path) => v,
            Ok(v) => {
                panel.problem = Some(format!(
                    "{path}: {}",
                    t!("this file type cannot be changed yet")
                ));
                v
            }
            Err(e) => {
                panel.problem = Some(format!("{path}: {e}"));
                continue;
            }
        };
        match &all {
            None => all = Some(values),
            Some(first) => {
                different.extend(fields.iter().filter(|f| first[f] != values[f]));
            }
        }
    }
    let all = all.unwrap_or_default();
    panel.own = files.len() <= READ_ALL;
    let traktor = |(l, f): &(Library, File)| edit::knows_traktor(&l.path.join(&f.path));
    // for many files, a few of them have to do
    panel.traktor = files.iter().take(READ_ALL).any(traktor);
    if panel.own {
        let read =
            |(l, f): &(Library, File)| edit::others(&l.path.join(&f.path)).unwrap_or_default();
        let found: Vec<Fields> = files.iter().map(read).collect();
        let names: BTreeSet<Field> = found.iter().flat_map(|f| f.keys().copied()).collect();
        let shown = names.into_iter().map(|f| {
            let first = found[0].get(&f);
            let same = found.iter().all(|o| o.get(&f) == first);
            let text = first.map(|v| v.join(BETWEEN)).unwrap_or_default();
            (
                f,
                if same {
                    Shown::Same(text)
                } else {
                    Shown::Different
                },
            )
        });
        panel.others = shown.collect();
    }
    panel.values = all
        .iter()
        .map(|(f, v)| match different.contains(f) {
            true => (*f, Shown::Different),
            false => (*f, Shown::Same(v.join(BETWEEN))),
        })
        .collect();
    if let [(library, file)] = files.as_slice() {
        let picture = thumbs::picture_of_file(&lock(&app.db), library.id, &file.path)?;
        panel.picture = picture.map(|(p, own)| (p.to_string_lossy().into_owned(), own));
        panel.covers = config.config.has(Feature::Covers);
        panel.sound = config.config.has(Feature::Matching);
        panel.analysis = config.config.has(Feature::Analysis);
        panel.listen = Some((library.id, file.clone(), config.config.clone()));
        panel.songs = ui::songs_of(&library.path, file);
        panel.details = edit::details(&library.path.join(&file.path)).ok();
    }
    Ok(panel)
}

fn chosen_files(form: &[(String, String)]) -> Vec<String> {
    let files = form.iter().filter(|(n, _)| n == "file");
    files.map(|(_, v)| v.clone()).collect()
}

/// Only the right side, for the script.
pub(super) async fn show(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let names = chosen_files(&fields(&body));
    let panel = blocking(move || panel(&app, &names)).await?;
    Ok(html(ui::files::panel(&panel)))
}

/// Values as typed, separated by semicolons where there can be several.
pub(super) fn typed(field: Field, text: &str) -> Vec<String> {
    let parts: Vec<&str> = match field.several() && !text.contains('\n') {
        // an address can contain a semicolon, but no space
        true if field.is_address() => text.split(BETWEEN).collect(),
        true => text.split(';').collect(),
        false => vec![text],
    };
    let parts = parts.into_iter().map(str::trim).filter(|v| !v.is_empty());
    parts.map(str::to_owned).collect()
}

/// Only a colour may get into a field for colours.
pub(super) fn color(
    f: Field,
    old: Option<&str>,
    new: &[String],
) -> std::result::Result<(), String> {
    let wrong = |v: &&String| !about::is_color(v);
    match new.iter().find(wrong) {
        Some(v) if about::holds_color(f.name(), old.unwrap_or_default()) => Err(t!(
            "{}: “{}” is not a colour. It needs six digits from 0 to 9 and a to f, such as 00b8ff.",
            tr(f.name()),
            v
        )),
        _ => Ok(()),
    }
}

/// What the buttons of the form ask for, with a title.
fn wanted(
    app: &App,
    form: &[(String, String)],
) -> std::result::Result<(Vec<Step>, String), String> {
    let action = field(form, "action").unwrap_or_default();
    if action == "group" {
        let name = field(form, "group").unwrap_or_default();
        let config = &app.view().config;
        let group = config.action_group.iter().find(|g| g.name == name);
        let group = group.ok_or(t!("Choose an action group."))?;
        return Ok((group.steps.clone(), group.name.clone()));
    }
    if !matches!(action, "save" | "preview" | "") {
        let step = groups::step(form)?;
        let title = step.describe();
        return Ok((vec![step], title));
    }
    let mut steps = Vec::new();
    let mut names = Vec::new();
    let mut all: Vec<(Field, String)> = Field::ALL.iter().map(|f| (*f, f.id())).collect();
    let own = form.iter().filter_map(|(n, _)| n.strip_prefix("o."));
    let own = own.filter_map(|n| Some((Field::by_id(n)?, n.to_owned())));
    all.extend(own.filter(|(f, _)| matches!(f, Field::Other(_))));
    for (f, name) in all {
        // unlike `field`, an empty text counts
        let part = |kind: &str| {
            let name = format!("{kind}.{name}");
            let found = form.iter().find(|(n, _)| *n == name);
            found.map(|(_, v)| v.as_str())
        };
        // browsers turn line breaks into CR LF
        let plain = |t: &str| t.replace("\r\n", "\n");
        let values = match (part("x"), part("f"), part("o")) {
            (Some(_), ..) => Vec::new(),
            (None, Some(new), Some(old)) if plain(new) != plain(old) => typed(f, new),
            _ => continue,
        };
        color(f, part("o"), &values)?;
        steps.push(Step::Set { field: f, values });
        names.push(tr(f.name()));
    }
    let new = field(form, "new.name").unwrap_or_default().trim();
    let value = field(form, "new.value").unwrap_or_default().trim();
    if !new.is_empty() || !value.is_empty() {
        let f = Field::typed(new).ok_or(t!("The new field needs a name in plain letters."))?;
        if value.is_empty() {
            return Err(t!("The new field {} needs a value.", tr(f.name())));
        }
        color(f, None, &typed(f, value))?;
        steps.push(Step::Set {
            field: f,
            values: typed(f, value),
        });
        names.push(tr(f.name()));
    }
    if steps.is_empty() {
        return Err(t!("Nothing has been changed.").to_owned());
    }
    Ok((steps, t!("Edit {}", names.join(", "))))
}

pub(super) async fn change(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Reply {
    let form = fields(&body);
    let script = headers
        .get(header::ACCEPT)
        .is_some_and(|a| a == "application/json");
    let (inner, sent) = (app.clone(), form.clone());
    let answer = blocking(move || store(&inner, &sent)).await?;
    match answer {
        Ok((run, true)) if !script && field(&form, "back") == Some("album") => {
            // most albums are done in a moment; for others, the page of the run shows how far it is
            for _ in 0..50 {
                if !app.pending(run) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            let album = blocking(move || album_after(&app, run, &form)).await?;
            Ok(album.map_or_else(|| to_run(Some(run)), |to| Redirect::to(&to).into_response()))
        }
        Ok((run, apply)) if script => json(&serde_json::json!({ "run": run, "applied": apply })),
        Ok((run, _)) => Ok(to_run(Some(run))),
        Err(text) if script => {
            let mut r = json(&serde_json::json!({ "error": text }))?;
            *r.status_mut() = StatusCode::BAD_REQUEST;
            Ok(r)
        }
        Err(text) => {
            let page = html(ui::message(t!("This does not work"), &text));
            Ok((StatusCode::BAD_REQUEST, page).into_response())
        }
    }
}

/// The page of the album after its tags have changed, perhaps under a new name; `None` if
/// that is not done yet or has not worked everywhere.
fn album_after(app: &App, run: i64, form: &[(String, String)]) -> Result<Option<String>> {
    if app.pending(run) {
        return Ok(None);
    }
    let stored = lock(&app.db).run(run)?;
    if stored.is_none_or(|r| r.count(Status::Done) != r.total()) {
        return Ok(None);
    }
    let files = known(app, &chosen_files(form))?;
    let Some(track) = files.iter().find_map(|(_, f)| f.track.as_ref().ok()) else {
        return Ok(None);
    };
    let Some(album) = track.album.as_deref().filter(|a| !a.trim().is_empty()) else {
        return Ok(None);
    };
    // without an artist, the page was about all albums of this name
    let artist = field(form, "by").filter(|a| !a.is_empty());
    let artist = artist.and(track.album_artist.as_deref().or(track.artist.as_deref()));
    let to = ui::library::url(Kind::Album, album, artist.unwrap_or_default());
    Ok(Some(format!("{to}&changed={run}")))
}

/// Creates the run; saving is the permission to apply it at once.
fn store(app: &App, form: &[(String, String)]) -> Result<std::result::Result<(i64, bool), String>> {
    if !lock(&app.pending).is_empty() {
        return Ok(Err(t!(
            "Files are still being changed. Try again in a moment."
        )
        .to_owned()));
    }
    if field(form, "action") == Some("playlist") {
        let files = known(app, &chosen_files(form))?;
        let added = playlists::add(app, form, &files)?;
        return Ok(added.map(|run| (run, true)));
    }
    if field(form, "action") == Some("rename") {
        let names = chosen_files(form);
        if names.len() > MAX_FILES {
            return Ok(Err(t!("At most {} files at once.", MAX_FILES)));
        }
        let run = rename::from_tags(app, form, &known(app, &names)?)?;
        return Ok(run.map(|run| (run, false)));
    }
    if field(form, "action") == Some("sort") {
        let names = chosen_files(form);
        if names.len() > MAX_FILES {
            return Ok(Err(t!("At most {} files at once.", MAX_FILES)));
        }
        let run = sort::chosen(app, &known(app, &names)?)?;
        return Ok(run.map(|run| (run, false)));
    }
    let (steps, title) = match wanted(app, form) {
        Ok(w) => w,
        Err(e) => return Ok(Err(e)),
    };
    let names = chosen_files(form);
    if names.len() > MAX_FILES {
        return Ok(Err(t!("At most {} files at once.", MAX_FILES)));
    }
    let files = known(app, &names)?;
    let view = app.fresh_view()?;
    if let Some((l, _)) = files.iter().find(|(l, _)| !view.config.may_write(&l.path)) {
        return Ok(Err(t!(
            "groovelint may not change files in {} yet. Allow it in the settings.",
            l.path.to_string_lossy()
        )));
    }
    let list: Vec<(&Path, &File)> = files.iter().map(|(l, f)| (l.path.as_path(), f)).collect();
    let (plans, left_out) = match plan(&list, &steps) {
        Ok(p) => p,
        Err(e) => return Ok(Err(e)),
    };
    let run = match store_plans(app, title, &plans, &left_out)? {
        Ok(run) => run,
        Err(e) => return Ok(Err(e)),
    };
    let apply = field(form, "action") == Some("save");
    if apply {
        app.request(Task::Apply(run));
    }
    Ok(Ok((run, apply)))
}

/// Creates the preview, or says why there is none.
pub(super) fn store_plans(
    app: &App,
    mut title: String,
    plans: &[Plan],
    left_out: &[String],
) -> Result<std::result::Result<i64, String>> {
    if plans.is_empty() {
        let text = left_out.first().cloned();
        let text = text.unwrap_or_else(|| t!("Nothing has to be changed.").to_owned());
        return Ok(Err(text));
    }
    if let [one] = plans {
        title += &format!(": {}", one.path.to_string_lossy());
    }
    if !left_out.is_empty() {
        title += &format!(" {}", t!("({} files left out)", left_out.len()));
    }
    Ok(Ok(lock(&app.db).add_run(&title, now(), &[], plans)?))
}

#[derive(Deserialize)]
pub struct RunQuery {
    run: i64,
}

/// How saving went, for the script.
pub(super) async fn outcome(State(app): State<Arc<App>>, Query(q): Query<RunQuery>) -> Reply {
    let answer = blocking(move || {
        let busy = app.pending(q.run);
        let now = app.scan_state();
        // something else is first, such as a scan
        let waiting = busy
            && match now.run {
                Some(r) => r != q.run,
                None => now.activity != "Changing",
            };
        let db = lock(&app.db);
        let Some(run) = db.run(q.run)? else {
            return Ok(serde_json::json!({ "error": "gone" }));
        };
        let failed = db.changes_with(q.run, &[Status::Failed, Status::Done])?;
        let messages: Vec<String> = failed
            .iter()
            .filter_map(|c| {
                let path = c.plan.path.to_string_lossy();
                Some(format!("{path}: {}", c.message.as_ref()?))
            })
            .take(5)
            .collect();
        Ok(serde_json::json!({
            "busy": busy,
            "waiting": waiting,
            "text": crate::ui::scan_text(&now),
            "at": now.done,
            "of": now.total,
            "file": now.file,
            "done": run.count(Status::Done),
            "undone": run.count(Status::Undone),
            "failed": run.count(Status::Failed),
            "messages": messages,
        }))
    });
    json(&answer.await?)
}

#[derive(Deserialize)]
pub struct SuggestQuery {
    field: String,
    q: String,
}

/// Values of other files, the best first.
pub(super) async fn suggest(State(app): State<Arc<App>>, Query(q): Query<SuggestQuery>) -> Reply {
    let groups: &[Group] = match Field::by_id(&q.field) {
        Some(Field::Genre) => &[Group::Genre],
        Some(Field::Artist | Field::AlbumArtist | Field::Composer | Field::Remixer) => {
            &[Group::Artist, Group::AlbumArtist]
        }
        Some(Field::Album) => &[Group::Album],
        _ => &[],
    };
    let found = blocking(move || {
        let mut all: BTreeMap<String, usize> = BTreeMap::new();
        for g in groups {
            for (v, n) in lock(&app.db).values(*g)? {
                *all.entry(v).or_default() += n;
            }
        }
        Ok(best(all, &q.q))
    });
    json(&found.await?)
}

#[derive(Deserialize)]
pub(super) struct Named {
    name: String,
}

/// What a new field with this name takes: a list, or a text.
pub(super) async fn new_field(Query(q): Query<Named>) -> Reply {
    let hint = Some(t!("Value"));
    let control =
        Field::typed(&q.name).map(|f| ui::files::control(f, "", hint, "new-value-of", "new.value"));
    Ok(html(control.unwrap_or_default()))
}

/// Beginnings first, then beginnings of words, then the rest; frequent ones first.
fn best(all: BTreeMap<String, usize>, text: &str) -> Vec<String> {
    let text = text.trim().to_lowercase();
    let mut found: Vec<(u8, std::cmp::Reverse<usize>, String)> = all
        .into_iter()
        .filter_map(|(v, n)| {
            let low = v.to_lowercase();
            let rank = if low.starts_with(&text) {
                0
            } else if low
                .match_indices(&text)
                .any(|(i, _)| low[..i].ends_with(|c: char| !c.is_alphanumeric()))
            {
                1
            } else if low.contains(&text) {
                2
            } else {
                return None;
            };
            (!v.is_empty()).then_some((rank, std::cmp::Reverse(n), v))
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .take(SUGGESTIONS)
        .map(|(_, _, v)| v)
        .collect()
}

fn name_options(form: &[(String, String)]) -> std::result::Result<filename::Options, String> {
    let get = |name: &str| field(form, name).unwrap_or_default().trim();
    let text = match get("custom") {
        "" => get("pattern"),
        own => own,
    };
    Ok(filename::Options {
        pattern: match text {
            "" => None,
            text => Some(filename::Pattern::parse(text)?),
        },
        overwrite: true,
        drop_brackets: field(form, "brackets").is_some(),
    })
}

/// Reads the names of one file, to fill in the form.
pub(super) async fn from_name(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let answer = blocking(move || {
        let files = known(&app, &chosen_files(&form))?;
        let Some((_, file)) = files.first() else {
            return Ok(serde_json::json!({ "error": "This file is unknown." }));
        };
        let options = match name_options(&form) {
            Ok(o) => o,
            Err(e) => return Ok(serde_json::json!({ "error": e })),
        };
        Ok(match filename::read(&file.path, &options) {
            Some(f) => serde_json::json!({ "values": f }),
            None => serde_json::json!({ "error": "The name does not fit this pattern." }),
        })
    });
    json(&answer.await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_are_ranked() {
        let all = [
            ("House", 90),
            ("Techno", 5),
            ("Techhouse", 9),
            ("Minimal Techno", 50),
            ("", 7),
        ];
        let all: BTreeMap<_, _> = all.map(|(v, n)| (v.to_owned(), n)).into();
        assert_eq!(
            best(all.clone(), "T"),
            ["Techhouse", "Techno", "Minimal Techno"]
        );
        assert_eq!(best(all.clone(), "house"), ["House", "Techhouse"]);
        assert!(best(all, "xyz").is_empty());
    }

    #[test]
    fn only_genres_are_split() {
        assert_eq!(typed(Field::Genre, "House; Techno ;"), ["House", "Techno"]);
        assert_eq!(typed(Field::Title, " A; B "), ["A; B"]);
        assert_eq!(typed(Field::Artist, "A; B"), ["A", "B"]);
        assert!(typed(Field::Title, "  ").is_empty());
    }
}
