//! Small pictures for the lists of the file browser.

use super::*;
use groovelint_core::album::disc_folder;
use groovelint_core::cover::thumbnail;
use groovelint_core::Stamp;
use std::collections::HashMap;

/// Twice the size on the page, for sharp screens.
const SIDE: u32 = 80;
/// The same for cards.
const LARGE: u32 = 320;
/// About 3 KB each, the large ones 20.
const KEPT: usize = 4_000;
/// Decoding large pictures needs memory.
static DECODING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

/// Finished pictures by file; `None` if there is nothing usable in it.
#[derive(Default)]
pub struct Thumbs(HashMap<(PathBuf, bool, u32), (Stamp, Option<Bytes>)>);

/// A file, a folder or an album.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ThumbQuery {
    lib: i64,
    path: Option<String>,
    folder: Option<String>,
    album: Option<String>,
    large: Option<String>,
}

/// The picture for a file: its own, or the cover of its folder. `true`: embedded.
pub(super) fn picture_of_file(db: &Db, lib: i64, path: &Path) -> Result<Option<(PathBuf, bool)>> {
    let Some(file) = db.file(lib, path)? else {
        return Ok(None);
    };
    if file.track.is_ok_and(|t| t.embedded_pictures > 0) {
        return Ok(Some((file.path, true)));
    }
    let Some(folder) = path.parent() else {
        return Ok(None);
    };
    let mut cover = db.cover_in(lib, folder)?;
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    if let (None, Some(above), Some(_)) = (&cover, folder.parent(), disc_folder(&name)) {
        cover = db.cover_in(lib, above)?;
    }
    Ok(cover.map(|c| (c, false)))
}

/// Only leads to files the scan has found.
fn source(app: &App, q: &ThumbQuery) -> Result<Option<(PathBuf, bool)>> {
    let db = lock(&app.db);
    let (lib, found) = match (&q.path, &q.folder, &q.album) {
        (Some(path), ..) => (q.lib, picture_of_file(&db, q.lib, Path::new(path))?),
        (_, Some(folder), _) => (q.lib, db.picture_for(q.lib, Path::new(folder))?),
        (.., Some(album)) => match db.file_of_album(album)? {
            Some((lib, path)) => (lib, picture_of_file(&db, lib, &path)?),
            None => return Ok(None),
        },
        _ => return Ok(None),
    };
    let library = app.libraries.iter().find(|l| l.id == lib);
    Ok(library.and_then(|l| found.map(|(p, embedded)| (l.path.join(p), embedded))))
}

fn picture(app: &App, path: PathBuf, embedded: bool, side: u32) -> Option<Bytes> {
    let stamp = Stamp::of(&path).ok()?;
    let key = (path, embedded, side);
    if let Some((known, data)) = lock(&app.thumbs).0.get(&key) {
        if *known == stamp {
            return data.clone();
        }
    }
    let small = covers::picture_of(&key.0, embedded).and_then(|d| thumbnail(&d, side).ok());
    let small = small.map(Bytes::from);
    let mut thumbs = lock(&app.thumbs);
    if thumbs.0.len() >= KEPT {
        thumbs.0.clear();
    }
    thumbs.0.insert(key, (stamp, small.clone()));
    small
}

pub(super) async fn show(State(app): State<Arc<App>>, Query(q): Query<ThumbQuery>) -> Reply {
    let _turn = DECODING.acquire().await;
    let data = blocking(move || {
        let side = if q.large.is_some() { LARGE } else { SIDE };
        let found = source(&app, &q)?;
        Ok(found.and_then(|(path, embedded)| picture(&app, path, embedded, side)))
    });
    let (kind, data) = match data.await? {
        Some(d) => ("image/jpeg", d),
        None => ("image/svg+xml", Bytes::from_static(NONE)),
    };
    // long enough for scrolling and going back, short enough for a new cover
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "private, max-age=20"),
    ];
    Ok((headers, data).into_response())
}

/// A quiet note instead of a broken picture.
const NONE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><rect width="40" height="40" fill="#8883"/><path d="M16 28V13l11-2v14" fill="none" stroke="#8888" stroke-width="2"/><circle cx="13.5" cy="28" r="2.8" fill="#8888"/><circle cx="24.5" cy="25" r="2.8" fill="#8888"/></svg>"##;
