//! The setup wizard: appears on the first start and can be opened again at any time.
//! Every step saves when it is left, so nothing is lost if somebody stops halfway.

use super::*;
use groovelint_core::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Music,
    Changes,
    Features,
    Rules,
    Backup,
    Login,
    Done,
}

impl Step {
    const ALL: [Self; 7] = [
        Self::Music,
        Self::Changes,
        Self::Features,
        Self::Rules,
        Self::Backup,
        Self::Login,
        Self::Done,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Changes => "changes",
            Self::Features => "features",
            Self::Rules => "rules",
            Self::Backup => "backup",
            Self::Login => "login",
            Self::Done => "done",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Music => t!("Music"),
            Self::Changes => t!("Changing files"),
            Self::Features => t!("Features"),
            Self::Rules => t!("Rules"),
            Self::Backup => t!("Backup"),
            Self::Login => t!("Login"),
            Self::Done => t!("Finished"),
        }
    }

    pub fn url(self) -> String {
        format!("/setup/{}", self.name())
    }

    /// Without the pages of features that are switched off.
    pub fn all(config: &Config) -> Vec<Self> {
        let mut all = Self::ALL.to_vec();
        all.retain(|s| *s != Self::Backup || config.has(Feature::Backup));
        all
    }

    pub fn neighbour(self, config: &Config, by: isize) -> Option<Self> {
        let all = Self::all(config);
        let i = all.iter().position(|s| *s == self)?;
        all.get(i.checked_add_signed(by)?).copied()
    }
}

/// What the pages show besides the configuration.
pub struct Shown {
    pub step: Step,
    pub error: Option<String>,
    /// Known files of each music folder.
    pub files: Vec<i64>,
    /// Nothing has been saved yet.
    pub first: bool,
    pub zone: String,
    pub backup_folder: Option<PathBuf>,
    pub next_backup: Option<String>,
}

/// Is this a new installation that nobody has set up yet?
pub(super) fn is_new(app: &App, view: &View, uri: &Uri) -> bool {
    view.config_time.is_none() && uri.query().is_none() && !app.welcomed.load(Ordering::SeqCst)
}

fn show(app: &App, step: Step, error: Option<String>) -> Result<Response> {
    let view = app.fresh_view()?;
    let now = crate::backup::now();
    let files: Vec<i64> = {
        let db = lock(&app.db);
        let count = |l: &Library| db.file_count(l.id);
        app.libraries.iter().map(count).collect::<Result<_, _>>()?
    };
    let shown = Shown {
        step,
        first: view.config_time.is_none(),
        files,
        zone: now.time_zone().iana_name().unwrap_or("UTC").to_owned(),
        backup_folder: crate::backup::folder(&view.config.backup),
        next_backup: crate::backup::next(&view.config.backup, &now)
            .map(|z| z.strftime("%Y-%m-%d %H:%M").to_string()),
        error,
    };
    let page = html(ui::setup::page(app, &view, &shown));
    Ok(match shown.error {
        Some(_) => (StatusCode::BAD_REQUEST, page).into_response(),
        None => page,
    })
}

pub(super) async fn start() -> Redirect {
    Redirect::to("/setup/music")
}

pub(super) async fn page(State(app): State<Arc<App>>, UrlPath(name): UrlPath<String>) -> Reply {
    let Some(step) = Step::ALL.into_iter().find(|s| s.name() == name) else {
        return Ok(not_found(t!("The setup has no such page.")));
    };
    blocking(move || show(&app, step, None)).await
}

/// Leaves the wizard for good, also if the configuration cannot be written.
pub(super) async fn skip(State(app): State<Arc<App>>) -> Reply {
    blocking(move || {
        app.welcomed.store(true, Ordering::SeqCst);
        if let Err(e) = create_config(&app) {
            eprintln!("groovelint: {}", visible(&format!("{e:#}")));
        }
        Ok(())
    })
    .await?;
    Ok(Redirect::to("/").into_response())
}

/// The file is the sign that the wizard has been seen.
fn create_config(app: &App) -> Result<()> {
    if app.config_file.exists() {
        return Ok(());
    }
    app.change_config(|_| ())
}

pub(super) async fn save(
    State(app): State<Arc<App>>,
    UrlPath(name): UrlPath<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let Some(step) = Step::ALL.into_iter().find(|s| s.name() == name) else {
        return Ok(not_found(t!("The setup has no such page.")));
    };
    let form = fields(&body);
    blocking(move || {
        let mut cookie = None;
        let error = match step {
            Step::Login if field(&form, "new").is_some() => {
                match access::change_password(&app, &form)? {
                    Some(e) => Some(e),
                    None => {
                        cookie = Some(access::cookie(&app, &headers)?);
                        None
                    }
                }
            }
            _ => store(&app, step, &form).err().map(|e| format!("{e:#}")),
        };
        if error.is_some() {
            return show(&app, step, error);
        }
        let next = step.neighbour(&app.view().config, 1);
        let to = next.map_or_else(|| "/".to_owned(), Step::url);
        let mut answer = Redirect::to(&to).into_response();
        if let Some(c) = cookie {
            answer.headers_mut().insert(header::SET_COOKIE, c);
        }
        Ok(answer)
    })
    .await
}

fn store(app: &App, step: Step, form: &[(String, String)]) -> Result<()> {
    match step {
        Step::Music | Step::Login | Step::Done => create_config(app),
        Step::Changes => {
            let writable = writable_from(form);
            if let Some(e) = refused_folder(app, &writable) {
                bail!("{e}");
            }
            app.change_config(|c| c.writable = writable)
        }
        Step::Features => app.change_config(|c| c.features_off = features_from(form)),
        Step::Rules => app.change_config(|c| {
            c.disabled = rules_from(form);
            c.required_tags = tags_from(form);
        }),
        Step::Backup => app.change_config(|c| backups::set(c, form)),
    }
}

/// Which feature a page belongs to.
fn feature_of(path: &str) -> Option<Feature> {
    if path == "/cover/edit" || path == "/cover/online" {
        return Some(Feature::Covers);
    }
    if path == "/folder/change" {
        return Some(Feature::Files);
    }
    match path.split('/').nth(1)? {
        "library" => Some(Feature::Library),
        "statistics" => Some(Feature::Statistics),
        "files" => Some(Feature::Files),
        "listen" => Some(Feature::Listen),
        "genres" => Some(Feature::Genres),
        "filenames" => Some(Feature::FileNames),
        "match" | "sound" => Some(Feature::Matching),
        "covers" => Some(Feature::Covers),
        "nfo" => Some(Feature::Nfo),
        "analysis" => Some(Feature::Analysis),
        "duplicates" => Some(Feature::Duplicates),
        "quality" => Some(Feature::Quality),
        "sort" => Some(Feature::Sort),
        "playlists" => Some(Feature::Playlists),
        "export" => Some(Feature::Export),
        "fix" => Some(Feature::Fixes),
        "groups" => Some(Feature::Actions),
        "inbox" => Some(Feature::Inbox),
        "backup" => Some(Feature::Backup),
        "api" => Some(Feature::Api),
        "ai" | "mcp" => Some(Feature::Mcp),
        _ => None,
    }
}

/// What is switched off is not only hidden, it does not work.
pub(super) async fn only_wanted(
    State(app): State<Arc<App>>,
    request: Request,
    next: Next,
) -> Response {
    if let Some(feature) = feature_of(request.uri().path()) {
        let on = blocking(move || Ok(app.fresh_view()?.config.has(feature))).await;
        match on {
            Ok(true) => {}
            Ok(false) => {
                let page = html(ui::setup::switched_off(feature));
                return (StatusCode::NOT_FOUND, page).into_response();
            }
            Err(e) => return e.into_response(),
        }
    }
    next.run(request).await
}
