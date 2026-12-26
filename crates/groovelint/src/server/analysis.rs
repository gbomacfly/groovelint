//! BPM and key: listens to files in the background, compares with the tags and makes
//! previews.

use super::files::store_plans;
use super::*;
use crate::online::Progress;
use groovelint_core::analysis::{self, Analysis, Tempo, View as Heard, Wish};
use groovelint_core::db::File;
use groovelint_core::listen::{listen, Notation};
use groovelint_core::quality;
use groovelint_core::sound::supported;
use groovelint_core::{t, text};
use std::sync::atomic::AtomicUsize;

pub const ROWS: usize = 100;

#[derive(Clone, Default)]
pub struct Job {
    pub progress: Progress,
    /// How long it has taken so far, to guess the rest.
    pub since: Option<Instant>,
}

impl Job {
    /// In seconds, once there is something to go by.
    pub fn left(&self) -> Option<u64> {
        let p = &self.progress;
        let took = self.since?.elapsed();
        let known = p.done >= 5 && took >= Duration::from_secs(5);
        known.then(|| {
            (took.as_secs_f64() / p.done as f64 * p.total.saturating_sub(p.done) as f64) as u64
        })
    }
}

/// What programs write into the tags themselves, or read best.
pub const PROGRAMS: [(&str, &str, bool, Notation); 7] = [
    ("traktor", "Traktor", true, Notation::OpenKey),
    ("rekordbox", "rekordbox", true, Notation::Musical),
    ("serato", "Serato", true, Notation::Musical),
    ("engine", "Engine DJ", true, Notation::Musical),
    ("mixxx", "Mixxx", true, Notation::Musical),
    ("camelot", "Mixed In Key (Camelot)", true, Notation::Camelot),
    ("music", "Apple Music", false, Notation::Musical),
];

/// Which files the page shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Which {
    #[default]
    New,
    Doubtful,
    Differ,
    Double,
    Unsteady,
    Notation,
    Problem,
    Open,
    All,
}

impl Which {
    pub const ALL: [(Self, &'static str); 9] = [
        (Self::New, "new"),
        (Self::Doubtful, "doubtful"),
        (Self::Differ, "differ"),
        (Self::Double, "double"),
        (Self::Unsteady, "unsteady"),
        (Self::Notation, "notation"),
        (Self::Problem, "problem"),
        (Self::Open, "open"),
        (Self::All, "all"),
    ];

    pub fn id(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(w, _)| *w == self)
            .map_or("", |w| w.1)
    }

    fn fits(self, f: &File, v: &Heard, config: &Analysis) -> bool {
        match self {
            Self::New => v.new_values(),
            Self::Doubtful => v.doubtful() && (v.bpm_missing || v.key_missing),
            Self::Differ => v.differs(),
            Self::Double => v.tempo == Some(Tempo::Double),
            Self::Unsteady => v.bpm.is_some() && !v.steady,
            Self::Notation => analysis::other_notation(f, config.notation).is_some(),
            Self::Problem => v.problem.is_some(),
            Self::Open => v.open && can_hear(f),
            Self::All => true,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Place {
    show: Which,
    lib: Option<i64>,
    folder: String,
    page: usize,
}

/// How the results compare with the tags that were there before.
#[derive(Default)]
pub struct Agreement {
    pub bpm: usize,
    pub bpm_same: usize,
    pub bpm_double: usize,
    pub key: usize,
    pub key_same: usize,
    pub key_related: usize,
}

pub struct Shown {
    pub which: Which,
    pub place: Option<(i64, String)>,
    pub page: usize,
    /// Of each kind, in the order of `Which::ALL`.
    pub counts: Vec<usize>,
    pub heard: usize,
    pub total: usize,
    pub agreement: Agreement,
    pub rows: Vec<(i64, File, Heard)>,
    pub job: Job,
    pub locked: bool,
}

fn can_hear(f: &File) -> bool {
    f.uid != 0 && f.track.is_ok() && supported(&f.path)
}

/// All files of the place with their results. The library's number comes first.
fn all_of(
    app: &App,
    place: &Option<(i64, String)>,
    config: &Analysis,
) -> Result<Vec<(i64, File, Heard)>> {
    let db = lock(&app.db);
    let known = db.heard()?;
    let mut out = Vec::new();
    for l in &app.libraries {
        let files = match place {
            Some((id, _)) if *id != l.id => continue,
            Some((_, folder)) if !folder.is_empty() => db.files_below(l.id, Path::new(folder))?,
            _ => db.files(l.id)?,
        };
        out.extend(files.into_iter().map(|f| {
            let view = Heard::of(&f, known.get(&f.uid), config);
            (l.id, f, view)
        }));
    }
    Ok(out)
}

fn place_of(app: &App, lib: Option<i64>, folder: &str) -> Option<(i64, String)> {
    let lib = lib.filter(|l| app.libraries.iter().any(|x| x.id == *l))?;
    Some((lib, folder.trim_matches('/').to_owned()))
}

pub(super) async fn page(State(app): State<Arc<App>>, Query(q): Query<Place>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let config = &view.config.analysis;
        let place = place_of(&app, q.lib, &q.folder);
        let all = all_of(&app, &place, config)?;
        let count = |w: Which| all.iter().filter(|(_, f, v)| w.fits(f, v, config)).count();
        let counts = Which::ALL.iter().map(|(w, _)| count(*w)).collect();
        let mut agreement = Agreement::default();
        for (_, _, v) in &all {
            if let Some(t) = v.tempo.filter(|_| v.bpm_sure) {
                agreement.bpm += 1;
                agreement.bpm_same += usize::from(t == Tempo::Same);
                agreement.bpm_double += usize::from(t == Tempo::Double);
            }
            if let Some((same, related)) = v.same_key.filter(|_| v.key_sure) {
                agreement.key += 1;
                agreement.key_same += usize::from(same);
                agreement.key_related += usize::from(related && !same);
            }
        }
        let total = all.iter().filter(|(_, f, _)| can_hear(f)).count();
        let heard = all
            .iter()
            .filter(|(_, f, v)| can_hear(f) && !v.open)
            .count();
        let locked = app.libraries.iter().any(|l| {
            let here = place.as_ref().is_none_or(|(id, _)| *id == l.id);
            here && !view.config.may_write(&l.path)
        });
        let fitting = all
            .into_iter()
            .filter(|(_, f, v)| q.show.fits(f, v, config));
        let page = q.page.min(1 << 32);
        let shown = Shown {
            which: q.show,
            place,
            page,
            counts,
            heard,
            total,
            agreement,
            rows: fitting.skip(page * ROWS).take(ROWS).collect(),
            job: lock(&app.analysis).clone(),
            locked,
        };
        Ok(html(ui::analysis::page(&app, &view, &shown)))
    })
    .await
}

pub(super) async fn act(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let action = field(&form, "action").unwrap_or_default().to_owned();
    if action == "plan" {
        if let Some(r) = still_changing(&app) {
            return Ok(r);
        }
    }
    blocking(move || {
        let lib = field(&form, "lib").and_then(|l| l.parse().ok());
        let place = place_of(&app, lib, field(&form, "folder").unwrap_or_default());
        let show = field(&form, "show").unwrap_or_default();
        let which = Which::ALL.iter().find(|(_, n)| *n == show);
        let which = which.map_or(Which::New, |w| w.0);
        let back = ui::analysis::url(which, place.as_ref(), 0);
        match action.as_str() {
            "stop" => lock(&app.analysis).progress.stop = true,
            "listen" => {
                let again = field(&form, "again").is_some();
                start(&app, place.as_ref(), again)?;
            }
            "settings" => {
                let new = settings(&form, &app.fresh_view()?.config.analysis);
                if let Err(e) = new.check() {
                    let page = html(ui::message(t!("Not saved."), &e));
                    return Ok((StatusCode::BAD_REQUEST, page).into_response());
                }
                app.change_config(|c| c.analysis = new.clone())?;
            }
            "plan" => return preview(&app, &form, place, which),
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(Redirect::to(&back).into_response())
    })
    .await
}

fn settings(form: &[(String, String)], old: &Analysis) -> Analysis {
    let on = |name: &str| field(form, name).is_some();
    let number = |name: &str| field(form, name).and_then(|n| n.trim().parse::<u16>().ok());
    let mut new = Analysis {
        bpm: on("bpm"),
        key: on("key"),
        automatic: on("automatic"),
        by_genre: on("by_genre"),
        lowest_bpm: number("lowest_bpm").unwrap_or(old.lowest_bpm),
        decimals: field(form, "digits") != Some("whole"),
        notation: match field(form, "notation") {
            Some("camelot") => Notation::Camelot,
            Some("open_key") => Notation::OpenKey,
            _ => Notation::Musical,
        },
    };
    let program = field(form, "program").unwrap_or_default();
    if let Some((_, _, decimals, notation)) = PROGRAMS.iter().find(|p| p.0 == program) {
        (new.decimals, new.notation) = (*decimals, *notation);
    }
    new
}

fn preview(
    app: &App,
    form: &[(String, String)],
    place: Option<(i64, String)>,
    which: Which,
) -> Result<Response> {
    let config = app.fresh_view()?.config.clone();
    let wish = Wish {
        // the button of these lists already says so
        replace: field(form, "replace").is_some() || matches!(which, Which::Differ | Which::Double),
        doubtful: field(form, "doubtful").is_some() || which == Which::Doubtful,
    };
    let chosen: BTreeSet<&str> = match field(form, "only") {
        Some("chosen") => form
            .iter()
            .filter(|(n, _)| n == "f")
            .map(|(_, v)| v.as_str())
            .collect(),
        _ => BTreeSet::new(),
    };
    if field(form, "only") == Some("chosen") && chosen.is_empty() {
        let page = ui::message(
            t!("Nothing selected"),
            t!("Please select at least one file."),
        );
        return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
    }
    let (mut plans, mut left) = (Vec::new(), Vec::new());
    for (lib, f, v) in all_of(app, &place, &config.analysis)? {
        if !which.fits(&f, &v, &config.analysis)
            || !(chosen.is_empty() || chosen.contains(f.uid.to_string().as_str()))
        {
            continue;
        }
        let Some(l) = app.libraries.iter().find(|l| l.id == lib) else {
            continue;
        };
        if !config.may_write(&l.path) {
            left.push(format!(
                "{}: {}",
                f.path.display(),
                t!("groovelint may not change files here yet. Allow it in the settings.")
            ));
            continue;
        }
        let plan = match which {
            Which::Notation => analysis::plan_notation(&l.path, &f, config.analysis.notation),
            _ => analysis::plan(&l.path, &f, &v, &config.analysis, wish),
        };
        match plan {
            Ok(p) => plans.extend(p),
            Err(e) => left.push(format!("{}: {e}", f.path.display())),
        }
    }
    let title = match which {
        Which::Notation => t!("Notation of the key"),
        _ => t!("BPM and key"),
    };
    Ok(match store_plans(app, title.to_owned(), &plans, &left)? {
        Err(e) => html(ui::message(t!("Nothing to do"), &e)),
        Ok(run) => to_run(Some(run)),
    })
}

/// New files, if that is wanted.
pub(super) fn after_scan(app: &Arc<App>) {
    let config = &app.view().config;
    if config.has(Feature::Analysis) && config.analysis.automatic {
        if let Err(e) = start(app, None, false) {
            eprintln!("groovelint: BPM and key: {}", visible(&format!("{e:#}")));
        }
    }
}

/// Everything else should stay fast, so only half of the processors.
pub(super) fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1))
}

/// Ends the job, also after a panic, or nobody could ever start it again.
struct Running<'a>(&'a App, Instant);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let p = {
            let mut job = lock(&self.0.analysis);
            job.progress.running = false;
            job.progress.clone()
        };
        eprintln!(
            "groovelint: BPM and key: listened to {} of {} files",
            p.done, p.total
        );
        self.0
            .ended(text!("Find BPM and key"), "/analysis", self.1, p.error);
    }
}

fn start(app: &Arc<App>, place: Option<&(i64, String)>, again: bool) -> Result<()> {
    let config = app.view().config.analysis.clone();
    if !config.wants_anything() || lock(&app.analysis).progress.running {
        return Ok(());
    }
    let mut files: Vec<(PathBuf, i64, (i64, i64))> = Vec::new();
    for (lib, f, v) in all_of(app, &place.cloned(), &config)? {
        if !can_hear(&f) || !(again || v.open) {
            continue;
        }
        let root = app.libraries.iter().find(|l| l.id == lib);
        if let (Some(l), Ok(t)) = (root, &f.track) {
            files.push((l.path.join(&f.path), f.uid, (t.duration_ms, f.size)));
        }
    }
    if files.is_empty() {
        return Ok(());
    }
    {
        let mut job = lock(&app.analysis);
        // somebody else was faster
        if job.progress.running {
            return Ok(());
        }
        *job = Job {
            progress: Progress {
                running: true,
                total: files.len(),
                ..Progress::default()
            },
            since: Some(Instant::now()),
        };
    }
    let (worker, language) = (app.clone(), i18n::current());
    let started = std::thread::Builder::new()
        .name("analysis".into())
        .spawn(move || {
            i18n::set(language);
            let app = &*worker;
            let _running = Running(app, Instant::now());
            let next = AtomicUsize::new(0);
            std::thread::scope(|s| {
                for _ in 0..threads().min(files.len()) {
                    s.spawn(|| {
                        i18n::set(language);
                        calm();
                        while let Some(f) = files.get(next.fetch_add(1, Ordering::SeqCst)) {
                            if lock(&app.analysis).progress.stop {
                                break;
                            }
                            one(app, f);
                        }
                    });
                }
            });
        });
    if let Err(e) = started {
        lock(&app.analysis).progress.running = false;
        return Err(e.into());
    }
    Ok(())
}

/// Others go first. On Linux, this is about the thread and not about the whole program.
pub(super) fn calm() {
    #[cfg(target_os = "linux")]
    let _ = rustix::process::nice(10);
}

fn one(app: &App, (path, uid, about): &(PathBuf, i64, (i64, i64))) {
    // the file is read anyway, so its quality comes for nearly nothing
    let (checked, result) = match app.view().config.has(Feature::Quality) {
        true => {
            let (checked, heard) = quality::check(path, *about, true);
            let missing = || Err("nothing was heard".to_owned());
            (Some(checked), heard.unwrap_or_else(missing))
        }
        false => (None, listen(path)),
    };
    // moved or deleted meanwhile: the next scan knows more
    let gone = result.is_err() && !path.exists();
    let kept = match gone {
        true => Ok(()),
        false => {
            let db = lock(&app.db);
            let kept = checked.map_or(Ok(()), |c| db.remember_checked(*uid, &c));
            kept.and_then(|()| db.remember_heard(*uid, about.0, &result))
        }
    };
    let mut job = lock(&app.analysis);
    job.progress.done += 1;
    if let Err(e) = kept {
        job.progress.error = Some(e.to_string());
        // a full disk does not get better with the next file
        job.progress.stop = true;
    }
}
