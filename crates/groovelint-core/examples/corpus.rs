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
    let others = edit::others(path)?;
    let wanted: Fields = [
        (Field::Title, vec!["Härtetest – 1".to_owned()]),
        (Field::Comment, vec!["groovelint".to_owned()]),
        (Field::Date, vec!["2021-05-17".to_owned()]),
        (Field::TrackNumber, vec!["7".to_owned()]),
        (Field::Artist, vec!["Ж".to_owned(), "B".to_owned()]),
        (Field::typed("Energy").unwrap(), vec!["7".to_owned()]),
        (Field::typed("COPYRIGHT").unwrap(), vec!["Ä".to_owned()]),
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
    assert_eq!(edit::others(path).unwrap(), others, "{path:?}: undo");
    assert_eq!(read_track(path).unwrap(), track, "{path:?}: undo");
    fs::write(path, changed).unwrap();
    Ok(())
}

/// The same for files of other types, with a cover.
fn other(path: &Path) -> Result<String, String> {
    let original = fs::read(path).map_err(|e| e.to_string())?;
    let track = read_track(path)?;
    let old = edit::read(path, Field::ALL.into_iter())?;
    let others = edit::others(path)?;
    let mut wanted: Fields = Field::ALL
        .into_iter()
        .map(|f| (f, vec!["7".to_owned()]))
        .collect();
    wanted.insert(Field::Title, vec!["Härtetest – 1".to_owned()]);
    wanted.insert(Field::Date, vec!["2021-05-17".to_owned()]);
    wanted.insert(Field::Genre, vec!["Ж".to_owned(), "Techno".to_owned()]);
    wanted.insert(Field::Artist, vec!["Ж".to_owned(), "B".to_owned()]);
    wanted.insert(
        Field::typed("Energy").unwrap(),
        vec!["7".to_owned(), "8".to_owned()],
    );
    wanted.insert(Field::typed("COPYRIGHT").unwrap(), vec!["Ä".to_owned()]);
    let before = edit::read(path, wanted.keys().copied())?;
    if let Err(e) = edit::write(path, 1, &wanted) {
        assert!(fs::read(path).unwrap() == original, "{path:?} was touched");
        return Err(e);
    }
    let pictures = edit::read_pictures(path)?;
    let image = [&b"\xff\xd8\xff\xe0"[..], &[7; 5000]].concat();
    let front = edit::front(path, &image)?;
    let new = edit::Pictures {
        raw: edit::with_front(&pictures.raw, front.clone()),
        area: None,
    };
    edit::write_pictures(path, 1, &new).unwrap();
    assert_eq!(edit::read_pictures(path).unwrap().raw[0], front, "{path:?}");
    assert!(read_track(path).unwrap().embedded_pictures > 0, "{path:?}");
    let changed = fs::read(path).unwrap();
    edit::write_pictures(path, 1, &pictures).unwrap();
    edit::write(path, 1, &before).unwrap_or_else(|e| panic!("{path:?}: undo: {e}"));
    let mut back = edit::read(path, Field::ALL.into_iter()).unwrap();
    let mut old = old;
    let mut again = read_track(path).unwrap();
    for f in [&mut back, &mut old] {
        let date = f.get_mut(&Field::Date).unwrap();
        date.iter_mut().for_each(|d| d.truncate(10)); // ID3v2.3 lacks the seconds
    }
    if again.date != track.date {
        let day = |d: &Option<String>| d.as_ref().unwrap()[..10].to_owned();
        assert_eq!(day(&again.date), day(&track.date));
        again.date.clone_from(&track.date);
    }
    // calculated from the size of the file
    assert!((again.duration_ms - track.duration_ms).abs() < 100);
    again.duration_ms = track.duration_ms;
    assert_eq!(back, old, "{path:?}");
    assert_eq!(edit::others(path).unwrap(), others, "{path:?}: undo");
    assert_eq!(again, track, "{path:?}: undo");
    let same = fs::read(path).unwrap() == original;
    fs::write(path, changed).unwrap();
    let kind = path.extension().unwrap().to_string_lossy().into_owned();
    Ok(match same {
        true => format!("{kind}: changed and restored, the same bytes"),
        false => format!("{kind}: changed and restored"),
    })
}

/// Converts to the other versions of ID3v2 and back.
fn versions(path: &Path) -> Vec<String> {
    let original = fs::read(path).unwrap();
    let Some(old) = edit::id3v2_version(path) else {
        return vec!["no ID3v2".to_owned()];
    };
    let mut out = Vec::new();
    for new in [3, 4].into_iter().filter(|v| *v != old) {
        let convert = || {
            let track = read_track(path)?;
            let fields = edit::read(path, Field::ALL.into_iter());
            let (before, after) = edit::converted(path, new)?;
            edit::write_head(path, 1, &after)?;
            assert_eq!(edit::id3v2_version(path), Some(new), "{path:?}");
            assert!(edit::has_head(path, &after).unwrap(), "{path:?}");
            let now = read_track(path).unwrap();
            assert_eq!(now.title, track.title, "{path:?}");
            fs::copy(path, path.with_extension(format!("v2.{new}.mp3"))).unwrap();
            // a year in the frame of the other version only counts now
            let newer = track.date.is_none() && now.date.is_some();
            if let (Ok(f), false) = (fields, newer) {
                assert_eq!(edit::read(path, Field::ALL.into_iter()).unwrap(), f);
            }
            edit::write_head(path, 1, &before).unwrap_or_else(|e| panic!("{path:?}: undo: {e}"));
            Ok::<_, String>(())
        };
        let result = match convert() {
            Ok(()) => "converted and restored".to_owned(),
            Err(e) => format!("refused: {e}"),
        };
        assert!(fs::read(path).unwrap() == original, "{path:?} differs");
        out.push(format!("v2.{old} to v2.{new} {result}"));
    }
    out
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
        if !edit::supported(&e.path) {
            continue;
        }
        let copy = to.join(&e.path);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(from.join(&e.path), &copy).unwrap();
        let converted = std::panic::catch_unwind(|| versions(&copy));
        for text in converted.unwrap_or_else(|_| vec!["WRONG".to_owned()]) {
            let name = e.path.to_string_lossy().into_owned();
            results.entry(text).or_default().push(name);
        }
        let result = std::panic::catch_unwind(|| match edit::is_mp3(&copy) {
            true => one(&copy).map(|()| "changed and restored".to_owned()),
            false => other(&copy),
        });
        let text = match result {
            Ok(Ok(text)) => text,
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
