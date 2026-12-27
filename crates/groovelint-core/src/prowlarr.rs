//! Prowlarr searches many indexers at once. Here is what groovelint asks it for, and which of
//! the results it takes.

use crate::t;
use serde::{Deserialize, Serialize};

/// Audio, with everything below it.
const AUDIO: u32 = 3000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Prefer {
    #[default]
    Any,
    Flac,
    Mp3,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Prowlarr {
    /// Empty: not used.
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// Address for the browser, if it is another one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub page: String,
    /// ID of the download client in Prowlarr; 0: Prowlarr decides.
    pub client: i64,
    pub prefer: Prefer,
    /// Results that are larger are not taken; 0: no limit.
    pub max_mb: u32,
    pub categories: Vec<u32>,
}

impl Default for Prowlarr {
    fn default() -> Self {
        Self {
            url: String::new(),
            key: String::new(),
            page: String::new(),
            client: 0,
            prefer: Prefer::Any,
            max_mb: 2000,
            categories: vec![AUDIO],
        }
    }
}

/// What is missing: a track, or a whole album if there is no title.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wish {
    pub artist: String,
    pub title: String,
    pub album: String,
}

/// A result of a search.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Release {
    pub guid: String,
    pub indexer_id: i64,
    pub indexer: String,
    pub title: String,
    pub size: u64,
    /// Only torrents have them.
    pub seeders: Option<u32>,
    pub protocol: String,
}

impl Prowlarr {
    pub fn on(&self) -> bool {
        !self.url.is_empty()
    }

    pub fn check(&self) -> Result<(), String> {
        for url in [&self.url, &self.page] {
            if !url.is_empty() && !crate::notify::is_web(url) {
                return Err(t!("the address has to begin with https:// or http://").to_owned());
            }
        }
        if self.key.chars().any(char::is_control) {
            return Err(t!("the key or password has characters that cannot be right").to_owned());
        }
        Ok(())
    }

    /// The page of Prowlarr that searches for this at once.
    pub fn search_page(&self, words: &str) -> String {
        let base = if self.page.is_empty() {
            &self.url
        } else {
            &self.page
        };
        let categories: Vec<String> = self.categories.iter().map(u32::to_string).collect();
        let query = form_urlencoded::Serializer::new(String::new())
            .append_pair("query", words)
            .append_pair("type", "search")
            .append_pair("categories", &categories.join(","))
            .finish();
        format!("{}/search?{query}", base.trim_end_matches('/'))
    }

    /// The best result that is surely the right thing. A search finds a lot that only sounds
    /// like it, and nobody looks at it before the download.
    pub fn choose<'a>(&self, all: &'a [Release], artist: &str, name: &str) -> Option<&'a Release> {
        let wanted = spaced(&format!("{artist} {name}"));
        let fits = |r: &&Release| {
            let title = spaced(&r.title);
            let other =
                |w: &&str| title.contains(&format!(" {w} ")) && !wanted.contains(&format!(" {w} "));
            !r.guid.is_empty()
                && r.size > 0
                && (self.max_mb == 0 || r.size <= u64::from(self.max_mb) << 20)
                && !(r.protocol == "torrent" && r.seeders.unwrap_or(0) == 0)
                && title.contains(&spaced(name))
                && names(&title, artist)
                && !OTHERS.iter().any(other)
        };
        let format = |r: &Release| {
            let title = spaced(&r.title);
            match self.prefer {
                Prefer::Any => true,
                Prefer::Flac => title.contains(" flac "),
                Prefer::Mp3 => title.contains(" mp3 ") || title.contains(" 320 "),
            }
        };
        // enough is enough: beyond that, the smaller one wins, as it has less that nobody wants
        let sources = |r: &Release| r.seeders.map_or(10, |n| n.min(10));
        all.iter()
            .filter(fits)
            .max_by_key(|r| (format(r), sources(r), std::cmp::Reverse(r.size)))
    }
}

/// Somebody else's version, or far more than was wanted.
const OTHERS: [&str; 8] = [
    "karaoke",
    "tribute",
    "cover",
    "covers",
    "instrumental",
    "discography",
    "diskographie",
    "anthology",
];

impl Wish {
    /// Words to search for, the most exact ones first, and the name that a result must have.
    pub fn searches(&self) -> Vec<(String, &str)> {
        let names = [self.title.as_str(), self.album.as_str()];
        let names = names.into_iter().filter(|n| !n.trim().is_empty());
        names
            .map(|n| (format!("{} {n}", self.artist).trim().to_owned(), n))
            .collect()
    }

    pub fn check(&self) -> Result<(), String> {
        let long = [&self.artist, &self.title, &self.album]
            .iter()
            .any(|t| t.len() > 500);
        // "Intro" alone would find anything
        if long || self.artist.trim().is_empty() || self.searches().is_empty() {
            return Err(t!("artist and title are needed for a search").to_owned());
        }
        Ok(())
    }
}

/// " ac dc live 1992 ": only letters and digits, with a space around each word.
fn spaced(text: &str) -> String {
    let plain = deunicode::deunicode(text).to_lowercase();
    let words: Vec<&str> = plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    format!(" {} ", words.join(" "))
}

/// "AC/DC" is also "ACDC". Short names have to be words of their own.
fn names(title: &str, artist: &str) -> bool {
    let artist = spaced(artist);
    let joined = |t: &str| t.replace(' ', "");
    let short = joined(&artist);
    title.contains(&artist)
        || title.contains(&format!(" {short} "))
        || (short.len() > 7 && joined(title).contains(&short))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(title: &str, mb: u64, seeders: Option<u32>) -> Release {
        Release {
            guid: title.into(),
            title: title.into(),
            size: mb << 20,
            seeders,
            protocol: if seeders.is_some() {
                "torrent"
            } else {
                "usenet"
            }
            .into(),
            ..Release::default()
        }
    }

    fn chosen(p: &Prowlarr, all: &[Release], artist: &str, name: &str) -> String {
        let r = p.choose(all, artist, name);
        r.map(|r| r.title.clone()).unwrap_or_default()
    }

    #[test]
    fn only_what_is_meant() {
        let p = Prowlarr::default();
        let all = [
            release("Somebody - Heatseeker", 9, None),
            release("AC-DC - Heatseeker (Karaoke)", 9, None),
            release("ACDC.Discography.Heatseeker.FLAC", 900, None),
            release("AC/DC - Heatseeker", 0, None),
            release("AC/DC - Heatseeker dead", 9, Some(0)),
            release("AC/DC - Heatseeker huge", 9000, None),
            release("AC/DC - Heatseekers", 9, None),
        ];
        assert_eq!(chosen(&p, &all, "AC/DC", "Heatseeker"), "");
        let good = [
            release("ACDC-Heatseeker-Single-1988-MP3", 20, None),
            release("AC DC Heatseeker FLAC", 90, Some(3)),
        ];
        assert_eq!(chosen(&p, &good, "AC/DC", "Heatseeker"), good[0].title);
        let flac = Prowlarr {
            prefer: Prefer::Flac,
            ..Prowlarr::default()
        };
        assert_eq!(chosen(&flac, &good, "AC/DC", "Heatseeker"), good[1].title);
        // a word of the name itself is no reason to leave it out
        let own = [release("Weezer - The Covers Album", 9, None)];
        assert_eq!(chosen(&p, &own, "Weezer", "The Covers Album"), own[0].title);
        // "U2" is no part of "U2be"
        let short = [release("U2be - One", 9, None)];
        assert_eq!(chosen(&p, &short, "U2", "One"), "");
        let accents = [release("Bjork - Joga", 9, None)];
        assert_eq!(chosen(&p, &accents, "Björk", "Jóga"), "Bjork - Joga");
    }

    #[test]
    fn searches() {
        let mut w = Wish {
            artist: "Ann".into(),
            title: "Song".into(),
            album: "Aura".into(),
        };
        let all: Vec<String> = w.searches().into_iter().map(|s| s.0).collect();
        assert_eq!(all, ["Ann Song", "Ann Aura"]);
        assert!(w.check().is_ok());
        w.artist.clear();
        assert!(w.check().is_err());
        let p = Prowlarr {
            url: "http://prowlarr:9696/".into(),
            ..Prowlarr::default()
        };
        assert_eq!(
            p.search_page("AC/DC Live"),
            "http://prowlarr:9696/search?query=AC%2FDC+Live&type=search&categories=3000"
        );
        let bad = Prowlarr {
            page: "javascript:x".into(),
            ..p
        };
        assert!(bad.check().is_err());
    }
}
