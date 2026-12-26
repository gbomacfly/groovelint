//! The language files in `locales/` fit the texts in the source.
//!
//! After changing texts, `GROOVELINT_UPDATE_TEXTS=1 cargo test --test texts` brings
//! them in line: new texts are added with an empty translation, old ones are removed.

use groovelint_core::i18n;
use std::collections::HashSet;
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// These have to be complete; in all others, what is missing stays English.
const COMPLETE: [&str; 1] = ["de"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sources(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs" || e == "js") {
            out.push(path);
        }
    }
}

/// The string literal at the start, if there is one.
fn literal(code: &str) -> Option<String> {
    let mut chars = code.trim_start().strip_prefix('"')?.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                // the line goes on
                '\n' => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                c => out.push(c),
            },
            c => out.push(c),
        }
    }
    None
}

/// All texts, by the files where they are first.
fn texts() -> Vec<(String, Vec<String>)> {
    let root = root();
    let mut files = Vec::new();
    sources(&root.join("crates/groovelint/src"), &mut files);
    sources(&root.join("crates/groovelint-core/src"), &mut files);
    files.sort();
    let mut known = HashSet::new();
    let mut out = Vec::new();
    for file in files {
        let code = std::fs::read_to_string(&file).unwrap();
        let code = code.split("#[cfg(test)]\nmod tests").next().unwrap();
        let mut found: Vec<(usize, String)> = Vec::new();
        for mark in ["t!(", "text!(", "n!(", "_("] {
            for (at, _) in code.match_indices(mark) {
                let before = code[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let text = literal(&code[at + mark.len()..]);
                found.extend(text.map(|t| (at, t)));
            }
        }
        if file.ends_with("countries.rs") {
            for line in code.lines().filter(|l| l.starts_with("    (\"")) {
                found.push((0, literal(&line[line.find(", ").unwrap() + 2..]).unwrap()));
            }
        }
        found.sort_by_key(|(at, _)| *at);
        let mut new: Vec<String> = found.into_iter().map(|(_, t)| t).collect();
        new.retain(|t| known.insert(t.clone()));
        if !new.is_empty() {
            let name = file.strip_prefix(root.join("crates")).unwrap();
            out.push((name.to_string_lossy().replace("/src/", "/"), new));
        }
    }
    out
}

fn quoted(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", text.replace('\n', "\\n"))
}

fn write(
    name: &str,
    head: &str,
    all: &[(String, Vec<String>)],
    of: impl Fn(&str) -> String,
) -> String {
    let mut out = format!("{head}language = {}\n\n[texts]\n", quoted(name));
    for (file, texts) in all {
        writeln!(out, "\n# {file}").unwrap();
        for t in texts {
            writeln!(out, "{} = {}", quoted(t), quoted(&of(t))).unwrap();
        }
    }
    out
}

const HEAD: &str = "\
# How to translate groovelint: docs/TRANSLATING.md
# Left: the English text, which must stay as it is. Right: the translation; empty means
# that the English text is shown.
";

#[test]
fn language_files_are_complete() {
    let update = std::env::var_os("GROOVELINT_UPDATE_TEXTS").is_some();
    let folder = root().join("locales");
    let all = texts();
    let known: HashSet<&str> = all.iter().flat_map(|a| &a.1).map(String::as_str).collect();
    assert!(known.len() > 500, "{}", known.len());

    let template = write("", HEAD, &all, |_| String::new());
    let file = folder.join("template.toml");
    if update {
        std::fs::write(&file, &template).unwrap();
    }
    let help = "run: GROOVELINT_UPDATE_TEXTS=1 cargo test --test texts";
    assert!(
        std::fs::read_to_string(&file).unwrap_or_default() == template,
        "locales/template.toml is out of date, {help}"
    );

    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        let code = path.file_stem().unwrap().to_string_lossy().into_owned();
        if code == "template" {
            continue;
        }
        let file = std::fs::read_to_string(&path).unwrap();
        let language = i18n::parse(&code, &file).unwrap_or_else(|e| panic!("{code}: {e}"));
        let texts = &language.texts;
        // English only has the few texts with another form for a single thing
        if update && code != "en" {
            let of = |t: &str| texts.get(t).cloned().unwrap_or_default();
            std::fs::write(&path, write(&language.name, HEAD, &all, of)).unwrap();
        } else {
            let old: Vec<_> = texts
                .keys()
                .filter(|t| !known.contains(t.as_str()))
                .collect();
            assert!(
                old.is_empty(),
                "{code}: not in the source any more, {help}: {old:#?}"
            );
        }
        if COMPLETE.contains(&code.as_str()) {
            let missing: Vec<_> = known.iter().filter(|t| !texts.contains_key(**t)).collect();
            assert!(
                missing.is_empty(),
                "{code}: no translation, {help}: {missing:#?}"
            );
        }
        assert!(
            i18n::languages().iter().any(|l| l.code == code),
            "{code}: add it to BUILT_IN in crates/groovelint-core/src/i18n.rs"
        );
    }
}
