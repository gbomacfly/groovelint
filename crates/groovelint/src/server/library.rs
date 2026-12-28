//! Pages for artists, albums and genres: what there is, and what the internet knows.

use super::activity::{self, Background};
use super::*;
use crate::online::{album_name, cache_name, musicbrainz, Candidate, Known, Progress};
use groovelint_core::album::{album_folder, key, order_of};
use groovelint_core::config::Online;
use groovelint_core::db::File;
use groovelint_core::i18n::{self, Language};
use groovelint_core::journal::Status;
use groovelint_core::overview::{albums, Item, Kind, Owned};
use groovelint_core::{t, text};

pub const CARDS: usize = 120;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LibraryQuery {
    pub view: Kind,
    pub q: String,
    pub page: usize,
    /// Such as "GB".
    pub country: String,
}

/// An artist, an album or a genre.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Subject {
    pub kind: Kind,
    pub name: String,
    /// Of the album.
    pub artist: String,
    /// Of an artist who is not in the library, at MusicBrainz.
    pub id: String,
    /// The run that has just changed the album.
    pub changed: Option<i64>,
}

/// What there is of it.
pub struct Stock {
    pub files: Vec<(i64, File)>,
    pub albums: Vec<Owned>,
    /// Places in `files` of tracks without an album.
    pub single: Vec<usize>,
    /// Folders with problems: library, folder, number.
    pub problems: Vec<(i64, String, usize)>,
    /// The run that has just changed it, and how many files.
    pub changed: Option<(i64, usize)>,
    /// All genres there are, as suggestions.
    pub genres: Vec<String>,
}

pub(super) async fn index(State(app): State<Arc<App>>, Query(q): Query<LibraryQuery>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        let mut all: Vec<Item> = lock(&app.db).overview(q.view, &q.q)?;
        if !q.country.is_empty() {
            let known = app.online.countries().map_err(anyhow::Error::msg)?;
            let here = known.into_iter().filter(|(_, code)| *code == q.country);
            let here: BTreeSet<String> = here.map(|(artist, _)| key(&artist)).collect();
            all.retain(|i| {
                let artist = if q.view == Kind::Album {
                    &i.artist
                } else {
                    &i.name
                };
                here.contains(&key(artist))
            });
        }
        Ok(ui::library::index(&app, &view, &q, &all))
    });
    Ok(html(page.await?))
}

/// How many artists come from where.
pub struct Countries {
    /// Code and number, the most frequent first.
    pub all: Vec<(String, usize)>,
    pub artists: usize,
    /// Not looked up yet.
    pub open: usize,
    /// Looked up, but MusicBrainz does not say or several are possible.
    pub unknown: usize,
}

fn artists_without_country(app: &App) -> Result<(Vec<Item>, Vec<String>)> {
    let artists = lock(&app.db).overview(Kind::Artist, "")?;
    let known = app.online.countries().map_err(anyhow::Error::msg)?;
    let known: BTreeSet<String> = known.keys().map(|a| key(a)).collect();
    let open = artists.iter().filter(|a| !known.contains(&key(&a.name)));
    let open = open.map(|a| a.name.clone()).collect();
    Ok((artists, open))
}

pub(super) async fn countries(State(app): State<Arc<App>>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        let (artists, open) = artists_without_country(&app)?;
        let known = app.online.countries().map_err(anyhow::Error::msg)?;
        let known: BTreeMap<String, String> =
            known.into_iter().map(|(a, c)| (key(&a), c)).collect();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for code in artists.iter().filter_map(|a| known.get(&key(&a.name))) {
            *counts.entry(code.clone()).or_default() += 1;
        }
        let unknown = counts.remove("").unwrap_or(0);
        let mut all: Vec<(String, usize)> = counts.into_iter().collect();
        all.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let c = Countries {
            all,
            artists: artists.len(),
            open: open.len(),
            unknown,
        };
        let progress = lock(&app.online.progress).clone();
        Ok(ui::library::countries(&app, &view, &c, &progress))
    });
    Ok(html(page.await?))
}

/// Starts or stops looking up all artists in the background.
pub(super) async fn look_up(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let start = field(&form, "action") == Some("start");
    blocking(move || {
        if !start {
            lock(&app.online.progress).stop = true;
        } else if app.fresh_view()?.config.online.enabled {
            let (_, open) = artists_without_country(&app)?;
            let mut p = lock(&app.online.progress);
            if !p.running && !open.is_empty() {
                *p = Progress {
                    running: true,
                    total: open.len(),
                    ..Progress::default()
                };
                drop(p);
                let worker = app.clone();
                let language = i18n::current();
                std::thread::Builder::new()
                    .name("countries".into())
                    .spawn(move || look_up_all(&worker, &open, language))?;
            }
        }
        Ok(Redirect::to("/library/countries").into_response())
    })
    .await
}

fn look_up_all(app: &App, artists: &[String], language: Option<&'static Language>) {
    let about = (
        text!("Look up where artists come from"),
        "/library/countries",
    );
    let _job = Background::begin(app, language, about, |o| activity::stopped(&o.progress));
    // a server that is down would be asked in vain for every single artist
    const FAILURES: usize = 5;
    let mut failures = 0;
    for artist in artists {
        let config = app.view().config.online.clone();
        if lock(&app.online.progress).stop || !config.enabled {
            break;
        }
        let files = lock(&app.db).files_of_artist(artist);
        let files = files.unwrap_or_default();
        let tracks = files.iter().filter_map(|(_, f)| f.track.as_ref().ok());
        let titles = tracks.flat_map(|t| [t.album.clone(), t.title.clone()]);
        let titles: BTreeSet<String> = titles.flatten().collect();
        let titles: Vec<String> = titles.into_iter().collect();
        let result = app.online.look_up_country(&config, artist, &titles);
        let mut p = lock(&app.online.progress);
        p.done += 1;
        failures = match &result {
            Ok(()) => 0,
            Err(_) => failures + 1,
        };
        if failures == FAILURES {
            p.error = result.err();
            break;
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct FindQuery {
    pub q: String,
}

impl FindQuery {
    fn words(&self) -> String {
        const LONGEST: usize = 200;
        self.q.trim().chars().take(LONGEST).collect()
    }
}

/// Searching for artists who are not in the library.
pub(super) async fn find(State(app): State<Arc<App>>, Query(q): Query<FindQuery>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        Ok(ui::library::find(&app, &view, &q.words()))
    });
    Ok(html(page.await?))
}

/// Links on other websites do not make groovelint ask anybody.
fn from_elsewhere(headers: &HeaderMap) -> bool {
    let from = headers.get("sec-fetch-site").map(HeaderValue::as_bytes);
    !matches!(from, None | Some(b"same-origin" | b"none"))
}

/// Which one it is at MusicBrainz, as far as that is known without asking.
fn id_of(app: &App, config: &Online, name: &str) -> Option<String> {
    let chosen = config.artists.get(name).cloned();
    chosen.or_else(|| app.online.known_artist(config, name).map(|a| a.id))
}

/// What MusicBrainz has found, which the script loads into the page.
pub(super) async fn found(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(q): Query<FindQuery>,
) -> Reply {
    let part = blocking(move || {
        let config = app.fresh_view()?.config.online.clone();
        let words = q.words();
        if !config.enabled || words.is_empty() || from_elsewhere(&headers) {
            return Ok(maud::html! {});
        }
        let all = match app.online.find_artists(&config, &words) {
            Ok(all) => all,
            Err(e) => return Ok(ui::library::not_searched(&words, &e)),
        };
        let own = lock(&app.db).overview(Kind::Artist, "")?;
        let own: BTreeMap<String, Item> = own.into_iter().map(|i| (key(&i.name), i)).collect();
        // somebody else may have the same name
        let mine = |c: &Candidate| {
            let item = own.get(&key(&c.name))?;
            let same = id_of(&app, &config, &item.name).is_none_or(|id| id == c.id);
            same.then(|| item.clone())
        };
        let all: Vec<_> = all.into_iter().map(|c| (mine(&c), c)).collect();
        Ok(ui::library::found(&all))
    });
    Ok(html(part.await?))
}

fn files(app: &App, s: &Subject) -> Result<Vec<(i64, File)>> {
    let db = lock(&app.db);
    Ok(match s.kind {
        Kind::Artist => db.files_of_artist(&s.name)?,
        Kind::Album => db.files_of_album(&s.name, &s.artist)?,
        Kind::Genre => db.files_of_genre(&s.name)?,
    })
}

pub(super) async fn show(State(app): State<Arc<App>>, Query(s): Query<Subject>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let mut files = files(&app, &s)?;
        if let (Kind::Artist, Some(id)) = (s.kind, musicbrainz::id(&s.id)) {
            // since the search, there may be something of them
            let same = || id_of(&app, &view.config.online, &s.name).is_none_or(|i| i == id);
            if !files.is_empty() && same() {
                let to = ui::library::url(s.kind, &s.name, "");
                return Ok(Redirect::to(&to).into_response());
            }
            let s = Subject { id, ..s };
            return Ok(html(ui::library::newcomer(&app, &view, &s)).into_response());
        }
        if s.kind == Kind::Album {
            files.sort_by_cached_key(|(l, f)| {
                let folder = album_folder(&f.path).to_path_buf();
                (*l, folder, order_of(f), f.path.clone())
            });
        }
        if files.is_empty() {
            let text = t!("There is nothing of it in your library (any more).");
            let page = ui::message(t!("Not found"), text);
            return Ok((StatusCode::NOT_FOUND, html(page)).into_response());
        }
        let (albums, single) = albums(&files);
        let single: Vec<usize> = single
            .into_iter()
            .filter_map(|f| files.iter().position(|o| std::ptr::eq(o, f)))
            .collect();
        let folders: BTreeSet<(i64, &Path)> = files
            .iter()
            .filter_map(|(l, f)| Some((*l, f.path.parent()?)))
            .collect();
        let near = |a: &&crate::report::AlbumReport| {
            let folder = Path::new(&a.folder);
            // discs lie one level below
            let mut all = folders.iter().filter(|(l, _)| *l == a.library_id);
            all.any(|(_, f)| *f == folder || (!a.folder.is_empty() && f.parent() == Some(folder)))
        };
        let problems = view.report.albums.iter().filter(near);
        let problems = problems.map(|a| (a.library_id, a.folder.clone(), a.findings.len()));
        let db = lock(&app.db);
        let run = s.changed.map(|id| db.run(id)).transpose()?.flatten();
        let changed = run.map(|r| (r.id, r.count(Status::Done)));
        let genres = match s.kind {
            Kind::Album => db.overview(Kind::Genre, "")?,
            _ => Vec::new(),
        };
        drop(db);
        let stock = Stock {
            changed: changed.filter(|(_, n)| *n > 0),
            genres: genres.into_iter().map(|g| g.name).collect(),
            problems: problems.collect(),
            albums,
            single,
            files,
        };
        Ok(html(ui::library::show(&app, &view, &s, &stock)))
    })
    .await
}

/// The part from the internet, which the script loads into the page.
pub(super) async fn online(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(s): Query<Subject>,
) -> Reply {
    let part = blocking(move || {
        let config = app.fresh_view()?.config.online.clone();
        if !config.enabled {
            return Ok(ui::library::switched_off(&s));
        }
        // only for what is in the library or was found by a search of this page: this is
        // no open door to other servers
        let new = is_new(&s);
        let files = match new {
            true => Vec::new(),
            false => files(&app, &s)?,
        };
        if files.is_empty() && (!new || from_elsewhere(&headers)) {
            return Ok(maud::html! {});
        }
        Ok(match ask(&app, &config, &s, &files) {
            Err(e) => ui::library::failed(&s, &e),
            Ok(part) => {
                let state = app.online.state(&stored_name(&config, &s));
                let state = state.map_err(anyhow::Error::msg)?;
                maud::html! { (part) @if let Some(state) = state { (ui::library::age(&s, &state)) } }
            }
        })
    });
    Ok(html(part.await?))
}

/// An artist who is not in the library, but known by an ID.
fn is_new(s: &Subject) -> bool {
    s.kind == Kind::Artist && musicbrainz::id(&s.id).is_some()
}

/// Under which name the cache knows it.
fn stored_name(config: &Online, s: &Subject) -> String {
    if let (Kind::Artist, Some(id)) = (s.kind, musicbrainz::id(&s.id)) {
        return cache_name("new", config, &id);
    }
    match s.kind {
        Kind::Artist => cache_name("artist", config, &s.name),
        Kind::Album => cache_name("album", config, &album_name(&s.artist, &s.name)),
        Kind::Genre => cache_name("genre", config, &s.name),
    }
}

/// What the internet knows, from the cache or by asking.
fn ask(
    app: &App,
    config: &Online,
    s: &Subject,
    files: &[(i64, File)],
) -> std::result::Result<maud::Html, String> {
    let tracks = || files.iter().filter_map(|(_, f)| f.track.as_ref().ok());
    if let (Kind::Artist, Some(id)) = (s.kind, musicbrainz::id(&s.id)) {
        let found = app.online.new_artist(config, &id);
        return found.map(|f| ui::library::artist(app, s, &f, &[]));
    }
    match s.kind {
        Kind::Artist => {
            let titles = tracks().flat_map(|t| [t.album.clone(), t.title.clone()]);
            let titles: BTreeSet<String> = titles.flatten().collect();
            let titles: Vec<String> = titles.into_iter().collect();
            let found = app.online.artist(config, &s.name, &titles);
            found.map(|f| ui::library::artist(app, s, &f, &albums(files).0))
        }
        Kind::Album => {
            let known = Known {
                title: s.name.clone(),
                artist: s.artist.clone(),
                release: tracks().find_map(|t| t.mb_release_id.clone()),
            };
            let found = app.online.album(config, &known);
            let own: Vec<&File> = files.iter().map(|(_, f)| f).collect();
            found.map(|f| {
                let present = match &f {
                    crate::online::Found::Hit(a) => about::present(a, &own),
                    _ => Vec::new(),
                };
                ui::library::album(app, &app.view().config, s, &f, &present)
            })
        }
        Kind::Genre => {
            let found = app.online.genre(config, &s.name);
            found.map(|f| ui::library::genre(s, &f))
        }
    }
}

/// Asks again for everything, or switches off what is running.
pub(super) async fn refresh(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let stop = field(&fields(&body), "action") == Some("stop");
    blocking(move || {
        if stop {
            lock(&app.online.refresh).stop = true;
        } else if app.fresh_view()?.config.online.enabled {
            start_refresh(&app, true)?;
        }
        Ok(Redirect::to("/settings#online").into_response())
    })
    .await
}

fn start_refresh(app: &Arc<App>, all: bool) -> Result<()> {
    let config = app.view().config.online.clone();
    let (old, _) = app.online.old(&config, all).map_err(anyhow::Error::msg)?;
    {
        let mut p = lock(&app.online.refresh);
        if p.running || old.is_empty() {
            return Ok(());
        }
        *p = Progress {
            running: true,
            total: old.len(),
            ..Progress::default()
        };
    }
    let app = app.clone();
    let language = i18n::current();
    std::thread::Builder::new()
        .name("refresh".into())
        .spawn(move || renew(&app, &old, language))?;
    Ok(())
}

/// Every hour, if the user wants that.
pub(super) fn keep_fresh(app: &Arc<App>) {
    const HOUR: Duration = Duration::from_secs(3600);
    std::thread::sleep(HOUR / 12);
    loop {
        let online = app.view().config.online.clone();
        if online.enabled && online.refresh && online.refresh_days > 0 {
            if let Err(e) = start_refresh(app, false) {
                eprintln!("groovelint: refreshing: {}", visible(&format!("{e:#}")));
            }
        }
        std::thread::sleep(HOUR);
    }
}

fn renew(app: &App, all: &[(String, String)], language: Option<&'static Language>) {
    let about = (
        text!("Refresh information from the internet"),
        "/settings#online",
    );
    let _job = Background::begin(app, language, about, |o| activity::stopped(&o.refresh));
    let mut failed = 0;
    for (kind, name) in all {
        let config = app.view().config.online.clone();
        if lock(&app.online.refresh).stop || !config.enabled {
            break;
        }
        let result = renew_one(app, &config, kind, name);
        let mut p = lock(&app.online.refresh);
        p.done += 1;
        if let Err(e) = result {
            p.error = Some(e);
            failed += 1;
            // without the internet there is no point in going on
            if failed == 5 {
                break;
            }
        } else {
            failed = 0;
        }
    }
}

fn renew_one(
    app: &App,
    config: &Online,
    kind: &str,
    name: &str,
) -> std::result::Result<(), String> {
    let new = |kind, name: &str, artist: &str| Subject {
        kind,
        name: name.to_owned(),
        artist: artist.to_owned(),
        id: String::new(),
        changed: None,
    };
    let possible: Vec<Subject> = match kind {
        "artist" => vec![new(Kind::Artist, name, "")],
        "genre" => vec![new(Kind::Genre, name, "")],
        // "AC / DC / Live": only one of them is in the library
        _ => name
            .match_indices(" / ")
            .map(|(i, m)| new(Kind::Album, &name[i + m.len()..], &name[..i]))
            .collect(),
    };
    let error = |e: anyhow::Error| format!("{e:#}");
    for s in &possible {
        let files = files(app, s).map_err(error)?;
        if files.is_empty() {
            continue;
        }
        let stored = stored_name(config, s);
        app.online.expire(&stored)?;
        ask(app, config, s, &files)?;
        let state = app.online.state(&stored)?;
        return state.and_then(|s| s.error).map_or(Ok(()), Err);
    }
    // it is not in the library any more
    app.online.forget(&cache_name(kind, config, name))
}

pub(super) async fn picture(State(app): State<Arc<App>>, Query(s): Query<Subject>) -> Reply {
    let data = blocking(move || {
        let config = &app.view().config.online;
        let name = stored_name(
            config,
            &Subject {
                kind: Kind::Artist,
                ..s
            },
        );
        Ok(app.online.picture(&name).ok().flatten())
    });
    Ok(send_image(data.await?, "private, max-age=3600"))
}

fn subject(form: &[(String, String)]) -> Subject {
    let get = |name: &str| field(form, name).unwrap_or_default().to_owned();
    Subject {
        kind: serde_json::from_value(get("kind").into()).unwrap_or_default(),
        name: get("name"),
        artist: get("artist"),
        id: get("id_of"),
        changed: None,
    }
}

/// The first language of the browser, such as "de" from "de-DE,de;q=0.9,en;q=0.8".
fn language(headers: &HeaderMap) -> Option<String> {
    let all = headers.get(header::ACCEPT_LANGUAGE)?.to_str().ok()?;
    let first = all.split([',', ';', '-']).next()?.trim().to_lowercase();
    let good = first.len() == 2 && first.bytes().all(|b| b.is_ascii_lowercase());
    good.then_some(first)
}

/// Switching on, choosing the right one, asking again.
pub(super) async fn change(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Reply {
    let form = fields(&body);
    let language = language(&headers);
    blocking(move || {
        let s = subject(&form);
        let to = match field(&form, "find") {
            Some(words) => ui::library::find_url(words),
            None => ui::library::url_of(&s),
        };
        let name = match s.kind {
            Kind::Album => album_name(&s.artist, &s.name),
            _ => s.name.clone(),
        };
        match field(&form, "action") {
            Some("on") => app.change_config(|c| {
                c.online.enabled = true;
                // nobody has chosen one yet
                if let ("en", Some(l)) = (c.online.language.as_str(), language) {
                    c.online.language = l;
                }
            })?,
            Some("choose") if !is_new(&s) => {
                let typed = field(&form, "id").unwrap_or_default();
                // nothing typed means: none of these
                let id = match typed {
                    "" => Some(String::new()),
                    t => musicbrainz::id(t),
                };
                let Some(id) = id else {
                    let text = t!("Please paste an address such as https://musicbrainz.org/artist/… or the ID at its end.");
                    let page = ui::message(t!("This is no MusicBrainz address"), text);
                    return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
                };
                app.change_config(|c| {
                    let map = match s.kind {
                        Kind::Album => &mut c.online.albums,
                        _ => &mut c.online.artists,
                    };
                    match field(&form, "automatic") {
                        Some(_) => map.remove(&name),
                        None => map.insert(name.clone(), id),
                    };
                })?;
            }
            // the old answer stays until there is a new one
            _ => {
                let name = stored_name(&app.view().config.online, &s);
                app.online.expire(&name).map_err(anyhow::Error::msg)?;
                return Ok(Redirect::to(&to).into_response());
            }
        }
        let name = stored_name(&app.view().config.online, &s);
        app.online.forget(&name).map_err(anyhow::Error::msg)?;
        if s.kind == Kind::Artist && !is_new(&s) {
            let forgotten = app.online.forget_country(&s.name);
            forgotten.map_err(anyhow::Error::msg)?;
        }
        Ok(Redirect::to(&to).into_response())
    })
    .await
}
