//! Lists of the music to download, and copies for other drives.

use super::*;
use groovelint_core::album::group;
use groovelint_core::db::File;
use groovelint_core::export::{self as core, Kind, Outcome, Pick, Picked, Plan, Profile, Smart};
use groovelint_core::i18n;
use groovelint_core::playlist::{Entry, Format, Playlist};
use groovelint_core::{t, text};

/// What the exports are doing.
#[derive(Default, Clone)]
pub struct Exports {
    /// Name of the one that is running.
    pub running: Option<String>,
    done: usize,
    total: usize,
    stop: bool,
    /// When they ended, and how.
    pub last: BTreeMap<String, (Instant, std::result::Result<Outcome, String>)>,
}

impl Exports {
    /// `None`: nothing is running.
    pub fn text(&self) -> Option<String> {
        self.running.as_ref()?;
        Some(match self.total {
            0 => t!("Comparing with the target").to_owned(),
            n => t!("Copying {} of {} files", (self.done + 1).min(n), n),
        })
    }

    pub fn progress(&self) -> (usize, usize) {
        (self.done, self.total)
    }
}

/// The form for lists, as it comes in an address.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ListForm {
    pub kind: Kind,
    /// One per line.
    pub values: String,
    pub rows: String,
    pub format: String,
    pub prefix: String,
}

fn lines(text: &str) -> Vec<String> {
    let all = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty());
    all.map(str::to_owned).collect()
}

/// What is needed to find the files of smart playlists.
pub fn smart_of(config: &Config) -> Smart<'_> {
    Smart {
        lists: &config.playlists.automatic,
        now: now(),
    }
}

impl ListForm {
    fn pick(&self) -> Pick {
        let folder = self.kind == Kind::Folder;
        let mut values = lines(&self.values);
        // the whole music folder
        if folder && values.is_empty() {
            values.push(String::new());
        }
        Pick {
            kind: self.kind,
            values,
        }
    }
}

pub(super) async fn page(State(app): State<Arc<App>>, Query(q): Query<ListForm>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        let lists = playlists::choices(&app);
        // the menu looks at it, too
        let exports = lock(&app.exports).clone();
        Ok(ui::export::page(&app, &view, &q, &lists, &exports))
    });
    Ok(html(page.await?))
}

fn refuse(text: &str) -> Response {
    let page = html(ui::message(t!("This does not work"), text));
    (StatusCode::BAD_REQUEST, page).into_response()
}

pub(super) async fn list(State(app): State<Arc<App>>, Query(q): Query<ListForm>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let smart = smart_of(&view.config);
        let files = q.pick().files(&lock(&app.db), &app.libraries, &smart);
        let files = match files {
            Ok(f) if f.is_empty() => {
                return Ok(refuse(t!("Nothing fits, so there is nothing to export.")))
            }
            Ok(f) => f,
            Err(e) => return Ok(refuse(&e)),
        };
        let table = match q.rows.as_str() {
            "albums" => albums(&files),
            _ => tracks(&files),
        };
        let name = match q.pick().values.as_slice() {
            [one] if q.kind == Kind::Smart => one.clone(),
            [one] if q.kind != Kind::Playlist && !one.is_empty() => format!("Music - {one}"),
            [one] if q.kind == Kind::Playlist => {
                playlists::short(Path::new(one.split_once(':').map_or("", |(_, p)| p)))
            }
            _ => "Music".to_owned(),
        };
        let name = groovelint_core::sort::name(&name).unwrap_or_else(|| "Music".to_owned());
        Ok(match q.format.as_str() {
            "csv" => attachment(
                &format!("{name}.csv"),
                "text/csv; charset=utf-8",
                csv(&table, false),
            ),
            "excel" => attachment(
                &format!("{name}.csv"),
                "text/csv; charset=utf-8",
                csv(&table, true),
            ),
            "json" => attachment(
                &format!("{name}.json"),
                "application/json",
                json_rows(&table)?,
            ),
            "html" => {
                let page = ui::export::printed(&name, &table).into_string();
                attachment(
                    &format!("{name}.html"),
                    "text/html; charset=utf-8",
                    page.into_bytes(),
                )
            }
            other => match Format::ALL.into_iter().find(|f| f.ending() == other) {
                Some(f) => attachment(
                    &format!("{name}.{other}"),
                    "audio/x-mpegurl",
                    as_playlist(&app, &files, &q.prefix, f),
                ),
                None => refuse(t!("Choose a format.")),
            },
        })
    })
    .await
}

/// Names of the columns, and the rows.
pub struct Table {
    pub columns: Vec<&'static str>,
    pub rows: Vec<Vec<String>>,
}

fn genres(text: Option<&str>) -> String {
    text.unwrap_or_default().replace('\0', "; ")
}

fn tracks(files: &Picked) -> Table {
    let row = |(_, f): &(i64, File)| {
        let t = f.track.as_ref().ok();
        let get = |v: fn(&groovelint_core::Track) -> &Option<String>| {
            t.and_then(|t| v(t).clone()).unwrap_or_default()
        };
        vec![
            get(|t| &t.artist),
            get(|t| &t.title),
            get(|t| &t.album),
            get(|t| &t.album_artist),
            get(|t| &t.disc_number),
            get(|t| &t.track_number),
            genres(t.and_then(|t| t.genre.as_deref())),
            get(|t| &t.date),
            ui::duration(t.map_or(0, |t| t.duration_ms)),
            f.path.to_string_lossy().into_owned(),
        ]
    };
    Table {
        columns: vec![
            "Artist",
            "Title",
            "Album",
            "Album artist",
            "Disc",
            "Track",
            "Genre",
            "Date",
            "Length",
            "File",
        ],
        rows: files.iter().map(row).collect(),
    }
}

fn albums(files: &Picked) -> Table {
    let mut libraries: BTreeMap<i64, Vec<File>> = BTreeMap::new();
    for (l, f) in files {
        libraries.entry(*l).or_default().push(f.clone());
    }
    let mut rows = Vec::new();
    for files in libraries.values() {
        for a in group(files) {
            let Some(title) = &a.title else { continue };
            let tracks: Vec<_> = a.tracks().map(|(_, t)| t).collect();
            let first = |v: fn(&groovelint_core::Track) -> Option<&str>| {
                tracks.iter().find_map(|t| v(t)).map(str::to_owned)
            };
            let length = tracks.iter().map(|t| t.duration_ms).sum();
            let year = first(|t| t.date.as_deref()).unwrap_or_default();
            rows.push(vec![
                a.artist
                    .clone()
                    .unwrap_or_else(|| t!("Various artists").to_owned()),
                title.clone(),
                year.chars().take(4).collect(),
                genres(first(|t| t.genre.as_deref()).as_deref()),
                tracks.len().to_string(),
                ui::duration(length),
                a.folder.to_string_lossy().into_owned(),
            ]);
        }
    }
    rows.sort_by_cached_key(|r| r.join("\0").to_lowercase());
    Table {
        columns: vec![
            "Artist", "Album", "Year", "Genre", "Tracks", "Length", "Folder",
        ],
        rows,
    }
}

/// `excel`: as spreadsheets in Germany and elsewhere open it with a double click.
fn csv(table: &Table, excel: bool) -> Vec<u8> {
    let (mut out, separator) = match excel {
        true => ("\u{feff}".to_owned(), ';'),
        false => (String::new(), ','),
    };
    let mut line = |cells: &mut dyn Iterator<Item = &str>| {
        for (i, c) in cells.enumerate() {
            if i > 0 {
                out.push(separator);
            }
            // a title must not become a formula
            let formula = excel && c.starts_with(['=', '+', '-', '@', '\t']);
            let c = if formula {
                format!("'{c}")
            } else {
                c.to_owned()
            };
            if c.contains([separator, '"', '\n', '\r']) {
                out += &format!("\"{}\"", c.replace('"', "\"\""));
            } else {
                out += &c;
            }
        }
        out += "\r\n";
    };
    line(&mut table.columns.iter().copied());
    for r in &table.rows {
        line(&mut r.iter().map(String::as_str));
    }
    out.into_bytes()
}

fn json_rows(table: &Table) -> Result<Vec<u8>> {
    let names: Vec<String> = table
        .columns
        .iter()
        .map(|c| c.to_lowercase().replace(' ', "_"))
        .collect();
    let rows = table.rows.iter();
    let rows: Vec<BTreeMap<&str, &str>> = rows
        .map(|r| {
            names
                .iter()
                .map(String::as_str)
                .zip(r.iter().map(String::as_str))
                .collect()
        })
        .collect();
    Ok(serde_json::to_vec_pretty(&rows)?)
}

/// `prefix`: the music folder as the other computer sees it.
fn as_playlist(app: &App, files: &Picked, prefix: &str, format: Format) -> Vec<u8> {
    let prefix = prefix.trim();
    let windows = prefix.contains('\\') || prefix.get(1..2) == Some(":");
    let mut entries = Vec::new();
    for (id, f) in files {
        let library = app.libraries.iter().find(|l| l.id == *id);
        let Some(mut e) = Entry::of(Path::new(""), f) else {
            continue;
        };
        e.location = match (prefix, library) {
            ("", Some(l)) => l.path.join(&f.path).to_string_lossy().into_owned(),
            (p, _) => {
                let end = p.trim_end_matches(['/', '\\']);
                format!("{end}/{}", e.location)
            }
        };
        if windows {
            e.location = e.location.replace('/', "\\");
        }
        entries.push(e);
    }
    Playlist::new(entries).build(format)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct CopyQuery {
    name: String,
    preset: String,
    /// For a new one: what to copy.
    kind: Kind,
    values: String,
}

/// The form for copies.
pub(super) async fn edit(State(app): State<Arc<App>>, Query(q): Query<CopyQuery>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let old = view.config.export.iter().find(|p| p.name == q.name);
        let profile = match old {
            Some(p) => p.clone(),
            None => {
                let title = core::PRESETS.iter().find(|(id, ..)| *id == q.preset);
                let title = title.map(|t| i18n::tr(t.1)).unwrap_or_default();
                Profile {
                    name: match q.values.as_str() {
                        "" => title.to_owned(),
                        what => what.to_owned(),
                    },
                    what: Pick {
                        kind: q.kind,
                        values: lines(&q.values),
                    },
                    folder: "/export".to_owned(),
                    ..Profile::preset(&q.preset).unwrap_or_default()
                }
            }
        };
        let name = old.map(|p| p.name.as_str()).unwrap_or_default();
        let lists = playlists::choices(&app);
        Ok(html(ui::export::copy(
            &app, &view, &profile, name, &lists, None,
        )))
    })
    .await
}

fn profile_from(form: &[(String, String)]) -> Profile {
    let get = |name: &str| field(form, name).unwrap_or_default().trim();
    let number = |name: &str| get(name).parse::<u32>().unwrap_or(0);
    let kind: Kind = serde_json::from_value(get("kind").into()).unwrap_or_default();
    let mut values = lines(field(form, "values").unwrap_or_default());
    if kind == Kind::Playlist {
        let ticked = form.iter().filter(|(n, _)| n == "list");
        values = ticked.map(|(_, v)| v.clone()).collect();
    }
    let types = get("types").split([',', ' ', ';']);
    let types = types.map(|t| t.trim().trim_start_matches('.').to_lowercase());
    Profile {
        name: get("name").to_owned(),
        folder: match get("folder") {
            "/" => "/".to_owned(),
            f => f.trim_end_matches('/').to_owned(),
        },
        what: Pick {
            values: if kind == Kind::All {
                Vec::new()
            } else {
                values
            },
            kind,
        },
        template: get("template").to_owned(),
        ascii: field(form, "ascii").is_some(),
        longest: number("longest") as usize,
        cover: number("cover"),
        id3v2: number("id3v2") as u8,
        types: types.filter(|t| !t.is_empty()).collect(),
        playlists: Format::ALL
            .into_iter()
            .find(|f| f.ending() == get("playlists")),
        delete: field(form, "delete").is_some(),
        keep: field(form, "keep").is_some(),
    }
}

pub(super) async fn save(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let old = field(&form, "old").unwrap_or_default();
        let to = |url: &str| Ok(Redirect::to(url).into_response());
        if lock(&app.exports).running.is_some() {
            return Ok(refuse(t!(
                "An export is running. Wait for its end or stop it first."
            )));
        }
        if field(&form, "action") == Some("remove") {
            app.change_config(|c| c.export.retain(|p| p.name != old))?;
            return to("/export");
        }
        let new = profile_from(&form);
        let name = new.name.clone();
        let result = new.check().map_err(anyhow::Error::msg).and_then(|()| {
            app.change_config(|c| {
                match c.export.iter().position(|p| p.name == old) {
                    Some(i) => c.export[i] = new.clone(),
                    None => c.export.push(new.clone()),
                };
            })
        });
        if let Err(e) = result {
            let view = app.fresh_view()?;
            let lists = playlists::choices(&app);
            let e = format!("{e:#}");
            let page = ui::export::copy(&app, &view, &new, old, &lists, Some(&e));
            return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
        }
        to(&ui::export::preview_url(&name))
    })
    .await
}

fn named(app: &App, name: &str) -> Result<Option<Profile>> {
    let view = app.fresh_view()?;
    let found = view.config.export.iter().find(|p| p.name == name);
    Ok(found.cloned())
}

pub(super) async fn preview(State(app): State<Arc<App>>, Query(q): Query<CopyQuery>) -> Reply {
    blocking(move || {
        let Some(profile) = named(&app, &q.name)? else {
            return Ok(not_found(t!("There is no such export.")));
        };
        let view = app.fresh_view()?;
        let lists = playlists::known(&app);
        // comparing can take a while on a slow drive, and pages should go on
        let db = Db::open(&app.paths.db)?;
        let plan = core::plan(
            &db,
            &app.libraries,
            &profile,
            &lists,
            &smart_of(&view.config),
        );
        Ok(html(ui::export::preview(&app, &view, &profile, &plan)))
    })
    .await
}

pub(super) async fn start(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let answer = blocking(move || {
        let Some(profile) = named(&app, field(&form, "name").unwrap_or_default())? else {
            return Ok(not_found(t!("There is no such export.")));
        };
        {
            let mut state = lock(&app.exports);
            if state.running.is_some() {
                return Ok(refuse(t!("Another export is running already.")));
            }
            state.running = Some(profile.name.clone());
            (state.done, state.total, state.stop) = (0, 0, false);
        }
        let worker = app.clone();
        let language = i18n::current();
        let started = std::thread::Builder::new()
            .name("export".into())
            .spawn(move || {
                let began = Instant::now();
                i18n::set(language);
                work(&worker, &profile);
                let problem = lock(&worker.exports)
                    .last
                    .get(&profile.name)
                    .and_then(|l| l.1.as_ref().err().cloned());
                if let Some(p) = &problem {
                    let line = format!("{}: {p}", t!("Export {}", profile.name));
                    worker.tell(Event::Problem, vec![line]);
                }
                let title = text!("Export {}", &profile.name);
                worker.ended(title, "/export#copies", began, problem);
            });
        if let Err(e) = started {
            lock(&app.exports).running = None;
            return Err(e.into());
        }
        Ok(Redirect::to("/export#copies").into_response())
    });
    answer.await
}

pub(super) async fn stop(State(app): State<Arc<App>>) -> Response {
    lock(&app.exports).stop = true;
    tokio::time::sleep(Duration::from_millis(300)).await;
    Redirect::to("/export#copies").into_response()
}

/// Copies what is new or has changed. `db_file`: next to it is room for work, and what
/// keeps two exports from running at the same time.
pub fn perform(
    db_file: &Path,
    profile: &Profile,
    libraries: &[Library],
    plan: impl FnOnce(&Db) -> std::result::Result<Plan, String>,
    progress: impl Fn(usize, usize) -> bool,
) -> std::result::Result<Outcome, String> {
    let near = db_file.parent().filter(|p| !p.as_os_str().is_empty());
    let near = near.unwrap_or(Path::new("."));
    let failed = |e: &dyn std::fmt::Display| t!("next to the database: {}", e);
    let lock = near.join("export.lock");
    let lock = std::fs::File::create(lock).map_err(|e| failed(&e))?;
    if let Err(std::fs::TryLockError::WouldBlock) = lock.try_lock() {
        return Err(t!("another export is running already").to_owned());
    }
    let db = Db::open(db_file).map_err(|e| e.to_string())?;
    let plan = plan(&db)?;
    drop(db);
    if plan.is_too_much() {
        return Err(t!("there is not enough space on the target").to_owned());
    }
    let work = tempfile::Builder::new()
        .prefix("export-")
        .tempdir_in(near)
        .map_err(|e| failed(&e))?;
    let total = plan.copies.len();
    let progress = |done| progress(done, total);
    core::run(profile, libraries, plan, work.path(), progress)
}

pub fn summary(o: &Outcome) -> String {
    t!(
        "{} copied, {} with new tags, {} up to date, {} removed, {} failed",
        o.copied,
        o.updated,
        o.same,
        o.removed,
        o.failed
    )
}

fn work(app: &App, profile: &Profile) {
    let go = || {
        let plan = |db: &Db| {
            let lists = playlists::known(app);
            let config = &app.view().config;
            core::plan(db, &app.libraries, profile, &lists, &smart_of(config))
        };
        let progress = |done, total| {
            let mut state = lock(&app.exports);
            (state.done, state.total) = (done, total);
            !state.stop
        };
        perform(&app.paths.db, profile, &app.libraries, plan, progress)
    };
    // a panic must not leave it running forever
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(go));
    let result = result.unwrap_or_else(|_| Err(t!("the export crashed").to_owned()));
    let name = visible(&profile.name);
    match &result {
        Ok(o) => eprintln!("groovelint: export {name}: {}", summary(o)),
        Err(e) => eprintln!("groovelint: export {name} failed: {}", visible(e)),
    }
    let mut state = lock(&app.exports);
    state.running = None;
    state
        .last
        .insert(profile.name.clone(), (Instant::now(), result));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables() {
        let t = Table {
            columns: vec!["Album artist", "Title"],
            rows: vec![vec!["A, \"B\"".into(), "=1+1; x".into()]],
        };
        let text = |excel| String::from_utf8(csv(&t, excel)).unwrap();
        assert_eq!(
            text(false),
            "Album artist,Title\r\n\"A, \"\"B\"\"\",=1+1; x\r\n"
        );
        assert_eq!(
            text(true),
            "\u{feff}Album artist;Title\r\n\"A, \"\"B\"\"\";\"'=1+1; x\"\r\n"
        );
        let json: serde_json::Value = serde_json::from_slice(&json_rows(&t).unwrap()).unwrap();
        assert_eq!(json[0]["album_artist"], "A, \"B\"");
    }
}
