# All tags

**English** · [Deutsch](TAGS.de.md)

What the tags in music files mean, and what belongs in them. groovelint shows the same in the
[file browser](GUIDE.md#file-browser) behind the ⓘ of a field.

- **Name** is how groovelint calls the field, **in the file** how it is really called there. Upper and lower
  case do not matter. “…” stands for everything that begins like this.
- **MP3, M4A** is the place in the file, if the format has one of its own. Without it, the name itself is in the
  file. FLAC and Ogg files always use the name.
- Where only certain values make sense, the file browser offers a list. Where a value has to look in a certain
  way, it says so if yours does not, and usually saves it all the same. Only
  colours have to be right, and what the file format cannot hold, such as a wrong date in an MP3 file, is refused.

What belongs to other programs and is no text, such as the data of Traktor or Serato, groovelint only shows.
Names that are not on this page are unknown to groovelint; it shows and keeps them, too.

## Main fields

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| Title | `title` | `TIT2`, `©nam` | The name of the track, with the version, such as “Strings of Life (Remix)”. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Artist | `artist` | `TPE1`, `©ART` | Who plays the track. Several names are separated with a semicolon. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Album | `album` | `TALB`, `©alb` | The name of the album or the single. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Album artist | `album artist` | `TPE2`, `aART` | Whose album it is, the same in all of its tracks. “Various Artists” for a compilation. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Track number | `track number` | `TRCK`, `trkn` | The place on the disc. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be a whole number. |
| Track total | `track total` | `TRCK`, `trkn` | How many tracks the disc has. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be a whole number. |
| Disc number | `disc number` | `TPOS`, `disk` | Which disc of a set it is. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be a whole number. |
| Disc total | `disc total` | `TPOS`, `disk` | How many discs the set has. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be a whole number. |
| Genre | `genre` | `TCON`, `©gen` | The kind of music. Several genres are separated with a semicolon. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Date | `date` | `TDRC`, `©day` | When this edition came out: the year, or the whole date. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | This should be a year or a date, such as 2015, 2015-03 or 2015-03-27. |
| Composer | `composer` | `TCOM`, `©wrt` | Who has written the music. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Remixer | `remixer` | `TPE4`, – | Who has made this version. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Label | `label` | `TPUB`, – | The record company. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Grouping | `grouping` | `TIT1`, `©grp` | For parts that belong together, or for whatever you like. Some DJ programs show it. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| BPM | `bpm` | `TBPM`, `tmpo` | The tempo in beats per minute. M4A files only take whole numbers. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be a number up to 999, such as 128 or 127.98. |
| Musical key | `key` | `TKEY`, – | The key of the music, as notes, on the Camelot wheel or as Open Key. DJs mix tracks whose keys fit together. [more](https://mixedinkey.com/workflows/add-key-and-bpm-tags/) | a key, such as `Am`, `8A` or `1m` |
| Comment | `comment` | `COMM`, `©cmt` | Whatever you like. DJ programs also write key and energy in here. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Comment from ID3v1 | `ID3v1 Comment` |  | The comment of the old tag at the end of the file. A program has copied it when it read the tags. [more](https://id3.org/ID3v1) |  |

## More fields

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| Album artist for sorting | `ALBUMARTISTSORT` | `TSO2`, `soaa` | How the name is sorted, such as “Beatles, The”. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Album for sorting | `ALBUMSORT` | `TSOA`, `soal` | How the title is sorted, such as “Wall, The”. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Artist for sorting | `ARTISTSORT` | `TSOP`, `soar` | How the name is sorted, such as “Beatles, The”. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Composer for sorting | `COMPOSERSORT` | `TSOC`, `soco` | How the name is sorted, such as “Beatles, The”. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Title for sorting | `TITLESORT` | `TSOT`, `sonm` | How the title is sorted, such as “Wall, The”. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Engineer | `ENGINEER` |  | Who has recorded the music. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Producer | `PRODUCER` |  | Who has produced the music. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Description | `DESCRIPTION` |  | A text about the file. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Conductor | `CONDUCTOR` | `TPE3`, – | Who conducts the orchestra. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Copyright | `COPYRIGHT` | `TCOP`, `cprt` | Who owns the rights. It begins with the year, such as “2015 Drumcode”. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Compilation | `COMPILATION` | `TCMP`, `cpil` | Whether the track belongs to an album with various artists. iTunes and many players then keep the album together. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | one of: `1` Yes, `0` No |
| Title of the disc | `DISCSUBTITLE` | `TSST`, – | The name of a single disc within a set. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Encoded by | `ENCODEDBY` | `TENC`, – | The person or the program that made the file. Websites often put their name in here. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Encoder | `ENCODERSETTINGS` | `TSSE`, – | The program that made the file, and its settings. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| ISRC | `ISRC` | `TSRC`, – | The number of this recording all over the world: country, owner, year and a number. [more](https://isrc.ifpi.org/) | An ISRC has twelve characters: two letters, three letters or digits, and seven digits, such as DEA341500123. |
| Language | `LANGUAGE` | `TLAN`, – | The language of the lyrics as three letters. [more](https://www.loc.gov/standards/iso639-2/php/code_list.php) | A language has three letters, such as eng or deu. for example: `ara` Arabic, `zho` Chinese, `ces` Czech, `dan` Danish, `nld` Dutch, `eng` English, `fin` Finnish, `fra` French, `deu` German, `ell` Greek, `heb` Hebrew, `hun` Hungarian, `isl` Icelandic, `gle` Irish, `ita` Italian, `jpn` Japanese, `kor` Korean, `lat` Latin, `nor` Norwegian, `pol` Polish, `por` Portuguese, `rus` Russian, `spa` Spanish, `swe` Swedish, `tur` Turkish, `ukr` Ukrainian, `zxx` No lyrics, `mul` Several languages |
| Lyrics | `LYRICS` | `USLT`, `©lyr` | The lyrics. Some websites and programs put remarks of their own in here. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Lyricist | `LYRICIST` | `TEXT`, – | Who has written the lyrics. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Medium | `MEDIA` | `TMED`, – | What the music was sold on. [more](https://musicbrainz.org/doc/Release/Format) | for example: `CD`, `Digital Media`, `Vinyl`, `12" Vinyl`, `7" Vinyl`, `Cassette`, `CD-R`, `SACD`, `DVD`, `DVD-Audio`, `Blu-ray`, `MiniDisc` |
| Mood | `MOOD` | `TMOO`, – | How the track feels, in your own words. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Original artist | `ORIGINALARTIST` | `TOPE`, – | Who played it first, in a cover version. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Original album | `ORIGINALALBUM` |  | The album on which the track came out first. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Subtitle | `SUBTITLE` | `TIT3`, – | What is added to the title, such as “Live in Berlin”. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |

## The file itself

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| First release | `ORIGINALDATE` |  | When the music came out for the first time, also if this is a later edition. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | This should be a year or a date, such as 2015, 2015-03 or 2015-03-27. |
| First release | `original release date` |  | When the music came out for the first time, also if this is a later edition. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | This should be a year or a date, such as 2015, 2015-03 or 2015-03-27. |
| First release | `OriginalReleaseDate` |  | When the music came out for the first time, also if this is a later edition. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be a year or a date, such as 2015, 2015-03 or 2015-03-27. |
| Year of the first release | `ORIGINALYEAR` |  | When the music came out for the first time, also if this is a later edition. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | This should be a year with four digits, such as 2015. |
| Release date | `ReleaseDate` |  | When this edition came out. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be a year or a date, such as 2015, 2015-03 or 2015-03-27. |
| Release date | `release date` |  | When this edition came out. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be a year or a date, such as 2015, 2015-03 or 2015-03-27. |
| Time of tagging | `TaggingTime` |  | When the tags were written. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Time of tagging | `Tagging time` |  | When the tags were written. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Time of encoding | `EncodingTime` |  | When the file was made. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Length | `Length` |  | How long the track is, in thousandths of a second. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| File type | `FileType` |  | Which kind of sound is in the file. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Original file name | `OriginalFileName` |  | What the file was called once. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Medium | `OriginalMediaType` |  | What the music was sold on. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Original album | `OriginalAlbumTitle` |  | The album on which the track came out first. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Website of the file | `AudioFileUrl` |  | A page on the internet about this file. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Website of the source | `AudioSourceUrl` |  | Where the sound comes from. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Website of the artist | `TrackArtistUrl` |  | The page of the artist on the internet. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Website of the label | `PublisherUrl` |  | The page of the record company on the internet. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Website of the label | `publisher url` |  | The page of the record company on the internet. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be an address that begins with http:// or https://. |
| Website about the rights | `CopyrightUrl` |  | Where the terms of use are. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Website | `WXXX…` |  | An address on the internet, with a name of its own. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Website | `URL` |  | An address on the internet, with a name of its own. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | This should be an address that begins with http:// or https://. |
| Website of the file | `file webpage url` |  | A page on the internet about this file. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be an address that begins with http:// or https://. |
| Website | `WEBSITE` |  | The page of the artist on the internet. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | This should be an address that begins with http:// or https://. |
| Terms of use | `USER` |  | What you may do with the file. Websites often put their name in here. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Terms of use | `USER - Terms of use` |  | What you may do with the file. Websites often put their name in here. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Play counter | `PCNT` |  | How often the track was played. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Table of contents of the CD | `MCDI` |  | With it, programs recognize the CD from which the track comes. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Loudness | `RVA2…` |  | By how much players turn this track up or down, so that all are equally loud. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| ID | `UFID…` |  | The number of the track in a database. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Rating | `Popularimeter` |  | The rating in stars and how often the track was played. In front stands who has written it, for example Traktor. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Lyrics | `UNSYNCEDLYRICS` |  | The lyrics. Some websites and programs put remarks of their own in here. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Lyrics | `UnsyncLyrics` |  | The lyrics. Some websites and programs put remarks of their own in here. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |

## The release

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| Catalog number | `CATALOGNUMBER` |  | The number that the record company gave to this release. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Catalog number | `Catalog #` |  | The number that the record company gave to this release. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Catalog number | `CATALOG#` |  | The number that the record company gave to this release. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Barcode | `BARCODE` |  | The number below the barcode on the cover. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | A barcode has 8, 12, 13 or 14 digits and nothing else. |
| ASIN | `ASIN` |  | **Amazon:** The number of the album at Amazon. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | An ASIN has ten letters or digits, such as B000002UAL. |
| Script | `SCRIPT` |  | The letters in which the titles are written. [more](https://www.unicode.org/iso15924/iso15924-codes.html) | one of: `Latn` Latin, `Arab` Arabic, `Cyrl` Cyrillic, `Deva` Devanagari, `Grek` Greek, `Hebr` Hebrew, `Hans` Chinese, simplified, `Hant` Chinese, traditional, `Jpan` Japanese, `Kore` Korean, `Thai` Thai, `Qaaa` Several scripts |
| Artists | `ARTISTS` |  | Every artist on its own, while “Artist” has them as they stand on the cover. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Artist as on the cover | `Artist Credit` |  | The name as it is written on this release. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Album artist as on the cover | `Album Artist Credit` |  | The name as it is written on this release. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Kind of release | `RELEASETYPE` |  | Whether it is an album, a single or an EP, and whether it is a compilation or live. [more](https://musicbrainz.org/doc/Release_Group/Type) | MusicBrainz knows album, single, ep, broadcast and other, and with them for example compilation, live, remix or dj-mix. Separate several with a semicolon. for example: `album`, `single`, `ep`, `broadcast`, `other`, `album; compilation`, `album; live`, `album; remix`, `album; dj-mix`, `album; soundtrack` |
| Kind of release | `MusicBrainz Album Type` |  | **MusicBrainz:** Whether it is an album, a single or an EP, and whether it is a compilation or live. [more](https://musicbrainz.org/doc/Release_Group/Type) | MusicBrainz knows album, single, ep, broadcast and other, and with them for example compilation, live, remix or dj-mix. Separate several with a semicolon. for example: `album`, `single`, `ep`, `broadcast`, `other`, `album; compilation`, `album; live`, `album; remix`, `album; dj-mix`, `album; soundtrack` |
| Status of the release | `RELEASESTATUS` |  | Whether the record company has released it itself. [more](https://musicbrainz.org/doc/Release) | one of: `official` Official, `promotion` Promotion, `bootleg` Bootleg, `pseudo-release` Pseudo-release, such as a translation, `withdrawn` Withdrawn, `expunged` Deleted afterwards, `cancelled` Cancelled |
| Status of the release | `MusicBrainz Album Status` |  | **MusicBrainz:** Whether the record company has released it itself. [more](https://musicbrainz.org/doc/Release) | one of: `official` Official, `promotion` Promotion, `bootleg` Bootleg, `pseudo-release` Pseudo-release, such as a translation, `withdrawn` Withdrawn, `expunged` Deleted afterwards, `cancelled` Cancelled |
| Country of the release | `RELEASECOUNTRY` |  | Where this edition came out. [more](https://musicbrainz.org/doc/Release) | a country code of MusicBrainz, such as `DE`, or `XW` for the whole world |
| Country of the release | `MusicBrainz Album Release Country` |  | **MusicBrainz:** Where this edition came out. [more](https://musicbrainz.org/doc/Release) | a country code of MusicBrainz, such as `DE`, or `XW` for the whole world |

## Databases

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| MusicBrainz: recording | `MusicBrainz Track Id` | `UFID`, – | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: recording | `MUSICBRAINZ_TRACKID` |  | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: track on the release | `MusicBrainz Release Track Id` |  | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: track on the release | `MUSICBRAINZ_RELEASETRACKID` |  | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: release | `MusicBrainz Album Id` |  | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: release | `MUSICBRAINZ_ALBUMID` |  | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: release group | `MusicBrainz Release Group Id` |  | **MusicBrainz:** All editions of an album together at musicbrainz.org. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: release group | `MUSICBRAINZ_RELEASEGROUPID` |  | **MusicBrainz:** All editions of an album together at musicbrainz.org. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: artist | `MusicBrainz Artist Id` |  | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: artist | `MUSICBRAINZ_ARTISTID` |  | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: album artist | `MusicBrainz Album Artist Id` |  | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: album artist | `MUSICBRAINZ_ALBUMARTISTID` |  | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| – | `MusicBrainz…` |  | **MusicBrainz:** Which entry at musicbrainz.org this is. With it, nobody has to search again. [more](https://musicbrainz.org/doc/MusicBrainz_Identifier) |  |
| AcoustID | `Acoustid Id` |  | **AcoustID:** The number of the sound at acoustid.org. Recognizes the track. [more](https://acoustid.org) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| AcoustID | `ACOUSTID_ID` |  | **AcoustID:** The number of the sound at acoustid.org. Recognizes the track. [more](https://acoustid.org) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| – | `Acoustid…` |  | **AcoustID:** The fingerprint of the sound, or its number at acoustid.org. Recognizes the track. [more](https://acoustid.org) |  |
| MusicIP PUID | `MusicIP PUID` |  | **MusicIP:** The number of the sound at MusicIP, which no longer exists. AcoustID has taken its place. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Such an ID has 32 digits from 0 to 9 and a to f in five groups, such as 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| – | `Discogs…` |  | **Discogs:** Which entry at discogs.com this is. [more](https://www.discogs.com) |  |
| Discogs: release | `URL_DISCOGS_RELEASE_SITE` |  | **Discogs:** The page of this release at discogs.com. [more](https://www.discogs.com) | This should be an address that begins with http:// or https://. |
| Wikipedia: release | `URL_WIKIPEDIA_RELEASE_SITE` |  | **Wikipedia:** The page of this release at Wikipedia. [more](https://www.wikipedia.org) | This should be an address that begins with http:// or https://. |
| Website of the artist | `URL_OFFICIAL_ARTIST_SITE` |  | The page of the artist on the internet. [more](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | This should be an address that begins with http:// or https://. |
| TuneCortex ID | `http://tunecortex.com` |  | **beaTunes:** The number of the track in the database of beaTunes. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| TuneCortex ID | `TuneCortex` |  | **beaTunes:** The number of the track in the database of beaTunes. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Gracenote ID | `http://www.cddb.com/id3/taginfo1.html` |  | **Gracenote:** The number of the track at Gracenote, once CDDB. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Beatport ID | `http://www.beatport.com` |  | **Beatport:** The number of the track at Beatport. [more](https://www.beatport.com) |  |

## DJ programs

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| Traktor | `TRAKTOR4` |  | **Traktor:** Beat grid, cue points, waveform and what Traktor knows about the track. groovelint keeps it as it is, unless you set a load marker. [more](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Traktor, old version | `traktor@native-instruments.de` |  | **Traktor:** Cue points and what an old version of Traktor knew about the track. [more](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Release date in Traktor | `TraktorReleaseDate` |  | **Traktor:** The release date as Traktor shows it. [more](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Remixer in Traktor | `TraktorRemixer` |  | **Traktor:** Who has made this version, as Traktor shows it. [more](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Peak in Traktor | `TraktorPeakDB` |  | **Traktor:** The loudest place in the track, as Traktor has measured it. [more](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Loudness in Traktor | `TraktorPerceivedDB` |  | **Traktor:** How loud the track seems, as Traktor has measured it. [more](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Traktor ID | `TraktorID` |  | **Traktor:** The number of the track in Traktor. [more](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| – | `Traktor…` |  | **Traktor:** Written by Traktor for itself. [more](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Serato: tempo and gain | `Serato Autotags` |  | **Serato:** The tempo and the gain that Serato has found. [more](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) |  |
| Serato: beat grid | `Serato BeatGrid` |  | **Serato:** Where the beats are, for Serato. [more](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) |  |
| Serato: cue points | `Serato Markers_` |  | **Serato:** Cue points, loops and the colour of the track, for Serato. [more](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) |  |
| Serato: cue points (new) | `Serato Markers2` |  | **Serato:** Cue points, loops and the colour of the track, for Serato. [more](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) |  |
| Serato: waveform | `Serato Overview` |  | **Serato:** The waveform of the whole track, for Serato. [more](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) |  |
| Serato: analysis | `Serato Analysis` |  | **Serato:** Which version of Serato has analysed the track. [more](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) |  |
| Serato: places in the file | `Serato Offsets_` |  | **Serato:** Written by Serato for itself, so that it finds its way in the file. [more](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) |  |
| Serato: gain | `SeratoGain` |  | **Serato:** By how much Serato turns this track up or down, so that all are equally loud. [more](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) |  |
| – | `Serato…` |  | **Serato:** Beat grid, cue points, loops or the waveform for Serato. [more](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) |  |
| PCDJ | `PCDJ…` |  | **PCDJ:** Cue points and the loudness for the DJ program PCDJ. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Energy | `EnergyLevel` |  | **Mixed In Key, beaTunes:** How energetic a track is, from 1 to 10. DJs use it to build up a set. [more](https://mixedinkey.com/workflows/add-key-and-bpm-tags/) | one of: `1`, `2`, `3`, `4`, `5`, `6`, `7`, `8`, `9`, `10` |
| Energy | `ENERGY` |  | **Mixed In Key, beaTunes:** How energetic a track is, from 1 to 10. DJs use it to build up a set. [more](https://mixedinkey.com/workflows/add-key-and-bpm-tags/) | one of: `1`, `2`, `3`, `4`, `5`, `6`, `7`, `8`, `9`, `10` |
| Musical key | `Initial key` |  | The key of the music, as notes, on the Camelot wheel or as Open Key. DJs mix tracks whose keys fit together. [more](https://mixedinkey.com/workflows/add-key-and-bpm-tags/) | a key, such as `Am`, `8A` or `1m` |
| BPM | `BPM (beats per minute)` |  | The tempo in beats per minute. M4A files only take whole numbers. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | This should be a number up to 999, such as 128 or 127.98. |

## beaTunes

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| BPM, exact | `fBPM` |  | **beaTunes:** The tempo with its decimals, for programs that only know whole numbers otherwise. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) | This should be a number up to 999, such as 128 or 127.98. |
| BPM, how sure | `fBPMQuality` |  | **beaTunes:** How sure beaTunes is about the tempo. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Tuning | `Tuning` |  | **beaTunes:** How high the track is tuned, compared to the usual A with 440 Hz. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Method for the tuning | `TuningAlgorithm` |  | **beaTunes:** With which method the tuning was found. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Colour | `beaTunes_COLOR` |  | **beaTunes:** A colour that stands for the sound of the track. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) | a colour with six digits from 0 to 9 and a to f, such as `00b8ff` |
| Spectrum | `beaTunes_SPECTRUM` |  | **beaTunes:** How strong the track is in several ranges from low to high. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| – | `beaTunes…` |  | **beaTunes:** A result of the analysis by beaTunes, so that it need not listen again. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Method for the key | `KeyAlgorithm` |  | **beaTunes:** With which method the key was found. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Method for the beats | `BeatsAlgorithm` |  | **beaTunes:** With which method the beats were found. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Method for the BPM | `BPMAlgorithm` |  | **beaTunes:** With which method the tempo was found. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Method for the time signature | `TimeSignatureAlgorithm` |  | **beaTunes:** With which method the time signature was found. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Beats | `Beats` |  | **beaTunes:** Where the beats are. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Time signature | `Meter` |  | **beaTunes:** The time signature, such as 4/4. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) | This should be a time signature such as 4/4. |
| Similar parts | `Similarities` |  | **beaTunes:** Which parts of the track are alike. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Loudness, average | `RMSMean` |  | **beaTunes:** How loud the track is on average. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Loudness, changes | `RMSStandardDeviation` |  | **beaTunes:** How much the loudness goes up and down. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Noise or tones | `RelativeSpectralEntropyMean` |  | **beaTunes:** Whether it sounds more like noise (near 1) or like clear tones (near 0). [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Brightness | `SpectralCentroidMean` |  | **beaTunes:** How bright the track sounds: the higher, the more treble. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Width of the sound | `SpectralSpreadMean` |  | **beaTunes:** How widely the sound is spread from low to high. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Strength of the rhythm | `SpectralFluctuationPeak` |  | **beaTunes:** How strong the rhythm is. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Changes in the sound | `SpectralNoveltyMean` |  | **beaTunes:** How often the sound changes. [more](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |

## Loudness

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| Loudness of the track | `REPLAYGAIN_TRACK_GAIN` |  | **ReplayGain:** By how much players turn this track up or down, so that all are equally loud. The sound itself is not changed. [more](https://wiki.hydrogenaud.io/index.php/ReplayGain) | This should be a number with dB, such as -7.35 dB. |
| Peak of the track | `REPLAYGAIN_TRACK_PEAK` |  | **ReplayGain:** The loudest place in the track; 1 is the maximum. It keeps players from distorting when they turn it up. [more](https://wiki.hydrogenaud.io/index.php/ReplayGain) | This should be a number such as 0.988. |
| Loudness of the album | `REPLAYGAIN_ALBUM_GAIN` |  | **ReplayGain:** The same for the whole album, so that quiet tracks on it stay quiet. [more](https://wiki.hydrogenaud.io/index.php/ReplayGain) | This should be a number with dB, such as -7.35 dB. |
| Peak of the album | `REPLAYGAIN_ALBUM_PEAK` |  | **ReplayGain:** The loudest place on the whole album. [more](https://wiki.hydrogenaud.io/index.php/ReplayGain) | This should be a number such as 0.988. |
| – | `ReplayGain…` |  | **ReplayGain:** For playing all tracks equally loud. [more](https://wiki.hydrogenaud.io/index.php/ReplayGain) |  |
| – | `MP3Gain…` |  | **MP3Gain:** MP3Gain has changed the loudness, and can take it back with this. [more](https://wiki.hydrogenaud.io/index.php/ReplayGain) |  |

## iTunes and Apple Music

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| Sound Check | `iTunNORM` |  | **iTunes, Apple Music:** The loudness for “Sound Check”, so that all tracks are equally loud. [more](https://community.mp3tag.de/t/itunes-special-tags/12409) |  |
| Gaps | `iTunSMPB` |  | **iTunes, Apple Music:** How much silence there is at the beginning and the end, for playing without gaps. [more](https://community.mp3tag.de/t/itunes-special-tags/12409) |  |
| Without gaps | `iTunPGAP` |  | **iTunes, Apple Music:** The track belongs to an album without gaps. [more](https://community.mp3tag.de/t/itunes-special-tags/12409) |  |
| Without gaps | `ITUNESGAPLESS` | –, `pgap` | **iTunes, Apple Music:** Whether the track goes over into the next one without a gap. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | one of: `1` Yes, `0` No |
| Explicit lyrics | `ITUNESADVISORY` | –, `rtng` | **iTunes, Apple Music:** Whether the lyrics are not meant for children. Apple shows an E then. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | one of: `0` Not stated, `1` Explicit, `2` Clean version, `4` Explicit (old value) |
| Explicit lyrics | `PARENTALADVISORY` |  | **iTunes, Apple Music:** Whether the lyrics are not meant for children. Apple shows an E then. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | one of: `0` Not stated, `1` Explicit, `2` Clean version, `4` Explicit (old value) |
| Kind of media | `ITUNESMEDIATYPE` | –, `stik` | **iTunes, Apple Music:** Where iTunes puts the file: music, audio books or videos, for example. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | one of: `0` Film (old value), `1` Music, `2` Audio book, `6` Music video, `9` Film, `10` TV show, `11` Booklet, `14` Ringtone |
| CD of the import | `iTunes_CDDB…` |  | **iTunes, Apple Music:** Which CD the track was imported from. [more](https://community.mp3tag.de/t/itunes-special-tags/12409) |  |
| – | `iTun…` |  | **iTunes, Apple Music:** Written by iTunes for itself. [more](https://community.mp3tag.de/t/itunes-special-tags/12409) |  |
| Account of the purchase | `apID` |  | **iTunes, Apple Music:** With which account the track was bought. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| Account of the purchase | `account_id` |  | **iTunes, Apple Music:** With which account the track was bought. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| Buyer | `ownr` |  | **iTunes, Apple Music:** Who has bought the track. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| Kind of account | `akID` |  | **iTunes, Apple Music:** With which kind of account the track was bought. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | one of: `0` iTunes, `1` AOL |
| Kind of account | `account_type` |  | **iTunes, Apple Music:** With which kind of account the track was bought. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | one of: `0` iTunes, `1` AOL |
| Kind of media | `media_type` |  | **iTunes, Apple Music:** Where iTunes puts the file: music, audio books or videos, for example. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | one of: `0` Film (old value), `1` Music, `2` Audio book, `6` Music video, `9` Film, `10` TV show, `11` Booklet, `14` Ringtone |
| Country of the store | `sfID` |  | **iTunes, Apple Music:** In which iTunes Store the track was bought. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | one of: `143441` United States, `143442` France, `143443` Germany, `143444` United Kingdom, `143445` Austria, `143446` Belgium, `143447` Finland, `143448` Greece, `143449` Ireland, `143450` Italy, `143451` Luxembourg, `143452` Netherlands, `143453` Portugal, `143454` Spain, `143455` Canada, `143456` Sweden, `143457` Norway, `143458` Denmark, `143459` Switzerland, `143460` Australia, `143461` New Zealand, `143462` Japan |
| Date of purchase | `purd` |  | **iTunes, Apple Music:** When the track was bought. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| iTunes: track ID | `cnID` |  | **iTunes, Apple Music:** The number in the iTunes Store. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| iTunes: artist ID | `atID` |  | **iTunes, Apple Music:** The number in the iTunes Store. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| iTunes: album ID | `plID` |  | **iTunes, Apple Music:** The number in the iTunes Store. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| iTunes: genre ID | `geID` |  | **iTunes, Apple Music:** The number in the iTunes Store. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| iTunes: composer ID | `cmID` |  | **iTunes, Apple Music:** The number in the iTunes Store. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| ID of the supplier | `xid` |  | **iTunes, Apple Music:** The number that the record company gave to the track. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| ID of the supplier | `AppleXid` |  | **iTunes, Apple Music:** The number that the record company gave to the track. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| Quality at the purchase | `flvr` |  | **iTunes, Apple Music:** In which quality the track was bought. [more](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| Format of the original file | `major_brand` |  | **FFmpeg:** Left over from converting an M4A or MP4 file. Nobody needs it. [more](https://ffmpeg.org/ffmpeg-formats.html) |  |
| Version of the original file | `minor_version` |  | **FFmpeg:** Left over from converting an M4A or MP4 file. Nobody needs it. [more](https://ffmpeg.org/ffmpeg-formats.html) |  |
| Formats of the original file | `compatible_brands` |  | **FFmpeg:** Left over from converting an M4A or MP4 file. Nobody needs it. [more](https://ffmpeg.org/ffmpeg-formats.html) |  |

## Windows Media Player

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| Kind of media | `WM/MediaClassPrimaryID` |  | **Windows Media Player:** Whether it is music, speech or video. Other programs do not need it. [more](https://learn.microsoft.com/en-us/windows/win32/wmformat/wm-mediaprimaryid) |  |
| Kind of media, in detail | `WM/MediaClassSecondaryID` |  | **Windows Media Player:** More precisely: an audio book, news or sound from a game, for example. [more](https://learn.microsoft.com/en-us/windows/win32/wmformat/wm-mediasecondaryid) |  |
| Source of the tags | `WM/Provider` |  | **Windows Media Player:** Which database the tags come from. [more](https://learn.microsoft.com/en-us/windows/win32/wmp/commonly-used-windows-media-file-attributes) |  |
| – | `WM/…` |  | **Windows Media Player:** Written by the Windows Media Player for itself. [more](https://learn.microsoft.com/en-us/windows/win32/wmp/commonly-used-windows-media-file-attributes) |  |
| Zune ID | `Zune…` |  | **Zune:** The number of the track, the album or the artist in the store of Microsoft, which no longer exists. [more](https://learn.microsoft.com/en-us/windows/win32/wmp/commonly-used-windows-media-file-attributes) |  |
| Loudness, average | `AverageLevel` |  | **Windows Media Player:** How loud the track is on average, for playing all equally loud. [more](https://www.exiftool.org/TagNames/ID3.html) |  |
| Peak | `PeakValue` |  | **Windows Media Player:** The loudest place in the track, for playing all equally loud. [more](https://www.exiftool.org/TagNames/ID3.html) |  |

## Other programs

| Name | In the file | MP3, M4A | What it says | What belongs in it |
|---|---|---|---|---|
| Rating | `FMPS_Rating` |  | **Amarok, Clementine:** The rating from 0 to 1, for free players. [more](https://www.freedesktop.org/wiki/Specifications/free-media-player-specs/) | This should be a number from 0 to 1, such as 0.8. |
| Compilations | `FMPS_Albums_Compilations` |  | **Amarok:** On which compilations the track is, for free players. [more](https://www.freedesktop.org/wiki/Specifications/free-media-player-specs/) |  |
| ACID | `SfAcid…` |  | **ACID:** Tempo, beats and key for the program ACID. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Sound Forge: markers | `SfMarkers` |  | **Sound Forge:** Marked places for the program Sound Forge. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| RealPlayer | `RealJukebox…` |  | **RealPlayer:** Tags of the old RealPlayer. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Google Play Music | `Google/Store…` |  | **Google Play Music:** A number from the store of Google, which no longer exists. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| XMP | `XMP` |  | **Adobe:** Tags of programs by Adobe, such as Audition. [more](https://www.exiftool.org/TagNames/ID3.html) |  |
| Date of ripping | `Rip date` |  | When the track was copied from the CD or the record. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Program for ripping | `Ripping tool` |  | With which program the track was copied from the CD or the record. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Encoder | `tool` |  | The program that made the file, and its settings. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Encoder | `SOFTWARE` |  | The program that made the file, and its settings. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Encoder | `Encoding Tool` |  | The program that made the file, and its settings. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Source | `Source` |  | What the track was copied from, such as a CD or vinyl. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Kind of release | `Release type` |  | Whether it is an album, a single or an EP, for example. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Supplier | `Supplier` |  | Who has put the file on the internet. [more](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| – | `Songs-DB_…` |  | **MediaMonkey:** A field of MediaMonkey for your own use. [more](https://www.mediamonkey.com) |  |
