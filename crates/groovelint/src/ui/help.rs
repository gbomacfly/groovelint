//! The guide, beside a page or on its own.

use super::*;
use crate::server::help::Chapter;
use groovelint_core::t;

/// For the panel beside a page. The text comes from the program itself.
pub fn part(c: &Chapter) -> Html {
    html! {
        h2 { (c.title) }
        div .guide { (Html::from_already_escaped(c.text.clone())) }
        p .muted { a href="/help" { (t!("All chapters")) } }
    }
}

pub fn index(app: &App, view: &View, all: &[Chapter]) -> Html {
    super::page(
        t!("Help"),
        html! {
            (header(app, view, "/help"))
            main {
                h1 { (t!("Help")) }
                p { (t!("On every page, “Help” at the top opens the chapter for it.")) }
                ul .chapters { @for c in all { li { a href={ "/help/" (c.id) } { (c.title) } } } }
                p .muted { a href=(website()) rel="noreferrer" target="_blank" { (t!("The same on the website, with a search")) } }
            }
        },
    )
}

pub fn page(app: &App, view: &View, all: &[Chapter], at: usize) -> Html {
    let c = &all[at];
    super::page(
        &c.title,
        html! {
            (header(app, view, "/help"))
            main .narrow {
                p { a href="/help" { (t!("All chapters")) } }
                h1 { (c.title) }
                // beside a page, the title of the chapter is one level lower
                div .guide { (Html::from_already_escaped(c.text.replace("<h3", "<h2").replace("</h3>", "</h2>").replace("<h4", "<h3").replace("</h4>", "</h3>"))) }
                nav .pages {
                    @if let Some(b) = at.checked_sub(1).and_then(|i| all.get(i)) { a href={ "/help/" (b.id) } { "← " (b.title) } }
                    @if let Some(n) = all.get(at + 1) { a href={ "/help/" (n.id) } { (n.title) " →" } }
                }
            }
        },
    )
}
