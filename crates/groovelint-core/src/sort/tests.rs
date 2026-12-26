use super::*;

/// "path | artist | album | track/total | disc | title | genre"
fn files(list: &[&str]) -> Vec<File> {
    let mut out: Vec<File> = list
        .iter()
        .map(|line| {
            let p: Vec<&str> = line.split('|').map(str::trim).collect();
            let get = |i: usize| p.get(i).filter(|v| !v.is_empty()).map(|v| (*v).to_owned());
            let (number, total) = match p.get(3).unwrap_or(&"").split_once('/') {
                Some((n, t)) => (Some(n.to_owned()), Some(t.to_owned())),
                None => (get(3), None),
            };
            File {
                size: 0,
                added: 0,
                uid: 0,
                sheet: None,
                path: p[0].into(),
                track: Ok(Track {
                    artist: get(1),
                    album: get(2),
                    track_number: number,
                    track_total: total,
                    disc_number: get(4),
                    title: get(5),
                    genre: get(6).or(Some("Techno".into())),
                    date: Some("2021-05-17".into()),
                    ..Track::default()
                }),
            }
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn sorted(list: &[&str]) -> Vec<String> {
    let map = misplaced(&files(list), &Sort::default());
    let mut out: Vec<String> = map
        .iter()
        .map(|(a, b)| format!("{} -> {}", a.display(), b.display()))
        .collect();
    out.sort();
    out
}

#[test]
fn presets_are_valid() {
    for (name, ..) in PRESETS {
        let s = Sort::preset(name).unwrap();
        for example in s.examples().unwrap() {
            assert!(example.ends_with("Morning Sun.mp3"), "{example}");
        }
    }
    let plex = Sort::preset("plex").unwrap().examples().unwrap();
    assert_eq!(plex[1], "Avoure/Aura/203 - Morning Sun.mp3");
}

#[test]
fn albums_and_singles() {
    let list = [
        "x/1.MP3 | A | Big | 1/2 | | One",
        "x/2.mp3 | A | Big | 2/2 | | Two",
        "y/1.mp3 | B | Small | 1/9 | | Three",
        "z.mp3 | C | | | | Four",
        "d/CD1/1.mp3 | D | Two | 1/1 | 1 | Five",
        "d/CD2/1.mp3 | D | Two | 1/1 | 2 | Six",
    ];
    let expected = [
        "d/CD1/1.mp3 -> Techno/D/Two (2021)/CD 1/01 - Five.mp3",
        "d/CD2/1.mp3 -> Techno/D/Two (2021)/CD 2/01 - Six.mp3",
        "x/1.MP3 -> Techno/A/Big (2021)/01 - One.mp3",
        "x/2.mp3 -> Techno/A/Big (2021)/02 - Two.mp3",
        "y/1.mp3 -> Techno/B/B - Three.mp3",
        "z.mp3 -> Techno/C/C - Four.mp3",
    ];
    assert_eq!(sorted(&list), expected);
    // what has been sorted is in the right place
    let again: Vec<String> = list
        .iter()
        .map(|line| {
            let (path, rest) = line.split_once(" | ").unwrap();
            let start = format!("{path} -> ");
            let new = expected.iter().find_map(|e| e.strip_prefix(&start));
            format!("{} | {rest}", new.unwrap())
        })
        .collect();
    let again: Vec<&str> = again.iter().map(String::as_str).collect();
    assert!(sorted(&again).is_empty(), "{:?}", sorted(&again));
}

#[test]
fn one_folder_for_the_whole_album() {
    // one track has another genre and spelling
    let list = [
        "x/1.mp3 | A | Big | 1/3 | | One | House",
        "x/2.mp3 | A | Big | 2/3 | | Two | Techno",
        "x/3.mp3 | A | BIG! | 3/3 | | Three | Techno",
    ];
    let out = sorted(&list);
    let all = out.iter().all(|m| m.contains("-> Techno/A/Big (2021)/"));
    assert!(all && out.len() == 3, "{out:?}");
    let out = sorted(&[
        "a.mp3 | A | | | | One | techno",
        "b.mp3 | B | | | | Two | Techno",
        "c.mp3 | C | | | | Three | Techno",
    ]);
    assert!(out.iter().all(|m| m.contains("-> Techno/")), "{out:?}");
}

fn left(list: &[&str]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let out = plan(
        dir.path(),
        &files(list),
        &Sort::default(),
        Which::Below(Path::new("")),
    )
    .unwrap();
    let text = |(p, why): &(PathBuf, String)| format!("{}: {why}", p.display());
    out.left_out.iter().map(text).collect()
}

#[test]
fn what_stays() {
    assert_eq!(left(&["a.mp3 | A"]), ["a.mp3: no title"]);
    let two = ["a.mp3 | A | | | | X", "b.mp3 | A | | | | x"];
    assert_eq!(
        left(&two),
        ["b.mp3: there would be two files named Techno/A/A - x.mp3"]
    );
    // a file that stays keeps its place
    let list = ["Techno/A/A - X.mp3 | | | | | X", "b.mp3 | A | | | | X"];
    assert_eq!(left(&list).len(), 2);
    let album = [
        "x/1.mp3 | A | Big | 1/3 | | One",
        "x/2.mp3 | A | Big | 2/3 | | Two",
        "x/3.mp3 | A | Big | | | Three",
    ];
    let out = left(&album);
    assert_eq!(out.len(), 3);
    assert_eq!(out[2], "x/3.mp3: no track number");
    assert!(
        out[0].contains("3.mp3 cannot move: no track number"),
        "{out:?}"
    );
    let copies = [
        "flac/1.flac | A | Big | 1/1 | | One",
        "mp3/1.mp3 | A | Big | 1/1 | | One",
    ];
    assert_eq!(
        left(&copies),
        ["mp3/1.mp3: another copy of this album belongs in Techno/A/Big (2021)"]
    );
    let swapped = [
        "Techno/A/A - X.mp3 | A | | | | Y",
        "Techno/A/A - Y.mp3 | A | | | | X",
    ];
    assert_eq!(left(&swapped).len(), 2);
}

#[test]
fn making_room_first() {
    let list = files(&[
        "Techno/A/A - 1.mp3 | A | | | | 2",
        "Techno/A/A - 2.mp3 | A | | | | 3",
        "Techno/A/A - 3.mp3 | A | | | | 4",
    ]);
    let dir = tempfile::tempdir().unwrap();
    let out = plan(
        dir.path(),
        &list,
        &Sort::default(),
        Which::Below(Path::new("")),
    )
    .unwrap();
    let order: Vec<_> = out.plans.iter().map(|p| p.path.to_str().unwrap()).collect();
    assert_eq!(
        order,
        [
            "Techno/A/A - 3.mp3",
            "Techno/A/A - 2.mp3",
            "Techno/A/A - 1.mp3"
        ]
    );
}

#[test]
fn companions_come_along() {
    let dir = tempfile::tempdir().unwrap();
    let list = [
        "In/Big/CD1/1.mp3 | A | Big | 1/1 | 1 | One",
        "In/Big/CD2/1.mp3 | A | Big | 1/1 | 2 | Two",
        "In/mix/x.mp3 | B | | | | X",
        "In/mix/y.mp3 | C | | | | Y",
    ];
    let more = [
        "In/Big/cover.jpg",
        "In/Big/Scans/back.jpg",
        "In/Big/CD1/1.de.lrc",
        "In/Big/CD1/1.log",
        "In/Big/CD1/rip.txt",
        "In/mix/x.lrc",
        "In/mix/notes.txt",
        "In/mix/.DS_Store",
    ];
    let names = list.iter().map(|l| l.split(" | ").next().unwrap());
    for name in names.chain(more) {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }
    let out = plan(
        dir.path(),
        &files(&list),
        &Sort::default(),
        Which::Below(Path::new("In")),
    )
    .unwrap();
    let mut moves: Vec<String> = out
        .plans
        .iter()
        .filter_map(|p| match &p.after {
            Values::Place { place, .. } => Some(format!("{} -> {place}", p.path.display())),
            _ => None,
        })
        .filter(|m| !m.contains(".mp3"))
        .collect();
    moves.sort();
    let big = "Techno/A/Big (2021)";
    assert_eq!(
        moves,
        [
            format!("In/Big/CD1/1.de.lrc -> {big}/CD 1/01 - One.de.lrc"),
            format!("In/Big/CD1/1.log -> {big}/CD 1/01 - One.log"),
            format!("In/Big/CD1/rip.txt -> {big}/CD 1/rip.txt"),
            format!("In/Big/Scans/back.jpg -> {big}/Scans/back.jpg"),
            format!("In/Big/cover.jpg -> {big}/cover.jpg"),
            "In/mix/x.lrc -> Techno/B/B - X.lrc".to_owned(),
        ]
    );
}

#[test]
fn only_some_files() {
    let set = |all: &[&str]| -> HashSet<PathBuf> { all.iter().map(PathBuf::from).collect() };
    let dir = tempfile::tempdir().unwrap();
    let sort = Sort::default();
    let whole = [
        "Techno/X/Y (2021)/01 - T1.mp3 | X | Y | 1/3 | | T1",
        "Techno/X/Y (2021)/02 - T2.mp3 | X | Y | 2/3 | | T2",
        "In/3.mp3 | X | Y | 3/3 | | T3",
    ];
    let go = |list: &[File], which: Which<'_>| {
        let out = plan(dir.path(), list, &sort, which).unwrap();
        let place = |p: &Plan| format!("{} -> {:?}", p.path.display(), p.after);
        let moved: Vec<String> = out.plans.iter().map(place).collect();
        (moved, out.left_out.len())
    };
    let list = files(&whole);
    let new = set(&["In/3.mp3"]);
    let (moved, left) = go(&list, Which::New(&new));
    assert_eq!((moved.len(), left), (1, 0));
    assert!(
        moved[0].contains("Techno/X/Y (2021)/03 - T3.mp3"),
        "{moved:?}"
    );
    // it would be torn apart if the rest is somewhere else
    let mut wrong = whole;
    wrong[0] = "Old/1.mp3 | X | Y | 1/3 | | T1";
    wrong[1] = "Old/2.mp3 | X | Y | 2/3 | | T2";
    assert_eq!(go(&files(&wrong), Which::New(&new)), (vec![], 1));
    // new files in the folder of an album move only with it
    wrong[2] = "Old/3.mp3 | X | Y | 3/3 | | T3";
    let (new, list) = (set(&["Old/3.mp3"]), files(&wrong));
    assert_eq!(go(&list, Which::New(&new)), (vec![], 1));
    assert_eq!(go(&list, Which::Changed(&new)).0.len(), 3);
}
