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
    TrackTotal,
    DiscNumber,
    DiscTotal,
    Genre,
    Date,
    Composer,
    Remixer,
    Label,
    Grouping,
    Bpm,
    InitialKey,
    Comment,
}

/// Values by field. No values mean: the field is empty.
pub type Fields = BTreeMap<Field, Vec<String>>;

impl Field {
    pub const ALL: [Self; 17] = [
        Self::Artist,
        Self::Title,
        Self::Album,
        Self::AlbumArtist,
        Self::TrackNumber,
        Self::TrackTotal,
        Self::DiscNumber,
        Self::DiscTotal,
        Self::Genre,
        Self::Date,
        Self::Composer,
        Self::Remixer,
        Self::Label,
        Self::Grouping,
        Self::Bpm,
        Self::InitialKey,
        Self::Comment,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Title => "title",
            Self::Album => "album",
            Self::AlbumArtist => "album artist",
            Self::TrackNumber => "track number",
            Self::TrackTotal => "track total",
            Self::DiscNumber => "disc number",
            Self::DiscTotal => "disc total",
            Self::Genre => "genre",
            Self::Date => "date",
            Self::Composer => "composer",
            Self::Remixer => "remixer",
            Self::Label => "label",
            Self::Grouping => "grouping",
            Self::Bpm => "BPM",
            Self::InitialKey => "key",
            Self::Comment => "comment",
        }
    }

    /// As in patterns and forms: "album_artist", also "albumartist" and "track".
    pub fn by_name(name: &str) -> Option<Self> {
        let plain = |s: &str| s.replace(['_', ' '], "").to_lowercase();
        let name = match plain(name).as_str() {
            "track" => "tracknumber".to_owned(),
            "disc" => "discnumber".to_owned(),
            "year" => "date".to_owned(),
            n => n.to_owned(),
        };
        Self::ALL.into_iter().find(|f| plain(f.name()) == name)
    }

    /// Whether the scan knows this field, so that the file need not be read.
    pub fn scanned(self) -> bool {
        self.slot(&mut Track::default()).is_some()
    }

    fn slot(self, track: &mut Track) -> Option<&mut Option<String>> {
        Some(match self {
            Self::Artist => &mut track.artist,
            Self::Title => &mut track.title,
            Self::Album => &mut track.album,
            Self::AlbumArtist => &mut track.album_artist,
            Self::TrackNumber => &mut track.track_number,
            Self::TrackTotal => &mut track.track_total,
            Self::DiscNumber => &mut track.disc_number,
            Self::Genre => &mut track.genre,
            Self::Date => &mut track.date,
            _ => return None,
        })
    }

    pub fn of(self, track: &Track) -> Option<&str> {
        match self {
            Self::Artist => &track.artist,
            Self::Title => &track.title,
            Self::Album => &track.album,
            Self::AlbumArtist => &track.album_artist,
            Self::TrackNumber => &track.track_number,
            Self::TrackTotal => &track.track_total,
            Self::DiscNumber => &track.disc_number,
            Self::Genre => &track.genre,
            Self::Date => &track.date,
            _ => return None,
        }
        .as_deref()
        .filter(|v| !v.is_empty())
    }

    pub(super) fn set(self, track: &mut Track, values: &[String]) {
        if let Some(slot) = self.slot(track) {
            let first = values.first().cloned();
            *slot = match self {
                Self::Genre => first.map(|_| values.join("\0")),
                _ => first,
            };
        }
    }

    /// The first that has a value counts.
    pub(super) fn keys(self) -> &'static [ItemKey] {
        match self {
            Self::Artist => &[ItemKey::TrackArtist],
            Self::Title => &[ItemKey::TrackTitle],
            Self::Album => &[ItemKey::AlbumTitle],
            Self::AlbumArtist => &[ItemKey::AlbumArtist],
            Self::TrackNumber => &[ItemKey::TrackNumber],
            Self::TrackTotal => &[ItemKey::TrackTotal],
            Self::DiscNumber => &[ItemKey::DiscNumber],
            Self::DiscTotal => &[ItemKey::DiscTotal],
            Self::Genre => &[ItemKey::Genre],
            Self::Date => &[ItemKey::RecordingDate, ItemKey::Year],
            Self::Composer => &[ItemKey::Composer],
            Self::Remixer => &[ItemKey::Remixer],
            Self::Label => &[ItemKey::Label, ItemKey::Publisher],
            Self::Grouping => &[ItemKey::ContentGroup],
            Self::Bpm => &[ItemKey::Bpm, ItemKey::IntegerBpm],
            Self::InitialKey => &[ItemKey::InitialKey],
            Self::Comment => &[ItemKey::Comment],
        }
    }

    pub(super) fn id3v2(self) -> [u8; 4] {
        *match self {
            Self::Artist => b"TPE1",
            Self::Title => b"TIT2",
            Self::Album => b"TALB",
            Self::AlbumArtist => b"TPE2",
            Self::TrackNumber => b"TRCK",
            Self::TrackTotal => b"TRCK",
            Self::DiscNumber => b"TPOS",
            Self::DiscTotal => b"TPOS",
            Self::Genre => b"TCON",
            Self::Date => b"TDRC",
            Self::Composer => b"TCOM",
            Self::Remixer => b"TPE4",
            Self::Label => b"TPUB",
            Self::Grouping => b"TIT1",
            Self::Bpm => b"TBPM",
            Self::InitialKey => b"TKEY",
            Self::Comment => b"COMM",
        }
    }

    /// Whether the field shares its entry with another one ("4/12"), and whether it
    /// is the second part.
    pub(super) fn half(self) -> Option<bool> {
        match self {
            Self::TrackNumber | Self::DiscNumber => Some(false),
            Self::TrackTotal | Self::DiscTotal => Some(true),
            _ => None,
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
            Self::TrackTotal => &["TRACKTOTAL", "TOTALTRACKS"],
            Self::DiscNumber => &["DISCNUMBER"],
            Self::DiscTotal => &["DISCTOTAL", "TOTALDISCS"],
            Self::Genre => &["GENRE"],
            Self::Date => &["DATE", "YEAR"],
            Self::Composer => &["COMPOSER"],
            Self::Remixer => &["REMIXER", "MIXARTIST"],
            Self::Label => &["LABEL", "ORGANIZATION"],
            Self::Grouping => &["GROUPING"],
            Self::Bpm => &["BPM"],
            Self::InitialKey => &["INITIALKEY", "KEY"],
            Self::Comment => &["COMMENT"],
        }
    }

    /// Names in M4A files; the first one is written. None: see `mp4_name`.
    pub(super) fn mp4(self) -> &'static [&'static [u8; 4]] {
        match self {
            Self::Artist => &[b"\xa9ART"],
            Self::Title => &[b"\xa9nam"],
            Self::Album => &[b"\xa9alb"],
            Self::AlbumArtist => &[b"aART"],
            Self::TrackNumber => &[b"trkn"],
            Self::TrackTotal => &[b"trkn"],
            Self::DiscNumber => &[b"disk"],
            Self::DiscTotal => &[b"disk"],
            Self::Genre => &[b"\xa9gen", b"gnre"],
            Self::Date => &[b"\xa9day"],
            Self::Composer => &[b"\xa9wrt"],
            Self::Remixer => &[],
            Self::Label => &[],
            Self::Grouping => &[b"\xa9grp"],
            Self::Bpm => &[b"tmpo"],
            Self::InitialKey => &[],
            Self::Comment => &[b"\xa9cmt"],
        }
    }

    /// Name of the free-form entry in M4A files.
    pub(super) fn mp4_name(self) -> Option<&'static str> {
        match self {
            Self::Remixer => Some("REMIXER"),
            Self::Label => Some("LABEL"),
            Self::InitialKey => Some("initialkey"),
            _ => None,
        }
    }

    pub(super) fn ape(self) -> &'static [&'static str] {
        match self {
            Self::Artist => &["Artist"],
            Self::Title => &["Title"],
            Self::Album => &["Album"],
            Self::AlbumArtist => &["Album Artist", "Band"],
            Self::TrackNumber => &["Track"],
            Self::TrackTotal => &[],
            Self::DiscNumber => &["Disc"],
            Self::DiscTotal => &[],
            Self::Genre => &["Genre"],
            Self::Date => &["Year"],
            Self::Composer => &["Composer"],
            Self::Remixer => &["MixArtist"],
            Self::Label => &["Label"],
            Self::Grouping => &["Grouping"],
            Self::Bpm => &["BPM"],
            Self::InitialKey => &["Key"],
            Self::Comment => &["Comment"],
        }
    }
}
