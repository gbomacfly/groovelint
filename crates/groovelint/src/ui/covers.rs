//! The pages for covers.

use super::*;
use crate::online::covers::Art;
use crate::server::covers::{EditPage, Source, Todo};
use groovelint_core::cover::MAX_BYTES;

/// Albums without a cover that are listed.
const SHOWN: usize = 200;

/// Of a single track, where the files do not belong together.
pub fn track_url(library: i64, path: &str) -> String {
    let folder = path.rsplit_once('/').map_or("", |(f, _)| f);
    format!(
        "{}&{}",
        edit_url(library, folder),
        query(&[("track", path)])
    )
}

/// Who may be asked for covers. Nobody is asked before the user has agreed.
fn switch_on(back: &str) -> Html {
    html! {
        form method="post" action="/covers/online" {
            input type="hidden" name="action" value="on";
            input type="hidden" name="back" value=(back);
            fieldset {
                legend { "Find covers online" }
                p { "groovelint can ask these services. They get the artist and the title of what you are looking for, and your IP address. Nothing else is sent, and nothing before you switch it on." }
                @for s in CoverSource::ALL {
                    label .check { input type="checkbox" name="covers" value=(s.id()) checked; span { (s.title()) } }
                }
                div .actions { button .primary { "Switch on" } }
            }
        }
    }
}

fn search_online(p: &EditPage) -> Html {
    let o = &p.online;
    html! {
        form .online-search method="get" action="/cover/edit" {
            input type="hidden" name="lib" value=(p.library);
            input type="hidden" name="folder" value=(p.folder);
            input type="hidden" name="online" value="1";
            @if let Some(track) = &p.only { input type="hidden" name="track" value=(track); }
            label { "Artist" input type="text" name="artist" value=(o.artist) autocomplete="off"; }
            label { @if p.only.is_some() { "Track" } @else { "Album" } input type="text" name="title" value=(o.title) required autocomplete="off"; }
            button { "Search online" }
        }
        @match &o.found {
            Err(e) => p .notice { "Nothing could be looked up: " (visible(e)) },
            Ok(arts) => {
                @for e in &arts.trouble { p .notice { (visible(e)) } }
                @if o.asked && arts.all.is_empty() && arts.trouble.is_empty() { p { "Nobody knows a cover for it. Try it with a shorter title." } }
            }
        }
    }
}

fn online_source(p: &EditPage, a: &Art, checked: bool) -> Html {
    let id = a.id();
    let o = &p.online;
    let image = query(&[
        ("lib", &p.library.to_string()),
        ("artist", &o.artist),
        ("title", &o.title),
        ("track", p.only.as_deref().unwrap_or_default()),
        ("id", &id),
    ]);
    // may be empty, which is a folder as well
    let mut folder = form_urlencoded::Serializer::new(String::new());
    folder.append_pair("folder", &p.folder);
    html! {
        label {
            img src={ "/cover/online?" (image) "&" (folder.finish()) } alt="" loading="lazy";
            input type="radio" name="source" value={ "online:" (id) } checked[checked];
            " " (visible(&a.title))
            small {
                (visible(&a.artist))
                @if a.tracks > 0 { ", " (a.tracks) @if a.tracks == 1 { " track" } @else { " tracks" } }
            }
            small {
                @if a.sure { span .sure { "fits" } " · " }
                @if a.page.starts_with("https://") { a href=(a.page) target="_blank" rel="noreferrer" { (a.from.title()) } } @else { (a.from.title()) }
            }
        }
    }
}

pub fn edit_url(library: i64, folder: &str) -> String {
    let mut q = form_urlencoded::Serializer::new(format!("/cover/edit?lib={library}"));
    q.append_pair("folder", folder);
    q.finish()
}

fn size_input() -> Html {
    html! {
        label { "Largest size in the tags "
            select name="size" {
                option value="600" { "600 pixels" }
                option value="800" { "800 pixels" }
                option value="1200" selected { "1200 pixels" }
                option value="" { "original" }
            }
        }
    }
}

fn source(s: &Source, checked: bool) -> Html {
    let image = query(&[("lib", &s.library.to_string()), ("path", &s.path)]);
    let name = s.path.rsplit('/').next().unwrap_or(&s.path);
    html! {
        label {
            img src={ "/image?" (image) } alt="" loading="lazy";
            input type="radio" name="source" value={ (s.library) ":" (s.path) } checked[checked];
            " "
            @if s.pixels > 0 { (s.pixels) " pixels, " }
            (s.bytes.div_ceil(1024)) " KB"
            small {
                @if s.embedded { "embedded in " (visible(name)) } @else { "file " (visible(name)) }
                @if s.count > 1 { " and " (s.count - 1) " more" }
            }
        }
    }
}

pub fn edit(app: &App, view: &View, p: &EditPage) -> Html {
    let here = edit_url(p.library, &p.folder);
    let back = p
        .only
        .as_ref()
        .map_or_else(|| here.clone(), |t| track_url(p.library, t));
    let library = app.libraries.iter().find(|l| l.id == p.library);
    let locked = library.filter(|l| !view.config.may_write(&l.path));
    // what was fetched from elsewhere is meant to be used
    let first_other = !p.others.is_empty();
    let online: &[Art] = p.online.found.as_ref().map_or(&[], |f| &f.all);
    let first_online = !first_other && online.first().is_some_and(|a| a.sure);
    let whole = !p.loose;
    let picked = |t: &str| match &p.only {
        Some(only) => only == t,
        None => whole,
    };
    page(
        "Cover",
        html! {
            (header(app, view, &here))
            main {
                p { a href=(folder_url(p.library, &p.folder)) { "Back to the album" } }
                h1 { "Cover" }
                p .path { (visible(&folder_name(&p.folder))) }
                @if locked.is_some() {
                    div .notice {
                        strong { "groovelint may not change files here yet. " }
                        "Allow it in the " a href="/settings" { "settings" } "."
                    }
                }
                form .search method="get" action="/cover/edit" {
                    input type="hidden" name="lib" value=(p.library);
                    input type="hidden" name="folder" value=(p.folder);
                    input type="search" name="q" value=(p.q) placeholder="Take a cover from another album: artist, album or folder";
                    button { "Search" }
                }
                @if !p.q.is_empty() {
                    @if p.hits.is_empty() { p { "No album found." } }
                    ul .tiles {
                        @for (lib, folder, name) in &p.hits {
                            @let from = query(&[("from_lib", &lib.to_string()), ("from", folder)]);
                            li {
                                a href={ (here) "&" (from) } {
                                    strong { @if name.is_empty() { (visible(&folder_name(folder))) } @else { (visible(name)) } }
                                    small { (visible(&folder_name(folder))) }
                                }
                            }
                        }
                    }
                }
                @if p.online.on { (search_online(p)) } @else { (switch_on(&back)) }
                form method="post" action="/cover/edit" enctype="multipart/form-data" {
                    input type="hidden" name="lib" value=(p.library);
                    input type="hidden" name="folder" value=(p.folder);
                    input type="hidden" name="artist" value=(p.online.artist);
                    input type="hidden" name="title" value=(p.online.title);
                    @if let Some(only) = &p.only { input type="hidden" name="only" value=(only); }
                    fieldset {
                        legend { "Picture" }
                        div .sources {
                            @for (i, s) in p.others.iter().enumerate() { (source(s, i == 0)) }
                            @for (i, a) in online.iter().enumerate() { (online_source(p, a, i == 0 && first_online)) }
                            @for (i, s) in p.sources.iter().enumerate() { (source(s, i == 0 && !first_other && !first_online)) }
                            label {
                                input type="radio" name="source" value="upload" checked[p.sources.is_empty() && !first_other && !first_online];
                                " Upload"
                                small { "JPEG, PNG or WebP, up to " (MAX_BYTES >> 20) " MB" }
                                input .wide type="file" name="upload" data-max=(MAX_BYTES) accept="image/jpeg,image/png,image/webp";
                            }
                        }
                    }
                    fieldset {
                        legend { "Use it for" }
                        label .check {
                            input type="checkbox" name="file" value="1" checked[!p.loose];
                            span {
                                "The cover file in this folder" br;
                                span .muted { "In the original size; replaces other cover files" }
                            }
                        }
                        (size_input())
                        label .check hidden {
                            input type="checkbox" data-all="track" checked[!p.loose];
                            strong { "All tracks" }
                        }
                        div .tracks {
                            @for t in &p.tracks {
                                label .check {
                                    input type="checkbox" name="track" value=(t.path)
                                        checked[t.supported && picked(&t.path)] disabled[!t.supported];
                                    span {
                                        (visible(&t.name)) " "
                                        span .muted {
                                            @match t.pixels {
                                                Some(0) => "has a picture",
                                                Some(n) => { "has " (n) " pixels" }
                                                None => "no picture",
                                            }
                                            @if !t.supported { ", cannot be changed yet" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    button .primary { "Preview" }
                }
            }
        },
    )
}

fn all_online(view: &View, todo: &Todo) -> Html {
    let job = &todo.job;
    let p = &job.progress;
    if view.config.online.covers.is_empty() {
        return switch_on("");
    }
    let result = html! {
        @if let Some(e) = &p.error { p .muted { "Last problem: " (visible(e)) } }
        @if let (false, Some(run)) = (p.running, job.run) {
            p { a href={ "/changes/" (run) } { "Look at the preview" } }
        }
    };
    if p.running {
        return html! {
            div #lookup .notice .row {
                span { "Looking for covers: " (p.done) " of " (p.total) " albums, " (job.found) " found. You can leave this page." }
                form method="post" action="/covers/online" { button name="action" value="stop" { "Stop" } }
            }
            (result)
        };
    }
    let names: Vec<&str> = view
        .config
        .online
        .covers
        .iter()
        .map(|s| s.title())
        .collect();
    html! {
        @if p.total > 0 {
            div .notice { "Albums looked up: " (p.done) ". Covers found: " (job.found) ". " (result) }
        }
        form method="post" action="/covers/online" {
            fieldset {
                legend { "Find covers online" }
                p { "Albums without a cover: " (todo.without.len()) ". With only a small one: " (todo.small) "." }
                p .muted { "Asks " (names.join(", ")) ". Only covers beyond doubt are taken: artist and title fit, and so does the number of tracks. For the others, open the album and choose yourself." }
                @if todo.without.len() + todo.small > 0 {
                    (folder_input(""))
                    label .check { input type="checkbox" name="small" value="1"; span { "Also replace small covers by larger ones" } }
                    label .check { input type="checkbox" name="embed" value="1" checked; span { "Also embed them into the tracks" } }
                    (size_input())
                    div .actions { button .primary name="action" value="start" { "Search" } }
                }
            }
        }
    }
}

pub fn overview(app: &App, view: &View, todo: &Todo) -> Html {
    let online = !view.config.online.covers.is_empty();
    let action = |name: &str, title: &str, text: Html, count: usize, extra: Html| {
        html! {
            form method="post" action="/covers" {
                input type="hidden" name="action" value=(name);
                fieldset {
                    legend { (title) }
                    p { (text) }
                    @if count > 0 {
                        (folder_input(""))
                        (extra)
                        div .actions { button .primary { "Preview" } }
                    }
                }
            }
        }
    };
    page(
        "Covers",
        html! {
            (header(app, view, "/covers"))
            main {
                h1 { "Covers" }
                p .muted { "You see a preview before anything changes. For a single album, open it and choose “Change cover”." }
                (all_online(view, todo))
                div .cards {
                (action("embed", "Embed cover files", html! {
                    (todo.embed) " tracks have no picture, but there is a cover file in their folder."
                }, todo.embed, size_input()))
                (action("save", "Save embedded covers as files", html! {
                    (todo.save) " albums have embedded covers, but no cover file in the folder."
                }, todo.save, html! {}))
                }
                h2 { "Without any cover: " (todo.without.len()) }
                ul .tiles {
                    @for (lib, folder, name) in todo.without.iter().take(SHOWN) {
                        li {
                            a href={ (edit_url(*lib, folder)) @if online { "&online=1" } } {
                                strong { @if name.is_empty() { (visible(&folder_name(folder))) } @else { (visible(name)) } }
                                small { (visible(&folder_name(folder))) }
                            }
                        }
                    }
                }
                @if todo.without.len() > SHOWN { p { "… and " (todo.without.len() - SHOWN) " more" } }
            }
        },
    )
}
