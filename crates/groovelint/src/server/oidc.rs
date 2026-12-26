//! Login through another service: there and back again, and its settings.

use super::access::{cookie_for, host_name, local, session};
use super::*;
use crate::login::random;
use crate::oidc::{Oidc, LOGIN_TIME};
use groovelint_core::t;

/// Ties the way back to the browser that has started.
const COOKIE: &str = "groovelint_oidc";

pub(super) fn start_url(next: &str) -> String {
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("next", next)
        .finish();
    format!("/login/oidc?{query}")
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Start {
    next: String,
    /// Already sent to the right address.
    there: String,
}

/// The service only sends people back to the address from the settings.
fn elsewhere(headers: &HeaderMap, oidc: &Oidc) -> bool {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    let host = host.map(host_name).unwrap_or_default();
    !host.eq_ignore_ascii_case(&oidc.host())
}

/// On to the login page of the service.
async fn go(
    app: Arc<App>,
    headers: &HeaderMap,
    oidc: Oidc,
    draft: bool,
    next: String,
) -> Result<std::result::Result<Response, String>> {
    // two tabs of a browser share it
    let old = crate::look::cookie(headers, COOKIE);
    let old = old.filter(|c| c.len() == 64 && c.bytes().all(|b| b.is_ascii_hexdigit()));
    let browser = match old {
        Some(c) => c.to_owned(),
        None => random()?,
    };
    let secure = if oidc.https() { "; Secure" } else { "" };
    let age = LOGIN_TIME.as_secs();
    let cookie =
        format!("{COOKIE}={browser}; Path=/; HttpOnly; SameSite=Lax; Max-Age={age}{secure}");
    let look = look::now();
    let work = move || app.oidc.start(oidc, draft, &browser, &next);
    let to = tokio::task::spawn_blocking(move || look::within(look, work)).await?;
    Ok(to.map(|to| {
        let head = [
            (header::SET_COOKIE, cookie),
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ];
        (head, Redirect::to(&to)).into_response()
    }))
}

fn failed(app: &App, next: &str, problem: &str) -> Response {
    eprintln!("groovelint: login failed: {}", visible(problem));
    let page = html(ui::access::login(app, next, Some(problem), false));
    (StatusCode::UNAUTHORIZED, page).into_response()
}

pub(super) async fn start(
    State(app): State<Arc<App>>,
    Query(q): Query<Start>,
    headers: HeaderMap,
) -> Reply {
    let next = local(&q.next).to_owned();
    let Some(oidc) = app.login.oidc() else {
        return Ok(Redirect::to("/login").into_response());
    };
    if q.there.is_empty() && elsewhere(&headers, &oidc) {
        let to = format!("{}{}&there=1", oidc.address, start_url(&next));
        return Ok(Redirect::to(&to).into_response());
    }
    let answer = go(app.clone(), &headers, oidc, false, next.clone()).await?;
    Ok(answer.unwrap_or_else(|e| failed(&app, &next, &e)))
}

/// The settings that are not in use yet. If they work, they are from now on.
pub(super) async fn attempt(State(app): State<Arc<App>>, headers: HeaderMap) -> Reply {
    let from = headers.get("sec-fetch-site").map(HeaderValue::as_bytes);
    if !matches!(from, None | Some(b"same-origin" | b"none")) {
        return Ok(Redirect::to("/access").into_response());
    }
    let Some(oidc) = app.login.draft() else {
        return Ok(Redirect::to("/access").into_response());
    };
    let problem = if elsewhere(&headers, &oidc) {
        t!(
            "Open groovelint under {} and try it there: the service sends you back to that address.",
            oidc.address
        )
    } else {
        // the last try may have failed because of something that is repaired now
        app.oidc.forget();
        match go(app.clone(), &headers, oidc, true, String::new()).await? {
            Ok(r) => return Ok(r),
            Err(e) => e,
        }
    };
    let page = blocking(move || settings(&app, &headers, Some(&problem)));
    Ok((StatusCode::BAD_REQUEST, html(page.await?)).into_response())
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Back {
    state: String,
    code: String,
    error: String,
    iss: String,
}

pub(super) async fn back(
    State(app): State<Arc<App>>,
    Query(q): Query<Back>,
    headers: HeaderMap,
) -> Reply {
    let browser = crate::look::cookie(&headers, COOKIE)
        .unwrap_or_default()
        .to_owned();
    blocking(move || {
        let found = app
            .oidc
            .finish(&q.state, &browser, &q.code, &q.error, &q.iss);
        let Some(a) = found else {
            let text = t!("This login has expired or was started in another browser. Try again.");
            return Ok(failed(&app, "/", text));
        };
        let person = match a.person {
            Ok(p) => p,
            // only somebody who was let in before can have started this
            Err(e) if a.draft => {
                eprintln!("groovelint: login not switched on: {}", visible(&e));
                let page = html(ui::access::not_switched_on(&e));
                return Ok((StatusCode::BAD_REQUEST, page).into_response());
            }
            Err(e) => return Ok(failed(&app, &a.next, &e)),
        };
        let current = match a.draft {
            true => app.login.use_draft(&a.oidc)?,
            false => app.login.oidc().as_ref() == Some(&a.oidc),
        };
        if !current {
            let text = t!("The settings have changed in the meantime. Try again.");
            return Ok(failed(&app, "/", text));
        }
        let name = visible(&person.name).to_string();
        eprintln!(
            "groovelint: {name} has logged in through {}",
            visible(a.oidc.title())
        );
        let token = app.login.open_guest(&name)?;
        let next = if a.draft { "/access" } else { &a.next };
        let secure = a.oidc.https();
        let head = [
            (header::SET_COOKIE, cookie_for(&token, secure, true)),
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ];
        Ok((head, Redirect::to(next)).into_response())
    })
    .await
}

pub(super) fn settings(
    app: &App,
    headers: &HeaderMap,
    problem: Option<&str>,
) -> Result<maud::Html> {
    let view = app.fresh_view()?;
    let here = programs::address(&view.config, headers, &app.base);
    let guest = session(headers).and_then(|t| app.login.guest(t));
    Ok(ui::access::settings(
        app,
        &view,
        &here,
        guest.as_deref(),
        problem,
    ))
}

fn lines(text: &str) -> Vec<String> {
    let all = text.lines().map(str::trim).filter(|l| !l.is_empty());
    all.map(str::to_owned).collect()
}

pub(super) async fn save(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Reply {
    let form = fields(&body);
    blocking(move || {
        let get = |name: &str| field(&form, name).unwrap_or_default().to_owned();
        let refuse = |e: &str| {
            let page = html(settings(&app, &headers, Some(e))?);
            Ok((StatusCode::BAD_REQUEST, page).into_response())
        };
        if app.login.has_password() && !app.login.is_right(&get("old")) {
            return refuse(t!("The present password is wrong."));
        }
        if get("action") == "stop" {
            app.login.stop_oidc()?;
            return Ok(Redirect::to("/access").into_response());
        }
        if get("action") == "drop" {
            app.login.set_draft(None)?;
            return Ok(Redirect::to("/access").into_response());
        }
        let new = Oidc {
            name: get("name"),
            issuer: get("issuer"),
            client_id: get("client_id"),
            client_secret: get("client_secret"),
            address: get("address"),
            groups: lines(&get("groups")),
            users: lines(&get("users")),
            groups_claim: get("groups_claim"),
            scopes: get("scopes"),
            auto: !get("auto").is_empty(),
        };
        let mut new = match new.check() {
            Ok(n) => n,
            Err(e) => return refuse(&e),
        };
        if new.client_secret.is_empty() && get("public").is_empty() {
            // it is never shown; but it is only for the service it belongs to
            let old = [app.login.draft(), app.login.oidc()].into_iter().flatten();
            let mut same = old.filter(|o| o.issuer == new.issuer && o.client_id == new.client_id);
            match same.find(|o| !o.client_secret.is_empty()) {
                Some(o) => new.client_secret = o.client_secret,
                None => return refuse(t!("The client secret is missing.")),
            }
        }
        app.login.set_draft(Some(new))?;
        Ok(Redirect::to("/access#oidc").into_response())
    })
    .await
}
