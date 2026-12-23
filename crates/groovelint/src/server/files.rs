//! The file browser and editing by hand.

use super::*;
use groovelint_core::db::{Browse, Column, File, Group};
use groovelint_core::edit::{Details, Field, Fields};
use groovelint_core::journal::{Status, Values};

/// Rows per page.
pub const ROWS: usize = 500;
/// Entries of the list on the left.
const ENTRIES: usize = 500;
/// Files changed at once.
const MAX_FILES: usize = 5000;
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
    pub details: Option<Details>,
    pub picture: bool,
    pub locked: bool,
    pub problem: Option<String>,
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
        offset: place.page.saturating_mul(ROWS),
        limit: ROWS,
    };
    // without a choice on the left, everything would be listed
    let nothing = filter.value.is_none() && filter.folder.is_none() && place.q.trim().is_empty();
    let (files, total) = match nothing {
        true => (Vec::new(), 0),
        false => db.browse(&filter)?,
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
fn known(app: &App, names: &[String]) -> Result<Vec<(Library, File)>> {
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

/// The present values, from the scan if it knows all of these fields.
fn current(
    library: &Library,
    file: &File,
    fields: &[Field],
) -> std::result::Result<Fields, String> {
    match &file.track {
        Ok(track) if fields.iter().all(|f| f.scanned()) => {
            let values = |f: Field| -> Vec<String> {
                let v = f.of(track).into_iter().flat_map(|v| v.split('\0'));
                v.map(str::to_owned).collect()
            };
            Ok(fields.iter().map(|f| (*f, values(*f))).collect())
        }
        _ => edit::read(&library.path.join(&file.path), fields.iter().copied()),
    }
}

fn panel(app: &App, names: &[String]) -> Result<Panel> {
    let files = known(app, names)?;
    let config = app.fresh_view()?;
    let mut panel = Panel {
        locked: files.iter().any(|(l, _)| !config.config.may_write(&l.path)),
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
        let values = match current(library, file, &fields) {
            Ok(v) if edit::supported(&file.path) => v,
            Ok(v) => {
                panel.problem = Some(format!("{path}: this file type cannot be changed yet"));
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
    panel.values = all
        .iter()
        .map(|(f, v)| match different.contains(f) {
            true => (*f, Shown::Different),
            false => (*f, Shown::Same(v.join(BETWEEN))),
        })
        .collect();
    if let [(library, file)] = files.as_slice() {
        panel.picture = file.track.as_ref().is_ok_and(|t| t.embedded_pictures > 0);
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

/// Values as typed: only the genre can be several.
fn typed(field: Field, text: &str) -> Vec<String> {
    let parts: Vec<&str> = match field {
        Field::Genre => text.split(';').collect(),
        _ => vec![text],
    };
    let parts = parts.into_iter().map(str::trim).filter(|v| !v.is_empty());
    parts.map(str::to_owned).collect()
}

fn name_of(field: Field) -> String {
    let name = serde_json::to_value(field).ok();
    name.and_then(|n| Some(n.as_str()?.to_owned()))
        .unwrap_or_default()
}

fn field_named(name: &str) -> Option<Field> {
    serde_json::from_value(name.into()).ok()
}

/// What to do with each file.
enum Edit {
    Set(Fields),
    Copy {
        from: Field,
        to: Field,
    },
    Number {
        start: usize,
        per_folder: bool,
        total: bool,
    },
    Names(Box<filename::Options>),
}

fn wanted(form: &[(String, String)]) -> std::result::Result<Edit, String> {
    let get = |name: &str| field(form, name).unwrap_or_default();
    Ok(match get("action") {
        "copy" => match (field_named(get("from")), field_named(get("to"))) {
            (Some(from), Some(to)) if from != to => Edit::Copy { from, to },
            _ => return Err("Choose two different fields.".to_owned()),
        },
        "number" => Edit::Number {
            start: get("start").parse().unwrap_or(1),
            per_folder: field(form, "per_folder").is_some(),
            total: field(form, "with_total").is_some(),
        },
        "names" => Edit::Names(Box::new(names(form)?)),
        _ => {
            let mut set = Fields::new();
            for f in Field::ALL {
                let name = name_of(f);
                // unlike `field`, an empty text counts
                let part = |kind: &str| {
                    let name = format!("{kind}.{name}");
                    let found = form.iter().find(|(n, _)| *n == name);
                    found.map(|(_, v)| v.as_str())
                };
                if part("x").is_some() {
                    set.insert(f, Vec::new());
                } else if let (Some(new), Some(old)) = (part("f"), part("o")) {
                    // browsers turn line breaks into CR LF
                    if new.replace("\r\n", "\n") != old.replace("\r\n", "\n") {
                        set.insert(f, typed(f, new));
                    }
                }
            }
            if set.is_empty() {
                return Err("Nothing has been changed.".to_owned());
            }
            Edit::Set(set)
        }
    })
}

fn names(form: &[(String, String)]) -> std::result::Result<filename::Options, String> {
    let get = |name: &str| field(form, name).unwrap_or_default().trim();
    let text = match get("custom") {
        "" => get("pattern"),
        custom => custom,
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

/// Plans for the files, and those left out with the reason.
fn plans(files: &[(Library, File)], edit: &Edit) -> (Vec<Plan>, Vec<String>) {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    let folder = |f: &File| f.path.parent().map(Path::to_path_buf);
    let mut counts: BTreeMap<Option<(i64, Option<PathBuf>)>, usize> = BTreeMap::new();
    let key = |l: &Library, f: &File| match edit {
        Edit::Number {
            per_folder: true, ..
        } => Some((l.id, folder(f))),
        _ => None,
    };
    for (l, f) in files {
        *counts.entry(key(l, f)).or_default() += 1;
    }
    let mut next: BTreeMap<Option<(i64, Option<PathBuf>)>, usize> = BTreeMap::new();
    for (l, f) in files {
        let path = f.path.to_string_lossy();
        if !edit::supported(&f.path) {
            problems.push(format!("{path}: this file type cannot be changed yet"));
            continue;
        }
        let mut read = Vec::new();
        let mut after = match edit {
            Edit::Set(set) => set.clone(),
            Edit::Copy { from, to } => {
                read.push(*from);
                [(*to, Vec::new())].into()
            }
            Edit::Number { start, total, .. } => {
                let key = key(l, f);
                let n = next.entry(key.clone()).or_insert(*start);
                let mut after: Fields = [(Field::TrackNumber, vec![n.to_string()])].into();
                *n += 1;
                if *total {
                    let last = start + counts[&key] - 1;
                    after.insert(Field::TrackTotal, vec![last.to_string()]);
                }
                after
            }
            Edit::Names(options) => match filename::read(&f.path, options) {
                Some(found) => found,
                None => {
                    problems.push(format!("{path}: the name does not fit the pattern"));
                    continue;
                }
            },
        };
        read.extend(after.keys());
        let before = match current(l, f, &read) {
            Ok(b) => b,
            Err(e) => {
                problems.push(format!("{path}: {e}"));
                continue;
            }
        };
        if let Edit::Copy { from, to } = edit {
            // an empty source would only destroy something
            if before[from].is_empty() {
                continue;
            }
            after.insert(*to, before[from].clone());
        }
        after.retain(|field, new| before[field] != *new);
        if after.is_empty() {
            continue;
        }
        let before: Fields = before
            .into_iter()
            .filter(|(field, _)| after.contains_key(field))
            .collect();
        out.push(Plan {
            library: l.path.clone(),
            path: f.path.clone(),
            before: Values::Tags(before),
            after: Values::Tags(after),
        });
    }
    (out, problems)
}

pub(super) async fn change(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Reply {
    let form = fields(&body);
    let script = headers
        .get(header::ACCEPT)
        .is_some_and(|a| a == "application/json");
    let answer = blocking(move || store(&app, &form)).await?;
    match answer {
        Ok((run, apply)) if script => json(&serde_json::json!({ "run": run, "applied": apply })),
        Ok((run, _)) => Ok(to_run(Some(run))),
        Err(text) if script => {
            let mut r = json(&serde_json::json!({ "error": text }))?;
            *r.status_mut() = StatusCode::BAD_REQUEST;
            Ok(r)
        }
        Err(text) => {
            let page = html(ui::message("This does not work", &text));
            Ok((StatusCode::BAD_REQUEST, page).into_response())
        }
    }
}

/// Creates the run; saving is the permission to apply it at once.
fn store(app: &App, form: &[(String, String)]) -> Result<std::result::Result<(i64, bool), String>> {
    if !lock(&app.pending).is_empty() {
        return Ok(Err(
            "Files are still being changed. Try again in a moment.".to_owned()
        ));
    }
    let edit = match wanted(form) {
        Ok(e) => e,
        Err(e) => return Ok(Err(e)),
    };
    let names = chosen_files(form);
    if names.len() > MAX_FILES {
        return Ok(Err(format!("At most {MAX_FILES} files at once.")));
    }
    let files = known(app, &names)?;
    let view = app.fresh_view()?;
    if let Some((l, _)) = files.iter().find(|(l, _)| !view.config.may_write(&l.path)) {
        return Ok(Err(format!(
            "groovelint may not change files in {} yet. Allow it in the settings.",
            l.path.to_string_lossy()
        )));
    }
    let (plans, problems) = plans(&files, &edit);
    if plans.is_empty() {
        let text = problems.first().cloned();
        return Ok(Err(
            text.unwrap_or_else(|| "Nothing has to be changed.".to_owned())
        ));
    }
    let what = match &edit {
        Edit::Set(set) => {
            let names: Vec<&str> = set.keys().map(|f| f.name()).collect();
            format!("Edit {}", names.join(", "))
        }
        Edit::Copy { from, to } => format!("Copy {} to {}", from.name(), to.name()),
        Edit::Number { .. } => "Number tracks".to_owned(),
        Edit::Names(_) => "Tags from file names".to_owned(),
    };
    let mut title = match plans.as_slice() {
        [one] => format!("{what}: {}", one.path.to_string_lossy()),
        _ => what,
    };
    if !problems.is_empty() {
        title += &format!(" ({} files left out)", problems.len());
    }
    let run = lock(&app.db).add_run(&title, now(), &[], &plans)?;
    let apply = field(form, "action") == Some("save");
    if apply {
        app.request(Task::Apply(run));
    }
    Ok(Ok((run, apply)))
}

#[derive(Deserialize)]
pub struct RunQuery {
    run: i64,
}

/// How saving went, for the script.
pub(super) async fn outcome(State(app): State<Arc<App>>, Query(q): Query<RunQuery>) -> Reply {
    let answer = blocking(move || {
        let busy = app.pending(q.run);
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
    let groups: &[Group] = match field_named(&q.field) {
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

/// Reads the names of one file, to fill in the form.
pub(super) async fn from_name(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let answer = blocking(move || {
        let files = known(&app, &chosen_files(&form))?;
        let Some((_, file)) = files.first() else {
            return Ok(serde_json::json!({ "error": "This file is unknown." }));
        };
        let options = match names(&form) {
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
        assert!(typed(Field::Title, "  ").is_empty());
    }
}
