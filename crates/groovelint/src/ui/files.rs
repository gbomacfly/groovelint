//! The file browser. `files.js` makes it feel like an application; without it, all
//! links and forms still work.

use super::*;
use crate::server::files::{Entry, Listing, Panel, Place, Shown, ROWS};
use groovelint_core::about::{self, About, Rule};
use groovelint_core::db::Column;
use groovelint_core::edit::Field;
use groovelint_core::i18n::tr;
use groovelint_core::listen::{Key, Notation};
use groovelint_core::overview::Kind as Of;
use groovelint_core::{n, t};

const VIEWS: [(&str, &str); 6] = [
    ("", n!("Folders")),
    ("genre", n!("Genre")),
    ("artist", n!("Artist")),
    ("album_artist", n!("Album artist")),
    ("album", n!("Album")),
    ("year", n!("Year")),
];

/// Class, title and column to sort by.
const COLUMNS: [(&str, &str, Column); 14] = [
    ("file", n!("File"), Column::File),
    ("title", n!("Title"), Column::Title),
    ("artist", n!("Artist"), Column::Artist),
    ("album", n!("Album"), Column::Album),
    ("aartist", n!("Album artist"), Column::AlbumArtist),
    ("disc", n!("Disc"), Column::Disc),
    ("track", n!("Track"), Column::Track),
    ("genre", n!("Genre"), Column::Genre),
    ("date", n!("Date"), Column::Date),
    ("length", n!("Length"), Column::Length),
    ("cover", n!("Cover size"), Column::Cover),
    ("added", n!("Added"), Column::Added),
    ("bpm", n!("BPM"), Column::Bpm),
    ("key", n!("Musical key"), Column::Key),
];

fn name(value: &impl serde::Serialize) -> String {
    let v = serde_json::to_value(value).unwrap_or_default();
    v.as_str().unwrap_or_default().to_owned()
}

/// The address of a place; what is empty is left out.
fn url(p: &Place) -> String {
    let mut q = form_urlencoded::Serializer::new(String::new());
    let mut add = |name: &str, value: &str| {
        q.append_pair(name, value);
    };
    if !p.view.is_empty() {
        add("view", &p.view);
    }
    if let Some(lib) = p.lib {
        add("lib", &lib.to_string());
    }
    if !p.folder.is_empty() {
        add("folder", &p.folder);
    }
    if let Some(v) = &p.value {
        add("value", v);
    }
    if p.sub.is_some() {
        add("sub", "1");
    }
    if !p.q.is_empty() {
        add("q", &p.q);
    }
    if p.sort != Column::Order {
        add("sort", &name(&p.sort));
    }
    if p.desc.is_some() {
        add("desc", "1");
    }
    if p.page > 0 {
        add("page", &p.page.to_string());
    }
    if !p.find.is_empty() {
        add("find", &p.find);
    }
    if !p.file.is_empty() {
        add("file", &p.file);
    }
    format!("/files?{}", q.finish())
}

/// Opens the browser with this folder.
pub fn folder_url(library: i64, folder: &str) -> String {
    url(&Place {
        lib: Some(library),
        folder: folder.to_owned(),
        ..Place::default()
    })
}

/// Opens the browser with this file.
pub fn file_url(library: i64, path: &str) -> String {
    url(&Place {
        file: format!("{library}:{path}"),
        ..Place::default()
    })
}

/// All parameters as hidden inputs, except these.
fn hidden(p: &Place, without: &[&str]) -> Html {
    let address = url(p);
    let query = address.split_once('?').map_or("", |(_, q)| q);
    let pairs = form_urlencoded::parse(query.as_bytes());
    html! {
        @for (k, v) in pairs.filter(|(k, _)| !without.contains(&&**k)) {
            input type="hidden" name=(k) value=(v);
        }
    }
}

pub fn browse(app: &App, view: &View, l: &Listing) -> Html {
    let p = &l.place;
    let start = Place {
        page: 0,
        file: String::new(),
        ..p.clone()
    };
    page(
        t!("Files"),
        html! {
            (header(app, view, "/files"))
            main #browser .browser data-page=(p.page) {
                h1 .sr { (t!("Files")) }
                section .side aria-label=(t!("Groups")) {
                    nav .views aria-label=(t!("Group by")) {
                        @for (id, title) in VIEWS {
                            a .on[p.view == id] data-go href=(url(&Place {
                                view: id.to_owned(), sort: p.sort, desc: p.desc.clone(), ..Place::default()
                            })) { (tr(title)) }
                        }
                    }
                    form .find method="get" action="/files" data-go {
                        (hidden(&start, &["find"]))
                        input type="search" name="find" value=(p.find) placeholder=(t!("Filter this list")) aria-label=(t!("Filter this list"));
                    }
                    ul #groups .groups { (entries(app, l, &start)) }
                }
                section .middle aria-label=(t!("Files")) {
                    form .bar method="get" action="/files" data-go {
                        (hidden(&start, &["q", "sub"]))
                        input #search type="search" name="q" value=(p.q) placeholder=(t!("Search files")) aria-label=(t!("Search files"));
                        @if p.group().is_none() {
                            label .check { input type="checkbox" name="sub" value="1" checked[p.sub.is_some()]; span { (t!("Subfolders")) } }
                        }
                        span .muted #count aria-live="polite" { (t!("{} files", l.total)) }
                        @if p.sort != Column::Order {
                            a .button data-go data-keep href=(url(&Place { sort: Column::Order, desc: None, ..start.clone() })) title=(t!("Back to the order of the album: folder, disc, track")) { (t!("Clear sorting")) }
                        }
                        @if let Some(to) = about_url(view, p) { a href=(to) { (t!("About it")) } }
                        @if let (true, Some(to)) = (view.config.has(Feature::Export) && l.total > 0, export(p)) { a href=(to) { (t!("Export")) } }
                        details .columns-menu {
                            summary { (t!("Columns")) }
                            div {
                                label .check { input type="checkbox" data-column="picture" checked; span { (t!("Picture")) } }
                                @for (class, title, _) in COLUMNS.iter().skip(1) {
                                    label .check { input type="checkbox" data-column=(class) checked; span { (tr(title)) } }
                                }
                            }
                        }
                        details .columns-menu {
                            summary { (t!("Keys")) }
                            div .keys { (keys()) }
                        }
                    }
                    // only the script can select several files, so it also shows this
                    @if l.total > 0 {
                        div #select .select role="group" aria-label=(t!("Selection")) hidden {
                            span .muted aria-hidden="true" { (t!("Selection")) }
                            button type="button" data-select="all" title=[(l.total > ROWS).then(|| t!("All files on this page of the list"))] { (t!("Select all")) }
                            button type="button" data-select="none" { (t!("Select none")) }
                            button type="button" data-select="invert" { (t!("Invert selection")) }
                        }
                    }
                    div #list .list tabindex="-1" {
                        (table(&view.config, l, &start))
                    }
                    @if l.total > ROWS {
                        nav .pages aria-label=(t!("Pages")) {
                            @if p.page > 0 { a data-go href=(url(&Place { page: p.page - 1, ..start.clone() })) { (t!("Previous")) } }
                            span { (t!("Page {} of {}", p.page + 1, l.total.div_ceil(ROWS))) }
                            @if (p.page + 1) * ROWS < l.total { a data-go href=(url(&Place { page: p.page + 1, ..start.clone() })) { (t!("Next")) } }
                        }
                    }
                }
                section #panel .panel aria-label=(t!("Tags")) { (panel(&l.panel)) }
                div #toast .toast role="status" hidden {}
            }
            script src={ "/static/files.js?" (VERSION) } defer {}
            (player(&view.config))
        },
    )
}

/// The page of the library for what is chosen on the left.
fn about_url(view: &View, p: &Place) -> Option<String> {
    let value = p.value.as_deref().filter(|v| !v.is_empty())?;
    let kind = match p.view.as_str() {
        "artist" | "album_artist" => Of::Artist,
        "album" => Of::Album,
        "genre" => Of::Genre,
        _ => return None,
    };
    let on = view.config.has(Feature::Library);
    on.then(|| library::url(kind, value, ""))
}

/// The same files on the page for exports.
fn export(p: &Place) -> Option<String> {
    let q = p.q.trim();
    let (kind, value) = match (p.view.as_str(), &p.value) {
        // two conditions at once are not possible there
        ("", _) if !q.is_empty() && p.folder.is_empty() => ("search", q),
        (_, _) if !q.is_empty() => return None,
        ("", _) => ("folder", p.folder.as_str()),
        (view, Some(value)) if !value.is_empty() => (view, value.as_str()),
        _ => return None,
    };
    Some(format!(
        "/export?{}",
        query(&[("kind", kind), ("values", value)])
    ))
}

fn keys() -> Html {
    let keys = [
        ("↑ ↓", t!("move; with Shift extend")),
        ("Home End", t!("first, last")),
        ("Ctrl/⌘ A", t!("select all")),
        ("Ctrl/⌘ click", t!("add or remove one")),
        (t!("Shift click"), t!("select up to here")),
        (t!("Space"), t!("add or remove the current")),
        (t!("Enter"), t!("edit the tags")),
        (t!("Esc"), t!("back to the list")),
        ("Ctrl/⌘ S", t!("save")),
        ("Ctrl/⌘ Enter", t!("save and next file")),
        ("← →", t!("groups, files")),
        ("P", t!("listen, pause")),
        (". ,", t!("10 seconds ahead, back; Shift . is 30")),
        ("/", t!("search")),
        ("F2", t!("rename the file")),
    ];
    html! { dl { @for (k, text) in keys { dt { (k) } dd { (text) } } } }
}

fn entries(app: &App, l: &Listing, start: &Place) -> Html {
    let p = &l.place;
    let grouped = p.group().is_some();
    let to = |folder: &str, lib: Option<i64>| {
        url(&Place {
            folder: folder.to_owned(),
            lib,
            find: String::new(),
            ..start.clone()
        })
    };
    html! {
        @if !grouped && p.lib.is_some() {
            @if p.folder.is_empty() {
                @if app.libraries.len() > 1 { li { a data-go href=(to("", None)) { (t!("↑ All music folders")) } } }
            } @else {
                @let parent = p.folder.rsplit_once('/').map_or("", |(a, _)| a);
                li { a .up data-go href=(to(parent, p.lib)) { "↑ " (visible(parent.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(t!("Top")))) } }
                li { a .on aria-current="true" data-go href=(to(&p.folder, p.lib)) { (visible(p.folder.rsplit('/').next().unwrap_or(""))) } }
            }
        }
        @for e in &l.entries {
            @let on = grouped && p.value.as_deref() == Some(e.value.as_str());
            @let address = match grouped {
                true => url(&Place { value: Some(e.value.clone()), ..start.clone() }),
                false => to(&e.value, Some(e.library)),
            };
            li {
                a .on[on] aria-current=[on.then_some("true")] data-go href=(address) {
                    @if let Some(q) = thumb(e, grouped, &p.view) { (picture(&q)) }
                    span .name { @if e.name.is_empty() { em { (t!("None")) } } @else { (visible(&e.name)) } }
                    span .muted { (e.count) }
                }
            }
        }
        @if l.more_entries > 0 { li .muted { (t!("… and {} more, use the filter", l.more_entries)) } }
    }
}

/// Folders and albums have a cover, other groups do not.
fn thumb(e: &Entry, grouped: bool, view: &str) -> Option<String> {
    let lib = e.library.to_string();
    match (grouped, view, e.value.as_str()) {
        (_, _, "") => None,
        (false, _, folder) => Some(query(&[("lib", &lib), ("folder", folder)])),
        (true, "album", album) => Some(query(&[("album", album)])),
        _ => None,
    }
}

fn picture(q: &str) -> Html {
    // the script leaves the size alone, so nothing jumps while loading
    html! { img .thumb src={ "/thumb?" (q) } alt="" width="36" height="36" loading="lazy" decoding="async"; }
}

/// An artist or an album, leading to its page in the library.
fn subject(c: &Config, kind: Of, name: Option<&str>, artist: &str) -> Html {
    let there = name.filter(|n| c.has(Feature::Library) && !n.trim().is_empty());
    html! {
        @if let Some(n) = there { a data-page tabindex="-1" href=(library::url(kind, n, artist)) { (tag(name)) } }
        @else { (tag(name)) }
    }
}

fn table(c: &Config, l: &Listing, start: &Place) -> Html {
    let p = &l.place;
    if l.files.is_empty() {
        let text = match (p.group(), &p.value) {
            (Some(_), None) if p.q.is_empty() => t!("Choose something on the left."),
            (None, _) if !l.entries.is_empty() && p.q.is_empty() => {
                t!("No files directly in this folder. Open one on the left or tick “Subfolders”.")
            }
            _ => t!("No files found."),
        };
        return html! { p .empty { (text) } };
    }
    html! {
        table #files role="grid" tabindex="0" aria-multiselectable="true" aria-label=(t!("Files")) {
            thead { tr {
                th .c-check { span .sr { (t!("Selected")) } }
                th .c-picture { span .sr { (t!("Picture")) } }
                @for (class, title, column) in COLUMNS {
                    @let on = p.sort == column;
                    @let desc = (on && p.desc.is_none()).then(|| "1".to_owned());
                    th class={ "c-" (class) } aria-sort=[on.then_some(if p.desc.is_some() { "descending" } else { "ascending" })] {
                        a data-go href=(url(&Place { sort: column, desc, ..start.clone() })) {
                            (tr(title)) @if on { @if p.desc.is_some() { " ↓" } @else { " ↑" } }
                        }
                    }
                }
            } }
            tbody {
                @for (lib, f) in &l.files {
                    @let path = f.path.to_string_lossy();
                    @let id = format!("{lib}:{path}");
                    @let short = match p.group() {
                        None if p.sub.is_none() && p.q.is_empty() => path.rsplit('/').next().unwrap_or(&path).to_owned(),
                        None => path.strip_prefix(p.folder.as_str()).unwrap_or(&path).trim_start_matches('/').to_owned(),
                        Some(_) => path.to_string(),
                    };
                    tr data-file=(id) aria-selected=(if p.file == id { "true" } else { "false" }) {
                        td .c-check { input type="checkbox" tabindex="-1" checked[p.file == id] aria-label=(t!("Select")); }
                        td .c-picture { (picture(&query(&[("lib", &lib.to_string()), ("path", &path)]))) (play_button(c, *lib, f)) }
                        td .c-file title=(visible(&path)) {
                            a tabindex="-1" href=(url(&Place { file: id.clone(), ..p.clone() })) { (visible(&short)) }
                        }
                        @match &f.track {
                            Ok(t) => {
                                @let by = [&t.album_artist, &t.artist].into_iter().flatten().find(|a| !a.trim().is_empty()).map_or("", String::as_str);
                                td .c-title { (tag(t.title.as_deref())) }
                                td .c-artist { (subject(c, Of::Artist, t.artist.as_deref(), "")) }
                                td .c-album { (subject(c, Of::Album, t.album.as_deref(), by)) }
                                td .c-aartist { (subject(c, Of::Artist, t.album_artist.as_deref(), "")) }
                                td .c-disc { (tag(t.disc_number.as_deref())) }
                                td .c-track { (tag(t.track_number.as_deref())) }
                                td .c-genre { (tag(t.genre.as_deref())) }
                                td .c-date { (tag(t.date.as_deref())) }
                                td .c-length { (duration(t.duration_ms)) }
                                td .c-cover { @if t.embedded_pictures == 0 { span .muted { "–" } } @else if t.embedded_pixels == 0 { (t!("yes")) } @else { (t.embedded_pixels) } }
                                td .c-added { (day(f.added)) }
                                td .c-bpm { (tag(t.bpm.as_deref())) }
                                td .c-key { (tag(t.initial_key.as_deref())) }
                            }
                            Err(e) => { td .c-title colspan="13" { (t!("Unreadable: {}", visible(e))) } }
                        }
                    }
                }
            }
        }
    }
}

/// The date where the server is.
pub(super) fn day(seconds: i64) -> String {
    let time = jiff::Timestamp::from_second(seconds).unwrap_or_default();
    let time = time.to_zoned_datetime(jiff::tz::TimeZone::system());
    time.strftime("%Y-%m-%d").to_string()
}

/// Half-width fields stand side by side.
fn narrow(f: Field) -> bool {
    matches!(
        f,
        Field::TrackNumber
            | Field::TrackTotal
            | Field::DiscNumber
            | Field::DiscTotal
            | Field::Date
            | Field::Bpm
            | Field::InitialKey
    )
}

/// What a tag is for and who writes it, when pointing at it or tapping it.
fn tip(name: &str) -> Html {
    let id = name.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    let id = format!("tip-{id}");
    let Some(About {
        label,
        who,
        what,
        link,
        ..
    }) = about::about(name)
    else {
        return html! {};
    };
    // the fields everybody knows are called the same
    let same = label.is_empty() || name.eq_ignore_ascii_case(label);
    html! {
        span .tip {
            " " span .mark tabindex="0" role="button" aria-describedby=(id) { @if !who.is_empty() { (who) " " } span aria-hidden="true" { "ⓘ" } span .sr { (t!("What is this?")) } }
            span .bubble #(id) role="note" {
                @if !who.is_empty() { strong { (who) } " " }
                (tr(what)) " "
                @if !same { span .raw { (t!("In the file: {}", name)) } " " }
                a href=(link) target="_blank" rel="noreferrer" { (t!("Read more")) }
            }
        }
    }
}

/// Group, value and name of everything that can be chosen.
fn options(rule: Rule) -> Vec<(&'static str, String, String)> {
    let keys = |n: Notation, title: &'static str| {
        let all = (0..24).map(|i| Key {
            note: i / 2,
            minor: i % 2 == 1,
        });
        let mut all: Vec<Key> = all.collect();
        // as on the wheel, not 1, 10, 11
        if n != Notation::Musical {
            let number = |k: &Key| {
                let text = k.write(n);
                let digits = text.trim_end_matches(char::is_alphabetic);
                digits.parse::<u8>().unwrap_or_default()
            };
            all.sort_by_key(|k| (number(k), !k.minor));
        }
        all.into_iter().map(move |k| {
            let text = k.write(n);
            (title, text.clone(), text)
        })
    };
    match rule {
        Rule::Choice(o) => about::named(o)
            .map(|(v, name)| match name == v {
                true => ("", v.to_owned(), v.to_owned()),
                false => ("", v.to_owned(), format!("{name} ({v})")),
            })
            .collect(),
        Rule::Country => {
            let mut all: Vec<_> = crate::online::countries::NAMES
                .iter()
                .map(|(code, name)| ("", (*code).to_owned(), format!("{} ({code})", tr(name))))
                .collect();
            all.sort_by_key(|(_, _, name)| {
                let name = name.to_lowercase();
                name.replace('ä', "a").replace('ö', "o").replace('ü', "u")
            });
            all
        }
        Rule::Key => keys(Notation::Musical, t!("As notes"))
            .chain(keys(Notation::Camelot, "Camelot"))
            .chain(keys(Notation::OpenKey, "Open Key"))
            .collect(),
        _ => Vec::new(),
    }
}

/// Where a value is typed or chosen. `name` is the one in the form.
pub fn control(f: Field, text: &str, hint: Option<&str>, id: &str, name: &str) -> Html {
    let rule = about::rule(f.name());
    let wrong = rule.wrong(text);
    let note = format!("{id}-wrong");
    if about::holds_color(f.name(), text) {
        return html! {
            div .color {
                input type="color" value=(format!("#{}", if about::is_color(text) { text.trim_start_matches('#') } else { "808080" })) aria-label=(t!("Choose a colour"));
                input type="text" id=(id) name=(name) value=(text) spellcheck="false" placeholder=[hint] maxlength="7" pattern="#?[0-9a-fA-F]{6}" title=(t!("Six digits from 0 to 9 and a to f, such as 00b8ff"));
            }
        };
    }
    let all = options(rule);
    if !all.is_empty() && !text.contains('\n') {
        // written in another way, it still is the same
        let chosen = all.iter().find(|(_, v, _)| v == text);
        let chosen = chosen.or_else(|| all.iter().find(|(_, v, _)| v.eq_ignore_ascii_case(text)));
        let chosen = chosen.map(|(_, v, _)| v.as_str());
        let option = |v: &str, shown: &str| {
            let on = chosen == Some(v);
            html! { option value=(if on { text } else { v }) selected[on] { (shown) } }
        };
        let mut groups: Vec<&str> = all.iter().map(|(g, ..)| *g).collect();
        groups.dedup();
        return html! {
            select id=(id) name=(name) aria-describedby=[wrong.map(|_| &note)] {
                option value="" { (hint.unwrap_or("–")) }
                @if !text.is_empty() && chosen.is_none() { option value=(text) selected { (visible(text)) } }
                @for g in groups {
                    @let inside = html! { @for (_, v, shown) in all.iter().filter(|o| o.0 == g) { (option(v, shown)) } };
                    @if g.is_empty() { (inside) } @else { optgroup label=(g) { (inside) } }
                }
            }
            @if let Some(w) = wrong { p .wrong #(note) { (w) } }
        };
    }
    let form = match rule {
        Rule::Form(form) => Some(form),
        _ => None,
    };
    let pattern = form.map(|f| f.pattern).filter(|p| !p.is_empty());
    let offers = form.map(|f| f.offers).filter(|o| !o.is_empty());
    let list = offers.map(|_| format!("{id}-list"));
    let about = pattern.map(|_| &note);
    html! {
        @if f.is_comment() || f.is_lyrics() || text.contains('\n') {
            // a line break at the beginning would get lost
            textarea id=(id) name=(name) rows=(if f.is_lyrics() { "6" } else { "2" }) placeholder=[hint] { "\n" (text) }
        } @else {
            input type="text" id=(id) name=(name) value=(text) spellcheck="false" placeholder=[hint] list=[list.as_deref()] data-pattern=[pattern] aria-describedby=[about];
        }
        @if let (Some(o), Some(list)) = (offers, &list) {
            datalist #(list) { @for (v, shown) in about::named(o) { option value=(v) { @if shown != v { (shown) } } } }
        }
        @if let (Some(_), Some(form)) = (pattern, form) { p .wrong #(note) role="status" hidden[wrong.is_none()] { (tr(form.hint)) } }
    }
}

/// Line by line, with what is invisible made visible.
fn lines(text: &str) -> Html {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    html! { @for (i, line) in text.trim_end().split('\n').enumerate() { @if i > 0 { br; } (visible(line)) } }
}

/// Renaming in place of the name; without the ending, which has to stay.
fn rename(id: &str, name: &str) -> Html {
    let (stem, ending) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    html! {
        details .rename #rename-box {
            summary title=(t!("Rename (F2)")) {
                h2 { (visible(name)) }
                span .pencil aria-label=(t!("Rename")) { "✎" }
                span .cancel { (t!("Cancel")) }
            }
            div {
                input type="hidden" name="file" value=(id) form="rename";
                input #new-file-name type="text" name="name" value=(stem) form="rename" required maxlength="200" spellcheck="false" autocapitalize="off" aria-label=(t!("New name"));
                span .muted { (ending) }
                button form="rename" { (t!("Rename")) }
            }
        }
    }
}

fn label(f: Field, id: &str) -> Html {
    let label = about::about(f.name()).map_or("", |a| a.label);
    let own = matches!(f, Field::Other(_)) && !label.is_empty();
    html! {
        label for=(id) { @if own { (tr(label)) @if let Some((_, inside)) = f.name().split_once(" (") { " (" (visible(inside)) } } @else { (tr(f.name())) } }
        (tip(f.name()))
    }
}

/// `suggest`: with the suggestions of the page, where no script asks for them.
pub(super) fn input(f: Field, shown: &Shown, id: &str, suggest: bool) -> Html {
    let name = f.id();
    let (text, different) = match shown {
        Shown::Same(t) => (t.as_str(), false),
        Shown::Different => ("", true),
    };
    let hint = different.then_some(t!("different values"));
    let list = (f == Field::Genre && suggest).then_some("genres");
    html! {
        div .field .narrow[narrow(f)] data-field=(name) {
            (label(f, id))
            input type="hidden" name={ "o." (name) } value=(text);
            @if let Some(list) = list {
                input type="text" id=(id) name={ "f." (name) } value=(text) spellcheck="false" placeholder=[hint] list=(list);
            } @else { (control(f, text, hint, id, &format!("f.{name}"))) }
            @if different {
                label .check .clear { input type="checkbox" name={ "x." (name) } value="1"; span { (t!("empty all")) } }
            }
        }
    }
}

/// Something that is only shown: with a readable name, and in words what it means.
fn other(name: &str, value: &str) -> Html {
    let label = about::about(name).map_or("", |a| a.label);
    let value = value.chars().take(300).collect::<String>();
    html! {
        div {
            dt { @if label.is_empty() { (visible(name)) } @else { (tr(label)) } (tip(name)) }
            dd { @if let Some(m) = about::meaning(name, &value) { (m) " " span .muted { "(" (visible(&value)) ")" } } @else { (lines(&value)) } }
        }
    }
}

pub fn panel(p: &Panel) -> Html {
    if p.files.is_empty() {
        return html! { p .empty { (t!("Select files to see and edit their tags.")) } };
    }
    let one = p.files.len() == 1;
    html! {
        @if one && !p.locked { form #rename method="post" action="/files/rename" autocomplete="off" {} }
        form #tags method="post" action="/files/change" autocomplete="off" {
            @for (id, _) in &p.files { input type="hidden" name="file" value=(id); }
            @if one {
                @let (lib, path) = p.files[0].0.split_once(':').unwrap_or_default();
                div .artwork {
                    @if let Some((picture, own)) = &p.picture {
                        @let address = format!("/image?{}", query(&[("lib", lib), ("path", picture)]));
                        a href=(address) target="_blank" title=(t!("Show in full size")) {
                            img src=(address) alt=(if *own { t!("Embedded cover") } else { t!("Cover of the folder") });
                        }
                        @if !own { span .muted { (t!("From the folder, not embedded")) } }
                    } @else {
                        span .muted { (t!("No cover")) }
                    }
                    @if let Some((lib, f, c)) = &p.listen { (play_button(c, *lib, f)) }
                    @if let (true, Ok(lib)) = (p.sound, lib.parse()) {
                        a href=(sound::url(lib, path.rsplit_once('/').map_or("", |(f, _)| f))) { (t!("Recognize by sound")) }
                    }
                    @if let (Some((id, f, _)), true) = (&p.listen, p.analysis) {
                        a href=(analysis::url(crate::server::analysis::Which::All, Some(&(*id, f.path.parent().unwrap_or(Path::new("")).to_string_lossy().into_owned())), 0)) { (t!("BPM and key")) }
                    }
                    @if let (true, Ok(lib)) = (p.covers, lib.parse()) {
                        a href=(covers::track_url(lib, path)) { (t!("Change cover")) }
                    }
                }
            }
            @if let Some((lib, f, c)) = &p.listen { (songs(c, *lib, f, &p.songs)) }
            @if one && !p.locked { (rename(&p.files[0].0, &p.files[0].1)) }
            @else { h2 { @if one { (visible(&p.files[0].1)) } @else { (t!("{} files", p.files.len())) } } }
            @if let Some(d) = &p.details { p .muted { (d.sound) } }
            @if let Some(e) = &p.problem { p .notice { (visible(e)) } }
            @if p.locked {
                p .notice { (t!("groovelint may not change files here yet. Allow it in the")) " " a href="/settings" { (t!("settings")) } "." }
            }
            div .fields {
                @for (f, shown) in &p.values { (input(*f, shown, &format!("f-{}", f.id()), false)) }
            }
            @if p.values.iter().any(|(f, _)| *f == Field::Genre) { p .hint { (t!("Several artists, genres and the like: separate them with a semicolon.")) } }
            @if !p.values.iter().any(|(f, _)| *f == Field::Composer) { p .hint { (t!("With this many files, only the main fields are shown.")) } }
            @if p.own {
                details .own open[!p.others.is_empty() && p.others.len() <= 6] {
                    summary { (t!("More fields")) @if !p.others.is_empty() { ": " (p.others.len()) } }
                    div .fields {
                        @for (i, (f, shown)) in p.others.iter().enumerate() { (input(*f, shown, &format!("f-other-{i}"), false)) }
                        div .field .new {
                            label for="new-name" { (t!("Add a field")) }
                            input #new-name type="text" name="new.name" list="more-names" placeholder=(t!("Name")) maxlength="60" spellcheck="false" autocapitalize="off";
                            div #new-value { input type="text" name="new.value" placeholder=(t!("Value")) aria-label=(t!("Value of the new field")) spellcheck="false"; }
                            datalist #more-names { @for n in Field::suggestions() { option value=(n) { @if let Some(a) = about::about(n) { (tr(a.label)) } } } }
                        }
                    }
                }
            }
            div .save {
                button .primary name="action" value="save" disabled[p.locked] { (t!("Save")) }
                button name="action" value="preview" disabled[p.locked] { (t!("Preview")) }
            }
            @if let Some(lists) = &p.playlists {
                details {
                    summary { (t!("Add to a playlist")) }
                    @if !lists.is_empty() {
                        select name="pl.list" aria-label=(t!("Playlist")) { @for (id, name) in lists { option value=(id) { (visible(name)) } } }
                    }
                    input type="text" name="pl.name" aria-label=(t!("Name of a new playlist")) placeholder=(if lists.is_empty() { t!("Name of a new playlist") } else { t!("or a new one: its name") }) spellcheck="false";
                    button name="action" value="playlist" disabled[p.locked] { (t!("Add")) }
                }
            }
            @if !p.groups.is_empty() {
                details {
                    summary { (t!("Action group")) }
                    select name="group" aria-label=(t!("Action group")) { @for g in &p.groups { option value=(g) { (visible(g)) } } }
                    button name="action" value="group" disabled[p.locked] { (t!("Preview")) }
                }
            }
            @for (kind, title, inputs) in tools::all(!one).into_iter().filter(|(k, ..)| (*k != "id3v1" || p.mp3) && (*k != "id3v2" || p.id3v2) && (*k != "load" || p.traktor) && (*k != "names" || p.file_names)) {
                details {
                    summary { (title) }
                    (inputs)
                    @let fill = one && kind == "names";
                    button name="action" value=(kind) data-fill[fill] disabled[p.locked] { @if fill { (t!("Fill in")) } @else { (t!("Preview")) } }
                }
            }
            details {
                summary { (t!("File name from the tags")) }
                (tools::rename())
                button name="action" value="rename" disabled[p.locked] { (t!("Preview")) }
            }
            @if p.sort {
                details {
                    summary { (t!("Sort into folders")) }
                    p .hint { (t!("Moves the files to the places that your templates name. An album moves as a whole, also if only some of its tracks are chosen.")) " " a href="/sort" { (t!("Show the templates")) } }
                    button name="action" value="sort" disabled[p.locked] { (t!("Preview")) }
                }
            }
            @if let Some(d) = p.details.as_ref().filter(|d| !d.others.is_empty()) {
                details {
                    summary { (t!("Other data: {}", d.others.len())) }
                    dl .others { @for (k, v) in &d.others { (other(k, v)) } }
                }
            }
        }
    }
}
