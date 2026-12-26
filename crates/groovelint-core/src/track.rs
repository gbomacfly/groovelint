use crate::edit::Field;
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag, TagType};
use serde::Serialize;
use std::path::Path;

/// The tag fields the rules will work on. Values are kept exactly as stored:
/// stray spaces or HTML entities are findings, so they must not be cleaned here.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Track {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    /// Several are separated by [`crate::genre::SEPARATOR`].
    pub genre: Option<String>,
    pub date: Option<String>,
    pub track_number: Option<String>,
    pub track_total: Option<String>,
    pub disc_number: Option<String>,
    pub mb_release_id: Option<String>,
    pub bpm: Option<String>,
    pub initial_key: Option<String>,
    pub embedded_pictures: i64,
    /// Shorter side of the largest embedded picture in pixels, 0 if unknown.
    pub embedded_pixels: i64,
    pub duration_ms: i64,
    /// Artist or album artist have more than one value, here is only the first.
    pub several: bool,
}

/// Reads the tags of one file. A parser panic on a damaged file is reported as
/// an error like any other, so one file can never end a scan.
pub fn read_track(path: &Path) -> Result<Track, String> {
    match std::panic::catch_unwind(|| read(path)) {
        Ok(result) => result.map_err(|e| e.to_string()),
        Err(_) => Err("the tag parser crashed on this file".to_owned()),
    }
}

fn read(path: &Path) -> Result<Track, Box<dyn std::error::Error + Send + Sync>> {
    // guess_file_type: trust the content, not the extension
    let file = Probe::open(path)?.guess_file_type()?.read()?;
    let mut track = Track {
        duration_ms: file.properties().duration().as_millis() as i64,
        ..Track::default()
    };
    let Some(tag) = main_tag(&file) else {
        return Ok(track);
    };
    let get = |key: ItemKey| {
        let text = tag.get_string(key).filter(|t| !t.is_empty());
        text.map(str::to_owned)
    };
    track.title = get(ItemKey::TrackTitle);
    track.artist = get(ItemKey::TrackArtist);
    track.album = get(ItemKey::AlbumTitle);
    track.album_artist = get(ItemKey::AlbumArtist);
    track.several = [ItemKey::TrackArtist, ItemKey::AlbumArtist]
        .into_iter()
        .any(|key| {
            let mut all = tag.get_strings(key).filter(|t| !t.is_empty());
            let first = all.next();
            all.any(|t| Some(t) != first)
        });
    let genres: Vec<&str> = tag
        .get_strings(ItemKey::Genre)
        .filter(|g| !g.is_empty())
        .collect();
    track.genre = (!genres.is_empty()).then(|| genres.join("\0"));
    track.date = get(ItemKey::RecordingDate)
        .or_else(|| get(ItemKey::Year))
        .filter(|d| says_something(Field::Date, d));
    track.track_number = get(ItemKey::TrackNumber);
    track.track_total = get(ItemKey::TrackTotal);
    track.disc_number = get(ItemKey::DiscNumber);
    track.mb_release_id = get(ItemKey::MusicBrainzReleaseId);
    let first = |field: Field| field.keys().iter().find_map(|k| get(*k));
    (track.bpm, track.initial_key) = match (tag.tag_type(), file.file_type()) {
        // not every name in APE tags is known there
        (TagType::Ape, _) => {
            let all = crate::edit::read(path, [Field::Bpm, Field::InitialKey].into_iter())?;
            let one = |f: Field| all.get(&f).and_then(|v| v.first()).cloned();
            (one(Field::Bpm), one(Field::InitialKey))
        }
        (_, FileType::Mp4) => (
            first(Field::Bpm).or_else(|| crate::edit::mp4_bpm(path)),
            first(Field::InitialKey),
        ),
        _ => (first(Field::Bpm), first(Field::InitialKey)),
    };
    let ape = images_of_ape(tag, path);
    let own = tag.pictures().iter().map(|p| p.data());
    let images: Vec<&[u8]> = own.chain(ape.iter().map(Vec::as_slice)).collect();
    track.embedded_pictures = images.len() as i64;
    let sides = images.iter();
    let sides = sides.filter_map(|i| shorter_side(imagesize::blob_size(i)));
    track.embedded_pixels = sides.max().unwrap_or(0);
    Ok(track)
}

/// The tag that counts: the usual one for this kind of file, otherwise APE before the
/// shorter ID3v1.
pub(crate) fn main_tag(file: &TaggedFile) -> Option<&Tag> {
    let ape = || file.tag(TagType::Ape);
    file.primary_tag().or_else(ape).or_else(|| file.first_tag())
}

fn images_of_ape(tag: &Tag, path: &Path) -> Vec<Vec<u8>> {
    match tag.tag_type() {
        TagType::Ape => crate::edit::ape_images(path),
        _ => Vec::new(),
    }
}

/// Empty values and the year 0, which some programs write for "unknown", are none.
pub(crate) fn says_something(field: Field, value: &str) -> bool {
    !value.is_empty() && (field != Field::Date || !value.trim_matches('0').is_empty())
}

fn shorter_side(size: imagesize::ImageResult<imagesize::ImageSize>) -> Option<i64> {
    size.ok().map(|s| s.width.min(s.height) as i64)
}

/// Shorter side of an image file in pixels; reads the header only.
pub fn cover_size(path: &Path) -> i64 {
    shorter_side(imagesize::size(path)).unwrap_or(0)
}

/// The first embedded picture.
pub fn embedded_cover(path: &Path) -> Option<Vec<u8>> {
    let read = || {
        let file = Probe::open(path)
            .ok()?
            .guess_file_type()
            .ok()?
            .read()
            .ok()?;
        let tag = main_tag(&file)?;
        let own = tag.pictures().first().map(|p| p.data().to_vec());
        own.or_else(|| images_of_ape(tag, path).into_iter().next())
    };
    std::panic::catch_unwind(read).ok().flatten()
}
