//! Under a path of another website, such as `https://example.org/groovelint`.
//!
//! Inside, all addresses start with `/`. Here is the only place that knows better: it
//! takes the path from what comes in and adds it to what goes out.

use super::*;
use axum::body::{to_bytes, Body};
use axum::http::uri::PathAndQuery;

/// Attributes with addresses. A quotation mark in a text is always escaped, so none
/// of these can come from a tag or a file name.
const ATTRIBUTES: [&str; 5] = ["href", "src", "action", "formaction", "data-src"];

/// `/groovelint`, or empty; `None` if that is no path.
pub fn base(given: &str) -> Option<String> {
    let path = given.trim().trim_matches('/');
    if path.is_empty() {
        return Some(String::new());
    }
    let good = path.split('/').all(|part| {
        !part.is_empty()
            && !part.trim_matches('.').is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b))
    });
    good.then(|| format!("/{path}"))
}

/// The address inside. Many proxies take the path away themselves, so both work.
fn inside(uri: &Uri, base: &str) -> Option<Uri> {
    let all = uri.path_and_query()?.as_str();
    let rest = all.strip_prefix(base)?;
    let rest = match rest.as_bytes().first() {
        Some(b'/') => rest.to_owned(),
        None | Some(b'?') => format!("/{rest}"),
        _ => return None,
    };
    let mut parts = uri.clone().into_parts();
    parts.path_and_query = Some(PathAndQuery::try_from(rest).ok()?);
    Uri::from_parts(parts).ok()
}

/// From where a request comes; missing if that is the usual way.
#[derive(Clone, Default)]
pub(super) struct Place {
    /// The path in front of all addresses.
    pub base: String,
    /// From a page of Home Assistant, which has asked for a login already.
    pub home_assistant: bool,
}

/// Has to come before the routes.
pub(super) fn enter(app: &App, mut request: Request) -> Request {
    let from_there = home_assistant::path(app, &request);
    let place = Place {
        home_assistant: from_there.is_some(),
        base: from_there.unwrap_or_else(|| app.base.clone()),
    };
    if let Some(uri) = inside(request.uri(), &place.base) {
        *request.uri_mut() = uri;
    }
    if !place.home_assistant {
        // nobody else can say that
        request.headers_mut().remove(home_assistant::PATH);
    }
    request.extensions_mut().insert(place);
    request
}

fn html(text: &str, base: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    let mut rest = text;
    while let Some(i) = rest.find("=\"/") {
        let (before, after) = rest.split_at(i);
        out += before;
        out += "=\"";
        let name = before.rsplit(' ').next().unwrap_or_default();
        // "//" is another server
        if ATTRIBUTES.contains(&name) && !after[3..].starts_with('/') {
            out += base;
        }
        rest = &after[2..];
    }
    out + rest
}

pub(super) async fn leave(request: Request, next: Next) -> Response {
    let place = request.extensions().get::<Place>().cloned();
    let response = next.run(request).await;
    let base = &place.unwrap_or_default().base;
    if base.is_empty() {
        return response;
    }
    let (mut head, body) = response.into_parts();
    let local = |v: &HeaderValue| {
        let to = v.to_str().ok()?;
        (to.starts_with('/') && !to.starts_with("//")).then(|| format!("{base}{to}"))
    };
    if let Some(to) = head.headers.get(header::LOCATION).and_then(local) {
        if let Ok(to) = HeaderValue::from_str(&to) {
            head.headers.insert(header::LOCATION, to);
        }
    }
    // other programs under the same name should not get them
    let cookies: Vec<HeaderValue> = head
        .headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|c| {
            let c = c
                .to_str()
                .ok()?
                .replace("; Path=/;", &format!("; Path={base};"));
            HeaderValue::from_str(&c).ok()
        })
        .collect();
    head.headers.remove(header::SET_COOKIE);
    for c in cookies {
        head.headers.append(header::SET_COOKIE, c);
    }
    let kind = head.headers.get(header::CONTENT_TYPE);
    if !kind.is_some_and(|k| k.as_bytes().starts_with(b"text/html")) {
        return Response::from_parts(head, body);
    }
    let Ok(data) = to_bytes(body, usize::MAX).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    head.headers.remove(header::CONTENT_LENGTH);
    let text = html(&String::from_utf8_lossy(&data), base);
    Response::from_parts(head, Body::from(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        for (given, wanted) in [
            ("", Some("")),
            ("/", Some("")),
            ("groovelint", Some("/groovelint")),
            (" /a/b-c.d/ ", Some("/a/b-c.d")),
            ("/a//b", None),
            ("/../a", None),
            ("/a b", None),
            ("/a\"b", None),
            ("/a?b", None),
        ] {
            assert_eq!(base(given).as_deref(), wanted, "{given}");
        }
        let to = |s: &str| inside(&s.parse().unwrap(), "/g").map(|u| u.to_string());
        assert_eq!(to("/g/files?a=/g").as_deref(), Some("/files?a=/g"));
        assert_eq!(to("/g").as_deref(), Some("/"));
        assert_eq!(to("/g?q=1").as_deref(), Some("/?q=1"));
        assert_eq!(to("/genres"), None);
        assert_eq!(to("/files"), None);
    }

    #[test]
    fn only_addresses() {
        let page = "<a class=\"x\" href=\"/a?b=/c\">=\"/x</a><form action=\"/\"><input \
                    value=\"/music\" placeholder=\"/x\"><a href=\"//else\"><a href=\"https://x/\">\
                    <img src=\"/s\"><div data-src=\"/d\"><button formaction=\"/f\">";
        let wanted = "<a class=\"x\" href=\"/g/a?b=/c\">=\"/x</a><form action=\"/g/\"><input \
                      value=\"/music\" placeholder=\"/x\"><a href=\"//else\"><a href=\"https://x/\">\
                      <img src=\"/g/s\"><div data-src=\"/g/d\"><button formaction=\"/g/f\">";
        assert_eq!(html(page, "/g"), wanted);
    }
}
