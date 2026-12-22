use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::ItemKey;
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
    pub genre: Option<String>,
    pub date: Option<String>,
    pub track_number: Option<String>,
    pub disc_number: Option<String>,
    pub mb_release_id: Option<String>,
    pub embedded_pictures: usize,
    pub duration_ms: u64,
}

pub fn read_track(path: &Path) -> Result<Track, Box<dyn std::error::Error + Send + Sync>> {
    // guess_file_type: trust the content, not the extension
    let file = Probe::open(path)?.guess_file_type()?.read()?;
    let mut track = Track {
        duration_ms: file.properties().duration().as_millis() as u64,
        ..Track::default()
    };
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
        return Ok(track);
    };
    let get = |key: ItemKey| tag.get_string(key).map(str::to_owned);
    track.title = get(ItemKey::TrackTitle);
    track.artist = get(ItemKey::TrackArtist);
    track.album = get(ItemKey::AlbumTitle);
    track.album_artist = get(ItemKey::AlbumArtist);
    track.genre = get(ItemKey::Genre);
    track.date = get(ItemKey::RecordingDate).or_else(|| get(ItemKey::Year));
    track.track_number = get(ItemKey::TrackNumber);
    track.disc_number = get(ItemKey::DiscNumber);
    track.mb_release_id = get(ItemKey::MusicBrainzReleaseId);
    track.embedded_pictures = tag.pictures().len();
    Ok(track)
}
