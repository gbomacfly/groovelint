//! Pages for playlists.

use super::*;
use crate::server::playlists::{short, Line, Row, Shown};
use groovelint_core::db::Column;
use groovelint_core::playlist::auto::{Automatic, How, Rule, What};
use groovelint_core::playlist::Format;
use std::path::Path;

/// Empty lines for more rules.
const MORE: usize = 2;

pub fn url(library: i64, path: &Path, run: Option<i64>) -> String {
    let run = run.map(|r| r.to_string()).unwrap_or_default();
    let q = query(&[
        ("lib", &library.to_string()),
        ("path", &path.to_string_lossy()),
        ("run", &run),
    ]);
    format!("/playlists/show?{q}")
}

pub fn formats(name: &str, chosen: Format, all: &[Format]) -> Html {
    html! {
        select name=(name) {
            @for f in all { option value=(f.ending()) selected[*f == chosen] { (f.ending().to_uppercase()) } }
        }
    }
}

pub fn index(app: &App, view: &View, rows: &[Row], counts: &[usize]) -> Html {
    let several = app.libraries.len() > 1;
    let lists = &view.config.playlists;
    let missing: usize = rows.iter().map(|r| r.missing).sum();
    page(
        "Playlists",
        html! {
            (header(app, view, "/playlists"))
            main {
                h1 { "Playlists" }
                p .muted {
                    "All M3U, M3U8, PLS and XSPF files in your music folders. To create one or add files, select them in the "
                    @if view.config.has(Feature::Files) { a href="/files" { "file browser" } } @else { "file browser" }
                    " and open “Add to a playlist”."
                }
                @if missing > 0 {
                    form .notice .row method="post" action="/playlists/repair" {
                        span { (missing) " entries lead nowhere. groovelint can look for the files under other names and in other folders. You see a preview first." }
                        button { "Repair all" }
                    }
                }
                @if rows.is_empty() { p { "There are no playlists yet." } }
                @else {
                    div .scroll { table .lists {
                        thead { tr { th { "Name" } th { "Tracks" } th { "Missing" } th { "File" } } }
                        tbody {
                            @for r in rows {
                                tr {
                                    td { a href=(url(r.library, &r.path, None)) { (visible(&short(&r.path))) } @if r.automatic { " " span .muted { "automatic" } } }
                                    td { @if r.error.is_none() { (r.entries) } }
                                    td { @if let Some(e) = &r.error { span .bad { (visible(e)) } } @else if r.missing > 0 { span .bad { (r.missing) } } }
                                    td .file { @if several { (r.library) ": " } (visible(&r.path.to_string_lossy())) }
                                }
                            }
                        }
                    } }
                }
                h2 #automatic { "Automatic playlists" }
                p .muted {
                    "They fill themselves by rules. groovelint writes them after every scan and every change. "
                    "Only for music folders in which it may change files."
                }
                div .cards {
                    @for (a, n) in lists.automatic.iter().zip(counts) {
                        details .add { summary { (visible(&a.name)) " " span .muted { (n) " tracks" } } (automatic(a, &a.name)) }
                    }
                    details .add open[lists.automatic.is_empty() && !rows.is_empty()] { summary { "New automatic playlist" } (automatic(&Automatic::default(), "")) }
                }
                h2 { "New playlists" }
                form .add method="post" action="/playlists/settings" {
                    label { "Folder, relative to the music folder" input type="text" name="folder" value=(lists.folder) spellcheck="false"; }
                    label { "Format" (formats("format", lists.format, &Format::ALL)) }
                    p .muted { "M3U8 fits most programs. Automatic playlists need M3U8 or M3U." }
                    button { "Save" }
                }
            }
        },
    )
}

fn id(v: &impl serde::Serialize) -> String {
    let v = serde_json::to_value(v).unwrap_or_default();
    v.as_str().unwrap_or_default().to_owned()
}

fn automatic(a: &Automatic, old: &str) -> Html {
    let sorts = [
        (Column::Artist, "Artist"),
        (Column::Title, "Title"),
        (Column::Album, "Album"),
        (Column::AlbumArtist, "Album artist"),
        (Column::Genre, "Genre"),
        (Column::Date, "Date"),
        (Column::Length, "Length"),
        (Column::File, "Folder and file"),
    ];
    let empty = Rule {
        field: What::Genre,
        is: How::Equal,
        value: String::new(),
    };
    let rules = a.rules.iter().chain(std::iter::repeat_n(&empty, MORE));
    html! {
        form method="post" action="/playlists/automatic" {
            input type="hidden" name="old" value=(old);
            label { "Name" input type="text" name="name" required value=(a.name) spellcheck="false"; }
            label { "Tracks that fit"
                select name="any" {
                    option value="all" { "all of these rules" }
                    option value="any" selected[a.any] { "at least one of these rules" }
                }
            }
            @for r in rules {
                div .rules {
                    select name="field" aria-label="Field" { @for (w, title) in What::ALL { option value=(id(&w)) selected[w == r.field] { (title) } } }
                    select name="is" aria-label="Comparison" { @for (h, title) in How::ALL { option value=(id(&h)) selected[h == r.is] { (title) } } }
                    input type="text" name="value" value=(r.value) aria-label="Value" spellcheck="false";
                }
            }
            p .muted { "Lines without a value do not count. After saving, there are new empty ones." }
            div .keep {
                label { "Sort by" select name="sort" { @for (c, title) in sorts { option value=(id(&c)) selected[c == a.sort] { (title) } } } }
                label { "At most" input type="number" name="limit" min="0" value=(a.limit) title="0 means all"; }
                label .check { input type="checkbox" name="descending" checked[a.descending]; span { "Reversed" } }
            }
            div .actions {
                button .primary name="action" value="save" { "Save" }
                @if !old.is_empty() { button name="action" value="remove" { "No longer automatic" } }
            }
        }
    }
}

pub fn show(app: &App, view: &View, s: &Shown) -> Html {
    let c = &view.config;
    let name = short(&s.path);
    let missing = s.lines.iter().filter(|l| l.missing).count();
    let sure = s.lines.iter().filter(|l| l.sure).count();
    let length: i64 = s
        .lines
        .iter()
        .filter_map(|l| l.file.as_ref()?.track.as_ref().ok())
        .map(|t| t.duration_ms)
        .sum();
    let locked = !c.may_write(&s.library.path);
    let fixed = locked || s.automatic.is_some();
    let lib = s.library.id.to_string();
    let path = s.path.to_string_lossy();
    page(
        &name,
        html! {
            (header(app, view, "/playlists"))
            main {
                p { a href="/playlists" { "All playlists" } }
                h1 { (visible(&name)) }
                p .path { (visible(&s.library.path.join(&s.path).to_string_lossy())) }
                p .muted { (s.lines.len()) " tracks" @if length > 0 { ", " (library::long(length)) } @if missing > 0 { ", " span .bad { (missing) " missing" } } }
                @if let Some(run) = s.run {
                    form .notice .row method="post" action={ "/changes/" (run) } {
                        input type="hidden" name="action" value="undo";
                        span { "Saved. " a href={ "/changes/" (run) } { "Details" } }
                        button { "Undo" }
                    }
                }
                @if let Some(a) = &s.automatic { p .notice { "This playlist fills itself by the rules of “" (visible(a)) "”. " a href="/playlists#automatic" { "Change the rules" } } }
                @else if locked { p .notice { "groovelint may not change files here yet. Allow it in the " a href="/settings" { "settings" } "." } }
                form #list-form method="post" action="/playlists/change" {
                    input type="hidden" name="lib" value=(lib);
                    input type="hidden" name="path" value=(path);
                    input type="hidden" name="hash" value=(s.hash);
                    // Enter in a field saves
                    button .first-button name="action" value="save" tabindex="-1" aria-hidden="true" disabled[fixed] {}
                    @if missing > 0 && !fixed {
                        div .notice .row {
                            span { "For " (sure) " of " (missing) " missing entries it is certain which file is meant. For the others, choose below." }
                            @if sure > 0 { button name="action" value="repair" { "Repair" } }
                        }
                    }
                    ol #entries .entries {
                        @for (i, l) in s.lines.iter().enumerate() { (line(c, s, i, l, fixed)) }
                    }
                    @if !fixed && !s.lines.is_empty() {
                        div .save { button .primary name="action" value="save" { "Save" } span .muted { "Order, removed and replaced entries. It can be undone." } }
                    }
                    h2 { "Other formats" }
                    div .actions {
                        @for f in Format::ALL {
                            a .button href={ "/playlists/download?" (query(&[("lib", &lib), ("path", &path), ("format", f.ending())])) } { "Download " (f.ending().to_uppercase()) }
                        }
                        @if c.has(Feature::Export) {
                            a .button href={ "/export?" (query(&[("kind", "playlist"), ("values", &format!("{lib}:{path}"))])) } { "Export the tracks" }
                        }
                    }
                    @if !locked {
                        div .actions {
                            label { "In the same folder as " (formats("format", other(&s.path), &Format::ALL)) }
                            button name="action" value="copy" { "Save a copy" }
                        }
                    }
                    @if !fixed { div .actions { button name="action" value="delete" { "Delete the playlist" } span .muted { "The music stays. It can be undone." } } }
                }
            }
            script src={ "/static/playlist.js?" (VERSION) } defer {}
            (player(c))
        },
    )
}

fn other(path: &Path) -> Format {
    match Format::of(path) {
        Some(Format::M3u8) => Format::M3u,
        _ => Format::M3u8,
    }
}

fn line(c: &Config, s: &Shown, i: usize, l: &Line, fixed: bool) -> Html {
    let track = l.file.as_ref().and_then(|f| f.track.as_ref().ok());
    html! {
        li .missing[l.missing] {
            @if !fixed { input .at type="number" name={ "at." (i) } value=(i + 1) step="any" aria-label="Position"; }
            @if let Some(f) = &l.file { (play_button(c, s.library.id, f)) }
            span .name {
                @if let Some(t) = track {
                    strong { (tag(t.title.as_deref())) } " " span .muted { (tag(t.artist.as_deref())) }
                } @else if let Some(t) = &l.title { strong { (visible(t)) } }
                small {
                    @match &l.file {
                        Some(f) => { @let p = f.path.to_string_lossy(); (file_link(c, s.library.id, &p, &p)) }
                        None => { @if l.stream { "Stream: " } @else if l.missing { "Missing: " } (visible(&l.location)) }
                    }
                }
                @if l.missing && !fixed {
                    @if l.found.is_empty() { small { "Nothing similar found." } }
                    @else {
                        select name={ "to." (i) } aria-label="Replace by" {
                            option value="" { "leave it" }
                            @for (n, f) in l.found.iter().enumerate() { option value=(f) selected[n == 0 && l.sure] { (visible(f)) } }
                        }
                    }
                }
            }
            @if let Some(t) = track { span .muted { (duration(t.duration_ms)) } }
            @if !fixed { label .check .remove { input type="checkbox" name={ "x." (i) } value="1"; span { "Remove" } } }
        }
    }
}
