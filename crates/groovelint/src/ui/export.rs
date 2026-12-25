//! Pages for exports.

use super::*;
use crate::server::export::{Exports, ListForm, Table};
use groovelint_core::export::{Kind, Outcome, Plan, Profile, PRESETS};
use groovelint_core::playlist::Format;
use groovelint_core::sort::{Sort, Token, PRESETS as TEMPLATES};

pub fn preview_url(name: &str) -> String {
    format!("/export/preview?{}", query(&[("name", name)]))
}

fn id(k: Kind) -> String {
    let v = serde_json::to_value(k).unwrap_or_default();
    v.as_str().unwrap_or_default().to_owned()
}

fn kinds(chosen: Kind) -> Html {
    html! {
        select name="kind" { @for (k, title) in Kind::ALL { option value=(id(k)) selected[k == chosen] { (title) } } }
    }
}

pub fn page(
    app: &App,
    view: &View,
    q: &ListForm,
    lists: &[(String, String)],
    state: &Exports,
) -> Html {
    let profiles = &view.config.export;
    super::page(
        "Export",
        html! {
            (header(app, view, "/export"))
            main {
                h1 { "Export" }
                div .cards {
                    fieldset {
                        legend { "Lists to download" }
                        form method="get" action="/export/list" {
                            label { "What " (kinds(q.kind)) }
                            label { "Which, one per line"
                                textarea name="values" rows="3" spellcheck="false" { (q.values) }
                            }
                            p .muted { "Exactly as in the tags; folders relative to the music folder, with everything below; smart playlists by name. Not needed for “Everything”." }
                            @let smart = &view.config.playlists.automatic;
                            @if !lists.is_empty() || !smart.is_empty() {
                                details { summary { "Choose a playlist" }
                                    ul .files {
                                        @for a in smart { li { a href={ "/export?" (query(&[("kind", "smart"), ("values", &a.name)])) } { (visible(&a.name)) } " " span .muted { "smart" } } }
                                        @for (id, name) in lists { li { a href={ "/export?" (query(&[("kind", "playlist"), ("values", id)])) } { (visible(name)) } } } }
                                }
                            }
                            label { "Rows "
                                select name="rows" { option value="tracks" { "Tracks" } option value="albums" { "Albums" } }
                            }
                            label { "Format "
                                select name="format" {
                                    option value="excel" { "CSV for Excel (semicolon)" }
                                    option value="csv" { "CSV (comma)" }
                                    option value="html" { "Web page, also for printing" }
                                    option value="json" { "JSON" }
                                    @for f in Format::ALL { option value=(f.ending()) { "Playlist (" (f.ending().to_uppercase()) ")" } }
                                }
                            }
                            label { "Music folder on the other computer, for playlists"
                                input type="text" name="prefix" value=(q.prefix) placeholder="/Volumes/Music" spellcheck="false";
                            }
                            div .actions { button .primary { "Download" } }
                        }
                    }
                    div #copies {
                        fieldset {
                            legend { "Copies of files" }
                            p .muted {
                                "Puts music on another drive, with its own folders and names, smaller covers and playlists. "
                                "Your library is only read. The next time, only what is new or changed is copied."
                            }
                            @for p in profiles { (card(p, state)) }
                            h3 { "New copy" }
                            ul .tiles {
                                @for (id, title, about) in PRESETS {
                                    li { a href={ "/export/copy?preset=" (id) } { strong { (title) } small { (about) } } }
                                }
                                li { a href="/export/copy" { strong { "Your own" } small { "Everything can be changed in the others, too" } } }
                            }
                        }
                    }
                }
            }
        },
    )
}

fn card(p: &Profile, state: &Exports) -> Html {
    let running = state.running.as_ref() == Some(&p.name);
    let busy = state.running.is_some();
    html! {
        section .group {
            h2 { (visible(&p.name)) }
            p { (what(p)) " → " code { (visible(&p.folder)) } }
            @if let (true, Some(text)) = (running, state.text()) {
                p .progress { strong { "Running" } span #export-running { (text) } }
                form method="post" action="/export/stop" { button { "Stop" } }
            } @else {
                @if let Some((when, result)) = state.last.get(&p.name) {
                    @let minutes = when.elapsed().as_secs() / 60;
                    p .muted { "Last run " @if minutes == 0 { "just now" } @else { (minutes) " min ago" } }
                    (outcome(result))
                }
                div .actions {
                    form method="post" action="/export/start" {
                        input type="hidden" name="name" value=(p.name);
                        button .primary disabled[busy] { "Copy" }
                    }
                    a .button href=(preview_url(&p.name)) { "Preview" }
                    a .button href={ "/export/copy?" (query(&[("name", &p.name)])) } { "Edit" }
                }
            }
        }
    }
}

fn what(p: &Profile) -> String {
    let title = Kind::ALL.iter().find(|(k, _)| *k == p.what.kind);
    let title = title.map_or("", |(_, t)| t);
    match p.what.kind {
        Kind::All => title.to_owned(),
        _ => {
            let names: Vec<&str> = p.what.values.iter().take(5).map(String::as_str).collect();
            let more = p.what.values.len().saturating_sub(5);
            let more = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            visible(&format!("{title}: {}{more}", names.join(", ")))
        }
    }
}

fn outcome(result: &Result<Outcome, String>) -> Html {
    const SHOWN: usize = 100;
    html! {
        @match result {
            Err(e) => { p .bad { "Failed: " (visible(e)) } }
            Ok(o) => {
                p {
                    @if o.stopped { strong { "Stopped. " } }
                    (o.copied) " copied (" (bytes(o.bytes)) "), "
                    @if o.updated > 0 { (o.updated) " with new tags, " }
                    (o.same) " up to date"
                    @if o.lists > 0 { ", " (o.lists) " playlists" }
                    @if o.removed > 0 { ", " (o.removed) " removed" }
                    @if o.failed > 0 { ", " span .bad { (o.failed) " failed" } }
                }
                @if !o.notes.is_empty() {
                    details { summary { (o.notes.len()) " notes" }
                        ul .files { @for n in o.notes.iter().take(SHOWN) { li { (visible(n)) } } }
                        @if o.notes.len() > SHOWN { p { "… and " (o.notes.len() - SHOWN) " more" } }
                    }
                }
            }
        }
    }
}

pub fn copy(
    app: &App,
    view: &View,
    p: &Profile,
    old: &str,
    lists: &[(String, String)],
    error: Option<&str>,
) -> Html {
    let templates: Vec<(&str, String)> = TEMPLATES
        .iter()
        .filter_map(|(name, title, _)| Some((*title, Sort::preset(name)?.album)))
        .collect();
    let gone = p
        .what
        .values
        .iter()
        .filter(|v| p.what.kind == Kind::Playlist && !lists.iter().any(|(id, _)| id == *v));
    super::page(
        "Copy files",
        html! {
            (header(app, view, "/export"))
            main {
                p { a href="/export" { "All exports" } }
                h1 { @if old.is_empty() { "New copy" } @else { (visible(old)) } }
                @if let Some(e) = error { p .notice role="alert" { strong { "Not saved. " } (visible(e)) } }
                form method="post" action="/export/copy" {
                    input type="hidden" name="old" value=(old);
                    div .cards {
                        div {
                            fieldset {
                                legend { "From and to" }
                                label { "Name" input type="text" name="name" required value=(p.name) spellcheck="false"; }
                                label { "Target folder" input type="text" name="folder" required value=(p.folder) spellcheck="false"; }
                                p .muted { "As the server sees it. In Docker, mount the drive as a volume, for example at " code { "/export" } ". The last folder is created if needed." }
                                label { "What " (kinds(p.what.kind)) }
                                label { "Which, one per line"
                                    textarea name="values" rows="4" spellcheck="false" { @if p.what.kind != Kind::Playlist { (p.what.values.join("\n")) } }
                                }
                                p .muted { "Exactly as in the tags; folders relative to the music folder; smart playlists by name. Not needed for “Everything” and “Playlists”." }
                                @if !lists.is_empty() {
                                    details open[p.what.kind == Kind::Playlist] {
                                        summary { "Playlists" }
                                        div .tracks {
                                            @for (id, name) in lists {
                                                label .check { input type="checkbox" name="list" value=(id) checked[p.what.values.contains(id)]; span { (visible(name)) } }
                                            }
                                            @for id in gone { label .check { input type="checkbox" name="list" value=(id) checked; span .bad { (visible(id)) " (missing)" } } }
                                        }
                                    }
                                }
                            }
                        }
                        fieldset {
                            legend { "Folders and names" }
                            label { "Template"
                                input .wide type="text" name="template" value=(p.template) placeholder="empty: the same folders as in the library" list="templates" spellcheck="false";
                                datalist #templates { @for (title, t) in &templates { option value=(t) { (title) } } }
                            }
                            p .muted {
                                "Fields: " code { @for (i, (_, name, _)) in Token::ALL.iter().enumerate() { @if i > 0 { " " } "<" (name) ">" } }
                                ". What is in " code { "[ ]" } " vanishes if its field is empty. Files without the needed tags go to the folder “Other”."
                            }
                            label .check { input type="checkbox" name="ascii" checked[p.ascii]; span { "Only plain letters" br; span .muted { "“Größe” becomes “Groesse”, for old devices" } } }
                            label { "Longest name in characters, 0 for no limit" input type="number" name="longest" min="0" max="200" value=(p.longest); }
                            label { "Playlists "
                                select name="playlists" {
                                    option value="" { "none" }
                                    @for f in Format::ALL { option value=(f.ending()) selected[p.playlists == Some(f)] { (f.ending().to_uppercase()) } }
                                }
                            }
                            p .muted { "With the new paths, in the folder “Playlists”: the chosen ones, or all with a track that is copied." }
                        }
                        fieldset {
                            legend { "Files" }
                            label { "Only these file types, empty for all" input type="text" name="types" value=(p.types.join(", ")) placeholder="mp3, m4a" spellcheck="false"; }
                            label { "Embedded covers: longest side in pixels, 0 to leave them" input type="number" name="cover" min="0" max="5000" value=(p.cover); }
                            p .muted { "With a size, files without a cover of their own get the one of their folder." }
                            label { "ID3 version "
                                select name="id3v2" {
                                    option value="0" { "leave it" }
                                    @for v in [3, 4] { option value=(v) selected[p.id3v2 == v] { "ID3v2." (v) } }
                                }
                            }
                            label .check { input type="checkbox" name="keep" checked[p.keep];
                                span { "For DJ software: copies keep their place" br;
                                    span .muted { "Even if you sort your library anew, so that no program loses a track. What it has written into a copy, such as cue points, stays; only tags you have changed since are added." } }
                            }
                            label .check { input type="checkbox" name="delete" checked[p.delete];
                                span { "Remove copies that no longer belong there" br;
                                    span .muted { "Only files that this export has put there. Leave it off for DJ software." } }
                            }
                        }
                    }
                    div .actions {
                        button .primary name="action" value="save" { "Save and preview" }
                        @if !old.is_empty() { button name="action" value="remove" formnovalidate { "Delete this export" } }
                    }
                    @if !old.is_empty() { p .muted { "Deleting an export leaves the copies where they are." } }
                }
            }
        },
    )
}

pub fn preview(app: &App, view: &View, p: &Profile, plan: &Result<Plan, String>) -> Html {
    const SHOWN: usize = 300;
    super::page(
        &p.name,
        html! {
            (header(app, view, "/export"))
            main {
                p { a href="/export" { "All exports" } }
                h1 { (visible(&p.name)) }
                p { (what(p)) " → " code { (visible(&p.folder)) } }
                @match plan {
                    Err(e) => { p .notice { (visible(e)) } p { a .button href={ "/export/copy?" (query(&[("name", &p.name)])) } { "Edit" } } }
                    Ok(plan) => {
                        @let tags = plan.copies.iter().filter(|c| c.is_update()).count();
                        p {
                            strong { (plan.copies.len() - tags) " files to copy" } " (" (bytes(plan.bytes())) "), "
                            @if tags > 0 { (tags) " to get new tags, " }
                            (plan.same) " are up to date"
                            @if !plan.lists.is_empty() { ", " (plan.lists.len()) " playlists" }
                            @if !plan.remove.is_empty() { ", " (plan.remove.len()) " copies to remove" }
                        }
                        @if let Some(space) = plan.space {
                            p .bad[plan.is_too_much()] .muted[!plan.is_too_much()] { "Needs " (bytes(plan.more)) " more, " (bytes(space)) " are free." @if plan.is_too_much() { " That is not enough." } }
                        }
                        @if plan.kept > 0 { p .muted { (plan.kept) " copies stay where they are, although new ones would go elsewhere now." } }
                        div .actions {
                            @if !plan.is_empty() {
                                form method="post" action="/export/start" {
                                    input type="hidden" name="name" value=(p.name);
                                    button .primary disabled[app.exporting()] { "Copy" }
                                }
                            }
                            a .button href={ "/export/copy?" (query(&[("name", &p.name)])) } { "Edit" }
                        }
                        @if !plan.notes.is_empty() {
                            h2 { "Notes" }
                            ul .files { @for (path, why) in plan.notes.iter().take(SHOWN) { li { @if !path.as_os_str().is_empty() { (visible(&path.to_string_lossy())) ": " } (visible(why)) } } }
                            @if plan.notes.len() > SHOWN { p { "… and " (plan.notes.len() - SHOWN) " more" } }
                        }
                        @if !plan.remove.is_empty() {
                            h2 { "To remove from the target" }
                            ul .files { @for path in plan.remove.iter().take(SHOWN) { li { (visible(&path.to_string_lossy())) } } }
                            @if plan.remove.len() > SHOWN { p { "… and " (plan.remove.len() - SHOWN) " more" } }
                        }
                        @if !plan.left.is_empty() {
                            details {
                                summary { (plan.left.len()) " copies are no longer part of this export and stay" }
                                ul .files { @for path in plan.left.iter().take(SHOWN) { li { (visible(&path.to_string_lossy())) } } }
                                @if plan.left.len() > SHOWN { p { "… and " (plan.left.len() - SHOWN) " more" } }
                            }
                        }
                        @if !plan.copies.is_empty() {
                            h2 { "To copy" }
                            ul .files { @for c in plan.copies.iter().take(SHOWN) { li { (visible(&c.to.to_string_lossy())) @if c.is_update() { " " span .muted { "only tags" } } @else if c.changed { " " span .muted { "changed" } } } } }
                            @if plan.copies.len() > SHOWN { p { "… and " (plan.copies.len() - SHOWN) " more" } }
                        }
                    }
                }
            }
        },
    )
}

/// A page of its own that needs nothing else.
pub fn printed(name: &str, t: &Table) -> Html {
    const STYLE: &str = "body{font:14px/1.4 system-ui,sans-serif;margin:2rem}h1{font-size:1.4rem}\
        table{border-collapse:collapse;width:100%}th,td{padding:.25rem .6rem;text-align:left;vertical-align:top;border-bottom:1px solid #ccc}\
        th{position:sticky;top:0;background:#fff}td{overflow-wrap:anywhere}@media print{body{margin:0;font-size:9pt}th{position:static}thead{display:table-header-group}tr{break-inside:avoid}}";
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (visible(name)) }
                style { (STYLE) }
            }
            body {
                h1 { (visible(name)) }
                p { (t.rows.len()) " rows" }
                table {
                    thead { tr { @for c in &t.columns { th { (c) } } } }
                    tbody { @for r in &t.rows { tr { @for c in r { td { (visible(c)) } } } } }
                }
            }
        }
    }
}
