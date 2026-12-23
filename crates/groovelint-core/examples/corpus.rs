//! Changes copies of real or deliberately broken MP3 files and takes everything back:
//!   cargo run --release -p groovelint-core --example corpus -- SOURCE EMPTY_FOLDER
//! Leaves the changed files in EMPTY_FOLDER, to compare their sound with other tools.
//! Files that groovelint refuses are fine; anything that is changed must be right.

use groovelint_core::edit::{self, id3v1, Field, Fields};
use groovelint_core::journal::Values;
use groovelint_core::{read_track, walk};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn write(path: &Path, v: &Values) -> Result<(), String> {
    match v {
        Values::Tags(t) => edit::write(path, 1, t),
        Values::Id3 { tags, id3v1: tag } => {
            let tag = tag.as_deref().map(|t| id3v1::from_hex(t).ok_or("bad hex"));
            edit::write_id3(path, 1, tags, tag.transpose()?.as_deref())
        }
        _ => unreachable!(),
    }
}

fn one(path: &Path) -> Result<(), String> {
    let original = fs::read(path).map_err(|e| e.to_string())?;
    let track = read_track(path)?;
    let old = edit::read(path, Field::ALL.into_iter())?;
    let wanted: Fields = [
        (Field::Title, vec!["Härtetest – 1".to_owned()]),
        (Field::Comment, vec!["groovelint".to_owned()]),
        (Field::Date, vec!["2021-05-17".to_owned()]),
        (Field::TrackNumber, vec!["7".to_owned()]),
    ]
    .into();
    let Some((before, after)) = id3v1::extend(path, &wanted, id3v1::Sync::Both)? else {
        panic!("{path:?}: nothing to do");
    };
    if let Err(e) = write(path, &after) {
        assert!(fs::read(path).unwrap() == original, "{path:?} was touched");
        return Err(e);
    }
    let now = read_track(path).unwrap();
    assert_eq!(now.title.as_deref(), Some("Härtetest – 1"), "{path:?}");
    assert_eq!(now.embedded_pictures, track.embedded_pictures, "{path:?}");
    let changed = fs::read(path).unwrap();
    write(path, &before).unwrap_or_else(|e| panic!("{path:?}: undo: {e}"));
    let back = edit::read(path, Field::ALL.into_iter()).unwrap();
    assert_eq!(back, old, "{path:?}: undo");
    assert_eq!(read_track(path).unwrap(), track, "{path:?}: undo");
    fs::write(path, changed).unwrap();
    Ok(())
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let (Some(from), Some(to)) = (args.next(), args.next()) else {
        eprintln!("usage: corpus SOURCE EMPTY_FOLDER");
        std::process::exit(2);
    };
    let (from, to) = (Path::new(&from), Path::new(&to));
    let mut results: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for e in walk(from).audio {
        if !edit::is_mp3(&e.path) {
            continue;
        }
        let copy = to.join(&e.path);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(from.join(&e.path), &copy).unwrap();
        let result = std::panic::catch_unwind(|| one(&copy));
        let text = match result {
            Ok(Ok(())) => "changed and restored".to_owned(),
            Ok(Err(e)) => {
                fs::remove_file(&copy).unwrap();
                format!("refused: {e}")
            }
            Err(_) => "WRONG".to_owned(),
        };
        let name = e.path.to_string_lossy().into_owned();
        results.entry(text).or_default().push(name);
    }
    for (text, files) in &results {
        println!(
            "{:5}  {text}  ({})",
            files.len(),
            files[..files.len().min(5)].join(", ")
        );
    }
    std::process::exit(i32::from(results.contains_key("WRONG")));
}
