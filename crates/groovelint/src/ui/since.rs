//! Taking back everything since a point in time.

use super::*;
use crate::server::since::possible;
use groovelint_core::t;

/// On the page with all changes.
pub fn form() -> Html {
    html! {
        details .since {
            summary { (t!("Take back several")) }
            form method="get" action="/changes/since" {
                p .muted { (t!("Everything that was changed since then goes back, the last change first. You see before what that is.")) }
                div .row {
                    @for (minutes, name) in [(60, t!("Last hour")), (180, t!("Last 3 hours")), (1440, t!("Last 24 hours"))] {
                        a .button href={ "/changes/since?minutes=" (minutes) } { (name) }
                    }
                }
                div .row {
                    label { (t!("Or since")) " " input type="datetime-local" name="from" required; }
                    input type="hidden" name="at";
                    button { (t!("Show")) }
                }
            }
        }
    }
}

pub fn page(app: &App, view: &View, runs: &[Run]) -> Html {
    let (open, not): (Vec<&Run>, Vec<&Run>) = runs.iter().partition(|r| possible(r));
    let files: usize = open.iter().map(|r| r.count(Status::Done)).sum();
    let gone = not.iter().filter(|r| r.cleaned > 0).count();
    let locked = app
        .libraries
        .iter()
        .any(|l| !view.config.may_write(&l.path));
    super::page(
        t!("Take back changes"),
        html! {
            (header(app, view, "/changes"))
            main {
                p { a href="/changes" { (t!("All changes")) } }
                h1 { (t!("Take back changes")) }
                @if open.is_empty() {
                    p { (t!("In this time, nothing has been changed that could be taken back.")) }
                } @else {
                    p { (t!("{} change goes back, files: {}|{} changes go back, the last one first, files: {}", open.len(), files)) }
                    @if locked {
                        p .notice { (t!("groovelint may not change files in all folders. What is in the others stays as it is.")) }
                    }
                    p .muted { (t!("Files that another program has changed since are left alone.")) }
                    form method="post" action="/changes/since" {
                        @for r in &open { input type="hidden" name="run" value=(r.id); }
                        div .actions {
                            button .primary { (t!("Take back {} change|Take back {} changes", open.len())) }
                            a .button href="/changes" { (t!("Cancel")) }
                        }
                    }
                    (log(open.iter().copied()))
                }
                @if gone > 0 { p .muted { (t!("Changes that can no longer be undone, because the data for it was removed: {}", gone)) } }
            }
        },
    )
}
