//! Sends music files to the player in the browser, a part at a time.

use super::*;
use axum::body::Body;
use std::io::SeekFrom;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

/// Read at once from the disk.
const BUFFER: usize = 64 << 10;

#[derive(Deserialize)]
pub struct ListenQuery {
    lib: i64,
    path: String,
}

fn kind(path: &Path) -> &'static str {
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    match ending.to_lowercase().as_str() {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "m4a" | "m4b" => "audio/mp4",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "aac" => "audio/aac",
        "aif" | "aiff" => "audio/aiff",
        "wv" => "audio/x-wavpack",
        "ape" => "audio/x-ape",
        "mpc" => "audio/x-musepack",
        _ => "application/octet-stream",
    }
}

/// First byte and length. `None`: the whole file; `Some(None)`: outside of it.
fn part(range: &str, size: u64) -> Option<Option<(u64, u64)>> {
    let (from, to) = range.strip_prefix("bytes=")?.split_once('-')?;
    let (from, to) = match (from.trim(), to.trim()) {
        ("", "") => return None,
        ("", last) => (size.saturating_sub(last.parse().ok()?), size.checked_sub(1)),
        (from, "") => (from.parse().ok()?, size.checked_sub(1)),
        // several parts at once have a comma here, which is no number
        (from, to) => {
            let (from, to): (u64, u64) = (from.parse().ok()?, to.parse().ok()?);
            if to < from {
                return None;
            }
            (from, size.checked_sub(1).map(|last| last.min(to)))
        }
    };
    let last = to.filter(|last| from <= *last);
    Some(last.map(|last| (from, last - from + 1)))
}

/// Only leads to files the scan has found.
pub(super) async fn listen(
    State(app): State<Arc<App>>,
    Query(q): Query<ListenQuery>,
    headers: HeaderMap,
) -> Reply {
    let path = PathBuf::from(q.path);
    let ending = kind(&path);
    let found = blocking(move || {
        let known = lock(&app.db).file(q.lib, &path)?.is_some();
        let library = app.libraries.iter().find(|l| l.id == q.lib);
        Ok(library.filter(|_| known).map(|l| l.path.join(&path)))
    });
    let Some(path) = found.await? else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let Ok(mut file) = tokio::fs::File::open(&path).await else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let about = file.metadata().await?;
    let size = about.len();
    let changed = about.modified().ok();
    let changed = changed.and_then(|m| m.duration_since(UNIX_EPOCH).ok());
    let version = format!("\"{size:x}-{:x}\"", changed.unwrap_or_default().as_nanos());
    let get = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
    // after a change of the tags, the rest of the file is somewhere else
    let same = get(header::IF_RANGE).is_none_or(|v| v == version);
    let wanted = get(header::RANGE).filter(|_| same);
    let mut answer = Response::builder()
        .header(header::CONTENT_TYPE, ending)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, version)
        .header(header::CACHE_CONTROL, "private, no-cache");
    let (from, length) = match wanted.and_then(|r| part(r, size)) {
        None => (0, size),
        Some(Some((from, length))) => {
            let place = format!("bytes {from}-{}/{size}", from + length - 1);
            answer = answer
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, place);
            (from, length)
        }
        Some(None) => {
            let answer = answer
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{size}"));
            return Ok(answer.body(Body::empty())?);
        }
    };
    file.seek(SeekFrom::Start(from)).await?;
    let stream = ReaderStream::with_capacity(file.take(length), BUFFER);
    let answer = answer.header(header::CONTENT_LENGTH, length);
    Ok(answer.body(Body::from_stream(stream))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts() {
        for (range, wanted) in [
            ("bytes=0-", Some(Some((0, 100)))),
            ("bytes=0-0", Some(Some((0, 1)))),
            ("bytes=90-200", Some(Some((90, 10)))),
            ("bytes=-5", Some(Some((95, 5)))),
            ("bytes=-500", Some(Some((0, 100)))),
            ("bytes=100-", Some(None)),
            ("bytes=5-4", None),
            ("bytes=0-1,5-6", None),
            ("bytes=-", None),
            ("lines=1-2", None),
        ] {
            assert_eq!(part(range, 100), wanted, "{range}");
        }
        assert_eq!(part("bytes=0-", 0), Some(None));
    }
}
