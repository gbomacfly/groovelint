//! Texts in the language of the reader. The English text in the source is the key into
//! the files in `locales/`; what is missing there stays English.

use serde::{Deserialize, Serialize, Serializer};
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::{self, Display};
use std::path::Path;
use std::sync::OnceLock;

const BUILT_IN: &[(&str, &str)] = &[
    ("en", include_str!("../locales/en.toml")),
    ("de", include_str!("../locales/de.toml")),
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Language {
    /// Such as `de`, from the name of the file.
    #[serde(skip)]
    pub code: String,
    /// In the language itself.
    #[serde(rename = "language")]
    pub name: String,
    #[serde(default)]
    pub texts: HashMap<String, String>,
}

/// They live as long as the program, so texts can be borrowed from them.
static ALL: OnceLock<Vec<&'static Language>> = OnceLock::new();

thread_local! {
    static NOW: Cell<Option<&'static Language>> = const { Cell::new(None) };
}

pub fn parse(code: &str, file: &str) -> Result<Language, String> {
    let mut language: Language = toml::from_str(file).map_err(|e| e.to_string())?;
    code.clone_into(&mut language.code);
    // empty: not translated yet
    language.texts.retain(|_, text| !text.is_empty());
    let wrong = |(key, text): &(&String, &String)| !fits(key, text);
    match language.texts.iter().find(wrong) {
        Some((key, _)) => Err(format!("the places for values {{}} differ in {key:?}")),
        None => Ok(language),
    }
}

/// The languages in the program, and those in a folder of the user: new ones, or other
/// words for single texts. Returns what is wrong with them.
pub fn load(folder: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    let mut all: Vec<Language> = BUILT_IN
        .iter()
        .map(|(code, file)| parse(code, file).expect("tested"))
        .collect();
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files: Vec<_> = files.map(|f| f.path()).collect();
    files.retain(|p| p.extension().is_some_and(|e| e == "toml"));
    files.sort();
    for path in files {
        let code = path.file_stem().unwrap_or_default().to_string_lossy();
        let file = std::fs::read_to_string(&path).map_err(|e| e.to_string());
        match file.and_then(|f| parse(&code.to_lowercase(), &f)) {
            Ok(new) => match all.iter_mut().find(|l| l.code == new.code) {
                Some(old) => {
                    old.name = new.name;
                    old.texts.extend(new.texts);
                }
                None => all.push(new),
            },
            Err(e) => problems.push(format!("{}: {e}", path.display())),
        }
    }
    let all = all.into_iter().map(|l| &*Box::leak(Box::new(l))).collect();
    ALL.set(all).ok();
    problems
}

pub fn languages() -> &'static [&'static Language] {
    ALL.get_or_init(|| {
        let all = BUILT_IN.iter();
        all.map(|(code, file)| &*Box::leak(Box::new(parse(code, file).expect("tested"))))
            .collect()
    })
}

/// By its code; `de` also serves `de-AT`.
pub fn find(code: &str) -> Option<&'static Language> {
    let code = code.trim().to_lowercase();
    let main = code.split(['-', '_']).next().unwrap_or_default();
    let by = |code: &str| languages().iter().find(|l| l.code == code).copied();
    by(&code).or_else(|| by(main))
}

/// The first language of an `Accept-Language` header there are texts for.
pub fn accepted(header: &str) -> Option<&'static Language> {
    let mut wanted: Vec<(f32, &str)> = header
        .split(',')
        .map(|part| {
            let mut part = part.split(';');
            let code = part.next().unwrap_or_default();
            let q = part.find_map(|p| p.trim().strip_prefix("q=")?.parse().ok());
            (q.unwrap_or(1.0), code)
        })
        .collect();
    wanted.sort_by(|a, b| b.0.total_cmp(&a.0));
    wanted.into_iter().find_map(|(_, code)| find(code))
}

/// Of this thread. `None` is plain English, as in the source.
pub fn current() -> Option<&'static Language> {
    NOW.get()
}

pub fn set(language: Option<&'static Language>) {
    NOW.set(language);
}

/// Runs something in a language and goes back to the one before.
pub fn within<T>(language: Option<&'static Language>, work: impl FnOnce() -> T) -> T {
    struct Back(Option<&'static Language>);
    impl Drop for Back {
        fn drop(&mut self) {
            NOW.set(self.0);
        }
    }
    let _back = Back(NOW.replace(language));
    work()
}

pub fn tr(text: &str) -> &str {
    current()
        .and_then(|l| l.texts.get(text))
        .map_or(text, String::as_str)
}

/// Fills in the values: `{}` one after another, or `{1}`, `{2}` where a language needs
/// another order. In "{} file|{} files", the first is for a single one.
pub fn fill(text: &str, values: &[&dyn Display]) -> String {
    let mut text = tr(text);
    if let Some((one, many)) = text.split_once('|') {
        let single = values.first().is_some_and(|v| v.to_string() == "1");
        text = if single { one } else { many };
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut next = 0;
    while let Some((before, value, after)) = place(text) {
        out += before;
        let at = value.unwrap_or(next);
        next += 1;
        if let Some(v) = values.get(at) {
            out += &v.to_string();
        }
        text = after;
    }
    out + text
}

/// The next `{}` or `{2}`: text before, index, text after.
fn place(text: &str) -> Option<(&str, Option<usize>, &str)> {
    let mut from = 0;
    loop {
        let start = from + text[from..].find('{')?;
        let end = start + text[start..].find('}')?;
        let inner = &text[start + 1..end];
        let number = inner.parse::<usize>().ok().filter(|n| *n > 0);
        if inner.is_empty() || number.is_some() {
            return Some((&text[..start], number.map(|n| n - 1), &text[end + 1..]));
        }
        from = start + 1;
    }
}

/// Whether all values have a place in the translation.
fn fits(key: &str, text: &str) -> bool {
    let places = |mut text: &str| {
        let (mut all, mut next) = (Vec::new(), 0);
        while let Some((_, value, after)) = place(text) {
            all.push(value.unwrap_or(next));
            next += 1;
            text = after;
        }
        all.sort_unstable();
        all.dedup();
        all
    };
    let last = |t| str::rsplit(t, '|').next().map(places).unwrap_or_default();
    let wanted = last(key);
    // "one file" needs no number
    let mut all = text.split('|').map(places);
    last(text) == wanted
        && text.split('|').count() <= 2
        && all.all(|p| p.iter().all(|v| wanted.contains(v)))
}

/// A text that is only put into words when it is shown, so everyone reads it in their
/// own language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    key: &'static str,
    values: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Plain(String),
    Text(Text),
}

impl Text {
    pub fn new(key: &'static str, values: Vec<Value>) -> Self {
        Self { key, values }
    }
}

impl Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.values.is_empty() {
            return f.write_str(tr(self.key));
        }
        let values: Vec<&dyn Display> = self.values.iter().map(|v| v as &dyn Display).collect();
        f.write_str(&fill(self.key, &values))
    }
}

impl Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plain(s) => f.write_str(s),
            Self::Text(t) => t.fmt(f),
        }
    }
}

impl Serialize for Text {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl From<Text> for Value {
    fn from(t: Text) -> Self {
        Self::Text(t)
    }
}

macro_rules! plain {
    ($($t:ty)*) => { $(impl From<$t> for Value {
        fn from(v: $t) -> Self {
            Self::Plain(v.to_string())
        }
    })* };
}
plain!(String &String &str usize u32 i64 &u32);

/// The text in the language of the reader, with values for each `{}`.
#[macro_export]
macro_rules! t {
    ($text:literal $(,)?) => { $crate::i18n::tr($text) };
    ($text:literal, $($value:expr),+ $(,)?) => {
        $crate::i18n::fill($text, &[$(&$value as &dyn std::fmt::Display),+])
    };
}

/// The same, but put into words later. See [`Text`].
#[macro_export]
macro_rules! text {
    ($text:literal $(, $value:expr)* $(,)?) => {
        $crate::i18n::Text::new($text, vec![$($crate::i18n::Value::from($value)),*])
    };
}

/// Marks a text in a table that goes through [`i18n::tr`] when it is shown.
#[macro_export]
macro_rules! n {
    ($text:literal) => {
        $text
    };
}

/// Shown through [`tr`], but also names in files and addresses, so that they stay
/// English in their tables.
#[allow(dead_code)]
const ELSEWHERE: &[&str] = &[
    // fields
    n!("title"),
    n!("artist"),
    n!("album"),
    n!("album artist"),
    n!("genre"),
    n!("date"),
    n!("track number"),
    n!("track total"),
    n!("disc number"),
    n!("disc total"),
    n!("composer"),
    n!("remixer"),
    n!("label"),
    n!("grouping"),
    n!("key"),
    n!("comment"),
    // fields in templates
    n!("year"),
    n!("full date"),
    n!("track"),
    n!("first letter of the album artist"),
    // state of a change
    n!("planned"),
    n!("skipped"),
    n!("writing"),
    n!("done"),
    n!("undoing"),
    n!("undone"),
    n!("failed"),
    // the background thread
    n!("Reading"),
    n!("Changing"),
    n!("Undoing"),
    n!("Checking"),
    // links
    n!("Homepage"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn german() -> &'static Language {
        let file =
            "language = \"Deutsch\"\n[texts]\n\"{} of {} files\" = \"von {2} Dateien {1}\"\n\
                    \"{} hits\" = \"{} Treffer|{} Treffern\"\nFiles = \"Dateien\"\nOpen = \"\"\n";
        Box::leak(Box::new(parse("de", file).unwrap()))
    }

    #[test]
    fn translates() {
        assert_eq!(t!("Files"), "Files");
        assert_eq!(t!("{} of {} files", 2, "x{}"), "2 of x{} files");
        let late = text!("{} hits", text!("Files"));
        within(Some(german()), || {
            assert_eq!(t!("Files"), "Dateien");
            assert_eq!(t!("Open"), "Open");
            assert_eq!(t!("{} of {} files", 2, "x{}"), "von x{} Dateien 2");
            assert_eq!(t!("{} hits", 1), "1 Treffer");
            assert_eq!(t!("{} hits", 11), "11 Treffern");
            assert_eq!(late.to_string(), "Dateien Treffern");
            assert_eq!(t!("<{genre}> {}", 1), "<{genre}> 1");
        });
        assert_eq!(late.to_string(), "Files hits");
    }

    #[test]
    fn refuses_wrong_places() {
        let file =
            |text: &str| format!("language = \"X\"\n[texts]\n\"{{}} a {{}}\" = \"{text}\"\n");
        assert!(parse("x", &file("{} b {}")).is_ok());
        assert!(parse("x", &file("{2} b {1}")).is_ok());
        assert!(parse("x", &file("{} b")).is_err());
        assert!(parse("x", &file("{1} b {3}")).is_err());
        assert!(parse("x", &file("{} b {}|{}")).is_err());
    }

    #[test]
    fn chooses() {
        let code = |header| accepted(header).map(|l| l.code.as_str());
        assert_eq!(code("de-AT,de;q=0.9,en;q=0.8"), Some("de"));
        assert_eq!(code("fr,en;q=0.5,de;q=0.7"), Some("de"));
        assert_eq!(code("fr"), None);
        assert_eq!(code(""), None);
    }
}
