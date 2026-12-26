//! Covers from the internet: the Cover Art Archive of MusicBrainz, Deezer and iTunes.

use super::client::{host, server, test_server, Answer};
use super::musicbrainz::{self as mb, text};
use super::*;
use groovelint_core::config::CoverSource;
use groovelint_core::t;
use serde_json::Value;

/// Pictures on the page.
const SHOWN: usize = 18;
/// Releases with the same name that are asked for a picture.
const GROUPS: usize = 3;

/// A picture for an album or a track.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Art {
    pub from: CoverSource,
    pub title: String,
    pub artist: String,
    /// 0: unknown.
    pub tracks: usize,
    /// Where it can be looked at.
    pub page: String,
    picture: String,
    small: String,
    /// How well it fits; see `rate`.
    pub score: u32,
    /// There is hardly any doubt.
    pub sure: bool,
}

impl Art {
    /// To choose it in a form, without giving away an address.
    pub fn id(&self) -> String {
        groovelint_core::journal::hash(self.picture.as_bytes())
    }
}

/// What a cover is wanted for.
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    pub artist: String,
    /// Of the album, or of the track if it is `single`.
    pub title: String,
    pub single: bool,
    /// 0: unknown.
    pub tracks: usize,
    /// From the tags.
    pub release: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Arts {
    pub all: Vec<Art>,
    /// Who did not answer, and why.
    pub trouble: Vec<String>,
}

/// "Aura (Deluxe Edition)", "Aura - EP" and "Aura [2011 Remaster]" are "Aura".
fn plain(title: &str) -> String {
    let mut out = title.trim();
    for ending in [" - Single", " - EP", " EP"] {
        let at = out.len().saturating_sub(ending.len());
        if out.is_char_boundary(at) && out[at..].eq_ignore_ascii_case(ending) {
            out = out[..at].trim_end();
        }
    }
    let cut = out.find([' ']).and_then(|_| {
        let round = out.find(" (");
        let square = out.find(" [");
        [round, square].into_iter().flatten().min()
    });
    out[..cut.unwrap_or(out.len())].to_owned()
}

fn is_various(artist: &str) -> bool {
    let a = key(artist);
    matches!(a.as_str(), "" | "variousartists" | "various" | "va")
}

/// Points and whether the hit is beyond doubt.
fn rate(w: &Wanted, title: &str, artist: &str, tracks: usize) -> (u32, bool) {
    let (a, b) = (key(title), key(&w.title));
    let (short_a, short_b) = (key(&plain(title)), key(&plain(&w.title)));
    let name = match () {
        () if a == b => 4,
        () if !short_a.is_empty() && short_a == short_b => 3,
        () if !short_b.is_empty() && a.contains(&short_b) => 1,
        () => 0,
    };
    let (theirs, ours) = (key(artist), key(&w.artist));
    let various = is_various(&w.artist);
    let by = match () {
        () if various => u32::from(is_various(artist)) * 2,
        () if theirs == ours => 4,
        // "A & B" for "A", or the other way round
        () if ours.len() > 3 && theirs.len() > 3 => {
            u32::from(theirs.contains(&ours) || ours.contains(&theirs)) * 3
        }
        () => 0,
    };
    let same_number = w.tracks > 0 && w.tracks == tracks;
    let known = w.single || same_number;
    // a single often has the name of the album, but another cover
    let near = w.single || w.tracks == 0 || tracks == 0 || {
        tracks * 2 >= w.tracks && w.tracks * 2 >= tracks
    };
    let sure = match various {
        true => name == 4 && same_number,
        false => by >= 3 && (name == 4 && by == 4 && near || name >= 3 && known),
    };
    (name * 10 + by * 5 + u32::from(same_number) * 3, sure)
}

/// Only from the servers that the services use for pictures.
fn allowed(url: &str) -> bool {
    if test_server().is_some_and(|t| url.starts_with(&t)) {
        return true;
    }
    let host = host(url);
    let of = |name: &str| host.ends_with(name);
    url.starts_with("https://")
        && (of(".dzcdn.net") || of(".mzstatic.com") || host == "coverartarchive.org")
}

fn deezer(v: &Value, w: &Wanted) -> Result<Vec<Art>, String> {
    if !v["error"].is_null() {
        return Err(t!("Deezer says: {}", text(&v["error"], "message")));
    }
    let all = v["data"].as_array().into_iter().flatten();
    let art = |v: &Value| {
        let album = if w.single { &v["album"] } else { v };
        let picture = text(album, "cover_xl");
        // albums without a picture have an address with a gap
        (!picture.is_empty() && !picture.contains("/cover//")).then(|| Art {
            from: CoverSource::Deezer,
            title: text(v, "title"),
            artist: text(&v["artist"], "name"),
            tracks: v["nb_tracks"].as_u64().unwrap_or(0) as usize,
            page: text(v, "link"),
            small: text(album, "cover_medium"),
            picture,
            score: 0,
            sure: false,
        })
    };
    Ok(all.filter_map(art).collect())
}

fn itunes(v: &Value, w: &Wanted) -> Vec<Art> {
    let all = v["results"].as_array().into_iter().flatten();
    let art = |v: &Value| {
        let small = text(v, "artworkUrl100");
        let sized = |size: &str| small.replacen("100x100bb", size, 1);
        let (title, page) = match w.single {
            true => ("trackName", "trackViewUrl"),
            false => ("collectionName", "collectionViewUrl"),
        };
        small.contains("100x100bb").then(|| Art {
            from: CoverSource::Itunes,
            title: text(v, title),
            artist: text(v, "artistName"),
            tracks: match w.single {
                true => 0,
                false => v["trackCount"].as_u64().unwrap_or(0) as usize,
            },
            page: text(v, page),
            picture: sized("1200x1200bb"),
            small: sized("250x250bb"),
            score: 0,
            sure: false,
        })
    };
    all.filter_map(art).collect()
}

/// Shops differ by country.
fn country(language: &str) -> &'static str {
    match language.split('-').next().unwrap_or_default() {
        "de" => "DE",
        "fr" => "FR",
        "es" => "ES",
        "it" => "IT",
        "nl" => "NL",
        "pt" => "PT",
        "pl" => "PL",
        "sv" => "SE",
        "ja" => "JP",
        _ => "US",
    }
}

fn address(server_name: &str, path: &str, pairs: &[(&str, &str)]) -> String {
    let mut q = form_urlencoded::Serializer::new(String::new());
    q.extend_pairs(pairs);
    format!("{}/{path}?{}", server(server_name), q.finish())
}

impl Service {
    fn ask_deezer(&self, w: &Wanted) -> Result<Vec<Art>, String> {
        let kind = if w.single { "track" } else { "album" };
        let title = plain(&w.title).replace('"', " ");
        let artist = w.artist.replace('"', " ");
        let various = is_various(&w.artist);
        let exact = match various {
            true => format!("{kind}:\"{title}\""),
            false => format!("artist:\"{artist}\" {kind}:\"{title}\""),
        };
        let words = match various {
            true => title,
            false => format!("{artist} {title}"),
        };
        for q in [exact, words] {
            let path = format!("search/{kind}");
            let url = address("api.deezer.com", &path, &[("q", &q), ("limit", "12")]);
            let found = deezer(&self.client.json(&url)?.unwrap_or_default(), w)?;
            if !found.is_empty() {
                return Ok(found);
            }
        }
        Ok(Vec::new())
    }

    fn ask_itunes(&self, config: &Online, w: &Wanted) -> Result<Vec<Art>, String> {
        let title = plain(&w.title);
        let words = match is_various(&w.artist) {
            true => title,
            false => format!("{} {title}", w.artist),
        };
        let entity = if w.single { "song" } else { "album" };
        let pairs = [
            ("term", words.as_str()),
            ("media", "music"),
            ("entity", entity),
            ("limit", "12"),
            ("country", country(&config.language)),
        ];
        let url = address("itunes.apple.com", "search", &pairs);
        Ok(itunes(&self.client.json(&url)?.unwrap_or_default(), w))
    }

    fn ask_archive(&self, config: &Online, w: &Wanted) -> Result<Vec<Art>, String> {
        let mut out = Vec::new();
        // whether there is a front picture; its address always has the same form
        let mut add = |kind: &str, id: &str, title: &str, about: &str, sure: bool| {
            let base = format!("{}/{kind}/{id}", server("coverartarchive.org"));
            let list = self.client.json(&format!("{base}/"))?.unwrap_or_default();
            let mut images = list["images"].as_array().into_iter().flatten();
            if images.any(|i| i["front"] == true) {
                out.push(Art {
                    from: CoverSource::MusicBrainz,
                    title: title.to_owned(),
                    artist: about.to_owned(),
                    tracks: 0,
                    page: format!("https://musicbrainz.org/{kind}/{id}"),
                    picture: format!("{base}/front-1200"),
                    small: format!("{base}/front-250"),
                    score: if sure { 70 } else { 20 },
                    sure,
                });
            }
            Ok::<_, String>(())
        };
        if w.single {
            let recording = mb::quoted(&plain(&w.title));
            let artist = mb::quoted(&w.artist);
            let query = format!("recording:{recording} AND artist:{artist}");
            let pairs = [("query", query.as_str()), ("limit", "5")];
            let v = self.ask(config, "recording", &pairs)?;
            for (group, title, artist) in mb::groups_of_recordings(&v, GROUPS) {
                let sure = rate(w, &title, &artist, 0).1;
                add("release-group", &group, &title, &artist, sure)?;
            }
            return Ok(out);
        }
        if let Some(id) = w.release.as_deref().and_then(mb::id) {
            add("release", &id, &w.title, &w.artist, true)?;
        }
        let known = Known {
            title: w.title.clone(),
            artist: match is_various(&w.artist) {
                true => String::new(),
                false => w.artist.clone(),
            },
            release: w.release.clone(),
        };
        match self.choose_album(config, &known)? {
            Found::Hit(id) => {
                let sure = !known.artist.is_empty();
                add("release-group", &id, &w.title, &w.artist, sure)?;
            }
            Found::Choose(all) => {
                for c in all.iter().take(GROUPS) {
                    add("release-group", &c.id, &c.name, &c.about, false)?;
                }
            }
            Found::Nothing => {}
        }
        Ok(out)
    }

    fn from(&self, source: CoverSource, config: &Online, w: &Wanted) -> Result<Vec<Art>, String> {
        let mut found = match source {
            CoverSource::MusicBrainz => self.ask_archive(config, w)?,
            CoverSource::Deezer => self.ask_deezer(w)?,
            CoverSource::Itunes => self.ask_itunes(config, w)?,
        };
        for a in found
            .iter_mut()
            .filter(|a| a.from != CoverSource::MusicBrainz)
        {
            (a.score, a.sure) = rate(w, &a.title, &a.artist, a.tracks);
        }
        found.retain(|a| allowed(&a.picture) && allowed(&a.small));
        Ok(found)
    }

    fn cover_name(config: &Online, w: &Wanted) -> String {
        let release = w.release.as_deref().unwrap_or_default();
        let kind = if w.single { "track" } else { "album" };
        let from: Vec<&str> = config.covers.iter().map(|s| s.id()).collect();
        format!(
            "covers/{}/{}/{kind}/{}/{release}/{}",
            country(&config.language),
            from.join("+"),
            w.tracks,
            album_name(&w.artist, &w.title)
        )
    }

    /// All pictures that could fit, the best first.
    pub fn covers(&self, config: &Online, w: &Wanted) -> Result<Arts, String> {
        let name = Self::cover_name(config, w);
        if let Some((Found::Hit(arts), true)) = self.stored::<Arts>(&name, 0)? {
            return Ok(arts);
        }
        if w.title.trim().is_empty() {
            return Ok(Arts::default());
        }
        let results: Vec<_> = std::thread::scope(|s| {
            let ask = |source: &CoverSource| {
                let source = *source;
                s.spawn(move || self.from(source, config, w))
            };
            let all: Vec<_> = config.covers.iter().map(ask).collect();
            let crashed = |_| Err(t!("the search crashed").to_owned());
            all.into_iter()
                .map(|t| t.join().unwrap_or_else(crashed))
                .collect()
        });
        let mut out = Arts::default();
        for r in results {
            match r {
                Ok(all) => out.all.extend(all),
                Err(e) => out.trouble.push(e),
            }
        }
        out.all
            .sort_by_key(|a| std::cmp::Reverse((a.sure, a.score)));
        out.all.truncate(SHOWN);
        self.keep(&name, &Found::Hit(out.clone()), None)?;
        Ok(out)
    }

    /// One picture beyond doubt, from the first service that has it. The fast ones are
    /// asked first.
    pub fn sure_cover(&self, config: &Online, w: &Wanted) -> Result<Option<Vec<u8>>, String> {
        let mut trouble = None;
        let order = [
            CoverSource::Deezer,
            CoverSource::Itunes,
            CoverSource::MusicBrainz,
        ];
        for source in order.into_iter().filter(|s| config.covers.contains(s)) {
            let one = Online {
                covers: vec![source],
                ..config.clone()
            };
            let found = self.covers(&one, w)?;
            trouble = trouble.or(found.trouble.into_iter().next());
            for a in found.all.iter().filter(|a| a.sure).take(2) {
                match self.download(&a.picture) {
                    Ok(Some(data)) => return Ok(Some(data)),
                    Ok(None) => {}
                    Err(e) => trouble = trouble.or(Some(e)),
                }
            }
        }
        trouble.map_or(Ok(None), Err)
    }

    fn download(&self, url: &str) -> Result<Option<Vec<u8>>, String> {
        if !allowed(url) {
            return Err(t!("a picture from an unknown server").to_owned());
        }
        match self.client.get(url)? {
            Answer::Data(d) => Ok(groovelint_core::cover::check(&d).is_ok().then_some(d)),
            Answer::Missing => Ok(None),
        }
    }

    pub fn picture_of(&self, art: &Art) -> Result<Option<Vec<u8>>, String> {
        self.download(&art.picture)
    }

    /// The small one for the page; the browser itself asks nobody.
    pub fn small_picture(&self, art: &Art) -> Result<Option<Vec<u8>>, String> {
        let name = format!("picture/{}", art.small);
        if let Some(p) = self.picture(&name)? {
            return Ok(Some(p));
        }
        let data = self.download(&art.small)?;
        let small = data.and_then(|d| groovelint_core::cover::for_tags(&d, Some(250)).ok());
        self.keep::<()>(&name, &Found::Nothing, small.clone())?;
        Ok(small)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn how_well_it_fits() {
        let w = |artist: &str, title: &str, tracks: usize| Wanted {
            artist: artist.into(),
            title: title.into(),
            tracks,
            ..Wanted::default()
        };
        let aura = w("Avoure", "Aura", 10);
        assert!(rate(&aura, "Aura", "Avoure", 10).1);
        // another edition only with the same number of tracks
        assert!(rate(&aura, "AURA", "avoure", 12).1);
        assert!(!rate(&aura, "Aura (Deluxe)", "Avoure", 14).1);
        // the single of the same name
        assert!(!rate(&aura, "Aura", "Avoure", 1).1);
        assert!(rate(&aura, "Aura (Remastered)", "Avoure", 10).1);
        assert!(!rate(&aura, "Aura", "Somebody", 10).1);
        assert!(!rate(&aura, "Aurora", "Avoure", 10).1);
        assert!(rate(&aura, "Aura", "Avoure & Friend", 10).1);
        assert!(!rate(&aura, "Aura", "Avoure & Friend", 9).1);
        // short names are part of many others
        assert!(!rate(&w("U2", "War", 10), "War", "Lu2x", 10).1);
        // compilations: the title is not enough
        let mix = w("Various Artists", "Best of House", 20);
        assert!(!rate(&mix, "Best of House", "Various Artists", 19).1);
        assert!(rate(&mix, "Best of House", "Various Artists", 20).1);
        let song = Wanted {
            single: true,
            ..w("Avoure", "Sun (Original Mix)", 0)
        };
        assert!(rate(&song, "Sun", "Avoure", 0).1);
        let better = |a: (&str, &str), b: (&str, &str)| {
            rate(&aura, a.0, a.1, 0).0 > rate(&aura, b.0, b.1, 0).0
        };
        assert!(better(("Aura", "Avoure"), ("Aura", "X")));
        assert!(better(("Aura (Live)", "Avoure"), ("Else", "Avoure")));
    }

    #[test]
    fn plain_titles() {
        for (a, b) in [
            ("Aura (Deluxe Edition) [2011]", "Aura"),
            ("Aura - EP", "Aura"),
            ("Aura - Single", "Aura"),
            ("Größe EP", "Größe"),
            (
                "(What's the Story) Morning Glory?",
                "(What's the Story) Morning Glory?",
            ),
            ("EP", "EP"),
            ("ß", "ß"),
        ] {
            assert_eq!(plain(a), b);
        }
    }

    #[test]
    fn servers_and_strange_answers() {
        for url in [
            "https://cdn-images.dzcdn.net/images/cover/x/1000x1000.jpg",
            "https://is1-ssl.mzstatic.com/image/thumb/x/1200x1200bb.jpg",
            "https://coverartarchive.org/release/x/front-250",
        ] {
            assert!(allowed(url), "{url}");
        }
        for url in [
            "http://cdn-images.dzcdn.net/x",
            "https://dzcdn.net.example.com/x",
            "https://192.168.1.1/x",
            "file:///etc/passwd",
            "",
        ] {
            assert!(!allowed(url), "{url}");
        }
        let w = Wanted::default();
        for v in [
            json!(null),
            json!([1]),
            json!({"data": 5, "results": [{}, 7]}),
        ] {
            assert!(deezer(&v, &w).unwrap().is_empty());
            assert!(itunes(&v, &w).is_empty());
            assert!(mb::groups_of_recordings(&v, 3).is_empty());
        }
        let full = json!({"error": {"type": "Exception", "message": "Quota limit exceeded"}});
        assert!(deezer(&full, &w).unwrap_err().contains("Quota"));
        let empty =
            json!({"data": [{"title": "x", "cover_xl": "https://a/images/cover//1000.jpg"}]});
        assert!(deezer(&empty, &w).unwrap().is_empty());
    }
}
