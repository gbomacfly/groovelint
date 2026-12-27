//! Smart playlists: rules, what fits at the moment, and exporting it.

use super::*;
use crate::server::smart::{Found, SHOWN};
use groovelint_core::db::Column;
use groovelint_core::i18n::tr;
use groovelint_core::playlist::auto::{Automatic, How, Rule, What};
use groovelint_core::playlist::Format;
use groovelint_core::{n, t};

/// Empty lines for more rules, for browsers without JavaScript.
const MORE: usize = 2;

/// To start with: title, what it is, and the address.
const IDEAS: [(&str, &str, &str); 5] = [
    (n!("New in the library"), n!("Added in the last 30 days, newest first"),
     "name=New+in+the+library&field=added&is=at_most&value=30&sort=added&descending=1"),
    (n!("Mix for two hours"), n!("Another one every day, at most 2 tracks by an artist"),
     "name=Mix+for+two+hours&field=genre&is=equal&value=Techno%3B+House&sort=random&minutes=120&per_artist=2"),
    (n!("A decade"), n!("Here the nineties, in order"),
     "name=Nineties&field=year&is=at_least&value=1990&field=year&is=at_most&value=1999&sort=date"),
    (n!("Full stick"), n!("As much as fits on 16 GB, in random order"),
     "name=Full+stick&field=minutes&is=at_most&value=10&sort=random&megabytes=15000"),
    (n!("Fits together"), n!("124 to 128 BPM in Am and the keys beside it"),
     "name=Fits+together&field=bpm&is=at_least&value=124&field=bpm&is=at_most&value=128&field=key&is=equal&value=8A%3B+7A%3B+9A%3B+8B&sort=bpm"),
];

pub fn url(name: &str) -> String {
    format!("/playlists/smart?{}", query(&[("edit", name)]))
}

/// A new one with a single rule.
pub fn start(field: &str, value: &str) -> Option<String> {
    // it would be taken for several values
    let good = !value.is_empty() && !value.contains(';');
    good.then(|| {
        let q = [
            ("name", value),
            ("field", field),
            ("is", "equal"),
            ("value", value),
        ];
        format!("/playlists/smart?{}", query(&q))
    })
}

fn id(v: &impl serde::Serialize) -> String {
    let v = serde_json::to_value(v).unwrap_or_default();
    v.as_str().unwrap_or_default().to_owned()
}

/// The rules in words.
fn words(a: &Automatic) -> String {
    let rule = |r: &Rule| {
        let what = What::ALL.iter().find(|(w, _)| *w == r.field);
        let how = How::ALL.iter().find(|(h, _)| *h == r.is);
        let (what, how) = (what.map_or("", |w| tr(w.1)), how.map_or("", |h| tr(h.1)));
        format!("{what} {how} {}", r.value).trim().to_owned()
    };
    let rules: Vec<String> = a.rules.iter().map(rule).collect();
    rules.join(&format!(" {} ", if a.any { t!("or") } else { t!("and") }))
}

/// The part of the page with all playlists.
pub fn overview(lists: &[Automatic], counts: &[(usize, i64)]) -> Html {
    html! {
        h2 #automatic { (t!("Smart playlists")) }
        p .muted { (t!("They fill themselves by rules, always with what is in the library now.")) }
        @if !lists.is_empty() {
            div .scroll { table .lists {
                thead { tr { th { (t!("Name")) } th { (t!("Tracks")) } th { (t!("Length")) } th { (t!("Rules")) } } }
                tbody {
                    @for (a, (n, ms)) in lists.iter().zip(counts) {
                        tr {
                            td { a href=(url(&a.name)) { (visible(&a.name)) } }
                            td { (n) }
                            td { @if *n > 0 { (library::long(*ms)) } }
                            td { (visible(&words(a))) }
                        }
                    }
                }
            } }
        }
        h3 { (t!("New smart playlist")) }
        ul .tiles {
            li { a href="/playlists/smart" { strong { (t!("Your own rules")) } small { (t!("Genre, artist, year, length, folder, age and more")) } } }
            @for (title, about, q) in IDEAS { li { a href={ "/playlists/smart?" (q) } { strong { (tr(title)) } small { (tr(about)) } } } }
        }
    }
}

fn number(title: &str, name: &str, value: impl std::fmt::Display) -> Html {
    let value = value.to_string();
    html! { label { (title) input type="number" name=(name) min="0" max="1000000" placeholder=(t!("any")) value=[(value != "0").then_some(value)]; } }
}

fn rule(r: &Rule) -> Html {
    html! {
        div .rules {
            select name="field" aria-label=(t!("Field")) { @for (w, title) in What::ALL { option value=(id(&w)) selected[w == r.field] { (tr(title)) } } }
            select name="is" aria-label=(t!("Comparison")) { @for (h, title) in How::ALL { option value=(id(&h)) selected[h == r.is] { (tr(title)) } } }
            input type="text" name="value" value=(r.value) aria-label=(t!("Value")) spellcheck="false" autocomplete="off" data-split=";";
            button .pick type="button" hidden title=(t!("Choose")) aria-label=(t!("Choose")) { "+" }
        }
    }
}

/// `old`: its name so far, empty for a new one.
pub fn page(app: &App, view: &View, a: &Automatic, old: &str, found: Option<&Found>) -> Html {
    let sorts = [
        (Column::Artist, t!("Artist")),
        (Column::Title, t!("Title")),
        (Column::Album, t!("Album")),
        (Column::AlbumArtist, t!("Album artist")),
        (Column::Genre, t!("Genre")),
        (Column::Date, t!("Date")),
        (Column::Added, t!("Added to the library")),
        (Column::Length, t!("Length")),
        (Column::Bpm, t!("BPM")),
        (Column::Key, t!("Key, around the wheel")),
        (Column::File, t!("Folder and file")),
    ];
    let empty = Rule {
        field: What::Genre,
        is: How::Equal,
        value: String::new(),
    };
    let rules = a.rules.iter().chain(std::iter::repeat_n(&empty, MORE));
    let writable = app.libraries.iter().any(|l| view.config.may_write(&l.path));
    super::page(
        if old.is_empty() {
            t!("New smart playlist")
        } else {
            old
        },
        html! {
            (header(app, view, "/playlists"))
            main {
                p { a href="/playlists#automatic" { (t!("All playlists")) } }
                h1 { @if old.is_empty() { (t!("New smart playlist")) } @else { (visible(old)) } }
                @if !old.is_empty() { (export(&view.config, old)) }
                div .cards .smart {
                    form #smart method="post" action="/playlists/automatic" {
                        input type="hidden" name="old" value=(old);
                        input type="hidden" name="form" value="1";
                        // Enter in a field saves
                        button .first-button name="action" value="save" tabindex="-1" aria-hidden="true" {}
                        fieldset {
                            legend { (t!("Rules")) }
                            label { (t!("Name")) input type="text" name="name" required value=(a.name) spellcheck="false" autocomplete="off"; }
                            label { (t!("Tracks that fit"))
                                select name="any" {
                                    option value="all" { (t!("all of these rules")) }
                                    option value="any" selected[a.any] { (t!("at least one of these rules")) }
                                }
                            }
                            div #rules { @for r in rules { (rule(r)) } }
                            p .muted { (t!("Several values with")) " " code { ";" } " " (t!("between them mean “one of these”:")) " " code { "Techno; House" } (t!(". Lines without a value do not count.")) }
                        }
                        fieldset {
                            legend { (t!("Order and size")) }
                            div .keep {
                                label { (t!("Order")) select name="sort" {
                                    @for (c, title) in sorts { option value=(id(&c)) selected[c == a.sort && !a.random] { (title) } }
                                    option value="random" selected[a.random] { (t!("Random, new every day")) }
                                } }
                                label .check { input type="checkbox" name="descending" value="1" checked[a.descending]; span { (t!("Reversed")) } }
                            }
                            div .keep {
                                (number(t!("Tracks at most"), "limit", a.limit))
                                (number(t!("Minutes at most"), "minutes", a.minutes))
                                (number(t!("MB at most"), "megabytes", a.megabytes))
                                (number(t!("Per artist at most"), "per_artist", a.per_artist))
                            }
                            label .check { input type="checkbox" name="file" value="1" checked[a.file];
                                span { (t!("Also as a file in the music folder")) br; span .muted {
                                    (t!("For players and media servers, updated after every scan and every change."))
                                    @if !writable { " " (t!("groovelint may not change files anywhere yet, so there will be none until you allow it in the settings.")) }
                                } }
                            }
                        }
                        div .actions {
                            button .primary name="action" value="save" { (t!("Save")) }
                            button #preview formmethod="get" formaction="/playlists/smart" formnovalidate { (t!("Show what fits")) }
                            @if !old.is_empty() {
                                button name="action" value="delete" formnovalidate { (t!("Delete")) }
                                @if a.file && writable { button name="action" value="remove" formnovalidate title=(t!("The file stays, and you can edit it")) { (t!("Turn into an ordinary playlist")) } }
                            }
                        }
                    }
                    section #found aria-live="polite" { (result(app, view, found)) }
                }
            }
            script src={ "/static/smart.js?" (VERSION) } defer {}
            (player(&view.config))
        },
    )
}

fn export(c: &Config, name: &str) -> Html {
    let list = |format: &str| {
        let q = [("kind", "smart"), ("values", name), ("format", format)];
        format!("/export/list?{}", query(&q))
    };
    let copy = query(&[("preset", "usb"), ("kind", "smart"), ("values", name)]);
    let form = query(&[("kind", "smart"), ("values", name)]);
    html! {
        @if c.has(Feature::Export) {
            div .actions {
                span .muted { (t!("Download as")) }
                @for f in Format::ALL { a .button href=(list(f.ending())) { (f.ending().to_uppercase()) } }
                a .button href=(list("excel")) { "CSV" }
                a .button href={ "/export?" (form) } { (t!("More formats, other paths")) }
                a .button href={ "/export/copy?" (copy) } { (t!("Copy the files")) }
            }
        }
    }
}

/// What fits at the moment.
pub fn result(app: &App, view: &View, found: Option<&Found>) -> Html {
    let several = app.libraries.len() > 1;
    html! {
        @match found {
            None => { p .muted { (t!("Enter a rule to see what fits.")) } }
            Some(Found::Wrong(e)) => { p .notice role="status" { (visible(e)) } }
            Some(Found::Files { files, total, ms, bytes: size }) => {
                p { strong { (t!("{} track|{} tracks", total)) } @if *total > 0 { ", " (library::long(*ms)) ", " (bytes(*size)) } }
                ol .entries {
                    @for (lib, f) in files {
                        li {
                            (play_button(&view.config, *lib, f))
                            span .name {
                                @if let Ok(t) = &f.track { strong { (tag(t.title.as_deref())) } " " span .muted { (tag(t.artist.as_deref())) } }
                                small { @let p = f.path.to_string_lossy(); @if several { (lib) ": " } (file_link(&view.config, *lib, &p, &p)) }
                            }
                            @if let Ok(t) = &f.track { span .muted { (duration(t.duration_ms)) } }
                        }
                    }
                }
                @if *total > SHOWN { p .muted { (t!("… and {} more", total - SHOWN)) } }
            }
        }
    }
}
