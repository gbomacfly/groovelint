//! Forms for single steps, shared by the file browser and the action groups.

use super::*;
use groovelint_core::edit::id3v1::Sync;
use groovelint_core::edit::Field;
use groovelint_core::i18n::tr;
use groovelint_core::sort;
use groovelint_core::t;

pub fn id(f: Field) -> String {
    f.id()
}

/// `None`: "Main fields" is on offer and chosen.
fn choice(name: &str, label: &str, chosen: Option<Field>) -> Html {
    html! {
        div .choice {
            label { (label) " "
                select name=(name) {
                    @if chosen.is_none() { option value="" { (t!("main fields")) } }
                    @for f in Field::ALL { option value=(id(f)) selected[Some(f) == chosen] { (tr(f.name())) } }
                    option value="other" { (t!("another field …")) }
                }
            }
            input type="text" name={ (name) ".other" } maxlength="60" placeholder=(t!("Name of the field")) aria-label=(t!("Name of the field")) spellcheck="false";
        }
    }
}

fn check(name: &str, text: &str, on: bool) -> Html {
    html! { label .check { input type="checkbox" name=(name) value="1" checked[on]; span { (text) } } }
}

pub fn sync_name(s: Sync) -> String {
    let v = serde_json::to_value(s).unwrap_or_default();
    v.as_str().unwrap_or_default().to_owned()
}

/// Value of the button, title and inputs of every step. `several`: there is more than
/// one file.
pub fn all(several: bool) -> Vec<(&'static str, &'static str, Html)> {
    let mut out = vec![
        (
            "replace",
            t!("Search and replace"),
            html! {
                label { (t!("Search for")) input .wide type="text" name="r.find" spellcheck="false"; }
                label { (t!("Replace with")) input .wide type="text" name="r.with" spellcheck="false" placeholder=(t!("nothing")); }
                (choice("r.field", t!("In"), None))
                (check("r.words", t!("Whole words only"), false))
                (check("r.case", t!("Match upper and lower case"), false))
                (check("r.regex", t!("Regular expression, $1 is the first group"), false))
            },
        ),
        (
            "case",
            t!("Upper and lower case"),
            html! {
                (choice("c.field", t!("Field"), None))
                label { (t!("Write as")) " "
                    select name="c.to" {
                        option value="title" { (t!("Every Word")) }
                        option value="sentence" { (t!("Only the first")) }
                        option value="upper" { (t!("UPPER CASE")) }
                        option value="lower" { (t!("lower case")) }
                    }
                }
            },
        ),
        (
            "clean",
            t!("Clean up"),
            html! {
                p .hint { (t!("Removes needless spaces and turns codes such as &amp; into characters.")) }
                (choice("k.field", t!("Field"), None))
            },
        ),
        (
            "copy",
            t!("Copy a field"),
            html! {
                (choice("from", t!("From"), Some(Field::Artist)))
                (choice("to", t!("To"), Some(Field::AlbumArtist)))
                (check("only_empty", t!("Only where it is empty"), false))
            },
        ),
        (
            "compose",
            t!("Build a field from others"),
            html! {
                (choice("m.to", t!("Field"), Some(Field::Comment)))
                label { (t!("Pattern")) input .wide type="text" name="m.pattern" placeholder="<artist> - <title>" spellcheck="false" data-template; }
                p .hint { (tokens(["artist", "title", "album", "album artist", "genre"])) }
            },
        ),
        (
            "names",
            t!("From the file name"),
            html! {
                select name="pattern" aria-label=(t!("Pattern")) {
                    option value="" { (t!("Automatic")) }
                    @for s in SUGGESTIONS { option value=(s) { (s) } }
                }
                input .wide type="text" name="custom" placeholder=(t!("or your own pattern")) aria-label=(t!("Your own pattern")) spellcheck="false" data-template;
                p .hint { (tokens(NAME_FIELDS)) }
                (check("overwrite", t!("Also replace tags that are already there"), true))
                (check("brackets", t!("Remove [brackets] at the end"), false))
            },
        ),
        (
            "id3v1",
            t!("ID3v1 and ID3v2 (MP3)"),
            html! {
                label { (t!("Direction")) " "
                    select .wide name="v1" {
                        @for s in Sync::ALL.into_iter().filter(|s| *s != Sync::Off) {
                            option value=(sync_name(s)) { (s.describe()) }
                        }
                    }
                }
                p .hint { (t!("ID3v1 holds 30 characters per field and few of the accented letters, so ID3v2 always wins.")) }
            },
        ),
    ];
    out.push((
        "id3v2",
        t!("ID3 version (MP3, WAV, AIFF …)"),
        html! {
            label { (t!("Convert to")) " "
                select name="version" {
                    option value="3" { "ID3v2.3" }
                    option value="4" { "ID3v2.4" }
                }
            }
            p .hint {
                (t!("Every program reads v2.3; v2.4 is newer and stores accented letters in less space. Covers, cue points and beat grids stay as they are."))
            }
        },
    ));
    out.push(("load", t!("Load marker for Traktor"), load()));
    if several {
        out.push((
            "number",
            t!("Number the tracks"),
            html! {
                label { (t!("In the order of the list, starting with")) " " input type="number" name="start" value="1" min="0" max="9999"; }
                (check("per_folder", t!("Start again in every folder"), true))
                (check("with_total", t!("Also set the track total"), true))
            },
        ));
    }
    out
}

/// Where Traktor starts when it loads a track.
pub fn load() -> Html {
    html! {
        p .hint { (t!("Traktor then starts at the first tone when it loads the track: on the line of the beat grid nearest to it. Traktor must have analyzed the track.")) }
        (check("l.no_grid", t!("Without a beat grid: directly on the first tone"), false))
        (check("l.replace", t!("Move the marker where there is one already"), false))
        p .hint {
            (t!("In Traktor, “Initially cue to Load Marker” has to be on. For tracks that are in its collection already, Traktor may keep what it knows; try it with one first."))
            " " a href="https://www.native-instruments.com/ni-tech-manuals/traktor-pro-manual/en/advanced-usage-tutorials" target="_blank" rel="noreferrer" { (t!("Manual of Traktor")) }
        }
    }
}

/// New names from the tags.
pub fn rename() -> Html {
    html! {
        select .wide name="n.pattern" aria-label=(t!("Pattern")) {
            @for s in sort::NAMES { option value=(s) { (s) } }
        }
        input .wide type="text" name="n.custom" placeholder=(t!("or your own pattern")) aria-label=(t!("Your own pattern")) spellcheck="false" data-template;
        p .hint { (sort_fields()) }
        p .hint { (t!("What stands in [ ] is left out if the tag is empty, the disc also if there is only one. The files stay in their folder; lyrics and cue sheets come along.")) }
    }
}

/// Another name or place for a folder.
pub fn folder(path: &str) -> Html {
    html! {
        input .wide type="text" name="d.name" value=(path) required maxlength="1000" aria-label=(t!("New path")) spellcheck="false" autocapitalize="off";
        p .hint { (t!("The path within the music folder. Change the end to rename the folder, or what stands before it to move it. Everything in it comes along.")) }
    }
}

/// Only for groups; in the file browser one simply types.
pub fn set() -> (&'static str, &'static str, Html) {
    (
        "set",
        t!("Set or empty a field"),
        html! {
            (choice("s.field", t!("Field"), Some(Field::Genre)))
            label { (t!("Value")) input .wide type="text" name="s.value" placeholder=(t!("empty: the field is emptied")); }
        },
    )
}
