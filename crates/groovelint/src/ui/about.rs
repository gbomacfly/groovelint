//! The facts about an album, beside its cover.

use super::*;
use crate::online::{self, countries, musicbrainz, Known};
use crate::server::about::{at_hand, known, origin, present, About, Asked};
use groovelint_core::i18n::tr;
use groovelint_core::overview::Kind as Of;
use groovelint_core::t;

/// Of several values, for example the composers of a compilation.
const MOST: usize = 5;

fn values(all: &[String]) -> Html {
    html! {
        @for (i, v) in all.iter().take(MOST).enumerate() { @if i > 0 { ", " } (visible(v)) }
        @if all.len() > MOST { " " (t!("and {} more", all.len() - MOST)) }
    }
}

/// The flag leads to everything from there.
pub fn flag(code: &str) -> Html {
    library::country(code)
}

/// Where it was released: one of the names of countries, or such as "Europe".
fn place(code: &str) -> Html {
    let name = tr(countries::name(code));
    html! { (countries::flag(code)) " " @if name.is_empty() { (visible(code)) } @else { (name) } }
}

/// "GB" or "United Kingdom" have a value, "" has none.
fn empty(h: &Html) -> bool {
    h.clone().into_string().trim().is_empty()
}

struct Rows(Vec<(&'static str, Html)>);

impl Rows {
    /// What the tags say; if they say nothing, what MusicBrainz says, with a mark.
    fn add(&mut self, name: &'static str, own: Html, other: Option<Html>) {
        let value = match (empty(&own), other.filter(|o| !empty(o))) {
            (false, _) => own,
            (true, Some(o)) => html! {
                (o) " " span .source title=(t!("Not in your files. MusicBrainz knows it, perhaps from another edition.")) { "MusicBrainz" }
            },
            (true, None) => return,
        };
        self.0.push((name, value));
    }
}

fn text(v: &str) -> Html {
    html! { (visible(v)) }
}

/// "1991", "1991, 1993", or from – to if there are many.
fn dates(all: &[String]) -> Html {
    match all {
        [first, .., last] if all.len() > 2 => {
            let year = |d: &str| d.get(..4).unwrap_or(d).to_owned();
            text(&format!("{}–{}", year(first), year(last)))
        }
        _ => values(all),
    }
}

pub fn facts(c: &Config, a: &About, asked: Option<&Asked>) -> Html {
    let online = asked.and_then(|a| a.entry.as_ref());
    let other = |f: &dyn Fn(&online::Album) -> Html| online.map(f);
    let mut rows = Rows(Vec::new());
    rows.add(t!("Released"), dates(&a.dates), other(&|o| text(&o.date)));
    // only worth a line if it says something new
    let first: Vec<String> = match a.original.as_slice() {
        [] => online.map(|o| o.date.clone()).into_iter().collect(),
        own => own.to_vec(),
    };
    let year = |d: &String| d.get(..4).map(str::to_owned);
    let differs = !a.dates.is_empty()
        && first
            .iter()
            .any(|o| !o.is_empty() && !a.dates.iter().any(|d| year(d) == year(o)));
    if differs {
        let (own, other) = match a.original.is_empty() {
            true => (html! {}, Some(values(&first))),
            false => (values(&first), None),
        };
        rows.add(t!("First released"), own, other);
    }
    rows.add(
        t!("Type"),
        values(&a.kinds),
        other(&|o| {
            text(
                &[&*o.kind, &*o.extra]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        }),
    );
    rows.add(
        t!("Label"),
        values(&a.labels),
        other(&|o| {
            let mut names: Vec<String> = o.labels.iter().map(|l| l.0.clone()).collect();
            names.dedup();
            values(&names)
        }),
    );
    rows.add(
        t!("Catalogue number"),
        values(&a.catalog),
        other(&|o| {
            let numbers = o.labels.iter().map(|l| l.1.clone());
            values(&numbers.filter(|n| !n.is_empty()).collect::<Vec<_>>())
        }),
    );
    rows.add(t!("Barcode"), values(&a.barcode), None);
    rows.add(t!("Medium"), values(&a.media), other(&|o| text(&o.format)));
    let codes = html! { @for (i, code) in a.countries.iter().take(MOST).enumerate() { @if i > 0 { ", " } (place(code)) } };
    rows.add(
        t!("Released in"),
        codes,
        other(&|o| {
            if o.country.is_empty() {
                html! {}
            } else {
                place(&o.country)
            }
        }),
    );
    let genres = html! {
        @for (i, g) in a.genres.iter().take(MOST).enumerate() {
            @if i > 0 { ", " }
            @if c.has(Feature::Library) { a href=(library::url(Of::Genre, g, "")) { (visible(g)) } } @else { (visible(g)) }
        }
        @if a.genres.len() > MOST { " " (t!("and {} more", a.genres.len() - MOST)) }
    };
    rows.add(t!("Genre"), genres, other(&|o| values(&o.genres)));
    rows.add(t!("Composer"), values(&a.composers), None);

    // discs: from the tags or the names of folders
    let numbered = a.discs.iter().filter(|d| d.number > 0).count();
    let several = numbered > 1;
    let split = |f: &dyn Fn(&crate::server::about::Disc) -> String| {
        let parts: Vec<String> = a.discs.iter().map(f).collect();
        html! { @if several { " " span .muted { "(" (parts.join(" + ")) ")" } } }
    };
    let discs = match (numbered as u32, a.all_discs) {
        (0, None) => html! {},
        (n, Some(all)) if n.max(1) < all => html! { (t!("{} of {}", n.max(1), all)) },
        (n, _) => html! { (n.max(1)) },
    };
    rows.add(
        t!("Discs"),
        discs,
        other(&|o| {
            let number =
                |t: &online::Track| t.number.split_once('-').and_then(|n| n.0.parse().ok());
            let most: Option<u32> = o.tracks.iter().filter_map(number).max();
            html! { @if !o.tracks.is_empty() { (most.unwrap_or(1)) } }
        }),
    );
    let tracks = html! {
        @if a.tracks > 0 {
            @match a.all_tracks {
                Some(all) if (a.tracks as u32) < all => (t!("{} of {}", a.tracks, all)),
                _ => (a.tracks),
            }
            (split(&|d| d.tracks.to_string()))
        }
    };
    rows.add(t!("Tracks"), tracks, None);
    let length = html! { @if a.length > 0 { (library::long(a.length)) (split(&|d| library::long(d.length))) } };
    rows.add(t!("Length"), length, None);
    if let Some((low, high)) = a.bpm {
        rows.add("BPM", html! { (low) @if low < high { "–" (high) } }, None);
    }
    let types = a.types.iter().map(|(name, n)| match a.types.len() {
        1 => name.clone(),
        _ => format!("{n} × {name}"),
    });
    let mut files: Vec<String> = types.collect();
    files.extend(a.bitrate.map(|b| t!("{} kbit/s on average", b)));
    // of one of them: with several types, it says little
    if let (Some(s), 1) = (&a.sound, a.types.len()) {
        files.extend(s.rate.map(|r| t!("{} kHz", f64::from(r) / 1000.0)));
        files.extend(s.bits.map(|b| t!("{} bit", b)));
    }
    files.push(bytes(a.bytes));
    rows.add(t!("Files"), text(&files.join(", ")), None);
    if let Some((from, to)) = a.added {
        let (from, to) = (files::day(from), files::day(to));
        rows.add(
            t!("Added"),
            html! { (from) @if from != to { " – " (to) } },
            None,
        );
    }
    rows.add(t!("Copyright"), values(&a.copyright), None);
    html! { dl .facts { @for (name, value) in &rows.0 { div { dt { (name) } dd { (value) } } } } }
}

fn of_album(lib: &Library, album: &Album<'_>) -> About {
    let files: Vec<_> = album.files.iter().map(|f| (&*lib.path, *f)).collect();
    About::new(&files)
}

/// Artist and facts. `asked`: the answer, if the internet was asked just now.
pub fn album(
    app: &App,
    c: &Config,
    lib: &Library,
    album: &Album<'_>,
    asked: Option<&Asked>,
) -> Html {
    let key = known(album);
    let at_hand = match (&key, asked) {
        (Some(k), None) => at_hand(app, c, k),
        _ => None,
    };
    let asked = asked.or(at_hand.as_ref());
    let code = album.artist.as_deref().and_then(|a| origin(app, a));
    html! {
        @if let Some(artist) = &album.artist {
            p {
                @if c.has(Feature::Library) {
                    a href=(library::url(library::ARTIST, artist, "")) { (visible(artist)) }
                    @if let Some(code) = &code { " " (flag(code)) }
                } @else { (visible(artist)) }
            }
        }
        (facts(c, &of_album(lib, album), asked))
        @if let Some(entry) = asked.and_then(|a| a.entry.as_ref()) { (missing(app, album.artist.as_deref().unwrap_or(&entry.artist), entry, &present(entry, &album.files))) }
        @if let Some(k) = &key { (links(c, k, asked.and_then(|a| a.entry.as_ref()))) }
        @if let (Some(k), true) = (&key, c.has(Feature::Library)) { (more(k, asked, c.online.enabled)) }
    }
}

/// Which tracks are not there, by their names.
fn missing(app: &App, artist: &str, entry: &online::Album, present: &[bool]) -> Html {
    let gone: Vec<_> = entry
        .tracks
        .iter()
        .zip(present)
        .filter(|(_, p)| !**p)
        .map(|(t, _)| t)
        .collect();
    // nothing in common: rather another album
    if gone.is_empty() || gone.len() == present.len() {
        return html! {};
    }
    html! {
        details .discography open {
            summary { (t!("Missing: {} track|Missing: {} tracks", gone.len())) " " span .muted { (t!("of {}, as MusicBrainz lists the album. Other editions may have others.", present.len())) } }
            ol .tracks {
                @for t in gone {
                    li .missing {
                        span .number { (visible(&t.number)) }
                        span .name { (visible(&t.title)) }
                        span .muted { @if t.length_ms > 0 { (duration(t.length_ms as _)) } }
                        (prowlarr::icons(app, artist, &t.title, &entry.title))
                    }
                }
            }
            (prowlarr::hint(app))
        }
    }
}

/// Pages about an album: those that MusicBrainz knows, and a search where it knows none.
pub fn links(c: &Config, k: &Known, entry: Option<&online::Album>) -> Html {
    let mut all: Vec<(String, String)> = Vec::new();
    let page = entry.and_then(|a| Some(a.text.as_ref()?.page.clone()));
    let page = page.filter(|p| p.starts_with("https://") || p.starts_with("http://"));
    all.extend(page.map(|p| ("Wikipedia".to_owned(), p)));
    // the tags may name the very release
    let own = k.release.as_deref().and_then(musicbrainz::id);
    let on = match (entry, own) {
        (Some(a), _) if !a.id.is_empty() => Some(format!("release-group/{}", a.id)),
        (_, Some(id)) => Some(format!("release/{id}")),
        _ => None,
    };
    all.extend(on.map(|p| {
        (
            "MusicBrainz".to_owned(),
            format!("https://musicbrainz.org/{p}"),
        )
    }));
    all.extend(entry.into_iter().flat_map(|a| a.links.iter().cloned()));
    let words = format!("{} {}", k.artist, k.title);
    let words = words.trim();
    let language = c.online.language.split('-').next().unwrap_or_default();
    let language = match language.bytes().all(|b| b.is_ascii_lowercase()) && language.len() > 1 {
        true => language,
        false => "en",
    };
    let search = [
        (
            "Wikipedia",
            format!(
                "https://{language}.wikipedia.org/w/index.php?{}",
                query(&[("search", words)])
            ),
        ),
        (
            "MusicBrainz",
            format!(
                "https://musicbrainz.org/search?{}",
                query(&[("type", "release_group"), ("query", words)])
            ),
        ),
        (
            "Discogs",
            format!(
                "https://www.discogs.com/search/?{}",
                query(&[("type", "master"), ("q", words)])
            ),
        ),
    ];
    let search = search
        .iter()
        .filter(|(name, _)| !all.iter().any(|(n, _)| n == name));
    html! {
        nav .chips aria-label=(t!("Links")) {
            @for (name, to) in &all { a href=(to) target="_blank" rel="noreferrer" { (tr(name)) } }
            @for (name, to) in search {
                a href=(to) target="_blank" rel="noreferrer" title=(t!("Opens a search there")) { (t!("Search on {}", name)) }
            }
        }
    }
}

/// Under the facts: the way to everything else, and what is missing.
fn more(k: &Known, asked: Option<&Asked>, enabled: bool) -> Html {
    let to = library::url(Of::Album, &k.title, &k.artist);
    html! {
        p .muted {
            @match asked {
                None => { (t!("Looking it up …")) " " }
                Some(Asked { error: Some(e), .. }) => { span data-again { (visible(e)) ". " } }
                Some(Asked { choose: true, .. }) => { (t!("MusicBrainz knows several albums like this.")) " " a href=(to) { (t!("Choose the right one")) } ". " }
                _ => {}
            }
            a href=(to) { (t!("More about this album")) }
            @if !enabled { ". " (t!("Missing facts can come from the internet: switch it on in the")) " " a href="/settings#online" { (t!("settings")) } "." }
        }
    }
}

/// Whether the script should ask for the rest.
pub fn open(app: &App, c: &Config, album: &Album<'_>) -> bool {
    known(album).is_some_and(|k| at_hand(app, c, &k).is_none())
}
