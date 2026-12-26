//! Finds the releases that an album could be. The comparison itself happens in the core.

use super::musicbrainz::{self as mb, Hit};
use super::*;
use groovelint_core::matching::{alike, is_various, Release, Script};

/// Editions that are compared, and how many of the same album.
const MOST: usize = 6;
const OF_ONE_ALBUM: usize = 3;
/// Without anybody watching, a second per question adds up.
const MOST_IN_BACKGROUND: usize = 3;

/// Transliterations that are tried.
const MOST_VERSIONS: usize = 2;

/// What to look for.
#[derive(Debug, Clone, Default)]
pub struct Sought {
    pub artist: String,
    pub title: String,
    /// Of the whole album; 0: unknown.
    pub tracks: usize,
    /// It has at least this many.
    pub least: usize,
    pub year: String,
    /// From the tags, or an address that somebody pasted.
    pub release: Option<String>,
    /// Albums that the sound points to.
    pub groups: Vec<String>,
}

impl Service {
    /// An edition with all its tracks, and if it is in another script than that of the
    /// user, with the titles that he can read.
    pub fn release(&self, config: &Online, id: &str) -> Result<Option<Release>, String> {
        let Some(mut release) = self.plain_release(config, id)? else {
            return Ok(None);
        };
        let script = Script::of_language(&config.language);
        if release.is_foreign(script) {
            for id in release.versions.clone().iter().take(MOST_VERSIONS) {
                // without it, there is still the release itself
                let other = self.plain_release(config, id).ok().flatten();
                let other = other.filter(|o| !o.is_foreign(script));
                if other.is_some_and(|o| release.add_titles(&o)) {
                    break;
                }
            }
        }
        Ok(Some(release))
    }

    fn plain_release(&self, config: &Online, id: &str) -> Result<Option<Release>, String> {
        let Some(id) = mb::id(id) else {
            return Ok(None);
        };
        let found = self.answer(&format!("release/2/{id}"), 0, || {
            let inc = "recordings artist-credits labels release-groups aliases release-rels";
            let v = self.ask(config, &format!("release/{id}"), &[("inc", inc)])?;
            let release = mb::release(&v);
            Ok(match release.id.is_empty() || release.tracks() == 0 {
                true => (Found::Nothing, None),
                false => (Found::Hit(release), None),
            })
        })?;
        Ok(match found {
            Found::Hit(r) => Some(r),
            _ => None,
        })
    }

    /// Editions of an album by the address of the album.
    fn editions(&self, config: &Online, group: &str) -> Result<Vec<Hit>, String> {
        let pairs = [
            ("release-group", group),
            ("inc", "media artist-credits release-groups"),
            ("limit", "50"),
        ];
        Ok(mb::hits(&self.ask(config, "release", &pairs)?))
    }

    fn hits(&self, config: &Online, s: &Sought) -> Result<Vec<Hit>, String> {
        let name = format!("match/{}", album_name(&s.artist, &s.title));
        let found = self.answer(&name, 0, || {
            let title = s.title.trim();
            let short = title.split([',', '(', '[']).next().unwrap_or(title).trim();
            let by = match s.artist.trim() {
                a if a.is_empty() || is_various(a) => String::new(),
                a => format!(" AND artist:{}", mb::quoted(a)),
            };
            let mut queries = vec![format!("release:{}{by}", mb::quoted(title))];
            if short != title && !short.is_empty() {
                queries.push(format!("release:{}{by}", mb::quoted(short)));
            }
            // the artist may be written in another way
            if !by.is_empty() {
                queries.push(format!("release:{}", mb::quoted(title)));
            }
            for query in queries {
                let v = self.ask(config, "release", &[("query", &query), ("limit", "50")])?;
                let all = mb::hits(&v);
                if !all.is_empty() {
                    return Ok((Found::Hit(all), None));
                }
            }
            Ok((Found::Nothing, None))
        })?;
        Ok(match found {
            Found::Hit(all) => all,
            _ => Vec::new(),
        })
    }

    /// The most promising releases with their tracks, and whether there are more editions
    /// of the first one that look the same.
    pub fn releases(
        &self,
        config: &Online,
        s: &Sought,
        rejected: &[String],
        background: bool,
    ) -> Result<Vec<Release>, String> {
        let wrong = |id: &str| rejected.iter().any(|r| r == id);
        let mut out: Vec<Release> = Vec::new();
        let mut hits = Vec::new();
        if let Some(id) = &s.release {
            match self
                .release(config, id)?
                .filter(|r| !wrong(&r.id) && !wrong(&r.group))
            {
                Some(r) => out.push(r),
                // the address of an album
                None => {
                    if let Some(id) = mb::id(id) {
                        hits = self.editions(config, &id)?;
                    }
                }
            }
            if background && !out.is_empty() {
                return Ok(out);
            }
        }
        if hits.is_empty() && !s.title.trim().is_empty() {
            hits = self.hits(config, s)?;
        }
        for group in s.groups.iter().filter(|g| !wrong(g)) {
            let found = self.answer(&format!("match/group/{group}"), 0, || {
                Ok((Found::Hit(self.editions(config, group)?), None))
            })?;
            if let Found::Hit(all) = found {
                hits.extend(all);
            }
        }
        hits.retain(|h| !wrong(&h.id) && !wrong(&h.group));
        hits.sort_by_cached_key(|h| {
            let points = |a: f64| (a * 20.0) as u32;
            let mut n = points(alike(&h.title, &s.title));
            if s.groups.contains(&h.group) {
                n += 40;
            }
            if !s.artist.is_empty() && !is_various(&s.artist) {
                n += points(alike(&h.artist, &s.artist));
            }
            // an album with a gap is not the single with fewer tracks
            let size = match h.tracks {
                n if s.tracks > 0 && n == s.tracks => 10,
                n if n >= s.least => 5,
                _ => 0,
            };
            let year = !s.year.is_empty() && h.date.starts_with(&s.year);
            let date = if h.date.is_empty() {
                "9999".to_owned()
            } else {
                h.date.clone()
            };
            std::cmp::Reverse((n + size, year, h.official, std::cmp::Reverse(date)))
        });
        // room for another album that could be meant
        let (most, of_one) = match background {
            true => (MOST_IN_BACKGROUND, MOST_IN_BACKGROUND - 1),
            false => (MOST, OF_ONE_ALBUM),
        };
        for h in hits {
            let same = out.iter().filter(|r| r.group == h.group).count();
            if out.len() >= most || same >= of_one || out.iter().any(|r| r.id == h.id) {
                continue;
            }
            out.extend(self.release(config, &h.id)?);
        }
        Ok(out)
    }
}
