//! Packs pages for slow connections: long lists get about ten times smaller.

use super::*;
use axum::body::{to_bytes, Body};
use flate2::{write::GzEncoder, Compression};

/// Smaller answers fit into one packet anyway.
const LEAST: usize = 1400;

fn is_text(headers: &HeaderMap) -> bool {
    let kind = headers.get(header::CONTENT_TYPE);
    let kind = kind.and_then(|v| v.to_str().ok()).unwrap_or_default();
    let kinds = [
        "text/html",
        "text/css",
        "text/javascript",
        "application/json",
        "image/svg+xml",
    ];
    kinds.iter().any(|k| kind.starts_with(k))
}

pub(super) async fn pack(request: Request, next: Next) -> Response {
    let wanted = request.headers().get(header::ACCEPT_ENCODING);
    let wanted = wanted.and_then(|v| v.to_str().ok()).unwrap_or_default();
    let wanted = wanted
        .split(',')
        .any(|e| e.trim() == "gzip" || e.trim().starts_with("gzip;q=1"));
    let response = next.run(request).await;
    // downloads and music are sent piece by piece
    let whole = !response.headers().contains_key(header::CONTENT_DISPOSITION);
    if !whole
        || !is_text(response.headers())
        || response.headers().contains_key(header::CONTENT_ENCODING)
    {
        return response;
    }
    let (mut head, body) = response.into_parts();
    head.headers
        .insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    if !wanted {
        return Response::from_parts(head, body);
    }
    let Ok(data) = to_bytes(body, usize::MAX).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if data.len() < LEAST {
        return Response::from_parts(head, Body::from(data));
    }
    let plain = data.clone();
    let packed = tokio::task::spawn_blocking(move || {
        let mut out = GzEncoder::new(Vec::with_capacity(plain.len() / 4), Compression::fast());
        out.write_all(&plain).and_then(|()| out.finish())
    });
    match packed.await {
        Ok(Ok(packed)) => {
            head.headers.remove(header::CONTENT_LENGTH);
            head.headers
                .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
            Response::from_parts(head, Body::from(packed))
        }
        _ => Response::from_parts(head, Body::from(data)),
    }
}
