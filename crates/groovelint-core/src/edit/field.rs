use crate::Track;
use lofty::tag::ItemKey;
use std::collections::BTreeMap;

/// The tag fields that can be changed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Artist,
    Title,
    Album,
    AlbumArtist,
    TrackNumber,
    Genre,
}

/// Values by field. No values mean: the field is empty.
pub type Fields = BTreeMap<Field, Vec<String>>;

impl Field {
    pub const ALL: [Self; 6] = [
        Self::Artist,
        Self::Title,
        Self::Album,
        Self::AlbumArtist,
        Self::TrackNumber,
        Self::Genre,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Title => "title",
            Self::Album => "album",
            Self::AlbumArtist => "album artist",
            Self::TrackNumber => "track number",
            Self::Genre => "genre",
        }
    }

    pub fn of(self, track: &Track) -> Option<&str> {
        match self {
            Self::Artist => &track.artist,
            Self::Title => &track.title,
            Self::Album => &track.album,
            Self::AlbumArtist => &track.album_artist,
            Self::TrackNumber => &track.track_number,
            Self::Genre => &track.genre,
        }
        .as_deref()
        .filter(|v| !v.is_empty())
    }

    pub(super) fn set(self, track: &mut Track, values: &[String]) {
        let first = values.first().cloned();
        match self {
            Self::Artist => track.artist = first,
            Self::Title => track.title = first,
            Self::Album => track.album = first,
            Self::AlbumArtist => track.album_artist = first,
            Self::TrackNumber => track.track_number = first,
            Self::Genre => track.genre = first.map(|_| values.join("\0")),
        }
    }

    pub(super) fn key(self) -> ItemKey {
        match self {
            Self::Artist => ItemKey::TrackArtist,
            Self::Title => ItemKey::TrackTitle,
            Self::Album => ItemKey::AlbumTitle,
            Self::AlbumArtist => ItemKey::AlbumArtist,
            Self::TrackNumber => ItemKey::TrackNumber,
            Self::Genre => ItemKey::Genre,
        }
    }

    pub(super) fn id3v2(self) -> [u8; 4] {
        *match self {
            Self::Artist => b"TPE1",
            Self::Title => b"TIT2",
            Self::Album => b"TALB",
            Self::AlbumArtist => b"TPE2",
            Self::TrackNumber => b"TRCK",
            Self::Genre => b"TCON",
        }
    }

    /// Names in FLAC, Ogg Vorbis and Opus; the first one is written.
    pub(super) fn vorbis(self) -> &'static [&'static str] {
        match self {
            Self::Artist => &["ARTIST"],
            Self::Title => &["TITLE"],
            Self::Album => &["ALBUM"],
            Self::AlbumArtist => &["ALBUMARTIST", "ALBUM ARTIST", "ALBUM_ARTIST"],
            Self::TrackNumber => &["TRACKNUMBER"],
            Self::Genre => &["GENRE"],
        }
    }

    /// Names in M4A files; the first one is written.
    pub(super) fn mp4(self) -> &'static [&'static [u8; 4]] {
        match self {
            Self::Artist => &[b"\xa9ART"],
            Self::Title => &[b"\xa9nam"],
            Self::Album => &[b"\xa9alb"],
            Self::AlbumArtist => &[b"aART"],
            Self::TrackNumber => &[b"trkn"],
            Self::Genre => &[b"\xa9gen", b"gnre"],
        }
    }

    pub(super) fn ape(self) -> &'static [&'static str] {
        match self {
            Self::Artist => &["Artist"],
            Self::Title => &["Title"],
            Self::Album => &["Album"],
            Self::AlbumArtist => &["Album Artist", "Band"],
            Self::TrackNumber => &["Track"],
            Self::Genre => &["Genre"],
        }
    }
}
