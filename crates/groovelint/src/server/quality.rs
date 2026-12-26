//! Checks the quality of files in the background, and shows what was found.

use super::analysis::Job;
use super::duplicates::together;
use super::*;
use crate::online::Progress;
use groovelint_core::db::File;
use groovelint_core::quality::{self, can_check, Checked, Finding, Quality};
use groovelint_core::{t, text};

pub const ROWS: usize = 100;

/// Which findings a list is about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Which {
    #[default]
    Damaged,
    Fake,
    Perhaps,
    Inflated,
    Low,
    HighRate,
}

impl Which {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Damaged, "damaged"),
        (Self::Fake, "fake"),
        (Self::Perhaps, "perhaps"),
        (Self::Inflated, "inflated"),
        (Self::Low, "low"),
        (Self::HighRate, "high_rate"),
    ];

    pub fn id(self) -> &'static str {
        let found = Self::ALL.iter().find(|(w, _)| *w == self);
        found.map_or("", |w| w.1)
    }

    fn of(f: Finding) -> Self {
        match f {
            f if f.is_damage() => Self::Damaged,
            Finding::Fake(_) => Self::Fake,
            Finding::PerhapsFake(_) => Self::Perhaps,
            Finding::Inflated(_) => Self::Inflated,
            Finding::NoHighRate => Self::HighRate,
            _ => Self::Low,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Place {
    show: Which,
    page: usize,
}

pub struct Row {
    pub library: i64,
    pub file: File,
    pub checked: Option<Checked>,
    pub findings: Vec<Finding>,
}

pub struct Shown {
    pub which: Which,
    pub page: usize,
    /// Of each kind, in the order of `Which::ALL`.
    pub counts: Vec<usize>,
    pub heard: usize,
    pub total: usize,
    pub fine: usize,
    pub rows: Vec<Row>,
    pub job: Job,
}

fn all_files(app: &App) -> Result<Vec<(i64, File)>> {
    let db = lock(&app.db);
    let mut out = Vec::new();
    for l in &app.libraries {
        out.extend(db.files(l.id)?.into_iter().map(|f| (l.id, f)));
    }
    Ok(out)
}

fn checkable(f: &File) -> bool {
    f.uid != 0 && can_check(&f.path)
}

pub(super) async fn page(State(app): State<Arc<App>>, Query(q): Query<Place>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let files = all_files(&app)?;
        let (mut checked, fine) = {
            let db = lock(&app.db);
            (db.checked()?, db.fine()?)
        };
        let (mut heard, mut total) = (0, 0);
        let mut counts = vec![0; Which::ALL.len()];
        let mut rows = Vec::new();
        for (library, file) in files {
            let known = checked.remove(&file.uid).filter(|c| c.fits(&file));
            if checkable(&file) {
                total += 1;
                heard += usize::from(known.is_some());
            }
            if fine.contains(&file.uid) {
                continue;
            }
            let findings = quality::findings(&file, known.as_ref(), &view.config.quality);
            for (n, (w, _)) in counts.iter_mut().zip(Which::ALL) {
                *n += usize::from(findings.iter().any(|f| Which::of(*f) == w));
            }
            if findings.iter().any(|f| Which::of(*f) == q.show) {
                rows.push(Row {
                    library,
                    file,
                    checked: known,
                    findings,
                });
            }
        }
        let page = q.page.min(1 << 32);
        let shown = Shown {
            which: q.show,
            page,
            counts,
            heard,
            total,
            fine: fine.len(),
            rows: rows.into_iter().skip(page * ROWS).take(ROWS).collect(),
            job: lock(&app.quality).clone(),
        };
        Ok(html(ui::quality::page(&app, &view, &shown)))
    })
    .await
}

pub(super) async fn act(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let show = field(&form, "show").unwrap_or_default();
        let which = Which::ALL.iter().find(|(_, n)| *n == show);
        let back = ui::quality::url(which.map_or(Which::Damaged, |w| w.0), 0);
        match field(&form, "action").unwrap_or_default() {
            "stop" => lock(&app.quality).progress.stop = true,
            "check" => start(&app)?,
            "fine" => {
                let chosen = form.iter().filter(|(n, _)| n == "f");
                let chosen: Vec<i64> = chosen.filter_map(|(_, v)| v.parse().ok()).collect();
                lock(&app.db).set_fine(&chosen)?;
                app.rebuild()?;
            }
            "forget" => {
                lock(&app.db).forget_fine()?;
                app.rebuild()?;
            }
            "settings" => {
                let least = field(&form, "min_bitrate").and_then(|n| n.trim().parse().ok());
                let new = Quality {
                    automatic: field(&form, "automatic").is_some(),
                    min_bitrate: least.unwrap_or(0),
                };
                if let Err(e) = new.check() {
                    let page = html(ui::message(t!("Not saved."), &e));
                    return Ok((StatusCode::BAD_REQUEST, page).into_response());
                }
                app.change_config(|c| c.quality = new.clone())?;
            }
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(Redirect::to(&back).into_response())
    })
    .await
}

/// New files, if that is wanted.
pub(super) fn after_scan(app: &Arc<App>) {
    let config = &app.view().config;
    if config.has(Feature::Quality) && config.quality.automatic {
        if let Err(e) = start(app) {
            eprintln!("groovelint: quality: {}", visible(&format!("{e:#}")));
        }
    }
}

/// Ends the job, also after a panic, or nobody could ever start it again.
struct Running<'a>(&'a App, Instant);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let p = {
            let mut job = lock(&self.0.quality);
            job.progress.running = false;
            job.progress.clone()
        };
        eprintln!(
            "groovelint: quality: checked {} of {} files",
            p.done, p.total
        );
        self.0
            .ended(text!("Check quality"), "/quality", self.1, p.error);
    }
}

fn start(app: &Arc<App>) -> Result<()> {
    {
        let mut job = lock(&app.quality);
        if job.progress.running {
            return Ok(());
        }
        *job = Job {
            progress: Progress {
                running: true,
                ..Progress::default()
            },
            since: Some(Instant::now()),
        };
    }
    let (worker, language) = (app.clone(), i18n::current());
    let started = std::thread::Builder::new()
        .name("quality".into())
        .spawn(move || {
            i18n::set(language);
            let running = Running(&worker, Instant::now());
            if let Err(e) = work(&worker) {
                lock(&worker.quality).progress.error = Some(format!("{e:#}"));
            }
            drop(running);
        });
    if let Err(e) = started {
        lock(&app.quality).progress.running = false;
        return Err(e.into());
    }
    Ok(())
}

fn work(app: &App) -> Result<()> {
    // looking for BPM checks the quality on the way, so there may be nothing left after it
    while lock(&app.analysis).progress.running {
        if lock(&app.quality).progress.stop {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let config = app.view().config.clone();
    let files = all_files(app)?;
    let (checked, heard) = {
        let db = lock(&app.db);
        (db.checked()?, db.heard()?)
    };
    // and the other way round
    let listen = config.has(Feature::Analysis) && config.analysis.wants_anything();
    let mut open = Vec::new();
    for (lib, f) in &files {
        let known = checked.get(&f.uid).is_some_and(|c| c.fits(f));
        let root = app.libraries.iter().find(|l| l.id == *lib);
        if let (true, false, Some(l)) = (checkable(f), known, root) {
            // without readable tags, nobody knows the length, but the sound can be fine
            let length = f.track.as_ref().map_or(0, |t| t.duration_ms);
            let new = listen && f.track.is_ok() && !heard.contains_key(&f.uid);
            open.push((l.path.join(&f.path), f.uid, (length, f.size), new));
        }
    }
    {
        let mut job = lock(&app.quality);
        job.progress.total = open.len();
        job.since = Some(Instant::now());
    }
    together(&app.quality, &open, |(path, uid, about, listen)| {
        let (checked, heard) = quality::check(path, *about, *listen);
        // moved or deleted meanwhile: the next scan knows more
        if path.exists() {
            let db = lock(&app.db);
            db.remember_checked(*uid, &checked)?;
            if let Some(h) = heard {
                db.remember_heard(*uid, about.0, &h)?;
            }
        }
        Ok(1)
    });
    // damaged files are on the list of problems, too
    app.rebuild()
}
