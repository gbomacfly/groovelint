//! Messages about what happens while nobody is looking.

use super::*;
use crate::online::client::host;
use groovelint_core::db::File;
use groovelint_core::is_audio;
use groovelint_core::journal::{Status, Values};
use groovelint_core::notify::{Event, Kind, Notify, Target};
use std::collections::{HashMap, HashSet};

/// Lines per event in a message.
const LINES: usize = 10;
/// What is remembered of an event for one message.
const MOST: usize = 1_000;
/// When a message that did not arrive is sent again.
const AGAIN: [u64; 3] = [60, 10 * 60, 60 * 60];
const PATIENCE: Duration = Duration::from_secs(30);
const AGENT: &str = concat!("groovelint/", env!("CARGO_PKG_VERSION"));

/// Something that has happened, one line for each file or problem.
pub(super) struct News {
    pub event: Event,
    pub lines: Vec<String>,
}

/// How the last message to each target went.
pub type Results = HashMap<String, (Instant, std::result::Result<(), String>)>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Message {
    title: String,
    text: String,
    link: String,
    /// In the words of Apprise.
    mood: &'static str,
    events: Vec<(Event, usize, Vec<String>)>,
}

struct Letter {
    target: String,
    message: Message,
    tries: usize,
    at: Instant,
}

impl App {
    pub(super) fn tell(&self, event: Event, lines: Vec<String>) {
        if !lines.is_empty() {
            let _ = self.news.send(News { event, lines });
        }
    }

    /// After a run that groovelint has started itself.
    pub(super) fn tell_about(&self, db: &Db, run: i64, errors: &[String]) -> Result<()> {
        if !lock(&self.automatic).remove(&run) {
            return Ok(());
        }
        let config = self.view().config.clone();
        let aside = |p: &Path| {
            let mut unclear = config.inbox.iter().map(|i| i.unclear.as_str());
            unclear.any(|u| !u.is_empty() && p.starts_with(u))
        };
        let mut sorted = Vec::new();
        let mut failed = errors.to_vec();
        for c in db.changes_with(run, &[Status::Done, Status::Failed])? {
            let from = c.plan.path.to_string_lossy().into_owned();
            match (&c.status, &c.plan.after) {
                (Status::Failed, _) => {
                    failed.push(format!("{from}: {}", c.message.unwrap_or_default()));
                }
                (_, Values::Place { place, .. }) => {
                    let to = Path::new(place);
                    if is_audio(to) && !aside(to) {
                        sorted.push(place.clone());
                    }
                }
                _ => {}
            }
        }
        self.tell(Event::Sorted, sorted);
        self.tell(Event::Problem, failed);
        Ok(())
    }

    pub(super) fn tell_unclear(&self, files: &[(&File, &str)]) {
        let line = |(f, why): &(&File, &str)| format!("{}: {why}", f.path.to_string_lossy());
        self.tell(Event::Unclear, files.iter().map(line).collect());
    }
}

pub(super) fn work(app: &App, queue: &mpsc::Receiver<News>) {
    // in the order of the events; everything since the last message
    let mut news: BTreeMap<Event, (usize, Vec<String>)> = BTreeMap::new();
    let mut due: Option<Instant> = None;
    let mut letters: Vec<Letter> = Vec::new();
    loop {
        let next = letters.iter().map(|l| l.at).chain(due).min();
        let got = match next {
            Some(t) => queue.recv_timeout(t.saturating_duration_since(Instant::now())),
            None => queue.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let config = app.view().config.notify.clone();
        i18n::set(config.language().or(*lock(&app.language)));
        match got {
            Ok(n) => {
                if config.target.iter().any(|t| t.events.contains(&n.event)) {
                    let all = news.entry(n.event).or_default();
                    all.0 += n.lines.len();
                    let free = MOST.saturating_sub(all.1.len());
                    all.1.extend(n.lines.into_iter().take(free));
                    let wait = Duration::from_secs(u64::from(config.bundle_minutes) * 60);
                    due.get_or_insert(Instant::now() + wait);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        if due.is_some_and(|t| t <= now) {
            due = None;
            let news = std::mem::take(&mut news);
            for target in &config.target {
                letters.extend(write(&config, target, &news).map(|message| Letter {
                    target: target.name.clone(),
                    message,
                    tries: 0,
                    at: now,
                }));
            }
        }
        letters.retain_mut(|l| {
            if l.at > Instant::now() {
                return true;
            }
            // it may have been changed or removed meanwhile
            let Some(target) = config.target.iter().find(|t| t.name == l.target) else {
                return false;
            };
            let result = send(target, &l.message);
            if let Err(e) = &result {
                eprintln!(
                    "groovelint: notification to {}: {}",
                    visible(&l.target),
                    visible(&e.why)
                );
            }
            let again = result.as_ref().is_err_and(|e| e.again);
            let again = again.then(|| AGAIN.get(l.tries)).flatten();
            let result = result.map_err(|e| e.why);
            lock(&app.told).insert(l.target.clone(), (Instant::now(), result));
            if let Some(wait) = again {
                l.tries += 1;
                l.at = Instant::now() + Duration::from_secs(*wait);
            }
            again.is_some()
        });
    }
}

/// `None` if there is nothing for this target.
fn write(
    config: &Notify,
    target: &Target,
    news: &BTreeMap<Event, (usize, Vec<String>)>,
) -> Option<Message> {
    let mine: Vec<_> = news
        .iter()
        .filter(|(e, _)| target.events.contains(e))
        .collect();
    let (first, _) = mine.first()?;
    let short = |e: Event, n: usize| match e {
        Event::Sorted => t!("{} file sorted|{} files sorted", n),
        Event::Unclear => t!("{} file unclear|{} files unclear", n),
        Event::Problem => t!("{} problem|{} problems", n),
        Event::BackupFailed => t!("backup failed").to_owned(),
    };
    let parts: Vec<String> = mine.iter().map(|(e, (n, _))| short(**e, *n)).collect();
    let has = |e: Event| mine.iter().any(|(m, _)| **m == e);
    let mut text = Vec::new();
    for (e, (n, lines)) in &mine {
        // with only one event, the title says it already
        if mine.len() > 1 {
            text.push(format!("{}:", short(**e, *n)));
        }
        text.extend(
            lines
                .iter()
                .take(LINES)
                .map(|l| format!("- {}", visible(l))),
        );
        if *n > LINES {
            text.push(t!("… and {} more", n - LINES));
        }
    }
    let page = match (mine.len(), first) {
        (1, Event::Sorted) => "changes",
        (1, Event::Unclear) => "inbox",
        (1, Event::BackupFailed) => "backup",
        _ => "activity",
    };
    let address = config.address.trim_end_matches('/');
    let link = match address {
        "" => String::new(),
        a => format!("{a}/{page}"),
    };
    if !link.is_empty() {
        text.push(link.clone());
    }
    Some(Message {
        title: format!("groovelint: {}", parts.join(", ")),
        text: text.join("\n"),
        link,
        mood: match () {
            () if has(Event::BackupFailed) || has(Event::Problem) => "failure",
            () if has(Event::Unclear) => "warning",
            () => "success",
        },
        events: mine
            .into_iter()
            .map(|(e, (n, lines))| (*e, *n, lines.clone()))
            .collect(),
    })
}

fn body(target: &Target, m: &Message) -> serde_json::Value {
    match target.kind {
        Kind::Apprise => {
            let mut v = serde_json::json!({
                "title": m.title,
                "body": m.text,
                "type": m.mood,
                "format": "text",
            });
            if !target.services.is_empty() {
                v["urls"] = target.services.join(",").into();
            }
            v
        }
        Kind::Webhook => {
            let events: Vec<_> = m
                .events
                .iter()
                .map(|(e, n, lines)| {
                    let lines = &lines[..lines.len().min(100)];
                    serde_json::json!({ "event": e.id(), "count": n, "lines": lines })
                })
                .collect();
            serde_json::json!({
                "title": m.title,
                "text": m.text,
                "type": m.mood,
                "link": m.link,
                "events": events,
            })
        }
    }
}

/// Why a message did not arrive.
struct Failure {
    why: String,
    /// Not if some of several services have it already.
    again: bool,
}

/// The address often holds a secret, so messages only name the server.
fn send(target: &Target, m: &Message) -> std::result::Result<(), Failure> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(PATIENCE))
        .user_agent(AGENT)
        // what is meant for one server should not go on to another
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    let agent: ureq::Agent = config.into();
    let host = server(&target.url);
    let answer = agent
        .post(&target.url)
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .send(body(target, m).to_string());
    let status = match answer {
        Ok(r) => r.status().as_u16(),
        Err(e) => {
            let e = e.to_string().replace(&target.url, host);
            let why = t!("{} cannot be reached: {}", host, e);
            return Err(Failure { why, again: true });
        }
    };
    let (why, again) = match (target.kind, status) {
        // 204 says the same in older versions
        (Kind::Apprise, 204 | 400 | 404) => (
            t!("Apprise knows no services for this address").to_owned(),
            true,
        ),
        (Kind::Apprise, 424) => (
            t!("Apprise could not reach at least one of its services").to_owned(),
            target.services.len() == 1,
        ),
        (_, 200..=299) => return Ok(()),
        _ => (t!("{} answered with error {}", host, status), true),
    };
    Err(Failure { why, again })
}

/// Of an address, without a user and a password.
pub fn server(url: &str) -> &str {
    let host = host(url);
    host.rsplit('@').next().unwrap_or(host)
}

pub(super) async fn page(State(app): State<Arc<App>>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let results = lock(&app.told).clone();
        Ok(html(ui::notify::page(&app, &view, &results, None)))
    })
    .await
}

/// `old`: what is saved already, for the fields that are never shown.
fn typed(form: &[(String, String)], old: Option<&Target>) -> Target {
    let get = |name: &str| field(form, name).unwrap_or_default().trim().to_owned();
    let kind = match get("kind").as_str() {
        "webhook" => Kind::Webhook,
        _ => Kind::Apprise,
    };
    let url = match (get("url"), old) {
        (u, Some(o)) if u.is_empty() => o.url.clone(),
        (u, _) => u,
    };
    let lines = get("services");
    let lines = lines.lines().map(str::trim).filter(|l| !l.is_empty());
    let mut services: Vec<String> = lines.map(str::to_owned).collect();
    if let (true, false, Some(o)) = (services.is_empty(), form_has(form, "forget"), old) {
        services.clone_from(&o.services);
    }
    if kind == Kind::Webhook {
        services.clear();
    }
    let ticked = |e: &Event| form.iter().any(|(n, v)| n == "event" && v == e.id());
    Target {
        name: get("name"),
        kind,
        url,
        services,
        events: Event::ALL.into_iter().filter(ticked).collect(),
    }
}

fn form_has(form: &[(String, String)], name: &str) -> bool {
    field(form, name).is_some()
}

pub(super) async fn save(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let view = app.fresh_view()?;
        let old = field(&form, "old").unwrap_or_default().to_owned();
        let mut new = view.config.notify.clone();
        let at = new.target.iter().position(|t| t.name == old);
        match field(&form, "action").unwrap_or_default() {
            "general" => {
                let address = field(&form, "address").unwrap_or_default();
                address.trim().clone_into(&mut new.address);
                let minutes = field(&form, "bundle").and_then(|m| m.trim().parse().ok());
                new.bundle_minutes = minutes.unwrap_or(new.bundle_minutes).min(1440);
                let language = field(&form, "language").and_then(i18n::find);
                new.language = language.map_or_else(String::new, |l| l.code.clone());
            }
            "target" => {
                let target = typed(&form, at.map(|i| &new.target[i]));
                match at {
                    Some(i) => new.target[i] = target,
                    None => new.target.push(target),
                }
                // messages come without a visitor, so somebody has to say in which language
                if new.language.is_empty() {
                    let language = i18n::current().map(|l| l.code.clone());
                    new.language = language.unwrap_or_else(|| "en".to_owned());
                }
            }
            "remove" => new.target.retain(|t| t.name != old),
            "test" => {
                let Some(i) = at else {
                    return Ok(not_found(t!("There is no such target (any more).")));
                };
                return Ok(test(&app, &new, &new.target[i]));
            }
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        if let Err(e) = new.check() {
            let results = lock(&app.told).clone();
            let page = ui::notify::page(&app, &view, &results, Some(&e));
            return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
        }
        let names: HashSet<&str> = new.target.iter().map(|t| t.name.as_str()).collect();
        lock(&app.told).retain(|name, _| names.contains(name.as_str()));
        app.change_config(|c| c.notify = new.clone())?;
        Ok(Redirect::to("/notify").into_response())
    })
    .await
}

fn test(app: &App, config: &Notify, target: &Target) -> Response {
    let address = config.address.trim_end_matches('/').to_owned();
    let language = config.language().or(i18n::current());
    let message = i18n::within(language, || Message {
        title: t!("groovelint: a test").to_owned(),
        text: t!("If you can read this, notifications arrive.").to_owned(),
        link: address,
        mood: "info",
        events: Vec::new(),
    });
    let result = send(target, &message).map_err(|e| e.why);
    let page = match &result {
        Ok(()) => ui::notify::tested(&target.name, None),
        Err(e) => ui::notify::tested(&target.name, Some(e)),
    };
    lock(&app.told).insert(target.name.clone(), (Instant::now(), result));
    html(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_message_for_everything() {
        let mut news = BTreeMap::new();
        let files: Vec<String> = (0..12).map(|i| format!("a/{i}.mp3")).collect();
        news.insert(Event::Sorted, (12, files));
        news.insert(Event::Unclear, (1, vec!["b\u{1b}.mp3: no artist".into()]));
        let config = Notify {
            address: "http://nas:3230/".into(),
            ..Notify::default()
        };
        let mut target = Target {
            events: vec![Event::Sorted, Event::Unclear],
            services: vec!["a://b".into(), "c://d".into()],
            ..Target::default()
        };
        let m = write(&config, &target, &news).unwrap();
        assert_eq!(m.title, "groovelint: 12 files sorted, 1 file unclear");
        assert!(m.text.contains("… and 2 more") && !m.text.contains('\u{1b}'));
        assert!(m.text.ends_with("http://nas:3230/activity"));
        assert_eq!(m.mood, "warning");
        assert_eq!(body(&target, &m)["urls"], "a://b,c://d");
        target.kind = Kind::Webhook;
        assert_eq!(body(&target, &m)["events"][0]["count"], 12);
        target.events = vec![Event::Sorted];
        let m = write(&config, &target, &news).unwrap();
        assert!(m.text.ends_with("/changes") && m.mood == "success");
        target.events = vec![Event::Problem];
        assert!(write(&config, &target, &news).is_none());
    }
}
