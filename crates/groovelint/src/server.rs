//! The web server. Pages are built in `ui.rs`; this file holds state, routes and
//! the background scan.

use crate::report::{report, Report};
use crate::ui;
use anyhow::{bail, Context, Result};
use axum::body::Bytes;
use axum::extract::{Path as UrlPath, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use groovelint_core::album::group;
use groovelint_core::check::{check, Covers, REQUIRED, RULES};
use groovelint_core::config::{Config, Ignore};
use groovelint_core::db::{Db, Library};
use groovelint_core::embedded_cover;
use groovelint_core::scan::scan;
use groovelint_core::text::visible;
use serde::Deserialize;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime};

pub struct Options {
    pub db: Db,
    pub db_file: PathBuf,
    pub config_file: PathBuf,
    pub libraries: Vec<Library>,
    pub listen: SocketAddr,
    pub scan_hours: u32,
}

/// Everything the pages show. Replaced as a whole, never changed.
pub struct View {
    pub report: Report,
    pub config: Config,
    /// The file is broken: the last good configuration stays in use.
    pub config_error: Option<String>,
    config_time: Option<SystemTime>,
}

#[derive(Default, Clone)]
pub struct ScanState {
    pub running: bool,
    pub done: usize,
    pub total: usize,
    pub finished: Option<Instant>,
    pub errors: Vec<String>,
}

pub struct App {
    db: Mutex<Db>,
    config_file: PathBuf,
    pub libraries: Vec<Library>,
    view: RwLock<Arc<View>>,
    scan: Mutex<ScanState>,
    wake: SyncSender<()>,
    /// Only one change of the configuration or the view at a time.
    changes: Mutex<()>,
}

/// A panic in one request must not take down all others.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl App {
    pub fn view(&self) -> Arc<View> {
        self.view
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn scan_state(&self) -> ScanState {
        lock(&self.scan).clone()
    }

    fn rebuild(&self) -> Result<()> {
        let _guard = lock(&self.changes);
        self.rebuild_locked()
    }

    fn rebuild_locked(&self) -> Result<()> {
        let old = self.view().config.clone();
        let view = build(&lock(&self.db), &self.libraries, &self.config_file, old)?;
        *self.view.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(view);
        Ok(())
    }

    /// The current view; picks up a configuration edited by hand.
    fn fresh_view(&self) -> Result<Arc<View>> {
        if self.view().config_time != modified(&self.config_file) {
            self.rebuild()?;
        }
        Ok(self.view())
    }

    fn change_config(&self, change: impl FnOnce(&mut Config)) -> Result<()> {
        let _guard = lock(&self.changes);
        // read again: the file may have been edited since the page was loaded
        let mut config = Config::load(&self.config_file).map_err(anyhow::Error::msg)?;
        change(&mut config);
        config.save(&self.config_file).map_err(anyhow::Error::msg)?;
        self.rebuild_locked()
    }
}

fn modified(file: &Path) -> Option<SystemTime> {
    file.metadata().and_then(|m| m.modified()).ok()
}

fn build(db: &Db, libraries: &[Library], file: &Path, fallback: Config) -> Result<View> {
    let config_time = modified(file);
    let (config, config_error) = match Config::load(file) {
        Ok(c) => (c, None),
        Err(e) => (fallback, Some(e)),
    };
    Ok(View {
        report: report(db, libraries, &config)?,
        config,
        config_error,
        config_time,
    })
}

pub fn serve(o: Options) -> Result<()> {
    let view = build(&o.db, &o.libraries, &o.config_file, Config::default())?;
    if let Some(e) = &view.config_error {
        bail!("{e}");
    }
    // one place in the queue: further requests during a scan are the same request
    let (wake, requests) = mpsc::sync_channel(1);
    let app = Arc::new(App {
        db: Mutex::new(o.db),
        config_file: o.config_file,
        libraries: o.libraries,
        view: RwLock::new(Arc::new(view)),
        scan: Mutex::default(),
        wake,
        changes: Mutex::new(()),
    });
    // its own connection, so that pages stay available during a scan
    let scan_db = Db::open(&o.db_file)?;
    let scanner = app.clone();
    let pause = Duration::from_secs(u64::from(o.scan_hours) * 3600);
    std::thread::Builder::new()
        .name("scan".into())
        .spawn(move || scan_loop(&scanner, scan_db, &requests, pause))?;

    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(async move {
            let listener = tokio::net::TcpListener::bind(o.listen)
                .await
                .with_context(|| format!("listening on {}", o.listen))?;
            eprintln!("groovelint: http://{}", listener.local_addr()?);
            tokio::select! {
                r = async { axum::serve(listener, router(app)).await } => r?,
                () = stop_signal() => {}
            }
            Ok(())
        })
}

/// As process 1 in a container, SIGTERM does nothing without a handler.
async fn stop_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let terminate = async {
        match signal(SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    tokio::select! {
        () = terminate => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

fn scan_loop(app: &App, mut db: Db, requests: &mpsc::Receiver<()>, pause: Duration) {
    loop {
        *lock(&app.scan) = ScanState {
            running: true,
            ..ScanState::default()
        };
        let mut errors = Vec::new();
        for lib in &app.libraries {
            let progress = |done, total| {
                let mut s = lock(&app.scan);
                (s.done, s.total) = (done, total);
            };
            match scan(&mut db, lib, false, progress) {
                Ok(s) => {
                    eprintln!(
                        "groovelint: {}: {} files, {} read, {} removed",
                        visible(&lib.path.to_string_lossy()),
                        s.files,
                        s.read,
                        s.removed
                    );
                    errors.extend(s.errors);
                }
                Err(e) => errors.push(e.to_string()),
            }
        }
        if let Err(e) = app.rebuild() {
            errors.push(format!("{e:#}"));
        }
        for e in &errors {
            eprintln!("groovelint: {}", visible(e));
        }
        *lock(&app.scan) = ScanState {
            finished: Some(Instant::now()),
            errors,
            ..ScanState::default()
        };
        let next = if pause.is_zero() {
            requests.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            requests.recv_timeout(pause)
        };
        if next == Err(RecvTimeoutError::Disconnected) {
            return;
        }
    }
}

fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/folder", get(folder))
        .route("/cover", get(cover))
        .route("/settings", get(settings).post(save_settings))
        .route("/ignore", post(ignore))
        .route("/unignore", post(unignore))
        .route("/scan", post(start_scan))
        .route("/status", get(status))
        .route("/api/report", get(api_report))
        .route("/health", get(|| async { "ok" }))
        .route("/static/{file}", get(static_file))
        .layer(middleware::from_fn(protect))
        .with_state(app)
}

/// There is no login, so at least other websites must not be able to change
/// anything through the browser of a visitor.
async fn protect(request: Request, next: Next) -> Response {
    if request.method() == Method::POST && !same_origin(request.headers()) {
        return (StatusCode::FORBIDDEN, "request from another website").into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'self'; script-src 'self'; img-src 'self'; \
             connect-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "same-origin"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

/// Compares host names without ports: a reverse proxy may change the port.
fn same_origin(headers: &HeaderMap) -> bool {
    let text = |name| {
        headers
            .get(name)
            .and_then(|v: &HeaderValue| v.to_str().ok())
    };
    let Some(origin) = text(header::ORIGIN) else {
        // browsers always send it with POST; without it, it is curl or the like
        return !headers.contains_key(header::ORIGIN);
    };
    let origin = origin.split_once("://").map(|(_, host)| host);
    match (origin, text(header::HOST)) {
        (Some(o), Some(h)) => host_name(o).eq_ignore_ascii_case(host_name(h)),
        _ => false,
    }
}

fn host_name(host: &str) -> &str {
    match host.rsplit_once(':') {
        Some((name, port)) if port.chars().all(|c| c.is_ascii_digit()) => name,
        _ => host,
    }
}

struct AppError(anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let text = format!("{:#}", self.0);
        eprintln!("groovelint: {}", visible(&text));
        let page = Html(ui::message("Something went wrong", &text).into_string());
        (StatusCode::INTERNAL_SERVER_ERROR, page).into_response()
    }
}

type Reply = Result<Response, AppError>;

/// Database and disk work must not block the few async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T, AppError> {
    Ok(tokio::task::spawn_blocking(work).await??)
}

fn html(page: maud::Html) -> Response {
    Html(page.into_string()).into_response()
}

fn not_found(text: &str) -> Response {
    let page = Html(ui::message("Not found", text).into_string());
    (StatusCode::NOT_FOUND, page).into_response()
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Filter {
    pub rule: String,
    pub q: String,
    pub page: usize,
}

async fn index(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        Ok(ui::index(&app, &view, &filter))
    });
    Ok(html(page.await?))
}

#[derive(Deserialize)]
struct FolderQuery {
    lib: i64,
    folder: String,
}

async fn folder(State(app): State<Arc<App>>, Query(q): Query<FolderQuery>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let Some(lib) = app.libraries.iter().find(|l| l.id == q.lib) else {
            return Ok(not_found("This music folder is unknown."));
        };
        let path = Path::new(&q.folder);
        let (files, covers) = {
            let db = lock(&app.db);
            (db.files_below(lib.id, path)?, db.covers(lib.id)?)
        };
        let covers = Covers::new(&covers);
        // subfolders are albums of their own
        let albums: Vec<_> = group(&files)
            .into_iter()
            .filter(|a| a.folder == path)
            .map(|a| {
                let findings = check(&a, &covers, &view.config);
                (a, findings)
            })
            .collect();
        if albums.is_empty() {
            return Ok(not_found("There is no music in this folder (any more)."));
        }
        Ok(html(ui::folder(&app, &view, lib, &q.folder, &albums)))
    })
    .await
}

/// Only sends pictures the scan has found, so no path from outside is opened.
async fn cover(State(app): State<Arc<App>>, Query(q): Query<FolderQuery>) -> Reply {
    blocking(move || {
        let Some(lib) = app.libraries.iter().find(|l| l.id == q.lib) else {
            return Ok(StatusCode::NOT_FOUND.into_response());
        };
        let folder = Path::new(&q.folder);
        let (files, covers) = {
            let db = lock(&app.db);
            (db.files_below(lib.id, folder)?, db.covers(lib.id)?)
        };
        let file = covers
            .iter()
            .filter(|c| c.path.parent() == Some(folder))
            .max_by_key(|c| c.pixels);
        let data = match file {
            Some(c) => std::fs::read(lib.path.join(&c.path)).ok(),
            None => files
                .iter()
                .find(|f| f.track.as_ref().is_ok_and(|t| t.embedded_pictures > 0))
                .and_then(|f| embedded_cover(&lib.path.join(&f.path))),
        };
        let image = data.and_then(|d| Some((image_type(&d)?, d)));
        Ok(match image {
            Some((kind, data)) => (
                [
                    (header::CONTENT_TYPE, kind),
                    (header::CACHE_CONTROL, "max-age=300"),
                ],
                data,
            )
                .into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        })
    })
    .await
}

fn image_type(data: &[u8]) -> Option<&'static str> {
    match data {
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

async fn settings(State(app): State<Arc<App>>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        Ok(ui::settings(&app, &view))
    });
    Ok(html(page.await?))
}

fn fields(body: &Bytes) -> Vec<(String, String)> {
    form_urlencoded::parse(body).into_owned().collect()
}

fn field<'a>(form: &'a [(String, String)], name: &str) -> Option<&'a str> {
    form.iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
        .filter(|v| !v.is_empty())
}

async fn save_settings(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let has = |name: &str, value: &str| form.iter().any(|(n, v)| n == name && v == value);
    let number = |name: &str| field(&form, name).and_then(|v| v.parse::<u32>().ok());
    let (Some(percent), Some(pixels)) = (
        number("min_album_percent").filter(|p| *p <= 100),
        number("min_cover_pixels"),
    ) else {
        let page = ui::message(
            "Not saved",
            "Please enter whole numbers, percent up to 100.",
        );
        return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
    };
    let disabled = RULES
        .iter()
        .map(|(rule, _)| *rule)
        .filter(|rule| !has("rule", rule))
        .map(str::to_owned)
        .collect();
    let required_tags = REQUIRED
        .iter()
        .map(|(tag, _)| *tag)
        .filter(|tag| has("tag", tag))
        .map(str::to_owned)
        .collect();
    let genres = field(&form, "genres")
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .map(str::to_owned)
        .collect();
    let always_album_artist = has("always_album_artist", "on");
    blocking(move || {
        app.change_config(|c| {
            c.disabled = disabled;
            c.required_tags = required_tags;
            c.genres = genres;
            c.always_album_artist = always_album_artist;
            c.min_album_percent = percent as u8;
            c.min_cover_pixels = pixels;
        })
    })
    .await?;
    Ok(Redirect::to("/settings?saved=1").into_response())
}

fn exception(form: &[(String, String)]) -> Ignore {
    let get = |name| field(form, name).map(str::to_owned);
    Ignore {
        rule: get("rule"),
        folder: get("folder"),
        artist: get("artist"),
    }
}

/// Only back to our own pages.
fn back(form: &[(String, String)]) -> Response {
    let to = field(form, "back").unwrap_or("/");
    let local = to.starts_with('/') && !to.starts_with("//") && !to.contains(['\\', '\r', '\n']);
    Redirect::to(if local { to } else { "/" }).into_response()
}

async fn ignore(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let entry = exception(&form);
    blocking(move || {
        app.change_config(|c| {
            if !c.ignore.contains(&entry) {
                c.ignore.push(entry);
            }
        })
    })
    .await?;
    Ok(back(&form))
}

async fn unignore(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let entry = exception(&form);
    blocking(move || app.change_config(|c| c.ignore.retain(|i| *i != entry))).await?;
    Ok(back(&form))
}

async fn start_scan(State(app): State<Arc<App>>, body: Bytes) -> Response {
    // full queue: a scan is already requested
    let _ = app.wake.try_send(());
    // the page that follows should already show it
    tokio::time::sleep(Duration::from_millis(100)).await;
    back(&fields(&body))
}

fn json(value: &impl serde::Serialize) -> Reply {
    let kind = [(header::CONTENT_TYPE, "application/json")];
    Ok((kind, serde_json::to_vec(value)?).into_response())
}

async fn status(State(app): State<Arc<App>>) -> Reply {
    let s = app.scan_state();
    json(&serde_json::json!({
        "running": s.running,
        "done": s.done,
        "total": s.total,
        "text": ui::scan_text(&s),
        "errors": s.errors,
    }))
}

async fn api_report(State(app): State<Arc<App>>) -> Reply {
    let view = blocking(move || app.fresh_view()).await?;
    json(&view.report)
}

async fn static_file(UrlPath(file): UrlPath<String>) -> Response {
    let (kind, text) = match file.as_str() {
        "style.css" => ("text/css", include_str!("style.css")),
        "app.js" => ("text/javascript", include_str!("app.js")),
        "icon.svg" => ("image/svg+xml", include_str!("icon.svg")),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "max-age=3600"),
    ];
    (headers, text).into_response()
}

pub fn health(listen: SocketAddr) -> Result<ExitCode> {
    let address = SocketAddr::from(([127, 0, 0, 1], listen.port()));
    let timeout = Duration::from_secs(3);
    let mut s = TcpStream::connect_timeout(&address, timeout)?;
    s.set_read_timeout(Some(timeout))?;
    s.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut answer = String::new();
    s.read_to_string(&mut answer)?;
    if !answer.starts_with("HTTP/1.1 200") {
        bail!("unexpected answer from {address}");
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_websites_are_refused() {
        let check = |origin: Option<&'static str>, host: &'static str| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, HeaderValue::from_static(host));
            if let Some(o) = origin {
                h.insert(header::ORIGIN, HeaderValue::from_static(o));
            }
            same_origin(&h)
        };
        assert!(check(Some("http://nas:3230"), "nas:3230"));
        assert!(check(
            Some("https://music.example.org"),
            "music.example.org"
        ));
        assert!(check(
            Some("https://music.example.org"),
            "music.example.org:3230"
        ));
        assert!(check(Some("http://[::1]:3230"), "[::1]:3230"));
        assert!(check(None, "nas:3230"));
        assert!(!check(Some("https://evil.example"), "nas:3230"));
        assert!(!check(Some("null"), "nas:3230"));
    }

    #[test]
    fn redirects_stay_here() {
        let to = |b: &str| {
            let r = back(&[("back".into(), b.into())]);
            r.headers()[header::LOCATION].to_str().unwrap().to_owned()
        };
        assert_eq!(to("/folder?lib=1&folder=a"), "/folder?lib=1&folder=a");
        for bad in ["https://evil.example", "//evil.example", "/\\evil.example"] {
            assert_eq!(to(bad), "/");
        }
    }
}
