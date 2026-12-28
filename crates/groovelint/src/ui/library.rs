//! Pages for artists, albums and genres.

use super::*;
use crate::online::{self, countries, Candidate, Found, Progress, Text};
use crate::server::files::{shared, MAX_FILES};
use crate::server::library::{Countries, LibraryQuery, Stock, Subject, CARDS};
use groovelint_core::edit::Field;
use groovelint_core::i18n::tr;
use groovelint_core::overview::{Item, Kind as Of, Owned};
use groovelint_core::t;

pub const ARTIST: Of = Of::Artist;
/// Tracks listed on a page.
const TRACKS: usize = 200;

fn name_of(kind: Of) -> &'static str {
    match kind {
        Of::Artist => "artist",
        Of::Album => "album",
        Of::Genre => "genre",
    }
}

pub fn url(kind: Of, name: &str, artist: &str) -> String {
    let q = query(&[("kind", name_of(kind)), ("name", name), ("artist", artist)]);
    format!("/library/show?{q}")
}

/// Also of artists who are not in the library.
pub fn url_of(s: &Subject) -> String {
    let mut url = url(s.kind, &s.name, &s.artist);
    if !s.id.is_empty() {
        url += "&";
        url += &query(&[("id", &s.id)]);
    }
    url
}

pub fn find_url(words: &str) -> String {
    match query(&[("q", words)]) {
        q if words.is_empty() || q.is_empty() => "/library/find".to_owned(),
        q => format!("/library/find?{q}"),
    }
}

fn large(library: i64, path: &std::path::Path) -> Html {
    let q = query(&[
        ("lib", &library.to_string()),
        ("path", &path.to_string_lossy()),
        ("large", "1"),
    ]);
    html! { img src={ "/thumb?" (q) } alt="" width="160" height="160" loading="lazy" decoding="async"; }
}

fn tracks(n: usize) -> String {
    t!("{} track|{} tracks", n)
}

pub fn index(app: &App, view: &View, q: &LibraryQuery, all: &[Item]) -> Html {
    let pages = all.len().div_ceil(CARDS).max(1);
    let current = q.page.min(pages - 1);
    let link = |kind: Of, page: usize| {
        let page = if page == 0 {
            String::new()
        } else {
            page.to_string()
        };
        format!(
            "/library?{}",
            query(&[("view", name_of(kind)), ("q", &q.q), ("page", &page)])
        )
    };
    page(
        t!("Library"),
        html! {
            (header(app, view, "/library"))
            main .wide {
                h1 { (t!("Library")) }
                (tabs(Tab::Of(q.view), &q.q, &q.country))
                @if !q.country.is_empty() {
                    p .row .from {
                        span { (t!("From")) " " strong { (tr(countries::name(&q.country))) } " " (t!("{}, as far as looked up", countries::flag(&q.country))) }
                        a href={ "/library?" (query(&[("view", name_of(q.view)), ("q", &q.q)])) } { (t!("Show all countries")) }
                    }
                }
                form .search {
                    input type="hidden" name="view" value=(name_of(q.view));
                    @if !q.country.is_empty() { input type="hidden" name="country" value=(q.country); }
                    input type="search" name="q" value=(q.q) placeholder=(t!("Search")) aria-label=(t!("Search"));
                    button { (t!("Search")) }
                }
                @if all.is_empty() { p { (t!("Nothing found.")) } }
                @if all.is_empty() && q.view == Of::Artist && !q.q.trim().is_empty() {
                    p { a href=(find_url(q.q.trim())) { (t!("Look for “{}” outside your library", visible(q.q.trim()))) } }
                }
                @if !all.is_empty() { p .muted { (all.len()) } }
                ul .cards-of {
                    @for i in all.iter().skip(current * CARDS).take(CARDS) {
                        li { a href=(url(q.view, &i.name, &i.artist)) {
                            (large(i.library, &i.path))
                            strong { (visible(&i.name)) }
                            @if !i.artist.is_empty() { span { (visible(&i.artist)) } }
                            span .muted { (tracks(i.files)) }
                        } }
                    }
                }
                @if pages > 1 {
                    nav .pages aria-label=(t!("Pages")) {
                        @if current > 0 { a href=(link(q.view, current - 1)) { (t!("Previous")) } }
                        span { (t!("Page {} of {}", current + 1, pages)) }
                        @if current + 1 < pages { a href=(link(q.view, current + 1)) { (t!("Next")) } }
                    }
                }
            }
        },
    )
}

fn smart_list(app: &App, s: &Subject) -> Option<String> {
    let on = app.view().config.has(Feature::Playlists);
    on.then(|| smart::start(name_of(s.kind), &s.name)).flatten()
}

fn browse(app: &App, s: &Subject) -> Option<String> {
    app.view().config.has(Feature::Files).then(|| {
        let view = name_of(s.kind);
        format!("/files?{}", query(&[("view", view), ("value", &s.name)]))
    })
}

fn track_list(app: &App, files: &[&(i64, File)], with_artist: bool) -> Html {
    let open = app.view().config.has(Feature::Files);
    html! {
        ol .tracks {
            @for (lib, f) in files.iter().take(TRACKS) {
                @let path = f.path.to_string_lossy();
                @let t = f.track.as_ref().ok();
                @let name = t.and_then(|t| t.title.clone());
                @let name = name.unwrap_or_else(|| path.rsplit('/').next().unwrap_or(&path).to_owned());
                li {
                    (play_button(&app.view().config, *lib, f))
                    span .number { (t.filter(|_| f.sheet.is_none()).and_then(|t| t.track_number.as_deref()).map(visible).unwrap_or_default()) }
                    span .name {
                        @if open { a href=(files::file_url(*lib, &path)) { (visible(&name)) } } @else { (visible(&name)) }
                        @if let (true, Some(a)) = (with_artist, t.and_then(|t| t.artist.as_deref())) {
                            " " a .muted href=(url(Of::Artist, a, "")) { (visible(a)) }
                        }
                    }
                    span .muted { @if let Some(t) = t { (duration(t.duration_ms)) } }
                }
            }
        }
        @if files.len() > TRACKS { p .muted { (t!("… and {} more", files.len() - TRACKS)) } }
    }
}

/// The most frequent values with links.
fn values(files: &[(i64, File)], kind: Of, without: &str) -> Html {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for t in files.iter().filter_map(|(_, f)| f.track.as_ref().ok()) {
        let text = match kind {
            Of::Genre => t.genre.as_deref(),
            _ => t.album_artist.as_deref().or(t.artist.as_deref()),
        };
        for v in text
            .into_iter()
            .flat_map(|v| v.split('\0'))
            .filter(|v| !v.is_empty())
        {
            *counts.entry(v).or_default() += 1;
        }
    }
    counts.retain(|v, _| key(v) != key(without));
    let mut all: Vec<(&str, usize)> = counts.into_iter().collect();
    all.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    html! {
        @if !all.is_empty() {
            h2 { @if kind == Of::Genre { (t!("Genres")) } @else { (t!("Artists")) } }
            nav .chips {
                @for (v, n) in all.iter().take(40) { a href=(url(kind, v, "")) { (visible(v)) " " span { (n) } } }
            }
        }
    }
}

pub fn show(app: &App, view: &View, s: &Subject, stock: &Stock) -> Html {
    let files = &stock.files;
    let mut years: Vec<&str> = stock
        .albums
        .iter()
        .map(|a| a.year.as_str())
        .filter(|y| !y.is_empty())
        .collect();
    years.sort_unstable();
    let length: i64 = files
        .iter()
        .filter_map(|(_, f)| f.track.as_ref().ok())
        .map(|t| t.duration_ms)
        .sum();
    let part = query(&[
        ("kind", name_of(s.kind)),
        ("name", &s.name),
        ("artist", &s.artist),
    ]);
    // the picture of an artist comes from the internet, everything else has a cover
    let cover = files
        .iter()
        .find(|(_, f)| f.track.as_ref().is_ok_and(|t| t.embedded_pictures > 0))
        .or(files.first());
    page(
        &s.name,
        html! {
            (header(app, view, "/library"))
            main .wide data-live {
                p { a href={ "/library?view=" (name_of(s.kind)) } {
                    @match s.kind { Of::Artist => (t!("All artists")), Of::Album => (t!("All albums")), Of::Genre => (t!("All genres")) }
                } }
                div .subject {
                    @if let (Of::Album, Some((lib, f))) = (s.kind, cover) { div .portrait { (large(*lib, &f.path)) } }
                    div {
                        h1 { (visible(&s.name)) }
                        @if !s.artist.is_empty() { p { (t!("by")) " " a href=(url(Of::Artist, &s.artist, "")) { (visible(&s.artist)) } @if let Some(code) = crate::server::about::origin(app, &s.artist) { " " (country(&code)) } } }
                        p .muted {
                            (t!("In your library: {}", tracks(files.len())))
                            @if s.kind != Of::Album && !stock.albums.is_empty() { ", " (t!("{} album|{} albums", stock.albums.len())) }
                            @if let (Some(a), Some(b)) = (years.first(), years.last()) { ", " (a) @if a != b { "–" (b) } }
                            @if length > 0 { ", " (long(length)) }
                        }
                        @if s.kind == Of::Album {
                            @let of = |l: i64| app.libraries.iter().find(|x| x.id == l).map(|x| &*x.path);
                            @let known: Vec<_> = files.iter().filter_map(|(l, f)| Some((of(*l)?, f))).collect();
                            (about::facts(&view.config, &crate::server::about::About::new(&known), None))
                        }
                        @let smart = smart_list(app, s);
                        div .actions {
                            @if let Some(to) = browse(app, s) { a .button href=(to) { (t!("Show in the file browser")) } }
                            @if let Some(to) = smart { a .button href=(to) { (t!("Smart playlist")) } }
                        }
                    }
                }
                @if let Some((run, n)) = stock.changed {
                    form .notice .row method="post" action={ "/changes/" (run) } role="status" {
                        span { (t!("{} file changed.|{} files changed.", n)) }
                        button name="action" value="undo" { (t!("Undo")) }
                        a href={ "/changes/" (run) } { (t!("Show changes")) }
                    }
                }
                @if s.kind == Of::Album { (edit_album(app, view, s, stock)) }
                section #online data-src={ "/library/online?" (part) } aria-live="polite" {
                    @if view.config.online.enabled {
                        p .muted { (t!("Looking it up …")) }
                        noscript { p { a href={ "/library/online?" (part) } { (t!("Show what the internet knows")) } } }
                    } @else {
                        @if s.kind == Of::Album {
                            @let release = files.iter().find_map(|(_, f)| f.track.as_ref().ok()?.mb_release_id.clone());
                            (about::links(&view.config, &online::Known { title: s.name.clone(), artist: s.artist.clone(), release }, None))
                        }
                        (switched_off(s))
                    }
                }
                @if s.kind == Of::Album {
                    h2 { (t!("Your tracks")) }
                    (track_list(app, &files.iter().collect::<Vec<_>>(), s.artist.is_empty()))
                    @for (lib, f) in files.iter().filter(|(_, f)| f.sheet.is_some()).take(20) {
                        @if let Some(l) = app.libraries.iter().find(|l| l.id == *lib) {
                            (songs(&view.config, *lib, f, &songs_of(&l.path, f)))
                        }
                    }
                } @else if !stock.albums.is_empty() {
                    h2 { (t!("Your albums")) }
                    (own_albums(s, &stock.albums))
                }
                @if s.kind != Of::Album && !stock.single.is_empty() {
                    h2 { (t!("Tracks without an album")) }
                    (track_list(app, &stock.single.iter().map(|i| &files[*i]).collect::<Vec<_>>(), s.kind == Of::Genre))
                }
                @if s.kind == Of::Genre { (values(files, Of::Artist, "")) }
                @if s.kind != Of::Genre { (values(files, Of::Genre, "")) }
                @if !stock.problems.is_empty() {
                    h2 { (t!("Problems")) }
                    ul .files {
                        @for (lib, folder, n) in stock.problems.iter().take(50) {
                            li { a href=(folder_url(*lib, folder)) { (folder_name(folder)) } ": " (n) }
                        }
                    }
                }
            }
            (player(&view.config))
        },
    )
}

/// Tags that all tracks of an album have in common, to change them at once.
fn edit_album(app: &App, view: &View, s: &Subject, stock: &Stock) -> Html {
    const FIELDS: [Field; 4] = [Field::Genre, Field::Date, Field::Album, Field::AlbumArtist];
    let readable = stock.files.iter().filter(|(_, f)| f.track.is_ok());
    let files: Vec<&(i64, File)> = readable.collect();
    if files.is_empty() || files.len() > MAX_FILES || !view.config.has(Feature::Files) {
        return html! {};
    }
    let writable = |id: i64| {
        let library = app.libraries.iter().find(|l| l.id == id);
        library.is_some_and(|l| view.config.may_write(&l.path))
    };
    let locked = !files.iter().all(|(l, _)| writable(*l));
    let tags: Vec<&File> = files.iter().map(|(_, f)| f).collect();
    html! {
        details .edit-album {
            summary .button { (t!("Change tags of all tracks")) }
            form method="post" action="/files/change" autocomplete="off" {
                input type="hidden" name="back" value="album";
                input type="hidden" name="by" value=(s.artist);
                @for (lib, f) in &files { input type="hidden" name="file" value={ (lib) ":" (f.path.to_string_lossy()) }; }
                @if locked {
                    p .notice { (t!("groovelint may not change files here yet. Allow it in the")) " " a href="/settings" { (t!("settings")) } "." }
                }
                div .fields {
                    @for (f, shown) in shared(&tags, &FIELDS) { (files::input(f, &shown, &format!("f-{}", f.id()), true)) }
                }
                datalist #genres { @for g in &stock.genres { option value=(g) {} } }
                p .hint { (t!("What you leave alone stays as it is. Several genres or artists: separate them with a semicolon.")) }
                div .row {
                    button .primary name="action" value="save" disabled[locked] { (t!("Save")) }
                    button name="action" value="preview" disabled[locked] { (t!("Preview")) }
                }
            }
        }
    }
}

fn own_albums(s: &Subject, albums: &[Owned]) -> Html {
    html! {
        ul .cards-of {
            @for a in albums {
                // tracks on albums of somebody else
                @let artist = if a.artist.is_empty() && s.kind == Of::Artist { &s.name } else { &a.artist };
                li { a href=(url(Of::Album, &a.title, artist)) {
                    (large(a.library, &a.path))
                    strong { (visible(&a.title)) }
                    @if key(artist) != key(&s.name) { span { (visible(artist)) } }
                    span .muted { @if !a.year.is_empty() { (visible(&a.year)) ", " } (tracks(a.files)) }
                } }
            }
        }
    }
}

pub(super) fn long(ms: i64) -> String {
    let minutes = ms / 60_000;
    match minutes {
        0..=119 => t!("{} min", minutes.max(1)),
        _ => t!("{} h {} min", minutes / 60, minutes % 60),
    }
}

// ---- from the internet

fn hidden(s: &Subject) -> Html {
    html! {
        input type="hidden" name="kind" value=(name_of(s.kind));
        input type="hidden" name="name" value=(s.name);
        input type="hidden" name="artist" value=(s.artist);
        @if !s.id.is_empty() { input type="hidden" name="id_of" value=(s.id); }
    }
}

/// Searches MusicBrainz for artists who are not in the library.
pub fn find(app: &App, view: &View, words: &str) -> Html {
    let online = view.config.online.enabled;
    page(
        t!("Find new artists"),
        html! {
            (header(app, view, "/library/find"))
            main .wide {
                h1 { (t!("Library")) }
                (tabs(Tab::New, "", ""))
                p .muted { (t!("Look for artists you have nothing of yet, and see what they have made. What you type is sent to MusicBrainz.")) }
                @if online {
                    form .search {
                        input type="search" name="q" value=(words) placeholder=(t!("Name of an artist")) aria-label=(t!("Name of an artist")) autofocus[words.is_empty()];
                        button { (t!("Search")) }
                    }
                    @if !words.is_empty() {
                        @let part = format!("/library/found?{}", query(&[("q", words)]));
                        section #online data-src=(part) aria-live="polite" {
                            p .muted { (t!("Looking it up …")) }
                            noscript { p { a href=(part) { (t!("Show what the internet knows")) } } }
                        }
                    }
                } @else {
                    form .notice .row method="post" action="/library/online" {
                        input type="hidden" name="find" value=(words);
                        span { (t!("This needs information from the internet, from MusicBrainz and Wikipedia.")) }
                        button name="action" value="on" { (t!("Switch on")) }
                    }
                }
            }
        },
    )
}

/// Everybody who was found, with what the library has of them.
pub fn found(all: &[(Option<Item>, Candidate)]) -> Html {
    html! {
        @if all.is_empty() { p { (t!("Nothing found.")) } }
        ul .hits {
            @for (mine, c) in all {
                @let to = match mine {
                    Some(i) => url(Of::Artist, &i.name, ""),
                    None => url_of(&Subject { kind: Of::Artist, name: c.name.clone(), id: c.id.clone(), ..Subject::default() }),
                };
                li {
                    a href=(to) { (visible(&c.name)) }
                    @if !c.about.is_empty() { small { (visible(&c.about)) } }
                    @if let Some(i) = mine { small { strong { (t!("In your library: {}", tracks(i.files))) } } }
                }
            }
        }
    }
}

pub fn not_searched(words: &str, error: &str) -> Html {
    html! { div .notice .row data-again {
        span { (t!("Nothing could be looked up: {}", visible(error))) }
        a .button href=(find_url(words)) { (t!("Try again")) }
    } }
}

/// The page of an artist of whom there is nothing in the library.
pub fn newcomer(app: &App, view: &View, s: &Subject) -> Html {
    let part = query(&[("kind", "artist"), ("name", &s.name), ("id", &s.id)]);
    page(
        &s.name,
        html! {
            (header(app, view, "/library/find"))
            main .wide {
                p { a href=(find_url(&s.name)) { (t!("Find new artists")) } }
                h1 { (visible(&s.name)) }
                p .muted { (t!("You have nothing of this artist yet.")) }
                section #online data-src={ "/library/online?" (part) } aria-live="polite" {
                    @if view.config.online.enabled {
                        p .muted { (t!("Looking it up …")) }
                        noscript { p { a href={ "/library/online?" (part) } { (t!("Show what the internet knows")) } } }
                    } @else { (switched_off(s)) }
                }
            }
        },
    )
}

pub fn switched_off(s: &Subject) -> Html {
    html! {
        form .notice .row method="post" action="/library/online" {
            (hidden(s))
            span {
                (t!("groovelint can show what MusicBrainz and Wikipedia know. For this, names of artists, albums and genres are sent there, but only of the pages you open."))
            }
            button name="action" value="on" { (t!("Switch on")) }
        }
    }
}

/// From when the information is, and a button for new information.
pub fn age(s: &Subject, state: &online::State) -> Html {
    html! {
        div .age .muted {
            span { (t!("Information from {}", files::day(state.made)))
                @if let Some(e) = &state.error { (t!(". It could not be renewed: {}", visible(e))) }
            }
            (again(s, t!("Refresh")))
        }
    }
}

fn again(s: &Subject, text: &str) -> Html {
    html! {
        form method="post" action="/library/online" { (hidden(s)) button name="action" value="again" { (text) } }
    }
}

pub fn failed(s: &Subject, error: &str) -> Html {
    html! { div .notice .row data-again { span { (t!("Nothing could be looked up: {}", visible(error))) } (again(s, t!("Try again"))) } }
}

/// Everything that could be meant, and a field for the right one.
fn choice(s: &Subject, all: &[Candidate]) -> Html {
    let entity = if s.kind == Of::Album {
        "release-group"
    } else {
        "artist"
    };
    html! {
        form .candidates method="post" action="/library/online" {
            (hidden(s))
            input type="hidden" name="action" value="choose";
            ul {
                @for c in all {
                    li {
                        button name="id" value=(c.id) { (t!("This one")) }
                        span {
                            a href={ "https://musicbrainz.org/" (entity) "/" (c.id) } target="_blank" rel="noreferrer" { (visible(&c.name)) }
                            @if !c.about.is_empty() { " " span .muted { (visible(&c.about)) } }
                        }
                    }
                }
            }
        }
        form .candidates method="post" action="/library/online" {
            (hidden(s))
            input type="hidden" name="action" value="choose";
            label { (t!("Or paste its address from")) " " a href="https://musicbrainz.org/search" target="_blank" rel="noreferrer" { "MusicBrainz" }
                input type="text" name="id" placeholder={ { "https://musicbrainz.org/" (entity) "/…" } } autocomplete="off";
            }
            div .actions {
                button { (t!("Use this")) }
                button name="automatic" value="1" { (t!("Decide automatically")) }
            }
            p .muted { (t!("An empty field means: it is not on MusicBrainz.")) }
        }
    }
}

fn not_found(s: &Subject) -> Html {
    html! {
        details .online {
            summary { (t!("Nothing found on the internet. Do you know better?")) }
            @if s.kind == Of::Genre || !s.id.is_empty() { (again(s, t!("Look again"))) } @else { (choice(s, &[])) }
        }
    }
}

fn choose(s: &Subject, all: &[Candidate]) -> Html {
    html! {
        section .online {
            h2 { (t!("Which one is it?")) }
            p .muted { (t!("groovelint remembers your choice.")) }
            (choice(s, all))
        }
    }
}

fn trouble(t: Option<&String>) -> Html {
    html! { @if let Some(t) = t { p .muted { (t!("No text from Wikipedia: {}", visible(t))) } } }
}

fn wikipedia(t: &Text) -> Html {
    html! {
        p lang=(t.language) { (visible(&t.text)) }
        p .muted {
            (t!("Text:")) " "
            @if t.page.starts_with("https://") || t.page.starts_with("http://") {
                a href=(t.page) target="_blank" rel="noreferrer" { (t!("Wikipedia ({}), “{}”", t.language, visible(&t.title))) }
            } @else { (t!("Wikipedia ({}), “{}”", t.language, visible(&t.title))) }
            ", " a href="https://creativecommons.org/licenses/by-sa/4.0/" target="_blank" rel="noreferrer" { "CC BY-SA 4.0" }
        }
    }
}

fn plain(text: &str) -> Html {
    html! { (visible(text)) }
}

fn facts(all: &[(&str, Html)]) -> Html {
    html! {
        dl .facts { @for (name, value) in all.iter().filter(|(_, v)| !v.clone().into_string().trim().is_empty()) { dt { (name) } dd { (value) } } }
    }
}

/// The flag leads to everything from there; its name stands for fonts without flags.
pub(super) fn country(code: &str) -> Html {
    let (name, flag) = (tr(countries::name(code)), countries::flag(code));
    let about = t!("Everything from {} in your library", name);
    html! {
        @if !code.is_empty() {
            a .flag href=(country_url(Of::Artist, code)) title=(about) aria-label=(about) {
                @if flag.is_empty() { "(" (code) ")" }
                @else { (flag) }
            }
        }
    }
}

fn country_url(kind: Of, code: &str) -> String {
    format!(
        "/library?{}",
        query(&[("view", name_of(kind)), ("country", code)])
    )
}

pub fn countries(app: &App, view: &View, c: &Countries, p: &Progress) -> Html {
    let online = view.config.online.enabled;
    page(
        t!("Countries"),
        html! {
            (header(app, view, "/library/countries"))
            main .wide {
                h1 { (t!("Library")) }
                (tabs(Tab::Countries, "", ""))
                p .muted {
                    (t!("Where artists come from is not in your files, MusicBrainz knows it. Looked up so far: {} of {} artists", c.artists - c.open, c.artists))
                    @if c.unknown > 0 { (t!(", {} of them without a clear answer", c.unknown)) }
                    "."
                }
                @if p.running {
                    div #lookup .notice .row {
                        span { (t!("Looking up artists: {} of {}. You can leave this page.", p.done, p.total)) }
                        form method="post" action="/library/countries" { button name="action" value="stop" { (t!("Stop")) } }
                    }
                } @else if !online {
                    p .notice { (t!("This needs information from the internet. Switch it on in the")) " " a href="/settings" { (t!("settings")) } "." }
                } @else if c.open > 0 {
                    @if let Some(e) = &p.error { p .notice { (t!("Stopped: {}", visible(e))) } }
                    form .notice .row method="post" action="/library/countries" {
                        span {
                            (t!("The names of the other {} artists are sent to MusicBrainz, about one per second. That takes at least {}.", c.open, long(c.open as i64 * 1100)))
                        }
                        button name="action" value="start" { (t!("Look them up")) }
                    }
                }
                ul .countries {
                    @for (code, n) in &c.all {
                        li { a href=(country_url(Of::Artist, code)) {
                            span .big { (countries::flag(code)) } span .name { (tr(countries::name(code))) } span .muted { (n) }
                        } }
                    }
                }
            }
        },
    )
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Of(Of),
    Countries,
    New,
}

fn tabs(on: Tab, q: &str, country: &str) -> Html {
    let link = |kind: Of| {
        let q = query(&[("view", name_of(kind)), ("q", q), ("country", country)]);
        format!("/library?{q}")
    };
    html! {
        nav .chips aria-label=(t!("Show")) {
            @for (kind, title) in [(Of::Artist, t!("Artists")), (Of::Album, t!("Albums")), (Of::Genre, t!("Genres"))] {
                // a genre has no country
                @if kind != Of::Genre || country.is_empty() { a .on[on == Tab::Of(kind)] href=(link(kind)) { (title) } }
            }
            a .on[on == Tab::Countries] href="/library/countries" { (t!("Countries")) }
            a .on[on == Tab::New] href=(find_url(if on == Tab::Of(Of::Artist) { q } else { "" })) { (t!("Find new artists")) }
        }
    }
}

/// The homepage comes first, then MusicBrainz, where everything here is from.
fn links(all: &[(String, String)], entity: &str, id: &str) -> Html {
    let (home, others): (Vec<_>, Vec<_>) = all.iter().partition(|(n, _)| n == "Homepage");
    let link = |name: &str, to: &str| {
        html! { a href=(to) target="_blank" rel="noreferrer" { (tr(name)) } }
    };
    html! {
        nav .chips aria-label=(t!("Links")) {
            @for (name, to) in home { (link(name, to)) }
            (link("MusicBrainz", &format!("https://musicbrainz.org/{entity}/{id}")))
            @for (name, to) in others { (link(name, to)) }
        }
    }
}

/// Below everything: where it is from and what to do if it is wrong.
fn wrong(s: &Subject) -> Html {
    html! {
        details {
            summary .muted { (t!("Not the right one, or out of date?")) }
            (again(s, t!("Look again")))
            @if s.kind != Of::Genre && s.id.is_empty() { (choice(s, &[])) }
        }
    }
}

pub fn artist(app: &App, s: &Subject, found: &Found<online::Artist>, owned: &[Owned]) -> Html {
    let a = match found {
        Found::Hit(a) => a,
        Found::Choose(all) => return choose(s, all),
        Found::Nothing => return not_found(s),
    };
    let from = match (a.begin_area.as_str(), a.area.as_str()) {
        ("", area) => area.to_owned(),
        (begin, area) if area.is_empty() || area == begin => begin.to_owned(),
        (begin, area) => format!("{begin}, {area}"),
    };
    let (born, died) = match a.kind.as_str() {
        "Person" => (t!("Born"), t!("Died")),
        _ => (t!("Founded"), t!("Until")),
    };
    let names = |list: &[(String, String)]| {
        let one = |(n, y): &(String, String)| {
            if y.is_empty() {
                n.clone()
            } else {
                format!("{n} ({y})")
            }
        };
        list.iter().take(12).map(one).collect::<Vec<_>>().join(", ")
    };
    let ended = if a.ended && a.end.is_empty() {
        t!("yes").to_owned()
    } else {
        a.end.clone()
    };
    html! {
        section .online {
            div .subject {
                @if let Some(t) = a.text.as_ref().filter(|t| !t.picture.is_empty()) {
                    a .portrait href=(t.page) target="_blank" rel="noreferrer" title=(t!("Source and licence of the picture")) {
                        img .cover src={ "/library/picture?" (query(&[("name", &s.name), ("id", &s.id)])) } alt=(a.name);
                    }
                }
                div {
                    @if !a.about.is_empty() { p { strong { (visible(&a.about)) } } }
                    @if let Some(t) = &a.text { (wikipedia(t)) }
                    (trouble(a.trouble.as_ref()))
                    (facts(&[
                        (born, plain(&a.begin)),
                        (died, plain(&ended)),
                        (t!("From"), html! { (visible(&from)) @if !from.is_empty() { " " } (country(&a.country)) }),
                        (t!("Members"), plain(&names(&a.members))),
                        (t!("Related"), plain(&names(&a.related))),
                        (t!("Genres"), plain(&a.genres.join(", "))),
                    ]))
                    (links(&a.links, "artist", &a.id))
                }
            }
            (discography(app, s, &a.groups, owned))
            (wrong(s))
        }
    }
}

/// All releases; those in the library lead there, the others to MusicBrainz.
fn discography(app: &App, s: &Subject, groups: &[online::Group], owned: &[Owned]) -> Html {
    let own: BTreeMap<String, &Owned> = owned.iter().map(|o| (key(&o.title), o)).collect();
    let mut kinds: BTreeMap<(usize, &str), Vec<&online::Group>> = BTreeMap::new();
    for g in groups {
        let order = ["Album", "EP", "Single"]
            .iter()
            .position(|k| *k == g.kind)
            .unwrap_or(3);
        let kind = match (order, g.extra.is_empty()) {
            (_, false) => (4, t!("Live, compilations, remixes")),
            (0, _) => (0, t!("Albums")),
            (1, _) => (1, "EPs"),
            (2, _) => (2, t!("Singles")),
            _ => (3, t!("Other")),
        };
        kinds.entry(kind).or_default().push(g);
    }
    html! {
        @if !kinds.is_empty() {
            h2 { (t!("Discography")) }
            @for ((order, title), list) in &kinds {
                @let there = list.iter().filter(|g| own.contains_key(&key(&g.title))).count();
                details .discography open[*order == 0] {
                    summary { (title) " " span .muted { (t!("{} of {} in your library", there, list.len())) } }
                    ul {
                        @for g in list {
                            @let mine = own.get(&key(&g.title));
                            li .missing[mine.is_none()] {
                                span .muted { (g.date.get(..4).unwrap_or("–")) }
                                @if let Some(o) = mine {
                                    @let artist = if o.artist.is_empty() { &s.name } else { &o.artist };
                                    a href=(url(Of::Album, &o.title, artist)) { (visible(&g.title)) }
                                } @else {
                                    a href={ "https://musicbrainz.org/release-group/" (g.id) } target="_blank" rel="noreferrer" { (visible(&g.title)) }
                                }
                                @if !g.extra.is_empty() { span .muted { (visible(&g.extra)) } }
                                @if mine.is_none() { (prowlarr::icons(app, &s.name, "", &g.title)) }
                            }
                        }
                    }
                }
            }
        }
    }
}

pub fn album(
    app: &App,
    c: &Config,
    s: &Subject,
    found: &Found<online::Album>,
    present: &[bool],
) -> Html {
    let a = match found {
        Found::Hit(a) => a,
        Found::Choose(all) => return choose(s, all),
        Found::Nothing => return not_found(s),
    };
    let label = |(name, number): &(String, String)| match number.as_str() {
        "" => name.clone(),
        n => format!("{name} ({n})"),
    };
    let labels: Vec<String> = a.labels.iter().map(label).collect();
    let kind = match a.extra.as_str() {
        "" => a.kind.clone(),
        extra => format!("{}, {extra}", a.kind),
    };
    let there = present.iter().filter(|p| **p).count();
    html! {
        section .online {
            @if let Some(t) = &a.text { (wikipedia(t)) }
            (trouble(a.trouble.as_ref()))
            (facts(&[
                (t!("Artist"), plain(&a.artist)),
                (t!("Released"), plain(&a.date)),
                (t!("Type"), plain(&kind)),
                (t!("Label"), plain(&labels.join(", "))),
                (t!("Released in"), html! { @if !a.country.is_empty() { (tr(countries::name(&a.country))) " " (countries::flag(&a.country)) } }),
                (t!("Format"), plain(&a.format)),
                (t!("Editions"), plain(&if a.releases > 1 { a.releases.to_string() } else { String::new() })),
                (t!("Genres"), plain(&a.genres.join(", "))),
            ]))
            (about::links(c, &online::Known { title: s.name.clone(), artist: s.artist.clone(), release: None }, Some(a)))
            @if !a.tracks.is_empty() {
                details .discography open[there < a.tracks.len()] {
                    summary { (t!("Track list")) " " span .muted { (t!("{} of {} in your library", there, a.tracks.len())) } }
                    ol .tracks {
                        @for (t, there) in a.tracks.iter().zip(present) {
                            li .missing[!there] {
                                span .number { (visible(&t.number)) }
                                span .name { (visible(&t.title)) }
                                span .muted { @if t.length_ms > 0 { (duration(t.length_ms as _)) } }
                                @if !there { (prowlarr::icons(app, if s.artist.is_empty() { &a.artist } else { &s.artist }, &t.title, &a.title)) }
                            }
                        }
                    }
                }
            }
            (wrong(s))
        }
    }
}

pub fn genre(s: &Subject, found: &Found<Text>) -> Html {
    match found {
        Found::Hit(t) => html! { section .online { (wikipedia(t)) (wrong(s)) } },
        _ => not_found(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homepage_first() {
        let all = ["Bandcamp", "Homepage"].map(|n| (n.to_owned(), format!("https://{n}/")));
        let text = links(&all, "artist", "1").into_string();
        let place = |n: &str| text.find(&format!(">{n}<")).unwrap();
        assert!(place("Homepage") < place("MusicBrainz"));
        assert!(place("MusicBrainz") < place("Bandcamp"));
    }
}
