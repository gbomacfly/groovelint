//! The pages. Works without JavaScript; `app.js` only adds live scan progress.

pub mod access;
pub mod backups;
pub mod covers;
pub mod export;
pub mod files;
pub mod groups;
pub mod library;
pub mod mapping;
pub mod matching;
pub mod playlists;
pub mod setup;
pub mod smart;
pub mod sort;
pub mod sound;
pub mod tools;

use crate::report::AlbumReport;
use crate::server::{lock, App, Filter, ScanState, View};
use groovelint_core::album::{key, Album, Kind};
use groovelint_core::check::{Finding, REQUIRED, RULES};
use groovelint_core::config::{Config, CoverSource, Feature, Ignore};
use groovelint_core::cue::{self, Song};
use groovelint_core::db::{File, Library};
use groovelint_core::edit::id3v1::{self, Sync};
use groovelint_core::edit::Fields;
use groovelint_core::filename::SUGGESTIONS;
use groovelint_core::fixes;
use groovelint_core::is_cover;
use groovelint_core::journal::{Change, Hash, Run, Status, Values};
use groovelint_core::text::visible;
use maud::{html, Html, DOCTYPE};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PER_PAGE: usize = 100;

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

const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/tag/");
const GUIDE: &str = "https://github.com/gbomacfly/groovelint/blob/";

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
                link rel="stylesheet" href={ "/static/style.css?" (VERSION) };
                script src={ "/static/app.js?" (VERSION) } defer {}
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

pub fn still_changing(run: i64) -> Html {
    page(
        "Files are still being changed",
        html! {
            main .narrow {
                h1 { "Files are still being changed" }
                p { "A new preview is possible as soon as this is finished." }
                p { a href={ "/changes/" (run) } { "Show the progress" } }
            }
        },
    )
}

pub fn scan_text(s: &ScanState) -> String {
    match (s.running, s.finished) {
        (true, _) if s.total > 0 => {
            format!("{} {} of {} files", s.activity, s.done, s.total)
        }
        (true, _) if s.activity == "Reading" => "Looking for changes".to_owned(),
        (true, _) => format!("{} files", s.activity),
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
    // where the page belongs in the menu
    let place = back.split(['/', '?']).nth(1).unwrap_or_default();
    let place = match place {
        "folder" => "",
        "cover" => "covers",
        "backup" | "access" => "settings",
        p => p,
    };
    let here = |url: &str| (url[1..] == *place).then_some("page");
    html! {
        header .top {
            a .brand href="/" { img src="/static/icon.svg" alt="" width="24" height="24"; "groovelint" }
            a .version href={ (RELEASES) "v" (VERSION) } rel="noreferrer" title="Release notes" { "v" (VERSION) }
            span #scan .muted data-running=(scan.running) role="status" { (scan_text(&scan)) }
            form method="post" action="/scan" {
                input type="hidden" name="back" value=(back);
                button disabled[scan.running] { "Scan now" }
            }
            nav {
                a href="/" aria-current=[here("/")] { "Problems" }
                @for (feature, url, title) in [
                    (Feature::Library, "/library", "Library"),
                    (Feature::Files, "/files", "Files"),
                    (Feature::Genres, "/genres", "Genres"),
                    (Feature::FileNames, "/filenames", "File names"),
                    (Feature::Matching, "/match", "Matching"),
                    (Feature::Covers, "/covers", "Covers"),
                    (Feature::Sort, "/sort", "Sort"),
                    (Feature::Playlists, "/playlists", "Playlists"),
                    (Feature::Export, "/export", "Export"),
                    (Feature::Actions, "/groups", "Actions"),
                ] {
                    @if view.config.has(feature) { a href=(url) aria-current=[here(url)] { (title) } }
                }
                a href="/changes" aria-current=[here("/changes")] { "Changes" }
                a href="/settings" aria-current=[here("/settings")] { "Settings" }
                a href={ (GUIDE) "v" (VERSION) "/docs/GUIDE.md" } rel="noreferrer" { "Help" }
            }
        }
        @if let Some(e) = &view.config_error {
            div .notice {
                strong { "The configuration file has an error. " }
                "The last working settings are in use."
                pre { (visible(e)) }
            }
        }
        @if back != "/backup" && view.config.has(Feature::Backup) && app.backups().state.failed_for(&view.config.backup) {
            div .notice { strong { "The last backup failed. " } a href="/backup" { "Details" } }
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
                @if view.config.has(Feature::Fixes) && fixes::RULES.contains(&filter.rule.as_str()) && !hits.is_empty() {
                    div .notice .row { span { "groovelint can fix this everywhere at once, as far as the answer is certain. You see a preview first." } (fix_button(None, "", &filter.rule)) }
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
        @if v.contains('\0') { (visible(&v.replace('\0', " / "))) }
        @else if core.is_empty() { mark { (spaces(v)) } }
        @else {
            @if start > 0 { mark { (spaces(&v[..start])) } }
            (visible(core))
            @if start + core.len() < v.len() { mark { (spaces(&v[start + core.len()..])) } }
        }
    }
}

pub fn duration(ms: i64) -> String {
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
    let c = &view.config;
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
                        @if i == 0 {
                            div .art {
                                @if album.kind != Kind::Loose {
                                    img .cover src={ "/cover?" (query(&[("lib", &lib.id.to_string()), ("folder", folder)])) }
                                        alt="Cover" width="160" height="160";
                                }
                                @if c.has(Feature::Covers) { a href=(covers::edit_url(lib.id, folder)) { "Change cover" } }
                            }
                        }
                        div {
                            h1 { (album_name(album.kind, album.title.as_deref())) }
                            @if let Some(artist) = &album.artist {
                                p { @if c.has(Feature::Library) { a href=(library::url(library::ARTIST, artist, "")) { (visible(artist)) } } @else { (visible(artist)) } }
                            }
                            @if findings.is_empty() { p { "No problems, or only ignored ones." } }
                            ul .findings {
                                @for f in findings {
                                    li {
                                        span { (finding(f)) }
                                        @if c.has(Feature::Fixes) && fixes::possible(album, f, c) { (fix_button(Some(lib.id), folder, f.rule)) }
                                        // the music folder itself would be everything
                                        @if can_ignore && f.rule == "path-wrong" { (sort_button(lib.id, folder)) }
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
                            @if c.has(Feature::Matching) && album.files.iter().all(|f| f.sheet.is_none()) {
                                p { a href=(sound::url(lib.id, folder)) { "Recognize by sound" } }
                            }
                            @if c.has(Feature::Matching) && matching::possible(album) {
                                p { a href=(matching::url(lib.id, folder, album.title.as_deref().unwrap_or_default())) { "Compare with MusicBrainz" } }
                            }
                            @if can_ignore && c.has(Feature::FileNames) && findings.iter().any(|f| f.rule == "tag-missing") {
                                p { a href={ "/filenames?" (query(&[("folder", folder)])) } { "Fill in tags from the file names" } }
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
                                @if c.has(Feature::Listen) { th { span .sr { "Listen" } } }
                                th { "Disc" } th { "No." } th { "Title" } th { "Artist" } th { "Album" }
                                th { "Album artist" } th { "Genre" } th { "Date" } th { "Length" } th { "File" }
                            } }
                            tbody {
                                @for f in &album.files {
                                    @let path = f.path.to_string_lossy();
                                    @let short = f.path.strip_prefix(&album.folder).unwrap_or(&f.path);
                                    tr .affected[affected.contains(path.as_ref())] {
                                        @if c.has(Feature::Listen) { td .c-play { (play_button(c, lib.id, f)) } }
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
                                        td .file { (file_link(c, lib.id, &path, &short.to_string_lossy())) }
                                    }
                                }
                            }
                        }
                    }
                    @for f in album.files.iter().filter(|f| f.sheet.is_some()) {
                        (songs(c, lib.id, f, &songs_of(&lib.path, f)))
                    }
                }
            }
            (player(c))
        },
    )
}

/// Starts a file in the player at the bottom; only there with JavaScript.
fn play_button(c: &Config, library: i64, f: &File) -> Html {
    let path = f.path.to_string_lossy();
    let track = f.track.as_ref().ok();
    let title = track.and_then(|t| t.title.as_deref());
    let title = title.unwrap_or_else(|| path.rsplit('/').next().unwrap_or(&path));
    let artist = track.and_then(|t| t.artist.as_deref()).unwrap_or_default();
    html! {
        @if c.has(Feature::Listen) {
            button .play type="button" tabindex="-1" data-play={ (library) ":" (path) } data-title=(visible(title)) data-artist=(visible(artist))
                aria-label={ "Listen to " (visible(title)) } title="Listen" { "▶" }
        }
    }
}

/// The tracks in the cue sheet of a file.
pub fn songs_of(library: &Path, f: &File) -> Vec<Song> {
    let read = |path: &Path| cue::read(library, path).ok();
    let found = f.sheet.as_ref().and_then(|s| read(&s.path));
    found.map(|(_, songs)| songs).unwrap_or_default()
}

/// Tracks inside a file, which the player can go to.
fn songs(c: &Config, library: i64, f: &File, all: &[Song]) -> Html {
    let path = f.path.to_string_lossy();
    let track = f.track.as_ref().ok();
    let artist = track.and_then(|t| t.artist.as_deref());
    let end = track.map_or(0, |t| t.duration_ms);
    let sheet = f.sheet.as_ref().map(|s| s.path.to_string_lossy());
    let sheet = sheet.as_deref().unwrap_or_default();
    html! {
        @if !all.is_empty() {
            details .songs open[all.len() <= 30] {
                summary { (all.len()) " tracks in the cue sheet " code { (visible(sheet.rsplit('/').next().unwrap_or(sheet))) } }
                ol .tracks {
                    @for (i, s) in all.iter().enumerate() {
                        @let title = s.title.clone().unwrap_or_else(|| format!("Track {}", s.number));
                        @let by = s.artist.as_deref().or(artist).unwrap_or_default();
                        @let length = all.get(i + 1).map_or(end, |n| n.start_ms) - s.start_ms;
                        li {
                            @if c.has(Feature::Listen) {
                                button .play type="button" tabindex="-1" data-play={ (library) ":" (path) } data-from=(s.start_ms as f64 / 1000.0)
                                    data-title=(visible(&title)) data-artist=(visible(by)) aria-label={ "Listen to " (visible(&title)) } title="Listen" { "▶" }
                            }
                            span .number { (s.number) }
                            span .name { (visible(&title)) @if let Some(a) = &s.artist { " " span .muted { (visible(a)) } } }
                            span .muted { @if length > 0 { (duration(length)) } }
                        }
                    }
                }
            }
        }
    }
}

fn player(c: &Config) -> Html {
    html! { @if c.has(Feature::Listen) { script src={ "/static/player.js?" (VERSION) } defer {} } }
}

/// Leads to the file browser, if there is one.
fn file_link(c: &Config, library: i64, path: &str, text: &str) -> Html {
    html! {
        @if c.has(Feature::Files) {
            a href=(files::file_url(library, path)) { (visible(text)) }
        } @else { (visible(text)) }
    }
}

/// The pages that belong to the settings.
fn settings_links(c: &Config, here: &str) -> Html {
    html! {
        nav .chips aria-label="Settings" {
            @for (url, text) in [("/settings", "Rules and files"), ("/backup", "Backup"), ("/access", "Login"), ("/setup", "Setup")] {
                @if url != "/backup" || c.has(Feature::Backup) { a .on[url == here] href=(url) { (text) } }
            }
        }
    }
}

fn rule_fields(c: &Config) -> Html {
    html! {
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
    }
}

fn tag_fields(c: &Config) -> Html {
    html! {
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
        }
    }
}

fn writable_fields(app: &App, c: &Config) -> Html {
    html! {
        fieldset {
            legend { "Changing files" }
            p .muted {
                "Off by default. Leave it off for folders whose tags another program manages, "
                "such as Lidarr: it would overwrite the changes."
            }
            @for lib in &app.libraries {
                @let path = lib.path.to_string_lossy();
                label .check {
                    input type="checkbox" name="writable" value=(path) checked[c.may_write(&lib.path)];
                    span { "groovelint may change files in " (visible(&path)) }
                }
            }
        }
    }
}

fn feature_fields(c: &Config) -> Html {
    html! {
        fieldset {
            legend { "Features" }
            @for f in Feature::ALL {
                label .check {
                    input type="checkbox" name="feature" value=(f.name()) checked[c.has(f)];
                    span { (f.title()) br; span .muted { (f.describe()) } }
                }
            }
        }
    }
}

pub fn settings(app: &App, view: &View) -> Html {
    let c = &view.config;
    page(
        "Settings",
        html! {
            (header(app, view, "/settings"))
            main {
                (settings_links(c, "/settings"))
                h1 { "Settings" }
                form .flow method="post" action="/settings" {
                    (rule_fields(c))
                    (tag_fields(c))
                    fieldset {
                        legend { "Limits" }
                        label .check {
                            input type="checkbox" name="always_album_artist" checked[c.always_album_artist];
                            span {
                                "Always require an album artist" br;
                                span .muted { "Otherwise only if the tracks have different artists" }
                            }
                        }
                        label .check {
                            input type="checkbox" name="check_case" checked[c.check_case];
                            span {
                                "Report titles in CAPITALS or all in lower case" br;
                                span .muted { "Only if most titles of an album are like that" }
                            }
                        }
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
                    (writable_fields(app, c))
                    input type="hidden" name="features" value="1";
                    (feature_fields(c))
                    fieldset #online {
                        legend { "Information from the internet" }
                        label .check {
                            input type="checkbox" name="online" checked[c.online.enabled];
                            span {
                                "Ask MusicBrainz and Wikipedia" br;
                                span .muted { "On the pages of the library, and under Matching. Names of artists, albums and genres are sent there, but only of the pages you open and the albums you compare." }
                            }
                        }
                        label { "Language of the texts, such as en or de"
                            input type="text" name="online_language" value=(c.online.language) maxlength="12" required autocomplete="off";
                        }
                        label { "MusicBrainz server"
                            input type="text" name="online_server" value=(c.online.musicbrainz) required autocomplete="off";
                        }
                        label { "Ask again after this many days (0: only with the Refresh button)"
                            input type="number" name="refresh_days" value=(c.online.refresh_days) min="0" max="3650" required;
                        }
                        label .check {
                            input type="checkbox" name="refresh" checked[c.online.refresh];
                            span {
                                "Refresh in the background" br;
                                span .muted { "Otherwise, old information is renewed when you open its page. Until there is something new, the old information stays." }
                            }
                        }
                        @let refresh = lock(&app.online.refresh).clone();
                        @let stored = app.online.old(&c.online, false).map_or(0, |o| o.1);
                        @if refresh.running {
                            p #refreshing { "Refreshing: " (refresh.done) " of " (refresh.total) ". You can leave this page. " }
                            button name="action" value="stop" formaction="/library/refresh" formnovalidate { "Stop" }
                        } @else if stored > 0 {
                            p .muted { (stored) " artists, albums and genres are stored." @if let Some(e) = &refresh.error { " Last problem: " (visible(e)) } }
                            button formaction="/library/refresh" formnovalidate disabled[!c.online.enabled] { "Refresh all now" }
                        }
                        p { strong { "Covers" } br; span .muted { "Asked only when you look for covers. Artist and title are sent there." } }
                        @for s in CoverSource::ALL {
                            label .check { input type="checkbox" name="covers" value=(s.id()) checked[c.online.covers.contains(&s)]; span { (s.title()) } }
                        }
                    }
                    fieldset #acoustid {
                        legend { "Recognize music by its sound" }
                        p .muted { "With AcoustID, for files without usable tags. Asked only when you want it. Fingerprints and lengths of the files are sent there, never the music itself, names or tags." }
                        p { "Both keys are free: " a href="https://acoustid.org/new-application" target="_blank" rel="noreferrer" { "one for the program" } " and " a href="https://acoustid.org/api-key" target="_blank" rel="noreferrer" { "one of your own" } ". They are kept in the configuration file." }
                        @for (name, title, set) in [("acoustid_key", "Key of the application", !c.online.acoustid_key.is_empty()), ("acoustid_user", "Your own key", !c.online.acoustid_user.is_empty())] {
                            label { (title)
                                input type="password" name=(name) placeholder=(if set { "saved; enter a new one to change it" } else { "not set" }) autocomplete="new-password";
                            }
                        }
                        @if c.online.can_listen() { label .check { input type="checkbox" name="acoustid_off" value="on"; span { "Remove both keys" } } }
                    }
                    fieldset {
                        legend { "ID3v1 in MP3 files" }
                        p .muted {
                            "What happens to the old tag at the end of the file whenever groovelint changes an MP3. "
                            "To treat files without another change, use “ID3v1 and ID3v2” in the file browser or an action group."
                        }
                        @for s in Sync::ALL {
                            label .check {
                                input type="radio" name="id3v1" value=(tools::sync_name(s)) checked[c.id3v1 == s];
                                span {
                                    @if s == Sync::Off { "Only follow where it said the same before" } @else { (s.describe()) }
                                }
                            }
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

pub fn genres(app: &App, view: &View) -> Html {
    let c = &view.config;
    // different spellings end up next to each other
    let mut groups: BTreeMap<String, Vec<(&str, usize)>> = BTreeMap::new();
    let without = view.report.genres.get("").copied().unwrap_or(0);
    for (genre, n) in view.report.genres.iter().filter(|(g, _)| !g.is_empty()) {
        groups.entry(key(genre)).or_default().push((genre, *n));
    }
    let returned: usize = (c.genre_map.keys())
        .filter_map(|g| view.report.genres.get(g))
        .sum();
    page(
        "Genres",
        html! {
            (header(app, view, "/genres"))
            main {
                h1 { (groups.values().map(Vec::len).sum::<usize>()) " genres" }
                p .muted {
                    "Select the genres to merge and enter the one they should get. "
                    "You see a preview before anything changes."
                }
                div .row .spaced {
                    span .muted {
                        @match c.genre_map.len() {
                            0 => "Nothing is remembered for new files yet.",
                            1 => "1 genre is remembered for new files.",
                            n => { (n) " genres are remembered for new files." },
                        }
                    }
                    a .button href="/genres/mapping" { "Edit the mapping" }
                }
                @if returned > 0 {
                    form .notice .row method="post" action="/genres/again" {
                        span { "Genres you have merged before are back on " (returned) " tracks." }
                        button { "Merge them again" }
                    }
                }
                form method="post" action="/genres" {
                    div .merge {
                        label { "New genre"
                            input type="text" name="target" list="known" autocomplete="off" required;
                        }
                        datalist #known {
                            @for g in view.report.genres.keys().filter(|g| !g.is_empty()) { option value=(g) {} }
                        }
                        label { "If a track has other genres, too"
                            select name="others" {
                                option value="keep" { "keep them" }
                                option value="replace" { "remove them" }
                            }
                        }
                        (folder_input(""))
                        label .check {
                            input type="checkbox" name="remember" checked;
                            span { "Remember for new files" }
                        }
                        button .primary { "Preview" }
                    }
                    ul .genres {
                        @if without > 0 {
                            li {
                                label .check {
                                    input type="checkbox" name="genre" value="";
                                    span { em { "No genre" } " " span .muted { (without) } }
                                }
                            }
                        }
                        @for group in groups.values() {
                            li .similar[group.len() > 1] {
                                @for (genre, n) in group {
                                    label .check {
                                        input type="checkbox" name="genre" value=(genre);
                                        span { (tag(Some(genre))) " " span .muted { (n) } }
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

fn folder_input(value: &str) -> Html {
    html! {
        label { "Only in this folder"
            input type="text" name="folder" value=(value) placeholder="everywhere" autocomplete="off";
        }
    }
}

/// The files, and what to do about them.
fn unmatched_files(c: &Config, files: &[(i64, PathBuf)]) -> Html {
    const SHOWN: usize = 100;
    html! {
        ul .files {
            @for (lib, f) in files.iter().take(SHOWN) {
                @let path = f.to_string_lossy();
                li { (file_link(c, *lib, &path, &path)) }
            }
        }
        @if files.len() > SHOWN { p { "… and " (files.len() - SHOWN) " more" } }
        p .muted {
            @if c.has(Feature::Files) { "Click a file to edit its tags. " }
            "If the folder is named after the artist, use the pattern " code { "<artist>/<title>" }
            " and enter the folder under “Only in this folder”."
        }
    }
}

pub fn no_name_fits(c: &Config, files: &[(i64, PathBuf)]) -> Html {
    page(
        "No name fits",
        html! {
            main {
                h1 { "No name fits" }
                p { "These files need tags, but their names do not fit the pattern:" }
                (unmatched_files(c, files))
                p { a href="/filenames" { "Choose another pattern" } }
            }
        },
    )
}

pub fn filenames(app: &App, view: &View, folder: &str, unmatched: &[(i64, PathBuf)]) -> Html {
    page(
        "File names",
        html! {
            (header(app, view, "/filenames"))
            main {
                h1 { "Tags from file names" }
                p .muted {
                    "Fills in what is missing, for example artist and title from “Avoure - Aura.mp3”. "
                    "You see a preview before anything changes."
                }
                form .cards method="post" action="/filenames" {
                    fieldset {
                        legend { "Pattern" }
                        label .check {
                            input type="radio" name="pattern" value="" checked;
                            span {
                                "Automatic" br;
                                span .muted { "Recognises artist, title and track number for files without artist or title" }
                            }
                        }
                        @for p in SUGGESTIONS {
                            label .check {
                                input type="radio" name="pattern" value=(p);
                                code { (p) }
                            }
                        }
                        label { "Your own pattern"
                            input .wide type="text" name="custom" placeholder="<genre>/<artist>/<title> [<skip>]" autocomplete="off";
                        }
                        p .muted {
                            "Fields: " code { "<artist> <title> <album> <album artist> <track> <genre>" }
                            ", and " code { "<skip>" } " for text to leave out. Folders are separated by /."
                        }
                    }
                    div {
                    fieldset {
                        legend { "Options" }
                        (folder_input(folder))
                        label .check {
                            input type="checkbox" name="brackets";
                            span { "Remove [text in square brackets] from the end of titles" }
                        }
                        label .check {
                            input type="checkbox" name="overwrite";
                            span { "Also replace tags that are already there" }
                        }
                    }
                    button .primary { "Preview" }
                    }
                }
                @if !unmatched.is_empty() {
                    h2 { "Not recognised by “Automatic”: " (unmatched.len()) }
                    (unmatched_files(&view.config, unmatched))
                }
            }
        },
    )
}

pub fn bytes(n: u64) -> String {
    match n {
        0..=1_048_575 => format!("{} KB", n.div_ceil(1024)),
        1_048_576..=1_073_741_823 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        _ => format!("{:.2} GB", n as f64 / 1_073_741_824.0),
    }
}

/// For problems that need no decision. Without a library, for everything.
fn fix_button(library: Option<i64>, folder: &str, rule: &str) -> Html {
    html! {
        @if fixes::RULES.contains(&rule) {
            form method="post" action="/fix" {
                @if let Some(l) = library { input type="hidden" name="lib" value=(l); }
                input type="hidden" name="folder" value=(folder);
                input type="hidden" name="rule" value=(rule);
                button { "Fix" }
            }
        }
    }
}

fn sort_button(library: i64, folder: &str) -> Html {
    html! {
        form method="post" action="/sort/album" {
            input type="hidden" name="lib" value=(library);
            input type="hidden" name="folder" value=(folder);
            button { "Sort" }
        }
    }
}

fn ago(created: i64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let minutes = (now.map_or(0, |d| d.as_secs() as i64) - created).max(0) / 60;
    match minutes {
        0 => "just now".to_owned(),
        1..=119 => format!("{minutes} min ago"),
        120..=2879 => format!("{} h ago", minutes / 60),
        _ => format!("{} days ago", minutes / 1440),
    }
}

fn run_state(run: &Run) -> String {
    if !run.started {
        let skipped = run.count(Status::Skipped);
        let planned = run.total() - skipped;
        return match skipped {
            0 => format!("Preview for {planned} files, nothing changed yet"),
            _ => format!("Preview for {planned} files, {skipped} left out, nothing changed yet"),
        };
    }
    let parts = [
        (Status::Done, "changed"),
        (Status::Undone, "restored"),
        (Status::Failed, "not changed because of a problem"),
        (Status::Planned, "still open"),
        (Status::Skipped, "left out"),
    ];
    let parts: Vec<String> = parts
        .into_iter()
        .filter(|(s, _)| run.count(*s) > 0)
        .map(|(s, text)| format!("{} {text}", run.count(s)))
        .collect();
    format!("{} files: {}", run.total(), parts.join(", "))
}

fn pager(url: &str, current: usize, pages: usize) -> Html {
    html! {
        @if pages > 1 {
            nav .pages aria-label="Pages" {
                @if current > 0 { a href={ (url) "?page=" (current - 1) } { "Previous" } }
                span { "Page " (current + 1) " of " (pages) }
                @if current + 1 < pages { a href={ (url) "?page=" (current + 1) } { "Next" } }
            }
        }
    }
}

pub fn runs(app: &App, view: &View, runs: &[Run], current: usize, pages: usize) -> Html {
    page(
        "Changes",
        html! {
            (header(app, view, "/changes"))
            main {
                h1 { "Changes" }
                @if runs.is_empty() { p .muted { "Nothing has been changed yet." } }
                ul .albums {
                    @for r in runs {
                        li {
                            a href={ "/changes/" (r.id) } {
                                strong { (visible(&r.title)) }
                                small { (ago(r.created)) }
                            }
                            span { (run_state(r)) }
                        }
                    }
                }
                (pager("/changes", current, pages))
            }
        },
    )
}

pub fn run(
    app: &App,
    view: &View,
    run: &Run,
    changes: &[Change],
    folders: &BTreeMap<PathBuf, usize>,
    current: usize,
    elsewhere: usize,
) -> Html {
    let url = format!("/changes/{}", run.id);
    let here = match current {
        0 => url.clone(),
        n => format!("{url}?page={n}"),
    };
    let action = |name: &str, change: Option<i64>, class: &str, text: &str, off: bool| {
        html! {
            form method="post" action=(url) {
                input type="hidden" name="action" value=(name);
                input type="hidden" name="back" value=(here);
                @if let Some(c) = change { input type="hidden" name="change" value=(c); }
                button class=(class) disabled[off] { (text) }
            }
        }
    };
    let locked: Vec<String> = app
        .libraries
        .iter()
        .filter(|l| !view.config.may_write(&l.path))
        .filter(|l| changes.iter().any(|c| c.plan.library == l.path))
        .map(|l| visible(&l.path.to_string_lossy()))
        .collect();
    let state = app.scan_state();
    let busy = state.running;
    let pending = app.pending(run.id);
    let open = run.count(Status::Planned) + run.count(Status::Failed);
    let done = run.count(Status::Done);
    let pages = run.total().div_ceil(PER_PAGE).max(1);
    page(
        &run.title,
        html! {
            (header(app, view, &here))
            main {
                p { a href="/changes" { "All changes" } }
                h1 { (visible(&run.title)) }
                @if pending {
                    div .progress role="status" {
                        strong #progress data-run=(run.id) {
                            @if state.run == Some(run.id) { (scan_text(&state)) }
                            @else { "Waiting until the current scan or change is finished" }
                        }
                        span .muted { "This runs in the background and can take a while for large files. The page updates by itself." }
                    }
                } @else {
                    p { (run_state(run)) }
                }
                @if !locked.is_empty() && (open > 0 || done > 0) {
                    div .notice {
                        strong { "groovelint may not change files here yet. " }
                        "Allow it for " (locked.join(", ")) " in the " a href="/settings" { "settings" } "."
                    }
                }
                @if elsewhere > 0 && !pending {
                    form .notice method="post" action="/sort/after" {
                        input type="hidden" name="run" value=(run.id);
                        p { (elsewhere) @if elsewhere == 1 { " file belongs" } @else { " files belong" } " in another folder with the new tags." }
                        button { "Show where" }
                    }
                }
                @if !pending { div .actions {
                    @if open > 0 {
                        @let text = if run.started && run.count(Status::Failed) > 0 {
                            format!("Try {open} files again")
                        } else if run.started {
                            format!("Change the other {open} files")
                        } else {
                            format!("Change {open} files")
                        };
                        (action("apply", None, "primary", &text, busy || !locked.is_empty()))
                    }
                    @if done > 0 {
                        (action("undo", None, "", &format!("Undo all {done}"), busy || !locked.is_empty()))
                    }
                    @if !run.started { (action("discard", None, "", "Discard", false)) }
                } }
                (sort::folders(run, folders))
                div .scroll.list-of-changes {
                    table {
                        thead { tr { th { "File" } th { "Change" } th { "State" } th {} } }
                        tbody {
                            @for c in changes {
                                tr .affected[c.status == Status::Failed] .off[c.status == Status::Skipped] {
                                    td .file { (visible(&c.plan.path.to_string_lossy())) }
                                    td .change { (difference(run.id, c)) }
                                    td {
                                        (c.status.name())
                                        @if let Some(m) = &c.message { ": " (visible(m)) }
                                    }
                                    td {
                                        @match c.status {
                                            Status::Planned if !run.started && !pending =>
                                                (action("toggle", Some(c.id), "", "Leave out", false)),
                                            Status::Skipped if !run.started && !pending && c.plan.before != c.plan.after =>
                                                (action("toggle", Some(c.id), "", "Include", false)),
                                            Status::Done =>
                                                (action("undo", Some(c.id), "", "Undo", busy || !locked.is_empty())),
                                            _ => {}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                (pager(&url, current, pages))
            }
        },
    )
}

fn difference(run: i64, c: &Change) -> Html {
    let (before, after) = (&c.plan.before, &c.plan.after);
    let picture = |hash: &Hash| {
        html! {
            img .small src={ "/picture/" (run) "/" (hash) } alt="" width="72" height="72" loading="lazy";
        }
    };
    let pictures = |what: &str, old: &[Hash], new: &[Hash]| {
        html! {
            div .pictures {
                span .muted { (what) }
                @for p in old { (picture(p)) }
                @if !old.is_empty() { "→" }
                @for p in new { (picture(p)) }
                @if new.is_empty() { em { "removed" } }
            }
        }
    };
    match (before, after) {
        (Values::Id3 { tags: a, id3v1: x }, Values::Id3 { tags: b, id3v1: y }) => {
            html! { (fields(a, b)) @if x != y { (id3v1_change(x.as_deref(), y.as_deref())) } }
        }
        (Values::Embedded { pictures: old, .. }, Values::Embedded { pictures: new, .. }) => {
            pictures("embedded", old, new)
        }
        (Values::Version { id3v2: old, .. }, Values::Version { id3v2: new, .. }) => {
            html! { del { "ID3v2." (old) } " → ID3v2." (new) }
        }
        (Values::Place { .. }, Values::Place { place }) if before != after => sort::place(place),
        (Values::File { file: old }, Values::File { file: new }) if !is_cover(&c.plan.path) => {
            html! {
                @match (old, new) {
                    (None, _) => "New playlist",
                    (_, None) => "Removed",
                    _ => "New contents, such as the paths of the files in it",
                }
            }
        }
        (Values::File { file: old }, Values::File { file: new }) => {
            pictures("file", old.as_slice(), new.as_slice())
        }
        _ => match (before.tags(), after.tags()) {
            (Some(before), Some(after)) => fields(before, after),
            _ => html! {},
        },
    }
}

fn id3v1_change(before: Option<&str>, after: Option<&str>) -> Html {
    let read = |t: Option<&str>| {
        let tag = t.and_then(id3v1::from_hex);
        tag.map(|t| id3v1::parse(&t)).unwrap_or_default()
    };
    let (old, mut new) = (read(before), read(after));
    if after.is_none() {
        return html! { div { span .muted { "ID3v1: " } em { "removed" } } };
    }
    new.retain(|f, v| old.get(f).map_or(!v.is_empty(), |o| o != v));
    html! {
        @if before.is_none() { div { span .muted { "ID3v1: " } "new" } }
        div .indent { (fields(&old, &new)) }
    }
}

fn fields(before: &Fields, after: &Fields) -> Html {
    html! {
        @for (field, new) in after {
            @let old = before.get(field).map_or(&[][..], Vec::as_slice);
            div {
                span .muted { (field.name()) ": " }
                @if !old.is_empty() { del { (values(old)) } " → " }
                @if new.is_empty() { em { "empty" } } @else { (values(new)) }
            }
        }
    }
}

fn values(genres: &[String]) -> Html {
    html! {
        @for (i, g) in genres.iter().enumerate() { @if i > 0 { " / " } (tag(Some(g))) }
        @if genres.is_empty() { (tag(None)) }
    }
}
