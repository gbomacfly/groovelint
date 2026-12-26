//! Language and colours of the pages. Every browser chooses for itself, in cookies.

use axum::extract::Request;
use axum::http::{header, HeaderMap};
use axum::middleware::Next;
use axum::response::Response;
use groovelint_core::i18n::{self, Language};
use std::cell::Cell;
use std::future::{poll_fn, Future};
use std::pin::pin;

pub const THEME: &str = "groovelint_theme";
pub const LANGUAGE: &str = "groovelint_language";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    /// As the system is set.
    #[default]
    Auto,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Light, Self::Dark];

    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(id: &str) -> Self {
        let found = Self::ALL.into_iter().find(|t| t.id() == id);
        found.unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Look {
    pub theme: Theme,
    /// `None`: English, as in the source.
    pub language: Option<&'static Language>,
    /// Chosen here, not just the language of the browser.
    pub chosen: bool,
}

thread_local! {
    static NOW: Cell<Look> = const { Cell::new(Look {
        theme: Theme::Auto,
        language: None,
        chosen: false,
    }) };
}

/// Of the request that is being answered.
pub fn now() -> Look {
    NOW.get()
}

pub fn within<T>(look: Look, work: impl FnOnce() -> T) -> T {
    struct Back(Look);
    impl Drop for Back {
        fn drop(&mut self) {
            NOW.set(self.0);
        }
    }
    let _back = Back(NOW.replace(look));
    i18n::within(look.language, work)
}

pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let all = headers.get_all(header::COOKIE).iter();
    let mut pairs = all
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'));
    pairs.find_map(|p| p.trim().strip_prefix(name)?.strip_prefix('='))
}

fn of(headers: &HeaderMap) -> Look {
    let chosen = cookie(headers, LANGUAGE).and_then(i18n::find);
    let accepted = || {
        let header = headers.get(header::ACCEPT_LANGUAGE)?.to_str().ok()?;
        i18n::accepted(header)
    };
    Look {
        theme: Theme::parse(cookie(headers, THEME).unwrap_or_default()),
        language: chosen.or_else(accepted),
        chosen: chosen.is_some(),
    }
}

/// A request can wander between threads, so its look is set anew each time it goes on.
pub async fn choose(request: Request, next: Next) -> Response {
    // what programs read stays the same for everybody
    let path = request.uri().path();
    let look = match path.starts_with("/api/") || path == "/health" {
        true => Look::default(),
        false => of(request.headers()),
    };
    let mut answer = pin!(next.run(request));
    poll_fn(|cx| within(look, || answer.as_mut().poll(cx))).await
}
