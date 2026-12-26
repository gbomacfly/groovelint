//! Comparing albums with MusicBrainz.

use super::activity::{self, Background};
use super::covers::load;
use super::files::store_plans;
use super::*;
use crate::online::matching::Sought;
use crate::online::Progress;
use groovelint_core::album::Album;
use groovelint_core::db::{File, MatchResult};
use groovelint_core::matching::{self, Match, Names, Part, Ranked, Release, Take, MOST};
use groovelint_core::{i18n, t, text};

/// Albums of one preview for many.
const MAX_ALBUMS: usize = 200;
/// So many in a row without an answer: the internet is gone.
const MAX_FAILURES: usize = 5;

/// An album, and perhaps what to look for instead of its tags.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Subject {
    pub lib: i64,
    pub folder: String,
    #[serde(default)]
    pub album: String,
    pub artist: Option<String>,
    pub title: Option<String>,
    /// An address at MusicBrainz that somebody pasted.
    pub id: Option<String>,
    /// The release to look at.
    pub release: Option<String>,
}

impl Subject {
    fn from_form(form: &[(String, String)]) -> Self {
        let get = |name| field(form, name).map(str::to_owned);
        Self {
            lib: get("lib").and_then(|l| l.parse().ok()).unwrap_or(-1),
            folder: get("folder").unwrap_or_default(),
            album: get("album").unwrap_or_default(),
            artist: get("artist"),
            title: get("title"),
            id: get("id"),
            release: get("release"),
        }
    }

    fn typed(&self) -> bool {
        self.artist.is_some() || self.title.is_some() || self.id.is_some()
    }
}

pub fn possible(album: &Album<'_>) -> bool {
    album.kind != groovelint_core::album::Kind::Loose
        && album.files.len() <= MOST
        && album.files.iter().all(|f| f.sheet.is_none())
}

/// Also a folder in which no file names an album: the sound may tell which one it is.
pub fn findable(album: &Album<'_>) -> bool {
    let names =
        |t: &groovelint_core::Track| t.album.as_deref().is_some_and(|a| !a.trim().is_empty());
    let nameless = album.files.len() <= MOST
        && album.files.iter().all(|f| f.sheet.is_none())
        && !album.tracks().any(|(_, t)| names(t));
    possible(album) || nameless
}

fn find<'a>(files: &'a [File], folder: &str, title: &str) -> Option<Album<'a>> {
    let is = |a: &Album<'_>| {
        a.folder == Path::new(folder) && a.title.as_deref().unwrap_or_default() == title
    };
    group(files).into_iter().filter(findable).find(is)
}

fn uids(album: &Album<'_>) -> Vec<i64> {
    album.files.iter().map(|f| f.uid).collect()
}

/// What the tags say, otherwise the name of the folder.
fn sought(album: &Album<'_>) -> Sought {
    let name = album
        .folder
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let year = |d: &str| {
        let y = d.get(..4)?;
        y.bytes().all(|b| b.is_ascii_digit()).then(|| y.to_owned())
    };
    let size = matching::size(album);
    let mut s = Sought {
        artist: album.artist.clone().unwrap_or_default(),
        title: album.title.clone().unwrap_or_default(),
        tracks: size.tracks,
        least: size.least,
        year: album
            .tracks()
            .find_map(|(_, t)| year(t.date.as_deref()?))
            .unwrap_or_default(),
        release: matching::tagged_release(album).map(str::to_owned),
        groups: Vec::new(),
    };
    if s.title.trim().is_empty() {
        let (artist, title) = name.split_once(" - ").unwrap_or(("", &name));
        // "Aura (2001) [FLAC]"
        let title = title.split(['(', '[']).next().unwrap_or(title);
        s.title = title.trim().to_owned();
        if s.artist.is_empty() {
            artist.trim().clone_into(&mut s.artist);
        }
    }
    s
}

/// Everything for the page of one album.
pub struct Found<'a> {
    pub subject: &'a Subject,
    pub album: &'a Album<'a>,
    pub sought: Sought,
    pub releases: Vec<Release>,
    pub ranked: Ranked,
    /// In `ranked.order`.
    pub shown: usize,
    pub rejected: Vec<String>,
    pub take: Take,
    pub locked: bool,
    pub can_listen: bool,
    pub language: String,
    /// Files that nobody has listened to.
    pub new: usize,
}

fn not_heard(app: &App, album: &Album<'_>) -> usize {
    let unknown = |f: &&&File| {
        let length = f.track.as_ref().map_or(0, |t| t.duration_ms);
        sound::can_hear(f) && app.online.heard(f.uid, length).is_none()
    };
    album.files.iter().filter(unknown).count()
}

fn about(r: &Release, m: &Match) -> String {
    let (here, all) = (m.pairs.len(), r.tracks());
    match here == all {
        true => format!("{} – {}", r.artist, r.title),
        false => t!("{} – {}, {} of {} tracks", r.artist, r.title, here, all),
    }
}

fn result_of(releases: &[Release], ranked: &Ranked) -> MatchResult {
    let Some((i, m)) = ranked.order.first() else {
        return MatchResult::default();
    };
    let r = &releases[*i];
    MatchResult {
        release: r.id.clone(),
        about: about(r, m),
        score: m.score,
        sure: ranked.sure,
        editions: ranked.editions,
        ..MatchResult::default()
    }
}

pub(super) async fn album(State(app): State<Arc<App>>, Query(s): Query<Subject>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let all = load(&app, s.lib, &s.folder)?;
        let files = all.map(|a| a.files).unwrap_or_default();
        Ok(match find(&files, &s.folder, &s.album) {
            Some(_) => html(ui::matching::album(&app, &view, &s)),
            None => not_found(t!(
                "This album is not there (any more), or it cannot be compared."
            )),
        })
    })
    .await
}

/// The comparison, which the script loads into the page.
pub(super) async fn part(State(app): State<Arc<App>>, Query(s): Query<Subject>) -> Reply {
    let part = blocking(move || {
        let config = app.fresh_view()?.config.clone();
        if !config.online.enabled {
            return Ok(ui::matching::switched_off(&s));
        }
        let Some(all) = load(&app, s.lib, &s.folder)? else {
            return Ok(maud::html! {});
        };
        let Some(album) = find(&all.files, &s.folder, &s.album) else {
            return Ok(maud::html! {});
        };
        let rejected = lock(&app.db).rejected(&uids(&album))?;
        let mut sought = sought(&album);
        if s.typed() {
            sought.release.clone_from(&s.id);
            let typed = |t: &Option<String>| t.as_ref().map(|t| t.chars().take(200).collect());
            sought.artist = typed(&s.artist).unwrap_or_default();
            sought.title = typed(&s.title).unwrap_or_default();
        }
        let (heard, groups) = sound::known(&app, &album);
        if !s.typed() {
            sought.groups = groups;
        }
        let ask = Sought {
            // a pasted address means exactly that
            title: match s.id {
                Some(_) => String::new(),
                None => sought.title.clone(),
            },
            ..sought.clone()
        };
        let found = app.online.releases(&config.online, &ask, &rejected, false);
        let mut releases = match found {
            Ok(r) => r,
            Err(e) => return Ok(ui::matching::failed(&s, &e)),
        };
        if let Some(id) = s
            .release
            .as_ref()
            .filter(|id| releases.iter().all(|r| r.id != **id))
        {
            if let Ok(Some(r)) = app.online.release(&config.online, id) {
                releases.push(r);
            }
        }
        let ranked = matching::rank(&album, &releases, &heard);
        if !s.typed() && s.release.is_none() {
            remember(&app, &s, &result_of(&releases, &ranked))?;
        }
        let shown = ranked
            .order
            .iter()
            .position(|(i, _)| Some(&releases[*i].id) == s.release.as_ref());
        let shown = shown.unwrap_or(0);
        // the page shows what would be written
        if let Some((i, _)) = ranked.order.get(shown) {
            releases[*i] = releases[*i].named(config.matching.names, &config.online.language);
        }
        Ok(ui::matching::part(&Found {
            subject: &s,
            album: &album,
            sought,
            shown,
            language: config.online.language.clone(),
            releases,
            ranked,
            rejected,
            locked: !config.may_write(&all.library.path),
            take: config.matching,
            can_listen: config.online.can_listen(),
            new: not_heard(&app, &album),
        }))
    });
    Ok(html(part.await?))
}

fn remember(app: &App, s: &Subject, new: &MatchResult) -> Result<()> {
    Ok(lock(&app.db).save_match(s.lib, &s.folder, &s.album, new)?)
}

fn take_from(form: &[(String, String)]) -> Take {
    let mut take = Take {
        replace: Vec::new(),
        fill: Vec::new(),
        first_date: field(form, "first_date").is_some(),
        names: Names::ALL
            .into_iter()
            .find(|n| field(form, "names") == Some(n.id()))
            .unwrap_or_default(),
    };
    for p in Part::ALL {
        match field(form, p.id()) {
            Some("replace") => take.replace.push(p),
            Some("fill") => take.fill.push(p),
            _ => {}
        }
    }
    take
}

/// Creates the preview for one album, or remembers what it is not.
pub(super) async fn decide(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let action = field(&form, "action").unwrap_or_default().to_owned();
    if action == "plan" {
        if let Some(r) = still_changing(&app) {
            return Ok(r);
        }
    }
    blocking(move || {
        let s = Subject::from_form(&form);
        let back = ui::matching::url(s.lib, &s.folder, &s.album);
        let config = app.fresh_view()?.config.clone();
        let bad = |text: &str| {
            let page = html(ui::message(t!("This does not work"), text));
            Ok((StatusCode::BAD_REQUEST, page).into_response())
        };
        let Some(all) = load(&app, s.lib, &s.folder)? else {
            return bad(t!("This music folder is unknown."));
        };
        let Some(album) = find(&all.files, &s.folder, &s.album) else {
            return bad(t!("This album is not there (any more)."));
        };
        match action.as_str() {
            "on" => {
                app.change_config(|c| c.online.enabled = true)?;
            }
            "reject" | "allow" => {
                let id = field(&form, "wrong").and_then(crate::online::musicbrainz::id);
                if let Some(id) = id {
                    lock(&app.db).reject(&uids(&album), &id, action == "allow")?;
                }
            }
            "listen" => {
                let files = album.files.iter().map(|f| (*f).clone()).collect();
                let place = (s.lib, s.folder.clone());
                sound::start(&app, place, &all.library.path, files)?;
            }
            "plan" => {
                if !config.may_write(&all.library.path) {
                    return bad(t!(
                        "groovelint may not change files here yet. Allow it in the settings."
                    ));
                }
                let id = s.release.as_deref().unwrap_or_default();
                let release = match app.online.release(&config.online, id) {
                    Ok(Some(r)) => r,
                    Ok(None) => {
                        return bad(t!("MusicBrainz does not know this release (any more)."))
                    }
                    Err(e) => return bad(&e),
                };
                let take = take_from(&form);
                if field(&form, "remember").is_some() && take != config.matching {
                    app.change_config(|c| c.matching = take.clone())?;
                }
                let (heard, _) = sound::known(&app, &album);
                let found = matching::compare(&album, &release, &heard);
                let release = release.named(take.names, &config.online.language);
                let root = &all.library.path;
                let (plans, left) = matching::plan(root, &album, &release, &found, &take, true);
                let title = t!(
                    "Tags of MusicBrainz for {} – {}",
                    release.artist,
                    release.title
                );
                return Ok(match store_plans(&app, title, &plans, &left)? {
                    Err(e) => html(ui::message(t!("Nothing to do"), &e)),
                    Ok(run) => {
                        let row = MatchResult {
                            release: release.id.clone(),
                            about: about(&release, &found),
                            score: found.score,
                            sure: true,
                            run,
                            ..MatchResult::default()
                        };
                        remember(&app, &s, &row)?;
                        to_run(Some(run))
                    }
                });
            }
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(Redirect::to(&back).into_response())
    })
    .await
}

/// An album in the overview.
pub struct Row {
    pub library: i64,
    pub folder: String,
    pub album: String,
    pub artist: String,
    pub result: MatchResult,
}

#[derive(Default)]
pub struct Overview {
    pub albums: usize,
    pub matched: usize,
    pub planned: usize,
    /// Not compared yet.
    pub open: usize,
    pub sure: Vec<Row>,
    pub unsure: Vec<Row>,
    pub nothing: Vec<Row>,
    pub job: Progress,
}

fn all_albums(app: &App, mut each: impl FnMut(&Library, &Album<'_>)) -> Result<()> {
    for lib in &app.libraries {
        let files = lock(&app.db).files(lib.id)?;
        group(&files)
            .iter()
            .filter(|a| possible(a))
            .for_each(|a| each(lib, a));
    }
    Ok(())
}

fn key_of(lib: &Library, a: &Album<'_>) -> (i64, String, String) {
    let folder = a.folder.to_string_lossy().into_owned();
    (lib.id, folder, a.title.clone().unwrap_or_default())
}

fn load_overview(app: &App) -> Result<Overview> {
    let mut results = lock(&app.db).match_results()?;
    let mut out = Overview {
        job: lock(&app.online.match_job).clone(),
        ..Overview::default()
    };
    all_albums(app, |lib, a| {
        out.albums += 1;
        let key = key_of(lib, a);
        let result = results.remove(&key);
        if matching::is_matched(a) || result.as_ref().is_some_and(|r| r.applied) {
            out.matched += 1;
            return;
        }
        let Some(result) = result else {
            out.open += 1;
            return;
        };
        if result.planned {
            out.planned += 1;
            return;
        }
        let (library, folder, album) = key;
        let to = match (&*result.release, result.sure) {
            ("", _) => &mut out.nothing,
            (_, true) => &mut out.sure,
            (_, false) => &mut out.unsure,
        };
        to.push(Row {
            library,
            folder,
            album,
            artist: a.artist.clone().unwrap_or_default(),
            result,
        });
    })?;
    // those that need only a look first
    out.unsure
        .sort_by_key(|r| std::cmp::Reverse(r.result.score));
    Ok(out)
}

pub(super) async fn overview(State(app): State<Arc<App>>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        Ok(html(ui::matching::overview(
            &app,
            &view,
            &load_overview(&app)?,
        )))
    })
    .await
}

/// Starts and stops the comparison of all albums, and makes one preview of what is sure.
pub(super) async fn change(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let action = field(&form, "action").unwrap_or_default().to_owned();
    if action == "plan" {
        if let Some(r) = still_changing(&app) {
            return Ok(r);
        }
    }
    blocking(move || {
        let folder = folder_field(&form);
        match action.as_str() {
            "on" => {
                app.change_config(|c| c.online.enabled = true)?;
            }
            "stop" => lock(&app.online.match_job).stop = true,
            "start" => {
                let has = |name| field(&form, name).is_some();
                start(&app, &folder, has("again"), has("listen"))?;
            }
            "plan" => return plan_sure(&app, &folder, field(&form, "incomplete").is_some()),
            _ => return Ok(StatusCode::BAD_REQUEST.into_response()),
        }
        Ok(Redirect::to("/match").into_response())
    })
    .await
}

fn start(app: &Arc<App>, folder: &str, again: bool, listen: bool) -> Result<()> {
    if !app.fresh_view()?.config.online.enabled {
        return Ok(());
    }
    let results = lock(&app.db).match_results()?;
    let mut open = Vec::new();
    all_albums(app, |lib, a| {
        let key = key_of(lib, a);
        let known = results.get(&key);
        let done = known.is_some_and(|r| r.applied || r.planned || !again);
        if a.folder.starts_with(folder) && !done && !matching::is_matched(a) {
            open.push(key);
        }
    })?;
    {
        let mut p = lock(&app.online.match_job);
        if p.running {
            return Ok(());
        }
        *p = Progress {
            running: !open.is_empty(),
            total: open.len(),
            ..Progress::default()
        };
    }
    if open.is_empty() {
        return Ok(());
    }
    let app = app.clone();
    let language = i18n::current();
    std::thread::Builder::new()
        .name("matching".into())
        .spawn(move || {
            let about = (text!("Compare albums with MusicBrainz"), "/match");
            let _job =
                Background::begin(&app, language, about, |o| activity::stopped(&o.match_job));
            compare_all(&app, open, listen);
        })?;
    Ok(())
}

fn compare_all(app: &App, open: Vec<(i64, String, String)>, listen: bool) {
    let mut failures = 0;
    for (lib, folder, album) in open {
        if lock(&app.online.match_job).stop || !app.view().config.online.enabled {
            break;
        }
        let s = Subject {
            lib,
            folder,
            album,
            ..Subject::default()
        };
        let result = compare_one(app, &s, listen);
        let mut p = lock(&app.online.match_job);
        p.done += 1;
        match result {
            Ok(()) => failures = 0,
            Err(e) => {
                p.error = Some(e);
                failures += 1;
                if failures == MAX_FAILURES {
                    break;
                }
            }
        }
    }
}

fn compare_one(app: &App, s: &Subject, listen: bool) -> std::result::Result<(), String> {
    let error = |e: anyhow::Error| format!("{e:#}");
    let Some(all) = load(app, s.lib, &s.folder).map_err(error)? else {
        return Ok(());
    };
    let Some(album) = find(&all.files, &s.folder, &s.album) else {
        return Ok(());
    };
    let rejected = lock(&app.db).rejected(&uids(&album));
    let rejected = rejected.map_err(|e| e.to_string())?;
    let config = app.view().config.online.clone();
    let look = || {
        let (heard, groups) = sound::known(app, &album);
        let mut sought = sought(&album);
        sought.groups = groups;
        let releases = app.online.releases(&config, &sought, &rejected, true)?;
        let ranked = matching::rank(&album, &releases, &heard);
        Ok::<_, String>((releases, ranked))
    };
    let (mut releases, mut ranked) = look()?;
    // it takes longer, so only where the tags are not enough
    if listen && !ranked.sure && config.can_listen() {
        sound::listen_now(app, &all.library.path, &album)?;
        (releases, ranked) = look()?;
    }
    remember(app, s, &result_of(&releases, &ranked)).map_err(error)
}

/// The tags of a release that was found before, if it still fits.
fn plans_of(
    app: &App,
    config: &Config,
    s: &Subject,
    result: &MatchResult,
    incomplete: bool,
) -> Result<Option<Vec<Plan>>> {
    let Some(all) = load(app, s.lib, &s.folder)? else {
        return Ok(None);
    };
    let Some(album) = find(&all.files, &s.folder, &s.album) else {
        return Ok(None);
    };
    let release = app.online.release(&config.online, &result.release);
    let Ok(Some(release)) = release else {
        return Ok(None);
    };
    let (heard, _) = sound::known(app, &album);
    let found: Match = matching::compare(&album, &release, &heard);
    // the tags may have changed since
    if !found.good || (!incomplete && found.pairs.len() < release.tracks()) {
        return Ok(None);
    }
    let root = &all.library.path;
    let release = release.named(config.matching.names, &config.online.language);
    let (plans, _) = matching::plan(
        root,
        &album,
        &release,
        &found,
        &config.matching,
        !result.editions,
    );
    Ok(Some(plans))
}

/// Asks MusicBrainz about an album in an inbox. Changes only if there is no doubt.
pub(super) fn sure_tags(
    app: &App,
    config: &Config,
    (lib, folder, album): (i64, &str, &str),
) -> std::result::Result<Vec<Plan>, String> {
    let error = |e: anyhow::Error| format!("{e:#}");
    let s = Subject {
        lib,
        folder: folder.to_owned(),
        album: album.to_owned(),
        ..Subject::default()
    };
    compare_one(app, &s, true)?;
    let results = lock(&app.db).match_results().map_err(|e| e.to_string())?;
    let key = (lib, s.folder.clone(), s.album.clone());
    match results.get(&key).filter(|r| r.sure) {
        Some(r) => {
            let plans = plans_of(app, config, &s, r, false).map_err(error)?;
            Ok(plans.unwrap_or_default())
        }
        None => Ok(Vec::new()),
    }
}

/// One preview for all albums without doubt.
fn plan_sure(app: &App, folder: &str, incomplete: bool) -> Result<Response> {
    let config = app.fresh_view()?.config.clone();
    let mut rows = load_overview(app)?.sure;
    rows.retain(|r| Path::new(&r.folder).starts_with(folder));
    let writable = |r: &Row| {
        let lib = app.libraries.iter().find(|l| l.id == r.library);
        lib.is_some_and(|l| config.may_write(&l.path))
    };
    if rows.iter().any(|r| !writable(r)) {
        let text = t!("groovelint may not change files here yet. Allow it in the settings.");
        let page = html(ui::message(t!("This does not work"), text));
        return Ok((StatusCode::BAD_REQUEST, page).into_response());
    }
    let mut run = None;
    let mut planned = 0;
    for row in &rows {
        if planned == MAX_ALBUMS {
            break;
        }
        let s = Subject {
            lib: row.library,
            folder: row.folder.clone(),
            album: row.album.clone(),
            ..Subject::default()
        };
        let Some(plans) = plans_of(app, &config, &s, &row.result, incomplete)? else {
            continue;
        };
        planned += 1;
        let mut db = lock(&app.db);
        let id = match run {
            Some(id) => id,
            None => *run.insert(db.new_run(t!("Tags of MusicBrainz"), now(), &[])?),
        };
        db.extend_run(id, &plans, &[])?;
        let result = MatchResult {
            run: id,
            ..row.result.clone()
        };
        db.save_match(row.library, &row.folder, &row.album, &result)?;
    }
    if let Some(id) = run {
        let db = lock(&app.db);
        if db.run(id)?.is_some_and(|r| r.total() == 0) {
            db.discard_run(id)?;
            run = None;
        }
    }
    Ok(to_run(run))
}
