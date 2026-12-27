//! Action groups, and steps from forms.

use super::files::store_plans;
use super::playlists::Changes;
use super::*;
use groovelint_core::album::Album;
use groovelint_core::db::File;
use groovelint_core::edit::{id3v1::Sync, Field};
use groovelint_core::fixes;
use groovelint_core::steps::{plan, Case, Group, Step};
use groovelint_core::t;
use std::collections::HashSet;

/// Files of one preview.
const MAX_FILES: usize = 20_000;

type Answer<T> = std::result::Result<T, String>;

/// The inputs of each step have their own beginning, as the file browser has all of
/// them in one form.
pub(super) fn step(form: &[(String, String)]) -> Answer<Step> {
    // spaces can matter in searches
    let raw = |name: &str| field(form, name).unwrap_or_default().to_owned();
    let on = |name: &str| field(form, name).is_some();
    let one = |name: &str| match raw(name).as_str() {
        "other" => {
            let own = Field::typed(&raw(&format!("{name}.other")));
            own.ok_or(t!("Enter the name of the field in plain letters."))
        }
        id => Field::by_name(id).ok_or(t!("Choose a field.")),
    };
    // empty: the main fields
    let some = |name: &str| match raw(name).as_str() {
        "" => Ok(Vec::new()),
        _ => one(name).map(|f| vec![f]),
    };
    let step = match raw("action").as_str() {
        "replace" => Step::Replace {
            fields: some("r.field")?,
            find: raw("r.find"),
            with: raw("r.with"),
            regex: on("r.regex"),
            match_case: on("r.case"),
            whole_words: on("r.words"),
        },
        "case" => Step::Case {
            fields: some("c.field")?,
            to: match raw("c.to").as_str() {
                "upper" => Case::Upper,
                "lower" => Case::Lower,
                "sentence" => Case::Sentence,
                _ => Case::Title,
            },
        },
        "clean" => Step::Clean {
            fields: some("k.field")?,
        },
        "copy" => Step::Copy {
            from: one("from")?,
            to: one("to")?,
            only_empty: on("only_empty"),
        },
        "compose" => Step::Compose {
            to: one("m.to")?,
            pattern: raw("m.pattern"),
        },
        "set" => {
            let field = one("s.field")?;
            Step::Set {
                field,
                values: files::typed(field, &raw("s.value")),
            }
        }
        "number" => Step::Number {
            start: raw("start").parse().unwrap_or(1),
            per_folder: on("per_folder"),
            total: on("with_total"),
        },
        "names" => Step::Names {
            pattern: match raw("custom").trim() {
                "" => raw("pattern"),
                own => own.to_owned(),
            },
            overwrite: on("overwrite"),
            drop_brackets: on("brackets"),
        },
        "id3v1" => Step::Id3v1 {
            sync: match raw("v1").as_str() {
                "to_v1" => Sync::ToV1,
                "to_v2" => Sync::ToV2,
                "both" => Sync::Both,
                "remove" => Sync::Remove,
                _ => return Err(t!("Choose a direction.").to_owned()),
            },
        },
        "load" => Step::LoadMarker {
            replace: on("l.replace"),
        },
        "id3v2" => Step::Id3v2 {
            version: raw("version").parse().unwrap_or(0),
        },
        _ => return Err(t!("Choose what to do.").to_owned()),
    };
    step.check()?;
    Ok(step)
}

pub(super) async fn page(State(app): State<Arc<App>>) -> Reply {
    let page = blocking(move || Ok(ui::groups::page(&app, &*app.fresh_view()?)));
    Ok(html(page.await?))
}

pub(super) fn refuse(text: &str) -> Response {
    let page = html(ui::message(t!("This does not work"), text));
    (StatusCode::BAD_REQUEST, page).into_response()
}

/// Everything that changes the groups themselves.
pub(super) async fn save(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let error = blocking(move || {
        let mut problem = None;
        app.change_config(|c| {
            problem = edit_group(&mut c.action_group, &form).err();
            // an inbox does without a group that has been deleted
            for i in &mut c.inbox {
                if !c.action_group.iter().any(|g| g.name == i.group) {
                    i.group.clear();
                }
            }
        })?;
        Ok(problem)
    });
    Ok(match error.await {
        Ok(None) => Redirect::to("/groups").into_response(),
        Ok(Some(e)) => refuse(&e),
        Err(e) => refuse(&format!("{:#}", e.0)),
    })
}

fn edit_group(groups: &mut Vec<Group>, form: &[(String, String)]) -> Answer<()> {
    let name = field(form, "group").unwrap_or_default().trim().to_owned();
    let what = field(form, "what").unwrap_or_default();
    if what == "create" {
        if name.is_empty() || groups.iter().any(|g| g.name == name) {
            return Err(t!("The group needs a name that is not used yet.").to_owned());
        }
        groups.push(Group {
            name,
            steps: Vec::new(),
        });
        return Ok(());
    }
    let at = groups.iter().position(|g| g.name == name);
    let at = at.ok_or(t!("This group does not exist (any more)."))?;
    let steps = &mut groups[at].steps;
    let index = field(form, "index").and_then(|i| i.parse::<usize>().ok());
    let index = index.filter(|i| *i < steps.len());
    match (what, index) {
        ("delete", _) => {
            groups.remove(at);
        }
        ("add", _) => steps.push(step(form)?),
        ("drop", Some(i)) => {
            steps.remove(i);
        }
        ("up", Some(i)) if i > 0 => steps.swap(i, i - 1),
        _ => {}
    }
    Ok(())
}

/// All files in a folder of all music folders that may be changed.
fn files_in(app: &App, folder: &str) -> Result<Vec<(Library, File)>> {
    let view = app.fresh_view()?;
    let db = lock(&app.db);
    let mut out = Vec::new();
    for lib in app
        .libraries
        .iter()
        .filter(|l| view.config.may_write(&l.path))
    {
        let files = db.files_below(lib.id, Path::new(folder))?;
        out.extend(files.into_iter().map(|f| (lib.clone(), f)));
    }
    Ok(out)
}

fn preview(
    app: &App,
    files: &[(Library, File)],
    folder: &str,
    title: &str,
    steps: &[Step],
) -> Result<Answer<i64>> {
    if files.is_empty() {
        return Ok(Err(t!(
            "There are no files here that groovelint may change."
        )
        .to_owned()));
    }
    if files.len() > MAX_FILES {
        let n = files.len();
        return Ok(Err(t!(
            "{} files are too many at once, choose a folder.",
            n
        )));
    }
    let list: Vec<(&Path, &File)> = files.iter().map(|(l, f)| (l.path.as_path(), f)).collect();
    let (plans, mut left_out) = match plan(&list, steps) {
        Ok(p) => p,
        Err(e) => return Ok(Err(e)),
    };
    // that WAV files are not supported is no news in a whole folder
    left_out.retain(|m| !m.ends_with(t!("this file type cannot be changed yet")));
    let mut title = title.to_owned();
    if !folder.is_empty() {
        title += &format!(" {}", t!("in {}", folder));
    }
    store_plans(app, title, &plans, &left_out)
}

/// Runs a group on a folder or on everything.
pub(super) async fn run(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = fields(&body);
    let answer = blocking(move || {
        let name = field(&form, "group").unwrap_or_default();
        let view = app.fresh_view()?;
        let group = view.config.action_group.iter().find(|g| g.name == name);
        match group {
            None => Ok(Err(t!("This group does not exist (any more).").to_owned())),
            Some(g) => {
                let folder = folder_field(&form);
                let files = files_in(&app, &folder)?;
                preview(&app, &files, &folder, &g.name, &g.steps)
            }
        }
    });
    Ok(match answer.await? {
        Ok(run) => to_run(Some(run)),
        Err(e) => refuse(&e),
    })
}

/// One click for the problems that can be solved without a decision.
pub(super) async fn fix(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = fields(&body);
    let answer = blocking(move || {
        // as it is: names can begin or end with a space
        let folder = field(&form, "folder").unwrap_or_default();
        let library = field(&form, "lib").and_then(|l| l.parse::<i64>().ok());
        let rule = field(&form, "rule").unwrap_or("whitespace");
        let Some(title) = fix_title(rule) else {
            return Ok(Err(t!("There is no fix for this rule.").to_owned()));
        };
        let view = app.fresh_view()?;
        let config = &view.config;
        let (mut plans, mut left_out) = (Vec::new(), Vec::new());
        let mut allowed = false;
        let mut sheets = Changes::new();
        for lib in &app.libraries {
            if library.is_some_and(|id| id != lib.id) || !config.may_write(&lib.path) {
                continue;
            }
            allowed = true;
            if fixes::trashes(rule) {
                if library.is_none() || !config.has(Feature::Duplicates) {
                    let text =
                        t!("Open an album: nothing goes to the trash without looking at it.");
                    return Ok(Err(text.to_owned()));
                }
                let bad: HashSet<PathBuf> = view
                    .report
                    .albums
                    .iter()
                    .filter(|a| a.library_id == lib.id && Path::new(&a.folder) == Path::new(folder))
                    .flat_map(|a| a.findings.iter().filter(|f| f.rule == rule))
                    .flat_map(|f| f.files.iter().map(PathBuf::from))
                    .collect();
                let files = lock(&app.db).files_below(lib.id, Path::new(folder))?;
                let files: Vec<&File> = files.iter().filter(|f| bad.contains(&f.path)).collect();
                let name = crate::backup::now().strftime("%Y-%m-%d-%H%M%S").to_string();
                let fine = |p: &Path| {
                    groovelint_core::quality::check(p, (0, 0), false)
                        .0
                        .sounds_fine()
                };
                let found = fixes::to_trash(&lib.path, &files, &name, fine);
                plans.extend(found.0);
                left_out.extend(found.1);
                continue;
            }
            if rule == "filename-hidden" {
                let files = lock(&app.db).files(lib.id)?;
                let kept = sort::exceptions(rule, config, lib, &files);
                let only = library.map(|_| Path::new(folder));
                let found = fixes::hidden_names(&lib.path, &files, only, |p| kept.contains(p));
                plans.extend(found.0);
                left_out.extend(found.1);
                continue;
            }
            let files = lock(&app.db).files_below(lib.id, Path::new(folder))?;
            let albums = group(&files);
            // with a library, only the albums on that page, not everything below
            let here = |a: &&Album<'_>| library.is_none() || a.folder == Path::new(folder);
            let covers = Covers::new(&[]);
            let albums: Vec<_> = albums
                .iter()
                .filter(here)
                .map(|a| (a, check(a, &covers, config)))
                .collect();
            if rule == "cue-wrong" {
                let here = albums
                    .iter()
                    .filter(|(_, f)| f.iter().any(|f| f.rule == rule));
                let here: Vec<_> = here.flat_map(|(a, _)| a.files.iter().copied()).collect();
                for (path, old, new) in fixes::cue_sheets(&lib.path, &here) {
                    sheets.add(lib, &path, Some(&old), Some(new));
                }
                continue;
            }
            let found = fixes::plan(&lib.path, &albums, rule, config, library.is_none());
            plans.extend(found.0);
            left_out.extend(found.1);
        }
        if !allowed {
            let text = t!("There are no files here that groovelint may change.");
            return Ok(Err(text.to_owned()));
        }
        let mut title = title.to_owned();
        if !folder.is_empty() {
            title += &format!(" {}", t!("in {}", folder));
        }
        if let Some(run) = sheets.store(&app, &title, false)? {
            return Ok(Ok(run));
        }
        if plans.is_empty() && left_out.is_empty() {
            let text = t!("Nothing can be fixed for sure here. Open an album to edit its files.");
            return Ok(Err(text.to_owned()));
        }
        // that WAV files are not supported is no news in a whole folder
        if !plans.is_empty() {
            left_out.retain(|m| !m.ends_with(t!("this file type cannot be changed yet")));
        }
        store_plans(&app, title, &plans, &left_out)
    });
    Ok(match answer.await? {
        Ok(run) => to_run(Some(run)),
        Err(e) => refuse(&e),
    })
}

fn fix_title(rule: &str) -> Option<&'static str> {
    Some(match rule {
        "tag-missing" => t!("Fill in missing tags"),
        "tag-inconsistent" => t!("Same album title and album artist"),
        "tag-case" => t!("Titles in Normal Case"),
        "whitespace" | "html-entity" => t!("Clean up spaces and HTML codes"),
        "genre-merged" => t!("Genres merged before"),
        "disc-missing" => t!("Fill in disc numbers"),
        "track-duplicate" => t!("Track numbers from the file names"),
        "filename-hidden" => t!("Rename without hidden characters"),
        "genre-unknown" => t!("Genres spelled as in your list"),
        "unreadable" | "damaged" => t!("Broken files to the trash"),
        "cue-wrong" => t!("Right file names in cue sheets"),
        _ => return None,
    })
}
