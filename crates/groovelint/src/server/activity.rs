//! What runs in the background, what waits, and what has ended lately.

use super::{blocking, fields, html, lock, App, Reply, Task};
use crate::backup;
use crate::online::{Progress, Service};
use crate::ui::activity::{self as ui, Job, Next};
use crate::ui::scan_text;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use groovelint_core::config::Feature;
use groovelint_core::i18n::{self, Language, Text};
use groovelint_core::{t, text};
use serde::Deserialize;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How many ended jobs are kept, only in memory.
const KEEP: usize = 20;

#[derive(Clone)]
pub struct Ended {
    pub title: Text,
    /// Where to see more.
    pub link: String,
    pub at: Instant,
    pub took: Duration,
    pub problem: Option<String>,
}

impl App {
    pub(super) fn ended(&self, title: Text, link: &str, began: Instant, problem: Option<String>) {
        let mut all = lock(&self.ended);
        all.push_front(Ended {
            title,
            link: link.to_owned(),
            at: Instant::now(),
            took: began.elapsed(),
            problem,
        });
        all.truncate(KEEP);
    }

    /// How many jobs run or wait, for the menu.
    pub fn busy(&self) -> usize {
        // one after the other: no lock may be held while waiting for the next one
        fn is<T>(m: &Mutex<T>, running: fn(&T) -> bool) -> bool {
            let state = lock(m);
            running(&state)
        }
        let online = &self.online;
        let running = [
            is(&self.scan, |s| s.running),
            is(&self.backups, |b| b.running),
            is(&self.exports, |e| e.running.is_some()),
            is(&online.progress, |p| p.running),
            is(&online.refresh, |p| p.running),
            is(&online.covers_job, |j| j.progress.running),
            is(&online.match_job, |p| p.running),
            is(&online.sound_job, |j| j.progress.running),
            is(&self.analysis, |j| j.progress.running),
            is(&self.duplicates, |j| j.progress.running),
            is(&self.quality, |j| j.progress.running),
            is(&self.inbox, |i| i.asking.is_some()),
        ];
        let waiting = lock(&self.queue).len();
        running.into_iter().filter(|r| *r).count() + waiting
    }
}

/// As the page is asked for by its own script.
#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Part {
    part: String,
}

pub(super) async fn page(State(app): State<Arc<App>>, Query(q): Query<Part>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let running = running(&app);
        let mut waiting = Vec::new();
        let queue = lock(&app.queue).clone();
        for task in queue {
            waiting.push(waits(&app, task)?);
        }
        let ended: Vec<Ended> = lock(&app.ended).iter().cloned().collect();
        let list = ui::list(&running, &waiting, &coming(&app), &ended);
        Ok(html(match q.part.is_empty() {
            true => ui::page(&app, &view, &list),
            false => list,
        }))
    })
    .await
}

fn title(app: &App, run: i64) -> anyhow::Result<String> {
    let run = lock(&app.db).run(run)?;
    Ok(run.map_or_else(String::new, |r| r.title))
}

fn waits(app: &App, task: Task) -> anyhow::Result<Job> {
    let (title, link, drop) = match task {
        Task::Scan => (
            t!("Scan").to_owned(),
            "/".to_owned(),
            Some("scan".to_owned()),
        ),
        Task::Apply(run) => (
            title(app, run)?,
            format!("/changes/{run}"),
            Some(run.to_string()),
        ),
        Task::Undo(run, _) => (
            t!("Undo: {}", title(app, run)?),
            format!("/changes/{run}"),
            Some(run.to_string()),
        ),
        Task::Lists => (
            t!("Write smart playlists").to_owned(),
            "/playlists".to_owned(),
            None,
        ),
        Task::Tidy => (
            t!("Tidy up the database").to_owned(),
            "/database".to_owned(),
            None,
        ),
    };
    Ok(Job {
        title,
        link,
        stop: drop.map(|what| ("/activity", what)),
        ..Job::default()
    })
}

fn running(app: &App) -> Vec<Job> {
    let mut out = Vec::new();
    let scan = lock(&app.scan).clone();
    if scan.running {
        let run = scan.run;
        out.push(Job {
            title: match run {
                Some(run) => title(app, run).unwrap_or_default(),
                None if scan.activity == "Tidying up" => t!("Tidy up the database").to_owned(),
                None if scan.activity == "Reading" => t!("Scan").to_owned(),
                None => t!("Write smart playlists").to_owned(),
            },
            text: scan_text(&scan),
            link: run.map_or("/".to_owned(), |r| format!("/changes/{r}")),
            done: scan.done,
            total: scan.total,
            stop: None,
        });
    }
    if lock(&app.backups).running {
        out.push(Job {
            title: t!("Backup").to_owned(),
            link: "/backup".to_owned(),
            ..Job::default()
        });
    }
    {
        let exports = lock(&app.exports);
        if let (Some(name), Some(text)) = (&exports.running, exports.text()) {
            let (done, total) = exports.progress();
            out.push(Job {
                title: t!("Export {}", name),
                text,
                link: "/export#copies".to_owned(),
                done,
                total,
                stop: Some(("/export/stop", String::new())),
            });
        }
    }
    let asking = lock(&app.inbox).asking;
    if let Some((done, total)) = asking {
        out.push(Job {
            title: t!("Ask MusicBrainz about new albums").to_owned(),
            text: t!("{} of {}", done, total),
            link: "/inbox".to_owned(),
            done,
            total,
            stop: None,
        });
    }
    let online = &app.online;
    let covers = lock(&online.covers_job).progress.clone();
    let sound = lock(&online.sound_job).progress.clone();
    let countries = lock(&online.progress).clone();
    let refresh = lock(&online.refresh).clone();
    let analysis = lock(&app.analysis).progress.clone();
    let duplicates = lock(&app.duplicates).progress.clone();
    let quality = lock(&app.quality).progress.clone();
    let compare = lock(&online.match_job).clone();
    for (p, title, link, stop) in [
        (
            covers,
            t!("Find covers online"),
            "/covers",
            "/covers/online",
        ),
        (
            compare,
            t!("Compare albums with MusicBrainz"),
            "/match",
            "/match",
        ),
        (sound, t!("Recognize by sound"), "/match", "/sound"),
        (analysis, t!("Find BPM and key"), "/analysis", "/analysis"),
        (quality, t!("Check quality"), "/quality", "/quality"),
        (
            duplicates,
            t!("Find duplicates"),
            "/duplicates",
            "/duplicates",
        ),
        (
            countries,
            t!("Look up where artists come from"),
            "/library/countries",
            "/library/countries",
        ),
        (
            refresh,
            t!("Refresh information from the internet"),
            "/settings#online",
            "/library/refresh",
        ),
    ] {
        if p.running {
            out.push(Job {
                title: title.to_owned(),
                text: match p.stop {
                    true => t!("Stopping").to_owned(),
                    false => t!("{} of {}", p.done, p.total),
                },
                link: link.to_owned(),
                done: p.done,
                total: p.total,
                stop: (!p.stop).then(|| (stop, "stop".to_owned())),
            });
        }
    }
    out
}

/// What happens by itself, and when.
fn coming(app: &App) -> Vec<Next> {
    let mut out = Vec::new();
    let pause = app.pause;
    if !pause.is_zero() {
        let last = lock(&app.scan).finished;
        if let Some(last) = last {
            let minutes = pause.saturating_sub(last.elapsed()).as_secs().div_ceil(60);
            out.push(Next {
                title: t!("Scan"),
                text: match minutes {
                    0..=119 => t!("in {} min", minutes),
                    _ => t!("in {} h", minutes / 60),
                },
            });
        }
    }
    let next = lock(&app.inbox).next;
    if let Some(next) = next {
        let wait = next.saturating_duration_since(Instant::now());
        out.push(Next {
            title: t!("Inbox"),
            text: t!("in {} min", wait.as_secs().div_ceil(60)),
        });
    }
    let config = &app.view().config;
    if config.has(Feature::Backup) {
        if let Some(next) = backup::next(&config.backup, &backup::now()) {
            out.push(Next {
                title: t!("Backup"),
                text: next.strftime("%Y-%m-%d %H:%M").to_string(),
            });
        }
    }
    out
}

/// Takes something out of the queue that has not begun.
pub(super) async fn drop(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let form = fields(&body);
    let what = super::field(&form, "action").unwrap_or_default();
    let run: Option<i64> = what.parse().ok();
    let mut queue = lock(&app.queue);
    let at = queue.iter().position(|t| match t {
        Task::Scan => what == "scan",
        Task::Apply(r) | Task::Undo(r, _) => run == Some(*r),
        Task::Lists | Task::Tidy => false,
    });
    if let Some(at) = at {
        match queue.remove(at) {
            Task::Scan => app.scan_queued.store(false, Ordering::SeqCst),
            Task::Apply(run) | Task::Undo(run, _) => app.no_longer_pending(run),
            Task::Lists | Task::Tidy => {}
        }
    }
    Redirect::to("/activity").into_response()
}

/// What a task is called once it has ended, and where to see more.
pub(super) fn about(app: &App, task: Task) -> (Text, String) {
    let name = |run| title(app, run).unwrap_or_default();
    match task {
        Task::Scan => (text!("Scan"), "/".to_owned()),
        Task::Apply(run) => (text!("{}", name(run)), format!("/changes/{run}")),
        Task::Undo(run, _) => (text!("Undo: {}", name(run)), format!("/changes/{run}")),
        Task::Lists => (text!("Write smart playlists"), "/playlists".to_owned()),
        Task::Tidy => (text!("Tidy up the database"), "/database".to_owned()),
    }
}

/// A job of the online module. It ends with this guard, also after a panic, or nobody
/// could ever start it again.
pub(super) struct Background<'a> {
    app: &'a App,
    title: Text,
    link: &'static str,
    began: Instant,
    /// Marks it as ended and says how it went.
    end: fn(&Service) -> Progress,
}

impl<'a> Background<'a> {
    /// `language`: of the one who started it.
    pub(super) fn begin(
        app: &'a App,
        language: Option<&'static Language>,
        (title, link): (Text, &'static str),
        end: fn(&Service) -> Progress,
    ) -> Self {
        i18n::set(language);
        Self {
            app,
            title,
            link,
            began: Instant::now(),
            end,
        }
    }
}

impl Drop for Background<'_> {
    fn drop(&mut self) {
        let p = (self.end)(&self.app.online);
        self.app
            .ended(self.title.clone(), self.link, self.began, p.error);
    }
}

pub(super) fn stopped(progress: &Mutex<Progress>) -> Progress {
    let mut p = lock(progress);
    p.running = false;
    p.clone()
}
