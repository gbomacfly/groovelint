//! Duplicates and the trash.

use super::*;
use crate::server::duplicates::{Shown, Trash, GROUPS};
use groovelint_core::duplicates::{Duplicates, Group, Kind};
use groovelint_core::quality::Finding;
use groovelint_core::sound::Quality;
use groovelint_core::t;

pub fn url(kind: Kind, page: usize) -> String {
    let show = id(kind);
    match page {
        0 => format!("/duplicates?show={show}"),
        n => format!("/duplicates?show={show}&page={n}"),
    }
}

fn id(kind: Kind) -> &'static str {
    match kind {
        Kind::Same => "same",
        Kind::Look => "look",
        Kind::Albums => "albums",
    }
}

fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Same => t!("Twice the same"),
        Kind::Look => t!("Better have a look"),
        Kind::Albums => t!("On several albums"),
    }
}

fn about(kind: Kind) -> &'static str {
    match kind {
        Kind::Same => t!("The same recording at the same place of an album, or one without an album. The best file stays, the others are ticked for the trash."),
        Kind::Look => t!("Almost the same: a part differs, for example a muted word or another ending, or the titles name different versions. Listen, and tick what should go."),
        Kind::Albums => t!("The same recording on an album and on a compilation, or on two editions. That is usually wanted, so nothing is ticked."),
    }
}

/// "FLAC, 16 bit, 44.1 kHz" or "MP3, 320 kbit/s"
fn sound(f: &File, q: Quality) -> String {
    let kind = f.path.extension().unwrap_or_default().to_string_lossy();
    let kind = kind.to_uppercase();
    let seconds = f.track.as_ref().map_or(0, |t| t.duration_ms) as f64 / 1000.0;
    if q.lossless {
        let bits = if q.bits > 0 {
            t!(", {} bit", q.bits)
        } else {
            String::new()
        };
        return format!("{kind}{bits}, {} kHz", f64::from(q.rate) / 1000.0);
    }
    // the picture in it counts as well, so it is only about right
    let rate = f.size as f64 * 8.0 / 1000.0 / seconds.max(1.0);
    t!("{}, about {} kbit/s", kind, format!("{:.0}", rate))
}

fn group(view: &View, s: &Shown, g: &Group) -> Html {
    let all = &s.found.files;
    let uids: Vec<String> = g.files.iter().map(|i| all[*i].1.uid.to_string()).collect();
    html! {
        li .group {
            div .scroll { table .twins {
                tbody { @for (n, i) in g.files.iter().enumerate() {
                    @let (lib, f) = &all[*i];
                    @let path = f.path.to_string_lossy();
                    @let track = f.track.as_ref().ok();
                    @let own = |v: Option<&String>| v.cloned().unwrap_or_default();
                    @let stays = s.found.fixed[*i];
                    tr {
                        td .tick { label .check {
                            input type="checkbox" name="f" value=(f.uid) disabled[stays] checked[n > 0 && g.kind == Kind::Same && !stays];
                            span { (t!("Trash")) }
                        } }
                        td .plays { (play_button(&view.config, *lib, f)) }
                        td .file {
                            a href=(files::file_url(*lib, &path)) { (visible(&path)) }
                            br;
                            span .muted {
                                @if track.is_some_and(|t| t.artist.is_some() || t.title.is_some()) { (visible(&own(track.and_then(|t| t.artist.as_ref())))) " – " (visible(&own(track.and_then(|t| t.title.as_ref())))) } @else { (t!("no tags")) }
                                @if let Some(a) = track.and_then(|t| t.album.as_ref()) { " · " (visible(a)) }
                                @if let Some(n) = track.and_then(|t| t.track_number.as_ref()) { " · " (visible(n)) }
                            }
                        }
                        td {
                            (sound(f, s.found.quality[*i]))
                            @for x in s.found.findings[*i].iter().filter(|x| !matches!(x, Finding::LowBitrate(_))) { br; span .bad { (quality::name(*x)) } }
                        }
                        td { @if let Some(t) = track { (duration(t.duration_ms)) } }
                        td { (bytes(u64::try_from(f.size).unwrap_or(0))) }
                        td {
                            @if stays { span .muted title=(t!("Another program manages this folder, or groovelint may not change files there.")) { (t!("has to stay")) } }
                            @else if n == 0 && g.kind != Kind::Albums { span .good { (t!("the best")) } }
                        }
                    }
                } }
            } }
            button name="apart" value=(uids.join(",")) { (t!("Keep all, no duplicates")) }
        }
    }
}

fn settings(c: &Duplicates, apart: usize) -> Html {
    html! {
        details .group #options {
            summary { h2 { (t!("Settings")) } }
            form method="post" action="/duplicates" {
                fieldset {
                    legend { (t!("What stays")) }
                    p .muted { (t!("Without a wish of yours: lossless before lossy, then the higher quality, then the file with more tags, then the older one.")) }
                    label { (t!("File types that stay first, such as aiff, flac")) input type="text" name="formats" data-values="file_type" data-split="," value=(c.formats.join(", ")) spellcheck="false"; }
                    label { (t!("Folders whose files stay first, one per line")) textarea name="folders" data-folders="relative" rows="3" spellcheck="false" { (c.folders.join("\n")) } }
                }
                fieldset {
                    legend { (t!("Trash")) }
                    label { (t!("Delete for good after so many days, at least 7, 0: never")) input type="number" name="trash_days" min="0" max="3650" required value=(c.trash_days); }
                    p .muted { (t!("Off by default. As long as a file is in the trash, it can come back.")) }
                }
                label .check { input type="checkbox" name="automatic" checked[c.automatic]; span { (t!("Listen to new files by itself after every scan")) } }
                div .actions { button .primary name="action" value="settings" { (t!("Save")) } }
            }
            @if apart > 0 {
                form method="post" action="/duplicates" { button name="action" value="forget" { (t!("Forget all “Keep all” decisions")) } }
            }
        }
    }
}

pub fn page(app: &App, view: &View, s: &Shown) -> Html {
    let f = &s.found;
    let job = &s.job.progress;
    let groups: Vec<&Group> = f.groups.iter().filter(|g| g.kind == s.kind).collect();
    let count = |k: Kind| f.groups.iter().filter(|g| g.kind == k).count();
    let new = f.total - f.heard;
    let more = |g: &&Group| {
        let gone = g.files.iter().skip(1).filter(|i| !f.fixed[**i]);
        gone.map(|i| u64::try_from(f.files[*i].1.size).unwrap_or(0))
            .sum::<u64>()
    };
    let frees: u64 = groups.iter().map(more).sum();
    let from = s.page * GROUPS;
    super::page(
        t!("Duplicates"),
        html! {
            (header(app, view, "/duplicates"))
            main {
                h1 { (t!("Duplicates")) }
                p .muted { (t!("groovelint compares the sound of your files, whatever their names and tags say. That happens here, nothing is sent anywhere. Nothing is deleted: what you choose goes to a trash, after a preview.")) }
                @if job.running {
                    div #lookup .notice .row {
                        span {
                            @if job.total == 0 { (t!("Comparing")) } @else { (t!("Listening: {} of {} files", job.done, job.total)) }
                            @if let Some(left) = s.job.left() { ", " (t!("about {} left", library::long((left as i64).max(60) * 1000))) }
                            (t!(". You can leave this page."))
                        }
                        form method="post" action="/duplicates" { button name="action" value="stop" { (t!("Stop")) } }
                    }
                }
                @if let Some(e) = &job.error { p .notice { (t!("Last problem: {}", visible(e))) } }
                div .cards {
                    section .group {
                        h2 { (t!("{} of {} files listened to", f.heard, f.total)) }
                        @if !job.running {
                            form method="post" action="/duplicates" .actions {
                                button .primary[new > 0] name="action" value="listen" {
                                    @if new > 0 { (t!("Listen to {} file|Listen to {} files", new)) } @else { (t!("Compare again")) }
                                }
                            }
                        }
                        p .muted { (t!("One minute of every file, and all of it where something could be the same.")) }
                    }
                    section .group {
                        h2 { (t!("Trash")) }
                        p { @if s.trash.0 == 0 { (t!("It is empty.")) } @else { (t!("{} file, {}|{} files, {}", s.trash.0, bytes(s.trash.1))) } }
                        a .button href="/duplicates/trash" { (t!("Open the trash")) }
                    }
                }
                nav .chips aria-label=(t!("Results")) {
                    @for k in [Kind::Same, Kind::Look, Kind::Albums] { a .on[k == s.kind] href=(url(k, 0)) { (name(k)) " " span { (count(k)) } } }
                }
                p .muted { (about(s.kind)) }
                @if groups.is_empty() { p { @if f.heard == 0 { (t!("Nothing is known yet. Let groovelint listen first.")) } @else { (t!("Nothing here.")) } } }
                @else {
                    form method="post" action="/duplicates" {
                        input type="hidden" name="show" value=(id(s.kind));
                        // Enter would press the first button
                        button .sr type="submit" name="action" value="chosen" tabindex="-1" aria-hidden="true" {}
                        ul .duplicates { @for g in groups.iter().skip(from).take(GROUPS) { (group(view, s, g)) } }
                        @if groups.len() > GROUPS {
                            p .actions {
                                @if s.page > 0 { a .button href=(url(s.kind, s.page - 1)) { (t!("Back")) } }
                                span { (t!("{} to {} of {}", from + 1, (from + GROUPS).min(groups.len()), groups.len())) }
                                @if from + GROUPS < groups.len() { a .button href=(url(s.kind, s.page + 1)) { (t!("Next")) } }
                            }
                        }
                        @if app.libraries.iter().any(|l| !view.config.may_write(&l.path)) {
                            div .notice { strong { (t!("groovelint may not change files here yet.")) " " } (t!("Allow it in the")) " " a href="/settings" { (t!("settings")) } "." }
                        }
                        div .actions {
                            button .primary name="action" value="chosen" { (t!("Preview: ticked files to the trash")) }
                            @if s.kind == Kind::Same && groups.len() > GROUPS {
                                button name="action" value="all" { (t!("Preview for all {} groups, {}", groups.len(), bytes(frees))) }
                            }
                        }
                    }
                }
                (settings(&view.config.duplicates, f.apart))
                (player(&view.config))
            }
        },
    )
}

pub fn trash(app: &App, view: &View, t: &Trash) -> Html {
    let days = view.config.duplicates.trash_days;
    let size: u64 = t.items.iter().map(|i| i.size).sum();
    super::page(
        t!("Trash"),
        html! {
            (header(app, view, "/duplicates/trash"))
            main {
                p { a href="/duplicates" { (t!("Back to the duplicates")) } }
                h1 { (t!("Trash")) }
                p .muted {
                    (t!("The files are in the hidden folder {} of each music folder.", groovelint_core::trash::FOLDER)) " "
                    @if days > 0 { (t!("They are deleted for good after {} days.", days)) } @else { (t!("They stay there until you delete them.")) }
                }
                @if let Some(asked) = &t.asked {
                    @let gone = t.items.iter().filter(|i| asked.contains(&i.change));
                    section .group {
                        h2 { (t!("Delete {} file for good?|Delete {} files for good?", asked.len())) }
                        p { (t!("That frees {}.", bytes(gone.map(|i| i.size).sum()))) " " strong { (t!("It cannot be undone.")) } }
                        form method="post" action="/duplicates/trash" {
                            @for c in asked { input type="hidden" name="c" value=(c); }
                            div .actions { button .danger name="action" value="sure" { (t!("Delete for good")) } a .button href="/duplicates/trash" { (t!("Cancel")) } }
                        }
                    }
                } @else if t.items.is_empty() { p { (t!("It is empty.")) } }
                @else {
                    p { (t!("{} file, {}|{} files, {}", t.items.len(), bytes(size))) }
                    form method="post" action="/duplicates/trash" {
                        div .scroll { table .twins {
                            thead { tr { th { span .sr { (t!("Choose")) } } th { (t!("File")) } th { (t!("Size")) } th { (t!("Since")) } th { span .sr { (t!("Actions")) } } } }
                            tbody { @for i in &t.items { tr {
                                td .tick { input type="checkbox" name="c" value=(i.change) checked aria-label=(t!("Choose {}", visible(&i.path.to_string_lossy()))); }
                                td .file {
                                    (visible(&i.path.to_string_lossy()))
                                    @if let Some(s) = &i.instead { br; span .muted { (t!("stayed: {}", visible(s))) } }
                                }
                                td { (bytes(i.size)) }
                                td { (ago(i.at)) }
                                td { a href={ "/changes/" (i.run) } { (t!("Change")) } }
                            } } }
                        } }
                        div .actions {
                            button .primary name="action" value="restore" { (t!("Bring back what is ticked")) }
                            button name="action" value="delete" { (t!("Delete what is ticked for good …")) }
                        }
                    }
                }
            }
        },
    )
}
