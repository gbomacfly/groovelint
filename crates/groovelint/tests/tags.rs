//! The pages about all tags, `docs/TAGS.md` and `docs/TAGS.de.md`, come from the table in
//! `about.rs`, so that they say the same as the program.

use groovelint_core::about::{self, About, Options, Rule};
use groovelint_core::edit::Field;
use groovelint_core::i18n;
use std::fmt::Write;
use std::path::Path;

/// What only these pages say.
struct Words {
    file: &'static str,
    head: &'static str,
    columns: &'static str,
    one_of: &'static str,
    for_example: &'static str,
    key: &'static str,
    country: &'static str,
    color: &'static str,
    more: &'static str,
    shown: &'static str,
}

const ENGLISH: Words = Words {
    file: "TAGS.md",
    head: "\
# All tags

**English** · [Deutsch](TAGS.de.md)

What the tags in music files mean, and what belongs in them. groovelint shows the same in the
[file browser](GUIDE.md#file-browser) behind the ⓘ of a field.

- **Name** is how groovelint calls the field, **in the file** how it is really called there. Upper and lower
  case do not matter. “…” stands for everything that begins like this.
- **MP3, M4A** is the place in the file, if the format has one of its own. Without it, the name itself is in the
  file. FLAC and Ogg files always use the name. `WXXX (name)`, `Comment (name)` and the like are entries of MP3
  files that have a name of their own.
- Where only certain values make sense, the file browser offers a list. Where a value has to look in a certain
  way, it says so if yours does not, and usually saves it all the same. Only
  colours have to be right, and what the file format cannot hold, such as a wrong date in an MP3 file, is refused.

You can change everything except what programs have calculated for themselves, such as the beat grids of Traktor and
Serato. groovelint only shows that, and the last column says so.
Names that are not on this page are unknown to groovelint; it shows and keeps them, too.
",
    columns: "| Name | In the file | MP3, M4A | What it says | What belongs in it |",
    one_of: "One of:",
    for_example: "For example:",
    key: "A key, such as `Am`, `8A` or `1m`",
    country: "A country code of MusicBrainz, such as `DE`, or `XW` for the whole world",
    color: "A colour with six digits from 0 to 9 and a to f, such as `00b8ff`",
    more: "more",
    shown: "Nothing: groovelint only shows it.",
};

const GERMAN: Words = Words {
    file: "TAGS.de.md",
    head: "\
# Alle Tags

[English](TAGS.md) · **Deutsch**

Was die Tags in Musikdateien bedeuten und was hineingehört. groovelint zeigt dasselbe im
[Dateibrowser](GUIDE.de.md#dateibrowser) hinter dem ⓘ eines Feldes.

- **Name** ist, wie groovelint das Feld nennt, **in der Datei**, wie es dort wirklich heißt. Groß- und
  Kleinschreibung spielen keine Rolle. „…“ steht für alles, was so anfängt.
- **MP3, M4A** ist die Stelle in der Datei, falls das Format eine eigene dafür hat. Sonst steht der Name selbst in
  der Datei. FLAC- und Ogg-Dateien nehmen immer den Namen. `WXXX (Name)`, `Comment (Name)` und Ähnliches sind
  Einträge in MP3-Dateien, die einen eigenen Namen haben.
- Wo nur bestimmte Werte Sinn ergeben, bietet der Dateibrowser eine Liste an. Wo ein Wert auf bestimmte Weise
  aussehen muss, sagt er es, wenn deiner nicht passt, und speichert ihn meist trotzdem.
  Nur Farben müssen stimmen, und was das Dateiformat nicht aufnehmen kann, lehnt er ab, etwa ein falsches Datum in
  einer MP3-Datei.

Ändern kannst du alles außer dem, was Programme für sich selbst berechnet haben, etwa die Beatgrids von Traktor und
Serato. Das zeigt groovelint nur an, und die letzte Spalte sagt es dazu.
Namen, die nicht auf dieser Seite stehen, kennt groovelint nicht; auch sie zeigt und behält es.
",
    columns: "| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |",
    one_of: "Eins davon:",
    for_example: "Zum Beispiel:",
    key: "Eine Tonart, etwa `Am`, `8A` oder `1m`",
    country: "Ein Ländercode von MusicBrainz, etwa `DE`, oder `XW` für die ganze Welt",
    color: "Eine Farbe mit sechs Zeichen von 0 bis 9 und a bis f, etwa `00b8ff`",
    more: "mehr",
    shown: "Nichts: groovelint zeigt es nur an.",
};

fn values(options: Options, tr: &dyn Fn(&str) -> String) -> String {
    let one = |(v, name): &(&str, &str)| match name.is_empty() {
        true => format!("`{v}`"),
        false => format!("`{v}` {}", tr(name)),
    };
    options.iter().map(one).collect::<Vec<_>>().join(", ")
}

fn row(name: &str, known: &About, words: &Words, tr: &dyn Fn(&str) -> String) -> String {
    let place = |p: Option<String>| p.map_or("–".to_owned(), |p| format!("`{p}`"));
    // "WXXX*" stands for entries such as "WXXX (name)"
    let (start, many) = (name.trim_end_matches('*'), name.ends_with('*'));
    let example = match (many, start.contains(" (")) {
        (true, true) => format!("{start}x)"),
        (true, false) => format!("{start} (x)"),
        // the address of a database is the name of the entry with the ID
        _ if start.starts_with("http://") => format!("UFID ({start})"),
        _ => start.to_owned(),
    };
    let places = match Field::typed(&example).map(Field::places) {
        None | Some((None, None)) => String::new(),
        Some((mp3, m4a)) => {
            // older versions of ID3v2 call it otherwise
            let mp3 = mp3.map(|p| match p.as_str() {
                "TDRC" => "TDRC` / `TYER".to_owned(),
                "TIPL" => "TIPL` / `IPLS".to_owned(),
                _ => p,
            });
            format!("{}, {}", place(mp3), place(m4a))
        }
    };
    let rule = match known.rule {
        _ if about::only_shown(name) => words.shown.to_owned(),
        Rule::Any => String::new(),
        Rule::Choice(o) => format!("{} {}", words.one_of, values(o, tr)),
        Rule::Key => words.key.to_owned(),
        Rule::Country => words.country.to_owned(),
        Rule::Color => words.color.to_owned(),
        Rule::Form(f) => {
            let offers = match f.offers {
                [] => String::new(),
                o => format!("{} {}", words.for_example, values(o, tr)),
            };
            let hint = if f.hint.is_empty() {
                String::new()
            } else {
                tr(f.hint)
            };
            format!("{hint} {offers}").trim().to_owned()
        }
    };
    let who = match known.who {
        "" => String::new(),
        who => format!("**{who}:** "),
    };
    let label = if known.label.is_empty() {
        "–".to_owned()
    } else {
        tr(known.label)
    };
    // how it is really called, not how groovelint calls it
    let listed = Field::by_name(name).filter(|f| Field::ALL.contains(f));
    let name = match listed {
        Some(f) => f.stored(),
        None => name,
    };
    let name = match name.strip_suffix('*') {
        Some(start) => format!("{start}…"),
        None => name.to_owned(),
    };
    format!(
        "| {label} | `{name}` | {places} | {who}{} [{}]({}) | {rule} |",
        tr(known.what),
        words.more,
        known.link
    )
}

fn page(words: &Words, tr: &dyn Fn(&str) -> String) -> String {
    let mut out = words.head.to_owned();
    for (title, entries) in about::all() {
        writeln!(
            out,
            "\n## {}\n\n{}\n|---|---|---|---|---|",
            tr(title),
            words.columns
        )
        .unwrap();
        for (name, known) in entries {
            writeln!(out, "{}", row(name, &known, words, tr)).unwrap();
        }
    }
    out
}

#[test]
fn pages_are_complete() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let german = std::fs::read_to_string(root.join("locales/de.toml")).unwrap();
    let german = i18n::parse("de", &german).unwrap();
    let translated = |text: &str| german.texts.get(text).map_or(text, |t| t).to_owned();
    for (words, tr) in [
        (
            ENGLISH,
            &(|t: &str| t.to_owned()) as &dyn Fn(&str) -> String,
        ),
        (GERMAN, &translated),
    ] {
        let file = root.join("docs").join(words.file);
        let page = page(&words, tr);
        if std::env::var_os("GROOVELINT_UPDATE_TEXTS").is_some() {
            std::fs::write(&file, &page).unwrap();
        }
        assert!(
            std::fs::read_to_string(&file).unwrap_or_default() == page,
            "docs/{} is out of date, run: GROOVELINT_UPDATE_TEXTS=1 cargo test --test tags",
            words.file
        );
    }
}
