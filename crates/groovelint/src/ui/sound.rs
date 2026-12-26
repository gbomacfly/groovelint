//! The page for recognizing files by their sound.

use super::*;
use crate::online::sound::Recording;
use crate::server::sound::{Row, SoundPage, MOST_FILES};
use groovelint_core::t;

pub fn url(library: i64, folder: &str) -> String {
    let mut q = form_urlencoded::Serializer::new(format!("/sound?lib={library}"));
    q.append_pair("folder", folder);
    q.finish()
}

/// What has to be done before AcoustID can be asked.
pub fn how_to() -> Html {
    html! {
        p { (t!("groovelint can recognize music by its sound, with")) " " a href="https://acoustid.org" target="_blank" rel="noreferrer" { "AcoustID" } (t!(". A fingerprint and the length of each file are sent there, and your IP address; never the music itself, names or tags.")) }
        p { (t!("For that you need two free keys: one for the program and one of your own. Enter them in the")) " " a href="/settings#online" { (t!("settings")) } "." }
    }
}

fn option_text(r: &Recording) -> String {
    let by = if r.artist.is_empty() { "?" } else { &r.artist };
    let score = (r.score * 100.0).round();
    let people = t!("{} person|{} people", r.sources);
    format!("{by} – {} ({score} %, {people})", r.title)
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
                @if title.is_empty() && artist.is_empty() { span .muted { (t!("no tags")) } }
                @else { (visible(&artist)) " – " (visible(&title)) }
            }
            td .heard {
                @match r.heard.as_deref() {
                    None if !r.can => span .muted { (t!("too short, or a kind of file that cannot be read")) },
                    None => span .muted { (t!("not yet")) },
                    Some([]) => span .muted { (t!("AcoustID does not know it")) },
                    Some(all) => {
                        select name={ "r" (r.file.uid) } aria-label={ (t!("Recognized as, for {}", visible(&name))) } {
                            option value="" selected[r.choice.is_none()] { @if r.agrees { (t!("✓ Your tags fit")) } @else { (t!("Leave as it is")) } }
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
        t!("Recognize by sound"),
        html! {
            (header(app, view, &url(p.library, &p.folder)))
            main {
                p { a href=(folder_url(p.library, &p.folder)) { (t!("Back to the folder")) } }
                h1 { (t!("Recognize by sound")) }
                p .path { (visible(&folder_name(&p.folder))) }
                @if !p.on { (how_to()) }
                @if running {
                    div #lookup .notice .row {
                        span { (t!("Listening: {} of {} files", job.progress.done, job.progress.total)) @if !here { " " (t!("in another folder")) } (t!(". You can leave this page.")) }
                        form method="post" action="/sound" { (hidden) button name="action" value="stop" { (t!("Stop")) } }
                    }
                }
                @if let (true, Some(e)) = (here, &job.progress.error) { p .notice { (t!("Last problem: {}", visible(e))) } }
                @if here && !job.skipped.is_empty() {
                    details {
                        summary { (t!("Files left out: {}", job.skipped.len())) }
                        ul { @for (name, why) in &job.skipped { li { (visible(name)) ": " (visible(why)) } } }
                    }
                }
                @if let Some((g, n)) = &p.album {
                    div .notice {
                        (t!("{} of {} files are on:", n, p.rows.len())) " " strong { (visible(&g.artist)) " – " (visible(&g.title)) } ". "
                        @if p.whole {
                            a href=(matching::sound_url(p.library, &p.folder, &p.rows, &g.id)) { (t!("Compare as an album")) }
                        }
                    }
                }
                @if p.on && !running && !p.rows.is_empty() {
                    form method="post" action="/sound" .actions {
                        (hidden)
                        @if new > 0 { button .primary name="action" value="listen" { (t!("Listen to {} file|Listen to {} files", new)) } }
                        @if new < p.rows.len() {
                            label .check { input type="checkbox" name="again" value="1"; span { (t!("Also those that are known")) } }
                            @if new == 0 { button name="action" value="listen" { (t!("Listen again")) } }
                        }
                    }
                }
                @if p.rows.is_empty() { p { (t!("There is no music directly in this folder.")) } }
                @else {
                    form method="post" action="/sound" {
                        (hidden)
                        div .scroll {
                            table .match .sound {
                                thead { tr { th { (t!("File")) } th { (t!("Yours")) } th { (t!("Sounds like")) } } }
                                tbody { @for r in &p.rows { (line(p, r)) } }
                            }
                        }
                        @if p.more > 0 { p { (t!("Only the first {} files are shown, {} more are in this folder.", MOST_FILES, p.more)) } }
                        @if some && p.locked {
                            div .notice { strong { (t!("groovelint may not change files here yet.")) " " } (t!("Allow it in the")) " " a href="/settings" { (t!("settings")) } "." }
                        } @else if some {
                            fieldset {
                                legend { (t!("Title and artist")) }
                                label .check { input type="radio" name="mode" value="fill" checked; span { (t!("Only where there is nothing")) } }
                                label .check { input type="radio" name="mode" value="replace"; span { (t!("Replace mine")) } }
                                div .actions { button .primary name="action" value="plan" { (t!("Preview")) } }
                            }
                        }
                    }
                }
            }
        },
    )
}
