//! Keeps the database small, once a day or when somebody asks for it.

use super::*;
use groovelint_core::tidy::{give_back, Done, Plan as Old, Tidy};
use std::collections::HashSet;

/// How often it is asked whether it is time.
const PAUSE: Duration = Duration::from_secs(15 * 60);
const DAY: i64 = 86_400;

/// Asks for it once a day, and never while something else is going on.
pub(super) fn work(app: &App) {
    loop {
        std::thread::sleep(PAUSE);
        duplicates::expire(app);
        let due = lock(&app.db)
            .last_tidy()
            .is_ok_and(|l| l.is_none_or(|l| now() - l >= DAY));
        let idle = app.busy() == 0;
        if due && idle && app.view().config.tidy.automatic {
            i18n::set(*lock(&app.language));
            app.request(Task::Tidy);
        }
    }
}

/// Runs that somebody still needs, whatever their age.
fn needed(app: &App, db: &Db) -> Result<HashSet<i64>> {
    let mut out: HashSet<i64> = lock(&app.pending).iter().copied().collect();
    out.extend(db.conversions()?.iter().map(|c| c.run));
    // otherwise nothing could come back from there
    out.extend(db.trash_runs()?);
    let filling = online_covers::filling(app);
    out.extend(filling);
    Ok(out)
}

/// All files of the database together.
fn size(app: &App) -> u64 {
    let of = |file: &Path| {
        let mut log = file.as_os_str().to_owned();
        log.push("-wal");
        let one = |p: &Path| p.metadata().map_or(0, |m| m.len());
        one(file) + one(Path::new(&log))
    };
    of(&app.paths.db) + of(app.online.file())
}

fn room(file: &Path) -> u64 {
    let folder = file.parent().filter(|p| !p.as_os_str().is_empty());
    let free = rustix::fs::statvfs(folder.unwrap_or(Path::new(".")));
    free.map_or(0, |f| f.f_bavail.saturating_mul(f.f_frsize))
}

pub(super) fn perform(app: &App, db: &mut Db) -> Vec<String> {
    let mut done = Done {
        at: now(),
        before: size(app),
        ..Done::default()
    };
    let problem = steps(app, db, &mut done).err();
    done.problem = problem.map(|e| format!("{e:#}"));
    done.after = size(app);
    eprintln!(
        "groovelint: tidied up: {} previews, data for undoing {} runs, {} answers; {} KB before, {} KB now",
        done.previews,
        done.undo,
        done.answers,
        done.before / 1024,
        done.after / 1024
    );
    let known = db.tidied().ok().and_then(|a| a.into_iter().next());
    let known = known.and_then(|d| d.problem);
    let mut errors: Vec<String> = done.problem.iter().cloned().collect();
    errors.extend(db.remember_tidy(&done).err().map(|e| e.to_string()));
    // the same every day is no news
    if !errors.is_empty() && errors.first() != known.as_ref() {
        app.tell(Event::Problem, errors.clone());
    }
    errors
}

fn steps(app: &App, db: &mut Db, done: &mut Done) -> Result<()> {
    let config = Config::load(&app.config_file).map_err(anyhow::Error::msg)?;
    db.healthy()?;
    let mut plan = db.plan_tidy(&config.tidy, done.at, &needed(app, db)?)?;
    let mut refused = None;
    if !plan.undo.is_empty() {
        if let Err(e) = save_first(app, db, &config) {
            plan.undo.clear();
            refused = Some(t!("Data for undoing was not removed: {}", format!("{e:#}")));
        }
    }
    db.tidy(&plan, done.at)?;
    (done.previews, done.undo) = (plan.previews.len(), plan.undo.len());
    done.answers = app.online.tidy().map_err(anyhow::Error::msg)?;
    {
        // the others would only wait for the file
        let _all = lock(&app.db);
        give_back(&app.paths.db, room(&app.paths.db))?;
    }
    give_back(app.online.file(), room(app.online.file()))?;
    refused.map_or(Ok(()), |e| Err(anyhow::anyhow!(e)))
}

/// What cannot be undone any more is at least in a backup.
fn save_first(app: &App, db: &Db, config: &Config) -> Result<()> {
    if !can_save(config) {
        bail!(t!(
            "there is no backup, so set one up first under Settings → Backup"
        ));
    }
    {
        let mut backups = lock(&app.backups);
        if backups.running {
            bail!(t!("a backup is being made, it will be done the next time"));
        }
        backups.running = true;
    }
    let state = crate::backup::run(db, &app.paths, &config.backup, None);
    backups::report(&state);
    let error = state.error.clone();
    let error = error.or_else(|| state.targets.iter().find_map(|t| t.error.clone()));
    let empty = state.targets.is_empty();
    *lock(&app.backups) = backups::Backups {
        running: false,
        state,
    };
    match error {
        Some(e) => bail!(t!("the backup before it has failed: {}", e)),
        None if empty => bail!(t!(
            "there is no backup, so set one up first under Settings → Backup"
        )),
        None => Ok(()),
    }
}

pub fn can_save(config: &Config) -> bool {
    let targets =
        crate::backup::folder(&config.backup).is_some() || !config.backup.remotes.is_empty();
    config.has(Feature::Backup) && targets
}

/// What the page shows besides the configuration.
pub struct Shown {
    pub usage: groovelint_core::tidy::Usage,
    pub online: u64,
    pub room: u64,
    pub plan: Old,
    pub done: Vec<Done>,
    /// Settings that would give up data for undoing, and are not saved yet.
    pub asked: Option<Tidy>,
}

fn show(app: &App, asked: Option<Tidy>, error: Option<&str>) -> Result<Response> {
    let view = app.fresh_view()?;
    // a connection of its own: this reads a lot, and others should not wait
    let db = Db::open(&app.paths.db)?;
    let tidy = asked.as_ref().unwrap_or(&view.config.tidy);
    let shown = Shown {
        usage: db.usage()?,
        online: app.online.file().metadata().map_or(0, |m| m.len()),
        room: room(&app.paths.db),
        plan: db.plan_tidy(tidy, now(), &needed(app, &db)?)?,
        done: db.tidied()?,
        asked,
    };
    let page = html(ui::tidy::page(app, &view, &shown, error));
    Ok(match error {
        None => page,
        Some(_) => (StatusCode::BAD_REQUEST, page).into_response(),
    })
}

pub(super) async fn page(State(app): State<Arc<App>>) -> Reply {
    blocking(move || show(&app, None, None)).await
}

pub(super) async fn save(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        match field(&form, "action").unwrap_or_default() {
            "now" => {
                app.request(Task::Tidy);
                // the page that follows should already show it
                std::thread::sleep(Duration::from_millis(100));
            }
            action @ ("save" | "sure") => {
                let number = |name: &str| {
                    let n = field(&form, name).and_then(|n| n.trim().parse::<u32>().ok());
                    n.unwrap_or(0)
                };
                let new = Tidy {
                    automatic: field(&form, "automatic").is_some(),
                    preview_days: number("preview_days"),
                    undo_days: number("undo_days"),
                    undo_megabytes: number("undo_megabytes"),
                };
                if let Err(e) = new.check() {
                    return show(&app, None, Some(&e));
                }
                let old = app.fresh_view()?.config.tidy.clone();
                let more = new.gives_up_undo()
                    && (new.undo_days, new.undo_megabytes) != (old.undo_days, old.undo_megabytes);
                if more && action == "save" {
                    return show(&app, Some(new), None);
                }
                app.change_config(|c| c.tidy = new.clone())?;
            }
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(Redirect::to("/database").into_response())
    })
    .await
}
