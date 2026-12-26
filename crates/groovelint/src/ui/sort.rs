//! The page for sorting files by path templates.

use super::*;
use groovelint_core::i18n::tr;
use groovelint_core::sort::{Sort, Token, PRESETS};
use groovelint_core::t;
use std::path::Path;

/// `waiting`: new files that cannot be sorted yet, and why.
pub fn page(
    app: &App,
    view: &View,
    sort: &Sort,
    folder: &str,
    error: Option<&str>,
    waiting: &[(i64, PathBuf, String)],
) -> Html {
    const SHOWN: usize = 50;
    let fixed = &view.config.connect.fixed;
    let examples = sort.examples();
    let current = PRESETS.iter().find(|(name, ..)| {
        let same = |p: Sort| {
            (p.album, p.multidisc, p.compilation, p.single)
                == (
                    sort.album.clone(),
                    sort.multidisc.clone(),
                    sort.compilation.clone(),
                    sort.single.clone(),
                )
        };
        Sort::preset(name).is_some_and(same)
    });
    let template = |i: usize, name: &str, title: &str, value: &str| {
        html! {
            label { (title)
                input .wide type="text" name=(name) value=(value) required autocomplete="off" spellcheck="false";
                @if let Ok(e) = &examples { span .muted { (t!("Example: {}", visible(&e[i]))) } }
            }
        }
    };
    super::page(
        t!("Sort files"),
        html! {
            (header(app, view, "/sort"))
            main {
                h1 { (t!("Sort files")) }
                p .muted {
                    (t!("Moves files into folders built from their tags. Covers, lyrics and booklets come along, and playlists and cue sheets get the new paths. You see a preview before anything changes, and everything can be undone."))
                }
                @if let Some(e) = error { p .notice role="alert" { strong { (t!("Not saved.")) " " } (visible(e)) } }
                @if !waiting.is_empty() {
                    details .notice {
                        summary { (t!("{} new files cannot be sorted yet", waiting.len())) }
                        p { (t!("They go to their places as soon as their tags allow it.")) }
                        ul .files {
                            @for (lib, path, why) in waiting.iter().take(SHOWN) {
                                @let path = path.to_string_lossy();
                                li { (file_link(&view.config, *lib, &path, &path)) ": " (visible(why)) }
                            }
                        }
                        @if waiting.len() > SHOWN { p { (t!("… and {} more", waiting.len() - SHOWN)) } }
                    }
                }
                nav .chips aria-label=(t!("Templates to start with")) {
                    @for (name, title, about) in PRESETS {
                        a .on[current.is_some_and(|c| c.0 == name)] href={ "/sort?" (query(&[("preset", name), ("folder", folder)])) } title=(tr(about)) { (tr(title)) }
                    }
                }
                p .muted {
                    @match current {
                        Some((_, title, about)) => { strong { (tr(title)) ": " } (tr(about)) "." },
                        None => (t!("Your own templates.")),
                    }
                    " " (t!("A template is used once you save it or show a preview."))
                }
                form .cards method="post" action="/sort" {
                    fieldset {
                        legend { (t!("Templates")) }
                        (template(0, "album", t!("Albums"), &sort.album))
                        (template(1, "multidisc", t!("Albums with several discs"), &sort.multidisc))
                        (template(2, "compilation", t!("Compilations"), &sort.compilation))
                        (template(3, "single", t!("Single tracks"), &sort.single))
                        p .muted {
                            (t!("Fields:")) " " code { @for (i, (_, name, _)) in Token::ALL.iter().enumerate() { @if i > 0 { " " } "<" (name) ">" } }
                            (t!(". What is in")) " " code { "[ ]" } " " (t!("vanishes if its field is empty. Folders are separated by /, the ending is added."))
                        }
                    }
                    div {
                        fieldset {
                            legend { (t!("Options")) }
                            (folder_input(folder))
                            label { (t!("It counts as an album if at least this much of it is there (percent)"))
                                input type="number" name="percent" min="0" max="100" required value=(sort.album_from_percent);
                            }
                            label .check {
                                input type="checkbox" name="check" checked[sort.check];
                                span {
                                    (t!("Report files that are elsewhere")) br;
                                    span .muted { (t!("As the problem")) " " code { "path-wrong" } (t!(", with a button to sort just that album")) }
                                }
                            }
                        }
                        fieldset {
                            legend { (t!("Without asking")) }
                            label .check {
                                input type="checkbox" name="new_files" checked[sort.new_files];
                                span {
                                    (t!("Sort new files")) br;
                                    span .muted { (t!("After each scan, as soon as they are complete. What is there already stays where it is. Files without the needed tags wait.")) }
                                }
                            }
                            label .check {
                                input type="checkbox" name="after_changes" checked[sort.after_changes];
                                span {
                                    (t!("Move files when their tags change")) br;
                                    span .muted { (t!("Also the rest of the album, for example to the folder of its new genre. Without it, there is a button after each change.")) }
                                }
                            }
                            p .muted { (t!("Both appear under Changes and can be undone. Exceptions for")) " " code { "path-wrong" } " " (t!("count here, too. Leave them off for folders that Lidarr or another program manages: it would not find its files any more.")) }
                        }
                        div .group #stays {
                            strong { (t!("Folders in which nothing is moved")) }
                            @if fixed.is_empty() { p .muted { (t!("None so far. This is for music that another program manages, and for recordings of your own.")) } }
                            @else { ul .rules-of { @for f in fixed { li { (visible(f)) } } } }
                            a href="/programs#fixed" { (t!("Choose folders")) }
                        }
                        p .muted {
                            (t!("An album moves as a whole or not at all. Files without the tags a template needs stay where they are, and the preview says why. Nothing is ever overwritten."))
                        }
                        p .muted {
                            (t!("Jellyfin wants a folder of its own for each album, so single tracks of one artist should not lie loose in a folder there."))
                        }
                        div .actions {
                            button .primary name="action" value="preview" { (t!("Preview")) }
                            button name="action" value="save" { (t!("Only save")) }
                        }
                    }
                }
            }
        },
    )
}

/// Nothing can be moved; the files that would have to be, and why not.
pub fn nothing(c: &Config, stay: &[(i64, &PathBuf, &String)]) -> Html {
    const SHOWN: usize = 200;
    super::page(
        t!("Nothing to sort"),
        html! {
            main {
                h1 { @if stay.is_empty() { (t!("Everything is in its place")) } @else { (t!("Nothing can be sorted yet")) } }
                @if !stay.is_empty() {
                    p { (t!("These files stay where they are:")) }
                    ul .files {
                        @for (lib, path, why) in stay.iter().take(SHOWN) {
                            @let path = path.to_string_lossy();
                            li { (file_link(c, *lib, &path, &path)) ": " (visible(why)) }
                        }
                    }
                    @if stay.len() > SHOWN { p { (t!("… and {} more", stay.len() - SHOWN)) } }
                }
                p { a href="/sort" { (t!("Back to the templates")) } }
            }
        },
    )
}

/// The new folders of a run.
pub fn folders(run: &Run, folders: &BTreeMap<PathBuf, usize>) -> Html {
    const SHOWN: usize = 500;
    if folders.keys().any(|f| groovelint_core::trash::is_in(f)) {
        return html! {
            div .notice {
                (t!("These files go to the trash and can come back from there. Playlists and cue sheets then name the file that stays.")) " "
                a href="/duplicates/trash" { (t!("Open the trash")) }
            }
        };
    }
    html! {
        @if !folders.is_empty() {
            @if !run.started {
                div .notice {
                    (t!("Programs that remember where files are, such as Traktor, rekordbox or Lidarr, have to be told about the new places. Playlists and cue sheets in the music folder get the new paths; they appear in this list afterwards."))
                    @if run.count(Status::Skipped) > 0 { " " (t!("Files that have to stay where they are come last, with the reason.")) }
                }
            }
            details .overview {
                summary { (t!("{} folders", folders.len())) }
                ul {
                    @for (folder, n) in folders.iter().take(SHOWN) {
                        li { (folder_name(&folder.to_string_lossy())) " " span .muted { (n) } }
                    }
                }
                @if folders.len() > SHOWN { p { (t!("… and {} more", folders.len() - SHOWN)) } }
            }
        }
    }
}

/// Files and folders that change are easier to see than two long paths.
pub fn place(new: &str) -> Html {
    let path = Path::new(new);
    if groovelint_core::trash::is_in(path) {
        return html! { "→ " strong { (t!("Trash")) } };
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let folder = path.parent().unwrap_or(Path::new("")).to_string_lossy();
    html! {
        span .muted { "→ " @if !folder.is_empty() { (visible(&folder)) "/" } }
        wbr;
        (visible(&name))
    }
}
