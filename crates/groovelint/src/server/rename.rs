//! Renaming by hand and from tags, in the file browser and on the page of a folder.

use super::*;
use crate::server::files::{known, store_plans, MAX_FILES};
use crate::server::groups::refuse;
use groovelint_core::db::File;
use groovelint_core::steps::{plan, Step};
use groovelint_core::t;
use groovelint_core::{journal::Plan, sort};
use std::collections::HashSet;

/// What the forms of several tools send.
type Answer = Result<std::result::Result<i64, String>>;

/// `None`: files may be changed there.
pub(super) fn locked(config: &Config, library: &Library) -> Option<String> {
    (!config.may_write(&library.path)).then(|| {
        t!(
            "groovelint may not change files in {} yet. Allow it in the settings.",
            library.path.to_string_lossy()
        )
    })
}

/// A preview with new names from the tags.
pub(super) fn from_tags(app: &App, form: &[(String, String)], files: &[(Library, File)]) -> Answer {
    let pattern = field(form, "n.custom").or(field(form, "n.pattern"));
    let pattern = pattern.unwrap_or(sort::NAMES[0]).trim();
    let view = app.fresh_view()?;
    let (mut plans, mut left_out): (Vec<Plan>, Vec<String>) = Default::default();
    for lib in &app.libraries {
        let some: HashSet<PathBuf> = files
            .iter()
            .filter(|(l, _)| l.id == lib.id)
            .map(|(_, f)| f.path.clone())
            .collect();
        if some.is_empty() {
            continue;
        }
        if let Some(e) = locked(&view.config, lib) {
            return Ok(Err(e));
        }
        // whether a name is free depends on all files
        let all = lock(&app.db).files(lib.id)?;
        let kept = |p: &Path| view.config.is_fixed(&lib.path, p);
        match sort::rename(&lib.path, &all, &some, pattern, kept) {
            Ok((p, l)) => {
                plans.extend(p);
                left_out.extend(l);
            }
            Err(e) => return Ok(Err(e)),
        }
    }
    let title = t!("Rename files: {}", pattern);
    store_plans(app, title, &plans, &left_out)
}

/// One file gets the name that was typed, at once. The answer has its new address.
pub(super) async fn one(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Reply {
    let form = fields(&body);
    let script = headers
        .get(header::ACCEPT)
        .is_some_and(|a| a == "application/json");
    match blocking(move || rename(&app, &form)).await? {
        Ok((run, file)) if script => json(&serde_json::json!({ "run": run, "file": file })),
        Ok((run, _)) => Ok(to_run(Some(run))),
        Err(text) if script => {
            let mut r = json(&serde_json::json!({ "error": text }))?;
            *r.status_mut() = StatusCode::BAD_REQUEST;
            Ok(r)
        }
        Err(text) => Ok(refuse(&text)),
    }
}

fn rename(
    app: &App,
    form: &[(String, String)],
) -> Result<std::result::Result<(i64, String), String>> {
    if !lock(&app.pending).is_empty() {
        let text = t!("Files are still being changed. Try again in a moment.");
        return Ok(Err(text.to_owned()));
    }
    let file = field(form, "file").unwrap_or_default().to_owned();
    let found = known(app, &[file])?;
    let Some((lib, file)) = found.first() else {
        return Ok(Err(t!("This file does not exist (any more).").to_owned()));
    };
    let config = app.fresh_view()?.config.clone();
    if let Some(e) = locked(&config, lib) {
        return Ok(Err(e));
    }
    if config.is_fixed(&lib.path, &file.path) {
        let text = t!("This folder stays as it is, see the settings of other programs.");
        return Ok(Err(text.to_owned()));
    }
    let all = lock(&app.db).files(lib.id)?;
    let typed = field(form, "name").unwrap_or_default();
    let (to, plans) = match sort::rename_one(&lib.path, &all, &file.path, typed) {
        Ok(p) => p,
        Err(e) => return Ok(Err(e)),
    };
    let run = match store_plans(app, t!("Rename").to_owned(), &plans, &[])? {
        Ok(run) => run,
        Err(e) => return Ok(Err(e)),
    };
    app.request(Task::Apply(run));
    Ok(Ok((run, format!("{}:{}", lib.id, to.to_string_lossy()))))
}

/// A preview with another path for a folder.
fn of_folder(
    app: &App,
    lib: &Library,
    folder: &Path,
    below: &[File],
    form: &[(String, String)],
) -> Answer {
    let config = app.fresh_view()?.config.clone();
    if let Some(e) = locked(&config, lib) {
        return Ok(Err(e));
    }
    let typed = field(form, "d.name").unwrap_or_default();
    let all = lock(&app.db).files(lib.id)?;
    let (to, plans) = match sort::rename_folder(&lib.path, &all, folder, typed) {
        Ok(p) => p,
        Err(e) => return Ok(Err(e)),
    };
    let fixed = |p: &Path| config.is_fixed(&lib.path, p);
    if below.iter().any(|f| fixed(&f.path)) || fixed(&to) {
        let text = t!("This folder stays as it is, see the settings of other programs.");
        return Ok(Err(text.to_owned()));
    }
    let title = t!("Rename folder: {}", to.display());
    store_plans(app, title, &plans, &[])
}

/// The tools on the page of a folder; always with a preview.
pub(super) async fn in_folder(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = fields(&body);
    let answer = blocking(move || {
        let id = field(&form, "lib").and_then(|l| l.parse::<i64>().ok());
        let Some(lib) = app.libraries.iter().find(|l| Some(l.id) == id) else {
            return Ok(Err(t!("This music folder is unknown.").to_owned()));
        };
        // as it is: names can begin or end with a space
        let folder = Path::new(field(&form, "folder").unwrap_or_default());
        let below = lock(&app.db).files_below(lib.id, folder)?;
        if field(&form, "action") == Some("folder") {
            return of_folder(&app, lib, folder, &below, &form);
        }
        // only what the page shows, and not the folders in it
        let files: Vec<(Library, File)> = group(&below)
            .into_iter()
            .filter(|a| a.folder == folder)
            .flat_map(|a| a.files.into_iter().map(|f| (lib.clone(), f.clone())))
            .collect();
        if files.len() > MAX_FILES {
            return Ok(Err(t!("At most {} files at once.", MAX_FILES)));
        }
        if field(&form, "action") == Some("rename") {
            return from_tags(&app, &form, &files);
        }
        if let Some(e) = locked(&app.fresh_view()?.config, lib) {
            return Ok(Err(e));
        }
        let step = Step::LoadMarker {
            replace: field(&form, "l.replace").is_some(),
            no_grid: field(&form, "l.no_grid").is_some(),
        };
        let list: Vec<_> = files.iter().map(|(l, f)| (l.path.as_path(), f)).collect();
        let title = step.describe();
        match plan(&list, &[step]) {
            Ok((plans, left_out)) => store_plans(&app, title, &plans, &left_out),
            Err(e) => Ok(Err(e)),
        }
    });
    Ok(match answer.await? {
        Ok(run) => to_run(Some(run)),
        Err(e) => refuse(&e),
    })
}
