//! The pages. Works without JavaScript; `app.js` only adds live scan progress.

pub mod about;
pub mod access;
pub mod activity;
pub mod analysis;
pub mod api;
pub mod backups;
pub mod colors;
pub mod covers;
pub mod duplicates;
pub mod export;
pub mod files;
pub mod groups;
pub mod help;
pub mod inbox;
pub mod library;
pub mod mapping;
pub mod matching;
pub mod mcp;
pub mod nfo;
pub mod notify;
pub mod playlists;
pub mod programs;
pub mod prowlarr;
pub mod quality;
pub mod search;
pub mod setup;
pub mod since;
pub mod smart;
pub mod sort;
pub mod sound;
pub mod stats;
pub mod tdarr;
pub mod tidy;
pub mod tools;

use crate::look::{self, Theme};
use crate::report::AlbumReport;
use crate::server::help as guide;
use crate::server::{lock, App, Filter, ScanState, View};
use groovelint_core::album::{album_folder, key, order_of, Album, Kind};
use groovelint_core::check::{Finding, REQUIRED, RULES};
use groovelint_core::config::{Config, CoverSource, Feature, Ignore};
use groovelint_core::connect::Folder;
use groovelint_core::cue::{self, Song};
use groovelint_core::db::{Column, File, Library};
use groovelint_core::edit::id3v1::{self, Sync};
use groovelint_core::edit::Fields;
use groovelint_core::filename::SUGGESTIONS;
use groovelint_core::fixes;
use groovelint_core::i18n::{self, tr};
use groovelint_core::is_cover;
use groovelint_core::journal::{Change, Hash, Run, Status, Values};
use groovelint_core::playlist;
use groovelint_core::text::visible;
use groovelint_core::traktor;
use groovelint_core::trash;
use groovelint_core::{n, t};
use maud::{html, Html, DOCTYPE};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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
const GUIDE: &str = "https://gbomacfly.github.io/groovelint/";

fn website() -> String {
    let german = look::now().language.is_some_and(|l| l.code == "de");
    format!("{GUIDE}{}", if german { "de/" } else { "" })
}

fn page(title: &str, content: Html) -> Html {
    let look = look::now();
    let code = look.language.map_or("en", |l| &l.code);
    let theme = (look.theme != Theme::Auto).then_some(look.theme.id());
    let scheme = theme.unwrap_or("light dark");
    html! {
        (DOCTYPE)
        html lang=(code) data-theme=[theme] {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content=(scheme);
                title { (title) " · groovelint" }
                link rel="icon" href="/static/icon.svg" type="image/svg+xml";
                link rel="stylesheet" href={ "/static/style.css?" (VERSION) };
                link rel="stylesheet" href="/static/colors.css" id="colors";
                script src={ "/static/texts.js?" (VERSION) "-" (code) } defer {}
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
                p { a href="/" { (t!("Back to the overview")) } }
            }
        },
    )
}

pub fn still_changing(run: i64) -> Html {
    page(
        t!("Files are still being changed"),
        html! {
            main .narrow {
                h1 { (t!("Files are still being changed")) }
                p { (t!("A new preview is possible as soon as this is finished.")) }
                p { a href={ "/changes/" (run) } { (t!("Show the progress")) } }
            }
        },
    )
}

pub fn scan_text(s: &ScanState) -> String {
    match (s.running, s.finished) {
        (true, _) if s.total > 0 => {
            t!("{} {} of {} files", tr(s.activity), s.done, s.total)
        }
        (true, _) if s.activity == "Tidying up" => t!("Tidying up the database").to_owned(),
        (true, _) if s.activity == "Finishing" => t!("Updating the overview").to_owned(),
        (true, _) if s.activity == "Reading" => t!("Looking for changes").to_owned(),
        (true, _) => t!("{} files …", tr(s.activity)),
        (false, Some(t)) => {
            let minutes = t.elapsed().as_secs() / 60;
            match minutes {
                0 => t!("Scanned just now").to_owned(),
                1..=119 => t!("Scanned {} min ago", minutes),
                _ => t!("Scanned {} h ago", minutes / 60),
            }
        }
        (false, None) => t!("Not scanned yet").to_owned(),
    }
}

/// A group of the menu. What is switched off is left out; a single one needs no group.
fn group(view: &View, place: &str, title: &str, all: &[(Feature, &str, &str)]) -> Html {
    let on = |url: &str| url[1..] == *place;
    let all: Vec<_> = all.iter().filter(|a| view.config.has(a.0)).collect();
    let link = |url: &str, title: &str| html! { a href=(url) aria-current=[on(url).then_some("page")] { (title) } };
    html! {
        @match all[..] {
            [] => {},
            [(_, url, title)] => (link(url, title)),
            _ => details .menu name="menu" {
                summary .on[all.iter().any(|a| on(a.1))] { (title) }
                div { @for (_, url, title) in all { (link(url, title)) } }
            }
        }
    }
}

/// Colours and language, for this browser only.
fn look_form(back: &str) -> Html {
    let look = look::now();
    let chosen = look.language.filter(|_| look.chosen);
    html! {
        form method="post" action="/look" {
            input type="hidden" name="back" value=(back);
            label { (t!("Light or dark"))
                select name="theme" {
                    @for theme in Theme::ALL {
                        option value=(theme.id()) selected[theme == look.theme] {
                            (match theme {
                                Theme::Auto => t!("like the system"),
                                Theme::Light => t!("light"),
                                Theme::Dark => t!("dark"),
                            })
                        }
                    }
                }
            }
            label { (t!("Language"))
                select name="language" {
                    option value="" { (t!("like the browser")) }
                    @for l in i18n::languages() {
                        option value=(l.code) lang=(l.code) selected[chosen.is_some_and(|c| c.code == l.code)] { (l.name) }
                    }
                }
            }
            button { (t!("Apply")) }
        }
    }
}

fn header(app: &App, view: &View, back: &str) -> Html {
    let scan = app.scan_state();
    let jobs = app.busy();
    // where the page belongs in the menu
    let place = back.split(['/', '?']).nth(1).unwrap_or_default();
    let place = match place {
        "folder" => "",
        "cover" => "covers",
        "backup" | "access" | "notify" | "programs" | "prowlarr" | "tdarr" | "database" | "api"
        | "ai" | "look" | "setup" => "settings",
        p => p,
    };
    let here = |url: &str| (url[1..] == *place).then_some("page");
    html! {
        header .top {
            a .brand href="/" { img src="/static/icon.svg" alt="" width="24" height="24"; "groovelint" }
            a .version href={ (RELEASES) "v" (VERSION) } target="_blank" rel="noreferrer" title=(t!("Release notes")) { "v" (VERSION) }
            form .seek method="get" action="/search" role="search" {
                input #seek type="search" name="q" maxlength="200" placeholder=(t!("Search everything")) aria-label=(t!("Search everything")) aria-keyshortcuts="/ Control+K" title=(t!("Search everything (key: /)")) autocomplete="off";
            }
            a .scan .muted href="/activity" { span #scan data-running=(scan.running) data-generation=(app.generation()) role="status" { (scan_text(&scan)) } }
            form method="post" action="/scan" {
                input type="hidden" name="back" value=(back);
                button disabled[scan.running] { (t!("Scan now")) }
            }
            @if back != "/help" { a #help .button href={ "/help/" (guide::for_page(back)) } title=(t!("Help for this page")) { "? " (t!("Help")) } }
            nav aria-label=(t!("Menu")) {
                a href="/" aria-current=[here("/")] { (t!("Problems")) }
                (group(view, place, t!("Collection"), &[
                    (Feature::Library, "/library", t!("Library")),
                    (Feature::Files, "/files", t!("Files")),
                    (Feature::Playlists, "/playlists", t!("Playlists")),
                    (Feature::Export, "/export", t!("Export")),
                    (Feature::Statistics, "/statistics", t!("Statistics")),
                ]))
                (group(view, place, t!("Tidy up"), &[
                    (Feature::Genres, "/genres", t!("Genres")),
                    (Feature::FileNames, "/filenames", t!("File names")),
                    (Feature::Matching, "/match", t!("Matching")),
                    (Feature::Covers, "/covers", t!("Covers")),
                    (Feature::Nfo, "/nfo", t!("NFO files")),
                    (Feature::Analysis, "/analysis", t!("BPM and key")),
                    (Feature::Duplicates, "/duplicates", t!("Duplicates")),
                    (Feature::Quality, "/quality", t!("Quality")),
                    (Feature::Sort, "/sort", t!("Sort")),
                    (Feature::Actions, "/groups", t!("Actions")),
                    (Feature::Inbox, "/inbox", t!("Inbox")),
                ]))
                a href="/changes" aria-current=[here("/changes")] { (t!("Changes")) }
                a href="/activity" aria-current=[here("/activity")] {
                    (t!("Activity")) span #jobs hidden[jobs == 0] { (jobs) }
                }
                details .menu name="menu" {
                    summary .on[place == "settings"] { (t!("Settings")) }
                    div {
                        a href="/settings" aria-current=[(back == "/settings").then_some("page")] { (t!("Rules and files")) }
                        @if view.config.has(Feature::Backup) { a href="/backup" aria-current=[(back == "/backup").then_some("page")] { (t!("Backup")) } }
                        a href="/notify" aria-current=[(back == "/notify").then_some("page")] { (t!("Notifications")) }
                        a href="/programs" aria-current=[(back == "/programs").then_some("page")] { (t!("Other programs")) }
                        a href="/prowlarr" aria-current=[(back == "/prowlarr").then_some("page")] { "Prowlarr" }
                        a href="/tdarr" aria-current=[(back == "/tdarr").then_some("page")] { "Tdarr" }
                        a href="/database" aria-current=[(back == "/database").then_some("page")] { (t!("Database")) }
                        a href="/access" aria-current=[(back == "/access").then_some("page")] { (t!("Login")) }
                        @if view.config.has(Feature::Api) { a href="/api" aria-current=[(back == "/api").then_some("page")] { (t!("API")) } }
                        @if view.config.has(Feature::Mcp) { a href="/ai" aria-current=[(back == "/ai").then_some("page")] { "MCP" } }
                        a href="/look" aria-current=[(back == "/look").then_some("page")] { (t!("Appearance")) }
                        a href="/setup" aria-current=[back.starts_with("/setup").then_some("page")] { (t!("Setup")) }
                        a href="/help" aria-current=[(back == "/help").then_some("page")] { (t!("Help")) }
                        (look_form(back))
                    }
                }
            }
        }
        @if let Some(e) = &view.config_error {
            div .notice {
                strong { (t!("The configuration file has an error.")) " " }
                (t!("The last working settings are in use."))
                pre { (visible(e)) }
            }
        }
        @if back != "/backup" && view.config.has(Feature::Backup) && app.backups().state.failed_for(&view.config.backup) {
            div .notice { strong { (t!("The last backup failed.")) " " } a href="/backup" { (t!("Details")) } }
        }
        @if !scan.errors.is_empty() {
            div .notice {
                strong { (t!("The last scan had problems.")) }
                ul { @for e in scan.errors.iter().take(10) { li { (visible(e)) } } }
                @if scan.errors.len() > 10 { p { (t!("… and {} more", scan.errors.len() - 10)) } }
            }
        }
    }
}

/// Why there are fewer files than in the folder.
fn others(app: &App) -> Html {
    const SHOWN: usize = 12;
    let mut sum: BTreeMap<String, usize> = BTreeMap::new();
    for (ending, n) in lock(&app.others).values().flatten() {
        *sum.entry(ending.clone()).or_default() += n;
    }
    let total: usize = sum.values().sum();
    let mut all: Vec<(String, usize)> = sum.into_iter().collect();
    all.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let rest: usize = all.iter().skip(SHOWN).map(|(_, n)| n).sum();
    html! {
        @if total > 0 {
            details .muted {
                summary { (t!("{} other file is not music, so it is not counted|{} other files are not music, so they are not counted", total)) }
                ul .chapters {
                    @for (ending, n) in all.iter().take(SHOWN) { li { (n) " × " @if ending.is_empty() { (t!("without an ending")) } @else { "." (visible(ending)) } } }
                    @if rest > 0 { li { (t!("{} others", rest)) } }
                }
                p { (t!("groovelint reads {}.", groovelint_core::AUDIO_EXTENSIONS.join(", "))) }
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
        t!("Problems"),
        html! {
            (header(app, view, "/"))
            main data-live {
                h1 {
                    @if totals.files == 0 { (t!("No music found yet")) }
                    @else if totals.albums_with_findings == 0 { (t!("Everything is fine")) }
                    @else { (t!("{} of {} albums need attention", totals.albums_with_findings, totals.albums)) }
                }
                p .muted { (t!("{} files, {} problems", totals.files, totals.findings)) }
                (others(app))
                nav .chips aria-label=(t!("Filter by rule")) {
                    a .on[filter.rule.is_empty()] href=(link("", 0)) { (t!("All")) }
                    @for (rule, about) in RULES {
                        @if let Some(n) = totals.by_rule.get(rule) {
                            a .on[filter.rule == *rule] href=(link(rule, 0)) title=(tr(about)) {
                                (rule) " " span { (n) }
                            }
                        }
                    }
                }
                form .search {
                    @if !filter.rule.is_empty() { input type="hidden" name="rule" value=(filter.rule); }
                    input type="search" name="q" value=(filter.q) placeholder=(t!("Album, artist or folder"))
                        aria-label=(t!("Search"));
                    button { (t!("Search")) }
                }
                @if view.config.has(Feature::Fixes) && fixes::everywhere(&filter.rule) && !hits.is_empty() {
                    div .notice .row { span { (t!("groovelint can fix this everywhere at once, as far as the answer is certain. You see a preview first.")) } (fix_button(None, "", &filter.rule)) }
                }
                @if filter.rule == "path-wrong" && !hits.is_empty() {
                    div .notice .row { span { (t!("groovelint can sort all of these files at once. You see a preview first.")) }
                        form method="post" action="/sort/album" { input type="hidden" name="folder" value=""; button { (t!("Sort")) } } }
                }
                @if filter.rule.starts_with("cover-") && view.config.has(Feature::Covers) && !hits.is_empty() {
                    div .notice .row { span { (t!("Covers can be searched for all albums at once.")) } a .button href="/covers" { (t!("Search covers")) } }
                }
                @if hits.is_empty() && totals.findings > 0 { p { (t!("Nothing matches this filter.")) } }
                ul .albums {
                    @for a in hits.iter().skip(current * PER_PAGE).take(PER_PAGE) {
                        li {
                            a href=(folder_url(a.library_id, &a.folder)) {
                                strong { (album_name(a.kind, a.title.as_deref())) }
                                @if let Some(artist) = &a.artist { " " span { (visible(artist)) } }
                                @else if a.kind == Kind::Compilation { " " span { (t!("Various artists")) } }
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
                    nav .pages aria-label=(t!("Pages")) {
                        @if current > 0 { a href=(link(&filter.rule, current - 1)) { (t!("Previous")) } }
                        span { (t!("Page {} of {}", current + 1, pages)) }
                        @if current + 1 < pages { a href=(link(&filter.rule, current + 1)) { (t!("Next")) } }
                    }
                }
            }
        },
    )
}

fn folder_name(folder: &str) -> String {
    if folder.is_empty() {
        t!("(music folder)").to_owned()
    } else {
        visible(folder)
    }
}

fn album_name(kind: Kind, title: Option<&str>) -> String {
    match (kind, title) {
        (Kind::Loose, _) => t!("Loose tracks").to_owned(),
        (_, Some(t)) => visible(t),
        (_, None) => t!("Unknown album").to_owned(),
    }
}

fn finding(f: &Finding) -> Html {
    html! { code .rule { (f.rule) } " " (visible(&f.message.to_string())) }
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
        @else if core.is_empty() { mark title=(t!("Space at the beginning or the end")) { (spaces(v)) } }
        @else {
            @if start > 0 { mark title=(t!("Space at the beginning or the end")) { (spaces(&v[..start])) } }
            (visible(core))
            @if start + core.len() < v.len() { mark title=(t!("Space at the beginning or the end")) { (spaces(&v[start + core.len()..])) } }
        }
    }
}

pub fn duration(ms: i64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Columns of the page of a folder.
const FOLDER_COLUMNS: [(&str, Column); 10] = [
    (n!("Disc"), Column::Disc),
    (n!("No."), Column::Track),
    (n!("Title"), Column::Title),
    (n!("Artist"), Column::Artist),
    (n!("Album"), Column::Album),
    (n!("Album artist"), Column::AlbumArtist),
    (n!("Genre"), Column::Genre),
    (n!("Date"), Column::Date),
    (n!("Length"), Column::Length),
    (n!("File"), Column::File),
];

/// Which folder is shown, and how.
pub struct FolderPlace<'a> {
    pub lib: &'a Library,
    pub folder: &'a str,
    pub sort: Column,
    pub desc: bool,
    pub locked: bool,
    /// Whether Traktor knows the files.
    pub traktor: bool,
}

impl FolderPlace<'_> {
    fn sorted(&self, by: Column, desc: bool) -> String {
        let mut to = folder_url(self.lib.id, self.folder);
        if by != Column::Order {
            let name = serde_json::to_value(by).unwrap_or_default();
            to += &format!("&sort={}", name.as_str().unwrap_or_default());
        }
        if desc {
            to += "&desc=1";
        }
        to
    }

    /// Files without a value stay last, whatever the direction.
    fn order<'f>(&self, files: &[&'f File]) -> Vec<&'f File> {
        let mut all = files.to_vec();
        if self.sort == Column::Order {
            all.sort_by_cached_key(|f| (order_of(f), &f.path));
            return all;
        }
        all.sort_by_cached_key(|f| playlist::auto::order(f, self.sort));
        if self.desc {
            let empty = |f: &&File| playlist::auto::order(f, self.sort).0;
            let end = all.iter().position(empty).unwrap_or(all.len());
            all[..end].reverse();
        }
        all
    }
}

pub fn folder(
    app: &App,
    view: &View,
    place: &FolderPlace<'_>,
    albums: &[(Album<'_>, Vec<Finding>)],
) -> Html {
    let c = &view.config;
    let (lib, folder) = (place.lib, place.folder);
    let here = place.sorted(place.sort, place.desc);
    let name = album_name(albums[0].0.kind, albums[0].0.title.as_deref());
    // an exception for the whole music folder would switch everything off
    let can_ignore = !folder.is_empty();
    page(
        &name,
        html! {
            (header(app, view, &here))
            main data-live {
                p { a href="/" { (t!("All problems")) } }
                p .path { (visible(&lib.path.join(folder).to_string_lossy())) }
                @for (i, (album, findings)) in albums.iter().enumerate() {
                    @let files = place.order(&album.files);
                    @let affected: BTreeSet<&str> =
                        findings.iter().flat_map(|f| &f.files).map(String::as_str).collect();
                    section .album {
                        @if i == 0 {
                            div .art {
                                @if album.kind != Kind::Loose {
                                    img .cover src={ "/cover?" (query(&[("lib", &lib.id.to_string()), ("folder", folder)])) }
                                        alt=(t!("Cover")) width="160" height="160";
                                }
                                @if c.has(Feature::Covers) { a href=(covers::edit_url(lib.id, folder)) { (t!("Change cover")) } }
                            }
                        }
                        div {
                            h1 { (album_name(album.kind, album.title.as_deref())) }
                            // the script can only fill one of them
                            @if albums.len() == 1 && about::open(app, c, album) {
                                div #online data-src={ "/folder/about?" (query(&[("lib", &lib.id.to_string()), ("folder", folder)])) } { (about::album(app, c, lib, album, None)) }
                            } @else { (about::album(app, c, lib, album, None)) }
                            @if findings.is_empty() { p { (t!("No problems, or only ignored ones.")) } }
                            ul .findings {
                                @for f in findings {
                                    li {
                                        span { (finding(f)) }
                                        @if c.has(Feature::Fixes) && fixes::possible(album, f, c) { (fix_button(Some(lib.id), folder, f.rule)) }
                                        @if f.rule.starts_with("cover-") && c.has(Feature::Covers) && album.kind != Kind::Loose { a .button href=(covers::edit_url(lib.id, folder)) { (t!("Search a cover")) } }
                                        @if f.rule == "genre-unknown" && c.has(Feature::Genres) && !fixes::possible(album, f, c) { a .button href="/genres" { (t!("Merge genres")) } }
                                        // the music folder itself would be everything
                                        @if can_ignore && f.rule == "path-wrong" { (sort_button(lib.id, folder)) }
                                        @if can_ignore {
                                            (ignore_button(&Ignore {
                                                rule: Some(f.rule.to_owned()),
                                                folder: Some(folder.to_owned()),
                                                artist: None,
                                            }, &here, t!("Ignore here")))
                                        }
                                    }
                                }
                            }
                            @if c.has(Feature::Matching) && album.files.iter().all(|f| f.sheet.is_none()) {
                                p { a href=(sound::url(lib.id, folder)) { (t!("Recognize by sound")) } }
                            }
                            @if c.has(Feature::Matching) && matching::possible(album) {
                                p { a href=(matching::url(lib.id, folder, album.title.as_deref().unwrap_or_default())) { (t!("Compare with MusicBrainz")) } }
                            }
                            @if can_ignore && c.has(Feature::FileNames) && findings.iter().any(|f| f.rule == "tag-missing") {
                                p { a href={ "/filenames?" (query(&[("folder", folder)])) } { (t!("Fill in tags from the file names")) } }
                            }
                            @if can_ignore && !findings.is_empty() {
                                div .actions {
                                    (ignore_button(&Ignore {
                                        folder: Some(folder.to_owned()),
                                        ..Ignore::default()
                                    }, &here, t!("Ignore this folder completely")))
                                    @if let Some(artist) = &album.artist {
                                        (ignore_button(&Ignore {
                                            artist: Some(artist.clone()),
                                            ..Ignore::default()
                                        }, &here, &t!("Ignore everything by {}", visible(artist))))
                                    }
                                }
                            }
                        }
                    }
                    @if i == 0 { (folder_tools(c, place)) }
                    div .scroll {
                        table .sorted {
                            thead { tr {
                                @if c.has(Feature::Listen) { th { span .sr { (t!("Listen")) } } }
                                @for (title, by) in FOLDER_COLUMNS {
                                    @let on = place.sort == by;
                                    th aria-sort=[on.then_some(if place.desc { "descending" } else { "ascending" })] {
                                        a href=(place.sorted(by, on && !place.desc)) title=(t!("Sort by this column")) {
                                            (tr(title)) @if on { @if place.desc { " ↓" } @else { " ↑" } }
                                        }
                                    }
                                }
                            } }
                            tbody {
                                @for f in &files {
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
                                            Err(e) => { td colspan="9" { (t!("Unreadable: {}", visible(e))) } }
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

/// What can be done with all files of a folder, above the list.
fn folder_tools(c: &Config, place: &FolderPlace<'_>) -> Html {
    let tool = |action: &str, title: &str, inputs: Html| {
        html! {
            details .tool {
                summary { (title) }
                form method="post" action="/folder/change" {
                    input type="hidden" name="lib" value=(place.lib.id);
                    input type="hidden" name="folder" value=(place.folder);
                    (inputs)
                    @if place.locked { p .notice { (t!("groovelint may not change files here yet. Allow it in the")) " " a href="/settings" { (t!("settings")) } "." } }
                    button .primary name="action" value=(action) disabled[place.locked] { (t!("Preview")) }
                }
            }
        }
    };
    html! {
        div .folder-tools {
            @if place.sort != Column::Order {
                a .button href=(place.sorted(Column::Order, false)) title=(t!("Back to the order of the album: folder, disc, track")) { (t!("Clear sorting")) }
            }
            @if c.has(Feature::Files) {
                a .button href=(files::folder_url(place.lib.id, place.folder)) { (t!("Edit in the file browser")) }
                @if !place.folder.is_empty() { (tool("folder", t!("Rename folder"), tools::folder(place.folder))) }
                (tool("rename", t!("File names from the tags"), tools::rename()))
                @if place.traktor { (tool("load", t!("Load marker for Traktor"), tools::load())) }
            }
        }
    }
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
            button .play type="button" tabindex="-1" data-play={ (library) ":" (path) } data-title=(visible(title)) data-artist=(visible(artist)) data-listen=(t!("Listen")) data-pause=(t!("Pause"))
                aria-label={ (t!("Listen to {}", visible(title))) } title=(t!("Listen")) { "▶" }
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
                summary { (t!("{} tracks in the cue sheet", all.len())) " " code { (visible(sheet.rsplit('/').next().unwrap_or(sheet))) } }
                ol .tracks {
                    @for (i, s) in all.iter().enumerate() {
                        @let title = s.title.clone().unwrap_or_else(|| t!("Track {}", s.number));
                        @let by = s.artist.as_deref().or(artist).unwrap_or_default();
                        @let length = all.get(i + 1).map_or(end, |n| n.start_ms) - s.start_ms;
                        li {
                            @if c.has(Feature::Listen) {
                                button .play type="button" tabindex="-1" data-play={ (library) ":" (path) } data-from=(s.start_ms as f64 / 1000.0)
                                    data-title=(visible(&title)) data-artist=(visible(by)) aria-label={ (t!("Listen to {}", visible(&title))) } title=(t!("Listen")) { "▶" }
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

/// The first music folder, as an example that is usually right.
fn music_folder(app: &App) -> String {
    let first = app.libraries.first();
    first.map_or(String::new(), |l| l.path.to_string_lossy().into_owned())
}

/// Leads to the page of another program that makes its keys, as soon as its address is
/// known. The script fills in the address.
fn key_link(program: &str, path: &str) -> Html {
    html! {
        p .key-link data-path=(path) hidden {
            a target="_blank" rel="noreferrer" { (t!("Open the page for the key in {}", program)) " ↗" } br;
            span .muted { (t!("Does it not open? Then this address only works between containers. Use the one under which you open {} otherwise, and follow the way described here.", program)) }
        }
    }
}

/// Where the same music is in another program, a row for each folder. `music`: a folder
/// to begin with.
fn folder_pairs(folders: &[Folder], other: &str, music: &str) -> Html {
    let new = if folders.is_empty() { music } else { "" };
    let rows = folders.iter().map(|f| (f.here.as_str(), f.there.as_str()));
    let example = "/data/music";
    html! {
        div .pairs {
            p { strong { (t!("Where is the music?")) } }
            p .muted { (t!("In containers, the same folder often has another path. Copy the right one from the settings of {}.", other)) }
            div .pair-head .muted aria-hidden="true" { span { (t!("In groovelint")) } span { (t!("In {}", other)) } }
            @for (here, there) in rows.chain([(new, "")]) {
                div .pair {
                    input type="text" name="here" value=(here) placeholder="/music" spellcheck="false" autocomplete="off" aria-label=(t!("Folder in groovelint"));
                    input type="text" name="there" value=(there) placeholder=(example) spellcheck="false" autocomplete="off" aria-label=(t!("The same folder in {}", other));
                    button type="button" .less hidden title=(t!("Remove")) aria-label=(t!("Remove")) { "×" }
                }
            }
            button type="button" .more hidden { "+ " (t!("Another folder")) }
        }
    }
}

/// The pages that belong to the settings.
fn settings_links(c: &Config, here: &str) -> Html {
    html! {
        nav .chips aria-label=(t!("Settings")) {
            @for (url, text) in [("/settings", t!("Rules and files")), ("/backup", t!("Backup")), ("/notify", t!("Notifications")), ("/programs", t!("Other programs")), ("/prowlarr", "Prowlarr"), ("/tdarr", "Tdarr"), ("/database", t!("Database")), ("/access", t!("Login")), ("/api", t!("API")), ("/ai", "MCP"), ("/look", t!("Appearance")), ("/setup", t!("Setup"))] {
                @if (url != "/backup" || c.has(Feature::Backup)) && (url != "/api" || c.has(Feature::Api)) && (url != "/ai" || c.has(Feature::Mcp)) { a .on[url == here] href=(url) { (text) } }
            }
        }
    }
}

fn rule_fields(c: &Config) -> Html {
    html! {
        fieldset {
            legend { (t!("Rules")) }
            @for (rule, about) in RULES {
                label .check {
                    input type="checkbox" name="rule" value=(rule)
                        checked[!c.disabled.iter().any(|d| d == rule)];
                    span { code { (rule) } br; span .muted { (tr(about)) } }
                }
            }
        }
    }
}

fn tag_fields(c: &Config) -> Html {
    html! {
        fieldset {
            legend { (t!("Required tags")) }
            div .columns {
                @for (tag, _) in REQUIRED {
                    label .check {
                        input type="checkbox" name="tag" value=(tag)
                            checked[c.required_tags.iter().any(|t| t == tag)];
                        span { (tr(tag)) }
                    }
                }
            }
        }
    }
}

fn writable_fields(app: &App, c: &Config) -> Html {
    html! {
        fieldset #writable {
            legend { (t!("Changing files")) }
            p .muted {
                (t!("Off by default. Leave it off for folders whose tags another program manages, such as Lidarr: it would overwrite the changes."))
            }
            @for lib in &app.libraries {
                @let path = lib.path.to_string_lossy();
                label .check {
                    input type="checkbox" name="writable" value=(path) checked[c.may_write(&lib.path)];
                    span { (t!("groovelint may change files in {}", visible(&path))) }
                }
            }
        }
    }
}

fn feature_fields(c: &Config) -> Html {
    html! {
        fieldset #features {
            legend { (t!("Features")) }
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
        t!("Settings"),
        html! {
            (header(app, view, "/settings"))
            main {
                (settings_links(c, "/settings"))
                h1 { (t!("Settings")) }
                form .flow method="post" action="/settings" {
                    (rule_fields(c))
                    (tag_fields(c))
                    fieldset {
                        legend { (t!("Limits")) }
                        label .check {
                            input type="checkbox" name="always_album_artist" checked[c.always_album_artist];
                            span {
                                (t!("Always require an album artist")) br;
                                span .muted { (t!("Otherwise only if the tracks have different artists")) }
                            }
                        }
                        label .check {
                            input type="checkbox" name="check_case" checked[c.check_case];
                            span {
                                (t!("Report titles in CAPITALS or all in lower case")) br;
                                span .muted { (t!("Only if most titles of an album are like that")) }
                            }
                        }
                        label {
                            (t!("Report missing tracks if at least this much of the album is there (percent)"))
                            input type="number" name="min_album_percent" min="0" max="100" required
                                value=(c.min_album_percent);
                        }
                        label {
                            (t!("Smallest acceptable cover (pixels, shorter side)"))
                            input type="number" name="min_cover_pixels" min="0" max="10000" required
                                value=(c.min_cover_pixels);
                        }
                    }
                    fieldset #genres {
                        legend { (t!("Allowed genres")) }
                        label {
                            (t!("One per line. Empty allows all."))
                            textarea name="genres" rows="8" data-values="genre" { (c.genres.join("\n")) }
                        }
                    }
                    (writable_fields(app, c))
                    input type="hidden" name="features" value="1";
                    (feature_fields(c))
                    fieldset #online {
                        legend { (t!("Information from the internet")) }
                        label .check {
                            input type="checkbox" name="online" checked[c.online.enabled];
                            span {
                                (t!("Ask MusicBrainz and Wikipedia")) br;
                                span .muted { (t!("On the pages of the library, and under Matching. Names of artists, albums and genres are sent there, but only of the pages you open and the albums you compare.")) }
                            }
                        }
                        label { (t!("Language of the texts, such as en or de"))
                            input type="text" name="online_language" value=(c.online.language) maxlength="12" required autocomplete="off";
                        }
                        label { (t!("MusicBrainz server"))
                            input type="text" name="online_server" value=(c.online.musicbrainz) required autocomplete="off";
                        }
                        label { (t!("Ask again after this many days (0: only with the Refresh button)"))
                            input type="number" name="refresh_days" value=(c.online.refresh_days) min="0" max="3650" required;
                        }
                        label .check {
                            input type="checkbox" name="refresh" checked[c.online.refresh];
                            span {
                                (t!("Refresh in the background")) br;
                                span .muted { (t!("Otherwise, old information is renewed when you open its page. Until there is something new, the old information stays.")) }
                            }
                        }
                        @let refresh = lock(&app.online.refresh).clone();
                        @let stored = app.online.old(&c.online, false).map_or(0, |o| o.1);
                        @if refresh.running {
                            p #refreshing { (t!("Refreshing: {} of {}. You can leave this page.", refresh.done, refresh.total)) " " }
                            button name="action" value="stop" formaction="/library/refresh" formnovalidate { (t!("Stop")) }
                        } @else if stored > 0 {
                            p .muted { (t!("{} artists, albums and genres are stored.", stored)) @if let Some(e) = &refresh.error { " " (t!("Last problem: {}", visible(e))) } }
                            button formaction="/library/refresh" formnovalidate disabled[!c.online.enabled] { (t!("Refresh all now")) }
                        }
                        p { strong { (t!("Covers")) } br; span .muted { (t!("Asked only when you look for covers. Artist and title are sent there.")) } }
                        @for s in CoverSource::ALL {
                            label .check { input type="checkbox" name="covers" value=(s.id()) checked[c.online.covers.contains(&s)]; span { (s.title()) } }
                        }
                    }
                    fieldset #acoustid {
                        legend { (t!("Recognize music by its sound")) }
                        p .muted { (t!("With AcoustID, for files without usable tags. Asked only when you want it. Fingerprints and lengths of the files are sent there, never the music itself, names or tags.")) }
                        p { (t!("Both keys are free:")) " " a href="https://acoustid.org/new-application" target="_blank" rel="noreferrer" { (t!("one for the program")) } " " (t!("and")) " " a href="https://acoustid.org/api-key" target="_blank" rel="noreferrer" { (t!("one of your own")) } (t!(". They are kept in the configuration file.")) }
                        @for (name, title, set) in [("acoustid_key", t!("Key of the application"), !c.online.acoustid_key.is_empty()), ("acoustid_user", t!("Your own key"), !c.online.acoustid_user.is_empty())] {
                            label { (title)
                                input type="password" name=(name) placeholder=(if set { t!("saved; enter a new one to change it") } else { t!("not set") }) autocomplete="new-password";
                            }
                        }
                        @if c.online.can_listen() { label .check { input type="checkbox" name="acoustid_off" value="on"; span { (t!("Remove both keys")) } } }
                    }
                    fieldset #id3v1 {
                        legend { (t!("ID3v1 in MP3 files")) }
                        p .muted {
                            (t!("What happens to the old tag at the end of the file whenever groovelint changes an MP3. To treat files without another change, use “ID3v1 and ID3v2” in the file browser or an action group."))
                        }
                        @for s in Sync::ALL {
                            label .check {
                                input type="radio" name="id3v1" value=(tools::sync_name(s)) checked[c.id3v1 == s];
                                span {
                                    @if s == Sync::Off { (t!("Only follow where it said the same before")) } @else { (s.describe()) }
                                }
                            }
                        }
                    }
                    button .primary { (t!("Save")) }
                }
                h2 { (t!("Exceptions")) }
                @if c.ignore.is_empty() {
                    p .muted { (t!("None yet. Open an album to ignore a rule, a folder or an artist.")) }
                }
                ul .findings {
                    @for i in &c.ignore {
                        li {
                            span {
                                @match &i.rule { Some(r) => code .rule { (r) }, None => (t!("Everything")) }
                                @if let Some(f) = &i.folder { " " (t!("in {}", visible(f))) }
                                @if let Some(a) = &i.artist { " " (t!("by {}", visible(a))) }
                            }
                            form method="post" action="/unignore" {
                                (exception_fields(i))
                                input type="hidden" name="back" value="/settings";
                                button { (t!("Remove")) }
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
    let alike = groups.values().filter(|g| g.len() > 1).count();
    let names = groovelint_core::genre::similar(&view.report.genres);
    let spaces = (view.report.genres.keys()).any(|g| g.trim() != g && !g.trim().is_empty());
    let returned: usize = (c.genre_map.keys())
        .filter_map(|g| view.report.genres.get(g))
        .sum();
    page(
        t!("Genres"),
        html! {
            (header(app, view, "/genres"))
            main {
                h1 { (t!("{} genres", groups.values().map(Vec::len).sum::<usize>())) }
                p .muted {
                    (t!("Select the genres to merge and enter the one they should get. You see a preview before anything changes."))
                }
                div .row .spaced {
                    span .muted {
                        @match c.genre_map.len() {
                            0 => (t!("Nothing is remembered for new files yet.")),
                            1 => (t!("1 genre is remembered for new files.")),
                            n => { (t!("{} genres are remembered for new files.", n)) },
                        }
                    }
                    a .button href="/genres/mapping" { (t!("Edit the mapping")) }
                }
                @if returned > 0 {
                    form .notice .row method="post" action="/genres/again" {
                        span { (t!("Genres you have merged before are back on {} tracks.", returned)) }
                        button { (t!("Merge them again")) }
                    }
                }
                form method="post" action="/genres" {
                    div .merge {
                        label { (t!("New genre"))
                            input type="text" name="target" list="known" autocomplete="off" required;
                        }
                        datalist #known {
                            @for g in view.report.genres.keys().filter(|g| !g.is_empty()) { option value=(g) {} }
                        }
                        label { (t!("If a track has other genres, too"))
                            select name="others" {
                                option value="keep" { (t!("keep them")) }
                                option value="replace" { (t!("remove them")) }
                            }
                        }
                        (folder_input(""))
                        label .check {
                            input type="checkbox" name="remember" checked;
                            span { (t!("Remember for new files")) }
                        }
                        button .primary { (t!("Preview")) }
                    }
                    @if alike > 0 {
                        div .legend .row {
                            span .swatch aria-hidden="true" {}
                            span { (t!("Highlighted: probably the same genre in different spellings, {} times here. The arrow ticks them and fills in the name.", alike)) }
                            a .button href="/genres/mapping?suggest=1" { (t!("Merge all of them at once")) }
                        }
                    }
                    @if spaces { p .legend { mark { "␣" } " " (t!("This mark is a space at the beginning or the end, which is invisible otherwise.")) } }
                    ul .genres {
                        @if without > 0 {
                            li {
                                label .check {
                                    input type="checkbox" name="genre" value="";
                                    span { em { (t!("No genre")) } " " span .muted { (without) } }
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
                                @if let Some(name) = group.iter().find_map(|(g, _)| names.get(*g)).filter(|_| group.len() > 1) {
                                    button .pick type="button" data-pick=(name) hidden title=(t!("Tick these spellings and enter “{}” as the new genre", visible(name))) { "→ " (visible(name)) }
                                }
                            }
                        }
                    }
                }
            }
        },
    )
}

/// The fields of a template. With the script, a click puts one into it.
fn tokens<'a>(names: impl IntoIterator<Item = &'a str>) -> Html {
    html! { (t!("Fields:")) " " code data-tokens { @for (i, name) in names.into_iter().enumerate() { @if i > 0 { " " } "<" (name) ">" } } }
}

/// What the names of files can be read with.
const NAME_FIELDS: [&str; 7] = [
    "artist",
    "title",
    "album",
    "album artist",
    "track",
    "genre",
    "skip",
];

fn sort_fields() -> Html {
    tokens(
        groovelint_core::sort::Token::ALL
            .iter()
            .map(|(_, name, _)| *name),
    )
}

fn folder_input(value: &str) -> Html {
    html! {
        label { (t!("Only in this folder"))
            input type="text" name="folder" value=(value) placeholder=(t!("everywhere")) autocomplete="off" data-folders="relative";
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
        @if files.len() > SHOWN { p { (t!("… and {} more", files.len() - SHOWN)) } }
        p .muted {
            @if c.has(Feature::Files) { (t!("Click a file to edit its tags.")) " " }
            (t!("If the folder is named after the artist, use the pattern")) " " code { "<artist>/<title>" }
            " " (t!("and enter the folder under “Only in this folder”."))
        }
    }
}

pub fn no_name_fits(c: &Config, files: &[(i64, PathBuf)]) -> Html {
    page(
        t!("No name fits"),
        html! {
            main {
                h1 { (t!("No name fits")) }
                p { (t!("These files need tags, but their names do not fit the pattern:")) }
                (unmatched_files(c, files))
                p { a href="/filenames" { (t!("Choose another pattern")) } }
            }
        },
    )
}

pub fn filenames(app: &App, view: &View, folder: &str, unmatched: &[(i64, PathBuf)]) -> Html {
    page(
        t!("File names"),
        html! {
            (header(app, view, "/filenames"))
            main {
                h1 { (t!("Tags from file names")) }
                p .muted {
                    (t!("Fills in what is missing, for example artist and title from “Avoure - Aura.mp3”. You see a preview before anything changes."))
                }
                form .cards method="post" action="/filenames" {
                    fieldset {
                        legend { (t!("Pattern")) }
                        label .check {
                            input type="radio" name="pattern" value="" checked;
                            span {
                                (t!("Automatic")) br;
                                span .muted { (t!("Recognises artist, title and track number for files without artist or title")) }
                            }
                        }
                        @for p in SUGGESTIONS {
                            label .check {
                                input type="radio" name="pattern" value=(p);
                                code { (p) }
                            }
                        }
                        label { (t!("Your own pattern"))
                            input .wide type="text" name="custom" placeholder="<genre>/<artist>/<title> [<skip>]" autocomplete="off" data-template;
                        }
                        p .muted {
                            (tokens(NAME_FIELDS)) ". " code { "<skip>" } " " (t!("is for text to leave out. Folders are separated by /."))
                        }
                    }
                    div {
                    fieldset {
                        legend { (t!("Options")) }
                        (folder_input(folder))
                        label .check {
                            input type="checkbox" name="brackets";
                            span { (t!("Remove [text in square brackets] from the end of titles")) }
                        }
                        label .check {
                            input type="checkbox" name="overwrite";
                            span { (t!("Also replace tags that are already there")) }
                        }
                    }
                    button .primary { (t!("Preview")) }
                    }
                }
                @if !unmatched.is_empty() {
                    h2 { (t!("Not recognised by “Automatic”: {}", unmatched.len())) }
                    (unmatched_files(&view.config, unmatched))
                }
            }
        },
    )
}

/// Such as "3 min 5 s".
pub fn long_time(d: Duration) -> String {
    match d.as_secs() {
        0 => t!("under a second").to_owned(),
        s @ 1..=59 => t!("{} s", s),
        s @ 60..=3599 => t!("{} min {} s", s / 60, s % 60),
        s => t!("{} h {} min", s / 3600, s / 60 % 60),
    }
}

pub fn bytes(n: u64) -> String {
    match n {
        0..=1_048_575 => format!("{} KB", n.div_ceil(1024)),
        1_048_576..=1_073_741_823 => t!("{} MB", format!("{:.1}", n as f64 / 1_048_576.0)),
        _ => t!("{} GB", format!("{:.2}", n as f64 / 1_073_741_824.0)),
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
                button { @if fixes::trashes(rule) { (t!("To the trash")) } @else { (t!("Fix")) } }
            }
        }
    }
}

fn sort_button(library: i64, folder: &str) -> Html {
    html! {
        form method="post" action="/sort/album" {
            input type="hidden" name="lib" value=(library);
            input type="hidden" name="folder" value=(folder);
            button { (t!("Sort")) }
        }
    }
}

fn ago(created: i64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let minutes = (now.map_or(0, |d| d.as_secs() as i64) - created).max(0) / 60;
    match minutes {
        0 => t!("just now").to_owned(),
        1..=119 => t!("{} min ago", minutes),
        120..=2879 => t!("{} h ago", minutes / 60),
        _ => t!("{} days ago", minutes / 1440),
    }
}

/// The page of the album, if all of these files are in one.
fn whereabouts(app: &App, changes: &[Change]) -> Option<String> {
    let place = |c: &Change| {
        let lib = app.libraries.iter().find(|l| l.path == c.plan.library)?;
        let path = match (&c.plan.after, c.status) {
            (Values::Place { place, .. }, Status::Done) => PathBuf::from(place),
            _ => c.plan.path.clone(),
        };
        let folder = album_folder(&path).to_path_buf();
        (!trash::is_in(&path)).then_some((lib.id, folder))
    };
    let mut all = changes.iter().map(place);
    let first = all.next()??;
    all.all(|p| p.as_ref() == Some(&first))
        .then(|| folder_url(first.0, &first.1.to_string_lossy()))
}

fn run_state(run: &Run) -> String {
    if run.cleaned > 0 {
        return t!(
            "can no longer be undone, the data for it was removed {}",
            ago(run.cleaned)
        );
    }
    if !run.started {
        let skipped = run.count(Status::Skipped);
        let planned = run.total() - skipped;
        return match skipped {
            0 => t!("Preview for {} files, nothing changed yet", planned),
            _ => t!(
                "Preview for {} files, {} left out, nothing changed yet",
                planned,
                skipped
            ),
        };
    }
    let parts = [
        (Status::Done, t!("changed")),
        (Status::Undone, t!("restored")),
        (Status::Failed, t!("not changed because of a problem")),
        (Status::Planned, t!("still open")),
        (Status::Skipped, t!("left out")),
    ];
    let parts: Vec<String> = parts
        .into_iter()
        .filter(|(s, _)| run.count(*s) > 0)
        .map(|(s, text)| format!("{} {text}", run.count(s)))
        .collect();
    t!("{} files: {}", run.total(), parts.join(", "))
}

fn pager(url: &str, current: usize, pages: usize) -> Html {
    html! {
        @if pages > 1 {
            nav .pages aria-label=(t!("Pages")) {
                @if current > 0 { a href={ (url) "?page=" (current - 1) } { (t!("Previous")) } }
                span { (t!("Page {} of {}", current + 1, pages)) }
                @if current + 1 < pages { a href={ (url) "?page=" (current + 1) } { (t!("Next")) } }
            }
        }
    }
}

/// One below the other, also on wide monitors: the order is what matters.
fn log<'a>(runs: impl IntoIterator<Item = &'a Run>) -> Html {
    html! {
        ol .log {
            @for r in runs {
                li {
                    a href={ "/changes/" (r.id) } {
                        span .when { (ago(r.when())) time data-at=(r.when()) {} }
                        strong { (visible(&r.title)) }
                        span .muted { (run_state(r)) }
                    }
                }
            }
        }
    }
}

pub fn runs(app: &App, view: &View, runs: &[Run], current: usize, pages: usize) -> Html {
    page(
        t!("Changes"),
        html! {
            (header(app, view, "/changes"))
            main {
                h1 { (t!("Changes")) }
                @if runs.is_empty() { p .muted { (t!("Nothing has been changed yet.")) } }
                @if runs.iter().any(crate::server::since::possible) || current > 0 { (since::form()) }
                (log(runs))
                (pager("/changes", current, pages))
            }
        },
    )
}

fn is_nfo(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "nfo")
}

/// What there is beside a change.
pub struct Around {
    /// So many files belong in another folder now.
    pub elsewhere: usize,
    /// Whether something was changed after it.
    pub later: bool,
}

pub fn run(
    app: &App,
    view: &View,
    run: &Run,
    changes: &[Change],
    folders: &BTreeMap<PathBuf, usize>,
    current: usize,
    &Around { elsewhere, later }: &Around,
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
                p { a href="/changes" { (t!("All changes")) } }
                h1 { (visible(&run.title)) }
                @if pending {
                    div .progress role="status" {
                        strong #progress data-run=(run.id) {
                            @if state.run == Some(run.id) { (scan_text(&state)) }
                            @else { (t!("Waiting until the current scan or change is finished")) }
                        }
                        span .muted { (t!("This runs in the background and can take a while for large files. The page updates by itself.")) }
                    }
                } @else if done > 0 && open == 0 {
                    div .success role="status" {
                        strong { "✓ " (t!("Saved")) } " " (run_state(run))
                        @if let Some(to) = whereabouts(app, changes) { " " a href=(to) { (t!("Back to the album")) } }
                    }
                } @else {
                    p { (run_state(run)) }
                    @if run.started { @if let Some(to) = whereabouts(app, changes) { p { a href=(to) { (t!("Back to the album")) } } } }
                }
                @if !locked.is_empty() && (open > 0 || done > 0) {
                    div .notice {
                        strong { (t!("groovelint may not change files here yet.")) " " }
                        (t!("Allow it for {} in the", locked.join(", "))) " " a href="/settings" { (t!("settings")) } "."
                    }
                }
                @if elsewhere > 0 && !pending {
                    form .notice method="post" action="/sort/after" {
                        input type="hidden" name="run" value=(run.id);
                        p { (t!("{} file belongs in another folder with the new tags.|{} files belong in another folder with the new tags.", elsewhere)) }
                        button { (t!("Show where")) }
                    }
                }
                @if !pending { div .actions {
                    @if open > 0 {
                        @let text = if run.started && run.count(Status::Failed) > 0 {
                            t!("Try {} files again", open)
                        } else if run.started {
                            t!("Change the other {} files", open)
                        } else {
                            t!("Change {} files", open)
                        };
                        (action("apply", None, "primary", &text, busy || !locked.is_empty()))
                    }
                    @if done > 0 {
                        (action("undo", None, "", &t!("Undo all {}", done), busy || !locked.is_empty()))
                        @if later { a .button href={ "/changes/since?run=" (run.id) } { (t!("Undo this and everything after it")) } }
                    }
                    @if !run.started { (action("discard", None, "", t!("Discard"), false)) }
                } }
                (sort::folders(run, folders))
                div .scroll.list-of-changes {
                    table {
                        thead { tr { th { (t!("File")) } th { (t!("Change")) } th { (t!("State")) } th { span .sr { (t!("Actions")) } } } }
                        tbody {
                            @for c in changes {
                                tr .affected[c.status == Status::Failed] .off[c.status == Status::Skipped] {
                                    td .file { (visible(&c.plan.path.to_string_lossy())) }
                                    td .change { (difference(run.id, c)) }
                                    td {
                                        (tr(c.status.name()))
                                        @if let Some(m) = &c.message { ": " (visible(tr(m))) }
                                    }
                                    td {
                                        @match c.status {
                                            Status::Planned if !run.started && !pending =>
                                                (action("toggle", Some(c.id), "", t!("Leave out"), false)),
                                            Status::Skipped if !run.started && !pending && c.plan.before != c.plan.after =>
                                                (action("toggle", Some(c.id), "", t!("Include"), false)),
                                            Status::Done =>
                                                (action("undo", Some(c.id), "", t!("Undo"), busy || !locked.is_empty())),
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
                @if new.is_empty() { em { (t!("removed")) } }
            }
        }
    };
    match (before, after) {
        (Values::Id3 { tags: a, id3v1: x }, Values::Id3 { tags: b, id3v1: y }) => {
            html! { (fields(a, b)) @if x != y { (id3v1_change(x.as_deref(), y.as_deref())) } }
        }
        (Values::Embedded { pictures: old, .. }, Values::Embedded { pictures: new, .. }) => {
            pictures(t!("embedded"), old, new)
        }
        (Values::Version { id3v2: old, .. }, Values::Version { id3v2: new, .. }) => {
            html! { del { "ID3v2." (old) } " → ID3v2." (new) }
        }
        (Values::Cues { cues: old, .. }, Values::Cues { cues: new, .. }) => {
            let at =
                |c: &str| traktor::load_of(c).map(|ms| t!("{} s", format!("{:.3}", ms / 1000.0)));
            html! {
                span .muted { (t!("Load marker for Traktor")) ": " }
                @if let Some(o) = at(old) { del { (o) } " → " }
                (at(new).unwrap_or_default())
            }
        }
        (Values::Place { .. }, Values::Place { place, .. }) if before != after => {
            sort::place(place)
        }
        (Values::File { file: old }, Values::File { file: new }) if is_nfo(&c.plan.path) => {
            let look = |hash: &str, name: &str| {
                html! { " " a href={ "/changes/" (run) "/text/" (hash) } target="_blank" { (name) } }
            };
            html! {
                @match (old, new) {
                    (None, _) => (t!("New NFO file")),
                    (_, None) => (t!("Removed")),
                    _ => (t!("New contents")),
                }
                @if let Some(h) = old { (look(h, t!("Old"))) }
                @if let Some(h) = new { (look(h, t!("Look at it"))) }
            }
        }
        (Values::File { file: old }, Values::File { file: new }) if !is_cover(&c.plan.path) => {
            html! {
                @match (old, new) {
                    (None, _) => (t!("New playlist")),
                    (_, None) => (t!("Removed")),
                    _ => (t!("New contents, such as the paths of the files in it")),
                }
            }
        }
        (Values::File { file: old }, Values::File { file: new }) => {
            pictures(t!("file"), old.as_slice(), new.as_slice())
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
        return html! { div { span .muted { (t!("ID3v1:")) " " } em { (t!("removed")) } } };
    }
    new.retain(|f, v| old.get(f).map_or(!v.is_empty(), |o| o != v));
    html! {
        @if before.is_none() { div { span .muted { (t!("ID3v1:")) " " } (t!("new")) } }
        div .indent { (fields(&old, &new)) }
    }
}

fn fields(before: &Fields, after: &Fields) -> Html {
    html! {
        @for (field, new) in after {
            @let old = before.get(field).map_or(&[][..], Vec::as_slice);
            div {
                span .muted { (tr(field.name())) ": " }
                @if !old.is_empty() { del { (values(old)) } " → " }
                @if new.is_empty() { em { (t!("empty")) } } @else { (values(new)) }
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
