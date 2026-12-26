//! The page for action groups.

use super::*;
use groovelint_core::t;

pub fn page(app: &App, view: &View) -> Html {
    let groups = &view.config.action_group;
    let button = |group: &str, what: &str, index: Option<usize>, text: &str| {
        html! {
            form method="post" action="/groups" {
                input type="hidden" name="group" value=(group);
                input type="hidden" name="what" value=(what);
                @if let Some(i) = index { input type="hidden" name="index" value=(i); }
                button { (text) }
            }
        }
    };
    let mut kinds = tools::all(true);
    kinds.push(tools::set());
    super::page(
        t!("Action groups"),
        html! {
            (header(app, view, "/groups"))
            main {
                h1 { (t!("Action groups")) }
                p .muted {
                    (t!("Several steps under one name, run one after the other as a single change with one preview and one undo. Run them here on a folder"))
                    @if view.config.has(Feature::Files) { (t!(", or on chosen files in the")) " " a href="/files" { (t!("file browser")) } }
                    "."
                }
                div .cards {
                @for g in groups {
                    section .group {
                        h2 { (visible(&g.name)) }
                        @if g.steps.is_empty() { p .muted { (t!("No steps yet.")) } }
                        ol {
                            @for (i, s) in g.steps.iter().enumerate() {
                                li {
                                    span { (visible(&s.describe())) }
                                    span .actions {
                                        @if i > 0 { (button(&g.name, "up", Some(i), t!("Up"))) }
                                        (button(&g.name, "drop", Some(i), t!("Remove")))
                                    }
                                }
                            }
                        }
                        @if !g.steps.is_empty() {
                            form .merge method="post" action="/groups/run" {
                                input type="hidden" name="group" value=(g.name);
                                (folder_input(""))
                                button .primary { (t!("Preview")) }
                            }
                        }
                        details .add {
                            summary { (t!("Add a step")) }
                            @for (kind, title, inputs) in &kinds {
                                details {
                                    summary { (title) }
                                    form method="post" action="/groups" autocomplete="off" {
                                        input type="hidden" name="group" value=(g.name);
                                        input type="hidden" name="what" value="add";
                                        input type="hidden" name="action" value=(kind);
                                        (inputs)
                                        div .actions { button { (t!("Add")) } }
                                    }
                                }
                            }
                        }
                        (button(&g.name, "delete", None, t!("Delete this group")))
                    }
                }
                form method="post" action="/groups" {
                    fieldset {
                        legend { (t!("New group")) }
                        input type="hidden" name="what" value="create";
                        label { (t!("Name")) input type="text" name="group" required placeholder=(t!("for example: Tidy up new music")); }
                        div .actions { button .primary { (t!("Create")) } }
                    }
                }
                }
            }
        },
    )
}
