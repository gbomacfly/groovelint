//! The page for recognizing files by their sound.

use super::*;
use crate::online::sound::Recording;
use crate::server::sound::{Row, SoundPage, MOST_FILES};

pub fn url(library: i64, folder: &str) -> String {
    let mut q = form_urlencoded::Serializer::new(format!("/sound?lib={library}"));
    q.append_pair("folder", folder);
    q.finish()
}

/// What has to be done before AcoustID can be asked.
pub fn how_to() -> Html {
    html! {
        p { "groovelint can recognize music by its sound, with " a href="https://acoustid.org" target="_blank" rel="noreferrer" { "AcoustID" } ". A fingerprint and the length of each file are sent there, and your IP address; never the music itself, names or tags." }
        p { "For that you need two free keys: one for the program and one of your own. Enter them in the " a href="/settings#online" { "settings" } "." }
    }
}

fn option_text(r: &Recording) -> String {
    let by = if r.artist.is_empty() { "?" } else { &r.artist };
    let score = (r.score * 100.0).round();
    let people = if r.sources == 1 { "person" } else { "people" };
    format!("{by} – {} ({score} %, {} {people})", r.title, r.sources)
}

fn line(p: &SoundPage, r: &Row) -> Html {
    let track = r.file.track.as_ref().ok();
    let own = |v: Option<&String>| v.cloned().unwrap_or_default();
    let title = own(track.and_then(|t| t.title.as_ref()));
    let artist = own(track.and_then(|t| t.artist.as_ref()));
    let name = r
        .file
        .path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let path = r.file.path.to_string_lossy();
    html! {
        tr {
            td .file { a href=(files::file_url(p.library, &path)) { (visible(&name)) } }
            td {
                @if title.is_empty() && artist.is_empty() { span .muted { "no tags" } }
                @else { (visible(&artist)) " – " (visible(&title)) }
            }
            td .heard {
                @match r.heard.as_deref() {
                    None if !r.can => span .muted { "too short, or a kind of file that cannot be read" },
                    None => span .muted { "not yet" },
                    Some([]) => span .muted { "AcoustID does not know it" },
                    Some(all) => {
                        select name={ "r" (r.file.uid) } aria-label={ "Recognized as, for " (visible(&name)) } {
                            option value="" selected[r.choice.is_none()] { @if r.agrees { "✓ Your tags fit" } @else { "Leave as it is" } }
                            @for (i, x) in all.iter().enumerate() {
                                option value=(x.id) selected[r.choice == Some(i)] { (visible(&option_text(x))) }
                            }
                        }
                    }
                }
            }
        }
    }
}

pub fn show(app: &App, view: &View, p: &SoundPage) -> Html {
    let job = &p.job;
    let here = job.place == (p.library, p.folder.clone());
    let running = job.progress.running;
    let new = p.rows.iter().filter(|r| r.can && r.heard.is_none()).count();
    let some = p
        .rows
        .iter()
        .any(|r| r.heard.as_ref().is_some_and(|h| !h.is_empty()));
    let hidden = html! {
        input type="hidden" name="lib" value=(p.library);
        input type="hidden" name="folder" value=(p.folder);
    };
    page(
        "Recognize by sound",
        html! {
            (header(app, view, &url(p.library, &p.folder)))
            main {
                p { a href=(folder_url(p.library, &p.folder)) { "Back to the folder" } }
                h1 { "Recognize by sound" }
                p .path { (visible(&folder_name(&p.folder))) }
                @if !p.on { (how_to()) }
                @if running {
                    div #lookup .notice .row {
                        span { "Listening: " (job.progress.done) " of " (job.progress.total) " files" @if !here { " in another folder" } ". You can leave this page." }
                        form method="post" action="/sound" { (hidden) button name="action" value="stop" { "Stop" } }
                    }
                }
                @if let (true, Some(e)) = (here, &job.progress.error) { p .notice { "Last problem: " (visible(e)) } }
                @if here && !job.skipped.is_empty() {
                    details {
                        summary { "Files left out: " (job.skipped.len()) }
                        ul { @for (name, why) in &job.skipped { li { (visible(name)) ": " (visible(why)) } } }
                    }
                }
                @if let Some((g, n)) = &p.album {
                    div .notice {
                        (n) " of " (p.rows.len()) " files are on: " strong { (visible(&g.artist)) " – " (visible(&g.title)) } ". "
                        @if p.whole {
                            a href=(matching::sound_url(p.library, &p.folder, &p.rows, &g.id)) { "Compare as an album" }
                        }
                    }
                }
                @if p.on && !running && !p.rows.is_empty() {
                    form method="post" action="/sound" .actions {
                        (hidden)
                        @if new > 0 { button .primary name="action" value="listen" { "Listen to " (new) @if new == 1 { " file" } @else { " files" } } }
                        @if new < p.rows.len() {
                            label .check { input type="checkbox" name="again" value="1"; span { "Also those that are known" } }
                            @if new == 0 { button name="action" value="listen" { "Listen again" } }
                        }
                    }
                }
                @if p.rows.is_empty() { p { "There is no music directly in this folder." } }
                @else {
                    form method="post" action="/sound" {
                        (hidden)
                        div .scroll {
                            table .match .sound {
                                thead { tr { th { "File" } th { "Yours" } th { "Sounds like" } } }
                                tbody { @for r in &p.rows { (line(p, r)) } }
                            }
                        }
                        @if p.more > 0 { p { "Only the first " (MOST_FILES) " files are shown, " (p.more) " more are in this folder." } }
                        @if some && p.locked {
                            div .notice { strong { "groovelint may not change files here yet. " } "Allow it in the " a href="/settings" { "settings" } "." }
                        } @else if some {
                            fieldset {
                                legend { "Title and artist" }
                                label .check { input type="radio" name="mode" value="fill" checked; span { "Only where there is nothing" } }
                                label .check { input type="radio" name="mode" value="replace"; span { "Replace mine" } }
                                div .actions { button .primary name="action" value="plan" { "Preview" } }
                            }
                        }
                    }
                }
            }
        },
    )
}
