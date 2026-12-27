//! The pages for comparing albums with MusicBrainz.

use super::*;
use crate::server::matching::{Found, Overview, Row, Subject};
use groovelint_core::matching::{Names, Part, Release, Tone};
use groovelint_core::t;

pub use crate::server::matching::possible;

/// Albums of one list.
const SHOWN: usize = 200;

pub fn url(library: i64, folder: &str, album: &str) -> String {
    let mut q = form_urlencoded::Serializer::new(format!("/match/album?lib={library}"));
    q.append_pair("folder", folder).append_pair("album", album);
    q.finish()
}

/// To the comparison with an album that the sound pointed to.
pub fn sound_url(
    library: i64,
    folder: &str,
    rows: &[crate::server::sound::Row],
    group: &str,
) -> String {
    // the same title as the group of these files has
    let files: Vec<_> = rows.iter().map(|r| r.file.clone()).collect();
    let albums = groovelint_core::album::group(&files);
    let title = albums
        .first()
        .and_then(|a| a.title.clone())
        .unwrap_or_default();
    format!(
        "{}&{}",
        url(library, folder, &title),
        query(&[("id", group)])
    )
}

/// The address with everything that was asked for.
fn full(s: &Subject, path: &str, release: Option<&str>) -> String {
    let mut q = form_urlencoded::Serializer::new(format!("{path}?lib={}", s.lib));
    q.append_pair("folder", &s.folder);
    q.append_pair("album", &s.album);
    for (name, value) in [
        ("artist", s.artist.as_deref()),
        ("title", s.title.as_deref()),
        ("id", s.id.as_deref()),
        ("release", release),
    ] {
        if let Some(v) = value {
            q.append_pair(name, v);
        }
    }
    q.finish()
}

fn hidden(s: &Subject) -> Html {
    html! {
        input type="hidden" name="lib" value=(s.lib);
        input type="hidden" name="folder" value=(s.folder);
        input type="hidden" name="album" value=(s.album);
    }
}

fn consent() -> Html {
    html! {
        p { (t!("groovelint can compare your albums with MusicBrainz, a free database of music. Artists and titles of the albums are sent there, and your IP address; never files. This also switches on the information on the pages of the library, which asks MusicBrainz and Wikipedia.")) }
        button .primary name="action" value="on" { (t!("Switch on")) }
    }
}

pub fn switched_off(s: &Subject) -> Html {
    html! { form method="post" action="/match/album" { (hidden(s)) (consent()) } }
}

pub fn failed(s: &Subject, error: &str) -> Html {
    html! {
        div .notice data-again {
            p { (t!("MusicBrainz could not be asked: {}", visible(error))) }
            a href=(full(s, "/match/album", s.release.as_deref())) { (t!("Try again")) }
        }
    }
}

pub fn album(app: &App, view: &View, s: &Subject) -> Html {
    let here = url(s.lib, &s.folder, &s.album);
    let part = full(s, "/match/part", s.release.as_deref());
    page(
        t!("Matching"),
        html! {
            (header(app, view, &here))
            main {
                p { a href=(folder_url(s.lib, &s.folder)) { (t!("Back to the album")) } " · " a href="/match" { (t!("All albums")) } }
                h1 { @if s.album.is_empty() { (visible(&folder_name(&s.folder))) } @else { (visible(&s.album)) } }
                p .path { (visible(&folder_name(&s.folder))) }
                @let job = lock(&app.online.sound_job).clone();
                @if job.progress.running && job.place == (s.lib, s.folder.clone()) {
                    div #lookup .notice { (t!("Listening: {} of {} files", job.progress.done, job.progress.total)) }
                } @else {
                @if let (true, Some(e)) = (job.place == (s.lib, s.folder.clone()), &job.progress.error) { p .notice { (t!("Last problem: {}", visible(e))) } }
                section #online data-src=(part) aria-live="polite" {
                    p .muted { (t!("Comparing with MusicBrainz … This can take a few seconds, because it answers only one question per second.")) }
                    noscript { p { a href=(part) { (t!("Show the comparison")) } } }
                }
                }
            }
        },
    )
}

fn search(f: &Found<'_>) -> Html {
    html! {
        details open[f.releases.is_empty()] {
            summary { (t!("Look for something else")) }
            form .online-search method="get" action="/match/album" {
                (hidden(f.subject))
                label { (t!("Artist")) input type="text" name="artist" value=(f.sought.artist) autocomplete="off"; }
                label { (t!("Album")) input type="text" name="title" value=(f.sought.title) required autocomplete="off"; }
                button { (t!("Search")) }
            }
            form .online-search method="get" action="/match/album" {
                (hidden(f.subject))
                label { (t!("Or paste the address of an album or an edition"))
                    input type="text" name="id" placeholder="https://musicbrainz.org/release/…" required autocomplete="off"; }
                button { (t!("Use this")) }
            }
        }
    }
}

fn edition(r: &Release) -> String {
    let mut formats: Vec<(&str, usize)> = Vec::new();
    for m in r.media.iter().filter(|m| !m.format.is_empty()) {
        match formats.iter_mut().find(|(f, _)| *f == m.format) {
            Some((_, n)) => *n += 1,
            None => formats.push((&m.format, 1)),
        }
    }
    let format = |(f, n): &(&str, usize)| {
        if *n > 1 {
            format!("{n} × {f}")
        } else {
            (*f).to_owned()
        }
    };
    let formats: Vec<String> = formats.iter().map(format).collect();
    let label = match (r.label.as_str(), r.catalog.as_str()) {
        (l, "") => l.to_owned(),
        (l, c) => format!("{l} ({c})"),
    };
    let tracks = t!("{} tracks", r.tracks());
    let all = [
        &r.date,
        &r.country,
        &formats.join(" + "),
        &tracks,
        &label,
        &r.about,
    ];
    let all: Vec<&str> = all
        .into_iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    all.join(" · ")
}

fn wrong(f: &Found<'_>, id: &str, action: &str, text: &str) -> Html {
    html! {
        form method="post" action="/match/album" {
            (hidden(f.subject))
            input type="hidden" name="wrong" value=(id);
            button name="action" value=(action) { (text) }
        }
    }
}

/// Old and new value, if they differ.
fn versus(own: Option<&str>, new: &str) -> Html {
    let own = own.unwrap_or_default();
    html! {
        @if own != new && !own.is_empty() { del { (visible(own)) } br; }
        (visible(new))
    }
}

pub fn part(f: &Found<'_>) -> Html {
    html! {
        @if let Some((i, m)) = f.ranked.order.get(f.shown) {
            @let r = &f.releases[*i];
            @if f.releases.len() > 1 {
                ul .tiles .releases {
                    @for (n, (i, m)) in f.ranked.order.iter().enumerate() {
                        @let r = &f.releases[*i];
                        li {
                            a href=(full(f.subject, "/match/album", Some(&r.id))) aria-current=[(n == f.shown).then_some("true")] {
                                strong { (m.score) " % " (visible(&r.title)) }
                                small { (visible(&r.artist)) }
                                small { (visible(&edition(r))) }
                            }
                        }
                    }
                }
            }
            h2 { (visible(&r.artist)) " – " (visible(&r.title)) }
            p { (visible(&edition(r))) " · " a href={ "https://musicbrainz.org/release/" (r.id) } target="_blank" rel="noreferrer" { "MusicBrainz" } }
            p .verdict {
                strong { (m.score) " %" } " "
                @if f.shown == 0 && f.ranked.sure { span .sure { (t!("Hardly any doubt")) } } @else { (t!("Please have a look")) }
            }
            ul .reasons {
                @for (tone, text) in &m.reasons {
                    @let (class, sign, say) = match tone { Tone::Good => ("good", "✓", "fits"), Tone::Doubt => ("doubt", "?", "doubtful"), Tone::Bad => ("bad", "✗", t!("does not fit")) };
                    li class=(class) { span .sign aria-hidden="true" { (sign) } span .sr { (say) ": " } (visible(text)) }
                }
                @if f.shown == 0 && f.ranked.editions {
                    li .doubt { span .sign aria-hidden="true" { "?" } (t!("Several editions fit equally well. If you know yours, choose it above; it only matters for date, label, barcode and IDs.")) }
                }
            }
            div .actions {
                (wrong(f, &r.group, "reject", t!("Not this album")))
                (wrong(f, &r.id, "reject", t!("Not this edition")))
            }
            (table(f, r, m))
            @if f.locked {
                div .notice {
                    strong { (t!("groovelint may not change files here yet.")) " " }
                    (t!("Allow it in the")) " " a href="/settings" { (t!("settings")) } "."
                }
            } @else if !m.pairs.is_empty() { (take(f, r)) }
        } @else {
            p { (t!("Nothing found on MusicBrainz.")) }
        }
        @if f.new > 0 && !f.ranked.sure {
            @if f.can_listen {
                form method="post" action="/match/album" .actions {
                    (hidden(f.subject))
                    button name="action" value="listen" { (t!("Recognize by sound")) }
                    span .muted { (t!("Files to listen to: {}, about half a second each", f.new)) }
                }
            } @else {
                p .muted { (t!("groovelint can also recognize music by its sound.")) " " a href="/settings#acoustid" { (t!("Set it up")) } }
            }
        }
        (search(f))
        @if !f.rejected.is_empty() {
            details {
                summary { (t!("Rejected: {}", f.rejected.len())) }
                ul .rejected {
                    @for id in &f.rejected {
                        li { code { (id) } " " (wrong(f, id, "allow", t!("Allow again"))) }
                    }
                }
            }
        }
    }
}

fn table(f: &Found<'_>, r: &Release, m: &groovelint_core::matching::Match) -> Html {
    let several = r.media.len() > 1;
    html! {
        div .scroll {
            table .match {
                thead { tr { th { (t!("No.")) } th { (t!("Title")) } th { (t!("Artist")) } th { (t!("Length")) } th { (t!("Yours")) } th { (t!("File")) } } }
                tbody {
                    @for (n, (disc, number, song)) in r.songs().enumerate() {
                        @let pair = m.of_song(n);
                        @let file = pair.map(|p| f.album.files[p.file]);
                        @let track = file.and_then(|f| f.track.as_ref().ok());
                        tr .missing[file.is_none()] {
                            td { @if several { (disc) "-" } (number) }
                            td .change { (versus(track.and_then(|t| t.title.as_deref()), &song.title)) }
                            td .change { (versus(track.and_then(|t| t.artist.as_deref()), &song.artist)) }
                            td { @if song.length_ms > 0 { (duration(song.length_ms)) } }
                            td { @if let Some(t) = track { (duration(t.duration_ms)) } }
                            td .file { @match file { Some(f) => (visible(&name_of(&f.path))), None => (t!("missing")) } }
                        }
                    }
                    @for (_, file) in f.album.files.iter().enumerate().filter(|(i, _)| m.of_file(*i).is_none()) {
                        tr .affected {
                            td {}
                            td colspan="2" { (t!("Not on this release")) }
                            td {}
                            td { @if let Ok(t) = &file.track { (duration(t.duration_ms)) } }
                            td .file { (visible(&name_of(&file.path))) }
                        }
                    }
                }
            }
        }
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn take(f: &Found<'_>, r: &Release) -> Html {
    html! {
        form method="post" action="/match/album" {
            (hidden(f.subject))
            input type="hidden" name="release" value=(r.id);
            fieldset {
                legend { (t!("What to take over")) }
                div .parts {
                    @for p in Part::ALL {
                        label { (p.name())
                            select name=(p.id()) {
                                option value="replace" selected[f.take.replace.contains(&p)] { (t!("from MusicBrainz")) }
                                option value="fill" selected[f.take.fill.contains(&p)] { (t!("only if empty")) }
                                option value="" selected[!f.take.replace.contains(&p) && !f.take.fill.contains(&p)] { (t!("keep mine")) }
                            }
                        }
                    }
                }
                label .names { (t!("Names of artists, albums and tracks"))
                    select name="names" {
                        @for n in Names::ALL { option value=(n.id()) selected[f.take.names == n] { (n.title()) } }
                    }
                    span .muted { (t!("Your language is “{}”, see", visible(&f.language))) " " a href="/settings#online" { (t!("settings")) } (t!(". Titles have other names only where MusicBrainz has a transliterated edition.")) }
                }
                label .check { input type="checkbox" name="first_date" value="1" checked[f.take.first_date];
                    span { (t!("Date of the first edition")) @if !r.first_date.is_empty() { " (" (visible(&r.first_date)) ")" } } }
                label .check { input type="checkbox" name="remember" value="1" checked;
                    span { (t!("Remember this choice")) br; span .muted { (t!("Also for many albums at once")) } } }
                div .actions { button .primary name="action" value="plan" { (t!("Preview")) } }
            }
        }
    }
}

fn list(rows: &[Row]) -> Html {
    html! {
        ul .tiles {
            @for r in rows.iter().take(SHOWN) {
                li {
                    a href=(url(r.library, &r.folder, &r.album)) {
                        strong {
                            @if r.album.is_empty() { (visible(&folder_name(&r.folder))) }
                            @else { @if !r.artist.is_empty() { (visible(&r.artist)) " – " } (visible(&r.album)) }
                        }
                        @if !r.result.release.is_empty() { small { (r.result.score) " % " (visible(&r.result.about)) } }
                        small { (visible(&folder_name(&r.folder))) }
                    }
                }
            }
        }
        @if rows.len() > SHOWN { p { (t!("… and {} more", rows.len() - SHOWN)) } }
    }
}

pub fn overview(app: &App, view: &View, o: &Overview) -> Html {
    let p = &o.job;
    page(
        t!("Matching"),
        html! {
            (header(app, view, "/match"))
            main {
                h1 { (t!("Matching")) }
                p .muted { (t!("Compares whole albums with MusicBrainz: titles, lengths, order and number of tracks. You see a preview before anything changes.")) }
                @if !view.config.online.enabled {
                    form method="post" action="/match" { fieldset { legend { "MusicBrainz" } (consent()) } }
                } @else {
                    @if p.running {
                        div #lookup .notice .row {
                            span { (t!("Comparing: {} of {} albums. You can leave this page.", p.done, p.total)) }
                            form method="post" action="/match" { button name="action" value="stop" { (t!("Stop")) } }
                        }
                    }
                    @if let Some(e) = &p.error { p .notice { (t!("Last problem: {}", visible(e))) } }
                    p {
                        (t!("Albums: {}. Already matched: {}.", o.albums, o.matched)) " "
                        @if o.planned > 0 { (t!("In a")) " " a href="/changes" { (t!("preview")) } ": " (o.planned) ". " }
                        (t!("Not compared yet: {}.", o.open))
                    }
                    div .cards {
                        @if !p.running && o.open + o.unsure.len() + o.nothing.len() > 0 {
                            form method="post" action="/match" {
                                fieldset {
                                    legend { (t!("Compare albums")) }
                                    p { (t!("In the background, about 15 albums per minute. What has been found stays, even if you stop.")) }
                                    (folder_input(""))
                                    label .check { input type="checkbox" name="again" value="1"; span { (t!("Also those that have been compared before")) } }
                                    @if view.config.online.can_listen() {
                                        label .check { input type="checkbox" name="listen" value="1"; span { (t!("Listen to the files where the tags are not enough")) br; span .muted { (t!("About half a second more per file")) } } }
                                    }
                                    div .actions { button .primary name="action" value="start" { (t!("Start")) } }
                                }
                            }
                        }
                        @if !o.sure.is_empty() && !p.running {
                            form method="post" action="/match" {
                                fieldset {
                                    legend { (t!("Take over what is sure")) }
                                    p { (t!("Albums with hardly any doubt: {}. Up to 200 at a time.", o.sure.len())) }
                                    p .muted { (t!("If it is open which edition you have, label, barcode and the ID of the edition are left out, and the date is that of the first edition.")) }
                                    (folder_input(""))
                                    label .check { input type="checkbox" name="incomplete" value="1" checked; span { (t!("Also albums with missing tracks")) br; span .muted { (t!("Afterwards, your tags say how many tracks the whole album has, unless the edition is open")) } } }
                                    div .actions { button .primary name="action" value="plan" { (t!("Preview")) } }
                                }
                            }
                        }
                    }
                    @if !o.unsure.is_empty() { h2 { (t!("Please have a look: {}", o.unsure.len())) } (list(&o.unsure)) }
                    @if !o.sure.is_empty() { h2 { (t!("Hardly any doubt: {}", o.sure.len())) } (list(&o.sure)) }
                    @if !o.nothing.is_empty() { h2 { (t!("Nothing found: {}", o.nothing.len())) } (list(&o.nothing)) }
                }
            }
        },
    )
}
