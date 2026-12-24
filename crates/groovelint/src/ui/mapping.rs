//! The page for the genre mapping.

use super::*;
use groovelint_core::genre;

/// What somebody has typed.
#[derive(Default)]
pub struct Draft {
    pub edited: BTreeMap<String, String>,
    pub added: Vec<(String, String)>,
    pub text: Option<String>,
}

/// Similar spellings that are not in the mapping yet.
pub fn suggestions(view: &View) -> BTreeMap<String, String> {
    let map = &view.config.genre_map;
    let mut out = genre::similar(&view.report.genres);
    out.retain(|old, new| !map.contains_key(old) && !map.contains_key(new));
    // a target that is in use already must not become an old name
    out.retain(|old, _| !map.values().any(|target| target == old));
    out
}

pub fn page(app: &App, view: &View, draft: &Draft, error: Option<&str>) -> Html {
    const EMPTY: usize = 4;
    let map = &view.config.genre_map;
    let count = |genre: &str| view.report.genres.get(genre).copied().unwrap_or(0);
    let waiting: usize = map.keys().map(|g| count(g)).sum();
    let similar = suggestions(view).len();
    let allowed = &view.config.genres;
    let text = draft.text.clone().unwrap_or_else(|| {
        let lines = map.iter().map(|(old, new)| format!("{old} → {new}\n"));
        lines.collect()
    });
    super::page(
        "Genre mapping",
        html! {
            (header(app, view, "/genres"))
            main {
                h1 { "Genre mapping" }
                p .muted {
                    "Which genre becomes which. Files with an old genre are reported as " code { "genre-merged" }
                    ", also new ones. Saving changes no files; a preview shows what would happen. Upper and lower case matter. "
                    a href="/genres" { "Back to the genres" }
                }
                @if let Some(e) = error { p .notice role="alert" { strong { "Not saved. " } (visible(e)) } }
                @if waiting > 0 {
                    form .notice .row method="post" action="/genres/again" {
                        span { "Tracks with a genre that this mapping replaces: " (waiting) }
                        button { "Preview" }
                    }
                }
                @if similar > 0 && draft.added.is_empty() {
                    div .notice .row {
                        span { (similar) " genres look like other spellings of the same one." }
                        a .button href="/genres/mapping?suggest=1" { "Fill them in below" }
                    }
                }
                datalist #known {
                    @for g in view.report.genres.keys().filter(|g| !g.is_empty()) { option value=(g) {} }
                }
                form method="post" action="/genres/mapping" {
                    // Enter must not press the first button, which would remove an entry
                    button .first-button name="action" value="save" tabindex="-1" aria-hidden="true" { "Save" }
                    @if !map.is_empty() {
                        h2 { (map.len()) " entries" }
                        ul .mapping {
                            @for (old, new) in map {
                                @let new = draft.edited.get(old).unwrap_or(new);
                                li {
                                    input type="hidden" name="old" value=(old);
                                    span .old { (tag(Some(old))) @if count(old) > 0 { " " span .muted title="Tracks with this genre" { "(" (count(old)) ")" } } }
                                    span aria-hidden="true" { "→" }
                                    input type="text" name="new" value=(new) list="known" autocomplete="off" aria-label={ "New genre for " (old) };
                                    button name="remove" value=(old) title="Remove" aria-label={ "Remove " (old) } { "×" }
                                    @if !allowed.is_empty() && !allowed.contains(new) {
                                        span .muted .hint { "Not in your list of allowed genres" }
                                    }
                                }
                            }
                        }
                    }
                    h2 { "Add" }
                    ul .mapping {
                        @let empty = (String::new(), String::new());
                        @for (old, new) in draft.added.iter().chain(std::iter::repeat_n(&empty, EMPTY)) {
                            li {
                                input type="text" name="add_old" value=(old) list="known" autocomplete="off" placeholder="Old genre" aria-label="Old genre";
                                span aria-hidden="true" { "→" }
                                input type="text" name="add_new" value=(new) list="known" autocomplete="off" placeholder="New genre" aria-label="New genre";
                            }
                        }
                    }
                    div .actions {
                        button .primary name="action" value="save" { "Save" }
                        button name="action" value="preview" { "Save and preview" }
                    }
                }
                details open[draft.text.is_some()] {
                    summary { "Edit as text" }
                    form method="post" action="/genres/mapping" {
                        label { "One per line: old genre → new genre. Also possible: = or a tab. This replaces the whole mapping."
                            textarea name="text" rows="14" spellcheck="false" { (text) }
                        }
                        div .actions {
                            button name="action" value="save" { "Save" }
                            button name="action" value="preview" { "Save and preview" }
                        }
                    }
                }
            }
        },
    )
}
