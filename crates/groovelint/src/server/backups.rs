//! The page for backups, and the thread that makes them.

use super::*;
use crate::backup::{self, State as Outcome};
use groovelint_core::config::{remote_name, Every};
use groovelint_core::{i18n, t, text};

#[derive(Default, Clone)]
pub struct Backups {
    pub running: bool,
    pub state: Outcome,
}

pub(super) fn work(app: &App, db: &Db, queue: &mpsc::Receiver<()>) {
    loop {
        let asked = match queue.recv_timeout(backup::PAUSE) {
            Ok(()) => true,
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // a broken configuration must not end all backups
        let config = Config::load(&app.config_file).unwrap_or_else(|_| app.view().config.clone());
        let on = config.has(Feature::Backup);
        let config = config.backup;
        let state = lock(&app.backups).state.clone();
        if !asked && !(on && backup::is_due(&config, &state, &backup::now())) {
            continue;
        }
        lock(&app.backups).running = true;
        i18n::set(*lock(&app.language));
        let began = Instant::now();
        let state = backup::run(db, &app.paths, &config, None);
        report(&state);
        let failed = || state.targets.iter().find_map(|t| t.error.clone());
        let problem = state.error.clone().or_else(failed);
        *lock(&app.backups) = Backups {
            running: false,
            state,
        };
        app.tell(Event::BackupFailed, problem.iter().cloned().collect());
        app.ended(text!("Backup"), "/backup", began, problem);
    }
}

pub fn report(state: &Outcome) {
    if let Some(e) = &state.error {
        eprintln!("groovelint: backup failed: {}", visible(e));
        return;
    }
    for t in &state.targets {
        match &t.error {
            None => eprintln!("groovelint: backup to {} done", visible(&t.name)),
            Some(e) => {
                eprintln!(
                    "groovelint: backup to {} failed: {}",
                    visible(&t.name),
                    visible(e)
                );
            }
        }
    }
}

/// What the page shows besides the configuration.
pub struct Shown {
    pub backups: Backups,
    pub next: Option<String>,
    pub zone: String,
    pub folder: Option<PathBuf>,
    pub files: Vec<(String, i64, u64)>,
    /// `None`: there is no rclone.
    pub known: Option<Vec<String>>,
}

pub(super) async fn page(State(app): State<Arc<App>>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let config = &view.config.backup;
        let now = backup::now();
        let folder = backup::folder(config);
        let shown = Shown {
            backups: app.backups(),
            next: backup::next(config, &now).map(|z| z.strftime("%Y-%m-%d %H:%M").to_string()),
            zone: now.time_zone().iana_name().unwrap_or("UTC").to_owned(),
            files: folder.as_deref().map(backup::list).unwrap_or_default(),
            folder,
            known: match backup::has_rclone() {
                true => Some(backup::remotes(&app.paths).unwrap_or_default()),
                false => None,
            },
        };
        Ok(html(ui::backups::page(&app, &view, &shown)))
    })
    .await
}

fn refuse(text: &str) -> Response {
    let page = html(ui::message(t!("This does not work"), text));
    (StatusCode::BAD_REQUEST, page).into_response()
}

/// The schedule from a form; targets stay.
pub(super) fn set(config: &mut Config, form: &[(String, String)]) {
    let number = |name: &str| field(form, name).and_then(|v| v.parse::<u32>().ok());
    let b = &mut config.backup;
    b.every = match field(form, "every") {
        Some("day") => Every::Day,
        Some("week") => Every::Week,
        _ => Every::Never,
    };
    b.time = field(form, "time").unwrap_or("03:30").to_owned();
    b.keep_days = number("keep_days").unwrap_or(0);
    b.keep_weeks = number("keep_weeks").unwrap_or(0);
    b.keep_months = number("keep_months").unwrap_or(0);
}

pub(super) async fn save(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let error = blocking(move || app.change_config(|c| set(c, &form)));
    match error.await {
        Ok(()) => Ok(Redirect::to("/backup").into_response()),
        Err(e) => Ok(refuse(&format!("{:#}", e.0))),
    }
}

pub(super) fn start_now(app: &App) {
    // in one step, or two requests would make two backups
    if !std::mem::replace(&mut lock(&app.backups).running, true) {
        let _ = app.backup_now.send(());
    }
}

pub(super) async fn start(State(app): State<Arc<App>>) -> Reply {
    start_now(&app);
    Ok(Redirect::to("/backup").into_response())
}

/// Uses a target, with a new entry for rclone if one is described.
pub(super) async fn add(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let error = blocking(move || Ok(add_target(&app, &form).err().map(|e| format!("{e:#}"))));
    Ok(match error.await? {
        None => Redirect::to("/backup").into_response(),
        Some(e) => refuse(&e),
    })
}

fn add_target(app: &App, form: &[(String, String)]) -> Result<()> {
    let get = |name: &str| field(form, name).unwrap_or_default().trim().to_owned();
    let name = get("name");
    let target = format!("{name}:{}", get("path"));
    remote_name(&target).map_err(anyhow::Error::msg)?;
    let paths = &app.paths;
    let port = match get("port") {
        p if p.is_empty() => String::new(),
        p => p
            .parse::<u16>()
            .context(t!("the port has to be a number"))?
            .to_string(),
    };
    let config = app.fresh_view()?;
    let mut others = config.config.backup.remotes.iter();
    let used = others.any(|r| remote_name(r) == Ok(&name));
    match get("kind").as_str() {
        "sftp" => {
            anyhow::ensure!(!get("host").is_empty(), "{}", t!("the server is missing"));
            // the file wants the key in one line
            let key = field(form, "key")
                .unwrap_or_default()
                .trim()
                .replace("\r\n", "\n");
            let key = if key.is_empty() {
                key
            } else {
                key.replace('\n', "\\n") + "\\n"
            };
            let password = match field(form, "password") {
                Some(p) => backup::obscure(paths, p)?,
                None => String::new(),
            };
            let hosts = get("host_key");
            let known = match hosts.is_empty() {
                true => String::new(),
                false => {
                    let file = paths
                        .rclone_config()
                        .with_file_name(format!("known_hosts.{name}"));
                    backup::write_private(&file, (hosts + "\n").as_bytes())?;
                    file.to_string_lossy().into_owned()
                }
            };
            let values = [
                ("type", "sftp".to_owned()),
                ("host", get("host")),
                ("port", port),
                ("user", get("user")),
                ("pass", password),
                ("key_pem", key),
                ("known_hosts_file", known),
                // works with servers that only allow file transfer
                ("shell_type", "none".to_owned()),
            ];
            backup::add_remote(paths, &name, &values, used)?;
        }
        "s3" => {
            let endpoint = get("endpoint");
            let provider = if endpoint.is_empty() { "AWS" } else { "Other" };
            let values = [
                ("type", "s3".to_owned()),
                ("provider", provider.to_owned()),
                ("access_key_id", get("access_key")),
                ("secret_access_key", get("secret_key")),
                ("region", get("region")),
                ("endpoint", endpoint),
                // buckets of others may not be created or listed
                ("no_check_bucket", "true".to_owned()),
            ];
            backup::add_remote(paths, &name, &values, used)?;
        }
        _ => {
            let known = backup::remotes(paths)?;
            anyhow::ensure!(
                known.contains(&name),
                "{}",
                t!("rclone does not know {}", format!("{name:?}"))
            );
        }
    }
    app.change_config(|c| {
        if !c.backup.remotes.contains(&target) {
            c.backup.remotes.push(target);
        }
    })
}

fn target(form: &[(String, String)]) -> String {
    field(form, "target").unwrap_or_default().to_owned()
}

pub(super) async fn remove(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let target = target(&fields(&body));
    blocking(move || app.change_config(|c| c.backup.remotes.retain(|r| *r != target))).await?;
    Ok(Redirect::to("/backup").into_response())
}

pub(super) async fn test(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let target = target(&fields(&body));
    let result = blocking(move || {
        // only what is set up, no free choice of commands
        if !app.fresh_view()?.config.backup.remotes.contains(&target) {
            return Ok(Err(t!("this target is unknown").to_owned()));
        }
        Ok(backup::try_remote(&app.paths, &target).map_err(|e| format!("{e:#}")))
    });
    Ok(match result.await? {
        Ok(()) => html(ui::backups::tested()),
        Err(e) => refuse(&e),
    })
}

pub(super) async fn download(State(app): State<Arc<App>>, UrlPath(name): UrlPath<String>) -> Reply {
    let data = blocking(move || {
        let folder = backup::folder(&app.fresh_view()?.config.backup);
        // the check of the name also keeps out paths
        Ok(match (folder, backup::time_of(&name)) {
            (Some(f), Some(_)) => std::fs::read(f.join(&name)).ok().map(|d| (name, d)),
            _ => None,
        })
    });
    let Some((name, data)) = data.await? else {
        return Ok(not_found(t!("There is no such backup.")));
    };
    let headers = [
        (header::CONTENT_TYPE, "application/gzip".to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        ),
    ];
    Ok((headers, data).into_response())
}
