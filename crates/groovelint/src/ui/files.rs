//! The file browser. `files.js` makes it feel like an application; without it, all
//! links and forms still work.

use super::*;
use crate::server::files::{Entry, Listing, Panel, Place, Shown, ROWS};
use groovelint_core::db::Column;
use groovelint_core::edit::Field;

const VIEWS: [(&str, &str); 6] = [
    ("", "Folders"),
    ("genre", "Genre"),
    ("artist", "Artist"),
    ("album_artist", "Album artist"),
    ("album", "Album"),
    ("year", "Year"),
];

/// Class, title and column to sort by.
const COLUMNS: [(&str, &str, Column); 12] = [
    ("file", "File", Column::File),
    ("title", "Title", Column::Title),
    ("artist", "Artist", Column::Artist),
    ("album", "Album", Column::Album),
    ("aartist", "Album artist", Column::AlbumArtist),
    ("disc", "Disc", Column::Disc),
    ("track", "Track", Column::Track),
    ("genre", "Genre", Column::Genre),
    ("date", "Date", Column::Date),
    ("length", "Length", Column::Length),
    ("cover", "Cover size", Column::Cover),
    ("added", "Added", Column::Added),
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
    if p.sort != Column::File {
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
        "Files",
        html! {
            (header(app, view, "/files"))
            main #browser .browser {
                section .side aria-label="Groups" {
                    nav .views aria-label="Group by" {
                        @for (id, title) in VIEWS {
                            a .on[p.view == id] data-go href=(url(&Place {
                                view: id.to_owned(), sort: p.sort, desc: p.desc.clone(), ..Place::default()
                            })) { (title) }
                        }
                    }
                    form .find method="get" action="/files" data-go {
                        (hidden(&start, &["find"]))
                        input type="search" name="find" value=(p.find) placeholder="Filter this list" aria-label="Filter this list";
                    }
                    ul #groups .groups { (entries(app, l, &start)) }
                }
                section .middle aria-label="Files" {
                    form .bar method="get" action="/files" data-go {
                        (hidden(&start, &["q", "sub"]))
                        input #search type="search" name="q" value=(p.q) placeholder="Search files" aria-label="Search files";
                        @if p.group().is_none() {
                            label .check { input type="checkbox" name="sub" value="1" checked[p.sub.is_some()]; span { "Subfolders" } }
                        }
                        span .muted #count { (l.total) " files" }
                        @if let Some(to) = about(view, p) { a href=(to) { "About it" } }
                        @if let (true, Some(to)) = (view.config.has(Feature::Export) && l.total > 0, export(p)) { a href=(to) { "Export" } }
                        details .columns-menu {
                            summary { "Columns" }
                            div {
                                label .check { input type="checkbox" data-column="picture" checked; span { "Picture" } }
                                @for (class, title, _) in COLUMNS.iter().skip(1) {
                                    label .check { input type="checkbox" data-column=(class) checked; span { (title) } }
                                }
                            }
                        }
                        details .columns-menu {
                            summary { "Keys" }
                            div .keys { (keys()) }
                        }
                    }
                    div #list .list tabindex="0" role="grid" aria-multiselectable="true" aria-label="Files" {
                        (table(&view.config, l, &start))
                    }
                    @if l.total > ROWS {
                        nav .pages aria-label="Pages" {
                            @if p.page > 0 { a data-go href=(url(&Place { page: p.page - 1, ..start.clone() })) { "Previous" } }
                            span { "Page " (p.page + 1) " of " (l.total.div_ceil(ROWS)) }
                            @if (p.page + 1) * ROWS < l.total { a data-go href=(url(&Place { page: p.page + 1, ..start.clone() })) { "Next" } }
                        }
                    }
                }
                section #panel .panel aria-label="Tags" { (panel(&l.panel)) }
                div #toast .toast role="status" hidden {}
            }
            script src={ "/static/files.js?" (VERSION) } defer {}
            (player(&view.config))
        },
    )
}

/// The page of the library for what is chosen on the left.
fn about(view: &View, p: &Place) -> Option<String> {
    use groovelint_core::overview::Kind;
    let value = p.value.as_deref().filter(|v| !v.is_empty())?;
    let kind = match p.view.as_str() {
        "artist" | "album_artist" => Kind::Artist,
        "album" => Kind::Album,
        "genre" => Kind::Genre,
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
        ("↑ ↓", "move; with Shift extend"),
        ("Home End", "first, last"),
        ("Ctrl/⌘ A", "select all"),
        ("Ctrl/⌘ click", "add or remove one"),
        ("Shift click", "select up to here"),
        ("Space", "add or remove the current"),
        ("Enter", "edit the tags"),
        ("Esc", "back to the list"),
        ("Ctrl/⌘ S", "save"),
        ("Ctrl/⌘ Enter", "save and next file"),
        ("← →", "groups, files"),
        ("P", "listen, pause"),
        (". ,", "10 seconds ahead, back; Shift . is 30"),
        ("/", "search"),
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
                @if app.libraries.len() > 1 { li { a data-go href=(to("", None)) { "↑ All music folders" } } }
            } @else {
                @let parent = p.folder.rsplit_once('/').map_or("", |(a, _)| a);
                li { a .up data-go href=(to(parent, p.lib)) { "↑ " (visible(parent.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("Top"))) } }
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
                    span .name { @if e.name.is_empty() { em { "None" } } @else { (visible(&e.name)) } }
                    span .muted { (e.count) }
                }
            }
        }
        @if l.more_entries > 0 { li .muted { "… and " (l.more_entries) " more, use the filter" } }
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

fn table(c: &Config, l: &Listing, start: &Place) -> Html {
    let p = &l.place;
    if l.files.is_empty() {
        let text = match (p.group(), &p.value) {
            (Some(_), None) if p.q.is_empty() => "Choose something on the left.",
            (None, _) if !l.entries.is_empty() && p.q.is_empty() => {
                "No files directly in this folder. Open one on the left or tick “Subfolders”."
            }
            _ => "No files found.",
        };
        return html! { p .empty { (text) } };
    }
    html! {
        table #files {
            thead { tr {
                th .c-check { span .sr { "Selected" } }
                th .c-picture { span .sr { "Picture" } }
                @for (class, title, column) in COLUMNS {
                    @let on = p.sort == column;
                    @let desc = (on && p.desc.is_none()).then(|| "1".to_owned());
                    th class={ "c-" (class) } aria-sort=[on.then_some(if p.desc.is_some() { "descending" } else { "ascending" })] {
                        a data-go href=(url(&Place { sort: column, desc, ..start.clone() })) {
                            (title) @if on { @if p.desc.is_some() { " ↓" } @else { " ↑" } }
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
                        td .c-check { input type="checkbox" tabindex="-1" checked[p.file == id] aria-label="Select"; }
                        td .c-picture { (picture(&query(&[("lib", &lib.to_string()), ("path", &path)]))) (play_button(c, *lib, f)) }
                        td .c-file title=(visible(&path)) {
                            a tabindex="-1" href=(url(&Place { file: id.clone(), ..p.clone() })) { (visible(&short)) }
                        }
                        @match &f.track {
                            Ok(t) => {
                                td .c-title { (tag(t.title.as_deref())) }
                                td .c-artist { (tag(t.artist.as_deref())) }
                                td .c-album { (tag(t.album.as_deref())) }
                                td .c-aartist { (tag(t.album_artist.as_deref())) }
                                td .c-disc { (tag(t.disc_number.as_deref())) }
                                td .c-track { (tag(t.track_number.as_deref())) }
                                td .c-genre { (tag(t.genre.as_deref())) }
                                td .c-date { (tag(t.date.as_deref())) }
                                td .c-length { (duration(t.duration_ms)) }
                                td .c-cover { @if t.embedded_pictures == 0 { span .muted { "–" } } @else if t.embedded_pixels == 0 { "yes" } @else { (t.embedded_pixels) } }
                                td .c-added { (day(f.added)) }
                            }
                            Err(e) => { td .c-title colspan="11" { "Unreadable: " (visible(e)) } }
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

fn input(f: Field, shown: &Shown, id: &str) -> Html {
    let name = f.id();
    let (text, different) = match shown {
        Shown::Same(t) => (t.as_str(), false),
        Shown::Different => ("", true),
    };
    let hint = different.then_some("different values");
    html! {
        div .field .narrow[narrow(f)] data-field=(name) {
            label for=(id) { (f.name()) }
            input type="hidden" name={ "o." (name) } value=(text);
            @if f == Field::Comment || text.contains('\n') {
                textarea id=(id) name={ "f." (name) } rows="2" placeholder=[hint] { (text) }
            } @else {
                input type="text" id=(id) name={ "f." (name) } value=(text) spellcheck="false" placeholder=[hint];
            }
            @if different {
                label .check .clear { input type="checkbox" name={ "x." (name) } value="1"; span { "empty all" } }
            }
        }
    }
}

pub fn panel(p: &Panel) -> Html {
    if p.files.is_empty() {
        return html! { p .empty { "Select files to see and edit their tags." } };
    }
    let one = p.files.len() == 1;
    html! {
        form #tags method="post" action="/files/change" autocomplete="off" {
            @for (id, _) in &p.files { input type="hidden" name="file" value=(id); }
            @if one {
                @let (lib, path) = p.files[0].0.split_once(':').unwrap_or_default();
                div .artwork {
                    @if let Some((picture, own)) = &p.picture {
                        @let address = format!("/image?{}", query(&[("lib", lib), ("path", picture)]));
                        a href=(address) target="_blank" title="Show in full size" {
                            img src=(address) alt=(if *own { "Embedded cover" } else { "Cover of the folder" });
                        }
                        @if !own { span .muted { "From the folder, not embedded" } }
                    } @else {
                        span .muted { "No cover" }
                    }
                    @if let Some((lib, f, c)) = &p.listen { (play_button(c, *lib, f)) }
                    @if let (true, Ok(lib)) = (p.sound, lib.parse()) {
                        a href=(sound::url(lib, path.rsplit_once('/').map_or("", |(f, _)| f))) { "Recognize by sound" }
                    }
                    @if let (true, Ok(lib)) = (p.covers, lib.parse()) {
                        a href=(covers::track_url(lib, path)) { "Change cover" }
                    }
                }
            }
            @if let Some((lib, f, c)) = &p.listen { (songs(c, *lib, f, &p.songs)) }
            h2 { @if one { (visible(&p.files[0].1)) } @else { (p.files.len()) " files" } }
            @if let Some(d) = &p.details { p .muted { (d.sound) } }
            @if let Some(e) = &p.problem { p .notice { (visible(e)) } }
            @if p.locked {
                p .notice { "groovelint may not change files here yet. Allow it in the " a href="/settings" { "settings" } "." }
            }
            div .fields {
                @for (f, shown) in &p.values { (input(*f, shown, &format!("f-{}", f.id()))) }
            }
            @if p.values.iter().any(|(f, _)| *f == Field::Genre) { p .hint { "Several artists, genres and the like: separate them with a semicolon." } }
            @if !p.values.iter().any(|(f, _)| *f == Field::Composer) { p .hint { "With this many files, only the main fields are shown." } }
            @if p.own {
                details .own open[!p.others.is_empty() && p.others.len() <= 6] {
                    summary { "More fields" @if !p.others.is_empty() { ": " (p.others.len()) } }
                    div .fields {
                        @for (i, (f, shown)) in p.others.iter().enumerate() { (input(*f, shown, &format!("f-other-{i}"))) }
                        div .field .new {
                            label for="new-name" { "Add a field" }
                            input #new-name type="text" name="new.name" list="more-names" placeholder="Name" maxlength="60" spellcheck="false" autocapitalize="off";
                            input type="text" name="new.value" placeholder="Value" aria-label="Value of the new field" spellcheck="false";
                            datalist #more-names { @for n in Field::suggestions() { option value=(n) {} } }
                        }
                    }
                }
            }
            div .save {
                button .primary name="action" value="save" disabled[p.locked] { "Save" }
                button name="action" value="preview" disabled[p.locked] { "Preview" }
            }
            @if let Some(lists) = &p.playlists {
                details {
                    summary { "Add to a playlist" }
                    @if !lists.is_empty() {
                        select name="pl.list" aria-label="Playlist" { @for (id, name) in lists { option value=(id) { (visible(name)) } } }
                    }
                    input type="text" name="pl.name" aria-label="Name of a new playlist" placeholder=(if lists.is_empty() { "Name of a new playlist" } else { "or a new one: its name" }) spellcheck="false";
                    button name="action" value="playlist" disabled[p.locked] { "Add" }
                }
            }
            @if !p.groups.is_empty() {
                details {
                    summary { "Action group" }
                    select name="group" aria-label="Action group" { @for g in &p.groups { option value=(g) { (visible(g)) } } }
                    button name="action" value="group" disabled[p.locked] { "Preview" }
                }
            }
            @for (kind, title, inputs) in tools::all(!one).into_iter().filter(|(k, ..)| (*k != "id3v1" || p.mp3) && (*k != "id3v2" || p.id3v2) && (*k != "names" || p.file_names)) {
                details {
                    summary { (title) }
                    (inputs)
                    @let fill = one && kind == "names";
                    button name="action" value=(kind) data-fill[fill] disabled[p.locked] { @if fill { "Fill in" } @else { "Preview" } }
                }
            }
            @if let Some(d) = p.details.as_ref().filter(|d| !d.others.is_empty()) {
                details {
                    summary { "Other data: " (d.others.len()) }
                    dl .others { @for (k, v) in &d.others { dt { (visible(k)) } dd { (visible(&v.chars().take(300).collect::<String>())) } } }
                }
            }
        }
    }
}
