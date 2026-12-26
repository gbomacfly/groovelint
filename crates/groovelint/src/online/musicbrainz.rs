//! Reads what MusicBrainz knows. Its answers are taken loosely: whatever is missing
//! or different simply is not shown.

use super::{Album, Artist, Candidate, Group, Track};
use groovelint_core::matching::{Alias, Aliases, Medium, Release, Song};
use serde_json::Value;

pub fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().trim().to_owned()
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

/// For the search: only quotation marks and backslashes mean something in quotes.
pub fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// An ID, also from an address such as https://musicbrainz.org/artist/….
pub fn id(text: &str) -> Option<String> {
    let last = text.trim().trim_end_matches('/').rsplit('/').next()?;
    let id = last.split(['?', '#']).next()?.to_lowercase();
    let lengths: Vec<usize> = id.split('-').map(str::len).collect();
    let hex = id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    (hex && lengths == [8, 4, 4, 4, 12]).then_some(id)
}

fn credit(v: &Value) -> String {
    let one = |c: &Value| {
        let join = c["joinphrase"].as_str().unwrap_or_default();
        format!("{}{join}", text(c, "name"))
    };
    list(v, "artist-credit").map(one).collect()
}

/// The most frequently given ones.
fn genres(v: &Value) -> Vec<String> {
    let mut all: Vec<(i64, String)> = list(v, "genres")
        .map(|g| (g["count"].as_i64().unwrap_or(0), text(g, "name")))
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    all.into_iter().map(|(_, n)| n).take(8).collect()
}

pub fn artist_candidates(v: &Value) -> Vec<Candidate> {
    let one = |a: &Value| {
        let area = text(&a["area"], "name");
        let begin = text(&a["life-span"], "begin");
        let about = [text(a, "disambiguation"), text(a, "type"), area, begin];
        let about: Vec<String> = about.into_iter().filter(|t| !t.is_empty()).collect();
        Candidate {
            id: text(a, "id"),
            name: text(a, "name"),
            about: about.join(", "),
            country: text(a, "country"),
            aliases: list(a, "aliases").map(|n| text(n, "name")).collect(),
            main: true,
        }
    };
    list(v, "artists")
        .map(one)
        .filter(|c| !c.id.is_empty())
        .collect()
}

pub fn album_candidates(v: &Value) -> Vec<(Candidate, String)> {
    let one = |g: &Value| {
        let second = list(g, "secondary-types").filter_map(Value::as_str);
        let second: Vec<&str> = second.collect();
        let artist = credit(g);
        let about = [
            artist.clone(),
            text(g, "primary-type"),
            second.join(", "),
            text(g, "first-release-date"),
            text(g, "disambiguation"),
        ];
        let about: Vec<String> = about.into_iter().filter(|t| !t.is_empty()).collect();
        let c = Candidate {
            id: text(g, "id"),
            name: text(g, "title"),
            about: about.join(", "),
            country: String::new(),
            aliases: Vec::new(),
            main: second.is_empty(),
        };
        (c, artist)
    };
    list(v, "release-groups")
        .map(one)
        .filter(|(c, _)| !c.id.is_empty())
        .collect()
}

pub fn groups(v: &Value) -> Vec<Group> {
    let one = |g: &Value| Group {
        id: text(g, "id"),
        title: text(g, "title"),
        kind: match text(g, "primary-type") {
            k if k.is_empty() => "Other".to_owned(),
            k => k,
        },
        // live recordings, compilations, remixes
        extra: list(g, "secondary-types")
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        date: text(g, "first-release-date"),
    };
    list(v, "release-groups").map(one).collect()
}

/// Links to other pages, the most interesting ones first.
fn links(v: &Value) -> Vec<(String, String)> {
    const ORDER: [&str; 16] = [
        "Homepage",
        "Bandcamp",
        "Discogs",
        "SoundCloud",
        "YouTube",
        "Spotify",
        "Apple Music",
        "Deezer",
        "TIDAL",
        "Beatport",
        "Instagram",
        "Facebook",
        "Resident Advisor",
        "Last.fm",
        "AllMusic",
        "Wikidata",
    ];
    let mut out: Vec<(usize, String, String)> = Vec::new();
    for r in list(v, "relations") {
        let url = text(&r["url"], "resource");
        if r["ended"].as_bool() == Some(true)
            || !(url.starts_with("https://") || url.starts_with("http://"))
        {
            continue;
        }
        let host = super::client::host(&url)
            .trim_start_matches("www.")
            .to_lowercase();
        let at = |end: &str| host == end || host.ends_with(&format!(".{end}"));
        let name = match text(r, "type").as_str() {
            "official homepage" => "Homepage",
            _ if at("bandcamp.com") => "Bandcamp",
            _ if at("discogs.com") => "Discogs",
            _ if at("soundcloud.com") => "SoundCloud",
            _ if at("youtube.com") => "YouTube",
            _ if at("spotify.com") => "Spotify",
            _ if at("apple.com") => "Apple Music",
            _ if at("deezer.com") => "Deezer",
            _ if at("tidal.com") => "TIDAL",
            _ if at("beatport.com") => "Beatport",
            _ if at("instagram.com") => "Instagram",
            _ if at("facebook.com") => "Facebook",
            _ if at("ra.co") => "Resident Advisor",
            _ if at("last.fm") => "Last.fm",
            _ if at("allmusic.com") => "AllMusic",
            _ if at("wikidata.org") => "Wikidata",
            _ => continue,
        };
        let place = ORDER.iter().position(|n| *n == name).unwrap_or(ORDER.len());
        if !out.iter().any(|(_, n, _)| n == name) {
            out.push((place, name.to_owned(), url));
        }
    }
    out.sort();
    out.into_iter().map(|(_, n, u)| (n, u)).collect()
}

/// The number of the entry in Wikidata, such as Q11649.
pub fn wikidata(v: &Value) -> Option<String> {
    let mut all = list(v, "relations").filter(|r| r["type"] == "wikidata");
    let url = text(&all.next()?["url"], "resource");
    let id = url.rsplit('/').next()?.to_owned();
    let digits = id.strip_prefix('Q')?;
    let good = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    good.then_some(id)
}

pub fn artist(v: &Value) -> Artist {
    let life = &v["life-span"];
    let mut members = Vec::new();
    let mut related = Vec::new();
    for r in list(v, "relations").filter(|r| r["target-type"] == "artist") {
        let name = text(&r["artist"], "name");
        let kind = text(r, "type");
        let person = v["type"] == "Person";
        let years = match (text(r, "begin"), text(r, "end")) {
            (a, b) if a.is_empty() && b.is_empty() => String::new(),
            (a, b) => format!("{}–{}", a.get(..4).unwrap_or(""), b.get(..4).unwrap_or("")),
        };
        let to = match kind.as_str() {
            _ if name.is_empty() => continue,
            "member of band" if !person => &mut members,
            "member of band" | "is person" | "subgroup" | "founder" | "collaboration"
            | "artist rename" => &mut related,
            _ => continue,
        };
        if !to.iter().any(|(n, _)| *n == name) {
            to.push((name, years));
        }
    }
    Artist {
        id: text(v, "id"),
        name: text(v, "name"),
        kind: text(v, "type"),
        about: text(v, "disambiguation"),
        area: text(&v["area"], "name"),
        begin_area: text(&v["begin-area"], "name"),
        country: text(v, "country"),
        begin: text(life, "begin"),
        end: text(life, "end"),
        ended: life["ended"].as_bool() == Some(true),
        genres: genres(v),
        members,
        related,
        links: links(v),
        ..Artist::default()
    }
}

pub fn album(v: &Value) -> Album {
    Album {
        id: text(v, "id"),
        title: text(v, "title"),
        artist: credit(v),
        kind: text(v, "primary-type"),
        extra: list(v, "secondary-types")
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        date: text(v, "first-release-date"),
        genres: genres(v),
        links: links(v),
        releases: v["releases"].as_array().map_or(0, Vec::len),
        ..Album::default()
    }
}

/// The first official release of an album.
pub fn first_release(v: &Value) -> Option<String> {
    let order = |r: &&Value| {
        let date = text(r, "date");
        (r["status"] != "Official", date.is_empty(), date)
    };
    let first = list(v, "releases").min_by_key(order)?;
    Some(text(first, "id")).filter(|id| !id.is_empty())
}

pub fn add_release(album: &mut Album, v: &Value) {
    for l in list(v, "label-info") {
        let entry = (text(&l["label"], "name"), text(l, "catalog-number"));
        if !entry.0.is_empty() && !album.labels.contains(&entry) {
            album.labels.push(entry);
        }
    }
    album.country = text(v, "country");
    let several = v["media"].as_array().is_some_and(|m| m.len() > 1);
    for (disc, m) in (1..).zip(list(v, "media")) {
        if album.format.is_empty() {
            album.format = text(m, "format");
        }
        for t in list(m, "tracks") {
            album.tracks.push(Track {
                number: match several {
                    true => format!("{disc}-{}", text(t, "number")),
                    false => text(t, "number"),
                },
                title: text(t, "title"),
                length_ms: t["length"].as_u64().unwrap_or(0),
            });
        }
    }
}

/// Release groups on which found recordings are: id, title of the recording and artist.
pub fn groups_of_recordings(v: &Value, most: usize) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for r in list(v, "recordings") {
        for release in list(r, "releases") {
            let group = text(&release["release-group"], "id");
            if id(&group).is_some() && !out.iter().any(|(g, ..)| *g == group) {
                out.push((group, text(r, "title"), credit(r)));
            }
        }
    }
    out.truncate(most);
    out
}

fn artists(v: &Value) -> Vec<(String, String)> {
    let one = |c: &Value| (text(c, "name"), text(&c["artist"], "id"));
    list(v, "artist-credit").map(one).collect()
}

/// Every artist on it once, with the names that are in use.
fn aliases(v: &Value) -> Vec<Aliases> {
    let tracks = || list(v, "media").flat_map(|m| list(m, "tracks"));
    let recordings = tracks().map(|t| &t["recording"]);
    let all = std::iter::once(v).chain(tracks()).chain(recordings);
    let mut out: Vec<Aliases> = Vec::new();
    for a in all
        .flat_map(|x| list(x, "artist-credit"))
        .map(|c| &c["artist"])
    {
        let id = text(a, "id");
        if id.is_empty() || out.iter().any(|o| o.id == id) {
            continue;
        }
        let usable = |n: &&Value| {
            // no typing errors and no birth names
            let kind = n["type"].as_str().unwrap_or("Artist name");
            kind == "Artist name" && n["ended"] != true && !text(n, "name").is_empty()
        };
        let name = |n: &Value| Alias {
            name: text(n, "name"),
            locale: text(n, "locale"),
            primary: n["primary"] == true,
        };
        out.push(Aliases {
            id,
            sort: text(a, "sort-name"),
            person: a["type"] == "Person",
            names: list(a, "aliases").filter(usable).map(name).collect(),
        });
    }
    out
}

/// Editions that have the same titles in another script or language.
fn versions(v: &Value) -> Vec<String> {
    let same = |r: &&Value| r["type"] == "transl-tracklisting";
    let other = |r: &Value| id(&text(&r["release"], "id"));
    list(v, "relations")
        .filter(same)
        .filter_map(other)
        .collect()
}

/// One edition of an album with all its tracks.
pub fn release(v: &Value) -> Release {
    let song = |t: &Value| {
        let recording = &t["recording"];
        // a track can be named differently than its recording
        let from = |key| match text(t, key) {
            own if own.is_empty() => text(recording, key),
            own => own,
        };
        let artist = match credit(t) {
            own if own.is_empty() => credit(recording),
            own => own,
        };
        let by = match artists(t) {
            own if own.is_empty() => artists(recording),
            own => own,
        };
        let length = t["length"].as_i64().or(recording["length"].as_i64());
        Song {
            id: text(t, "id"),
            recording: text(recording, "id"),
            title: from("title"),
            other_title: String::new(),
            artist,
            artists: by,
            length_ms: length.unwrap_or(0).max(0),
        }
    };
    let video = |t: &&Value| t["recording"]["video"] != true;
    let medium = |m: &Value| Medium {
        format: text(m, "format"),
        tracks: list(m, "tracks").filter(video).map(song).collect(),
    };
    let label = list(v, "label-info").next().unwrap_or(&Value::Null);
    let group = &v["release-group"];
    let catalog = match text(label, "catalog-number") {
        c if c == "[none]" => String::new(),
        c => c,
    };
    Release {
        id: id(&text(v, "id")).unwrap_or_default(),
        group: id(&text(group, "id")).unwrap_or_default(),
        title: text(v, "title"),
        artist: credit(v),
        artists: artists(v),
        date: text(v, "date"),
        first_date: text(group, "first-release-date"),
        country: text(v, "country"),
        label: text(&label["label"], "name"),
        catalog,
        barcode: text(v, "barcode"),
        official: v["status"] == "Official",
        about: text(v, "disambiguation"),
        media: list(v, "media").map(medium).collect(),
        aliases: aliases(v),
        versions: versions(v),
        other_title: String::new(),
    }
}

/// What the search says about an edition, before asking for its tracks.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Hit {
    pub id: String,
    pub group: String,
    pub title: String,
    pub artist: String,
    pub tracks: usize,
    pub date: String,
    pub official: bool,
}

pub fn hits(v: &Value) -> Vec<Hit> {
    let one = |r: &Value| {
        let tracks = list(r, "media").filter_map(|m| m["track-count"].as_u64());
        Some(Hit {
            id: id(&text(r, "id"))?,
            group: text(&r["release-group"], "id"),
            title: text(r, "title"),
            artist: credit(r),
            tracks: tracks.sum::<u64>() as usize,
            date: text(r, "date"),
            official: r["status"] == "Official",
        })
    };
    list(v, "releases").filter_map(one).collect()
}
