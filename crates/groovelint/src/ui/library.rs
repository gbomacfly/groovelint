//! Pages for artists, albums and genres.

use super::*;
use crate::online::{self, countries, Candidate, Found, Progress, Text};
use crate::server::library::{Countries, LibraryQuery, Stock, Subject, CARDS};
use groovelint_core::overview::{Item, Kind as Of, Owned};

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

fn large(library: i64, path: &std::path::Path) -> Html {
    let q = query(&[
        ("lib", &library.to_string()),
        ("path", &path.to_string_lossy()),
        ("large", "1"),
    ]);
    html! { img src={ "/thumb?" (q) } alt="" width="160" height="160" loading="lazy" decoding="async"; }
}

fn tracks(n: usize) -> String {
    match n {
        1 => "1 track".to_owned(),
        n => format!("{n} tracks"),
    }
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
        "Library",
        html! {
            (header(app, view, "/library"))
            main .wide {
                h1 { "Library" }
                (tabs(Some(q.view), &q.q, &q.country))
                @if !q.country.is_empty() {
                    p .row .from {
                        span { "From " strong { (countries::name(&q.country)) } " " (countries::flag(&q.country)) ", as far as looked up" }
                        a href={ "/library?" (query(&[("view", name_of(q.view)), ("q", &q.q)])) } { "Show all countries" }
                    }
                }
                form .search {
                    input type="hidden" name="view" value=(name_of(q.view));
                    @if !q.country.is_empty() { input type="hidden" name="country" value=(q.country); }
                    input type="search" name="q" value=(q.q) placeholder="Search" aria-label="Search";
                    button { "Search" }
                }
                @if all.is_empty() { p { "Nothing found." } }
                @else { p .muted { (all.len()) } }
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
                    nav .pages aria-label="Pages" {
                        @if current > 0 { a href=(link(q.view, current - 1)) { "Previous" } }
                        span { "Page " (current + 1) " of " (pages) }
                        @if current + 1 < pages { a href=(link(q.view, current + 1)) { "Next" } }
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
        @if files.len() > TRACKS { p .muted { "… and " (files.len() - TRACKS) " more" } }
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
            h2 { @if kind == Of::Genre { "Genres" } @else { "Artists" } }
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
            main .wide {
                p { a href={ "/library?view=" (name_of(s.kind)) } {
                    @match s.kind { Of::Artist => "All artists", Of::Album => "All albums", Of::Genre => "All genres" }
                } }
                div .subject {
                    @if let (Of::Album, Some((lib, f))) = (s.kind, cover) { div .portrait { (large(*lib, &f.path)) } }
                    div {
                        h1 { (visible(&s.name)) }
                        @if !s.artist.is_empty() { p { "by " a href=(url(Of::Artist, &s.artist, "")) { (visible(&s.artist)) } } }
                        p .muted {
                            "In your library: " (tracks(files.len()))
                            @if s.kind != Of::Album && !stock.albums.is_empty() { ", " (stock.albums.len()) @if stock.albums.len() == 1 { " album" } @else { " albums" } }
                            @if let (Some(a), Some(b)) = (years.first(), years.last()) { ", " (a) @if a != b { "–" (b) } }
                            @if length > 0 { ", " (long(length)) }
                        }
                        @let smart = smart_list(app, s);
                        div .actions {
                            @if let Some(to) = browse(app, s) { a .button href=(to) { "Show in the file browser" } }
                            @if let Some(to) = smart { a .button href=(to) { "Smart playlist" } }
                        }
                    }
                }
                section #online data-src={ "/library/online?" (part) } aria-live="polite" {
                    @if view.config.online.enabled {
                        p .muted { "Looking it up …" }
                        noscript { p { a href={ "/library/online?" (part) } { "Show what the internet knows" } } }
                    } @else { (switched_off(s)) }
                }
                @if s.kind == Of::Album {
                    h2 { "Your tracks" }
                    (track_list(app, &files.iter().collect::<Vec<_>>(), s.artist.is_empty()))
                    @for (lib, f) in files.iter().filter(|(_, f)| f.sheet.is_some()).take(20) {
                        @if let Some(l) = app.libraries.iter().find(|l| l.id == *lib) {
                            (songs(&view.config, *lib, f, &songs_of(&l.path, f)))
                        }
                    }
                } @else if !stock.albums.is_empty() {
                    h2 { "Your albums" }
                    (own_albums(s, &stock.albums))
                }
                @if s.kind != Of::Album && !stock.single.is_empty() {
                    h2 { "Tracks without an album" }
                    (track_list(app, &stock.single.iter().map(|i| &files[*i]).collect::<Vec<_>>(), s.kind == Of::Genre))
                }
                @if s.kind == Of::Genre { (values(files, Of::Artist, "")) }
                @if s.kind != Of::Genre { (values(files, Of::Genre, "")) }
                @if !stock.problems.is_empty() {
                    h2 { "Problems" }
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
        0..=119 => format!("{} min", minutes.max(1)),
        _ => format!("{} h {} min", minutes / 60, minutes % 60),
    }
}

// ---- from the internet

fn hidden(s: &Subject) -> Html {
    html! {
        input type="hidden" name="kind" value=(name_of(s.kind));
        input type="hidden" name="name" value=(s.name);
        input type="hidden" name="artist" value=(s.artist);
    }
}

pub fn switched_off(s: &Subject) -> Html {
    html! {
        form .notice .row method="post" action="/library/online" {
            (hidden(s))
            span {
                "groovelint can show what MusicBrainz and Wikipedia know. For this, names of artists, albums and genres "
                "are sent there, but only of the pages you open."
            }
            button name="action" value="on" { "Switch on" }
        }
    }
}

/// From when the information is, and a button for new information.
pub fn age(s: &Subject, state: &online::State) -> Html {
    html! {
        div .age .muted {
            span { "Information from " (files::day(state.made))
                @if let Some(e) = &state.error { ". It could not be renewed: " (visible(e)) }
            }
            (again(s, "Refresh"))
        }
    }
}

fn again(s: &Subject, text: &str) -> Html {
    html! {
        form method="post" action="/library/online" { (hidden(s)) button name="action" value="again" { (text) } }
    }
}

pub fn failed(s: &Subject, error: &str) -> Html {
    html! { div .notice .row { span { "Nothing could be looked up: " (visible(error)) } (again(s, "Try again")) } }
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
                        button name="id" value=(c.id) { "This one" }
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
            label { "Or paste its address from " a href="https://musicbrainz.org/search" target="_blank" rel="noreferrer" { "MusicBrainz" }
                input type="text" name="id" placeholder={ "https://musicbrainz.org/" (entity) "/…" } autocomplete="off";
            }
            div .actions {
                button { "Use this" }
                button name="automatic" value="1" { "Decide automatically" }
            }
            p .muted { "An empty field means: it is not on MusicBrainz." }
        }
    }
}

fn not_found(s: &Subject) -> Html {
    html! {
        details .online {
            summary { "Nothing found on the internet. Do you know better?" }
            @if s.kind == Of::Genre { (again(s, "Look again")) } @else { (choice(s, &[])) }
        }
    }
}

fn choose(s: &Subject, all: &[Candidate]) -> Html {
    html! {
        section .online {
            h2 { "Which one is it?" }
            p .muted { "groovelint remembers your choice." }
            (choice(s, all))
        }
    }
}

fn trouble(t: Option<&String>) -> Html {
    html! { @if let Some(t) = t { p .muted { "No text from Wikipedia: " (visible(t)) } } }
}

fn wikipedia(t: &Text) -> Html {
    html! {
        p lang=(t.language) { (visible(&t.text)) }
        p .muted {
            "Text: "
            @if t.page.starts_with("https://") || t.page.starts_with("http://") {
                a href=(t.page) target="_blank" rel="noreferrer" { "Wikipedia (" (t.language) "), “" (visible(&t.title)) "”" }
            } @else { "Wikipedia (" (t.language) "), “" (visible(&t.title)) "”" }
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
fn country(code: &str) -> Html {
    let (name, flag) = (countries::name(code), countries::flag(code));
    let about = format!("Everything from {name} in your library");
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
        "Countries",
        html! {
            (header(app, view, "/library/countries"))
            main .wide {
                h1 { "Library" }
                (tabs(None, "", ""))
                p .muted {
                    "Where artists come from is not in your files, MusicBrainz knows it. Looked up so far: "
                    (c.artists - c.open) " of " (c.artists) " artists"
                    @if c.unknown > 0 { ", " (c.unknown) " of them without a clear answer" }
                    "."
                }
                @if p.running {
                    div #lookup .notice .row {
                        span { "Looking up artists: " (p.done) " of " (p.total) ". You can leave this page." }
                        form method="post" action="/library/countries" { button name="action" value="stop" { "Stop" } }
                    }
                } @else if !online {
                    p .notice { "This needs information from the internet. Switch it on in the " a href="/settings" { "settings" } "." }
                } @else if c.open > 0 {
                    @if let Some(e) = &p.error { p .notice { "Stopped: " (visible(e)) } }
                    form .notice .row method="post" action="/library/countries" {
                        span {
                            "The names of the other " (c.open) " artists are sent to MusicBrainz, about one per second. That takes at least "
                            (long(c.open as i64 * 1100)) "."
                        }
                        button name="action" value="start" { "Look them up" }
                    }
                }
                ul .countries {
                    @for (code, n) in &c.all {
                        li { a href=(country_url(Of::Artist, code)) {
                            span .big { (countries::flag(code)) } span .name { (countries::name(code)) } span .muted { (n) }
                        } }
                    }
                }
            }
        },
    )
}

fn tabs(on: Option<Of>, q: &str, country: &str) -> Html {
    let link = |kind: Of| {
        let q = query(&[("view", name_of(kind)), ("q", q), ("country", country)]);
        format!("/library?{q}")
    };
    html! {
        nav .chips aria-label="Show" {
            @for (kind, title) in [(Of::Artist, "Artists"), (Of::Album, "Albums"), (Of::Genre, "Genres")] {
                // a genre has no country
                @if kind != Of::Genre || country.is_empty() { a .on[on == Some(kind)] href=(link(kind)) { (title) } }
            }
            a .on[on.is_none()] href="/library/countries" { "Countries" }
        }
    }
}

/// The homepage comes first, then MusicBrainz, where everything here is from.
fn links(all: &[(String, String)], entity: &str, id: &str) -> Html {
    let (home, others): (Vec<_>, Vec<_>) = all.iter().partition(|(n, _)| n == "Homepage");
    let link = |name: &str, to: &str| {
        html! { a href=(to) target="_blank" rel="noreferrer" { (name) } }
    };
    html! {
        nav .chips aria-label="Links" {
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
            summary .muted { "Not the right one, or out of date?" }
            (again(s, "Look again"))
            @if s.kind != Of::Genre { (choice(s, &[])) }
        }
    }
}

pub fn artist(s: &Subject, found: &Found<online::Artist>, owned: &[Owned]) -> Html {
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
        "Person" => ("Born", "Died"),
        _ => ("Founded", "Until"),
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
        "yes".to_owned()
    } else {
        a.end.clone()
    };
    html! {
        section .online {
            div .subject {
                @if let Some(t) = a.text.as_ref().filter(|t| !t.picture.is_empty()) {
                    a .portrait href=(t.page) target="_blank" rel="noreferrer" title="Source and licence of the picture" {
                        img .cover src={ "/library/picture?" (query(&[("name", &s.name)])) } alt=(a.name);
                    }
                }
                div {
                    @if !a.about.is_empty() { p { strong { (visible(&a.about)) } } }
                    @if let Some(t) = &a.text { (wikipedia(t)) }
                    (trouble(a.trouble.as_ref()))
                    (facts(&[
                        (born, plain(&a.begin)),
                        (died, plain(&ended)),
                        ("From", html! { (visible(&from)) @if !from.is_empty() { " " } (country(&a.country)) }),
                        ("Members", plain(&names(&a.members))),
                        ("Related", plain(&names(&a.related))),
                        ("Genres", plain(&a.genres.join(", "))),
                    ]))
                    (links(&a.links, "artist", &a.id))
                }
            }
            (discography(s, &a.groups, owned))
            (wrong(s))
        }
    }
}

/// All releases; those in the library lead there, the others to MusicBrainz.
fn discography(s: &Subject, groups: &[online::Group], owned: &[Owned]) -> Html {
    let own: BTreeMap<String, &Owned> = owned.iter().map(|o| (key(&o.title), o)).collect();
    let mut kinds: BTreeMap<(usize, &str), Vec<&online::Group>> = BTreeMap::new();
    for g in groups {
        let order = ["Album", "EP", "Single"]
            .iter()
            .position(|k| *k == g.kind)
            .unwrap_or(3);
        let kind = match (order, g.extra.is_empty()) {
            (_, false) => (4, "Live, compilations, remixes"),
            (0, _) => (0, "Albums"),
            (1, _) => (1, "EPs"),
            (2, _) => (2, "Singles"),
            _ => (3, "Other"),
        };
        kinds.entry(kind).or_default().push(g);
    }
    html! {
        @if !kinds.is_empty() {
            h2 { "Discography" }
            @for ((order, title), list) in &kinds {
                @let there = list.iter().filter(|g| own.contains_key(&key(&g.title))).count();
                details .discography open[*order == 0] {
                    summary { (title) " " span .muted { (there) " of " (list.len()) " in your library" } }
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
                            }
                        }
                    }
                }
            }
        }
    }
}

pub fn album(s: &Subject, found: &Found<online::Album>, titles: &[String]) -> Html {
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
    let own: BTreeSet<String> = titles.iter().map(|t| key(t)).collect();
    let there = a
        .tracks
        .iter()
        .filter(|t| own.contains(&key(&t.title)))
        .count();
    html! {
        section .online {
            @if let Some(t) = &a.text { (wikipedia(t)) }
            (trouble(a.trouble.as_ref()))
            (facts(&[
                ("Artist", plain(&a.artist)),
                ("Released", plain(&a.date)),
                ("Type", plain(&kind)),
                ("Label", plain(&labels.join(", "))),
                ("Country", html! { @if !a.country.is_empty() { (countries::name(&a.country)) " " (countries::flag(&a.country)) } }),
                ("Format", plain(&a.format)),
                ("Editions", plain(&if a.releases > 1 { a.releases.to_string() } else { String::new() })),
                ("Genres", plain(&a.genres.join(", "))),
            ]))
            (links(&a.links, "release-group", &a.id))
            @if !a.tracks.is_empty() {
                details .discography open[there < a.tracks.len()] {
                    summary { "Track list " span .muted { (there) " of " (a.tracks.len()) " in your library" } }
                    ol .tracks {
                        @for t in &a.tracks {
                            li .missing[!own.contains(&key(&t.title))] {
                                span .number { (visible(&t.number)) }
                                span .name { (visible(&t.title)) }
                                span .muted { @if t.length_ms > 0 { (duration(t.length_ms as _)) } }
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
