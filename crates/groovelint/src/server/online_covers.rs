//! Covers from the internet, for one album or for all.

use super::activity::Background;
use super::covers::{has_finding, load, own};
use super::*;
use crate::online::covers::{Arts, Wanted};
use crate::online::{CoversJob, Progress};
use groovelint_core::album::{key, Album, Kind};
use groovelint_core::config::CoverSource;
use groovelint_core::cover::{self, Plans};
use groovelint_core::db::File;
use groovelint_core::filename;
use groovelint_core::{i18n, t, text};

/// Albums of one preview; each picture is kept in the database until then.
const MAX_ALBUMS: usize = 1000;
/// So many in a row without an answer: the internet is gone.
const MAX_FAILURES: usize = 5;

/// What to look for on the page of one album.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Question {
    /// Whether to look at all.
    pub online: Option<String>,
    pub artist: Option<String>,
    pub title: Option<String>,
    /// A single track.
    pub track: Option<String>,
}

impl Question {
    pub(super) fn from_form(form: &[(String, String)]) -> Self {
        let get = |name| field(form, name).map(str::to_owned);
        Self {
            online: Some("1".to_owned()),
            artist: get("artist"),
            title: get("title"),
            track: get("only"),
        }
    }
}

/// What has been found for it.
pub struct Part {
    /// Whether anybody may be asked.
    pub on: bool,
    pub asked: bool,
    /// Enough is known to look without being told to.
    pub ready: bool,
    pub artist: String,
    pub title: String,
    pub found: std::result::Result<Arts, String>,
}

fn number_of_tracks(files: &[&File]) -> usize {
    let songs = |f: &&File| f.sheet.as_ref().map_or(1, |s| s.tracks.max(1));
    files.iter().map(songs).sum()
}

fn wanted_for(album: &Album<'_>) -> Wanted {
    Wanted {
        artist: album.artist.clone().unwrap_or_default(),
        title: album.title.clone().unwrap_or_default(),
        single: false,
        tracks: number_of_tracks(&album.files),
        release: album.tracks().find_map(|(_, t)| t.mb_release_id.clone()),
    }
}

/// The question with everything that the tags know. A track counts only where the files
/// do not belong together; one that is alone is meant without saying so.
fn wanted(files: &[&File], loose: bool, q: &Question) -> (Option<String>, Wanted) {
    let is = |f: &&&File| q.track.as_deref() == Some(&*f.path.to_string_lossy());
    let track = match files {
        [only] if loose => Some(only),
        _ => files.iter().filter(|_| loose).find(is),
    };
    let owned: Vec<File>;
    let mut w = match track {
        Some(f) => {
            let (artist, title) = filename::artist_and_title(f);
            Wanted {
                artist,
                title,
                single: true,
                ..Wanted::default()
            }
        }
        None if loose => Wanted::default(),
        None => {
            owned = files.iter().map(|f| (*f).clone()).collect();
            let albums = group(&owned);
            albums.first().map(wanted_for).unwrap_or_default()
        }
    };
    let typed = |t: &Option<String>| t.as_ref().map(|t| t.trim().chars().take(200).collect());
    let artist: String = typed(&q.artist).unwrap_or_else(|| w.artist.clone());
    let title: String = typed(&q.title).unwrap_or_else(|| w.title.clone());
    if (key(&artist), key(&title)) != (key(&w.artist), key(&w.title)) {
        // the tags are wrong, so their release is as well
        w.release = None;
    }
    (w.artist, w.title) = (artist, title);
    (track.map(|f| f.path.to_string_lossy().into_owned()), w)
}

pub(super) fn part(
    app: &App,
    config: &Config,
    files: &[&File],
    loose: bool,
    q: &Question,
) -> (Option<String>, Part) {
    let (only, w) = wanted(files, loose, q);
    let on = !config.online.covers.is_empty();
    let asked = on && q.online.is_some() && !w.title.is_empty();
    let found = match asked {
        true => app.online.covers(&config.online, &w),
        false => Ok(Arts::default()),
    };
    // a track without an artist could be anybody's
    let known = !w.title.is_empty() && !(w.single && w.artist.is_empty());
    let part = Part {
        on,
        asked,
        ready: on && q.online.is_none() && known,
        artist: w.artist,
        title: w.title,
        found,
    };
    (only, part)
}

/// The picture that was chosen in the form.
pub(super) fn chosen(
    app: &App,
    files: &[&File],
    loose: bool,
    q: &Question,
    id: &str,
) -> std::result::Result<Option<Vec<u8>>, String> {
    let online = app.view().config.online.clone();
    let (_, w) = wanted(files, loose, q);
    let arts = app.online.covers(&online, &w)?;
    let art = arts.all.iter().find(|a| a.id() == id);
    let gone = || t!("This picture is not there any more. Search again.").to_owned();
    let art = art.ok_or_else(gone)?;
    app.online.picture_of(art)?.ok_or_else(gone).map(Some)
}

#[derive(Deserialize)]
pub struct PictureQuery {
    lib: i64,
    folder: String,
    id: String,
    #[serde(flatten)]
    question: Question,
}

/// A small picture of what has been found.
pub(super) async fn picture(State(app): State<Arc<App>>, Query(q): Query<PictureQuery>) -> Reply {
    let data = blocking(move || {
        let config = &app.view().config.online;
        let Some(folder) = load(&app, q.lib, &q.folder)?.filter(|_| !config.covers.is_empty())
        else {
            return Ok(None);
        };
        let (files, loose) = own(&folder.files, Path::new(&q.folder));
        if files.is_empty() {
            return Ok(None);
        }
        let (_, w) = wanted(&files, loose, &q.question);
        let arts = app.online.covers(config, &w).unwrap_or_default();
        let art = arts.all.iter().find(|a| a.id() == q.id);
        Ok(art.and_then(|a| app.online.small_picture(a).ok().flatten()))
    });
    Ok(send_image(data.await?, "private, max-age=3600"))
}

/// Whether this preview is still growing.
/// The preview that is still being filled.
pub(super) fn filling(app: &App) -> Option<i64> {
    let job = lock(&app.online.covers_job);
    job.run.filter(|_| job.progress.running)
}

pub(super) fn fills(app: &App, run: i64) -> bool {
    let job = lock(&app.online.covers_job);
    job.progress.running && job.run == Some(run)
}

/// What the search for all albums shall do.
#[derive(Clone)]
struct Job {
    folder: String,
    embed: bool,
    max: Option<u32>,
    small: bool,
}

/// Switches it on, starts and stops the search for all albums.
pub(super) async fn change(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    if field(&form, "action") == Some("start") {
        if let Some(r) = still_changing(&app) {
            return Ok(r);
        }
    }
    blocking(move || {
        let has = |name: &str, value: &str| form.iter().any(|(n, v)| n == name && v == value);
        match field(&form, "action") {
            Some("on") => {
                let all = CoverSource::ALL.into_iter();
                let covers: Vec<_> = all.filter(|s| has("covers", s.id())).collect();
                app.change_config(|c| c.online.covers = covers)?;
                // back to the album, but nowhere else
                let to = field(&form, "back").filter(|b| b.starts_with("/cover/edit?"));
                return Ok(Redirect::to(to.unwrap_or("/covers")).into_response());
            }
            Some("stop") => lock(&app.online.covers_job).progress.stop = true,
            Some("start") => {
                let size = field(&form, "size").and_then(|n| n.parse().ok());
                let job = Job {
                    folder: folder_field(&form),
                    embed: has("embed", "1"),
                    max: size.filter(|n| (100..=5000).contains(n)),
                    small: has("small", "1"),
                };
                start(&app, job)?;
            }
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(Redirect::to("/covers").into_response())
    })
    .await
}

/// Library, folder and title of an album, and whether it has no cover at all.
type Open = (i64, String, Option<String>, bool);

fn start(app: &Arc<App>, job: Job) -> Result<()> {
    let view = app.fresh_view()?;
    if view.config.online.covers.is_empty() {
        return Ok(());
    }
    let mut open: Vec<Open> = Vec::new();
    for a in &view.report.albums {
        let missing = has_finding(a, "cover-missing");
        let small = job.small && has_finding(a, "cover-small");
        let here = Path::new(&a.folder).starts_with(&job.folder);
        if here && (missing || small) && a.kind != Kind::Loose && a.title.is_some() {
            open.push((a.library_id, a.folder.clone(), a.title.clone(), missing));
        }
    }
    open.truncate(MAX_ALBUMS);
    {
        let mut state = lock(&app.online.covers_job);
        if state.progress.running {
            return Ok(());
        }
        *state = CoversJob {
            progress: Progress {
                running: !open.is_empty(),
                total: open.len(),
                ..Progress::default()
            },
            ..CoversJob::default()
        };
    }
    if open.is_empty() {
        return Ok(());
    }
    let app = app.clone();
    let language = i18n::current();
    std::thread::Builder::new()
        .name("covers".into())
        .spawn(move || {
            let about = (text!("Find covers online"), "/covers");
            let _job = Background::begin(&app, language, about, |o| {
                let mut job = lock(&o.covers_job);
                job.progress.running = false;
                job.progress.clone()
            });
            find_all(&app, &job, &open);
        })?;
    Ok(())
}

fn find_all(app: &App, job: &Job, open: &[Open]) {
    let mut failures = 0;
    for album in open {
        if lock(&app.online.covers_job).progress.stop || app.view().config.online.covers.is_empty()
        {
            break;
        }
        let result = find_one(app, job, album);
        let mut state = lock(&app.online.covers_job);
        state.progress.done += 1;
        match result {
            Ok(found) => {
                state.found += usize::from(found);
                failures = 0;
            }
            Err(e) => {
                state.progress.error = Some(e);
                failures += 1;
                if failures == MAX_FAILURES {
                    break;
                }
            }
        }
    }
}

fn find_one(
    app: &App,
    job: &Job,
    (library, folder, title, missing): &Open,
) -> std::result::Result<bool, String> {
    let error = |e: anyhow::Error| format!("{e:#}");
    let Some(all) = load(app, *library, folder).map_err(error)? else {
        return Ok(false);
    };
    let place = Path::new(folder);
    let albums = group(&all.files);
    let here: Vec<&Album<'_>> = albums.iter().filter(|a| a.folder == place).collect();
    let Some(album) = here.iter().find(|a| a.title == *title) else {
        return Ok(false);
    };
    // several albums in one folder cannot share a cover file
    let alone = here.len() == 1 && !folder.is_empty();
    if !alone && !job.embed {
        return Ok(false);
    }
    let online = app.view().config.online.clone();
    let Some(image) = app.online.sure_cover(&online, &wanted_for(album))? else {
        return Ok(false);
    };
    let root = &all.library.path;
    let covers: Vec<_> = all
        .covers
        .iter()
        .filter(|c| c.path.parent() == Some(place))
        .collect();
    if !missing {
        let files = covers.iter().map(|c| c.pixels);
        let embedded = album.tracks().map(|(_, t)| t.embedded_pixels);
        let best = files.chain(embedded).max().unwrap_or(0);
        if cover::shorter_side(&image) <= best {
            return Ok(false);
        }
    }
    let mut plans = Plans::default();
    if job.embed {
        let small = cover::for_tags(&image, job.max)?;
        for f in &album.files {
            if edit::supported(&f.path) && f.track.is_ok() {
                plans.embed(root, &f.path, *missing, &small);
            }
        }
    }
    if alone {
        let here: Vec<&Path> = covers.iter().map(|c| c.path.as_path()).collect();
        plans.save(root, place, &here, &image);
    }
    if plans.plans.is_empty() {
        return match plans.refused.pop() {
            Some((path, why)) => Err(format!("{}: {why}", path.to_string_lossy())),
            None => Ok(false),
        };
    }
    store(app, &plans).map_err(error)?;
    Ok(true)
}

fn store(app: &App, plans: &Plans) -> Result<()> {
    let known = lock(&app.online.covers_job).run;
    let run = match known {
        Some(run) => run,
        None => {
            let run = lock(&app.db).new_run(t!("Covers from the internet"), now(), &[])?;
            lock(&app.online.covers_job).run = Some(run);
            run
        }
    };
    let pictures: Vec<&[u8]> = plans.pictures.iter().map(Vec::as_slice).collect();
    lock(&app.db).extend_run(run, &plans.plans, &pictures)?;
    Ok(())
}
