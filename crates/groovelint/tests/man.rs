//! The man pages know every command, option and variable of the program, and no others.

use std::collections::BTreeSet;
use std::process::Command;

fn help(command: Option<&str>) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_groovelint"))
        .args(command)
        .arg("--help")
        .output()
        .unwrap();
    assert!(out.status.success(), "{command:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// All words that begin like this, without what follows them.
fn words(text: &str, start: &str) -> BTreeSet<String> {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    text.split(|c| !part(c))
        .filter(|w| w.len() > start.len() && w.starts_with(start))
        .map(str::to_owned)
        .collect()
}

#[test]
fn man_pages_are_complete() {
    let main = help(None);
    let commands: Vec<&str> = main
        .split("Commands:\n")
        .nth(1)
        .unwrap()
        .lines()
        .take_while(|l| !l.is_empty())
        .filter(|l| l.starts_with("  ") && !l.starts_with("   "))
        .map(|l| l.split_whitespace().next().unwrap())
        .collect();
    assert!(commands.contains(&"serve") && commands.contains(&"forget"));
    let mut all = main.clone();
    for c in commands.iter().filter(|c| **c != "help") {
        all += &help(Some(c));
    }
    for page in ["groovelint.1", "groovelint.de.1"] {
        let file = format!("{}/../../packaging/man/{page}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(file).unwrap();
        // \- is a hyphen, \fB and the like change the font
        let mut text = text.replace("\\-", "-");
        for font in ["\\fB", "\\fI", "\\fR"] {
            text = text.replace(font, " ");
        }
        for c in &commands {
            let entry = |l: &str| {
                let mut w = l.split_whitespace();
                w.next().is_some_and(|m| m.starts_with(".B")) && w.next() == Some(c)
            };
            assert!(text.lines().any(entry), "{page}: {c} is missing");
        }
        // systemctl has this one
        let mut options = words(&text, "--");
        options.remove("--now");
        assert_eq!(options, words(&all, "--"), "{page}");
        let variables = words(&text, "GROOVELINT_");
        for v in words(&all, "GROOVELINT_") {
            assert!(variables.contains(&v), "{page}: {v} is missing");
        }
    }
}
