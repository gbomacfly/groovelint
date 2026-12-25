//! What there is of an artist, an album or a genre.

use crate::album::key;
use crate::db::{file, path, Db, File, Result, FILE_COLUMNS};
use crate::genre;

use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Artist,
    Album,
    Genre,
}

/// One artist, album or genre with a file whose picture can stand for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    /// Of an album; empty if there are several.
    pub artist: String,
    pub files: usize,
    pub library: i64,
    pub path: PathBuf,
}

/// An album as far as it is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owned {
    pub title: String,
    pub artist: String,
    pub year: String,
    pub files: usize,
    pub library: i64,
    pub path: PathBuf,
}

const ALBUM_ARTIST: &str = "coalesce(nullif(album_artist, ''), \
    iif(count(DISTINCT artist) = 1, max(artist), ''), '')";

impl Db {
    /// Everything of one kind that contains these words, by name.
    pub fn overview(&self, kind: Kind, search: &str) -> Result<Vec<Item>> {
        // with max(), SQLite takes the other columns from that very row
        let sql = match kind {
            // also who only has tracks on albums of others
            Kind::Artist => "SELECT name, '', count(*), library_id, path, max(picture) FROM (
                    SELECT album_artist AS name, library_id, path, embedded_pictures > 0 AS picture
                    FROM file
                    UNION ALL
                    SELECT artist, library_id, path, embedded_pictures > 0 FROM file
                    WHERE fold(ifnull(artist, '')) != fold(ifnull(album_artist, ''))
                ) WHERE name != '' GROUP BY fold(name)"
                .to_owned(),
            Kind::Album => format!(
                "SELECT album, {ALBUM_ARTIST}, count(*), library_id, path, max(embedded_pictures > 0)
                 FROM file WHERE album != '' GROUP BY fold(album), fold(ifnull(album_artist, ''))"
            ),
            Kind::Genre => "SELECT genre, '', count(*), library_id, path, max(embedded_pictures > 0)
                FROM file WHERE genre != '' GROUP BY genre"
                .to_owned(),
        };
        let mut q = self.conn.prepare(&sql)?;
        let rows = q.query_map([], |r| {
            Ok(Item {
                name: r.get(0)?,
                artist: r.get(1)?,
                files: r.get::<_, i64>(2)? as usize,
                library: r.get(3)?,
                path: path(r, 4)?,
            })
        })?;
        let mut all: Vec<Item> = rows.collect::<rusqlite::Result<_>>()?;
        if kind == Kind::Genre {
            all = single_genres(all);
        }
        let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
        all.retain(|i| {
            let text = format!("{}\n{}", i.name, i.artist).to_lowercase();
            words.iter().all(|w| text.contains(w))
        });
        all.sort_by_cached_key(|i| (i.name.to_lowercase(), i.artist.to_lowercase()));
        Ok(all)
    }

    fn files_where(&self, wanted: &str, values: &[&str]) -> Result<Vec<(i64, File)>> {
        let mut q = self.conn.prepare(&format!(
            "SELECT {FILE_COLUMNS}, library_id FROM file WHERE {wanted} ORDER BY library_id, path"
        ))?;
        let rows = q.query_map(rusqlite::params_from_iter(values), |r| {
            Ok((r.get("library_id")?, file(r)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn files_of_artist(&self, name: &str) -> Result<Vec<(i64, File)>> {
        let wanted = "fold(artist) = fold(?1) OR fold(album_artist) = fold(?1)";
        self.files_where(wanted, &[name])
    }

    /// With an artist, only if the album is by them or has a track of theirs.
    pub fn files_of_album(&self, title: &str, artist: &str) -> Result<Vec<(i64, File)>> {
        let mut files = self.files_where("fold(album) = fold(?1)", &[title])?;
        if artist.is_empty() {
            return Ok(files);
        }
        let wanted = key(artist);
        let own = |f: &File| f.track.as_ref().ok().and_then(|t| t.album_artist.clone());
        let by = |f: &File| f.track.as_ref().ok().and_then(|t| t.artist.clone());
        let same = |name: Option<String>| name.is_some_and(|n| key(&n) == wanted);
        if files.iter().any(|(_, f)| same(own(f))) {
            files.retain(|(_, f)| own(f).is_none() || same(own(f)));
        } else if files.iter().any(|(_, f)| same(by(f))) {
            // the whole album, not only the tracks of this artist
            let folders: Vec<(i64, PathBuf)> = files
                .iter()
                .filter(|(_, f)| same(by(f)))
                .map(|(l, f)| (*l, f.path.parent().unwrap_or(&f.path).to_path_buf()))
                .collect();
            files.retain(|(l, f)| folders.iter().any(|(m, d)| l == m && f.path.starts_with(d)));
        } else {
            files.clear();
        }
        Ok(files)
    }

    pub fn files_of_genre(&self, name: &str) -> Result<Vec<(i64, File)>> {
        self.files_where("has_value(genre, ?1)", &[name])
    }
}

/// Files can have several genres, which the database keeps as one text.
fn single_genres(all: Vec<Item>) -> Vec<Item> {
    let mut out: BTreeMap<String, Item> = BTreeMap::new();
    for item in all {
        for name in genre::split(Some(&item.name)) {
            let known = out.entry(name.to_owned()).or_insert_with(|| Item {
                name: name.to_owned(),
                files: 0,
                ..item.clone()
            });
            known.files += item.files;
        }
    }
    out.into_values().collect()
}

/// The albums of these files, the newest first, and the tracks without an album.
pub fn albums(files: &[(i64, File)]) -> (Vec<Owned>, Vec<&(i64, File)>) {
    let mut out: BTreeMap<(String, String), Owned> = BTreeMap::new();
    let mut single = Vec::new();
    for entry in files {
        let (library, f) = entry;
        let Ok(t) = &f.track else { continue };
        let Some(title) = t.album.as_deref().filter(|a| !a.trim().is_empty()) else {
            single.push(entry);
            continue;
        };
        let artist = t.album_artist.clone().unwrap_or_default();
        let year = t.date.as_deref().and_then(|d| d.get(..4)).unwrap_or("");
        let id = (key(title), key(&artist));
        let album = out.entry(id).or_insert_with(|| Owned {
            title: title.to_owned(),
            artist,
            year: year.to_owned(),
            files: 0,
            library: *library,
            path: f.path.clone(),
        });
        album.files += f.sheet.as_ref().map_or(1, |s| s.tracks);
        if album.year.is_empty() || (!year.is_empty() && *year < *album.year) {
            year.clone_into(&mut album.year);
        }
    }
    let mut out: Vec<Owned> = out.into_values().collect();
    out.sort_by(|a, b| b.year.cmp(&a.year).then_with(|| a.title.cmp(&b.title)));
    (out, single)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;

    #[test]
    fn albums_of_files() {
        let new = |path: &str, album: &str, date: &str| {
            let track = Track {
                album: (!album.is_empty()).then(|| album.to_owned()),
                date: Some(date.to_owned()),
                ..Track::default()
            };
            let path = path.into();
            (
                1,
                File {
                    size: 0,
                    added: 0,
                    uid: 0,
                    sheet: None,
                    path,
                    track: Ok(track),
                },
            )
        };
        let files = [
            new("a/1", "Aura", "2021-05"),
            new("a/2", "AURA", "2020"),
            new("b/1", "Other", "2024"),
            new("c", "", "1999"),
        ];
        let (albums, single) = albums(&files);
        let line = |a: &Owned| format!("{} {} {}", a.title, a.year, a.files);
        let lines: Vec<String> = albums.iter().map(line).collect();
        assert_eq!(lines, ["Other 2024 1", "Aura 2020 2"]);
        assert_eq!(single.len(), 1);
    }
}
