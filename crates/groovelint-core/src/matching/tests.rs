use super::*;
use crate::album::group;
use crate::Track;

fn cmp(album: &Album<'_>, release: &Release) -> Match {
    compare(album, release, &[])
}

fn ranked(album: &Album<'_>, releases: &[Release]) -> Ranked {
    rank(album, releases, &[])
}

fn file(path: &str, title: &str, number: u32, seconds: i64) -> File {
    let text = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    File {
        path: path.into(),
        track: Ok(Track {
            title: text(title),
            artist: text("Ann"),
            album: text("Aura"),
            track_number: (number > 0).then(|| number.to_string()),
            date: text("2001"),
            duration_ms: seconds * 1000,
            ..Track::default()
        }),
        size: 1,
        added: 0,
        uid: 0,
        sheet: None,
    }
}

fn release(id: &str, group: &str, songs: &[(&str, i64)]) -> Release {
    let song = |(title, s): &(&str, i64)| Song {
        id: format!("t-{title}"),
        recording: format!("r-{title}"),
        title: (*title).to_owned(),
        artist: "Ann".into(),
        artists: vec![("Ann".into(), "a1".into())],
        length_ms: s * 1000,
        ..Song::default()
    };
    Release {
        id: id.into(),
        group: group.into(),
        title: "Aura".into(),
        artist: "Ann".into(),
        artists: vec![("Ann".into(), "a1".into())],
        date: "2001-05-04".into(),
        first_date: "2001".into(),
        label: "Good".into(),
        catalog: "G 1".into(),
        official: true,
        media: vec![Medium {
            format: "CD".into(),
            tracks: songs.iter().map(song).collect(),
        }],
        ..Release::default()
    }
}

const SONGS: [(&str, i64); 4] = [("Sun", 200), ("Moon", 180), ("Stars", 240), ("Rain", 61)];

fn album_files() -> Vec<File> {
    (1..)
        .zip(SONGS)
        .map(|(n, (t, s))| file(&format!("A/{n}.mp3"), t, n, s + 1))
        .collect()
}

#[test]
fn a_clean_album_is_sure() {
    let files = album_files();
    let albums = group(&files);
    let right = release("r1", "g1", &SONGS);
    let m = cmp(&albums[0], &right);
    assert!(m.good && m.score >= 98, "{m:?}");
    assert!(
        m.reasons.iter().all(|(t, _)| *t == Tone::Good),
        "{:?}",
        m.reasons
    );
    let pairs: Vec<_> = m.pairs.iter().map(|p| (p.file, p.song)).collect();
    assert_eq!(pairs, [(0, 0), (1, 1), (2, 2), (3, 3)]);

    // another album of the same name, but other music
    let other = release("r2", "g2", &[("A", 300), ("B", 90), ("C", 10), ("D", 500)]);
    let r = ranked(&albums[0], &[other.clone(), right.clone()]);
    assert_eq!(r.order[0].0, 1);
    assert!(r.sure && !r.editions);
    assert!(!cmp(&albums[0], &other).good);
    // two editions: the album is sure, the edition is not
    let r = ranked(&albums[0], &[right.clone(), release("r3", "g1", &SONGS)]);
    assert!(r.sure && r.editions);
    // two different albums that fit equally well: somebody has to look
    let r = ranked(&albums[0], &[right, release("r3", "g3", &SONGS)]);
    assert!(!r.sure);
    assert!(!ranked(&albums[0], &[]).sure);
}

#[test]
fn wrong_order_and_spelling() {
    let names = ["RAIN", "stars (feat. Bob)", "Moon [2011 Remaster]", "Sun"];
    let lengths = [61, 240, 181, 199];
    let files: Vec<File> = (1..)
        .zip(names.iter().zip(lengths))
        .map(|(n, (t, s))| file(&format!("A/{n}.mp3"), t, 0, s))
        .collect();
    let albums = group(&files);
    let m = cmp(&albums[0], &release("r1", "g1", &SONGS));
    let pairs: Vec<_> = m.pairs.iter().map(|p| (p.file, p.song)).collect();
    assert_eq!(pairs, [(3, 0), (2, 1), (1, 2), (0, 3)]);
    // somebody should look at that
    let place = "4 tracks at another place";
    assert!(m.reasons.iter().any(|(_, r)| r == place), "{m:?}");
    assert!(!m.good && m.score > 80);
}

#[test]
fn other_recordings_and_missing_tracks_are_not_sure() {
    let mut files = album_files();
    let right = release("r1", "g1", &SONGS);
    // the live version is a minute longer
    files[1].track.as_mut().unwrap().duration_ms += 60_000;
    let albums = group(&files);
    let m = cmp(&albums[0], &right);
    assert!(!m.good && m.of_file(1).is_none() && m.of_song(1).is_none());
    let files = album_files();
    // more files than tracks
    let albums = group(&files);
    let m = cmp(&albums[0], &release("r1", "g1", &SONGS[..2]));
    assert!(!m.good && m.pairs.len() == 2);
}

#[test]
fn untagged_files_by_name_and_discs() {
    let mut files: Vec<File> = (1..)
        .zip(SONGS)
        .map(|(n, (t, s))| file(&format!("A/{n:02} - Ann - {t}.mp3"), "", 0, s))
        .collect();
    let albums = group(&files);
    let m = cmp(&albums[0], &release("r1", "g1", &SONGS));
    assert_eq!(m.pairs.len(), 4);
    assert!(m.score > 95, "{m:?}");

    // the same titles on both discs: only the folder tells them apart
    let mut two = release("r1", "g1", &[("Intro", 60), ("Moon", 180)]);
    two.media.push(two.media[0].clone());
    files.clear();
    for d in [2, 1] {
        for (n, (t, s)) in (1..).zip([("Intro", 60), ("Moon", 180)]) {
            files.push(file(&format!("A/CD {d}/{n}.mp3"), t, n, s));
        }
    }
    let albums = group(&files);
    let m = cmp(&albums[0], &two);
    for p in &m.pairs {
        let path = albums[0].files[p.file].path.to_string_lossy().into_owned();
        let disc = if p.song < 2 { "CD 1" } else { "CD 2" };
        assert!(path.contains(disc), "{path} {p:?}");
    }
    assert!(m.good);
}

#[test]
fn names() {
    for (a, b) in [
        ("Größe", "Groesse"),
        ("Größe", "GROSSE"),
        ("Björk", "Bjork"),
        ("Sun (Original Mix)", "Sun"),
        ("Aura - EP", "Aura"),
        ("Sun feat. Bob", "Sun"),
        ("Кино", "Kino"),
        ("東京", "東京"),
        ("Sun 2 (2011 Remaster)", "Sun 2"),
    ] {
        assert!(alike(a, b) > 0.95, "{a} {b} {}", alike(a, b));
    }
    for (a, b) in [
        ("Sun (Bob Remix)", "Sun"),
        ("Sun (Live)", "Sun"),
        ("Sun", "Moon"),
        ("Step", "St"),
        ("A long name, Part 1", "A long name, Part 2"),
        ("Aura (Epilogue)", "Aura"),
    ] {
        assert!(alike(a, b) < 0.9, "{a} {b} {}", alike(a, b));
    }
    // nothing breaks at odd characters
    for t in ["", "(", "[)", "İ feat. x", "ß (", "𝔄(ep", "()"] {
        alike(t, "x (feat. y)");
        assert!((alike(t, t) - 1.0).abs() < 1e-9);
    }
}

#[test]
fn assignment_is_the_best_one() {
    // compared with trying all ways
    let mut seed = 7u64;
    let mut random = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 40) as f64 / f64::from(1 << 24)
    };
    fn best(cost: &[Vec<f64>], used: &mut Vec<bool>, row: usize) -> f64 {
        if row == cost.len() {
            return 0.0;
        }
        let mut least = f64::INFINITY;
        for j in 0..used.len() {
            if !used[j] {
                used[j] = true;
                least = least.min(cost[row][j] + best(cost, used, row + 1));
                used[j] = false;
            }
        }
        least
    }
    for n in 0..300 {
        let (rows, columns) = (1 + n % 4, 4 + n % 3);
        let cost: Vec<Vec<f64>> = (0..rows)
            .map(|_| (0..columns).map(|_| random()).collect())
            .collect();
        let found = assign(&cost);
        let different: BTreeSet<_> = found.iter().collect();
        assert_eq!(different.len(), rows);
        let sum: f64 = found.iter().enumerate().map(|(i, j)| cost[i][*j]).sum();
        let least = best(&cost, &mut vec![false; columns], 0);
        assert!((sum - least).abs() < 1e-9);
    }
}

#[test]
fn what_is_already_said() {
    let s = |v: &[&str]| v.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>();
    let none: [(String, String); 0] = [];
    assert!(says(Field::TrackNumber, &s(&["03"]), &s(&["3"]), &none));
    assert!(!says(Field::TrackNumber, &s(&["A3"]), &s(&["3"]), &none));
    assert!(says(Field::Date, &s(&["2001-05-04"]), &s(&["2001"]), &none));
    assert!(!says(
        Field::Date,
        &s(&["2001"]),
        &s(&["2001-05-04"]),
        &none
    ));
    let names = [
        ("Ann".to_owned(), String::new()),
        ("Bob".to_owned(), String::new()),
    ];
    assert!(says(
        Field::Artist,
        &s(&["Ann", "Bob"]),
        &s(&["Ann & Bob"]),
        &names
    ));
    assert!(!says(
        Field::Artist,
        &s(&["Ann", "Cat"]),
        &s(&["Ann & Bob"]),
        &names
    ));
}

#[test]
fn incomplete_albums() {
    let names = [
        "Sun", "Moon", "Stars", "Rain", "Wind", "Snow", "Fog", "Hail",
    ];
    let songs: Vec<(&str, i64)> = names.into_iter().zip((200..).step_by(7)).collect();
    let right = release("r1", "g1", &songs);
    let some = |numbers: &[usize], total: &str| -> Vec<File> {
        let one = |n: &usize| {
            let (title, s) = songs[n - 1];
            let mut f = file(&format!("A/{n}.mp3"), title, *n as u32, s);
            f.track.as_mut().unwrap().track_total = (!total.is_empty()).then(|| total.to_owned());
            f
        };
        numbers.iter().map(one).collect()
    };
    let has = |m: &Match, t: &str| m.reasons.iter().any(|(_, r)| r.contains(t));

    // three of eight are enough if they fit in every way
    let files = some(&[2, 5, 7], "");
    let albums = group(&files);
    assert_eq!(
        size(&albums[0]),
        Size {
            tracks: 0,
            least: 7
        }
    );
    let m = cmp(&albums[0], &right);
    assert!(m.good && m.score >= 90 && m.score < 100, "{m:?}");
    assert!(has(&m, "5 tracks of 8 missing here"), "{:?}", m.reasons);
    // a single with two of them is something else
    let single = release("r2", "g2", &songs[1..3]);
    let r = ranked(&albums[0], &[single, right.clone()]);
    assert!(r.sure && r.order[0].0 == 1);
    // a whole EP, or the first three of the album?
    let files = some(&[1, 2, 3], "");
    let albums = group(&files);
    let ep = &songs[..3];
    assert!(!ranked(&albums[0], &[release("r3", "g3", ep), right.clone()]).sure);

    // two or one only if the tags know how many there are
    for numbers in [&[2, 5][..], &[5]] {
        let files = some(numbers, "");
        assert!(!cmp(&group(&files)[0], &right).good);
        let files = some(numbers, "8");
        let albums = group(&files);
        assert_eq!(
            size(&albums[0]),
            Size {
                tracks: 8,
                least: *numbers.last().unwrap()
            }
        );
        let m = cmp(&albums[0], &right);
        assert!(
            m.good && has(&m, "number of tracks in your tags is the same"),
            "{m:?}"
        );
        // with a bonus track it is another edition
        let mut more = songs.clone();
        more.push(("Bonus", 99));
        let m = cmp(&albums[0], &release("r4", "g1", &more));
        assert!(
            !m.good && has(&m, "Your tags say 8 tracks, this release has 9"),
            "{m:?}"
        );
    }
    // a single of the same name as the album
    let files = some(&[1], "8");
    let albums = group(&files);
    let single = release("r5", "g5", &songs[..1]);
    let r = ranked(&albums[0], &[single, right.clone()]);
    assert!(r.sure && r.order[0].0 == 1, "{:?}", r.order);

    // one wrong length, title or place, and somebody has to look
    let change: [fn(&mut Track); 3] = [
        |t| t.duration_ms += 7_000,
        |t| t.title = Some("Moon (Bob Remix)".into()),
        |t| t.track_number = Some("4".into()),
    ];
    for c in change {
        let mut files = some(&[2, 5, 7], "8");
        c(files[0].track.as_mut().unwrap());
        assert!(!cmp(&group(&files)[0], &right).good);
    }
}

#[test]
fn sizes() {
    let make = |all: &[(&str, u32, &str)]| -> Vec<File> {
        let one = |(folder, n, total): &(&str, u32, &str)| {
            let mut f = file(&format!("A/{folder}{n}.mp3"), "x", *n, 60);
            f.track.as_mut().unwrap().track_total =
                (!total.is_empty()).then(|| (*total).to_owned());
            f
        };
        all.iter().map(one).collect()
    };
    let size = |all: &[(&str, u32, &str)]| {
        let files = make(all);
        let s = size(&group(&files)[0]);
        (s.tracks, s.least)
    };
    assert_eq!(size(&[("", 1, ""), ("", 2, "")]), (2, 2));
    assert_eq!(size(&[("", 1, ""), ("", 4, "")]), (0, 4));
    assert_eq!(size(&[("", 1, "9"), ("", 4, "9")]), (9, 4));
    // tags that contradict each other or themselves
    assert_eq!(size(&[("", 1, "9"), ("", 4, "8")]), (0, 4));
    assert_eq!(size(&[("", 1, "3"), ("", 4, "3")]), (0, 4));
    let two = [("CD 1/", 1, "2"), ("CD 1/", 2, "2"), ("CD 2/", 1, "3")];
    assert_eq!(size(&two), (5, 3));
    // the first disc is missing
    assert_eq!(size(&[("CD 2/", 1, "3"), ("CD 2/", 2, "3")]).0, 0);
    // counted through
    let through = [
        ("CD 1/", 1, ""),
        ("CD 1/", 2, ""),
        ("CD 2/", 3, ""),
        ("CD 2/", 4, ""),
    ];
    assert_eq!(size(&through), (4, 4));
}

#[test]
fn recognized_by_sound() {
    // no tags, and names that say nothing
    let mut files = album_files();
    for (i, f) in files.iter_mut().enumerate() {
        f.path = format!("Rip/track_{}.mp3", ["c", "a", "d", "b"][i]).into();
        f.track = Ok(Track {
            duration_ms: SONGS[i].1 * 1000,
            ..Track::default()
        });
    }
    let right = release("r1", "g1", &SONGS);
    let albums = group(&files);
    let album = &albums[0];
    assert!(!cmp(album, &right).good);
    let of = |f: &&File| {
        let i = files.iter().position(|x| x.path == f.path).unwrap();
        vec!["other".to_owned(), format!("r-{}", SONGS[i].0)]
    };
    let heard: Vec<Heard> = album.files.iter().map(of).collect();
    let m = compare(album, &right, &heard);
    assert!(m.good && m.pairs.len() == 4, "{m:?}");
    for p in &m.pairs {
        assert!(heard[p.file][1] == format!("r-{}", SONGS[p.song].0));
    }
    // one that sounds like something else
    let mut wrong = heard.clone();
    wrong[0] = vec!["other".into()];
    assert!(!compare(album, &right, &wrong).good);
    // the live version of a track is another length
    let mut live = right.clone();
    live.media[0].tracks[0].length_ms += 90_000;
    assert!(!compare(album, &live, &heard).good);
}
