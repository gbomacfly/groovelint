//! Asks AcoustID which recordings sound like a file.

use super::client::server;
use super::*;
use groovelint_core::sound;
use groovelint_core::t;
use serde_json::Value;
use std::path::Path;

/// Below this, it is rather something else.
const LEAST_SCORE: f64 = 0.6;
const MOST: usize = 12;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Recording {
    /// At MusicBrainz.
    pub id: String,
    /// 0 to 1.
    pub score: f64,
    /// How many people have said so.
    pub sources: u64,
    pub title: String,
    pub artist: String,
    pub artists: Vec<(String, String)>,
    pub groups: Vec<Group>,
}

/// An album on which it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub title: String,
    pub artist: String,
    /// No compilation, live album or the like.
    pub plain: bool,
}

/// Why there is no answer.
pub enum Trouble {
    /// Only this file.
    File(String),
    /// Nobody answers, or not to us.
    Service(String),
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

fn credit(v: &Value) -> (String, Vec<(String, String)>) {
    let mut name = String::new();
    let mut all = Vec::new();
    let count = list(v, "artists").count();
    for (i, a) in list(v, "artists").enumerate() {
        let one = text(a, "name");
        name += &one;
        if i + 1 < count {
            name += a["joinphrase"].as_str().unwrap_or(" & ");
        }
        all.push((one, text(a, "id")));
    }
    (name, all)
}

fn recordings(v: &Value) -> Vec<Recording> {
    let mut out: Vec<Recording> = Vec::new();
    for r in list(v, "results") {
        let score = r["score"].as_f64().unwrap_or(0.0);
        if score < LEAST_SCORE {
            continue;
        }
        for x in list(r, "recordings") {
            let title = text(x, "title");
            let Some(id) = musicbrainz::id(&text(x, "id")) else {
                continue;
            };
            // only a number, or twice
            if title.is_empty() || out.iter().any(|o| o.id == id) {
                continue;
            }
            let (artist, artists) = credit(x);
            let group = |g: &Value| Group {
                id: text(g, "id"),
                title: text(g, "title"),
                artist: credit(g).0,
                plain: list(g, "secondarytypes").count() == 0,
            };
            out.push(Recording {
                id,
                score,
                sources: x["sources"].as_u64().unwrap_or(1),
                title,
                artist,
                artists,
                groups: list(x, "releasegroups").map(group).collect(),
            });
        }
    }
    // a few wrong submissions are normal, so the number of people counts
    let near = |r: &Recording| (r.score * 10.0).round() as u64;
    out.sort_by_key(|r| std::cmp::Reverse((near(r), r.sources)));
    out.truncate(MOST);
    out
}

/// The albums on which most of the files are, the best first, with the number of files.
pub fn albums(files: &[Vec<Recording>]) -> Vec<(Group, usize)> {
    let mut count: Vec<(Group, usize)> = Vec::new();
    for all in files {
        let mut seen: Vec<&str> = Vec::new();
        for g in all.iter().flat_map(|r| &r.groups) {
            if seen.contains(&g.id.as_str()) {
                continue;
            }
            seen.push(&g.id);
            match count.iter_mut().find(|(o, _)| o.id == g.id) {
                Some((_, n)) => *n += 1,
                None => count.push((g.clone(), 1)),
            }
        }
    }
    count.sort_by_key(|(g, n)| std::cmp::Reverse((*n, g.plain)));
    count
}

impl Service {
    /// `known` in the cache: a file stays the same when its tags change.
    fn sound_name(uid: i64, duration_ms: i64) -> String {
        format!("sound/{uid}/{duration_ms}")
    }

    /// Only what has been asked before; `None`: never.
    pub fn heard(&self, uid: i64, duration_ms: i64) -> Option<Vec<Recording>> {
        let name = Self::sound_name(uid, duration_ms);
        match self.stored::<Vec<Recording>>(&name, 0).ok()?? {
            (Found::Hit(all), _) => Some(all),
            _ => Some(Vec::new()),
        }
    }

    pub fn listen(
        &self,
        config: &Online,
        path: &Path,
        uid: i64,
        duration_ms: i64,
    ) -> Result<Vec<Recording>, Trouble> {
        let print = sound::fingerprint(path).map_err(Trouble::File)?;
        let seconds = ((duration_ms + 500) / 1000).to_string();
        let form = [
            ("client", config.acoustid_key.as_str()),
            ("user", &config.acoustid_user),
            ("format", "json"),
            ("meta", "recordings releasegroups sources compress"),
            ("duration", &seconds),
            ("fingerprint", &print),
        ];
        let url = format!("{}/v2/lookup", server("api.acoustid.org"));
        let v = self.client.post(&url, &form).map_err(Trouble::Service)?;
        if v["status"] != "ok" {
            let why = match text(&v["error"], "message") {
                e if e.is_empty() => t!("no reason given").to_owned(),
                e => e,
            };
            // 3: invalid fingerprint, 8: invalid duration
            return Err(match v["error"]["code"].as_u64() {
                Some(3 | 8) => Trouble::File(t!("AcoustID: {}", why)),
                _ => Trouble::Service(t!("AcoustID: {}", why)),
            });
        }
        let all = recordings(&v);
        let found = match all.is_empty() {
            true => Found::Nothing,
            false => Found::Hit(all.clone()),
        };
        if uid != 0 {
            let name = Self::sound_name(uid, duration_ms);
            self.keep(&name, &found, None).map_err(Trouble::Service)?;
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const A: &str = "aaaaaaaa-0000-0000-0000-000000000001";
    const B: &str = "aaaaaaaa-0000-0000-0000-000000000002";

    #[test]
    fn answers() {
        let group = json!([{"id": "g1", "title": "Mix", "secondarytypes": ["Compilation"]}, {"id": "g2", "title": "Aura"}]);
        let v = json!({"status": "ok", "results": [
            {"score": 0.3, "recordings": [{"id": A, "title": "Too weak"}]},
            {"score": 0.95, "recordings": [
                {"id": A, "title": "Wrong", "sources": 1},
                {"id": "x", "title": "No ID"},
                {"id": B},
                {"id": B, "title": "Right", "sources": 40, "releasegroups": group,
                    "artists": [{"id": "1", "name": "Ann", "joinphrase": " feat. "}, {"id": "2", "name": "Bob"}]},
            ]},
            {"score": 1.0}, 7]});
        let all = recordings(&v);
        assert_eq!(all.len(), 2);
        assert_eq!(
            (&*all[0].title, &*all[0].artist),
            ("Right", "Ann feat. Bob")
        );
        for v in [
            json!(null),
            json!([]),
            json!({"results": 5}),
            json!({"results": [{"score": 1, "recordings": [[]]}]}),
        ] {
            assert!(recordings(&v).is_empty());
        }
        // most files first, then no compilation
        let best = albums(&[all.clone(), all, Vec::new()]);
        assert_eq!((&*best[0].0.id, best[0].1), ("g2", 2));
    }
}
