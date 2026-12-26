//! Path templates such as `<genre>/<artist>/<album>[ (<year>)]/<track> - <title>`.

use crate::i18n::tr;
use crate::t;
use std::fmt;

type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Genre,
    AlbumArtist,
    Artist,
    Letter,
    Album,
    Title,
    Year,
    Date,
    Track,
    Disc,
}

impl Token {
    pub const ALL: [(Self, &'static str, &'static str); 10] = [
        (Self::Genre, "genre", "genre"),
        (Self::AlbumArtist, "album artist", "album artist"),
        (Self::Artist, "artist", "artist"),
        (Self::Letter, "letter", "first letter of the album artist"),
        (Self::Album, "album", "album"),
        (Self::Title, "title", "title"),
        (Self::Year, "year", "year"),
        (Self::Date, "date", "full date"),
        (Self::Track, "track", "track number"),
        (Self::Disc, "disc", "disc number"),
    ];

    fn parse(name: &str) -> Option<Self> {
        // "albumartist" is how other programs call it
        let short = |s: &str| s.replace([' ', '_'], "").to_lowercase();
        let found = Self::ALL.iter().find(|(_, n, _)| short(n) == short(name));
        found.map(|(t, ..)| *t)
    }

    pub fn describe(self) -> &'static str {
        let found = Self::ALL.iter().find(|(t, ..)| *t == self);
        found.map_or("", |(_, _, about)| about)
    }

    pub fn name(self) -> &'static str {
        let found = Self::ALL.iter().find(|(t, ..)| *t == self);
        found.map_or("", |(_, name, _)| name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Token(Token),
    /// Vanishes if one of its tokens is empty.
    Optional(Vec<Part>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template(Vec<Part>);

impl Template {
    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim().trim_matches('/');
        let mut outer: Vec<Part> = Vec::new();
        let mut inner: Option<Vec<Part>> = None;
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            let mut next = c.len_utf8();
            match c {
                '<' => {
                    let end = rest.find('>').ok_or(t!("A “<” has no “>”."))?;
                    let name = &rest[1..end];
                    let token =
                        Token::parse(name).ok_or_else(|| t!("There is no field “<{}>”.", name))?;
                    inner
                        .as_mut()
                        .unwrap_or(&mut outer)
                        .push(Part::Token(token));
                    next = end + 1;
                }
                '[' if inner.is_some() => {
                    return Err(t!("“[” within “[ ]” is not possible.").into())
                }
                '[' => inner = Some(Vec::new()),
                ']' => {
                    let parts = inner.take().ok_or(t!("A “]” has no “[”."))?;
                    if !parts.iter().any(|p| matches!(p, Part::Token(_))) {
                        return Err(t!("“[ ]” needs a field, such as [ (<year>)].").into());
                    }
                    outer.push(Part::Optional(parts));
                }
                '>' => return Err(t!("A “>” has no “<”.").into()),
                c => {
                    let to = inner.as_mut().unwrap_or(&mut outer);
                    match to.last_mut() {
                        Some(Part::Text(t)) => t.push(c),
                        _ => to.push(Part::Text(c.to_string())),
                    }
                }
            }
            rest = &rest[next..];
        }
        if inner.is_some() {
            return Err(t!("A “[” has no “]”.").into());
        }
        let out = Self(outer);
        if !out.name_has(Token::Title) {
            return Err(t!("The file name, after the last “/”, needs <title>.").into());
        }
        Ok(out)
    }

    /// Whether the file name itself has this field for sure.
    fn name_has(&self, token: Token) -> bool {
        let mut has = false;
        for p in &self.0 {
            match p {
                Part::Token(t) if *t == token => has = true,
                Part::Text(t) if t.contains('/') => has = false,
                Part::Optional(inner) => {
                    let slash = |p: &Part| matches!(p, Part::Text(t) if t.contains('/'));
                    if inner.iter().any(slash) {
                        has = false;
                    }
                }
                _ => {}
            }
        }
        has
    }

    /// Folders and file name, without the extension. The error names the empty field.
    pub fn fill(&self, value: impl Fn(Token) -> Option<String>) -> Result<Vec<String>> {
        let mut out = String::new();
        for part in &self.0 {
            match part {
                Part::Text(t) => out += t,
                Part::Token(t) => match value(*t).as_deref().and_then(clean) {
                    Some(v) => out += &v,
                    None => return Err(t!("no {}", tr(t.describe()))),
                },
                Part::Optional(inner) => {
                    let texts: Option<Vec<String>> = inner
                        .iter()
                        .map(|p| match p {
                            Part::Text(t) => Some(t.clone()),
                            Part::Token(t) => value(*t).as_deref().and_then(clean),
                            Part::Optional(_) => None,
                        })
                        .collect();
                    out += &texts.unwrap_or_default().concat();
                }
            }
        }
        Ok(out.split('/').filter_map(component).collect())
    }
}

impl fmt::Display for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(t) => f.write_str(t),
            Self::Token(t) => write!(f, "<{}>", t.name()),
            Self::Optional(p) => {
                f.write_str("[")?;
                p.iter().try_for_each(|p| p.fmt(f))?;
                f.write_str("]")
            }
        }
    }
}

/// How macOS and Samba store characters that Windows shares do not allow.
fn plain(c: char) -> char {
    match c {
        '\u{f020}' => '"',
        '\u{f021}' => '*',
        '\u{f022}' => ':',
        '\u{f023}' => '<',
        '\u{f024}' => '>',
        '\u{f025}' => '?',
        '\u{f026}' => '\\',
        '\u{f027}' => '|',
        c => c,
    }
}

/// A value without anything that Windows, USB sticks or shares do not allow in names.
fn clean(value: &str) -> Option<String> {
    let value: String = value.chars().map(plain).collect();
    let value = value.replace(": ", " - ");
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '/' | '\\' | ':' | '|' => out.push('-'),
            '"' => out.push('\''),
            '?' | '*' | '<' | '>' => {}
            c if c.is_whitespace() => out.push(' '),
            c if c != '\u{200d}' && crate::text::hidden_char(&c.to_string()).is_some() => {}
            c => out.push(c),
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    match (words.join(" "), value.trim()) {
        (_, "") => None,
        // a title such as "???"
        (w, _) if w.is_empty() => Some("_".to_owned()),
        (w, _) => Some(w),
    }
}

/// One name for a file, without folders.
pub fn name(text: &str) -> Option<String> {
    clean(text).and_then(|t| component(&t))
}

/// The longest name most file systems allow is 255 bytes; this leaves room for the
/// extension and for endings such as ".de.lrc".
const LONGEST: usize = 200;

/// One folder or file name; `None` if nothing is left of it.
fn component(text: &str) -> Option<String> {
    let mut name: String = text.trim().to_owned();
    if name.len() > LONGEST {
        let end = (0..=LONGEST).rev().find(|i| name.is_char_boundary(*i));
        name.truncate(end.unwrap_or(0));
    }
    // Windows drops dots and spaces at the end; a dot at the start hides the file
    let name = name
        .trim_end_matches(['.', ' '])
        .trim_start_matches('.')
        .trim_start();
    if name.is_empty() {
        return (!text.trim().is_empty()).then(|| "_".to_owned());
    }
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let numbered = |s: &str| {
        let s = s.to_ascii_uppercase();
        let port = s.strip_prefix("COM").or(s.strip_prefix("LPT"));
        port.is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };
    let reserved = ["CON", "PRN", "AUX", "NUL"];
    if numbered(stem) || reserved.iter().any(|r| stem.eq_ignore_ascii_case(r)) {
        return Some(format!("{name}_"));
    }
    Some(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(template: &str, values: &[(&str, &str)]) -> Result<String> {
        let value = |t: Token| {
            let found = values.iter().find(|(n, _)| *n == t.name());
            found.map(|(_, v)| (*v).to_owned())
        };
        Ok(Template::parse(template)?.fill(value)?.join("/"))
    }

    #[test]
    fn filling() {
        let all = [
            ("genre", "Techno"),
            ("artist", "AC/DC"),
            ("album", "Aura: Live"),
            ("title", "What?"),
            ("year", "2021"),
        ];
        let t = "<genre>/<artist>/<album>[ (<year>)]/<title>";
        assert_eq!(
            fill(t, &all).unwrap(),
            "Techno/AC-DC/Aura - Live (2021)/What"
        );
        assert_eq!(fill(t, &all[..4]).unwrap(), "Techno/AC-DC/Aura - Live/What");
        assert_eq!(fill(t, &all[1..]).unwrap_err(), "no genre");
        assert_eq!(fill("[<disc>/]<title>", &all).unwrap(), "What");
        assert_eq!(
            fill("<albumartist>/<title>", &all).unwrap_err(),
            "no album artist"
        );
    }

    #[test]
    fn names_for_every_file_system() {
        for (title, name) in [
            ("...", "_"),
            ("???", "_"),
            ("Con", "Con_"),
            ("com1.x", "com1.x_"),
            ("Common", "Common"),
            (" a \t b ", "a b"),
            ("R.E.M.", "R.E.M"),
            (".hidden", "hidden"),
            ("..", "_"),
            ("a\u{f022}b\u{200b}", "a-b"),
            ("Ä\"q\"", "Ä'q'"),
        ] {
            assert_eq!(
                fill("<title>", &[("title", title)]).unwrap(),
                name,
                "{title:?}"
            );
        }
        assert_eq!(fill("<title>", &[("title", " ")]).unwrap_err(), "no title");
        let long = fill("<title>", &[("title", &"ä".repeat(300))]).unwrap();
        assert_eq!(long.len(), LONGEST);
    }

    #[test]
    fn mistakes() {
        for bad in [
            "",
            "<title",
            "title>",
            "<nonsense>/<title>",
            "[<year>/<title>",
            "<year>]<title>",
            "[x]<title>",
            "[[<year>]]<title>",
            "<title>/<track>",
            "<title>[/<track>]",
            "[<title>]",
        ] {
            assert!(Template::parse(bad).is_err(), "{bad}");
        }
    }
}
