//! Forms for single steps, shared by the file browser and the action groups.

use super::*;
use groovelint_core::edit::id3v1::Sync;
use groovelint_core::edit::Field;

pub fn id(f: Field) -> String {
    f.id()
}

/// `None`: "Main fields" is on offer and chosen.
fn choice(name: &str, label: &str, chosen: Option<Field>) -> Html {
    html! {
        div .choice {
            label { (label) " "
                select name=(name) {
                    @if chosen.is_none() { option value="" { "main fields" } }
                    @for f in Field::ALL { option value=(id(f)) selected[Some(f) == chosen] { (f.name()) } }
                    option value="other" { "another field …" }
                }
            }
            input type="text" name={ (name) ".other" } maxlength="60" placeholder="Name of the field" aria-label="Name of the field" spellcheck="false";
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
            "Search and replace",
            html! {
                label { "Search for" input .wide type="text" name="r.find" spellcheck="false"; }
                label { "Replace with" input .wide type="text" name="r.with" spellcheck="false" placeholder="nothing"; }
                (choice("r.field", "In", None))
                (check("r.words", "Whole words only", false))
                (check("r.case", "Match upper and lower case", false))
                (check("r.regex", "Regular expression, $1 is the first group", false))
            },
        ),
        (
            "case",
            "Upper and lower case",
            html! {
                (choice("c.field", "Field", None))
                label { "Write as "
                    select name="c.to" {
                        option value="title" { "Every Word" }
                        option value="sentence" { "Only the first" }
                        option value="upper" { "UPPER CASE" }
                        option value="lower" { "lower case" }
                    }
                }
            },
        ),
        (
            "clean",
            "Clean up",
            html! {
                p .hint { "Removes needless spaces and turns codes such as &amp;amp; into characters." }
                (choice("k.field", "Field", None))
            },
        ),
        (
            "copy",
            "Copy a field",
            html! {
                (choice("from", "From", Some(Field::Artist)))
                (choice("to", "To", Some(Field::AlbumArtist)))
                (check("only_empty", "Only where it is empty", false))
            },
        ),
        (
            "compose",
            "Build a field from others",
            html! {
                (choice("m.to", "Field", Some(Field::Comment)))
                label { "Pattern" input .wide type="text" name="m.pattern" placeholder="<artist> - <title>" spellcheck="false"; }
            },
        ),
        (
            "names",
            "From the file name",
            html! {
                select name="pattern" aria-label="Pattern" {
                    option value="" { "Automatic" }
                    @for s in SUGGESTIONS { option value=(s) { (s) } }
                }
                input .wide type="text" name="custom" placeholder="or your own pattern" aria-label="Your own pattern" spellcheck="false";
                (check("overwrite", "Also replace tags that are already there", true))
                (check("brackets", "Remove [brackets] at the end", false))
            },
        ),
        (
            "id3v1",
            "ID3v1 and ID3v2 (MP3)",
            html! {
                label { "Direction "
                    select .wide name="v1" {
                        @for s in Sync::ALL.into_iter().filter(|s| *s != Sync::Off) {
                            option value=(sync_name(s)) { (s.describe()) }
                        }
                    }
                }
                p .hint { "ID3v1 holds 30 characters per field and few of the accented letters, so ID3v2 always wins." }
            },
        ),
    ];
    out.push((
        "id3v2",
        "ID3 version (MP3, WAV, AIFF …)",
        html! {
            label { "Convert to "
                select name="version" {
                    option value="3" { "ID3v2.3" }
                    option value="4" { "ID3v2.4" }
                }
            }
            p .hint {
                "Every program reads v2.3; v2.4 is newer and stores accented letters in less space. "
                "Covers, cue points and beat grids stay as they are."
            }
        },
    ));
    if several {
        out.push((
            "number",
            "Number the tracks",
            html! {
                label { "In the order of the list, starting with " input type="number" name="start" value="1" min="0" max="9999"; }
                (check("per_folder", "Start again in every folder", true))
                (check("with_total", "Also set the track total", true))
            },
        ));
    }
    out
}

/// Only for groups; in the file browser one simply types.
pub fn set() -> (&'static str, &'static str, Html) {
    (
        "set",
        "Set or empty a field",
        html! {
            (choice("s.field", "Field", Some(Field::Genre)))
            label { "Value" input .wide type="text" name="s.value" placeholder="empty: the field is emptied"; }
        },
    )
}
