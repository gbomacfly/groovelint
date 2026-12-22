use groovelint_core::{read_track, Track};
use groovelint_testlib::generate::{generate, Album, Defect, Kind, Manifest, Options, ALL_DEFECTS};
use groovelint_testlib::probe::probe;
use std::fs;
use std::path::{Path, PathBuf};

fn options(tracks: usize, seed: u64) -> Options {
    Options {
        tracks,
        seed,
        defect_percent: 60,
    }
}

/// Absolute paths of all audio files.
fn audio(root: &Path) -> Vec<PathBuf> {
    let found = groovelint_core::walk(root).audio;
    found.iter().map(|e| root.join(&e.path)).collect()
}

fn tracks(root: &Path, album: &Album) -> Vec<Track> {
    audio(&root.join(&album.path))
        .iter()
        .filter_map(|f| read_track(f).ok())
        .collect()
}

/// Every defect in the manifest must be visible in the files, and every album
/// without one must be clean. Otherwise the ground truth is worthless.
#[test]
fn manifest_matches_files() {
    let dir = tempfile::tempdir().unwrap();
    let m = generate(dir.path(), &options(3000, 7)).unwrap();
    assert!(m.tracks >= 3000);
    assert_eq!(audio(dir.path()).len(), m.tracks);
    for d in ALL_DEFECTS {
        assert!(m.albums.iter().any(|a| a.defect == Some(*d)), "no {d:?}");
    }
    for f in ["mp3", "flac", "m4a", "opus"] {
        assert!(m.albums.iter().any(|a| a.format == f), "no {f}");
    }

    for a in &m.albums {
        let t = tracks(dir.path(), a);
        let cover = dir.path().join(&a.path).join("cover.jpg");
        let found = [
            (
                Defect::CoverMissing,
                !cover.exists() && t.iter().all(|t| t.embedded_pictures == 0),
            ),
            (
                Defect::CoverTooSmall,
                cover.exists() && image::image_dimensions(&cover).unwrap() == (120, 120),
            ),
            (
                Defect::AlbumArtistMissing,
                t.iter().all(|t| t.album_artist.is_none()),
            ),
            (Defect::DateMissing, t.iter().all(|t| t.date.is_none())),
            (Defect::GenreMissing, t.iter().all(|t| t.genre.is_none())),
            (
                Defect::GenreVariant,
                t.iter()
                    .all(|t| t.genre.as_deref().is_some_and(|g| g.ends_with(' '))),
            ),
            (
                Defect::TitleWhitespace,
                t.iter()
                    .any(|t| t.title.as_deref().is_some_and(|s| s != s.trim())),
            ),
            (
                Defect::TitleHtmlEntity,
                t.iter()
                    .any(|t| t.title.as_deref().is_some_and(|s| s.contains("&amp;"))),
            ),
            (Defect::TrackGap, has_gap(&t) && t.len() == a.tracks),
            (
                Defect::AlbumTitleInconsistent,
                t.iter().any(|x| x.album != t[0].album),
            ),
            (Defect::CorruptFile, t.len() == a.tracks - 1),
        ];
        for (defect, present) in found {
            assert_eq!(
                present,
                a.defect == Some(defect),
                "{defect:?} in {}",
                a.path
            );
        }
        if a.kind == Kind::MultiDisc {
            assert!(t.iter().any(|t| t.disc_number.as_deref() == Some("2")));
        }
        assert!(t
            .iter()
            .all(|t| t.duration_ms > 2900 && t.duration_ms < 3200));
    }
}

fn has_gap(t: &[Track]) -> bool {
    !t.iter().any(|t| {
        t.track_number.as_deref() == Some("2") && t.disc_number.as_deref().unwrap_or("1") == "1"
    })
}

#[test]
fn same_seed_same_library() {
    let (a, b, c) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let ma = generate(a.path(), &options(200, 1)).unwrap();
    let mb = generate(b.path(), &options(200, 1)).unwrap();
    let mc = generate(c.path(), &options(200, 2)).unwrap();
    assert_eq!(ma, mb);
    assert_ne!(ma, mc);
    for f in audio(a.path()) {
        let rel = f.strip_prefix(a.path()).unwrap();
        let other = b.path().join(rel);
        // compare tags, not bytes: lofty writes ID3v2 frames in varying order
        assert_eq!(read_track(&f).ok(), read_track(&other).ok());
    }
}

#[test]
fn refuses_to_touch_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("real.mp3"), b"music").unwrap();
    assert!(generate(dir.path(), &options(10, 1)).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn probe_survives_corrupt_files_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let m: Manifest = generate(dir.path(), &options(1500, 3)).unwrap();
    let corrupt = m
        .albums
        .iter()
        .filter(|a| a.defect == Some(Defect::CorruptFile))
        .count();
    assert!(corrupt > 0);
    let before: Vec<_> = audio(dir.path())
        .iter()
        .map(|f| fs::read(f).unwrap())
        .collect();
    let r = probe(dir.path());
    let after: Vec<_> = audio(dir.path())
        .iter()
        .map(|f| fs::read(f).unwrap())
        .collect();
    assert_eq!((r.files, r.unreadable), (m.tracks, corrupt));
    assert!(before == after);
}
