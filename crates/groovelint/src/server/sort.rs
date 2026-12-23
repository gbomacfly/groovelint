//! Moving files to the places that their tags and the path templates name.

use super::*;
use groovelint_core::is_audio;
use groovelint_core::sort::{self as core, Sort};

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
        Ok(ui::sort::page(&app, &view, &sort, &q.folder, None))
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
    };
    let checked = match percent {
        None => Err("Please enter a whole number of percent up to 100.".to_owned()),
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
            let page = ui::sort::page(&app, &view, &sort, &folder, error.as_deref());
            return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
        }
        app.change_config(|c| c.sort = sort)?;
        if !preview {
            return Ok(Redirect::to("/sort").into_response());
        }
        plan(&app, &folder, None)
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
        plan(&app, folder, library)
    })
    .await
}

fn plan(app: &App, folder: &str, only: Option<i64>) -> Result<Response> {
    let config = &app.fresh_view()?.config;
    let mut plans = Vec::new();
    let mut left_out = Vec::new();
    let mut allowed = false;
    for lib in &app.libraries {
        if only.is_some_and(|id| id != lib.id) || !config.may_write(&lib.path) {
            continue;
        }
        allowed = true;
        let files = lock(&app.db).files(lib.id)?;
        let sorted = core::plan(&lib.path, &files, &config.sort, Path::new(folder));
        let sorted = sorted.map_err(anyhow::Error::msg)?;
        plans.extend(sorted.plans);
        left_out.push((lib, sorted.left_out));
    }
    if !allowed {
        let text = "groovelint may not change files yet. Allow it in the settings.";
        let page = html(ui::message("Not possible yet", text));
        return Ok((StatusCode::BAD_REQUEST, page).into_response());
    }
    if plans.is_empty() {
        let stay: Vec<_> = left_out
            .iter()
            .flat_map(|(lib, files)| files.iter().map(|(f, why)| (lib.id, f, why)))
            .collect();
        return Ok(html(ui::sort::nothing(config, &stay)));
    }
    let mut title = "Sort files".to_owned();
    if !folder.is_empty() {
        title += &format!(" in {folder}");
    }
    let mut db = lock(&app.db);
    let run = db.add_run(&title, now(), &[], &plans)?;
    for (lib, files) in left_out {
        db.add_left_out(run, &lib.path, &files)?;
    }
    Ok(to_run(Some(run)))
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
