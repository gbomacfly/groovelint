//! The pages for covers.

use super::*;
use crate::server::covers::{EditPage, Source, Todo};
use groovelint_core::cover::MAX_BYTES;

/// Albums without a cover that are listed.
const SHOWN: usize = 200;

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
    let library = app.libraries.iter().find(|l| l.id == p.library);
    let locked = library.filter(|l| !view.config.may_write(&l.path));
    // what was fetched from elsewhere is meant to be used
    let first_other = !p.others.is_empty();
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
                form method="post" action="/cover/edit" enctype="multipart/form-data" {
                    input type="hidden" name="lib" value=(p.library);
                    input type="hidden" name="folder" value=(p.folder);
                    fieldset {
                        legend { "Picture" }
                        div .sources {
                            @for (i, s) in p.others.iter().enumerate() { (source(s, i == 0)) }
                            @for (i, s) in p.sources.iter().enumerate() { (source(s, i == 0 && !first_other)) }
                            label {
                                input type="radio" name="source" value="upload" checked[p.sources.is_empty() && !first_other];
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
                                        checked[t.supported && !p.loose] disabled[!t.supported];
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

pub fn overview(app: &App, view: &View, todo: &Todo) -> Html {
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
                            a href=(edit_url(*lib, folder)) {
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
