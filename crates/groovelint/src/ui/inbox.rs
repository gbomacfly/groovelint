//! Folders in which new music lands, their rules, and what is unclear in them.

use super::*;
use crate::server::inbox::{Content, Now, Watching};
use groovelint_core::filename::SUGGESTIONS;
use groovelint_core::inbox::{changed, Inbox, Outcome, Target};
use groovelint_core::sort::PRESETS;
use groovelint_core::t;

pub struct Form<'a> {
    /// The folder so far, empty for a new inbox.
    pub old: &'a str,
    /// The genres as typed.
    pub map: &'a str,
    pub error: Option<&'a str>,
    pub preview: Option<&'a [(i64, Outcome)]>,
}

fn edit_url(folder: &str) -> String {
    match folder {
        "" => "/inbox/edit".to_owned(),
        f => format!("/inbox/edit?{}", query(&[("folder", f)])),
    }
}

fn target(t: &Target) -> &'static str {
    match t {
        Target::Own => t!("by the templates of the page “Sort”"),
        Target::Stay => t!("no, leave them there"),
        _ => {
            let preset = PRESETS.iter().find(|(id, ..)| *id == t.id());
            preset.map_or("", |(_, title, _)| tr(title))
        }
    }
}

/// The rules in short.
fn rules(c: &Config, i: &Inbox) -> Vec<String> {
    let mut out = Vec::new();
    if i.names {
        out.push(match i.pattern.as_str() {
            "" => t!("Fill in tags from the file names").to_owned(),
            p => t!("Tags from {}", p),
        });
    }
    if !i.group.is_empty() {
        out.push(t!("Action group {}", i.group));
    }
    if !i.genre.is_empty() {
        out.push(t!("Genre {} if there is none", i.genre));
    }
    if !i.genre_map.is_empty() {
        out.push(t!("Merge {} genres", i.genre_map.len()));
    }
    if i.sound {
        out.push(match c.online.can_listen() && c.has(Feature::Matching) {
            true => t!("Recognize files without a name by their sound").to_owned(),
            false => t!("Files are not recognized by their sound, because the keys for AcoustID are missing in the settings").to_owned(),
        });
    }
    if i.musicbrainz {
        out.push(match c.online.enabled && c.has(Feature::Matching) {
            true => t!("Take over tags of MusicBrainz where there is no doubt").to_owned(),
            false => t!("MusicBrainz is not asked, because that is switched off").to_owned(),
        });
    }
    out.push(t!("Sort: {}", target(&i.sort)));
    if !i.unclear.is_empty() {
        out.push(t!("Unclear files go to {}", i.unclear));
    }
    out
}

pub fn page(app: &App, view: &View, contents: &[Content], state: &Now) -> Html {
    const SHOWN: usize = 50;
    let c = &view.config;
    let locked = !app.libraries.iter().any(|l| c.may_write(&l.path));
    let button = |folder: &str, action: &str, text: &str| {
        html! {
            form method="post" action="/inbox" {
                input type="hidden" name="folder" value=(folder);
                button name="action" value=(action) { (text) }
            }
        }
    };
    let files = |all: &[(i64, &PathBuf, Option<&String>)]| {
        html! {
            ul .files {
                @for (lib, path, why) in all.iter().take(SHOWN) {
                    @let path = path.to_string_lossy();
                    li { (file_link(c, *lib, &path, &path)) @if let Some(w) = why { ": " span .muted { (visible(tr(w))) } } }
                }
                @if all.len() > SHOWN { li { (t!("… and {} more", all.len() - SHOWN)) } }
            }
        }
    };
    super::page(
        t!("Inbox"),
        html! {
            (header(app, view, "/inbox"))
            main {
                h1 { (t!("Inbox")) }
                p .muted { (t!("Put new music into a folder, and groovelint fills in its tags and sorts it. Each inbox has its own rules. Everything appears under Changes and can be undone.")) }
                @match &state.watching {
                    Watching::On => p .muted { (t!("New and changed files are noticed at once. On network drives, inboxes are looked at every few minutes.")) },
                    Watching::Partly(why) => p .notice { (t!("Not all changes are noticed at once: {}. Inboxes are looked at every few minutes instead.", visible(why))) },
                    Watching::Off => {}
                }
                @if locked && !c.inbox.is_empty() {
                    div .notice {
                        strong { (t!("groovelint may not change files here yet.")) " " }
                        (t!("Allow it in the")) " " a href="/settings" { (t!("settings")) } "."
                    }
                }
                @if let Some(p) = &state.problem { p .notice { (t!("Last problem: {}", visible(p))) } }
                @for (i, content) in c.inbox.iter().zip(contents) {
                    section .group {
                        h2 { (visible(&i.folder)) @if i.paused { " " span .muted { (t!("(paused)")) } } }
                        ul .rules-of { @for r in rules(c, i) { li { (visible(&r)) } } }
                        p {
                            @if content.waiting == 0 && content.unfinished == 0 && content.unclear.is_empty() && content.back.is_empty() { span .muted { (t!("Empty.")) } }
                            @if i.paused && content.waiting > 0 { (t!("{} files", content.waiting)) } @else if content.waiting > 0 { (t!("{} file waits until nothing has changed for {} min.|{} files wait until nothing has changed for {} min.", content.waiting, i.quiet_minutes)) }
                        }
                        @if content.unfinished > 0 {
                            p .muted { (t!("{} file belongs to a download that is not finished or has failed (_UNPACK_… or _FAILED_…) and stays there.|{} files belong to downloads that are not finished or have failed (_UNPACK_… or _FAILED_…) and stay there.", content.unfinished)) }
                        }
                        @if !content.unclear.is_empty() {
                            h3 { (t!("Unclear: {}", content.unclear.len())) }
                            p .muted { (t!("They are sorted as soon as their tags allow it.")) }
                            (files(&content.unclear.iter().map(|(l, p, w)| (*l, p, Some(w))).collect::<Vec<_>>()))
                        }
                        @if !content.back.is_empty() {
                            h3 { (t!("Put back: {}", content.back.len())) }
                            p .muted { (t!("They have been sorted before and are here again, for example after an undo. They stay until you choose “Once more”.")) }
                            (files(&content.back.iter().map(|(l, p)| (*l, p, None)).collect::<Vec<_>>()))
                        }
                        div .actions {
                            a .button href=(edit_url(&i.folder)) { (t!("Edit")) }
                            @if i.paused { (button(&i.folder, "resume", t!("Go on"))) } @else { (button(&i.folder, "pause", t!("Pause"))) }
                            @if !content.unclear.is_empty() || !content.back.is_empty() { (button(&i.folder, "again", t!("Once more"))) }
                            (button(&i.folder, "remove", t!("Delete the rules")))
                        }
                    }
                }
                p { a .button href=(edit_url("")) { (t!("New inbox")) } }
            }
        },
    )
}

pub fn edit(app: &App, view: &View, i: &Inbox, f: &Form<'_>) -> Html {
    let c = &view.config;
    super::page(
        t!("Inbox"),
        html! {
            (header(app, view, "/inbox"))
            main {
                p { a href="/inbox" { (t!("All inboxes")) } }
                h1 { @if f.old.is_empty() { (t!("New inbox")) } @else { (visible(f.old)) } }
                @if let Some(e) = f.error { p .notice role="alert" { strong { (t!("Not saved.")) " " } (visible(e)) } }
                form method="post" action="/inbox/edit" autocomplete="off" {
                    input type="hidden" name="old" value=(f.old);
                    div .cards {
                        fieldset {
                            legend { (t!("Folder")) }
                            label { (t!("Folder, relative to the music folder")) input .wide type="text" name="folder" data-folders="relative" required value=(i.folder) placeholder=(t!("for example: Inbox/Techno")) spellcheck="false"; }
                            p .muted { (t!("It is created if it is not there. It can be on another drive: in Docker, mount it into the music folder, for example")) " " code { "./consume:/music/Consume" } "." }
                            label { (t!("Wait until nothing has changed for so many minutes")) input type="number" name="quiet" min="0" max="10000" required value=(i.quiet_minutes); }
                            p .muted { (t!("So that nothing happens to an album that is still being copied. Files such as .part always wait.")) }
                        }
                        fieldset {
                            legend { (t!("Tags")) }
                            label .check { input type="checkbox" name="names" checked[i.names]; span { (t!("Fill in what is missing from the file names")) } }
                            label { (t!("Pattern")) input .wide type="text" name="pattern" value=(i.pattern) placeholder=(t!("empty: automatic")) list="patterns" spellcheck="false" data-template;
                                datalist #patterns { @for s in SUGGESTIONS { option value=(s) {} } }
                            }
                            label .check { input type="checkbox" name="brackets" checked[i.drop_brackets]; span { (t!("Remove [text in square brackets] from the end of titles")) } }
                            label { (t!("Then this action group")) " "
                                select name="group" {
                                    option value="" { (t!("none")) }
                                    @for g in &c.action_group { option value=(g.name) selected[g.name == i.group] { (visible(&g.name)) } }
                                }
                            }
                            label .check { input type="checkbox" name="sound" checked[i.sound];
                                span { (t!("Recognize files without a title or an artist by their sound, where there is no doubt")) br;
                                    span .muted {
                                        (t!("A fingerprint of the sound goes to AcoustID for that."))
                                        @if !c.online.can_listen() { " " (t!("The keys for AcoustID are missing in the settings, so nobody is asked.")) }
                                    }
                                }
                            }
                            label .check { input type="checkbox" name="musicbrainz" checked[i.musicbrainz];
                                span { (t!("Take over tags of MusicBrainz where there is no doubt")) br;
                                    span .muted {
                                        (t!("For whole albums, with your choices on the page “Matching”."))
                                        @if !c.online.enabled { " " (t!("Information from the internet is switched off in the settings, so nobody is asked.")) }
                                    }
                                }
                            }
                        }
                        fieldset {
                            legend { (t!("Genres")) }
                            label { (t!("For files without a genre")) input type="text" name="genre" data-values="genre" value=(i.genre) spellcheck="false"; }
                            label { (t!("Other genres only for this inbox"))
                                textarea name="map" rows="4" placeholder="Techhouse → Tech House" spellcheck="false" { (f.map) }
                            }
                            p .muted { (t!("One per line: old genre → new genre. The mapping on the page “Genres” holds here, too.")) }
                        }
                        fieldset {
                            legend { (t!("Place")) }
                            label { (t!("Sort")) " "
                                select name="sort" { @for t in Target::ALL { option value=(t.id()) selected[t == i.sort] { (target(&t)) } } }
                            }
                            p .muted { (t!("Other templates than those of the page “Sort” only make sense if you do not have files in other places reported or sorted there.")) }
                            label { (t!("Folder for unclear files, relative to the music folder")) input .wide type="text" name="unclear" data-folders="relative" value=(i.unclear) placeholder=(t!("empty: they stay in the inbox")) spellcheck="false"; }
                        }
                    }
                    div .actions {
                        button .primary name="action" value="save" { (t!("Save")) }
                        button name="action" value="preview" { (t!("Preview")) }
                    }
                }
                @if let Some(p) = f.preview { (preview(p)) }
            }
        },
    )
}

fn preview(all: &[(i64, Outcome)]) -> Html {
    let list = |v: &[String]| visible(&v.join("; "));
    html! {
        h2 #preview { (t!("Preview")) }
        @if all.is_empty() { p { (t!("There is no music in this folder yet.")) } }
        @else {
            p .muted { (t!("What would happen to the files that are there now. Nothing has been changed or saved. MusicBrainz is not asked for this.")) }
            div .scroll.list-of-changes {
                table {
                    thead { tr { th { (t!("File")) } th { (t!("Tags")) } th { (t!("Place")) } } }
                    tbody {
                        @for (_, o) in all {
                            tr .affected[matches!(o.place, Some(Err(_)))] {
                                td .file { (visible(&o.path.to_string_lossy())) }
                                td .change {
                                    @for (field, old, new) in changed(o) {
                                        div { span .muted { (tr(field.name())) ": " } @if !old.is_empty() { del { (list(old)) } " → " } (list(new)) }
                                    }
                                    @if o.after.is_empty() { span .muted { "–" } }
                                }
                                td .change {
                                    @match &o.place {
                                        None => span .muted { (t!("stays")) },
                                        Some(Ok(p)) => (visible(&p.to_string_lossy())),
                                        Some(Err(why)) => { (t!("unclear")) ": " (visible(tr(why))) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
