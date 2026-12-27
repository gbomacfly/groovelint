//! Keys for the API, and what it can do.

use super::files::day;
use super::*;
use crate::keys::Right;
use crate::server::api::{ENDPOINTS, ROOT};

pub(super) fn title(r: Right) -> &'static str {
    match r {
        Right::Read => t!("Read"),
        Right::Run => t!("Start tasks"),
        Right::Change => t!("Change files"),
    }
}

pub(super) fn about(r: Right) -> &'static str {
    match r {
        Right::Read => t!("See results, tags and changes"),
        Right::Run => t!("Also start scans and backups, and prepare changes through MCP that you then apply yourself"),
        Right::Change => {
            t!("Also apply previews and undo changes, in folders where you have allowed that")
        }
    }
}

/// Name and last use of a key, and its right, which can be changed. `back`: the page it is on.
pub(super) fn facts(k: &crate::keys::Key, back: &str) -> Html {
    let label = t!("What the key {} may do", visible(&k.name));
    html! {
        div {
            strong { (visible(&k.name)) } br;
            span .muted { (t!("created {}", date(k.created))) " · "
                @if k.used == 0 { (t!("never used")) } @else { (t!("last used {}", date(k.used))) } }
        }
        form .right method="post" action="/api" {
            input type="hidden" name="name" value=(k.name);
            input type="hidden" name="back" value=(back);
            select name="right" aria-label=(label) {
                @for r in Right::ALL { option value=(r.id()) selected[r == k.right] { (title(r)) } }
            }
            button name="action" value="allow" aria-label=(t!("Save the right of the key {}", visible(&k.name))) { (t!("Save")) }
        }
    }
}

fn date(seconds: u64) -> String {
    day(i64::try_from(seconds).unwrap_or(0))
}

/// `new`: a key that has just been created, or why there is none.
pub fn page(app: &App, view: &View, address: &str, new: Option<&Result<String, String>>) -> Html {
    let keys = app.keys.all();
    let example = match new {
        Some(Ok(key)) => key.as_str(),
        _ => "KEY",
    };
    super::page(
        t!("API"),
        html! {
            (header(app, view, "/api"))
            main {
                (settings_links(&view.config, "/api"))
                h1 { (t!("API")) }
                p .muted { (t!("Scripts and other programs, such as Home Assistant, can ask groovelint for results and start tasks. Every program gets a key of its own, so you can take it away again without disturbing the others.")) }
                @match new {
                    Some(Ok(key)) => div .notice role="status" {
                        strong { (t!("This is the new key. Copy it now, it is not shown again.")) }
                        pre .copy { (key) }
                    },
                    Some(Err(e)) => p .notice role="alert" { strong { (t!("Not saved.")) " " } (e) },
                    None => {}
                }
                @if !app.login.needed() {
                    p .notice { (t!("groovelint has no password. As long as that is so, the API answers without a key, too, as all pages do.")) " " a href="/access" { (t!("Set a password")) } }
                }
                div .cards {
                    section .group {
                        h2 #keys { (t!("Your keys")) }
                        @if keys.is_empty() { p .muted { (t!("There are no keys yet.")) } } @else { p .muted { (t!("A changed right counts at once. The key stays the same.")) } }
                        @for k in &keys {
                            div .key {
                                (facts(k, "api"))
                                form method="post" action="/api" {
                                    input type="hidden" name="name" value=(k.name);
                                    button name="action" value="remove" aria-label=(t!("Delete the key {}", visible(&k.name))) { (t!("Delete")) }
                                }
                            }
                        }
                    }
                    section .group {
                        h2 { (t!("New key")) }
                        form .new-key method="post" action="/api" autocomplete="off" {
                            label { (t!("Name")) input type="text" name="name" required maxlength="60" placeholder="Home Assistant" spellcheck="false"; }
                            fieldset {
                                legend { (t!("What it may do")) }
                                @for r in Right::ALL {
                                    label .check { input type="radio" name="right" value=(r.id()) checked[r == Right::Read];
                                        span { (title(r)) br; span .muted { (about(r)) } } }
                                }
                            }
                            div .actions { button .primary name="action" value="create" { (t!("Create a key")) } }
                        }
                    }
                }
                h2 { (t!("Try it")) }
                pre .copy { "curl -H 'Authorization: Bearer " (example) "' " (address) (ROOT) "/summary" }
                h2 { (t!("What it can do")) }
                div .scroll {
                    table .endpoints {
                        thead { tr { th { (t!("Address")) } th { (t!("What for")) } th { (t!("Right")) } } }
                        tbody {
                            @for (method, path, right, what) in ENDPOINTS {
                                tr { td { code { (method) " " (ROOT) (path) } } td { (tr(what)) } td { (title(*right)) } }
                            }
                        }
                    }
                }
                p { a href={ (ROOT) "/openapi.json" } download="groovelint-openapi.json" { (t!("Description for programs (OpenAPI)")) } ". " span .muted { (t!("Many programs can read it and then know all addresses and fields.")) } }
            }
        },
    )
}
