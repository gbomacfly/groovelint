//! What the tags in music files mean, who writes them, and what may be in them. Only what
//! is known for sure or nearly so; about everything else, nothing is said.

use crate::i18n::tr;
use crate::listen::Key;
use crate::{n, t};
use regex::Regex;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Texts in English; whoever shows them translates them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct About {
    /// A readable name. Empty where many fields share an entry.
    pub label: &'static str,
    /// The program. Empty for what belongs to none.
    pub who: &'static str,
    pub what: &'static str,
    /// Where to read more.
    pub link: &'static str,
    pub rule: Rule,
}

/// A value and its name. No name: the value says it all.
pub type Options = &'static [(&'static str, &'static str)];

/// What may be in a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Any,
    /// Only one of these.
    Choice(Options),
    /// One of the 24 keys, in several notations.
    Key,
    /// Two capital letters, as MusicBrainz names countries.
    Country,
    /// Six hexadecimal digits.
    Color,
    Form(Form),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form {
    /// For the whole value, whether in capital letters or not. Browsers have to
    /// understand it as well. Empty: everything is fine.
    pub pattern: &'static str,
    /// What is wrong if it does not fit.
    pub hint: &'static str,
    /// Values worth offering.
    pub offers: Options,
}

const fn form(pattern: &'static str, hint: &'static str) -> Rule {
    Rule::Form(Form {
        pattern,
        hint,
        offers: &[],
    })
}

const NUMBER: Rule = form(r"\d+", n!("This should be a whole number."));
const DATE: Rule = form(
    r"\d{4}(-(0[1-9]|1[0-2])(-(0[1-9]|[12]\d|3[01])(T.*)?)?)?",
    n!("This should be a year or a date, such as 2015, 2015-03 or 2015-03-27."),
);
const YEAR: Rule = form(
    r"\d{4}",
    n!("This should be a year with four digits, such as 2015."),
);
const TEMPO: Rule = form(
    r"[1-9]\d{0,2}(\.\d+)?",
    n!("This should be a number up to 999, such as 128 or 127.98."),
);
const CODE: Rule = form(
    r"[a-z]{2}-?[a-z0-9]{3}-?\d{2}-?\d{5}",
    n!("An ISRC has twelve characters: two letters, three letters or digits, and seven digits, such as DEA341500123."),
);
const BARCODE: Rule = form(
    r"\d{8}|\d{12,14}",
    n!("A barcode has 8, 12, 13 or 14 digits and nothing else."),
);
const ASIN: Rule = form(
    r"[a-z0-9]{10}",
    n!("An ASIN has ten letters or digits, such as B000002UAL."),
);
const ID: Rule = form(
    r"[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}([/;,] ?[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12})*",
    n!("Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9."),
);
const WEB: Rule = form(
    r"https?://[^\s]+",
    n!("This should be an address that begins with http:// or https://."),
);
const DECIBEL: Rule = form(
    r"[+-]?\d+(\.\d+)? ?dB",
    n!("This should be a number with dB, such as -7.35 dB."),
);
const PEAK: Rule = form(r"\d+(\.\d+)?", n!("This should be a number such as 0.988."));
const RATING: Rule = form(
    r"0(\.\d+)?|1(\.0+)?",
    n!("This should be a number from 0 to 1, such as 0.8."),
);
/// As the Windows Media Player, MusicBee and MediaMonkey count.
const STARS: Rule = Rule::Choice(&[
    ("1", "★"),
    ("13", "½"),
    ("54", "★½"),
    ("64", "★★"),
    ("118", "★★½"),
    ("128", "★★★"),
    ("186", "★★★½"),
    ("196", "★★★★"),
    ("242", "★★★★½"),
    ("255", "★★★★★"),
]);
const STARS_TRAKTOR: Rule = Rule::Choice(&[
    ("51", "★"),
    ("102", "★★"),
    ("153", "★★★"),
    ("204", "★★★★"),
    ("255", "★★★★★"),
]);
const METER: Rule = form(
    r"\d{1,2}/\d{1,2}",
    n!("This should be a time signature such as 4/4."),
);
const SPOKEN: Rule = Rule::Form(Form {
    pattern: "[a-z]{3}",
    hint: n!("A language has three letters, such as eng or deu."),
    offers: &[
        ("ara", n!("Arabic")),
        ("zho", n!("Chinese")),
        ("ces", n!("Czech")),
        ("dan", n!("Danish")),
        ("nld", n!("Dutch")),
        ("eng", n!("English")),
        ("fin", n!("Finnish")),
        ("fra", n!("French")),
        ("deu", n!("German")),
        ("ell", n!("Greek")),
        ("heb", n!("Hebrew")),
        ("hun", n!("Hungarian")),
        ("isl", n!("Icelandic")),
        ("gle", n!("Irish")),
        ("ita", n!("Italian")),
        ("jpn", n!("Japanese")),
        ("kor", n!("Korean")),
        ("lat", n!("Latin")),
        ("nor", n!("Norwegian")),
        ("pol", n!("Polish")),
        ("por", n!("Portuguese")),
        ("rus", n!("Russian")),
        ("spa", n!("Spanish")),
        ("swe", n!("Swedish")),
        ("tur", n!("Turkish")),
        ("ukr", n!("Ukrainian")),
        ("zxx", n!("No lyrics")),
        ("mul", n!("Several languages")),
    ],
});
const RELEASE: Rule = Rule::Form(Form {
    pattern: "(album|single|ep|broadcast|other|compilation|soundtrack|spokenword|interview|audiobook|audio drama|live|remix|dj-mix|mixtape/street|demo|field recording)(/ ?(album|single|ep|broadcast|other|compilation|soundtrack|spokenword|interview|audiobook|audio drama|live|remix|dj-mix|mixtape/street|demo|field recording))*",
    hint: n!("MusicBrainz knows album, single, ep, broadcast and other, and with them for example compilation, live, remix or dj-mix. Separate several with a semicolon."),
    offers: &[
        ("album", ""), ("single", ""), ("ep", ""), ("broadcast", ""), ("other", ""), ("album; compilation", ""),
        ("album; live", ""), ("album; remix", ""), ("album; dj-mix", ""), ("album; soundtrack", ""),
    ],
});
const MEDIA: Rule = Rule::Form(Form {
    pattern: "",
    hint: "",
    offers: &[
        ("CD", ""),
        ("Digital Media", ""),
        ("Vinyl", ""),
        ("12\" Vinyl", ""),
        ("7\" Vinyl", ""),
        ("Cassette", ""),
        ("CD-R", ""),
        ("SACD", ""),
        ("DVD", ""),
        ("DVD-Audio", ""),
        ("Blu-ray", ""),
        ("MiniDisc", ""),
    ],
});

const YES_NO: Rule = Rule::Choice(&[("1", n!("Yes")), ("0", n!("No"))]);
const ENERGY: Rule = Rule::Choice(&[
    ("1", ""),
    ("2", ""),
    ("3", ""),
    ("4", ""),
    ("5", ""),
    ("6", ""),
    ("7", ""),
    ("8", ""),
    ("9", ""),
    ("10", ""),
]);
const ADVISORY: Rule = Rule::Choice(&[
    ("0", n!("Not stated")),
    ("1", n!("Explicit")),
    ("2", n!("Clean version")),
    ("4", n!("Explicit (old value)")),
]);
const MEDIATYPE: Rule = Rule::Choice(&[
    ("0", n!("Film (old value)")),
    ("1", n!("Music")),
    ("2", n!("Audio book")),
    ("6", n!("Music video")),
    ("9", n!("Film")),
    ("10", n!("TV show")),
    ("11", n!("Booklet")),
    ("14", n!("Ringtone")),
    ("21", "Podcast"),
    ("23", "iTunes U"),
]);
const STATUS: Rule = Rule::Choice(&[
    ("official", n!("Official")),
    ("promotion", n!("Promotion")),
    ("bootleg", n!("Bootleg")),
    (
        "pseudo-release",
        n!("Pseudo-release, such as a translation"),
    ),
    ("withdrawn", n!("Withdrawn")),
    ("expunged", n!("Deleted afterwards")),
    ("cancelled", n!("Cancelled")),
]);
const SCRIPT: Rule = Rule::Choice(&[
    ("Latn", n!("Latin letters")),
    ("Arab", n!("Arabic")),
    ("Cyrl", n!("Cyrillic")),
    ("Deva", n!("Devanagari")),
    ("Grek", n!("Greek")),
    ("Hebr", n!("Hebrew")),
    ("Hans", n!("Chinese, simplified")),
    ("Hant", n!("Chinese, traditional")),
    ("Jpan", n!("Japanese")),
    ("Kore", n!("Korean")),
    ("Thai", n!("Thai")),
    ("Qaaa", n!("Several scripts")),
]);
const ACCOUNT: Rule = Rule::Choice(&[("0", "iTunes"), ("1", "AOL")]);
const STORE: Rule = Rule::Choice(&[
    ("143441", n!("United States")),
    ("143442", n!("France")),
    ("143443", n!("Germany")),
    ("143444", n!("United Kingdom")),
    ("143445", n!("Austria")),
    ("143446", n!("Belgium")),
    ("143447", n!("Finland")),
    ("143448", n!("Greece")),
    ("143449", n!("Ireland")),
    ("143450", n!("Italy")),
    ("143451", n!("Luxembourg")),
    ("143452", n!("Netherlands")),
    ("143453", n!("Portugal")),
    ("143454", n!("Spain")),
    ("143455", n!("Canada")),
    ("143456", n!("Sweden")),
    ("143457", n!("Norway")),
    ("143458", n!("Denmark")),
    ("143459", n!("Switzerland")),
    ("143460", n!("Australia")),
    ("143461", n!("New Zealand")),
    ("143462", n!("Japan")),
]);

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
const PICARD: &str = "https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html";
const ISRC: &str = "https://isrc.ifpi.org/";
const LANGUAGES: &str = "https://www.loc.gov/standards/iso639-2/php/code_list.php";
const SCRIPTS: &str = "https://www.unicode.org/iso15924/iso15924-codes.html";
const FORMAT: &str = "https://musicbrainz.org/doc/Release/Format";
const KIND: &str = "https://musicbrainz.org/doc/Release_Group/Type";
const RELEASES: &str = "https://musicbrainz.org/doc/Release";
const IDS: &str = "https://musicbrainz.org/doc/MusicBrainz_Identifier";
const ACOUSTID: &str = "https://acoustid.org";
const DISCOGS: &str = "https://www.discogs.com";
const WIKIPEDIA: &str = "https://www.wikipedia.org";
const BEATPORT: &str = "https://www.beatport.com";
const MP4: &str = "https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata";
const FFMPEG: &str = "https://ffmpeg.org/ffmpeg-formats.html";
const FMPS: &str = "https://www.freedesktop.org/wiki/Specifications/free-media-player-specs/";
const MONKEY: &str = "https://www.mediamonkey.com";

/// Name, who writes it, readable name, what it says, link and rule. With "*" at the end of
/// the name, everything that begins like this; the first one that fits counts.
type Entry = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Rule,
);

const KNOWN: &[(&str, &[Entry])] = &[
    (n!("Main fields"), &[
        ("title", "", n!("Title"), n!("The name of the track, with the version, such as “Strings of Life (Remix)”."), PICARD, Rule::Any),
        ("artist", "", n!("Artist"), n!("Who plays the track. Several names are separated with a semicolon."), PICARD, Rule::Any),
        ("album", "", n!("Album"), n!("The name of the album or the single."), PICARD, Rule::Any),
        ("album artist", "", n!("Album artist"), n!("Whose album it is, the same in all of its tracks. “Various Artists” for a compilation."), PICARD, Rule::Any),
        ("track number", "", n!("Track number"), n!("Which track of the disc it is, counted from the first one."), FRAMES, NUMBER),
        ("track total", "", n!("Track total"), n!("How many tracks the disc has."), FRAMES, NUMBER),
        ("disc number", "", n!("Disc number"), n!("Which disc of a set it is."), FRAMES, NUMBER),
        ("disc total", "", n!("Disc total"), n!("How many discs the set has."), FRAMES, NUMBER),
        ("genre", "", n!("Genre"), n!("The kind of music. Several genres are separated with a semicolon."), FRAMES, Rule::Any),
        ("date", "", n!("Date"), n!("When this edition came out: the year, or the whole date."), PICARD, DATE),
        ("composer", "", n!("Composer"), n!("Who has written the music."), PICARD, Rule::Any),
        ("remixer", "", n!("Remixer"), n!("Who has made this version."), PICARD, Rule::Any),
        ("label", "", n!("Label"), n!("The record company."), PICARD, Rule::Any),
        ("grouping", "", n!("Grouping"), n!("For parts that belong together, or for whatever you like. Some DJ programs show it."), FRAMES, Rule::Any),
        ("bpm", "", n!("BPM"), n!("The tempo in beats per minute. M4A files only take whole numbers."), FRAMES, TEMPO),
        ("key", "", n!("Musical key"), n!("The key of the music, as notes, on the Camelot wheel or as Open Key. DJs mix tracks whose keys fit together."), MIXED, Rule::Key),
        ("comment", "", n!("Comment"), n!("Whatever you like. DJ programs also write key and energy in here."), FRAMES, Rule::Any),
        ("ID3v1 Comment", "", n!("Comment from ID3v1"), n!("The comment of the old tag at the end of the file. A program has copied it when it read the tags."), "https://id3.org/ID3v1", Rule::Any),
    ]),
    (n!("More fields"), &[
        ("ALBUMARTISTSORT", "", n!("Album artist for sorting"), n!("How the name is sorted, such as “Beatles, The”."), PICARD, Rule::Any),
        ("ALBUMSORT", "", n!("Album for sorting"), n!("How the title is sorted, such as “Wall, The”."), PICARD, Rule::Any),
        ("ARTISTSORT", "", n!("Artist for sorting"), n!("How the name is sorted, such as “Beatles, The”."), PICARD, Rule::Any),
        ("COMPOSERSORT", "", n!("Composer for sorting"), n!("How the name is sorted, such as “Beatles, The”."), PICARD, Rule::Any),
        ("TITLESORT", "", n!("Title for sorting"), n!("How the title is sorted, such as “Wall, The”."), PICARD, Rule::Any),
        ("ENGINEER", "", n!("Engineer"), n!("Who has recorded the music."), PICARD, Rule::Any),
        ("ARRANGER", "", n!("Arranger"), n!("Who has arranged the music."), PICARD, Rule::Any),
        ("MIXER", "", n!("Mixing engineer"), n!("Who has mixed the recording."), PICARD, Rule::Any),
        ("DJMIXER", "", n!("DJ of the mix"), n!("Who has mixed the tracks into one another."), PICARD, Rule::Any),
        ("ORIGINALLYRICIST", "", n!("Original lyricist"), n!("Who wrote the lyrics first, in a cover version."), PICARD, Rule::Any),
        ("WORK", "", n!("Work"), n!("The whole piece of classical music, such as a symphony."), PICARD, Rule::Any),
        ("MOVEMENTNAME", "", n!("Movement"), n!("The name of the part of a classical piece."), PICARD, Rule::Any),
        ("MOVEMENT", "", n!("Number of the movement"), n!("Which part of a classical piece it is, such as 2 or 2/4."), PICARD, Rule::Any),
        ("GRP1", "iTunes, Apple Music", n!("Grouping in iTunes"), n!("The grouping as newer versions of iTunes store it."), FRAMES, Rule::Any),
        ("SHOW", "", n!("Podcast or TV series"), n!("The name of the podcast or of the TV series."), PICARD, Rule::Any),
        ("SHOWSORT", "", n!("Podcast or TV series for sorting"), n!("How the name is sorted, such as “Beatles, The”."), PICARD, Rule::Any),
        ("PodcastCategory", "", n!("Podcast: category"), n!("What the podcast is about."), FRAMES, Rule::Any),
        ("PodcastDescription", "", n!("Podcast: description"), n!("What the episode is about."), FRAMES, Rule::Any),
        ("PodcastID", "", n!("Podcast: ID"), n!("The number of the episode."), FRAMES, Rule::Any),
        ("PodcastKeywords", "", n!("Podcast: keywords"), n!("Words for finding the podcast."), FRAMES, Rule::Any),
        ("PodcastUrl", "", n!("Podcast: address"), n!("Where new episodes come from."), FRAMES, WEB),
        ("PRODUCER", "", n!("Producer"), n!("Who has produced the music."), PICARD, Rule::Any),
        ("DESCRIPTION", "", n!("Description"), n!("A text about the file."), PICARD, Rule::Any),
        ("CONDUCTOR", "", n!("Conductor"), n!("Who conducts the orchestra."), PICARD, Rule::Any),
        ("COPYRIGHT", "", n!("Copyright"), n!("Who owns the rights. It begins with the year, such as “2015 Drumcode”."), FRAMES, Rule::Any),
        ("COMPILATION", "", n!("Compilation"), n!("Whether the track belongs to an album with various artists. iTunes and many players then keep the album together."), PICARD, YES_NO),
        ("DISCSUBTITLE", "", n!("Title of the disc"), n!("The name of a single disc within a set."), PICARD, Rule::Any),
        ("ENCODEDBY", "", n!("Encoded by"), n!("The person or the program that made the file. Websites often put their name in here."), FRAMES, Rule::Any),
        ("ENCODERSETTINGS", "", n!("Encoder"), n!("The program that made the file, and its settings."), FRAMES, Rule::Any),
        ("ISRC", "", n!("ISRC"), n!("The number of this recording all over the world: country, owner, year and a number."), ISRC, CODE),
        ("LANGUAGE", "", n!("Language"), n!("The language of the lyrics as three letters."), LANGUAGES, SPOKEN),
        ("LYRICS", "", n!("Lyrics"), n!("The lyrics. Some websites and programs put remarks of their own in here."), FRAMES, Rule::Any),
        ("LYRICIST", "", n!("Lyricist"), n!("Who has written the lyrics."), PICARD, Rule::Any),
        ("MEDIA", "", n!("Medium"), n!("What the music was sold on."), FORMAT, MEDIA),
        ("MOOD", "", n!("Mood"), n!("How the track feels, in your own words."), PICARD, Rule::Any),
        ("ORIGINALARTIST", "", n!("Original artist"), n!("Who played it first, in a cover version."), PICARD, Rule::Any),
        ("ORIGINALALBUM", "", n!("Original album"), n!("The album on which the track came out first."), PICARD, Rule::Any),
        ("SUBTITLE", "", n!("Subtitle"), n!("What is added to the title, such as “Live in Berlin”."), PICARD, Rule::Any),
    ]),
    (n!("The file itself"), &[
        ("ORIGINALDATE", "", n!("First release"), n!("When the music came out for the first time, also if this is a later edition."), PICARD, DATE),
        ("original release date", "", n!("First release"), n!("When the music came out for the first time, also if this is a later edition."), PICARD, DATE),
        ("OriginalReleaseDate", "", n!("First release"), n!("When the music came out for the first time, also if this is a later edition."), FRAMES, DATE),
        ("ORIGINALYEAR", "", n!("Year of the first release"), n!("When the music came out for the first time, also if this is a later edition."), PICARD, YEAR),
        ("ReleaseDate", "", n!("Release date"), n!("When this edition came out."), FRAMES, DATE),
        ("release date", "", n!("Release date"), n!("When this edition came out."), FRAMES, DATE),
        ("TaggingTime", "", n!("Time of tagging"), n!("When the tags were written."), FRAMES, Rule::Any),
        ("Tagging time", "", n!("Time of tagging"), n!("When the tags were written."), FRAMES, Rule::Any),
        ("EncodingTime", "", n!("Time of encoding"), n!("When the file was made."), FRAMES, Rule::Any),
        ("Length", "", n!("Length"), n!("How long the track is, in thousandths of a second."), FRAMES, Rule::Any),
        ("FileType", "", n!("File type"), n!("In which format the sound is stored."), FRAMES, Rule::Any),
        ("OriginalFileName", "", n!("Original file name"), n!("What the file was called once."), FRAMES, Rule::Any),
        ("OriginalMediaType", "", n!("Medium"), n!("What the music was sold on."), FRAMES, Rule::Any),
        ("OriginalAlbumTitle", "", n!("Original album"), n!("The album on which the track came out first."), FRAMES, Rule::Any),
        ("AudioFileUrl", "", n!("Website of the file"), n!("A page on the internet about this file."), FRAMES, WEB),
        ("AudioSourceUrl", "", n!("Website of the source"), n!("Where the sound comes from."), FRAMES, WEB),
        ("PublisherUrl", "", n!("Website of the label"), n!("The page of the record company on the internet."), FRAMES, WEB),
        ("publisher url", "", n!("Website of the label"), n!("The page of the record company on the internet."), FRAMES, WEB),
        ("CopyrightUrl", "", n!("Website about the rights"), n!("Where the terms of use are."), FRAMES, WEB),
        ("WXXX*", "", n!("Website"), n!("An address on the internet, perhaps with a name of its own. Websites often advertise themselves in here."), FRAMES, WEB),
        ("URL", "", n!("Website"), n!("An address on the internet, with a name of its own."), PICARD, WEB),
        ("file webpage url", "", n!("Website of the file"), n!("A page on the internet about this file."), FRAMES, WEB),
        ("WEBSITE", "", n!("Website of the artist"), n!("The page of the artist on the internet."), PICARD, WEB),
        ("USER", "", n!("Terms of use"), n!("What you may do with the file. Websites often put their name in here."), FRAMES, Rule::Any),
        ("USER - Terms of use", "", n!("Terms of use"), n!("What you may do with the file. Websites often put their name in here."), FRAMES, Rule::Any),
        ("PCNT", "", n!("Play counter"), n!("How often the track was played."), FRAMES, NUMBER),
        ("MCDI", "", n!("Table of contents of the CD"), n!("With it, programs recognize the CD from which the track comes."), FRAMES, Rule::Any),
        ("RVA2*", "", n!("Loudness"), n!("By how much players turn this track up or down, so that all are equally loud."), FRAMES, Rule::Any),
        ("UFID*", "", n!("ID"), n!("The number of the track in a database."), FRAMES, Rule::Any),
        ("Popularimeter (traktor*", "Traktor", n!("Rating in Traktor"), n!("The stars in Traktor."), TRAKTOR, STARS_TRAKTOR),
        ("Popularimeter*", "", n!("Rating"), n!("The rating in stars. Every program has its own, and its name stands behind this one."), FRAMES, STARS),
        ("Comment (*", "", n!("Comment with a description"), n!("A program or a website has put it in here, in addition to your own comment."), FRAMES, Rule::Any),
        ("Lyrics (*", "", n!("Lyrics with a description"), n!("A program or a website has put them in here, in addition to the lyrics."), FRAMES, Rule::Any),
        ("CommercialInformationUrl", "", n!("Website for buying"), n!("Where the track can be bought."), FRAMES, WEB),
        ("PaymentUrl", "", n!("Website for paying"), n!("Where the track can be paid for."), FRAMES, WEB),
        ("RadioStation", "", n!("Radio station"), n!("The internet radio from which the recording comes."), FRAMES, Rule::Any),
        ("RadioStationOwner", "", n!("Owner of the radio station"), n!("Who runs the internet radio."), FRAMES, Rule::Any),
        ("RadioStationUrl", "", n!("Website of the radio station"), n!("The page of the internet radio."), FRAMES, WEB),
        ("FILEOWNER", "", n!("Owner of the file"), n!("To whom the file belongs. Websites often put their name in here."), FRAMES, Rule::Any),
        ("PRODUCEDNOTICE", "", n!("Notice about the production"), n!("Who owns the rights to the recording. It begins with the year."), FRAMES, Rule::Any),
        ("UNSYNCEDLYRICS", "", n!("Lyrics"), n!("The lyrics. Some websites and programs put remarks of their own in here."), FRAMES, Rule::Any),
        ("UnsyncLyrics", "", n!("Lyrics"), n!("The lyrics. Some websites and programs put remarks of their own in here."), FRAMES, Rule::Any),
    ]),
    (n!("The release"), &[
        ("CATALOGNUMBER", "", n!("Catalog number"), n!("The number that the record company gave to this release."), PICARD, Rule::Any),
        ("Catalog #", "", n!("Catalog number"), n!("The number that the record company gave to this release."), PICARD, Rule::Any),
        ("CATALOG#", "", n!("Catalog number"), n!("The number that the record company gave to this release."), PICARD, Rule::Any),
        ("BARCODE", "", n!("Barcode"), n!("The number below the barcode on the cover."), PICARD, BARCODE),
        ("ASIN", "Amazon", n!("ASIN"), n!("The number of the album at Amazon."), PICARD, ASIN),
        ("SCRIPT", "", n!("Script"), n!("The letters in which the titles are written."), SCRIPTS, SCRIPT),
        ("ARTISTS", "", n!("Artists, one by one"), n!("Every artist on its own, while “Artist” has them as they stand on the cover."), PICARD, Rule::Any),
        ("Artist Credit", "", n!("Artist as on the cover"), n!("The name as it is written on this release."), PICARD, Rule::Any),
        ("Album Artist Credit", "", n!("Album artist as on the cover"), n!("The name as it is written on this release."), PICARD, Rule::Any),
        ("RELEASETYPE", "", n!("Kind of release"), n!("Whether it is an album, a single or an EP, and whether it is a compilation or live."), KIND, RELEASE),
        ("MusicBrainz Album Type", "MusicBrainz", n!("Kind of release"), n!("Whether it is an album, a single or an EP, and whether it is a compilation or live."), KIND, RELEASE),
        ("RELEASESTATUS", "", n!("Status of the release"), n!("Whether the record company has released it itself."), RELEASES, STATUS),
        ("MusicBrainz Album Status", "MusicBrainz", n!("Status of the release"), n!("Whether the record company has released it itself."), RELEASES, STATUS),
        ("RELEASECOUNTRY", "", n!("Country of the release"), n!("Where this edition came out."), RELEASES, Rule::Country),
        ("MusicBrainz Album Release Country", "MusicBrainz", n!("Country of the release"), n!("Where this edition came out."), RELEASES, Rule::Country),
    ]),
    (n!("Databases"), &[
        ("MusicBrainz Track Id", "MusicBrainz", n!("MusicBrainz: recording"), n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, ID),
        ("MUSICBRAINZ_TRACKID", "MusicBrainz", n!("MusicBrainz: recording"), n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, ID),
        ("MusicBrainz Release Track Id", "MusicBrainz", n!("MusicBrainz: track on the release"), n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, ID),
        ("MUSICBRAINZ_RELEASETRACKID", "MusicBrainz", n!("MusicBrainz: track on the release"), n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, ID),
        ("MusicBrainz Album Id", "MusicBrainz", n!("MusicBrainz: release"), n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, ID),
        ("MUSICBRAINZ_ALBUMID", "MusicBrainz", n!("MusicBrainz: release"), n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, ID),
        ("MusicBrainz Release Group Id", "MusicBrainz", n!("MusicBrainz: release group"), n!("All editions of an album together at musicbrainz.org."), IDS, ID),
        ("MUSICBRAINZ_RELEASEGROUPID", "MusicBrainz", n!("MusicBrainz: release group"), n!("All editions of an album together at musicbrainz.org."), IDS, ID),
        ("MusicBrainz Artist Id", "MusicBrainz", n!("MusicBrainz: artist"), n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, ID),
        ("MUSICBRAINZ_ARTISTID", "MusicBrainz", n!("MusicBrainz: artist"), n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, ID),
        ("MusicBrainz Album Artist Id", "MusicBrainz", n!("MusicBrainz: album artist"), n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, ID),
        ("MUSICBRAINZ_ALBUMARTISTID", "MusicBrainz", n!("MusicBrainz: album artist"), n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, ID),
        ("MusicBrainz*", "MusicBrainz", "", n!("Which entry at musicbrainz.org this is. With it, nobody has to search again."), IDS, Rule::Any),
        ("Acoustid Id", "AcoustID", n!("AcoustID"), n!("The number under which acoustid.org knows the sound of the track."), ACOUSTID, ID),
        ("ACOUSTID_ID", "AcoustID", n!("AcoustID"), n!("The number under which acoustid.org knows the sound of the track."), ACOUSTID, ID),
        ("Acoustid*", "AcoustID", "", n!("The fingerprint of the sound, or its number at acoustid.org. Recognizes the track."), ACOUSTID, Rule::Any),
        ("MusicIP PUID", "MusicIP", n!("MusicIP PUID"), n!("The number of the sound at MusicIP, which no longer exists. AcoustID has taken its place."), PICARD, ID),
        ("Discogs*", "Discogs", "", n!("Which entry at discogs.com this is."), DISCOGS, Rule::Any),
        ("URL_DISCOGS_RELEASE_SITE", "Discogs", n!("Discogs: release"), n!("The page of this release at discogs.com."), DISCOGS, WEB),
        ("URL_WIKIPEDIA_RELEASE_SITE", "Wikipedia", n!("Wikipedia: release"), n!("The page of this release at Wikipedia."), WIKIPEDIA, WEB),
        ("URL_OFFICIAL_ARTIST_SITE", "", n!("Website of the artist"), n!("The page of the artist on the internet."), PICARD, WEB),
        ("http://tunecortex.com", "beaTunes", n!("TuneCortex ID"), n!("The number of the track in the database of beaTunes."), BEATUNES, Rule::Any),
        ("TuneCortex", "beaTunes", n!("TuneCortex ID"), n!("The number of the track in the database of beaTunes."), BEATUNES, Rule::Any),
        ("http://www.cddb.com/id3/taginfo1.html", "Gracenote", n!("Gracenote ID"), n!("The number of the track at Gracenote, once CDDB."), FRAMES, Rule::Any),
        ("http://www.beatport.com", "Beatport", n!("Beatport ID"), n!("The number of the track at Beatport."), BEATPORT, Rule::Any),
    ]),
    (n!("DJ programs"), &[
        ("TRAKTOR4", "Traktor", n!("Traktor"), n!("Beat grid, cue points, waveform and what Traktor knows about the track. groovelint keeps it as it is, unless you set a load marker."), TRAKTOR, Rule::Any),
        ("traktor@native-instruments.de", "Traktor", n!("Traktor, old version"), n!("Cue points and what an old version of Traktor knew about the track."), TRAKTOR, Rule::Any),
        ("TraktorReleaseDate", "Traktor", n!("Release date in Traktor"), n!("The release date as Traktor shows it."), TRAKTOR, Rule::Any),
        ("TraktorRemixer", "Traktor", n!("Remixer in Traktor"), n!("Who has made this version, as Traktor shows it."), TRAKTOR, Rule::Any),
        ("TraktorPeakDB", "Traktor", n!("Peak in Traktor"), n!("The loudest place in the track, as Traktor has measured it."), TRAKTOR, Rule::Any),
        ("TraktorPerceivedDB", "Traktor", n!("Loudness in Traktor"), n!("How loud the track seems, as Traktor has measured it."), TRAKTOR, Rule::Any),
        ("TraktorID", "Traktor", n!("Traktor ID"), n!("The number of the track in Traktor."), TRAKTOR, Rule::Any),
        ("Traktor*", "Traktor", "", n!("Written by Traktor for itself."), TRAKTOR, Rule::Any),
        ("Serato Autotags", "Serato", n!("Serato: tempo and gain"), n!("The tempo and the gain that Serato has found."), SERATO, Rule::Any),
        ("Serato BeatGrid", "Serato", n!("Serato: beat grid"), n!("Where the beats are, for Serato."), SERATO, Rule::Any),
        ("Serato Markers_", "Serato", n!("Serato: cue points"), n!("Cue points, loops and the colour of the track, for Serato."), SERATO, Rule::Any),
        ("Serato Markers2", "Serato", n!("Serato: cue points (new)"), n!("Cue points, loops and the colour of the track, for Serato."), SERATO, Rule::Any),
        ("Serato Overview", "Serato", n!("Serato: waveform"), n!("The waveform of the whole track, for Serato."), SERATO, Rule::Any),
        ("Serato Analysis", "Serato", n!("Serato: analysis"), n!("Which version of Serato has analysed the track."), SERATO, Rule::Any),
        ("Serato Offsets_", "Serato", n!("Serato: places in the file"), n!("Written by Serato for itself, so that it finds its way in the file."), SERATO, Rule::Any),
        ("SeratoGain", "Serato", n!("Serato: gain"), n!("By how much Serato turns this track up or down, so that all are equally loud."), SERATO, Rule::Any),
        ("Serato*", "Serato", "", n!("Beat grid, cue points, loops or the waveform for Serato."), SERATO, Rule::Any),
        ("PCDJ*", "PCDJ", n!("PCDJ"), n!("Cue points and the loudness for the DJ program PCDJ."), FRAMES, Rule::Any),
        ("EnergyLevel", "Mixed In Key, beaTunes", n!("Energy"), n!("How energetic a track is, from 1 to 10. DJs use it to build up a set."), MIXED, ENERGY),
        ("ENERGY", "Mixed In Key, beaTunes", n!("Energy"), n!("How energetic a track is, from 1 to 10. DJs use it to build up a set."), MIXED, ENERGY),
        ("Initial key", "", n!("Musical key"), n!("The key of the music, as notes, on the Camelot wheel or as Open Key. DJs mix tracks whose keys fit together."), MIXED, Rule::Key),
        ("BPM (beats per minute)", "", n!("BPM"), n!("The tempo in beats per minute. M4A files only take whole numbers."), FRAMES, TEMPO),
    ]),
    (n!("beaTunes"), &[
        ("fBPM", "beaTunes", n!("BPM, exact"), n!("The tempo with its decimals, for programs that only know whole numbers otherwise."), BEATUNES, TEMPO),
        ("fBPMQuality", "beaTunes", n!("BPM, how sure"), n!("How sure beaTunes is about the tempo."), BEATUNES, Rule::Any),
        ("Tuning", "beaTunes", n!("Tuning"), n!("How high the track is tuned, compared to the usual A with 440 Hz."), BEATUNES, Rule::Any),
        ("TuningAlgorithm", "beaTunes", n!("Method for the tuning"), n!("With which method the tuning was found."), BEATUNES, Rule::Any),
        ("beaTunes_COLOR", "beaTunes", n!("Colour"), n!("A colour that stands for the sound of the track."), BEATUNES, Rule::Color),
        ("beaTunes_SPECTRUM", "beaTunes", n!("Spectrum"), n!("How strong the track is in several ranges from low to high."), BEATUNES, Rule::Any),
        ("beaTunes*", "beaTunes", "", n!("A result of the analysis by beaTunes, so that it need not listen again."), BEATUNES, Rule::Any),
        ("KeyAlgorithm", "beaTunes", n!("Method for the key"), n!("With which method the key was found."), BEATUNES, Rule::Any),
        ("BeatsAlgorithm", "beaTunes", n!("Method for the beats"), n!("With which method the beats were found."), BEATUNES, Rule::Any),
        ("BPMAlgorithm", "beaTunes", n!("Method for the BPM"), n!("With which method the tempo was found."), BEATUNES, Rule::Any),
        ("TimeSignatureAlgorithm", "beaTunes", n!("Method for the time signature"), n!("With which method the time signature was found."), BEATUNES, Rule::Any),
        ("Beats", "beaTunes", n!("Beats"), n!("Where the beats are."), BEATUNES, Rule::Any),
        ("Meter", "beaTunes", n!("Time signature"), n!("The time signature, such as 4/4."), BEATUNES, METER),
        ("Similarities", "beaTunes", n!("Similar parts"), n!("Which parts of the track are alike."), BEATUNES, Rule::Any),
        ("RMSMean", "beaTunes", n!("Loudness, average"), n!("How loud the track is on average."), BEATUNES, Rule::Any),
        ("RMSStandardDeviation", "beaTunes", n!("Loudness, changes"), n!("How much the loudness goes up and down."), BEATUNES, Rule::Any),
        ("RelativeSpectralEntropyMean", "beaTunes", n!("Noise or tones"), n!("Whether it sounds more like noise (near 1) or like clear tones (near 0)."), BEATUNES, Rule::Any),
        ("SpectralCentroidMean", "beaTunes", n!("Brightness"), n!("How bright the track sounds: the higher, the more treble."), BEATUNES, Rule::Any),
        ("SpectralSpreadMean", "beaTunes", n!("Width of the sound"), n!("How widely the sound is spread from low to high."), BEATUNES, Rule::Any),
        ("SpectralFluctuationPeak", "beaTunes", n!("Strength of the rhythm"), n!("How strong the rhythm is."), BEATUNES, Rule::Any),
        ("SpectralNoveltyMean", "beaTunes", n!("Changes in the sound"), n!("How often the sound changes."), BEATUNES, Rule::Any),
    ]),
    (n!("Loudness"), &[
        ("REPLAYGAIN_TRACK_GAIN", "ReplayGain", n!("Loudness of the track"), n!("By how much players turn this track up or down, so that all are equally loud. The sound itself is not changed."), GAIN, DECIBEL),
        ("REPLAYGAIN_TRACK_PEAK", "ReplayGain", n!("Peak of the track"), n!("The loudest place in the track; 1 is the maximum. It keeps players from distorting when they turn it up."), GAIN, PEAK),
        ("REPLAYGAIN_ALBUM_GAIN", "ReplayGain", n!("Loudness of the album"), n!("The same for the whole album, so that quiet tracks on it stay quiet."), GAIN, DECIBEL),
        ("REPLAYGAIN_ALBUM_PEAK", "ReplayGain", n!("Peak of the album"), n!("The loudest place on the whole album."), GAIN, PEAK),
        ("ReplayGain*", "ReplayGain", "", n!("For playing all tracks equally loud."), GAIN, Rule::Any),
        ("MP3Gain*", "MP3Gain", "", n!("MP3Gain has changed the loudness, and can take it back with this."), GAIN, Rule::Any),
    ]),
    (n!("iTunes and Apple Music"), &[
        ("iTunNORM", "iTunes, Apple Music", n!("Sound Check"), n!("The loudness for “Sound Check”, so that all tracks are equally loud."), ITUNES, Rule::Any),
        ("iTunSMPB", "iTunes, Apple Music", n!("Gaps"), n!("How much silence there is at the beginning and the end, for playing without gaps."), ITUNES, Rule::Any),
        ("iTunPGAP", "iTunes, Apple Music", n!("Without gaps"), n!("The track belongs to an album without gaps."), ITUNES, Rule::Any),
        ("ITUNESGAPLESS", "iTunes, Apple Music", n!("Without gaps"), n!("Whether the track goes over into the next one without a gap."), MP4, YES_NO),
        ("ITUNESADVISORY", "iTunes, Apple Music", n!("Explicit lyrics"), n!("Whether the lyrics are not meant for children. Apple shows an E then."), MP4, ADVISORY),
        ("PARENTALADVISORY", "iTunes, Apple Music", n!("Explicit lyrics"), n!("Whether the lyrics are not meant for children. Apple shows an E then."), MP4, ADVISORY),
        ("ITUNESMEDIATYPE", "iTunes, Apple Music", n!("Kind of media"), n!("Where iTunes puts the file: music, audio books or videos, for example."), MP4, MEDIATYPE),
        ("iTunes_CDDB*", "iTunes, Apple Music", n!("CD of the import"), n!("Which CD the track was imported from."), ITUNES, Rule::Any),
        ("iTun*", "iTunes, Apple Music", "", n!("Written by iTunes for itself."), ITUNES, Rule::Any),
        ("apID", "iTunes, Apple Music", n!("Account of the purchase"), n!("With which account the track was bought."), MP4, Rule::Any),
        ("account_id", "iTunes, Apple Music", n!("Account of the purchase"), n!("With which account the track was bought."), MP4, Rule::Any),
        ("ownr", "iTunes, Apple Music", n!("Buyer"), n!("Who has bought the track."), MP4, Rule::Any),
        ("akID", "iTunes, Apple Music", n!("Kind of account"), n!("With which kind of account the track was bought."), MP4, ACCOUNT),
        ("account_type", "iTunes, Apple Music", n!("Kind of account"), n!("With which kind of account the track was bought."), MP4, ACCOUNT),
        ("media_type", "iTunes, Apple Music", n!("Kind of media"), n!("Where iTunes puts the file: music, audio books or videos, for example."), MP4, MEDIATYPE),
        ("sfID", "iTunes, Apple Music", n!("Country of the store"), n!("In which iTunes Store the track was bought."), MP4, STORE),
        ("purd", "iTunes, Apple Music", n!("Date of purchase"), n!("When the track was bought."), MP4, Rule::Any),
        ("cnID", "iTunes, Apple Music", n!("iTunes: track ID"), n!("The number in the iTunes Store."), MP4, Rule::Any),
        ("atID", "iTunes, Apple Music", n!("iTunes: artist ID"), n!("The number in the iTunes Store."), MP4, Rule::Any),
        ("plID", "iTunes, Apple Music", n!("iTunes: album ID"), n!("The number in the iTunes Store."), MP4, Rule::Any),
        ("geID", "iTunes, Apple Music", n!("iTunes: genre ID"), n!("The number in the iTunes Store."), MP4, Rule::Any),
        ("cmID", "iTunes, Apple Music", n!("iTunes: composer ID"), n!("The number in the iTunes Store."), MP4, Rule::Any),
        ("xid", "iTunes, Apple Music", n!("ID of the supplier"), n!("The number that the record company gave to the track."), MP4, Rule::Any),
        ("AppleXid", "iTunes, Apple Music", n!("ID of the supplier"), n!("The number that the record company gave to the track."), MP4, Rule::Any),
        ("flvr", "iTunes, Apple Music", n!("Quality at the purchase"), n!("In which quality the track was bought."), MP4, Rule::Any),
        ("major_brand", "FFmpeg", n!("Format of the original file"), n!("Left over from converting an M4A or MP4 file. Nobody needs it."), FFMPEG, Rule::Any),
        ("minor_version", "FFmpeg", n!("Version of the original file"), n!("Left over from converting an M4A or MP4 file. Nobody needs it."), FFMPEG, Rule::Any),
        ("compatible_brands", "FFmpeg", n!("Formats of the original file"), n!("Left over from converting an M4A or MP4 file. Nobody needs it."), FFMPEG, Rule::Any),
    ]),
    (n!("Windows Media Player"), &[
        ("WM/MediaClassPrimaryID", "Windows Media Player", n!("Kind of media"), n!("Whether it is music, speech or video. Other programs do not need it."), PRIMARY, Rule::Any),
        ("WM/MediaClassSecondaryID", "Windows Media Player", n!("Kind of media, in detail"), n!("More precisely: an audio book, news or sound from a game, for example."), SECONDARY, Rule::Any),
        ("WM/Provider", "Windows Media Player", n!("Source of the tags"), n!("Which database the tags come from."), MICROSOFT, Rule::Any),
        ("WM/*", "Windows Media Player", "", n!("Written by the Windows Media Player for itself."), MICROSOFT, Rule::Any),
        ("Zune*", "Zune", n!("Zune ID"), n!("The number of the track, the album or the artist in the store of Microsoft, which no longer exists."), MICROSOFT, Rule::Any),
        ("AverageLevel", "Windows Media Player", n!("Loudness, average"), n!("How loud the track is on average, for playing all equally loud."), EXIFTOOL, Rule::Any),
        ("PeakValue", "Windows Media Player", n!("Peak"), n!("The loudest place in the track, for playing all equally loud."), EXIFTOOL, Rule::Any),
    ]),
    (n!("Other programs"), &[
        ("FMPS_Rating", "Amarok, Clementine", n!("Rating"), n!("The rating from 0 to 1, for free players."), FMPS, RATING),
        ("FMPS_Albums_Compilations", "Amarok", n!("Compilations"), n!("On which compilations the track is, for free players."), FMPS, Rule::Any),
        ("SfAcid*", "ACID", n!("ACID"), n!("Tempo, beats and key for the program ACID."), FRAMES, Rule::Any),
        ("SfMarkers", "Sound Forge", n!("Sound Forge: markers"), n!("Marked places for the program Sound Forge."), FRAMES, Rule::Any),
        ("RealJukebox*", "RealPlayer", n!("RealPlayer"), n!("Tags of the old RealPlayer."), FRAMES, Rule::Any),
        ("Google/Store*", "Google Play Music", n!("Google Play Music"), n!("A number from the store of Google, which no longer exists."), FRAMES, Rule::Any),
        ("XMP", "Adobe", n!("XMP"), n!("Tags of programs by Adobe, such as Audition."), EXIFTOOL, Rule::Any),
        ("Rip date", "", n!("Date of ripping"), n!("When the track was copied from the CD or the record."), FRAMES, Rule::Any),
        ("Ripping tool", "", n!("Program for ripping"), n!("With which program the track was copied from the CD or the record."), FRAMES, Rule::Any),
        ("tool", "", n!("Encoder"), n!("The program that made the file, and its settings."), FRAMES, Rule::Any),
        ("SOFTWARE", "", n!("Encoder"), n!("The program that made the file, and its settings."), FRAMES, Rule::Any),
        ("Encoding Tool", "", n!("Encoder"), n!("The program that made the file, and its settings."), FRAMES, Rule::Any),
        ("Source", "", n!("Source"), n!("What the track was copied from, such as a CD or vinyl."), FRAMES, Rule::Any),
        ("Release type", "", n!("Kind of release"), n!("Whether it is an album, a single or an EP, for example."), FRAMES, Rule::Any),
        ("Supplier", "", n!("Supplier"), n!("Who has put the file on the internet."), FRAMES, Rule::Any),
        ("Songs-DB_*", "MediaMonkey", "", n!("A field of MediaMonkey for your own use."), MONKEY, Rule::Any),
    ]),
];

/// Everything that is known: groups with a title, and in them names and what they mean.
pub fn all() -> impl Iterator<Item = (&'static str, Vec<(&'static str, About)>)> {
    let one = |e: &Entry| (e.0, described(e));
    KNOWN
        .iter()
        .map(move |(title, entries)| (*title, entries.iter().map(one).collect()))
}

/// What programs have calculated for themselves, which nobody should type.
pub fn only_shown(name: &str) -> bool {
    const ALL: [&str; 4] = ["mcdi", "rva2", "traktor4", "traktor@native-instruments.de"];
    let name = name.trim_end_matches('*').to_lowercase();
    let itunes = name.starts_with("itun") && !name.starts_with("itunes");
    ALL.contains(&name.as_str())
        || itunes
        || name.starts_with("serato")
        || name.starts_with("itunes_cddb")
}

fn described(&(_, who, label, what, link, rule): &Entry) -> About {
    About {
        label,
        who,
        what,
        link,
        rule,
    }
}

/// Readable name, who, what, link and rule for a tag. Of "Comment (iTunNORM)", the name in
/// brackets counts.
pub fn about(name: &str) -> Option<About> {
    let same = |known: &str, name: &str| known.eq_ignore_ascii_case(name);
    let fits = |known: &str, name: &str| match known.strip_suffix('*') {
        Some(start) => name.get(..start.len()).is_some_and(|n| same(start, n)),
        None => same(known, name),
    };
    let find = |name: &str| {
        let mut all = KNOWN.iter().flat_map(|(_, entries)| entries.iter());
        all.find(|e| fits(e.0, name.trim()))
    };
    // whose ID it is says more than that it is one
    if let Some(whose) = name
        .strip_prefix("UFID (")
        .and_then(|n| n.strip_suffix(')'))
    {
        if let Some(known) = find(whose) {
            return Some(described(known));
        }
    }
    let inner = || name.split_once(" (").and_then(|(_, n)| n.strip_suffix(')'));
    let known = find(name);
    // a description that is known says more than that there is one
    if known.is_none_or(|e| e.0.ends_with("(*") && e.0 != "Popularimeter (traktor*") {
        if let Some(better) = inner().and_then(find) {
            return Some(described(better));
        }
    }
    known.map(described)
}

pub fn rule(name: &str) -> Rule {
    about(name).map_or(Rule::Any, |a| a.rule)
}

/// The values of a list and their names, translated.
pub fn named(options: Options) -> impl Iterator<Item = (&'static str, &'static str)> {
    options
        .iter()
        .map(|(v, name)| (*v, if name.is_empty() { *v } else { tr(name) }))
}

fn matches(pattern: &'static str, text: &str) -> bool {
    static KNOWN: Mutex<Option<HashMap<&str, Option<Regex>>>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_with(HashMap::new);
    let new = || Regex::new(&format!("^(?i:{pattern})$")).ok();
    let found = known.entry(pattern).or_insert_with(new);
    found.as_ref().is_none_or(|r| r.is_match(text))
}

impl Form {
    /// Several values are separated with a semicolon, and each has to fit.
    pub fn fits(&self, text: &str) -> bool {
        let text = text.trim();
        let mut parts = text.split(';').map(str::trim).filter(|p| !p.is_empty());
        self.pattern.is_empty()
            || matches(self.pattern, text)
            || parts.all(|p| matches(self.pattern, p))
    }
}

impl Rule {
    /// Why a value is not what belongs there. Nothing for an empty one.
    pub fn wrong(&self, text: &str) -> Option<&'static str> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let listed = |o: Options| o.iter().any(|(v, _)| v.eq_ignore_ascii_case(text));
        match self {
            Self::Choice(o) if !listed(o) => Some(t!(
                "This value is not on the list. Other programs may not understand it."
            )),
            Self::Key if Key::parse(text).is_none() => {
                Some(t!("This is no key. Other programs may not understand it."))
            }
            Self::Country if !matches("[a-z]{2}", text) => Some(t!(
                "This is no country code. Other programs may not understand it."
            )),
            Self::Form(f) if !f.fits(text) => Some(tr(f.hint)),
            _ => None,
        }
    }
}

/// In words, where the value itself says little: "iTunes Store" number, length, stars.
pub fn meaning(name: &str, value: &str) -> Option<String> {
    let known = about(name)?;
    let choice = match known.rule {
        Rule::Choice(options) if !value.contains('|') => Some(options),
        _ => None,
    };
    if let Some(options) = choice {
        let found = options.iter().find(|(v, _)| *v == value)?;
        return (!found.1.is_empty()).then(|| tr(found.1).to_owned());
    }
    match name.to_lowercase().as_str() {
        "length" => {
            let seconds = value.parse::<u64>().ok()? / 1000;
            Some(format!("{}:{:02}", seconds / 60, seconds % 60))
        }
        // who, stars, how often it was played
        "popularimeter" => {
            let mut parts = value.rsplitn(3, '|');
            let (played, stars, who) = (parts.next()?, parts.next()?, parts.next()?);
            let stars = usize::from(stars.parse::<u8>().ok()?.min(5));
            let mut text = format!("{}{}", "★".repeat(stars), "☆".repeat(5 - stars));
            if !who.is_empty() {
                text += &format!(", {who}");
            }
            if played != "0" {
                text += &format!(", {}", t!("played {} times", played));
            }
            Some(text)
        }
        _ => None,
    }
}

/// `#00b8ff` or `00b8ff`
pub fn is_color(value: &str) -> bool {
    let digits = value.strip_prefix('#').unwrap_or(value);
    digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether a field holds a colour, so that nothing else may get in there.
pub fn holds_color(name: &str, value: &str) -> bool {
    let name = name.to_lowercase();
    rule(&name) == Rule::Color
        || (name.contains("color") || name.contains("colour")) && is_color(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Field;

    #[test]
    fn known_tags() {
        let who = |n: &str| about(n).map(|a| a.who);
        assert_eq!(who("TRAKTOR4"), Some("Traktor"));
        assert_eq!(who("Comment (iTunNORM)"), Some("iTunes, Apple Music"));
        assert_eq!(who("WM/MediaClassPrimaryID"), Some("Windows Media Player"));
        assert_eq!(who("Serato Markers2"), Some("Serato"));
        assert_eq!(who("beaTunes_COLOR"), Some("beaTunes"));
        assert_eq!(who("UFID (http://www.beatport.com)"), Some("Beatport"));
        assert_eq!(
            about("Comment (x)").unwrap().label,
            "Comment with a description"
        );
        assert_eq!(who("my own field"), None);
        assert_eq!(about("BPM (beats per minute)").unwrap().label, "BPM");
        assert!(about("beaTunes_COLOR") != about("beaTunes_x"));
        for f in Field::ALL {
            assert!(about(f.name()).is_some(), "{f:?}");
        }
        let all: Vec<_> = all().flat_map(|(_, entries)| entries).collect();
        for (name, known) in &all {
            assert!(
                !known.what.is_empty() && known.link.starts_with("https://"),
                "{name}"
            );
            assert!(!known.label.is_empty() || name.ends_with('*'), "{name}");
            // no other one comes first
            assert_eq!(about(name).as_ref(), Some(known), "{name}");
            if let Rule::Form(f) = known.rule {
                Regex::new(f.pattern).unwrap();
                assert!(f.offers.iter().all(|(v, _)| f.fits(v)), "{name}");
            }
        }
    }

    #[test]
    fn rules() {
        let good = |name: &str, value: &str| rule(name).wrong(value).is_none();
        for (name, fine, bad) in [
            (
                "date",
                &["2015", "2015-03", "2015-03-27", "2015-03-27T08:00:00Z", ""][..],
                &["15", "27.3.2015", "2015-13"][..],
            ),
            (
                "ISRC",
                &[
                    "DEA341500123",
                    "de-a34-15-00123",
                    "DEA341500123; USRC17607839",
                ],
                &["DEA34150012", "1EA341500123"],
            ),
            ("BPM", &["128", "127.98"], &["0", "128,5", "1000"]),
            ("fBPM", &["97.3"], &["fast"]),
            ("key", &["Abm", "8A", "1m", "F#"], &["X", "13A"]),
            ("LANGUAGE", &["eng", "DEU"], &["en", "English"]),
            ("BARCODE", &["4006381333931"], &["4006381 333931", "123"]),
            (
                "MusicBrainz Album Id",
                &["1f9df192-a621-4f54-8850-2c5373b7eac9"],
                &["1f9df192"],
            ),
            (
                "MusicBrainz Album Type",
                &["album", "Album/Compilation", "album; dj-mix"],
                &["cd"],
            ),
            ("MusicBrainz Album Status", &["Official"], &["good"]),
            (
                "WEBSITE",
                &["https://example.org/a;b"],
                &["www.example.org"],
            ),
            ("REPLAYGAIN_TRACK_GAIN", &["-7.35 dB"], &["-7.35"]),
            ("FMPS_RATING", &["0.8", "1.0"], &["4"]),
            ("COMPILATION", &["1", "0"], &["yes"]),
            ("COMMENT", &["whatever"], &[]),
        ] {
            for v in fine {
                assert!(good(name, v), "{name}: {v}");
            }
            for v in bad {
                assert!(!good(name, v), "{name}: {v}");
            }
        }
    }

    #[test]
    fn meanings() {
        let m = |n: &str, v: &str| meaning(n, v);
        assert_eq!(m("sfID", "143443").as_deref(), Some("Germany"));
        assert_eq!(m("Length", "245000").as_deref(), Some("4:05"));
        assert_eq!(
            m("Popularimeter", "x@y.org|4|0").as_deref(),
            Some("★★★★☆, x@y.org")
        );
        assert_eq!(
            m("Popularimeter (traktor@native-instruments.de)", "153").as_deref(),
            Some("★★★")
        );
        assert_eq!(m("Popularimeter (x@y.org)", "196").as_deref(), Some("★★★★"));
        assert_eq!(m("EnergyLevel", "7"), None);
        assert_eq!(m("my own field", "7"), None);
    }

    #[test]
    fn colors() {
        assert!(holds_color("beaTunes_COLOR", "00b8ff") && is_color("#00B8FF"));
        assert!(holds_color("beaTunes_COLOR", ""));
        assert!(!holds_color("title", "00b8ff") && !holds_color("COLOR", "blue"));
        assert!(!is_color("00b8f") && !is_color("00b8fg") && !is_color("ä0b8f"));
    }
}
