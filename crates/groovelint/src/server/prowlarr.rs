//! Searches with Prowlarr for what is missing, and hands the best result to a download client.
//! What comes back is taken up by an inbox.

use super::*;
use crate::server::notify::server as name_of;
use groovelint_core::i18n::Language;
use groovelint_core::prowlarr::{Prefer, Prowlarr, Release, Wish};
use groovelint_core::text;
use serde_json::{json, Value};

/// Prowlarr waits for all its indexers, and some take their time.
const PATIENCE: Duration = Duration::from_secs(100);
const SHORT: Duration = Duration::from_secs(15);
const KEEP: usize = 50;
/// Nobody wants a hundred downloads by accident.
const WAITING: usize = 20;

type Outcome<T = ()> = std::result::Result<T, String>;

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Searching,
    /// Name of the release and the indexer.
    Sent(String, String),
    /// So many results, but none that is surely right.
    Nothing(usize),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Order {
    pub id: u64,
    pub wish: Wish,
    pub state: State,
}

/// A download client that Prowlarr knows.
#[derive(Debug, Clone, Default)]
pub struct Client {
    pub id: i64,
    pub name: String,
    pub category: String,
}

#[derive(Debug, Clone, Default)]
pub struct Known {
    pub indexers: usize,
    pub clients: Vec<Client>,
}

#[derive(Default)]
pub struct Now {
    /// What it said when it was asked last, or why not.
    pub reached: Option<Outcome<Known>>,
    /// The newest first; only in memory.
    pub orders: Vec<Order>,
    last: u64,
}

struct Caller<'a> {
    config: &'a Prowlarr,
    agent: ureq::Agent,
}

impl<'a> Caller<'a> {
    fn new(config: &'a Prowlarr, patience: Duration) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(patience))
            .user_agent(concat!("groovelint/", env!("CARGO_PKG_VERSION")))
            .max_redirects(0)
            .http_status_as_error(false)
            .build();
        Self {
            config,
            agent: agent.into(),
        }
    }

    /// The key is never part of a message.
    fn call(&self, path: &str, body: Option<&Value>) -> Outcome<Value> {
        let host = name_of(&self.config.url);
        let url = format!("{}/api/v1/{path}", self.config.url.trim_end_matches('/'));
        let key = &self.config.key;
        let answer = match body {
            None => self.agent.get(&url).header("x-api-key", key).call(),
            Some(b) => self
                .agent
                .post(&url)
                .header("x-api-key", key)
                .header("content-type", "application/json")
                .send(b.to_string()),
        };
        let mut r = answer.map_err(|e| {
            let e = e.to_string().replace(&url, host);
            programs::unreachable(host, &e)
        })?;
        let status = r.status().as_u16();
        let data = r.body_mut().with_config().limit(64 << 20).read_to_vec();
        let data = data.map_err(|e| t!("reading from {}: {}", host, e))?;
        let value: Option<Value> = serde_json::from_slice(&data).ok();
        match status {
            200..=299 => value.ok_or_else(|| t!("{} sent something unexpected", host)),
            401 | 403 => Err(t!("{} does not accept the key or password", host)),
            // the address of a proxy, or a missing path such as /prowlarr
            300..=399 => Err(t!("{} leads to another address; enter the right one", host)),
            _ => Err(match value.as_ref().and_then(|v| v["message"].as_str()) {
                Some(m) => t!("{} says: {}", host, m.chars().take(200).collect::<String>()),
                None => t!("{} answered with error {}", host, status),
            }),
        }
    }

    fn known(&self) -> Outcome<Known> {
        let list = |v: Value| v.as_array().cloned().unwrap_or_default();
        let on = |v: &Value| v["enable"] == true;
        let indexers = list(self.call("indexer", None)?);
        let clients = list(self.call("downloadclient", None)?);
        let client = |v: &Value| Client {
            id: v["id"].as_i64().unwrap_or(0),
            name: v["name"].as_str().unwrap_or_default().to_owned(),
            category: v["fields"]
                .as_array()
                .and_then(|f| f.iter().find(|f| f["name"] == "category"))
                .and_then(|f| f["value"].as_str())
                .unwrap_or_default()
                .to_owned(),
        };
        Ok(Known {
            indexers: indexers.iter().filter(|v| on(v)).count(),
            clients: clients.iter().filter(|v| on(v)).map(client).collect(),
        })
    }

    fn search(&self, words: &str) -> Outcome<Vec<Release>> {
        let mut q = form_urlencoded::Serializer::new(String::new());
        q.append_pair("query", words).append_pair("type", "search");
        for c in &self.config.categories {
            q.append_pair("categories", &c.to_string());
        }
        let all = self.call(&format!("search?{}", q.finish()), None)?;
        let all = all.as_array().cloned().unwrap_or_default();
        // one that cannot be read is no reason to miss the others
        let read = |v| serde_json::from_value::<Release>(v).ok();
        Ok(all.into_iter().filter_map(read).collect())
    }

    fn take(&self, r: &Release) -> Outcome {
        let mut body = json!({"guid": r.guid, "indexerId": r.indexer_id});
        if self.config.client > 0 {
            body["downloadClientId"] = self.config.client.into();
        }
        self.call("search", Some(&body)).map(drop)
    }
}

/// Searches and takes the best one.
fn fulfil(config: &Prowlarr, wish: &Wish) -> Outcome<State> {
    let caller = Caller::new(config, PATIENCE);
    let mut seen = 0;
    for (words, name) in wish.searches() {
        let all = caller.search(&words)?;
        seen += all.len();
        if let Some(r) = config.choose(&all, &wish.artist, name) {
            caller.take(r)?;
            return Ok(State::Sent(r.title.clone(), r.indexer.clone()));
        }
    }
    Ok(State::Nothing(seen))
}

fn work(app: &App, id: u64, wish: &Wish, language: Option<&'static Language>) {
    // one after the other: indexers count how often they are asked
    let _turn = lock(&app.prowlarr_turn);
    let began = Instant::now();
    let state = i18n::within(language, || {
        fulfil(&app.view().config.prowlarr, wish).unwrap_or_else(State::Failed)
    });
    let problem = match &state {
        State::Failed(e) => Some(e.clone()),
        _ => None,
    };
    if let Some(o) = lock(&app.prowlarr).orders.iter_mut().find(|o| o.id == id) {
        o.state = state;
    }
    app.ended(
        text!("Search with Prowlarr"),
        "/prowlarr#orders",
        began,
        problem,
    );
}

/// What was last asked for about this, if at all.
pub fn state_of(app: &App, wish: &Wish) -> Option<Order> {
    let now = lock(&app.prowlarr);
    now.orders.iter().find(|o| o.wish == *wish).cloned()
}

/// An icon was pressed.
pub(super) async fn get(
    axum::extract::State(app): axum::extract::State<Arc<App>>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let form = fields(&body);
    let script = headers
        .get(header::ACCEPT)
        .is_some_and(|a| a.as_bytes().starts_with(b"application/json"));
    blocking(move || {
        let bad = |e: &str| {
            let page = ui::message(t!("That did not work"), e);
            Ok((StatusCode::BAD_REQUEST, html(page)).into_response())
        };
        if !app.fresh_view()?.config.prowlarr.on() {
            return bad(t!("Prowlarr is not set up yet."));
        }
        let text = |name: &str| field(&form, name).unwrap_or_default().trim().to_owned();
        let wish = Wish {
            artist: text("artist"),
            title: text("title"),
            album: text("album"),
        };
        if let Err(e) = wish.check() {
            return bad(&e);
        }
        let id = {
            let mut now = lock(&app.prowlarr);
            let busy = |o: &&Order| o.state == State::Searching;
            if let Some(o) = now.orders.iter().filter(busy).find(|o| o.wish == wish) {
                o.id // pressed twice
            } else if now.orders.iter().filter(busy).count() >= WAITING {
                return bad(t!("There are too many searches already. Wait a little."));
            } else {
                now.last += 1;
                let id = now.last;
                now.orders.retain(|o| o.wish != wish);
                now.orders.insert(
                    0,
                    Order {
                        id,
                        wish: wish.clone(),
                        state: State::Searching,
                    },
                );
                now.orders.truncate(KEEP);
                drop(now);
                let (app, language) = (app.clone(), i18n::current());
                std::thread::Builder::new()
                    .name("prowlarr".into())
                    .spawn(move || work(&app, id, &wish, language))?;
                id
            }
        };
        match script {
            true => {
                Ok(super::json(&json!({ "id": id })).unwrap_or_else(IntoResponse::into_response))
            }
            false => Ok(Redirect::to("/prowlarr#orders").into_response()),
        }
    })
    .await
}

#[derive(Deserialize)]
pub struct Ask {
    id: u64,
}

/// For the script, until the search has ended.
pub(super) async fn state(
    axum::extract::State(app): axum::extract::State<Arc<App>>,
    Query(q): Query<Ask>,
) -> Reply {
    let order = lock(&app.prowlarr)
        .orders
        .iter()
        .find(|o| o.id == q.id)
        .cloned();
    match order {
        Some(o) => json(&json!({
            "done": o.state != State::Searching,
            "good": matches!(o.state, State::Sent(..)),
            "text": ui::prowlarr::said(&o.state),
        })),
        None => Ok(StatusCode::NOT_FOUND.into_response()),
    }
}

fn show(app: &App, view: &View, error: Option<&str>) -> Result<Response> {
    let c = &view.config.prowlarr;
    // the page is about whether everything is ready, so it looks once
    if c.on() && lock(&app.prowlarr).reached.is_none() {
        let known = Caller::new(c, SHORT).known();
        lock(&app.prowlarr).reached = Some(known);
    }
    let now = lock(&app.prowlarr);
    let page = html(ui::prowlarr::page(app, view, &now, error));
    Ok(match error {
        Some(_) => (StatusCode::BAD_REQUEST, page).into_response(),
        None => page,
    })
}

pub(super) async fn page(axum::extract::State(app): axum::extract::State<Arc<App>>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        show(&app, &view, None)
    })
    .await
}

fn typed(form: &[(String, String)], old: &Prowlarr, login: bool) -> Outcome<Prowlarr> {
    let get = |name: &str| field(form, name).unwrap_or_default().trim().to_owned();
    let url = get("url").trim_end_matches('/').to_owned();
    let key = match get("key") {
        _ if field(form, "forget").is_some() => String::new(),
        k if k.is_empty() && !url.is_empty() => {
            programs::saved_key(&old.key, &old.url, &url, login)?
        }
        k => k,
    };
    let new = Prowlarr {
        key,
        page: get("page").trim_end_matches('/').to_owned(),
        url,
        ..old.clone()
    };
    new.check()?;
    if new.on() && new.key.is_empty() {
        return Err(t!("the key is missing; it is in Prowlarr under Settings → General").into());
    }
    Ok(new)
}

pub(super) async fn save(
    axum::extract::State(app): axum::extract::State<Arc<App>>,
    body: Bytes,
) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let view = app.fresh_view()?;
        let old = &view.config.prowlarr;
        match field(&form, "action") {
            Some("server") => {
                let new = match typed(&form, old, app.login.needed()) {
                    Ok(n) => n,
                    Err(e) => return show(&app, &view, Some(&e)),
                };
                let known = match new.on() {
                    true => match Caller::new(&new, SHORT).known() {
                        Ok(k) => Some(Ok(k)),
                        Err(e) => return show(&app, &view, Some(&e)),
                    },
                    false => None,
                };
                app.change_config(|c| c.prowlarr = new.clone())?;
                lock(&app.prowlarr).reached = known;
            }
            Some("choice") => {
                let number = |name: &str| field(&form, name).and_then(|n| n.trim().parse().ok());
                let prefer = match field(&form, "prefer") {
                    Some("flac") => Prefer::Flac,
                    Some("mp3") => Prefer::Mp3,
                    _ => Prefer::Any,
                };
                let client = number("client").unwrap_or(0);
                let max = number("max_mb").unwrap_or(0).clamp(0, 1_000_000) as u32;
                app.change_config(|c| {
                    c.prowlarr.client = client.max(0);
                    c.prowlarr.prefer = prefer;
                    c.prowlarr.max_mb = max;
                })?;
            }
            Some("look") => lock(&app.prowlarr).reached = None,
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(Redirect::to("/prowlarr").into_response())
    })
    .await
}
