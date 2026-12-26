//! Colours of the pages, the same for everybody who uses this server.

use super::*;
use crate::ui::colors as page_of;
use groovelint_core::colors::{Look, Palette, OWN};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Of the form; the fields are the same for the page and for its preview.
fn chosen(form: &[(String, String)]) -> Look {
    let get = |name: &str| field(form, name).unwrap_or_default().to_owned();
    let four = |mode: &str| Palette {
        background: get(&format!("{mode}_background")),
        card: get(&format!("{mode}_card")),
        text: get(&format!("{mode}_text")),
        accent: get(&format!("{mode}_accent")),
    };
    Look {
        colors: get("colors"),
        light: four("light"),
        dark: four("dark"),
    }
}

/// With a query: how it would look.
pub(super) async fn css(
    State(app): State<Arc<App>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Reply {
    let css = match query {
        Some(q) => {
            let look = chosen(&fields(&Bytes::from(q)));
            match look.validate() {
                Ok(()) => look.css(),
                Err(_) => String::new(),
            }
        }
        None => blocking(move || Ok(app.fresh_view()?.config.look.css())).await?,
    };
    // every page asks for it, but it hardly ever changes
    let mut hash = DefaultHasher::new();
    css.hash(&mut hash);
    let tag = format!("\"{:016x}\"", hash.finish());
    let known = headers.get(header::IF_NONE_MATCH);
    let known = known.is_some_and(|k| k.as_bytes() == tag.as_bytes());
    let head = [
        (header::CONTENT_TYPE, "text/css".to_owned()),
        (header::CACHE_CONTROL, "no-cache".to_owned()),
        (header::ETAG, tag),
    ];
    Ok(match known {
        true => (StatusCode::NOT_MODIFIED, head).into_response(),
        false => (head, css).into_response(),
    })
}

pub(super) async fn page(State(app): State<Arc<App>>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        Ok(html(page_of::page(&app, &view, &view.config.look, None)))
    })
    .await
}

pub(super) async fn save(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let mut look = chosen(&fields(&body));
    blocking(move || {
        let view = app.fresh_view()?;
        if let Err(e) = look.check() {
            // a colour that is none cannot be shown in the form
            if look.validate().is_err() {
                look = view.config.look.clone();
            }
            let page = page_of::page(&app, &view, &look, Some(&e));
            return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
        }
        app.change_config(|c| {
            // own colours that are not in use only change with the others if they can be read
            let own = look.light.check(false).and_then(|()| look.dark.check(true));
            match look.colors == OWN || own.is_ok() {
                true => c.look = look,
                false => c.look.colors = look.colors,
            }
        })?;
        Ok(Redirect::to("/look").into_response())
    })
    .await
}
