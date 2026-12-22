//! The pages. Works without JavaScript; `app.js` only adds live scan progress.

use crate::report::AlbumReport;
use crate::server::{App, Filter, ScanState, View};
use groovelint_core::album::{Album, Kind};
use groovelint_core::check::{Finding, REQUIRED, RULES};
use groovelint_core::config::Ignore;
use groovelint_core::db::Library;
use groovelint_core::text::visible;
use maud::{html, Html, DOCTYPE};
use std::collections::BTreeSet;

const PER_PAGE: usize = 100;

fn query(pairs: &[(&str, &str)]) -> String {
    let mut q = form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs.iter().filter(|(_, v)| !v.is_empty()) {
        q.append_pair(k, v);
    }
    q.finish()
}

fn folder_url(library: i64, folder: &str) -> String {
    // the music folder itself has an empty path, which must stay in the address
    let mut q = form_urlencoded::Serializer::new("/folder?".to_owned());
    q.append_pair("lib", &library.to_string());
    q.append_pair("folder", folder);
    q.finish()
}

fn page(title: &str, content: Html) -> Html {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                title { (title) " · groovelint" }
                link rel="icon" href="/static/icon.svg" type="image/svg+xml";
                link rel="stylesheet" href="/static/style.css";
                script src="/static/app.js" defer {}
            }
            body { (content) }
        }
    }
}

pub fn message(title: &str, text: &str) -> Html {
    page(
        title,
        html! {
            main .narrow {
                h1 { (title) }
                p { (visible(text)) }
                p { a href="/" { "Back to the overview" } }
            }
        },
    )
}

pub fn scan_text(s: &ScanState) -> String {
    match (s.running, s.finished) {
        (true, _) if s.total > 0 => format!("Reading {} of {} files", s.done, s.total),
        (true, _) => "Looking for changes".to_owned(),
        (false, Some(t)) => {
            let minutes = t.elapsed().as_secs() / 60;
            match minutes {
                0 => "Scanned just now".to_owned(),
                1..=119 => format!("Scanned {minutes} min ago"),
                _ => format!("Scanned {} h ago", minutes / 60),
            }
        }
        (false, None) => "Not scanned yet".to_owned(),
    }
}

fn header(app: &App, view: &View, back: &str) -> Html {
    let scan = app.scan_state();
    html! {
        header .top {
            a .brand href="/" { img src="/static/icon.svg" alt="" width="24" height="24"; "groovelint" }
            span #scan .muted data-running=(scan.running) role="status" { (scan_text(&scan)) }
            form method="post" action="/scan" {
                input type="hidden" name="back" value=(back);
                button disabled[scan.running] { "Scan now" }
            }
            a href="/settings" { "Settings" }
        }
        @if let Some(e) = &view.config_error {
            div .notice {
                strong { "The configuration file has an error. " }
                "The last working settings are in use."
                pre { (visible(e)) }
            }
        }
        @if !scan.errors.is_empty() {
            div .notice {
                strong { "The last scan had problems." }
                ul { @for e in scan.errors.iter().take(10) { li { (visible(e)) } } }
                @if scan.errors.len() > 10 { p { "… and " (scan.errors.len() - 10) " more" } }
            }
        }
    }
}

pub fn index(app: &App, view: &View, filter: &Filter) -> Html {
    let totals = &view.report.summary;
    let words: Vec<String> = filter.q.split_whitespace().map(str::to_lowercase).collect();
    let hits: Vec<&AlbumReport> = view
        .report
        .albums
        .iter()
        .filter(|a| filter.rule.is_empty() || a.findings.iter().any(|f| f.rule == filter.rule))
        .filter(|a| {
            if words.is_empty() {
                return true;
            }
            let names = [Some(&a.folder), a.artist.as_ref(), a.title.as_ref()];
            let text: String = names
                .into_iter()
                .flatten()
                .fold(String::new(), |s, n| s + &n.to_lowercase() + "\n");
            words.iter().all(|w| text.contains(w))
        })
        .collect();
    let pages = hits.len().div_ceil(PER_PAGE).max(1);
    let current = filter.page.min(pages - 1);
    let link = |rule: &str, page: usize| {
        let page = if page == 0 {
            String::new()
        } else {
            page.to_string()
        };
        format!(
            "/?{}",
            query(&[("rule", rule), ("q", &filter.q), ("page", &page)])
        )
    };
    let several = app.libraries.len() > 1;
    page(
        "Problems",
        html! {
            (header(app, view, "/"))
            main {
                h1 {
                    @if totals.files == 0 { "No music found yet" }
                    @else if totals.albums_with_findings == 0 { "Everything is fine" }
                    @else { (totals.albums_with_findings) " of " (totals.albums) " albums need attention" }
                }
                p .muted { (totals.files) " files, " (totals.findings) " problems" }
                nav .chips aria-label="Filter by rule" {
                    a .on[filter.rule.is_empty()] href=(link("", 0)) { "All" }
                    @for (rule, about) in RULES {
                        @if let Some(n) = totals.by_rule.get(rule) {
                            a .on[filter.rule == *rule] href=(link(rule, 0)) title=(about) {
                                (rule) " " span { (n) }
                            }
                        }
                    }
                }
                form .search {
                    @if !filter.rule.is_empty() { input type="hidden" name="rule" value=(filter.rule); }
                    input type="search" name="q" value=(filter.q) placeholder="Album, artist or folder"
                        aria-label="Search";
                    button { "Search" }
                }
                @if hits.is_empty() && totals.findings > 0 { p { "Nothing matches this filter." } }
                ul .albums {
                    @for a in hits.iter().skip(current * PER_PAGE).take(PER_PAGE) {
                        li {
                            a href=(folder_url(a.library_id, &a.folder)) {
                                strong { (album_name(a.kind, a.title.as_deref())) }
                                @if let Some(artist) = &a.artist { " " span { (visible(artist)) } }
                                @else if a.kind == Kind::Compilation { " " span { "Various artists" } }
                                small {
                                    @if several { (visible(&a.library)) "/" }
                                    (folder_name(&a.folder))
                                }
                            }
                            ul { @for f in &a.findings { li { (finding(f)) } } }
                        }
                    }
                }
                @if pages > 1 {
                    nav .pages aria-label="Pages" {
                        @if current > 0 { a href=(link(&filter.rule, current - 1)) { "Previous" } }
                        span { "Page " (current + 1) " of " (pages) }
                        @if current + 1 < pages { a href=(link(&filter.rule, current + 1)) { "Next" } }
                    }
                }
            }
        },
    )
}

fn folder_name(folder: &str) -> String {
    if folder.is_empty() {
        "(music folder)".to_owned()
    } else {
        visible(folder)
    }
}

fn album_name(kind: Kind, title: Option<&str>) -> String {
    match (kind, title) {
        (Kind::Loose, _) => "Loose tracks".to_owned(),
        (_, Some(t)) => visible(t),
        (_, None) => "Unknown album".to_owned(),
    }
}

fn finding(f: &Finding) -> Html {
    html! { code .rule { (f.rule) } " " (visible(&f.message)) }
}

fn ignore_button(entry: &Ignore, back: &str, text: &str) -> Html {
    html! {
        form method="post" action="/ignore" {
            (exception_fields(entry))
            input type="hidden" name="back" value=(back);
            button { (text) }
        }
    }
}

fn exception_fields(entry: &Ignore) -> Html {
    let fields = [
        ("rule", &entry.rule),
        ("folder", &entry.folder),
        ("artist", &entry.artist),
    ];
    html! {
        @for (name, value) in fields {
            @if let Some(v) = value { input type="hidden" name=(name) value=(v); }
        }
    }
}

/// Shows spaces at the start and end, which are invisible otherwise.
fn tag(value: Option<&str>) -> Html {
    let Some(v) = value else {
        return html! { span .muted { "–" } };
    };
    let core = v.trim();
    let start = v.len() - v.trim_start().len();
    let spaces = |s: &str| "␣".repeat(s.chars().count());
    html! {
        @if core.is_empty() { mark { (spaces(v)) } }
        @else {
            @if start > 0 { mark { (spaces(&v[..start])) } }
            (visible(core))
            @if start + core.len() < v.len() { mark { (spaces(&v[start + core.len()..])) } }
        }
    }
}

fn duration(ms: i64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn folder(
    app: &App,
    view: &View,
    lib: &Library,
    folder: &str,
    albums: &[(Album<'_>, Vec<Finding>)],
) -> Html {
    let here = folder_url(lib.id, folder);
    let name = album_name(albums[0].0.kind, albums[0].0.title.as_deref());
    // an exception for the whole music folder would switch everything off
    let can_ignore = !folder.is_empty();
    page(
        &name,
        html! {
            (header(app, view, &here))
            main {
                p { a href="/" { "All problems" } }
                p .path { (visible(&lib.path.join(folder).to_string_lossy())) }
                @for (i, (album, findings)) in albums.iter().enumerate() {
                    @let affected: BTreeSet<&str> =
                        findings.iter().flat_map(|f| &f.files).map(String::as_str).collect();
                    section .album {
                        @if i == 0 && album.kind != Kind::Loose {
                            img .cover src={ "/cover?" (query(&[("lib", &lib.id.to_string()), ("folder", folder)])) }
                                alt="Cover" width="160" height="160";
                        }
                        div {
                            h1 { (album_name(album.kind, album.title.as_deref())) }
                            @if let Some(artist) = &album.artist { p { (visible(artist)) } }
                            @if findings.is_empty() { p { "No problems, or only ignored ones." } }
                            ul .findings {
                                @for f in findings {
                                    li {
                                        span { (finding(f)) }
                                        @if can_ignore {
                                            (ignore_button(&Ignore {
                                                rule: Some(f.rule.to_owned()),
                                                folder: Some(folder.to_owned()),
                                                artist: None,
                                            }, &here, "Ignore here"))
                                        }
                                    }
                                }
                            }
                            @if can_ignore && !findings.is_empty() {
                                div .actions {
                                    (ignore_button(&Ignore {
                                        folder: Some(folder.to_owned()),
                                        ..Ignore::default()
                                    }, &here, "Ignore this folder completely"))
                                    @if let Some(artist) = &album.artist {
                                        (ignore_button(&Ignore {
                                            artist: Some(artist.clone()),
                                            ..Ignore::default()
                                        }, &here, &format!("Ignore everything by {}", visible(artist))))
                                    }
                                }
                            }
                        }
                    }
                    div .scroll {
                        table {
                            thead { tr {
                                th { "Disc" } th { "No." } th { "Title" } th { "Artist" } th { "Album" }
                                th { "Album artist" } th { "Genre" } th { "Date" } th { "Length" } th { "File" }
                            } }
                            tbody {
                                @for f in &album.files {
                                    @let path = f.path.to_string_lossy();
                                    @let short = f.path.strip_prefix(&album.folder).unwrap_or(&f.path);
                                    tr .affected[affected.contains(path.as_ref())] {
                                        @match &f.track {
                                            Ok(t) => {
                                                td { (tag(t.disc_number.as_deref())) }
                                                td { (tag(t.track_number.as_deref())) }
                                                td { (tag(t.title.as_deref())) }
                                                td { (tag(t.artist.as_deref())) }
                                                td { (tag(t.album.as_deref())) }
                                                td { (tag(t.album_artist.as_deref())) }
                                                td { (tag(t.genre.as_deref())) }
                                                td { (tag(t.date.as_deref())) }
                                                td { (duration(t.duration_ms)) }
                                            }
                                            Err(e) => { td colspan="9" { "Unreadable: " (visible(e)) } }
                                        }
                                        td .file { (visible(&short.to_string_lossy())) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        },
    )
}

pub fn settings(app: &App, view: &View) -> Html {
    let c = &view.config;
    page(
        "Settings",
        html! {
            (header(app, view, "/settings"))
            main .narrow {
                p { a href="/" { "All problems" } }
                h1 { "Settings" }
                form method="post" action="/settings" {
                    fieldset {
                        legend { "Rules" }
                        @for (rule, about) in RULES {
                            label .check {
                                input type="checkbox" name="rule" value=(rule)
                                    checked[!c.disabled.iter().any(|d| d == rule)];
                                span { code { (rule) } br; span .muted { (about) } }
                            }
                        }
                    }
                    fieldset {
                        legend { "Required tags" }
                        div .columns {
                            @for (tag, _) in REQUIRED {
                                label .check {
                                    input type="checkbox" name="tag" value=(tag)
                                        checked[c.required_tags.iter().any(|t| t == tag)];
                                    span { (tag) }
                                }
                            }
                        }
                        label .check {
                            input type="checkbox" name="always_album_artist" checked[c.always_album_artist];
                            span {
                                "Always require an album artist" br;
                                span .muted { "Otherwise only if the tracks have different artists" }
                            }
                        }
                    }
                    fieldset {
                        legend { "Limits" }
                        label {
                            "Report missing tracks if at least this much of the album is there (percent)"
                            input type="number" name="min_album_percent" min="0" max="100" required
                                value=(c.min_album_percent);
                        }
                        label {
                            "Smallest acceptable cover (pixels, shorter side)"
                            input type="number" name="min_cover_pixels" min="0" max="10000" required
                                value=(c.min_cover_pixels);
                        }
                    }
                    fieldset {
                        legend { "Allowed genres" }
                        label {
                            "One per line. Empty allows all."
                            textarea name="genres" rows="8" { (c.genres.join("\n")) }
                        }
                    }
                    button .primary { "Save" }
                }
                h2 { "Exceptions" }
                @if c.ignore.is_empty() {
                    p .muted { "None yet. Open an album to ignore a rule, a folder or an artist." }
                }
                ul .findings {
                    @for i in &c.ignore {
                        li {
                            span {
                                @match &i.rule { Some(r) => code .rule { (r) }, None => "Everything" }
                                @if let Some(f) = &i.folder { " in " (visible(f)) }
                                @if let Some(a) = &i.artist { " by " (visible(a)) }
                            }
                            form method="post" action="/unignore" {
                                (exception_fields(i))
                                input type="hidden" name="back" value="/settings";
                                button { "Remove" }
                            }
                        }
                    }
                }
            }
        },
    )
}
