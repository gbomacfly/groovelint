//! What there is in the library, to tick it instead of typing it.

use super::*;
use groovelint_core::db::{Db, File, Group};
use std::collections::HashMap;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Of {
    kind: String,
}

/// How many files have what `of` finds in them.
fn counted(app: &App, db: &Db, of: impl Fn(&File) -> Option<String>) -> Result<Counts> {
    let mut out = Counts::new();
    for l in &app.libraries {
        for f in db.files(l.id)? {
            if let Some(v) = of(&f) {
                *out.entry(v).or_default() += 1;
            }
        }
    }
    Ok(out)
}

type Counts = HashMap<String, usize>;

/// Value, name and the number of files, if that is known.
type Entry = (String, String, Option<usize>);

fn entries(app: &App, kind: &str) -> Result<Option<Vec<Entry>>> {
    let db = || lock(&app.db);
    let counts = match kind {
        "genre" => db().values(Group::Genre)?,
        "artist" => db().values(Group::Artist)?,
        "album_artist" => db().values(Group::AlbumArtist)?,
        "album" => db().values(Group::Album)?,
        "year" => {
            let mut years = db().values(Group::Year)?;
            years.retain(|y, _| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()));
            years
        }
        "file_type" => counted(app, &db(), |f| {
            Some(f.path.extension()?.to_str()?.to_lowercase())
        })?,
        "key" => counted(app, &db(), |f| {
            let t = f.track.as_ref().ok()?;
            Some(t.initial_key.as_deref()?.trim().to_owned())
        })?,
        "smart" => {
            let view = app.fresh_view()?;
            let all = view.config.playlists.automatic.iter();
            let all = all.map(|a| (a.name.clone(), a.name.clone(), None));
            return Ok(Some(all.collect()));
        }
        "playlist" => {
            let all = playlists::choices(app).into_iter();
            return Ok(Some(all.map(|(id, name)| (id, name, None)).collect()));
        }
        _ => return Ok(None),
    };
    // a line cannot say what has a line break in it
    let good = |v: &str| !v.trim().is_empty() && !v.contains(['\n', '\r']);
    let mut out: Vec<Entry> = counts
        .into_iter()
        .filter(|(v, _)| good(v))
        .map(|(v, n)| (v.clone(), v, Some(n)))
        .collect();
    out.sort_by_cached_key(|(v, ..)| (v.to_lowercase(), v.clone()));
    if kind == "year" {
        out.reverse();
    }
    Ok(Some(out))
}

pub(super) async fn list(State(app): State<Arc<App>>, Query(q): Query<Of>) -> Reply {
    match blocking(move || entries(&app, &q.kind)).await? {
        Some(all) => json(&serde_json::to_value(all)?),
        None => Ok(StatusCode::NOT_FOUND.into_response()),
    }
}
