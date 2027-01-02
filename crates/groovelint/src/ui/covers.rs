//! The pages for covers.

use super::*;
use crate::online::covers::Art;
use crate::server::covers::{EditPage, Source, Todo};
use groovelint_core::cover::MAX_BYTES;
use groovelint_core::t;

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
                legend { (t!("Find covers online")) }
                p { (t!("groovelint can ask these services. They get the artist and the title of what you are looking for, and your IP address. Nothing else is sent, and nothing before you switch it on.")) }
                @for s in CoverSource::ALL {
                    label .check { input type="checkbox" name="covers" value=(s.id()) checked; span { (s.title()) } }
                }
                div .actions { button .primary { (t!("Switch on")) } }
            }
        }
    }
}

fn search_online(p: &EditPage, back: &str) -> Html {
    let o = &p.online;
    html! {
        form .online-search method="get" action="/cover/edit" {
            input type="hidden" name="lib" value=(p.library);
            input type="hidden" name="folder" value=(p.folder);
            input type="hidden" name="online" value="1";
            @if let Some(track) = &p.only { input type="hidden" name="track" value=(track); }
            label { (t!("Artist")) input type="text" name="artist" value=(o.artist) autocomplete="off"; }
            label { @if p.only.is_some() { (t!("Track")) } @else { (t!("Album")) } input type="text" name="title" value=(o.title) required autocomplete="off"; }
            button { (t!("Search online")) }
        }
        // app.js fetches the same page with the answers, so that this one is there at once
        @let src = (o.ready && p.q.is_empty() && p.others.is_empty()).then(|| format!("{back}&online=1"));
        div #found data-src=[src] {
            @match &o.found {
                Err(e) => p .notice { (t!("Nothing could be looked up: {}", visible(e))) },
                Ok(arts) => {
                    @for e in &arts.trouble { p .notice { (visible(e)) } }
                    @if o.asked && arts.all.is_empty() && arts.trouble.is_empty() { p { (t!("Nobody knows a cover for it. Try it with a shorter title.")) } }
                }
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
        label data-online {
            img src={ "/cover/online?" (image) "&" (folder.finish()) } alt="" loading="lazy";
            input type="radio" name="source" value={ "online:" (id) } checked[checked];
            " " (visible(&a.title))
            small {
                (visible(&a.artist))
                @if a.tracks > 0 { ", " (t!("{} track|{} tracks", a.tracks)) }
            }
            small {
                @if a.sure { span .sure { (t!("fits")) } " · " }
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
        label { (t!("Largest size in the tags")) " "
            select name="size" {
                option value="600" { (t!("600 pixels")) }
                option value="800" { (t!("800 pixels")) }
                option value="1200" selected { (t!("1200 pixels")) }
                option value="" { (t!("original")) }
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
            @if s.pixels > 0 { (t!("{} pixels,", s.pixels)) " " }
            (t!("{} KB", s.bytes.div_ceil(1024)))
            small {
                @if s.embedded { (t!("embedded in {}", visible(name))) } @else { (t!("file {}", visible(name))) }
                @if s.count > 1 { " " (t!("and {} more", s.count - 1)) }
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
        t!("Cover"),
        html! {
            (header(app, view, &here))
            main {
                p { a href=(folder_url(p.library, &p.folder)) { (t!("Back to the album")) } }
                h1 { (t!("Cover")) }
                p .path { (visible(&folder_name(&p.folder))) }
                @if locked.is_some() {
                    div .notice {
                        strong { (t!("groovelint may not change files here yet.")) " " }
                        (t!("Allow it in the")) " " a href="/settings" { (t!("settings")) } "."
                    }
                }
                form .search method="get" action="/cover/edit" {
                    input type="hidden" name="lib" value=(p.library);
                    input type="hidden" name="folder" value=(p.folder);
                    input type="search" name="q" value=(p.q) placeholder=(t!("Take a cover from another album: artist, album or folder"));
                    button { (t!("Search")) }
                }
                @if !p.q.is_empty() {
                    @if p.hits.is_empty() { p { (t!("No album found.")) } }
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
                @if p.online.on { (search_online(p, &back)) } @else { (switch_on(&back)) }
                form method="post" action="/cover/edit" enctype="multipart/form-data" {
                    input type="hidden" name="lib" value=(p.library);
                    input type="hidden" name="folder" value=(p.folder);
                    input type="hidden" name="artist" value=(p.online.artist);
                    input type="hidden" name="title" value=(p.online.title);
                    @if let Some(only) = &p.only { input type="hidden" name="only" value=(only); }
                    fieldset {
                        legend { (t!("Picture")) }
                        div .sources {
                            @for (i, s) in p.others.iter().enumerate() { (source(s, i == 0)) }
                            @for (i, a) in online.iter().enumerate() { (online_source(p, a, i == 0 && first_online)) }
                            template #found-here {}
                            @for (i, s) in p.sources.iter().enumerate() { (source(s, i == 0 && !first_other && !first_online)) }
                            label {
                                input type="radio" name="source" value="upload" checked[p.sources.is_empty() && !first_other && !first_online];
                                " " (t!("Upload"))
                                small { (t!("JPEG, PNG or WebP, up to {} MB", MAX_BYTES >> 20)) }
                                input .wide type="file" name="upload" data-max=(MAX_BYTES) accept="image/jpeg,image/png,image/webp";
                            }
                        }
                    }
                    fieldset {
                        legend { (t!("Use it for")) }
                        label .check {
                            input type="checkbox" name="file" value="1" checked[!p.loose];
                            span {
                                (t!("The cover file in this folder")) br;
                                span .muted { (t!("In the original size; replaces other cover files")) }
                            }
                        }
                        (size_input())
                        label .check hidden {
                            input type="checkbox" data-all="track" checked[!p.loose];
                            strong { (t!("All tracks")) }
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
                                                Some(0) => (t!("has a picture")),
                                                Some(n) => { (t!("has {} pixels", n)) }
                                                None => (t!("no picture")),
                                            }
                                            @if !t.supported { (t!(", cannot be changed yet")) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    button .primary { (t!("Preview")) }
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
        @if let Some(e) = &p.error { p .muted { (t!("Last problem: {}", visible(e))) } }
        @if let (false, Some(run)) = (p.running, job.run) {
            p { a href={ "/changes/" (run) } { (t!("Look at the preview")) } }
        }
    };
    if p.running {
        return html! {
            div #lookup .notice .row {
                span { (t!("Looking for covers: {} of {} albums, {} found. You can leave this page.", p.done, p.total, job.found)) }
                form method="post" action="/covers/online" { button name="action" value="stop" { (t!("Stop")) } }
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
            div .notice { (t!("Albums looked up: {}. Covers found: {}.", p.done, job.found)) " " (result) }
        }
        form method="post" action="/covers/online" {
            fieldset {
                legend { (t!("Find covers online")) }
                p { (t!("Albums without a cover: {}. With only a small one: {}.", todo.without.len(), todo.small)) }
                p .muted { (t!("Asks {}. Only covers beyond doubt are taken: artist and title fit, and so does the number of tracks. For the others, open the album and choose yourself.", names.join(", "))) }
                @if todo.without.len() + todo.small > 0 {
                    (folder_input(""))
                    label .check { input type="checkbox" name="small" value="1"; span { (t!("Also replace small covers by larger ones")) } }
                    label .check { input type="checkbox" name="embed" value="1" checked; span { (t!("Also embed them into the tracks")) } }
                    (size_input())
                    div .actions { button .primary name="action" value="start" { (t!("Search")) } }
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
                        div .actions { button .primary { (t!("Preview")) } }
                    }
                }
            }
        }
    };
    page(
        t!("Covers"),
        html! {
            (header(app, view, "/covers"))
            main {
                h1 { (t!("Covers")) }
                p .muted { (t!("You see a preview before anything changes. For a single album, open it and choose “Change cover”.")) }
                (all_online(view, todo))
                div .cards {
                (action("embed", t!("Embed cover files"), html! {
                    (t!("{} tracks have no picture, but there is a cover file in their folder.", todo.embed))
                }, todo.embed, size_input()))
                (action("save", t!("Save embedded covers as files"), html! {
                    (t!("{} albums have embedded covers, but no cover file in the folder.", todo.save))
                }, todo.save, html! {}))
                }
                h2 { (t!("Without any cover: {}", todo.without.len())) }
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
                @if todo.without.len() > SHOWN { p { (t!("… and {} more", todo.without.len() - SHOWN)) } }
            }
        },
    )
}
