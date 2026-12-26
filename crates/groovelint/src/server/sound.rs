//! Recognizing files by their sound, for single tracks and for albums without tags.

use super::activity::Background;
use super::covers::load;
use super::files::store_plans;
use super::*;
use crate::online::sound::{albums, Group, Recording, Trouble};
use crate::online::{Progress, SoundJob};
use groovelint_core::album::Album;
use groovelint_core::db::File;
use groovelint_core::matching::{alike, plan_single, Heard, Single};
use groovelint_core::sound::supported;
use groovelint_core::{i18n, t, text};

/// Files on one page.
pub const MOST_FILES: usize = 500;
/// So many in a row without an answer: the internet is gone, or a key is wrong.
const MAX_FAILURES: usize = 3;
/// From here on, a track is chosen without somebody looking at it.
const CLEAR: f64 = 0.9;
/// So many times more people have to agree on a name than on the next one.
const MAJORITY: u64 = 5;

#[derive(Deserialize)]
pub struct Place {
    lib: i64,
    #[serde(default)]
    folder: String,
}

/// A file and what it sounds like.
pub struct Row {
    /// Whether listening makes sense.
    pub can: bool,
    pub file: File,
    /// `None`: nobody has listened to it yet.
    pub heard: Option<Vec<Recording>>,
    /// Which one is chosen at first.
    pub choice: Option<usize>,
    /// The tags say the same already.
    pub agrees: bool,
}

pub struct SoundPage {
    pub library: i64,
    pub folder: String,
    pub on: bool,
    pub locked: bool,
    pub rows: Vec<Row>,
    pub more: usize,
    /// On which most of the files are, and how many.
    pub album: Option<(Group, usize)>,
    /// Whether the folder can be compared as an album.
    pub whole: bool,
    pub job: SoundJob,
}

fn duration_of(f: &File) -> i64 {
    f.track.as_ref().map_or(0, |t| t.duration_ms)
}

/// Not every kind of file, and not what is too short to be recognized.
pub(super) fn can_hear(f: &File) -> bool {
    let length = duration_of(f);
    supported(&f.path) && (length == 0 || length >= 10_000)
}

fn heard_of(app: &App, f: &File) -> Option<Vec<Recording>> {
    app.online.heard(f.uid, duration_of(f))
}

/// For the comparison: what is known about each file, and the albums that this points to.
pub(super) fn known(app: &App, album: &Album<'_>) -> (Vec<Heard>, Vec<String>) {
    let all = album
        .files
        .iter()
        .map(|f| heard_of(app, f).unwrap_or_default());
    let all: Vec<Vec<Recording>> = all.collect();
    let enough = |n: usize| n * 2 >= album.files.len();
    let groups = albums(&all).into_iter().filter(|(_, n)| enough(*n));
    let groups = groups.take(2).map(|(g, _)| g.id).collect();
    let ids = all
        .into_iter()
        .map(|a| a.into_iter().map(|r| r.id).collect());
    (ids.collect(), groups)
}

fn row(app: &App, file: File) -> Row {
    let heard = heard_of(app, &file);
    let track = file.track.as_ref().ok();
    let own = |v: Option<&String>| v.map(|v| v.trim()).unwrap_or_default().to_owned();
    let title = own(track.and_then(|t| t.title.as_ref()));
    let artist = own(track.and_then(|t| t.artist.as_ref()));
    let all = heard.as_deref().unwrap_or_default();
    let same = |r: &Recording| alike(&title, &r.title) > 0.95 && alike(&artist, &r.artist) > 0.9;
    let agrees = all.iter().any(same);
    let empty = title.is_empty() || artist.is_empty();
    // own tags are only replaced if somebody says so
    let clear = all.first().is_some_and(|r| r.score >= CLEAR);
    let choice = (!agrees && empty && clear).then_some(0);
    Row {
        can: can_hear(&file),
        file,
        heard,
        choice,
        agrees,
    }
}

pub(super) async fn show(State(app): State<Arc<App>>, Query(q): Query<Place>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let Some(all) = load(&app, q.lib, &q.folder)? else {
            return Ok(not_found(t!("This music folder is unknown.")));
        };
        let whole = {
            let files = &all.files;
            let here = group(files);
            let here: Vec<_> = here
                .iter()
                .filter(|a| a.folder == Path::new(&q.folder))
                .collect();
            here.len() == 1 && matching::findable(here[0]) && here[0].files.len() > 1
        };
        let mut files = all.files;
        files.retain(|f| f.path.parent() == Some(Path::new(&q.folder)) && f.sheet.is_none());
        let more = files.len().saturating_sub(MOST_FILES);
        files.truncate(MOST_FILES);
        let rows: Vec<Row> = files.into_iter().map(|f| row(&app, f)).collect();
        let heard: Vec<_> = rows.iter().filter_map(|r| r.heard.clone()).collect();
        let album = albums(&heard).into_iter().next();
        let page = SoundPage {
            library: q.lib,
            folder: q.folder,
            on: view.config.online.can_listen(),
            locked: !view.config.may_write(&all.library.path),
            album: album.filter(|(_, n)| *n >= 2),
            whole,
            rows,
            more,
            job: lock(&app.online.sound_job).clone(),
        };
        Ok(html(ui::sound::show(&app, &view, &page)))
    })
    .await
}

/// Starts and stops listening, or makes a preview of what was chosen.
pub(super) async fn change(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let action = field(&form, "action").unwrap_or_default().to_owned();
    if action == "plan" {
        if let Some(r) = still_changing(&app) {
            return Ok(r);
        }
    }
    blocking(move || {
        let lib = field(&form, "lib")
            .and_then(|l| l.parse().ok())
            .unwrap_or(-1);
        let folder = field(&form, "folder").unwrap_or_default().to_owned();
        let back = Redirect::to(&ui::sound::url(lib, &folder)).into_response();
        let Some(all) = load(&app, lib, &folder)? else {
            return Ok(not_found(t!("This music folder is unknown.")));
        };
        let mut files = all.files;
        files.retain(|f| f.path.parent() == Some(Path::new(&folder)) && f.sheet.is_none());
        files.truncate(MOST_FILES);
        match action.as_str() {
            "stop" => lock(&app.online.sound_job).progress.stop = true,
            "listen" => {
                let again = field(&form, "again").is_some();
                files.retain(|f| can_hear(f) && (again || heard_of(&app, f).is_none()));
                start(&app, (lib, folder), &all.library.path, files)?;
            }
            "plan" => {
                let config = app.fresh_view()?.config.clone();
                if !config.may_write(&all.library.path) {
                    let text =
                        t!("groovelint may not change files here yet. Allow it in the settings.");
                    let page = html(ui::message(t!("This does not work"), text));
                    return Ok((StatusCode::BAD_REQUEST, page).into_response());
                }
                let replace = field(&form, "mode") == Some("replace");
                let (mut plans, mut left) = (Vec::new(), Vec::new());
                for f in &files {
                    let id = field(&form, &format!("r{}", f.uid)).filter(|v| !v.is_empty());
                    let heard = heard_of(&app, f).unwrap_or_default();
                    let Some(r) = heard.into_iter().find(|r| Some(r.id.as_str()) == id) else {
                        continue;
                    };
                    let new = Single {
                        recording: r.id,
                        title: r.title,
                        artist: r.artist,
                        artists: r.artists,
                    };
                    match plan_single(&all.library.path, &f.path, &new, replace) {
                        Ok(plan) => plans.extend(plan),
                        Err(e) => left.push(format!("{}: {e}", f.path.display())),
                    }
                }
                let title = t!("Recognized by their sound").to_owned();
                return Ok(match store_plans(&app, title, &plans, &left)? {
                    Err(e) => html(ui::message(t!("Nothing to do"), &e)),
                    Ok(run) => to_run(Some(run)),
                });
            }
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(back)
    })
    .await
}

/// Listens to these files in the background.
pub(super) fn start(
    app: &Arc<App>,
    place: (i64, String),
    root: &Path,
    files: Vec<File>,
) -> Result<()> {
    if !app.view().config.online.can_listen() {
        return Ok(());
    }
    {
        let mut job = lock(&app.online.sound_job);
        if job.progress.running {
            return Ok(());
        }
        *job = SoundJob {
            progress: Progress {
                running: !files.is_empty(),
                total: files.len(),
                ..Progress::default()
            },
            place,
            skipped: Vec::new(),
        };
    }
    if files.is_empty() {
        return Ok(());
    }
    let (app, root) = (app.clone(), root.to_path_buf());
    let language = i18n::current();
    std::thread::Builder::new()
        .name("sound".into())
        .spawn(move || {
            let about = (text!("Recognize by sound"), "/match");
            let _job = Background::begin(&app, language, about, |o| {
                let mut job = lock(&o.sound_job);
                job.progress.running = false;
                job.progress.clone()
            });
            listen_to(&app, &root, &files);
        })?;
    Ok(())
}

fn listen_to(app: &App, root: &Path, files: &[File]) {
    let mut failures = 0;
    for f in files {
        let config = app.view().config.online.clone();
        if lock(&app.online.sound_job).progress.stop || !config.can_listen() {
            break;
        }
        let result = app
            .online
            .listen(&config, &root.join(&f.path), f.uid, duration_of(f));
        let mut job = lock(&app.online.sound_job);
        job.progress.done += 1;
        match result {
            Ok(_) => failures = 0,
            Err(Trouble::File(e)) => {
                let name = f.path.file_name().unwrap_or_default();
                job.skipped.push((name.to_string_lossy().into_owned(), e));
            }
            Err(Trouble::Service(e)) => {
                job.progress.error = Some(e);
                failures += 1;
                if failures == MAX_FAILURES {
                    break;
                }
            }
        }
    }
}

/// Title and artist for a file in an inbox that lacks one of them. Only if there is no
/// doubt: nearly everybody gives this sound the same name, and nothing in the tags says
/// otherwise.
pub(super) fn sure_names(
    app: &App,
    config: &Config,
    library: &Path,
    f: &File,
) -> std::result::Result<Option<Plan>, String> {
    let heard = match heard_of(app, f) {
        Some(h) => h,
        None => match app.online.listen(
            &config.online,
            &library.join(&f.path),
            f.uid,
            duration_of(f),
        ) {
            Ok(h) => h,
            Err(Trouble::File(_)) => return Ok(None),
            Err(Trouble::Service(e)) => return Err(e),
        },
    };
    let Some(best) = heard.first().filter(|r| r.score >= CLEAR) else {
        return Ok(None);
    };
    let other = |r: &&Recording| {
        alike(&r.title, &best.title) <= 0.9 || alike(&r.artist, &best.artist) <= 0.9
    };
    // hardly any sound is without somebody who has given it a wrong name
    let rivals = heard.iter().filter(|r| r.score >= CLEAR).filter(other);
    if rivals.map(|r| r.sources).max().unwrap_or(0) * MAJORITY > best.sources {
        return Ok(None);
    }
    let track = f.track.as_ref().ok();
    let fits = |own: Option<&String>, new: &str| {
        own.is_none_or(|o| o.trim().is_empty() || alike(o.trim(), new) > 0.9)
    };
    if !fits(track.and_then(|t| t.title.as_ref()), &best.title)
        || !fits(track.and_then(|t| t.artist.as_ref()), &best.artist)
    {
        return Ok(None);
    }
    let new = Single {
        recording: best.id.clone(),
        title: best.title.clone(),
        artist: best.artist.clone(),
        artists: best.artists.clone(),
    };
    // what cannot be changed stays as it is
    Ok(plan_single(library, &f.path, &new, false).unwrap_or_default())
}

/// For the comparison of many albums: listens to all files that are new.
pub(super) fn listen_now(
    app: &App,
    root: &Path,
    album: &Album<'_>,
) -> std::result::Result<(), String> {
    let config = app.view().config.online.clone();
    for f in album.files.iter().filter(|f| can_hear(f)) {
        if lock(&app.online.match_job).stop {
            break;
        }
        if heard_of(app, f).is_some() {
            continue;
        }
        match app
            .online
            .listen(&config, &root.join(&f.path), f.uid, duration_of(f))
        {
            Ok(_) | Err(Trouble::File(_)) => {}
            Err(Trouble::Service(e)) => return Err(e),
        }
    }
    Ok(())
}
