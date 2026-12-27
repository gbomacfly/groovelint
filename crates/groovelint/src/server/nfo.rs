//! Files with information for Jellyfin, Emby and Kodi.

use super::*;
use groovelint_core::nfo::{self, Known, Nfo};

/// Nobody writes larger ones, and they are read as a whole.
const LARGEST: u64 = 4 * 1024 * 1024;

/// What there is to do.
#[derive(Default)]
pub struct Todo {
    pub changes: usize,
    /// As they should be already.
    pub fine: usize,
    /// Written by others, so they stay.
    pub foreign: usize,
}

fn about_artist(app: &App, config: &Config, name: &str) -> Known {
    let Some(a) = app.online.known_artist(&config.online, name) else {
        return Known::default();
    };
    Known {
        id: a.id,
        text: a.text.map(|t| with_source(&t)).unwrap_or_default(),
        kind: a.kind,
        begin: a.begin,
        end: a.end,
        genres: a.genres,
        ..Known::default()
    }
}

/// The licence of Wikipedia asks for that.
fn with_source(t: &crate::online::Text) -> String {
    match t.page.is_empty() {
        true => t.text.clone(),
        false => format!("{}\n\nWikipedia: {}", t.text.trim(), t.page),
    }
}

fn about_album(app: &App, config: &Config, artist: &str, title: &str) -> Known {
    let Some(a) = app.online.known_album(&config.online, artist, title) else {
        return Known::default();
    };
    Known {
        id: a.id,
        text: a.text.map(|t| with_source(&t)).unwrap_or_default(),
        label: a.labels.first().map(|(l, _)| l.clone()).unwrap_or_default(),
        genres: a.genres,
        ..Known::default()
    }
}

/// Compares what should be there with what is there.
fn plan(
    app: &App,
    config: &Config,
    options: &Nfo,
    folder: &str,
) -> Result<(Todo, playlists::Changes)> {
    let mut todo = Todo::default();
    let mut changes = playlists::Changes::new();
    let folder = Path::new(folder.trim().trim_matches('/'));
    for lib in app.libraries.iter().filter(|l| config.may_write(&l.path)) {
        // an artist can have albums outside of the folder, so everything is looked at
        let mut files = lock(&app.db).files(lib.id)?;
        files.retain(|f| !inbox::is_in(config, &f.path));
        let all = nfo::wanted(
            &files,
            options,
            |artist, title| about_album(app, config, artist, title),
            |name| about_artist(app, config, name),
        );
        for (path, text) in all.into_iter().filter(|(p, _)| p.starts_with(folder)) {
            let whole = lib.path.join(&path);
            let old = match whole.symlink_metadata() {
                Err(_) => None,
                Ok(m) if m.is_file() && m.len() <= LARGEST => match std::fs::read(&whole) {
                    Ok(old) => Some(old),
                    Err(_) => continue,
                },
                Ok(_) => {
                    todo.foreign += 1;
                    continue;
                }
            };
            match &old {
                Some(o) if o == text.as_bytes() => todo.fine += 1,
                Some(o) if !options.replace && !nfo::is_own(o) => todo.foreign += 1,
                _ => {
                    todo.changes += 1;
                    changes.add(lib, &path, old.as_deref(), Some(text.into_bytes()));
                }
            }
        }
    }
    Ok((todo, changes))
}

/// After a scan, if somebody wants that.
pub(super) fn automatic(app: &App) -> Result<()> {
    let config = Config::load(&app.config_file).map_err(anyhow::Error::msg)?;
    if config.has(Feature::Nfo) && config.nfo.automatic {
        let (_, changes) = plan(app, &config, &config.nfo, "")?;
        changes.store(app, t!("NFO files"), true)?;
    }
    Ok(())
}

pub(super) async fn page(State(app): State<Arc<App>>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        Ok(ui::nfo::page(&app, &view, None))
    });
    Ok(html(page.await?))
}

pub(super) async fn act(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let on = |name: &str| field(&form, name).is_some();
        let options = Nfo {
            albums: on("albums"),
            artists: on("artists"),
            replace: on("replace"),
            automatic: on("automatic"),
        };
        app.change_config(|c| c.nfo.clone_from(&options))?;
        let view = app.fresh_view()?;
        if field(&form, "action") == Some("save") {
            return Ok(Redirect::to("/nfo?saved").into_response());
        }
        let folder = field(&form, "folder").unwrap_or_default();
        let (todo, changes) = plan(&app, &view.config, &options, folder)?;
        Ok(match changes.store(&app, t!("NFO files"), false)? {
            Some(run) => Redirect::to(&format!("/changes/{run}")).into_response(),
            None => html(ui::nfo::page(&app, &view, Some(&todo))),
        })
    })
    .await
}

/// The contents of a file in a preview or a change, as plain text whatever it is.
pub(super) async fn text(
    State(app): State<Arc<App>>,
    UrlPath((run, hash)): UrlPath<(i64, String)>,
) -> Reply {
    let found = blocking(move || Ok(lock(&app.db).picture(run, &hash)?)).await?;
    Ok(match found.and_then(|d| String::from_utf8(d).ok()) {
        Some(text) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], text).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    })
}
