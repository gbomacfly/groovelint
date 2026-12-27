//! What tags of other programs mean, and who writes them. Only what is known for sure or
//! nearly so; about everything else, nothing is said.

use crate::n;

/// Texts in English; whoever shows them translates them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct About {
    pub who: &'static str,
    pub what: &'static str,
    /// Where to read more.
    pub link: &'static str,
}

const ITUNES: &str = "https://community.mp3tag.de/t/itunes-special-tags/12409";
const TRAKTOR: &str = "https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html";
const SERATO: &str = "https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html";
const BEATUNES: &str =
    "https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags";
const MIXED: &str = "https://mixedinkey.com/workflows/add-key-and-bpm-tags/";
const GAIN: &str = "https://wiki.hydrogenaud.io/index.php/ReplayGain";
const FRAMES: &str = "https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html";
const MICROSOFT: &str = "https://learn.microsoft.com/en-us/windows/win32/wmp/commonly-used-windows-media-file-attributes";
const PRIMARY: &str = "https://learn.microsoft.com/en-us/windows/win32/wmformat/wm-mediaprimaryid";
const SECONDARY: &str =
    "https://learn.microsoft.com/en-us/windows/win32/wmformat/wm-mediasecondaryid";
const EXIFTOOL: &str = "https://www.exiftool.org/TagNames/ID3.html";

/// Names in lower case. With "*" at the end, everything that begins like this.
const KNOWN: &[(&str, &str, &str, &str)] = &[
    ("traktor4", "Traktor", n!("Beat grid, cue points, waveform and what Traktor knows about the track. groovelint keeps it as it is, unless you set a load marker."), TRAKTOR),
    ("traktorreleasedate", "Traktor", n!("The release date as Traktor shows it."), TRAKTOR),
    ("traktor*", "Traktor", n!("Written by Traktor for itself."), TRAKTOR),
    ("serato*", "Serato", n!("Beat grid, cue points, loops or the waveform for Serato."), SERATO),
    ("energylevel", "Mixed In Key, beaTunes", n!("How energetic a track is, usually from 1 to 10. DJs use it to build up a set."), MIXED),
    ("beatunes_color", "beaTunes", n!("A colour that stands for the sound of the track."), BEATUNES),
    ("beatunes_spectrum", "beaTunes", n!("How strong the track is in several ranges from low to high."), BEATUNES),
    ("beatunes*", "beaTunes", n!("A result of the analysis by beaTunes, so that it need not listen again."), BEATUNES),
    ("keyalgorithm", "beaTunes", n!("With which method the key was found."), BEATUNES),
    ("beatsalgorithm", "beaTunes", n!("With which method the beats were found."), BEATUNES),
    ("bpmalgorithm", "beaTunes", n!("With which method the tempo was found."), BEATUNES),
    ("timesignaturealgorithm", "beaTunes", n!("With which method the time signature was found."), BEATUNES),
    ("beats", "beaTunes", n!("Where the beats are."), BEATUNES),
    ("meter", "beaTunes", n!("The time signature, such as 4/4."), BEATUNES),
    ("similarities", "beaTunes", n!("Which parts of the track are alike."), BEATUNES),
    ("rmsmean", "beaTunes", n!("How loud the track is on average."), BEATUNES),
    ("rmsstandarddeviation", "beaTunes", n!("How much the loudness goes up and down."), BEATUNES),
    ("relativespectralentropymean", "beaTunes", n!("Whether it sounds more like noise (near 1) or like clear tones (near 0)."), BEATUNES),
    ("spectralcentroidmean", "beaTunes", n!("How bright the track sounds: the higher, the more treble."), BEATUNES),
    ("spectralspreadmean", "beaTunes", n!("How widely the sound is spread from low to high."), BEATUNES),
    ("spectralfluctuationpeak", "beaTunes", n!("How strong the rhythm is."), BEATUNES),
    ("spectralnoveltymean", "beaTunes", n!("How often the sound changes."), BEATUNES),
    ("replaygain_track_gain", "ReplayGain", n!("By how much players turn this track up or down, so that all are equally loud. The sound itself is not changed."), GAIN),
    ("replaygain_track_peak", "ReplayGain", n!("The loudest place in the track; 1 is the maximum. It keeps players from distorting when they turn it up."), GAIN),
    ("replaygain_album_gain", "ReplayGain", n!("The same for the whole album, so that quiet tracks on it stay quiet."), GAIN),
    ("replaygain_album_peak", "ReplayGain", n!("The loudest place on the whole album."), GAIN),
    ("replaygain*", "ReplayGain", n!("For playing all tracks equally loud."), GAIN),
    ("mp3gain*", "MP3Gain", n!("MP3Gain has changed the loudness, and can take it back with this."), GAIN),
    ("itunnorm", "iTunes, Apple Music", n!("The loudness for “Sound Check”, so that all tracks are equally loud."), ITUNES),
    ("itunsmpb", "iTunes, Apple Music", n!("How much silence there is at the beginning and the end, for playing without gaps."), ITUNES),
    ("itunpgap", "iTunes, Apple Music", n!("The track belongs to an album without gaps."), ITUNES),
    ("itunes_cddb*", "iTunes, Apple Music", n!("Which CD the track was imported from."), ITUNES),
    ("itun*", "iTunes, Apple Music", n!("Written by iTunes for itself."), ITUNES),
    ("wm/mediaclassprimaryid", "Windows Media Player", n!("Whether it is music, speech or video. Other programs do not need it."), PRIMARY),
    ("wm/mediaclasssecondaryid", "Windows Media Player", n!("More precisely: an audio book, news or sound from a game, for example."), SECONDARY),
    ("wm/*", "Windows Media Player", n!("Written by the Windows Media Player for itself."), MICROSOFT),
    ("averagelevel", "Windows Media Player", n!("How loud the track is on average, for playing all equally loud."), EXIFTOOL),
    ("peakvalue", "Windows Media Player", n!("The loudest place in the track, for playing all equally loud."), EXIFTOOL),
    (
        "popularimeter",
        "",
        n!("The rating in stars and how often the track was played. In front stands who has written it, for example Traktor."),
        FRAMES,
    ),
    ("unsynclyrics", "", n!("The lyrics. Some websites and programs put remarks of their own in here."), FRAMES),
    ("acoustid*", "AcoustID", n!("The fingerprint of the sound, or its number at acoustid.org. Recognizes the track."), "https://acoustid.org"),
    ("musicbrainz*", "MusicBrainz", n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), "https://musicbrainz.org"),
    ("discogs*", "Discogs", n!("Which entry at discogs.com this is."), "https://www.discogs.com"),
    ("songs-db_*", "MediaMonkey", n!("A field of MediaMonkey for your own use."), "https://www.mediamonkey.com"),
];

/// `name`: of a field, or as the file browser lists other data, such as
/// "Comment (iTunNORM)".
pub fn about(name: &str) -> Option<About> {
    let inner = name.split_once(" (").and_then(|(_, n)| n.strip_suffix(')'));
    let name = inner.unwrap_or(name).trim().to_lowercase();
    let fits = |known: &str| match known.strip_suffix('*') {
        Some(start) => name.starts_with(start),
        None => name == known,
    };
    let found = KNOWN.iter().find(|(k, ..)| fits(k))?;
    Some(About {
        who: found.1,
        what: found.2,
        link: found.3,
    })
}

/// `#00b8ff` or `00b8ff`
pub fn is_color(value: &str) -> bool {
    let digits = value.strip_prefix('#').unwrap_or(value);
    digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether a field holds a colour, so that nothing else may get in there.
pub fn holds_color(name: &str, value: &str) -> bool {
    let name = name.to_lowercase();
    name == "beatunes_color"
        || (name.contains("color") || name.contains("colour")) && is_color(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_tags() {
        let who = |n: &str| about(n).map(|a| a.who);
        assert_eq!(who("TRAKTOR4"), Some("Traktor"));
        assert_eq!(who("Comment (iTunNORM)"), Some("iTunes, Apple Music"));
        assert_eq!(who("WM/MediaClassPrimaryID"), Some("Windows Media Player"));
        assert_eq!(who("Serato Markers2"), Some("Serato"));
        assert_eq!(who("beaTunes_COLOR"), Some("beaTunes"));
        assert_eq!(who("my own field"), None);
        assert!(about("beaTunes_COLOR") != about("beaTunes_x"));
        for (name, _, what, link) in KNOWN {
            assert_eq!(*name, name.to_lowercase());
            assert!(!what.is_empty() && link.starts_with("https://"), "{name}");
        }
    }

    #[test]
    fn colors() {
        assert!(holds_color("beaTunes_COLOR", "00b8ff") && is_color("#00B8FF"));
        assert!(holds_color("beaTunes_COLOR", ""));
        assert!(!holds_color("title", "00b8ff") && !holds_color("COLOR", "blue"));
        assert!(!is_color("00b8f") && !is_color("00b8fg") && !is_color("ä0b8f"));
    }
}
