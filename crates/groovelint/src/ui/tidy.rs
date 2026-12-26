//! The database: how large it is, and what may go.

use super::*;
use crate::server::tidy::{can_save, Shown};
use groovelint_core::t;
use groovelint_core::tidy::{Old, Tidy, YOUNG_DAYS};

fn size(n: i64) -> String {
    super::bytes(u64::try_from(n).unwrap_or(0))
}

fn weight(all: &[Old]) -> String {
    size(all.iter().map(|o| o.bytes).sum())
}

fn hidden(t: &Tidy) -> Html {
    html! {
        @if t.automatic { input type="hidden" name="automatic" value="on"; }
        input type="hidden" name="preview_days" value=(t.preview_days);
        input type="hidden" name="undo_days" value=(t.undo_days);
        input type="hidden" name="undo_megabytes" value=(t.undo_megabytes);
    }
}

/// Before data for undoing may go for the first time.
fn question(view: &View, s: &Shown, new: &Tidy) -> Html {
    let gone = &s.plan.undo;
    html! {
        section .group {
            h2 { (t!("Really give up old data for undoing?")) }
            @if gone.is_empty() { p { (t!("Right now, nothing would go. Later, the oldest changes can no longer be undone.")) } }
            @else {
                p { strong { (t!("{} change can no longer be undone afterwards.|{} changes can no longer be undone afterwards.", gone.len())) } " " (t!("That frees {}.", weight(gone))) }
                ul .rules-of {
                    @for o in gone.iter().take(20) { li { a href={ "/changes/" (o.id) } { (visible(&o.title)) } " " span .muted { (ago(o.created)) ", " (size(o.bytes)) } } }
                    @if gone.len() > 20 { li { (t!("… and {} more", gone.len() - 20)) } }
                }
            }
            p { (t!("Your music does not change. The entries stay in the list of changes, only without the button for undoing. Before that, groovelint makes a backup every time; if it fails, nothing is removed.")) }
            @if !can_save(&view.config) { p .notice { strong { (t!("There is no backup.")) } " " (t!("As long as that is so, no data for undoing is removed.")) " " a href="/backup" { (t!("Set up a backup")) } } }
            form method="post" action="/database" {
                (hidden(new))
                div .actions { button .primary name="action" value="sure" { (t!("Yes, save")) } a .button href="/database" { (t!("Cancel")) } }
            }
        }
    }
}

pub fn page(app: &App, view: &View, s: &Shown, error: Option<&str>) -> Html {
    let t = &view.config.tidy;
    let u = &s.usage;
    let row = |name: &str, bytes: i64, more: String| {
        html! { tr { td { (name) @if !more.is_empty() { br; span .muted { (more) } } } td .number { (size(bytes)) } } }
    };
    super::page(
        t!("Database"),
        html! {
            (header(app, view, "/database"))
            main {
                (settings_links(&view.config, "/database"))
                h1 { (t!("Database")) }
                p .muted { (t!("groovelint keeps in it what it knows about your music, and everything that is needed for undoing. Your music itself is not in it.")) }
                @if let Some(e) = error { p .notice role="alert" { strong { (t!("Not saved.")) " " } (visible(e)) } }
                @if let Some(new) = &s.asked { (question(view, s, new)) }
                div .cards {
                    section .group {
                        h2 { (t!("Size")) }
                        table .sizes {
                            (row(t!("Data for undoing"), u.undo, t!("{} change can be undone|{} changes can be undone", u.undo_runs)))
                            (row(t!("Previews that were not applied"), u.previews, t!("{} preview|{} previews", u.preview_runs)))
                            (row(t!("Tags, covers and playlists of your music"), u.music, t!("a scan would find them again").to_owned()))
                            (row(t!("Information from the internet"), i64::try_from(s.online).unwrap_or(0), t!("a file of its own, may be deleted").to_owned()))
                            (row(t!("Empty"), u.free, t!("is given back when tidying up, if it is worth it").to_owned()))
                        }
                        p .muted { (t!("Free on the disk: {}", super::bytes(s.room))) }
                        @if s.asked.is_none() {
                            h3 { (t!("Tidying up now would remove")) }
                            ul .rules-of {
                                li { (t!("{} old preview|{} old previews", s.plan.previews.len())) @if !s.plan.previews.is_empty() { " (" (weight(&s.plan.previews)) ")" } }
                                li { @if s.plan.undo.is_empty() { (t!("no data for undoing")) } @else { strong { (t!("data for undoing {} change|data for undoing {} changes", s.plan.undo.len())) } " (" (weight(&s.plan.undo)) ")" } }
                                li { (t!("outdated answers from the internet")) }
                            }
                            form method="post" action="/database" { button .primary name="action" value="now" { (t!("Tidy up now")) } }
                        }
                    }
                    div {
                        form method="post" action="/database" {
                            fieldset {
                                legend { (t!("Tidying up")) }
                                label .check { input type="checkbox" name="automatic" checked[t.automatic]; span { (t!("Once a day by itself")) } }
                                label { (t!("Remove previews that were not applied after so many days, 0: never")) input type="number" name="preview_days" min="0" max="3650" required value=(t.preview_days); }
                                h3 { (t!("Give up old data for undoing")) }
                                p .muted { (t!("Off by default. Then every change can be undone for ever, and the database grows.")) }
                                label { (t!("After so many days, at least 30, 0: never")) input type="number" name="undo_days" min="0" max="36500" required value=(t.undo_days); }
                                label { (t!("If it is larger than so many MB, at least 50, 0: no limit")) input type="number" name="undo_megabytes" min="0" max="1000000" required value=(t.undo_megabytes); }
                                p .muted { (t!("What was applied in the last {} days always stays. Before anything goes, groovelint makes a backup; without one, nothing is removed.", YOUNG_DAYS)) }
                                div .actions { button .primary name="action" value="save" { (t!("Save")) } }
                            }
                        }
                        @if !s.done.is_empty() {
                            section .group {
                                h2 { (t!("Last times")) }
                                ul .rules-of { @for d in s.done.iter().take(7) { li {
                                    (ago(d.at)) ": " (super::bytes(d.before)) " → " (super::bytes(d.after))
                                    @if d.undo > 0 { ", " (t!("data for undoing {} change|data for undoing {} changes", d.undo)) }
                                    @if let Some(p) = &d.problem { br; span .bad { (visible(p)) } }
                                } } }
                            }
                        }
                    }
                }
            }
        },
    )
}
