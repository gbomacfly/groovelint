//! What runs in the background.

use super::{header, long_time, page as whole_page};
use crate::server::activity::Ended;
use crate::server::{App, View};
use groovelint_core::t;
use groovelint_core::text::visible;
use maud::{html, Html};

#[derive(Default)]
pub struct Job {
    pub title: String,
    /// How far it is.
    pub text: String,
    pub link: String,
    pub done: usize,
    pub total: usize,
    /// Address and value of `action`.
    pub stop: Option<(&'static str, String)>,
}

/// Something that starts by itself.
pub struct Next {
    pub title: &'static str,
    pub text: String,
}

pub fn page(app: &App, view: &View, list: &Html) -> Html {
    whole_page(
        t!("Activity"),
        html! {
            (header(app, view, "/activity"))
            main {
                h1 { (t!("Activity")) }
                div #activity { (list) }
            }
        },
    )
}

fn job(j: &Job, stop: &str) -> Html {
    html! {
        li {
            div {
                a href=(j.link) { strong { (visible(&j.title)) } }
                @if !j.text.is_empty() { span .muted { (visible(&j.text)) } }
                @if j.total > 0 { progress max=(j.total) value=(j.done.min(j.total)) aria-label=(t!("Progress")) {} }
            }
            @if let Some((url, action)) = &j.stop {
                form method="post" action=(url) { button name="action" value=(action) { (stop) } }
            }
        }
    }
}

/// Everything that changes; the script of the page asks for it again and again.
pub fn list(running: &[Job], waiting: &[Job], coming: &[Next], ended: &[Ended]) -> Html {
    html! {
        h2 { (t!("Running")) }
        @if running.is_empty() { p .muted { (t!("Nothing is running.")) } }
        ul .jobs { @for j in running { (job(j, t!("Stop"))) } }
        @if !waiting.is_empty() {
            h2 { (t!("Waiting")) }
            p .muted { (t!("Scans and changes run one after the other, so that none sees half of another.")) }
            ol .jobs { @for j in waiting { (job(j, t!("Take out"))) } }
        }
        @if !coming.is_empty() {
            h2 { (t!("By itself")) }
            ul .jobs { @for n in coming { li { div { strong { (n.title) } span .muted { (n.text) } } } } }
        }
        @if !ended.is_empty() {
            h2 { (t!("Finished since the start")) }
            ul .jobs {
                @for e in ended {
                    @let minutes = e.at.elapsed().as_secs() / 60;
                    li { div {
                        a href=(e.link) { (visible(&e.title.to_string())) }
                        span .muted {
                            @match minutes {
                                0 => (t!("just now")),
                                1..=119 => (t!("{} min ago", minutes)),
                                _ => (t!("{} h ago", minutes / 60)),
                            }
                            ", " (t!("took {}", long_time(e.took)))
                        }
                        @if let Some(p) = &e.problem { span .problem { (visible(p)) } }
                    } }
                }
            }
        }
    }
}
