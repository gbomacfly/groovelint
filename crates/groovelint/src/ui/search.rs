//! What the search for everything has found.

use super::*;
use crate::server::search::{Results, MOST};
use groovelint_core::overview::{Item, Kind};
use groovelint_core::t;

/// All pages: title, what else people call it, and address.
pub fn places(c: &Config) -> Vec<(String, String, String)> {
    let all: &[(Option<Feature>, &str, &str, &str)] = &[
        (None, t!("Problems"), t!("overview start"), "/"),
        (
            Some(Feature::Library),
            t!("Library"),
            t!("artists albums genres"),
            "/library",
        ),
        (
            Some(Feature::Library),
            t!("Countries"),
            t!("where artists come from flags"),
            "/library/countries",
        ),
        (
            Some(Feature::Library),
            t!("Find new artists"),
            t!("discover search musicbrainz not in the library discography"),
            "/library/find",
        ),
        (
            Some(Feature::Statistics),
            t!("Statistics"),
            t!("numbers charts growth years formats bitrate how many"),
            "/statistics",
        ),
        (
            Some(Feature::Files),
            t!("Files"),
            t!("edit tags browser"),
            "/files",
        ),
        (
            Some(Feature::Playlists),
            t!("Playlists"),
            t!("smart playlists m3u"),
            "/playlists",
        ),
        (
            Some(Feature::Export),
            t!("Export"),
            t!("copy to another drive usb stick traktor rekordbox"),
            "/export",
        ),
        (
            Some(Feature::Genres),
            t!("Genres"),
            t!("merge genres"),
            "/genres",
        ),
        (
            Some(Feature::Genres),
            t!("Genre mapping"),
            t!("merge genres old new"),
            "/genres/mapping",
        ),
        (
            Some(Feature::FileNames),
            t!("File names"),
            t!("tags from file names pattern"),
            "/filenames",
        ),
        (
            Some(Feature::Matching),
            t!("Matching"),
            t!("musicbrainz lookup identify"),
            "/match",
        ),
        (
            Some(Feature::Covers),
            t!("Covers"),
            t!("pictures artwork"),
            "/covers",
        ),
        (
            Some(Feature::Analysis),
            t!("BPM and key"),
            t!("tempo beats camelot"),
            "/analysis",
        ),
        (
            Some(Feature::Duplicates),
            t!("Duplicates"),
            t!("the same twice"),
            "/duplicates",
        ),
        (
            Some(Feature::Duplicates),
            t!("Trash"),
            t!("deleted restore bin"),
            "/duplicates/trash",
        ),
        (
            Some(Feature::Quality),
            t!("Quality"),
            t!("bitrate damaged fake lossless"),
            "/quality",
        ),
        (
            Some(Feature::Sort),
            t!("Sort"),
            t!("move rename folders templates"),
            "/sort",
        ),
        (
            Some(Feature::Nfo),
            t!("NFO files"),
            t!("jellyfin emby kodi metadata album.nfo artist.nfo"),
            "/nfo",
        ),
        (
            Some(Feature::Actions),
            t!("Actions"),
            t!("action groups steps"),
            "/groups",
        ),
        (
            Some(Feature::Inbox),
            t!("Inbox"),
            t!("consume folder new music automatic downloads"),
            "/inbox",
        ),
        (None, t!("Changes"), t!("undo history previews"), "/changes"),
        (
            None,
            t!("Activity"),
            t!("running jobs progress"),
            "/activity",
        ),
        (
            None,
            t!("Rules and files"),
            t!("settings limits"),
            "/settings",
        ),
        (
            None,
            t!("Changing files"),
            t!("permission write read-only allow"),
            "/settings#writable",
        ),
        (
            None,
            t!("Features"),
            t!("switch off on"),
            "/settings#features",
        ),
        (
            None,
            t!("Allowed genres"),
            t!("list of genres"),
            "/settings#genres",
        ),
        (
            None,
            t!("Information from the internet"),
            t!("musicbrainz wikipedia online language"),
            "/settings#online",
        ),
        (
            None,
            t!("Recognize music by its sound"),
            t!("acoustid fingerprint"),
            "/settings#acoustid",
        ),
        (
            None,
            t!("ID3v1 in MP3 files"),
            t!("old tags"),
            "/settings#id3v1",
        ),
        (
            Some(Feature::Backup),
            t!("Backup"),
            t!("restore rclone sftp s3"),
            "/backup",
        ),
        (
            None,
            t!("Notifications"),
            t!("apprise mail messages"),
            "/notify",
        ),
        (
            None,
            t!("Other programs"),
            t!("plex jellyfin navidrome lidarr music assistant kodi"),
            "/programs",
        ),
        (
            None,
            t!("Folders in which nothing is moved"),
            t!("fixed folders keep leave out exclude sort"),
            "/programs#fixed",
        ),
        (
            None,
            "Prowlarr",
            t!("search download missing tracks albums"),
            "/prowlarr",
        ),
        (None, "Tdarr", t!("convert flac health check"), "/tdarr"),
        (None, t!("Database"), t!("size tidy up"), "/database"),
        (
            None,
            t!("Login"),
            t!("password authentik authelia keycloak oidc"),
            "/access",
        ),
        (
            Some(Feature::Api),
            t!("API"),
            t!("keys scripts home assistant"),
            "/api",
        ),
        (
            Some(Feature::Mcp),
            "MCP",
            t!("ai assistant claude chat model context protocol"),
            "/ai",
        ),
        (
            None,
            t!("Appearance"),
            t!("theme colours dark light"),
            "/look",
        ),
        (None, t!("Setup"), t!("wizard first start"), "/setup"),
        (None, t!("Help"), t!("guide manual"), "/help"),
        (
            Some(Feature::Playlists),
            t!("Smart playlists"),
            t!("rules automatic"),
            "/playlists/smart",
        ),
    ];
    let mut out: Vec<(String, String, String)> = all
        .iter()
        .filter(|(f, ..)| f.is_none_or(|f| c.has(f)))
        .map(|(_, name, more, url)| {
            (
                (*name).to_owned(),
                format!("{name} {more}"),
                (*url).to_owned(),
            )
        })
        .collect();
    // rules by their name and by what they say
    out.extend(RULES.iter().map(|(rule, about)| {
        let name = format!("{}: {rule}", t!("Rule"));
        let url = format!("/?{}", query(&[("rule", rule)]));
        (name, tr(about).to_owned(), url)
    }));
    out
}

fn section(title: &str, total: usize, more: Option<String>, list: Html) -> Html {
    html! {
        @if total > 0 {
            section {
                h2 { (title) " " span .muted { (total) } }
                (list)
                @if let Some(url) = more.filter(|_| total > MOST) { p { a href=(url) { (t!("Show all {}", total)) } } }
            }
        }
    }
}

fn tracks_text(n: usize) -> String {
    t!("{} track|{} tracks", n)
}

pub fn page(app: &App, view: &View, r: &Results) -> Html {
    let c = &view.config;
    // without the library, the file browser can show the same
    let link = |kind: Kind, i: &Item| match kind {
        _ if c.has(Feature::Library) => Some(library::url(kind, &i.name, &i.artist)),
        _ if c.has(Feature::Files) => {
            let group = match kind {
                Kind::Artist => "artist",
                Kind::Album => "album",
                Kind::Genre => "genre",
            };
            Some(format!(
                "/files?{}",
                query(&[("view", group), ("value", &i.name)])
            ))
        }
        _ => None,
    };
    let items = |kind: Kind, all: &[Item]| {
        html! {
            ul .hits {
                @for i in all {
                    li {
                        @match link(kind, i) {
                            Some(url) => a href=(url) { (visible(&i.name)) },
                            None => span { (visible(&i.name)) },
                        }
                        small { @if !i.artist.is_empty() { (visible(&i.artist)) " · " } (tracks_text(i.files)) }
                    }
                }
            }
        }
    };
    let names = |all: &[(&str, &str)]| {
        html! { ul .hits { @for (name, url) in all { li { a href=(url) { (visible(name)) } } } } }
    };
    let all_of = |kind: &str| {
        let url = format!("/library?{}", query(&[("view", kind), ("q", &r.q)]));
        c.has(Feature::Library).then_some(url)
    };
    let playlists: Vec<_> = r.playlists.iter().map(|(n, u)| (&**n, &**u)).collect();
    let pages: Vec<_> = r.pages.iter().map(|(n, u)| (&**n, &**u)).collect();
    let chapters: Vec<_> = r.chapters.iter().map(|(n, u)| (*n, &**u)).collect();
    let nothing =
        r.music.as_ref().is_none_or(|m| {
            m.artists.total + m.albums.total + m.genres.total + m.tracks.total == 0
        }) && playlists.is_empty()
            && pages.is_empty()
            && chapters.is_empty();
    super::page(
        t!("Search"),
        html! {
            (header(app, view, "/search"))
            main #results {
                h1 { @if r.q.is_empty() { (t!("Search")) } @else { (t!("Search: {}", visible(&r.q))) } }
                @if r.q.is_empty() { p .muted { (t!("Type what you are looking for into the field at the top: artists, albums, tracks, genres, playlists, but also settings and help.")) } }
                @else if nothing {
                    p { (t!("Nothing was found.")) }
                    p .muted { (t!("Try fewer words, or only the beginning of one. Accents and upper case do not matter.")) }
                }
                @if let Some(m) = &r.music {
                    (section(t!("Artists"), m.artists.total, all_of("artist"), items(Kind::Artist, &m.artists.best)))
                    (section(t!("Albums"), m.albums.total, all_of("album"), items(Kind::Album, &m.albums.best)))
                    (section(t!("Tracks"), m.tracks.total, c.has(Feature::Files).then(|| format!("/files?{}", query(&[("view", "artist"), ("q", &r.q)]))), html! {
                        ul .hits {
                            @for (library, f) in &m.tracks.best {
                                @let path = f.path.to_string_lossy();
                                @let track = f.track.as_ref().ok();
                                @let title = track.and_then(|t| t.title.as_deref()).filter(|t| !t.is_empty());
                                @let artist = track.and_then(|t| t.artist.as_deref()).filter(|t| !t.is_empty());
                                li {
                                    span { (play_button(c, *library, f)) " " (file_link(c, *library, &path, title.unwrap_or_else(|| path.rsplit('/').next().unwrap_or(&path)))) }
                                    small { @if let Some(a) = artist { (visible(a)) } @else { (visible(&path)) } }
                                }
                            }
                        }
                    }))
                    (section(t!("Genres"), m.genres.total, all_of("genre"), items(Kind::Genre, &m.genres.best)))
                }
                @if c.has(Feature::Library) && !r.q.is_empty() {
                    p { a href=(library::find_url(&r.q)) { (t!("Look for “{}” outside your library", visible(&r.q))) } }
                }
                (section(t!("Playlists"), playlists.len(), None, names(&playlists)))
                (section(t!("Pages and settings"), pages.len(), None, names(&pages)))
                (section(t!("Help"), chapters.len(), None, names(&chapters)))
            }
            (player(c))
        },
    )
}
