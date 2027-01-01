//! Who may do what: requests from other websites, and the optional login.

use super::*;
use crate::login::{COOKIE, DAYS, GUEST_SECONDS};
use axum::http::Uri;
use base64::prelude::{Engine, BASE64_STANDARD};
use groovelint_core::t;

const POLICY: &str = "default-src 'none'; style-src 'self'; script-src 'self'; img-src 'self'; \
    media-src 'self'; connect-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

fn framed() -> HeaderValue {
    let text = POLICY.replace("frame-ancestors 'none'", "frame-ancestors 'self'");
    HeaderValue::from_str(&text).unwrap_or(HeaderValue::from_static(POLICY))
}

/// There need not be a login, so at least other websites must not be able to change
/// anything through the browser of a visitor.
pub(super) async fn protect(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let (method, uri) = (request.method().clone(), request.uri().clone());
    let place = request.extensions().get::<place::Place>();
    let in_frame = place.is_some_and(|p| p.home_assistant);
    let headers = request.headers();
    let same = same_origin(headers) || (in_frame && home_assistant::same_origin(headers));
    let refused = match method == Method::POST && !same {
        true => {
            let text = t!("request from another website");
            Some((StatusCode::FORBIDDEN, text).into_response())
        }
        false if in_frame => None,
        false => refused(&app, &method, &uri, request.headers().clone()).await,
    };
    let mut response = match refused {
        Some(r) => r,
        None => next.run(request).await,
    };
    if uri.path().starts_with(api::ROOT) {
        response = api::only_json(response).await;
    }
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "same-origin"),
        // no other website may embed pictures or music
        (
            header::HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    if in_frame {
        // it shows the pages in a frame
        headers.insert(header::CONTENT_SECURITY_POLICY, framed());
    }
    response
}

/// Without a password, a website could give its own name the address of this server and
/// would then be allowed everything. So only names count that nobody on the internet can have.
pub(super) fn trusted_host(headers: &HeaderMap, allowed: &[String]) -> bool {
    const PRIVATE: [&str; 9] = [
        ".local",
        ".lan",
        ".home",
        ".internal",
        ".intranet",
        ".localhost",
        ".home.arpa",
        ".test",
        ".fritz.box",
    ];
    let Some(host) = headers.get(header::HOST) else {
        // browsers always send it
        return true;
    };
    let Ok(host) = host.to_str() else {
        return false;
    };
    let name = host_name(host).trim_end_matches('.').to_ascii_lowercase();
    let address = name.trim_start_matches('[').trim_end_matches(']');
    address.parse::<std::net::IpAddr>().is_ok()
        || !name.contains('.')
        || PRIVATE.iter().any(|p| name.ends_with(p))
        || allowed
            .iter()
            .any(|a| a == "*" || a.eq_ignore_ascii_case(&name))
}

/// The answer if a login is needed first.
async fn refused(
    app: &Arc<App>,
    method: &Method,
    uri: &Uri,
    headers: HeaderMap,
) -> Option<Response> {
    let path = uri.path();
    let open = matches!(path, "/login" | "/login/oidc" | "/login/oidc/back" | "/health") || path.starts_with("/static/")
        // needs a key of its own
        || path.starts_with("/hook/")
        || path == "/mcp"
        // the same for everybody
        || path == "/api/v1/openapi.json";
    if open {
        return None;
    }
    if path.starts_with("/api/") {
        if let Some(key) = api::sent_key(&headers) {
            return api::refuse_key(app, method, path, key).await;
        }
    }
    if !app.login.needed() {
        if trusted_host(&headers, &app.hosts) {
            return None;
        }
        let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
        let page = html(ui::access::unknown_host(host_name(
            host.unwrap_or_default(),
        )));
        return Some((StatusCode::FORBIDDEN, page).into_response());
    }
    if session(&headers).is_some_and(|t| app.login.knows(t)) {
        return None;
    }
    if let Some(password) = basic(&headers) {
        if app.login.busy() {
            return Some(busy());
        }
        let app = app.clone();
        let right = tokio::task::spawn_blocking(move || app.login.is_right(&password));
        if right.await.unwrap_or(false) {
            return None;
        }
        return Some((StatusCode::UNAUTHORIZED, t!("wrong password")).into_response());
    }
    // scripts and programs cannot do anything with a login page
    let page = *method == Method::GET
        && headers
            .get("sec-fetch-dest")
            .is_none_or(|d| d == "document")
        && !path.starts_with("/api/");
    if !page {
        return Some((StatusCode::UNAUTHORIZED, t!("login needed")).into_response());
    }
    let next = uri.path_and_query().map_or("/", |p| p.as_str());
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("next", next)
        .finish();
    Some(Redirect::to(&format!("/login?{query}")).into_response())
}

fn busy() -> Response {
    let text = t!("too many attempts, try again in a few seconds");
    (StatusCode::TOO_MANY_REQUESTS, text).into_response()
}

pub(super) fn session(headers: &HeaderMap) -> Option<&str> {
    crate::look::cookie(headers, COOKIE)
}

/// For scripts: `curl -u any:password`.
fn basic(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let data = BASE64_STANDARD.decode(value.strip_prefix("Basic ")?).ok()?;
    let text = String::from_utf8(data).ok()?;
    text.split_once(':')
        .map(|(_, password)| password.to_owned())
}

/// Compares host names without ports: a reverse proxy may change the port.
pub(super) fn same_origin(headers: &HeaderMap) -> bool {
    let text = |name| {
        headers
            .get(name)
            .and_then(|v: &HeaderValue| v.to_str().ok())
    };
    let Some(origin) = text(header::ORIGIN) else {
        // browsers always send it with POST; without it, it is curl or the like
        return !headers.contains_key(header::ORIGIN);
    };
    let origin = origin.split_once("://").map(|(_, host)| host);
    match (origin, text(header::HOST)) {
        (Some(o), Some(h)) => host_name(o).eq_ignore_ascii_case(host_name(h)),
        _ => false,
    }
}

pub(super) fn host_name(host: &str) -> &str {
    match host.rsplit_once(':') {
        Some((name, port)) if port.chars().all(|c| c.is_ascii_digit()) => name,
        _ => host,
    }
}

/// Only addresses of this server.
pub(super) fn local(to: &str) -> &str {
    let good = to.starts_with('/')
        && !to.starts_with("//")
        && !to.contains(['\\', '\r', '\n'])
        && to.parse::<Uri>().is_ok();
    if good {
        to
    } else {
        "/"
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct NextQuery {
    next: String,
    /// Do not go on to the other service by itself.
    stay: String,
}

pub(super) async fn login_page(
    State(app): State<Arc<App>>,
    Query(q): Query<NextQuery>,
) -> Response {
    let next = local(&q.next);
    if q.stay.is_empty() && app.login.oidc().is_some_and(|o| o.auto) {
        return Redirect::to(&oidc::start_url(next)).into_response();
    }
    html(ui::access::login(&app, next, None, !q.stay.is_empty()))
}

pub(super) async fn login(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Reply {
    let form = fields(&body);
    let password = field(&form, "password").unwrap_or_default().to_owned();
    let next = local(field(&form, "next").unwrap_or("/")).to_owned();
    if app.login.busy() {
        return Ok(busy());
    }
    let again = app.clone();
    let token = blocking(move || match app.login.is_right(&password) {
        true => app.login.open_session().map(Some),
        false => Ok(None),
    });
    let Some(token) = token.await? else {
        let wrong = t!("This password is wrong.");
        let page = html(ui::access::login(&again, &next, Some(wrong), false));
        return Ok((StatusCode::UNAUTHORIZED, page).into_response());
    };
    let cookie = cookie_for(&token, from_https(&headers), false);
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to(&next)).into_response())
}

fn from_https(headers: &HeaderMap) -> bool {
    let origin = headers.get(header::ORIGIN);
    origin.is_some_and(|o| o.as_bytes().starts_with(b"https://"))
}

/// A cookie marked as secure would be lost without HTTPS.
pub(super) fn cookie_for(token: &str, https: bool, guest: bool) -> String {
    let secure = if https { "; Secure" } else { "" };
    let age = if guest { GUEST_SECONDS } else { DAYS * 86_400 };
    format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={age}{secure}")
}

/// Whoever has just set the password need not enter it again.
pub(super) fn cookie(app: &App, headers: &HeaderMap) -> Result<HeaderValue> {
    let token = app.login.open_session()?;
    Ok(HeaderValue::from_str(&cookie_for(
        &token,
        from_https(headers),
        false,
    ))?)
}

pub(super) async fn logout(State(app): State<Arc<App>>, headers: HeaderMap) -> Reply {
    if let Some(token) = session(&headers).map(str::to_owned) {
        blocking(move || app.login.close_session(&token)).await?;
    }
    let cookie = format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    Ok((
        [(header::SET_COOKIE, cookie)],
        Redirect::to("/login?stay=1"),
    )
        .into_response())
}

pub(super) async fn page(State(app): State<Arc<App>>, headers: HeaderMap) -> Reply {
    let page = blocking(move || oidc::settings(&app, &headers, None));
    Ok(html(page.await?))
}

/// What is wrong with the form, if anything.
pub(super) fn change_password(app: &App, form: &[(String, String)]) -> Result<Option<String>> {
    let get = |name: &str| field(form, name).unwrap_or_default();
    if app.login.has_password() && !app.login.is_right(get("old")) {
        return Ok(Some(t!("The present password is wrong.").to_owned()));
    }
    if !get("remove").is_empty() {
        return Ok(app.login.set("").err().map(|e| e.to_string()));
    }
    if get("new").is_empty() {
        return Ok(Some(t!("Enter a new password.").to_owned()));
    }
    if get("new") != get("again") {
        return Ok(Some(t!("The two new passwords are different.").to_owned()));
    }
    Ok(app.login.set(get("new")).err().map(|e| e.to_string()))
}

pub(super) async fn set_password(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let error = blocking(move || change_password(&app, &form));
    if let Some(e) = error.await? {
        let page = html(ui::message(t!("Not changed"), &e));
        return Ok((StatusCode::BAD_REQUEST, page).into_response());
    }
    Ok(Redirect::to("/access").into_response())
}
