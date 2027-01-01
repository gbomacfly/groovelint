use crate::t;
use crate::Track;
use lofty::tag::ItemKey;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, PoisonError};

/// The tag fields that can be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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
    /// Any other, by its name.
    Other(Name),
}

/// Name of a field that is not on the list. Upper and lower case do not matter in files,
/// so the first way of writing it counts while the program runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name(&'static [&'static str; 1]);

/// ID of the recording at MusicBrainz in files with ID3v2, and M4A. FLAC and Ogg files
/// call it `MUSICBRAINZ_TRACKID`.
pub(crate) const RECORDING: &str = "MusicBrainz Track Id";

/// The lyrics. In ID3v2 they have a language, like a comment.
const LYRICS: &str = "LYRICS";

const PREFIX: &str = "other:";
const LONGEST_NAME: usize = 60;

/// Pictures and data of programs, which nobody should type.
const HIDDEN: [&str; 4] = ["METADATA_BLOCK_PICTURE", "COVERART", "SERATO_", "ITUN"];

/// But these can be chosen from a list.
const SHOWN: [&str; 3] = ["ITUNESADVISORY", "ITUNESGAPLESS", "ITUNESMEDIATYPE"];

impl Name {
    fn new(name: &str) -> Option<Self> {
        static KNOWN: Mutex<Option<HashMap<String, Name>>> = Mutex::new(None);
        let name = name.trim();
        let low = name.to_ascii_lowercase();
        // what FLAC and Ogg files allow
        let good = |b: u8| (0x20..0x7e).contains(&b) && !b"=<>\"".contains(&b);
        let shown = SHOWN.iter().any(|s| s.eq_ignore_ascii_case(name));
        let hidden = |h: &&str| !shown && low.starts_with(&h.to_ascii_lowercase());
        if name.is_empty()
            || name.len() > LONGEST_NAME
            || !name.bytes().all(good)
            || HIDDEN.iter().any(hidden)
        {
            return None;
        }
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let known = known.get_or_insert_with(HashMap::new);
        let new = || Self(Box::leak(Box::new([&*name.to_owned().leak()])));
        Some(*known.entry(low).or_insert_with(new))
    }

    fn common(self) -> Option<&'static Common> {
        COMMON.iter().find(|c| c.0.eq_ignore_ascii_case(self.0[0]))
    }
}

/// Name, frame in ID3v2 (`TXXX`: by its name), the first version with it, and name in
/// M4A files.
type Common = (
    &'static str,
    &'static [u8; 4],
    u8,
    &'static [&'static [u8; 4]],
);

/// Fields that have a place of their own in MP3 or M4A files.
const COMMON: &[Common] = &[
    ("ALBUMARTISTSORT", b"TSO2", 3, &[b"soaa"]),
    ("ALBUMSORT", b"TSOA", 3, &[b"soal"]),
    ("ARTISTSORT", b"TSOP", 3, &[b"soar"]),
    ("COMPILATION", b"TCMP", 3, &[b"cpil"]),
    ("COMPOSERSORT", b"TSOC", 3, &[b"soco"]),
    ("CONDUCTOR", b"TPE3", 3, &[]),
    ("COPYRIGHT", b"TCOP", 3, &[b"cprt"]),
    ("DISCSUBTITLE", b"TSST", 4, &[]),
    ("ENCODEDBY", b"TENC", 3, &[]),
    ("ENCODERSETTINGS", b"TSSE", 3, &[]),
    ("ISRC", b"TSRC", 3, &[]),
    ("ITUNESADVISORY", b"TXXX", 3, &[b"rtng"]),
    ("ITUNESGAPLESS", b"TXXX", 3, &[b"pgap"]),
    ("ITUNESMEDIATYPE", b"TXXX", 3, &[b"stik"]),
    ("LANGUAGE", b"TLAN", 3, &[]),
    (LYRICS, b"USLT", 3, &[b"\xa9lyr"]),
    ("LYRICIST", b"TEXT", 3, &[]),
    ("MEDIA", b"TMED", 3, &[]),
    ("MOOD", b"TMOO", 4, &[]),
    ("ORIGINALARTIST", b"TOPE", 3, &[]),
    ("SUBTITLE", b"TIT3", 3, &[]),
    ("TITLESORT", b"TSOT", 3, &[b"sonm"]),
];

/// Names and frames of `COMMON`, for those with a frame of their own.
pub(super) fn common() -> impl Iterator<Item = (&'static str, &'static [u8; 4])> {
    let own = COMMON.iter().filter(|c| c.1 != b"TXXX");
    own.map(|c| (c.0, c.1))
}

pub(super) fn common_mp4(id: [u8; 4]) -> Option<&'static str> {
    let mut all = COMMON.iter();
    all.find(|c| c.3.contains(&&id)).map(|c| c.0)
}

/// Whether an entry in an M4A file is a number, or a yes or no.
pub(super) fn number_mp4(id: [u8; 4]) -> bool {
    matches!(&id, b"cpil" | b"pgap" | b"rtng" | b"stik")
}

impl serde::Serialize for Field {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.id())
    }
}

impl<'de> serde::Deserialize<'de> for Field {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let id = std::borrow::Cow::<str>::deserialize(d)?;
        let unknown = || {
            let known: Vec<String> = Self::ALL.iter().map(|f| f.id()).collect();
            let known = known.join(", ");
            serde::de::Error::custom(t!(
                "there is no field `{}`, only {} and `{}NAME`",
                id,
                known,
                PREFIX
            ))
        };
        Self::by_id(&id).ok_or_else(unknown)
    }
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

    /// As in the configuration and the journal: "album_artist", "other:ENERGY".
    pub fn id(self) -> String {
        match self {
            Self::InitialKey => "initial_key".to_owned(),
            Self::Other(n) => format!("{PREFIX}{}", n.0[0]),
            f => f.name().to_lowercase().replace(' ', "_"),
        }
    }

    pub fn by_id(id: &str) -> Option<Self> {
        match id.strip_prefix(PREFIX) {
            Some(name) => Name::new(name).map(Self::Other),
            None => Self::ALL.into_iter().find(|f| f.id() == id),
        }
    }

    /// A field with this name in a file. `None`: it is on the list, or nothing to type.
    pub fn other(name: &str) -> Option<Self> {
        let known = |f: &Self| {
            let same = |n: &str| n.eq_ignore_ascii_case(name.trim());
            same(f.name()) || f.vorbis().iter().chain(f.ape()).any(|n| same(n))
        };
        match Self::ALL.iter().any(known) {
            true => None,
            false => Name::new(name).map(Self::Other),
        }
    }

    /// In ID3v2, this one has a frame for IDs (UFID) and not one for texts.
    pub(super) fn is_recording(self) -> bool {
        matches!(self, Self::Other(n) if n.0[0].eq_ignore_ascii_case(RECORDING))
    }

    /// A long text with line breaks, which is never split.
    pub fn is_lyrics(self) -> bool {
        matches!(self, Self::Other(n) if n.0[0].to_ascii_uppercase().ends_with(LYRICS))
    }

    /// What somebody typed: a field of the list by any of its names, or another one.
    pub fn typed(name: &str) -> Option<Self> {
        let has = |f: &Self| {
            let mut names = f.vorbis().iter().chain(f.ape());
            names.any(|n| n.eq_ignore_ascii_case(name.trim()))
        };
        Self::by_name(name)
            .or_else(|| Self::ALL.into_iter().find(has))
            .or_else(|| Self::other(name))
    }

    /// Names worth offering when somebody adds a field.
    pub fn suggestions() -> impl Iterator<Item = &'static str> {
        let more = [
            "CATALOGNUMBER",
            "BARCODE",
            "ENERGYLEVEL",
            "RATING",
            "WEBSITE",
        ];
        COMMON.iter().map(|c| c.0).chain(more)
    }

    /// People, genres and own fields can have several values.
    pub fn several(self) -> bool {
        !self.is_lyrics()
            && matches!(
                self,
                Self::Artist
                    | Self::AlbumArtist
                    | Self::Genre
                    | Self::Composer
                    | Self::Remixer
                    | Self::Other(_)
            )
    }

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
            Self::Other(n) => n.0[0],
        }
    }

    /// As in patterns and forms: "album_artist", also "albumartist" and "track".
    pub fn by_name(name: &str) -> Option<Self> {
        if name.starts_with(PREFIX) {
            return Self::by_id(name);
        }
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
        // these two have so many names that only the file itself says them all
        !matches!(self, Self::Bpm | Self::InitialKey) && self.slot(&mut Track::default()).is_some()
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
            Self::Bpm => &mut track.bpm,
            Self::InitialKey => &mut track.initial_key,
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
            Self::Bpm => &track.bpm,
            Self::InitialKey => &track.initial_key,
            _ => return None,
        }
        .as_deref()
        .filter(|v| !v.is_empty())
    }

    pub(crate) fn set(self, track: &mut Track, values: &[String]) {
        if let Some(slot) = self.slot(track) {
            let first = values.first().cloned();
            *slot = match self {
                Self::Genre => first.map(|_| values.join("\0")),
                _ => first,
            };
        }
    }

    /// The first that has a value counts.
    pub(crate) fn keys(self) -> &'static [ItemKey] {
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
            Self::Other(_) => &[],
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
            Self::Other(n) => n.common().map_or(b"TXXX", |c| c.1),
        }
    }

    /// How MP3 and M4A files call it, if they have a place of its own for it.
    pub fn places(self) -> (Option<String>, Option<String>) {
        let text = |id: &[u8; 4]| id.iter().map(|b| char::from(*b)).collect::<String>();
        let frame = match self.is_recording() {
            true => *b"UFID",
            false => self.id3v2(),
        };
        let mp3 = (&frame != b"TXXX").then(|| text(&frame));
        (mp3, self.mp4().first().map(|id| text(id)))
    }

    /// The first version of ID3v2 with this frame.
    pub(super) fn since(self) -> u8 {
        match self {
            Self::Other(n) => n.common().map_or(3, |c| c.2),
            _ => 3,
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
            Self::Other(n) => n.0,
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
            Self::Other(n) => n.common().map_or(&[], |c| c.3),
        }
    }

    /// Name of the free-form entry in M4A files.
    pub(super) fn mp4_name(self) -> Option<&'static str> {
        match self {
            Self::Remixer => Some("REMIXER"),
            Self::Label => Some("LABEL"),
            Self::InitialKey => Some("initialkey"),
            Self::Other(n) if n.common().is_none_or(|c| c.3.is_empty()) => Some(n.0[0]),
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
            Self::Other(n) => n.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_fields() {
        for f in Field::ALL {
            assert_eq!(Field::by_id(&f.id()), Some(f));
            assert_eq!(Field::by_name(f.name()), Some(f));
            assert_eq!(Field::typed(f.vorbis()[0]), Some(f));
            assert_eq!(Field::other(f.vorbis()[0]), None);
        }
        assert_eq!(Field::InitialKey.id(), "initial_key");
        let energy = Field::other("Test Energy").unwrap();
        assert_eq!(Field::typed(" test energy"), Some(energy));
        assert_eq!(energy.id(), "other:Test Energy");
        assert_eq!(Field::by_name("other:TEST ENERGY"), Some(energy));
        for bad in [
            "",
            "a=b",
            "Größe",
            "metadata_block_picture",
            "<x>",
            &"x".repeat(61),
        ] {
            assert_eq!(Field::typed(bad), None, "{bad}");
        }
        let fields: Fields = [(energy, vec!["7".to_owned()])].into();
        let text = serde_json::to_string(&fields).unwrap();
        assert_eq!(text, r#"{"other:Test Energy":["7"]}"#);
        assert_eq!(serde_json::from_str::<Fields>(&text).unwrap(), fields);
        assert!(serde_json::from_str::<Fields>(r#"{"artst":[]}"#).is_err());
    }
}
