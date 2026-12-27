//! The API for scripts and other programs, version 1.
//!
//! What is here stays as it is: fields may be added, but none may go or get another
//! meaning. `docs/openapi.json` describes it, and the tests compare both.

use super::*;
use crate::keys::Right;
use crate::ui::api as page_of;
use axum::body::to_bytes;
use groovelint_core::db::File;
use groovelint_core::i18n::tr;
use groovelint_core::journal::{Change, Run, Status, Values};
use groovelint_core::n;
use serde_json::{json, Map, Value};

pub const ROOT: &str = "/api/v1";
const DESCRIPTION: &str = include_str!("../../../../docs/openapi.json");
const PER_PAGE: usize = 100;
const MOST: usize = 1000;

/// Method, path below [`ROOT`], what a key needs, and what it does.
pub const ENDPOINTS: &[(&str, &str, Right, &str)] = &[
    (
        "GET",
        "/status",
        Right::Read,
        n!("What is running right now"),
    ),
    (
        "GET",
        "/summary",
        Right::Read,
        n!("Numbers of files, albums and problems"),
    ),
    ("GET", "/libraries", Right::Read, n!("The music folders")),
    (
        "GET",
        "/rules",
        Right::Read,
        n!("All rules, with the number of problems"),
    ),
    (
        "GET",
        "/genres",
        Right::Read,
        n!("All genres, with the number of tracks"),
    ),
    (
        "GET",
        "/statistics",
        Right::Read,
        n!("Numbers about the collection"),
    ),
    ("GET", "/problems", Right::Read, n!("Albums with problems")),
    ("GET", "/files", Right::Read, n!("Files with their tags")),
    (
        "GET",
        "/changes",
        Right::Read,
        n!("Previews and changes, the newest first"),
    ),
    ("GET", "/changes/{id}", Right::Read, n!("One of them")),
    (
        "GET",
        "/changes/{id}/files",
        Right::Read,
        n!("What it does to which files"),
    ),
    (
        "POST",
        "/scan",
        Right::Run,
        n!("Look for new and changed files"),
    ),
    ("POST", "/backup", Right::Run, n!("Make a backup")),
    (
        "POST",
        "/changes/{id}/apply",
        Right::Change,
        n!("Apply a preview"),
    ),
    (
        "POST",
        "/changes/{id}/undo",
        Right::Change,
        n!("Undo a change"),
    ),
];

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/openapi.json", get(description))
        .route("/status", get(status))
        .route("/summary", get(summary))
        .route("/libraries", get(libraries))
        .route("/rules", get(rules))
        .route("/genres", get(genres))
        .route("/statistics", get(statistics))
        .route("/problems", get(problems))
        .route("/files", get(files))
        .route("/changes", get(changes))
        .route("/changes/{id}", get(change))
        .route("/changes/{id}/files", get(change_files))
        .route("/changes/{id}/apply", post(apply_run))
        .route("/changes/{id}/undo", post(undo_run))
        .route("/scan", post(scan))
        .route("/backup", post(backup))
        .fallback(|| async { problem(StatusCode::NOT_FOUND, "there is no such address") })
}

/// The key a program has sent, if any.
pub(super) fn sent_key(headers: &HeaderMap) -> Option<String> {
    let text = |name: &str| headers.get(name)?.to_str().ok();
    let bearer = text("authorization").and_then(|v| {
        let (kind, key) = v.split_once(' ')?;
        kind.eq_ignore_ascii_case("bearer").then(|| key.trim())
    });
    bearer.or_else(|| text("x-api-key")).map(str::to_owned)
}

/// What a key must allow. Whatever is not known needs the most.
fn needed(method: &Method, path: &str) -> Right {
    if matches!(*method, Method::GET | Method::HEAD) {
        return Right::Read;
    }
    let path = path.strip_prefix(ROOT).unwrap_or_default();
    let known = ENDPOINTS
        .iter()
        .find(|(m, p, ..)| *m == method.as_str() && *p == path);
    known.map_or(Right::Change, |(_, _, right, _)| *right)
}

/// `None`: this key is allowed to do that.
pub(super) async fn refuse_key(
    app: &Arc<App>,
    method: &Method,
    path: &str,
    key: String,
) -> Option<Response> {
    let keys = app.clone();
    let found = tokio::task::spawn_blocking(move || keys.keys.find(&key)).await;
    let Some((_, right)) = found.ok().flatten() else {
        // a guess costs time
        tokio::time::sleep(Duration::from_millis(500)).await;
        return Some(problem(StatusCode::UNAUTHORIZED, "this key is not known"));
    };
    let needed = needed(method, path);
    (right < needed).then(|| {
        let text = format!("this key needs the right \"{}\"", needed.id());
        problem(StatusCode::FORBIDDEN, &text)
    })
}

/// Messages are in English: they are for programs and those who write them.
pub(super) fn problem(status: StatusCode, message: &str) -> Response {
    let reason = status.canonical_reason().unwrap_or("error");
    let error = reason.to_ascii_lowercase().replace(' ', "_");
    let body = json!({ "error": error, "message": message });
    let mut r = (status, as_json(&body)).into_response();
    if status == StatusCode::UNAUTHORIZED {
        let how = HeaderValue::from_static("Bearer");
        r.headers_mut().insert(header::WWW_AUTHENTICATE, how);
    }
    r
}

/// Refusals of other parts of the server are pages or plain text.
pub(super) async fn only_json(r: Response) -> Response {
    let status = r.status();
    let kind = r.headers().get(header::CONTENT_TYPE);
    let kind = kind.and_then(|k| k.to_str().ok()).unwrap_or_default();
    if status.as_u16() < 400 || kind.starts_with("application/json") {
        return r;
    }
    let plain = kind.starts_with("text/plain");
    let text = match plain {
        true => to_bytes(r.into_body(), 10_000).await.unwrap_or_default(),
        false => Bytes::new(),
    };
    let text = String::from_utf8_lossy(&text);
    problem(
        status,
        match status {
            _ if !text.trim().is_empty() => text.trim(),
            StatusCode::FORBIDDEN => {
                "this name of the server is not allowed without a password, see GROOVELINT_HOSTS"
            }
            StatusCode::NOT_FOUND => "this feature is switched off",
            StatusCode::METHOD_NOT_ALLOWED => "this address needs another method",
            StatusCode::INTERNAL_SERVER_ERROR => {
                "something went wrong, the log of groovelint says more"
            }
            _ => "this is not possible",
        },
    )
}

async fn description(State(app): State<Arc<App>>) -> Response {
    let here = format!("\"url\": \"{}{ROOT}\"", app.base);
    let text = DESCRIPTION.replace(&format!("\"url\": \"{ROOT}\""), &here);
    ([(header::CONTENT_TYPE, "application/json")], text).into_response()
}

fn as_json(v: &Value) -> Response {
    let kind = [(header::CONTENT_TYPE, "application/json")];
    (kind, v.to_string()).into_response()
}

fn no_change() -> Response {
    problem(StatusCode::NOT_FOUND, "there is no such change")
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Page {
    offset: usize,
    limit: usize,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: PER_PAGE,
        }
    }
}

fn list(total: usize, offset: usize, items: Vec<Value>) -> Reply {
    json_reply(json!({ "total": total, "offset": offset, "items": items }))
}

fn json_reply(v: Value) -> Reply {
    Ok(as_json(&v))
}

async fn status(State(app): State<Arc<App>>) -> Reply {
    let s = app.scan_state();
    let jobs = app.busy();
    json_reply(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "busy": jobs > 0 || s.running,
        "jobs": jobs,
        "done": s.done,
        "total": s.total,
        "text": ui::scan_text(&s),
        "change": s.run,
        "errors": s.errors,
    }))
}

async fn summary(State(app): State<Arc<App>>) -> Reply {
    let view = blocking(move || app.fresh_view()).await?;
    let s = &view.report.summary;
    json_reply(json!({
        "files": s.files,
        "albums": s.albums,
        "albums_with_problems": s.albums_with_findings,
        "problems": s.findings,
        "by_rule": s.by_rule,
    }))
}

async fn libraries(State(app): State<Arc<App>>) -> Reply {
    let items = blocking(move || {
        let view = app.fresh_view()?;
        let db = lock(&app.db);
        let one = |l: &Library| {
            Ok(json!({
                "id": l.id,
                "path": l.path.to_string_lossy(),
                "files": db.file_count(l.id)?,
                "writable": view.config.may_write(&l.path),
            }))
        };
        app.libraries.iter().map(one).collect::<Result<Vec<_>>>()
    });
    json_reply(json!({ "items": items.await? }))
}

async fn rules(State(app): State<Arc<App>>) -> Reply {
    let view = blocking(move || app.fresh_view()).await?;
    let one = |(name, about): &(&str, &str)| {
        let problems = view.report.summary.by_rule.get(name).copied();
        json!({ "name": name, "description": tr(about), "problems": problems.unwrap_or(0) })
    };
    let items: Vec<Value> = RULES.iter().map(one).collect();
    json_reply(json!({ "items": items }))
}

async fn statistics(State(app): State<Arc<App>>, Query(q): Query<stats::Scope>) -> Reply {
    if !app.view().config.has(Feature::Statistics) {
        let text = "the statistics are switched off";
        return Ok(problem(StatusCode::NOT_FOUND, text));
    }
    let known = |id: &i64| app.libraries.iter().any(|l| l.id == *id);
    if q.library.is_some_and(|id| !known(&id)) {
        let text = "there is no such music folder";
        return Ok(problem(StatusCode::NOT_FOUND, text));
    }
    let found = blocking(move || stats::collect(&app, &q));
    let all = found.await?;
    json_reply(json!({
        "collection": all.stats,
        "countries": all.countries,
        "history": all.history,
        "changes": all.work,
    }))
}

async fn genres(State(app): State<Arc<App>>) -> Reply {
    let view = blocking(move || app.fresh_view()).await?;
    let one = |(name, tracks): (&String, &usize)| json!({ "name": name, "tracks": tracks });
    let items: Vec<Value> = view.report.genres.iter().map(one).collect();
    json_reply(json!({ "items": items }))
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Problems {
    rule: String,
    library: Option<i64>,
    offset: usize,
    limit: usize,
}

impl Default for Problems {
    fn default() -> Self {
        Self {
            rule: String::new(),
            library: None,
            offset: 0,
            limit: PER_PAGE,
        }
    }
}

async fn problems(State(app): State<Arc<App>>, Query(q): Query<Problems>) -> Reply {
    if !q.rule.is_empty() && !RULES.iter().any(|(r, _)| *r == q.rule) {
        return Ok(problem(StatusCode::BAD_REQUEST, "there is no such rule"));
    }
    let view = blocking(move || app.fresh_view()).await?;
    let wanted = |rule: &str| q.rule.is_empty() || rule == q.rule;
    let albums = view.report.albums.iter().filter(|a| {
        q.library.is_none_or(|l| l == a.library_id) && a.findings.iter().any(|f| wanted(f.rule))
    });
    let total = albums.clone().count();
    let one = |a: &crate::report::AlbumReport| {
        let findings = a.findings.iter().filter(|f| wanted(f.rule));
        let findings: Vec<Value> = findings
            .map(|f| json!({ "rule": f.rule, "message": f.message, "files": f.files }))
            .collect();
        json!({
            "library": a.library_id,
            "folder": a.folder,
            "artist": a.artist,
            "title": a.title,
            "kind": a.kind,
            "files": a.files,
            "problems": findings,
        })
    };
    let items = albums.skip(q.offset).take(q.limit.min(MOST)).map(one);
    list(total, q.offset, items.collect())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Files {
    library: i64,
    #[serde(default)]
    folder: String,
    #[serde(default)]
    offset: usize,
    #[serde(default = "per_page")]
    limit: usize,
}

fn per_page() -> usize {
    PER_PAGE
}

pub(super) fn file(f: &File) -> Value {
    let mut out = json!({
        "path": f.path.to_string_lossy(),
        "size": f.size,
        "added": f.added,
        "error": f.track.as_ref().err(),
        "tags": null,
        "duration_ms": null,
    });
    if let Ok(t) = &f.track {
        out["duration_ms"] = json!(t.duration_ms);
        out["tags"] = json!({
            "title": t.title,
            "artist": t.artist,
            "album": t.album,
            "album_artist": t.album_artist,
            "genre": t.genre,
            "date": t.date,
            "track_number": t.track_number,
            "track_total": t.track_total,
            "disc_number": t.disc_number,
            "bpm": t.bpm,
            "initial_key": t.initial_key,
            "musicbrainz_release": t.mb_release_id,
        });
    }
    out
}

async fn files(State(app): State<Arc<App>>, Query(q): Query<Files>) -> Reply {
    if !app.libraries.iter().any(|l| l.id == q.library) {
        let text = "there is no such music folder";
        return Ok(problem(StatusCode::NOT_FOUND, text));
    }
    let offset = q.offset;
    let found = blocking(move || {
        let folder = Path::new(q.folder.trim_matches('/'));
        let db = lock(&app.db);
        Ok(db.files_page(q.library, folder, q.offset, q.limit.min(MOST))?)
    });
    let (files, total) = found.await?;
    list(total, offset, files.iter().map(file).collect())
}

pub(super) fn run_of(app: &App, r: &Run) -> Value {
    let counts: Map<String, Value> = Status::ALL
        .iter()
        .map(|s| (s.name().to_owned(), json!(r.count(*s))))
        .collect();
    json!({
        "id": r.id,
        "created": r.created,
        "title": r.title,
        "files": r.total(),
        "by_status": counts,
        // of a preview, nothing has been applied yet
        "preview": !r.started,
        "busy": app.pending(r.id),
        "can_undo": r.count(Status::Done) > 0 && r.cleaned == 0,
    })
}

async fn changes(State(app): State<Arc<App>>, Query(q): Query<Page>) -> Reply {
    let offset = q.offset;
    let found = blocking(move || {
        let db = lock(&app.db);
        let runs = db.runs(q.offset, q.limit.min(MOST))?;
        let total = db.run_count()?;
        drop(db);
        let items: Vec<Value> = runs.iter().map(|r| run_of(&app, r)).collect();
        Ok((items, total))
    });
    let (items, total) = found.await?;
    list(total, offset, items)
}

async fn change(State(app): State<Arc<App>>, UrlPath(id): UrlPath<i64>) -> Reply {
    let found = blocking(move || {
        let run = lock(&app.db).run(id)?;
        Ok(run.map(|r| run_of(&app, &r)))
    });
    match found.await? {
        Some(run) => json_reply(run),
        None => Ok(no_change()),
    }
}

/// The inner form of the journal is nobody's business, it may change.
pub(super) fn changed(c: &Change) -> Value {
    let tags = |v: &Values| match v {
        Values::Tags(t) | Values::Items { tags: t, .. } | Values::Id3 { tags: t, .. } => {
            Some(t.clone())
        }
        _ => None,
    };
    let what = match &c.plan.after {
        Values::Tags(_) | Values::Items { .. } | Values::Id3 { .. } => "tags",
        Values::Embedded { .. } => "pictures",
        Values::Version { .. } => "id3_version",
        Values::Cues { .. } => "traktor_cues",
        Values::Place { .. } => "place",
        Values::File { .. } => "file",
    };
    let to = match &c.plan.after {
        Values::Place { place, .. } => Some(place),
        _ => None,
    };
    json!({
        "library": c.plan.library.to_string_lossy(),
        "path": c.plan.path.to_string_lossy(),
        "what": what,
        "before": tags(&c.plan.before),
        "after": tags(&c.plan.after),
        "to": to,
        "status": c.status.name(),
        "message": c.message,
    })
}

async fn change_files(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<i64>,
    Query(q): Query<Page>,
) -> Reply {
    let offset = q.offset;
    let found = blocking(move || {
        let db = lock(&app.db);
        let Some(run) = db.run(id)? else {
            return Ok(None);
        };
        let files = db.changes(id, q.offset, q.limit.min(MOST))?;
        Ok(Some((files, run.total())))
    });
    match found.await? {
        Some((files, total)) => list(total, offset, files.iter().map(changed).collect()),
        None => Ok(no_change()),
    }
}

/// The caller asks again under this address until it is done.
fn accepted(app: &App, look_at: &str) -> Reply {
    let body = json!({ "accepted": true, "see": format!("{}{ROOT}{look_at}", app.base) });
    Ok((StatusCode::ACCEPTED, as_json(&body)).into_response())
}

/// Not in the language of the program, but in that of the people here.
fn request(app: &App, task: Task) {
    let language = *lock(&app.language);
    i18n::within(language, || app.request(task));
}

async fn scan(State(app): State<Arc<App>>) -> Reply {
    eprintln!("groovelint: a scan was asked for through the API");
    request(&app, Task::Scan);
    accepted(&app, "/status")
}

async fn backup(State(app): State<Arc<App>>) -> Reply {
    let own = app.clone();
    if !blocking(move || {
        let app = own;
        let on = app.fresh_view()?.config.has(Feature::Backup);
        if on {
            backups::start_now(&app);
        }
        Ok(on)
    })
    .await?
    {
        let text = "this feature is switched off";
        return Ok(problem(StatusCode::NOT_FOUND, text));
    }
    accepted(&app, "/status")
}

/// Why a change cannot be applied or undone right now.
fn hindered(app: &App, id: i64, undo: bool) -> Result<Option<Response>> {
    let conflict = |text: &str| Ok(Some(problem(StatusCode::CONFLICT, text)));
    let view = app.fresh_view()?;
    let (run, libraries) = {
        let db = lock(&app.db);
        let Some(run) = db.run(id)? else {
            return Ok(Some(no_change()));
        };
        (run, db.libraries_of(id)?)
    };
    if app.pending(id) {
        return conflict("this change is being applied or undone already");
    }
    if online_covers::fills(app, id) {
        return conflict("the search for covers still fills this preview");
    }
    if let Some(l) = libraries.iter().find(|l| !view.config.may_write(l)) {
        let text = format!("changing files is not allowed in {}", l.display());
        return Ok(Some(problem(StatusCode::FORBIDDEN, &text)));
    }
    let open = run.count(Status::Planned) + run.count(Status::Failed);
    match undo {
        true if run.cleaned != 0 => conflict("the data for undoing is gone"),
        true if run.count(Status::Done) == 0 => conflict("there is nothing to undo"),
        false if open == 0 => conflict("there is nothing to apply"),
        _ => Ok(None),
    }
}

async fn start(app: Arc<App>, id: i64, undo: bool) -> Reply {
    let own = app.clone();
    let refused = blocking(move || {
        let app = own;
        // two requests at the same time must not both be accepted
        let _one = lock(&app.api);
        let refused = hindered(&app, id, undo)?;
        if refused.is_none() {
            let (name, task) = match undo {
                true => ("undo", Task::Undo(id, None)),
                false => ("apply", Task::Apply(id)),
            };
            eprintln!("groovelint: the API was asked to {name} change {id}");
            request(&app, task);
        }
        Ok(refused)
    });
    match refused.await? {
        Some(r) => Ok(r),
        None => accepted(&app, &format!("/changes/{id}")),
    }
}

async fn apply_run(State(app): State<Arc<App>>, UrlPath(id): UrlPath<i64>) -> Reply {
    start(app, id, false).await
}

async fn undo_run(State(app): State<Arc<App>>, UrlPath(id): UrlPath<i64>) -> Reply {
    start(app, id, true).await
}

pub(super) async fn page(State(app): State<Arc<App>>, headers: HeaderMap) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let at = programs::address(&view.config, &headers, &app.base);
        Ok(html(page_of::page(&app, &view, &at, None)))
    })
    .await
}

pub(super) async fn save(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let get = |name: &str| field(&form, name).unwrap_or_default();
        if get("action") == "remove" {
            app.keys.remove(get("name"))?;
            return Ok(Redirect::to("/api").into_response());
        }
        let Some(right) = Right::from_id(get("right")) else {
            return Ok(StatusCode::BAD_REQUEST.into_response());
        };
        if get("action") == "allow" {
            // two pages show the keys
            let back = if get("back") == "ai" {
                "/ai#keys"
            } else {
                "/api#keys"
            };
            return Ok(match app.keys.allow(get("name"), right)? {
                true => Redirect::to(back).into_response(),
                false => StatusCode::NOT_FOUND.into_response(),
            });
        }
        let new = app.keys.create(get("name"), right)?;
        let status = match new {
            Ok(_) => StatusCode::OK,
            Err(_) => StatusCode::BAD_REQUEST,
        };
        let view = app.fresh_view()?;
        let at = programs::address(&view.config, &headers, &app.base);
        let page = html(page_of::page(&app, &view, &at, Some(&new)));
        // the key must not stay in the memory of the browser
        let keep = [(header::CACHE_CONTROL, "no-store")];
        Ok((status, keep, page).into_response())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Page, description and routes tell the same.
    #[test]
    fn description_fits() {
        let d: Value = serde_json::from_str(DESCRIPTION).unwrap();
        let mut described = BTreeSet::new();
        for (path, methods) in d["paths"].as_object().unwrap() {
            for (method, what) in methods.as_object().unwrap() {
                let method = method.to_uppercase();
                let known = ENDPOINTS
                    .iter()
                    .find(|(m, p, ..)| *m == method && p == path);
                let (.., right, about) = known.unwrap_or_else(|| panic!("{method} {path}"));
                assert_eq!(what["summary"], *about, "{path}");
                let text = what["description"].as_str().unwrap();
                assert!(text.contains(&format!("`{}`", right.id())), "{path}");
                described.insert((method, path.clone()));
            }
        }
        assert_eq!(described.len(), ENDPOINTS.len());
        let source = include_str!("api.rs");
        for (_, path, ..) in ENDPOINTS {
            assert!(source.contains(&format!(".route(\"{path}\"")), "{path}");
        }
        let routes = source.split("mod tests").next().unwrap();
        // openapi.json does not describe itself
        assert_eq!(routes.matches(".route(\"/").count(), ENDPOINTS.len() + 1);
    }

    #[test]
    fn rights() {
        let of = |m: Method, p: &str| needed(&m, &format!("{ROOT}{p}"));
        assert_eq!(of(Method::GET, "/files"), Right::Read);
        assert_eq!(of(Method::POST, "/scan"), Right::Run);
        for p in ["/changes/1/apply", "/changes/1/undo", "/scan/", "/new"] {
            assert_eq!(of(Method::POST, p), Right::Change, "{p}");
        }
        assert_eq!(needed(&Method::POST, "/api/report"), Right::Change);
        assert_eq!(of(Method::DELETE, "/scan"), Right::Change);
    }
}
