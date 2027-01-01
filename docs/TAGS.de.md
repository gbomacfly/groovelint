# Alle Tags

[English](TAGS.md) · **Deutsch**

Was die Tags in Musikdateien bedeuten und was hineingehört. groovelint zeigt dasselbe im
[Dateibrowser](GUIDE.de.md#dateibrowser) hinter dem ⓘ eines Feldes.

- **Name** ist, wie groovelint das Feld nennt, **in der Datei**, wie es dort wirklich heißt. Groß- und
  Kleinschreibung spielen keine Rolle. „…“ steht für alles, was so anfängt.
- **MP3, M4A** ist die Stelle in der Datei, falls das Format eine eigene dafür hat. Sonst steht der Name selbst in
  der Datei. FLAC- und Ogg-Dateien nehmen immer den Namen. `WXXX (Name)`, `Comment (Name)` und Ähnliches sind
  Einträge in MP3-Dateien, die einen eigenen Namen haben.
- Wo nur bestimmte Werte Sinn ergeben, bietet der Dateibrowser eine Liste an. Wo ein Wert auf bestimmte Weise
  aussehen muss, sagt er es, wenn deiner nicht passt, und speichert ihn meist trotzdem.
  Nur Farben müssen stimmen, und was das Dateiformat nicht aufnehmen kann, lehnt er ab, etwa ein falsches Datum in
  einer MP3-Datei.

Ändern kannst du alles außer dem, was Programme für sich selbst berechnet haben, etwa die Beatgrids von Traktor und
Serato. Das zeigt groovelint nur an, und die letzte Spalte sagt es dazu.
Namen, die nicht auf dieser Seite stehen, kennt groovelint nicht; auch sie zeigt und behält es.

## Hauptfelder

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| Titel | `TITLE` | `TIT2`, `©nam` | Der Name des Tracks mit der Version, etwa „Strings of Life (Remix)“. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Künstler | `ARTIST` | `TPE1`, `©ART` | Wer den Track spielt. Mehrere Namen werden mit einem Semikolon getrennt. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Album | `ALBUM` | `TALB`, `©alb` | Der Name des Albums oder der Single. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Album-Künstler | `ALBUMARTIST` | `TPE2`, `aART` | Unter welchem Namen das Album erschienen ist, in allen Tracks davon gleich. „Various Artists“ bei einer Zusammenstellung. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Tracknummer | `TRACKNUMBER` | `TRCK`, `trkn` | Der wievielte Track auf der Disc es ist. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine ganze Zahl stehen. |
| Zahl der Tracks | `TRACKTOTAL` | `TRCK`, `trkn` | Wie viele Tracks die Disc hat. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine ganze Zahl stehen. |
| Disc-Nummer | `DISCNUMBER` | `TPOS`, `disk` | Die wievielte Disc des Sets es ist. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine ganze Zahl stehen. |
| Zahl der Discs | `DISCTOTAL` | `TPOS`, `disk` | Wie viele Discs das Set hat. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine ganze Zahl stehen. |
| Genre | `GENRE` | `TCON`, `©gen` | Die Art der Musik. Mehrere Genres werden mit einem Semikolon getrennt. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Datum | `DATE` | `TDRC` / `TYER`, `©day` | Wann diese Ausgabe erschienen ist: das Jahr oder das ganze Datum. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Hier sollte ein Jahr oder ein Datum stehen, etwa 2015, 2015-03 oder 2015-03-27. |
| Komponist | `COMPOSER` | `TCOM`, `©wrt` | Wer die Musik geschrieben hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Remixer | `REMIXER` | `TPE4`, – | Wer diese Version gemacht hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Label | `LABEL` | `TPUB`, – | Die Plattenfirma. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Gruppierung | `GROUPING` | `TIT1`, `©grp` | Für Teile, die zusammengehören, oder für was du willst. Manche DJ-Programme zeigen es an. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| BPM | `BPM` | `TBPM`, `tmpo` | Das Tempo in Schlägen pro Minute. M4A-Dateien nehmen nur ganze Zahlen. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Zahl bis 999 stehen, etwa 128 oder 127.98. |
| Tonart | `INITIALKEY` | `TKEY`, – | Die Tonart der Musik, als Noten, auf dem Camelot-Rad oder als Open Key. DJs mischen Tracks, deren Tonarten zusammenpassen. [mehr](https://mixedinkey.com/workflows/add-key-and-bpm-tags/) | Eine Tonart, etwa `Am`, `8A` oder `1m` |
| Kommentar | `COMMENT` | `COMM`, `©cmt` | Was du willst. DJ-Programme schreiben hier auch Tonart und Energie hinein. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Kommentar aus ID3v1 | `ID3v1 Comment` |  | Der Kommentar aus dem alten Tag am Ende der Datei. Ein Programm hat ihn beim Lesen der Tags kopiert. [mehr](https://id3.org/ID3v1) |  |

## Weitere Felder

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| Album-Künstler zum Sortieren | `ALBUMARTISTSORT` | `TSO2`, `soaa` | Wie der Name einsortiert wird, etwa „Beatles, The“. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Album zum Sortieren | `ALBUMSORT` | `TSOA`, `soal` | Wie der Titel einsortiert wird, etwa „Wall, The“. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Künstler zum Sortieren | `ARTISTSORT` | `TSOP`, `soar` | Wie der Name einsortiert wird, etwa „Beatles, The“. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Komponist zum Sortieren | `COMPOSERSORT` | `TSOC`, `soco` | Wie der Name einsortiert wird, etwa „Beatles, The“. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Titel zum Sortieren | `TITLESORT` | `TSOT`, `sonm` | Wie der Titel einsortiert wird, etwa „Wall, The“. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Toningenieur | `ENGINEER` | `TIPL` / `IPLS`, – | Wer die Musik aufgenommen hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Arrangeur | `ARRANGER` | `TIPL` / `IPLS`, – | Wer die Musik arrangiert hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Mischer | `MIXER` | `TIPL` / `IPLS`, – | Wer die Aufnahme abgemischt hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| DJ des Mixes | `DJMIXER` | `TIPL` / `IPLS`, – | Wer die Tracks ineinander gemischt hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Ursprünglicher Textdichter | `ORIGINALLYRICIST` | `TOLY`, – | Wer bei einer Coverversion den Text zuerst geschrieben hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Werk | `WORK` | –, `©wrk` | Das ganze Werk in der Klassik, etwa eine Sinfonie. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Satz | `MOVEMENTNAME` | `MVNM`, `©mvn` | Wie der Teil eines klassischen Werks heißt. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Nummer des Satzes | `MOVEMENT` | `MVIN`, – | Welcher Teil eines klassischen Werks es ist, etwa 2 oder 2/4. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Gruppierung in iTunes | `GRP1` | `GRP1`, – | **iTunes, Apple Music:** Die Gruppierung, wie neuere Versionen von iTunes sie speichern. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Podcast oder Serie | `SHOW` | –, `tvsh` | Wie der Podcast oder die Fernsehserie heißt. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Podcast oder Serie zum Sortieren | `SHOWSORT` | –, `sosn` | Wie der Name einsortiert wird, etwa „Beatles, The“. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Podcast: Kategorie | `PodcastCategory` | `TCAT`, `catg` | Worum es in dem Podcast geht. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Podcast: Beschreibung | `PodcastDescription` | `TDES`, `ldes` | Worum es in der Folge geht. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Podcast: ID | `PodcastID` | `TGID`, `egid` | Die Nummer der Folge. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Podcast: Stichwörter | `PodcastKeywords` | `TKWD`, `keyw` | Wörter, über die man den Podcast findet. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Podcast: Adresse | `PodcastUrl` | `WFED`, `purl` | Woher neue Folgen kommen. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Produzent | `PRODUCER` | `TIPL` / `IPLS`, – | Wer die Musik produziert hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Beschreibung | `DESCRIPTION` | –, `desc` | Ein Text über die Datei. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Dirigent | `CONDUCTOR` | `TPE3`, – | Wer das Orchester dirigiert. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Copyright | `COPYRIGHT` | `TCOP`, `cprt` | Wem die Rechte gehören. Am Anfang steht das Jahr, etwa „2015 Drumcode“. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Zusammenstellung | `COMPILATION` | `TCMP`, `cpil` | Ob der Track zu einem Album mit verschiedenen Künstlern gehört. iTunes und viele Player halten das Album dann zusammen. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Eins davon: `1` Ja, `0` Nein |
| Titel der Disc | `DISCSUBTITLE` | `TSST`, – | Der Name einer einzelnen Disc in einem Set. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Kodiert von | `ENCODEDBY` | `TENC`, – | Die Person oder das Programm, das die Datei gemacht hat. Webseiten schreiben hier oft ihren Namen hinein. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Encoder | `ENCODERSETTINGS` | `TSSE`, `©too` | Das Programm, das die Datei gemacht hat, und seine Einstellungen. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| ISRC | `ISRC` | `TSRC`, – | Die weltweite Nummer dieser Aufnahme: Land, Inhaber, Jahr und eine Nummer. [mehr](https://isrc.ifpi.org/) | Ein ISRC hat zwölf Zeichen: zwei Buchstaben, drei Buchstaben oder Ziffern und sieben Ziffern, etwa DEA341500123. |
| Sprache | `LANGUAGE` | `TLAN`, – | Die Sprache des Liedtexts mit drei Buchstaben. [mehr](https://www.loc.gov/standards/iso639-2/php/code_list.php) | Eine Sprache hat drei Buchstaben, etwa eng oder deu. Zum Beispiel: `ara` Arabisch, `zho` Chinesisch, `ces` Tschechisch, `dan` Dänisch, `nld` Niederländisch, `eng` Englisch, `fin` Finnisch, `fra` Französisch, `deu` Deutsch, `ell` Griechisch, `heb` Hebräisch, `hun` Ungarisch, `isl` Isländisch, `gle` Irisch, `ita` Italienisch, `jpn` Japanisch, `kor` Koreanisch, `lat` Latein, `nor` Norwegisch, `pol` Polnisch, `por` Portugiesisch, `rus` Russisch, `spa` Spanisch, `swe` Schwedisch, `tur` Türkisch, `ukr` Ukrainisch, `zxx` Kein Gesang, `mul` Mehrere Sprachen |
| Liedtext | `LYRICS` | `USLT`, `©lyr` | Der Songtext. Manche Webseiten und Programme schreiben hier eigene Bemerkungen hinein. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Textdichter | `LYRICIST` | `TEXT`, – | Wer den Liedtext geschrieben hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Medium | `MEDIA` | `TMED`, – | Auf welchem Tonträger die Musik erschienen ist. [mehr](https://musicbrainz.org/doc/Release/Format) | Zum Beispiel: `CD`, `Digital Media`, `Vinyl`, `12" Vinyl`, `7" Vinyl`, `Cassette`, `CD-R`, `SACD`, `DVD`, `DVD-Audio`, `Blu-ray`, `MiniDisc` |
| Stimmung | `MOOD` | `TMOO`, – | Wie sich der Track anfühlt, in deinen eigenen Worten. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Ursprünglicher Künstler | `ORIGINALARTIST` | `TOPE`, – | Wer es zuerst gespielt hat, bei einer Coverversion. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Ursprüngliches Album | `ORIGINALALBUM` | `TOAL`, – | Das Album, auf dem der Track zuerst erschienen ist. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Untertitel | `SUBTITLE` | `TIT3`, – | Was zum Titel dazukommt, etwa „Live in Berlin“. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |

## Die Datei selbst

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| Erstveröffentlichung | `ORIGINALDATE` | `TDOR`, – | Wann die Musik zum ersten Mal erschienen ist, auch wenn das hier eine spätere Ausgabe ist. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Hier sollte ein Jahr oder ein Datum stehen, etwa 2015, 2015-03 oder 2015-03-27. |
| Erstveröffentlichung | `original release date` |  | Wann die Musik zum ersten Mal erschienen ist, auch wenn das hier eine spätere Ausgabe ist. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Hier sollte ein Jahr oder ein Datum stehen, etwa 2015, 2015-03 oder 2015-03-27. |
| Erstveröffentlichung | `OriginalReleaseDate` |  | Wann die Musik zum ersten Mal erschienen ist, auch wenn das hier eine spätere Ausgabe ist. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte ein Jahr oder ein Datum stehen, etwa 2015, 2015-03 oder 2015-03-27. |
| Jahr der Erstveröffentlichung | `ORIGINALYEAR` | `TORY`, – | Wann die Musik zum ersten Mal erschienen ist, auch wenn das hier eine spätere Ausgabe ist. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Hier sollte ein Jahr mit vier Ziffern stehen, etwa 2015. |
| Erscheinungsdatum | `ReleaseDate` | `TDRL`, – | Wann diese Ausgabe erschienen ist. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte ein Jahr oder ein Datum stehen, etwa 2015, 2015-03 oder 2015-03-27. |
| Erscheinungsdatum | `release date` |  | Wann diese Ausgabe erschienen ist. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte ein Jahr oder ein Datum stehen, etwa 2015, 2015-03 oder 2015-03-27. |
| Zeitpunkt des Taggens | `TaggingTime` | `TDTG`, – | Wann die Tags geschrieben wurden. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Zeitpunkt des Taggens | `Tagging time` |  | Wann die Tags geschrieben wurden. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Zeitpunkt des Kodierens | `EncodingTime` | `TDEN`, – | Wann die Datei gemacht wurde. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Länge | `Length` | `TLEN`, – | Wie lang der Track ist, in Tausendstelsekunden. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Dateityp | `FileType` | `TFLT`, – | In welchem Format der Ton gespeichert ist. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Ursprünglicher Dateiname | `OriginalFileName` | `TOFN`, – | Wie die Datei einmal hieß. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Medium | `OriginalMediaType` |  | Auf welchem Tonträger die Musik erschienen ist. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Ursprüngliches Album | `OriginalAlbumTitle` |  | Das Album, auf dem der Track zuerst erschienen ist. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Webseite der Datei | `AudioFileUrl` | `WOAF`, – | Eine Seite im Internet über diese Datei. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Webseite der Quelle | `AudioSourceUrl` | `WOAS`, – | Woher der Ton kommt. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Webseite des Labels | `PublisherUrl` | `WPUB`, – | Die Seite der Plattenfirma im Internet. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Webseite des Labels | `publisher url` |  | Die Seite der Plattenfirma im Internet. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Webseite über die Rechte | `CopyrightUrl` | `WCOP`, – | Wo die Nutzungsbedingungen stehen. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Webseite | `WXXX…` | `WXXX`, – | Eine Adresse im Internet, vielleicht mit eigenem Namen. Webseiten machen hier oft Werbung für sich. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Webseite | `URL` |  | Eine Adresse im Internet mit einem eigenen Namen. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Webseite der Datei | `file webpage url` |  | Eine Seite im Internet über diese Datei. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Webseite des Künstlers | `WEBSITE` | `WOAR`, – | Die Seite des Künstlers im Internet. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Nutzungsbedingungen | `USER` | `USER`, – | Was du mit der Datei machen darfst. Webseiten schreiben hier oft ihren Namen hinein. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Nutzungsbedingungen | `USER - Terms of use` |  | Was du mit der Datei machen darfst. Webseiten schreiben hier oft ihren Namen hinein. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Abspielzähler | `PCNT` | `PCNT`, – | Wie oft der Track abgespielt wurde. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine ganze Zahl stehen. |
| Inhaltsverzeichnis der CD | `MCDI` |  | Daran erkennen Programme die CD, von der der Track stammt. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Nichts: groovelint zeigt es nur an. |
| Lautheit | `RVA2…` |  | Um wie viel Player diesen Track lauter oder leiser machen, damit alle gleich laut sind. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Nichts: groovelint zeigt es nur an. |
| ID | `UFID…` | `UFID`, – | Die Nummer des Tracks in einer Datenbank. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Bewertung in Traktor | `Popularimeter (traktor…` | `POPM`, – | **Traktor:** Die Sterne in Traktor. [mehr](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) | Eins davon: `51` ★, `102` ★★, `153` ★★★, `204` ★★★★, `255` ★★★★★ |
| Bewertung | `Popularimeter…` | `POPM`, – | Die Bewertung in Sternen. Jedes Programm hat eine eigene, und sein Name steht hinter dieser. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Eins davon: `1` ★, `13` ½, `54` ★½, `64` ★★, `118` ★★½, `128` ★★★, `186` ★★★½, `196` ★★★★, `242` ★★★★½, `255` ★★★★★ |
| Kommentar mit Beschreibung | `Comment (…` | `COMM`, – | Ein Programm oder eine Webseite hat ihn eingetragen, zusätzlich zu deinem eigenen Kommentar. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Liedtext mit Beschreibung | `Lyrics (…` | `USLT`, – | Ein Programm oder eine Webseite hat ihn eingetragen, zusätzlich zum Liedtext. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Webseite zum Kaufen | `CommercialInformationUrl` | `WCOM`, – | Wo es den Track zu kaufen gibt. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Webseite zum Bezahlen | `PaymentUrl` | `WPAY`, – | Wo man den Track bezahlen kann. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Radiosender | `RadioStation` | `TRSN`, – | Das Internetradio, aus dem die Aufnahme stammt. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Betreiber des Radiosenders | `RadioStationOwner` | `TRSO`, – | Wer das Internetradio betreibt. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Webseite des Radiosenders | `RadioStationUrl` | `WORS`, – | Die Seite des Internetradios. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Besitzer der Datei | `FILEOWNER` | `TOWN`, – | Wem die Datei gehört. Webseiten tragen hier oft ihren Namen ein. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Hinweis zur Produktion | `PRODUCEDNOTICE` | `TPRO`, – | Wem die Rechte an der Aufnahme gehören. Am Anfang steht das Jahr. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Liedtext | `UNSYNCEDLYRICS` |  | Der Songtext. Manche Webseiten und Programme schreiben hier eigene Bemerkungen hinein. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Liedtext | `UnsyncLyrics` |  | Der Songtext. Manche Webseiten und Programme schreiben hier eigene Bemerkungen hinein. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |

## Die Veröffentlichung

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| Katalognummer | `CATALOGNUMBER` |  | Die Nummer, die die Plattenfirma dieser Veröffentlichung gegeben hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Katalognummer | `Catalog #` |  | Die Nummer, die die Plattenfirma dieser Veröffentlichung gegeben hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Katalognummer | `CATALOG#` |  | Die Nummer, die die Plattenfirma dieser Veröffentlichung gegeben hat. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Barcode | `BARCODE` |  | Die Nummer unter dem Strichcode auf dem Cover. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Ein Barcode hat 8, 12, 13 oder 14 Ziffern und sonst nichts. |
| ASIN | `ASIN` |  | **Amazon:** Die Nummer des Albums bei Amazon. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Eine ASIN hat zehn Buchstaben oder Ziffern, etwa B000002UAL. |
| Schrift | `SCRIPT` |  | Die Buchstaben, in denen die Titel geschrieben sind. [mehr](https://www.unicode.org/iso15924/iso15924-codes.html) | Eins davon: `Latn` Lateinisch, `Arab` Arabisch, `Cyrl` Kyrillisch, `Deva` Devanagari, `Grek` Griechisch, `Hebr` Hebräisch, `Hans` Chinesisch, vereinfacht, `Hant` Chinesisch, traditionell, `Jpan` Japanisch, `Kore` Koreanisch, `Thai` Thailändisch, `Qaaa` Mehrere Schriften |
| Künstler, einzeln | `ARTISTS` |  | Jeder Künstler einzeln, während „Künstler“ sie so enthält, wie sie auf dem Cover stehen. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Künstler wie auf dem Cover | `Artist Credit` |  | Der Name, wie er auf dieser Veröffentlichung steht. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Album-Künstler wie auf dem Cover | `Album Artist Credit` |  | Der Name, wie er auf dieser Veröffentlichung steht. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) |  |
| Art der Veröffentlichung | `RELEASETYPE` |  | Ob es ein Album, eine Single oder eine EP ist, und ob es eine Zusammenstellung oder live ist. [mehr](https://musicbrainz.org/doc/Release_Group/Type) | MusicBrainz kennt album, single, ep, broadcast und other, und dazu zum Beispiel compilation, live, remix oder dj-mix. Trenne mehrere mit einem Semikolon. Zum Beispiel: `album`, `single`, `ep`, `broadcast`, `other`, `album; compilation`, `album; live`, `album; remix`, `album; dj-mix`, `album; soundtrack` |
| Art der Veröffentlichung | `MusicBrainz Album Type` |  | **MusicBrainz:** Ob es ein Album, eine Single oder eine EP ist, und ob es eine Zusammenstellung oder live ist. [mehr](https://musicbrainz.org/doc/Release_Group/Type) | MusicBrainz kennt album, single, ep, broadcast und other, und dazu zum Beispiel compilation, live, remix oder dj-mix. Trenne mehrere mit einem Semikolon. Zum Beispiel: `album`, `single`, `ep`, `broadcast`, `other`, `album; compilation`, `album; live`, `album; remix`, `album; dj-mix`, `album; soundtrack` |
| Status der Veröffentlichung | `RELEASESTATUS` |  | Ob die Plattenfirma sie selbst herausgebracht hat. [mehr](https://musicbrainz.org/doc/Release) | Eins davon: `official` Offiziell, `promotion` Promo, `bootleg` Bootleg, `pseudo-release` Pseudo-Veröffentlichung, etwa eine Übersetzung, `withdrawn` Zurückgezogen, `expunged` Nachträglich gelöscht, `cancelled` Abgesagt |
| Status der Veröffentlichung | `MusicBrainz Album Status` |  | **MusicBrainz:** Ob die Plattenfirma sie selbst herausgebracht hat. [mehr](https://musicbrainz.org/doc/Release) | Eins davon: `official` Offiziell, `promotion` Promo, `bootleg` Bootleg, `pseudo-release` Pseudo-Veröffentlichung, etwa eine Übersetzung, `withdrawn` Zurückgezogen, `expunged` Nachträglich gelöscht, `cancelled` Abgesagt |
| Land der Veröffentlichung | `RELEASECOUNTRY` |  | Wo diese Ausgabe erschienen ist. [mehr](https://musicbrainz.org/doc/Release) | Ein Ländercode von MusicBrainz, etwa `DE`, oder `XW` für die ganze Welt |
| Land der Veröffentlichung | `MusicBrainz Album Release Country` |  | **MusicBrainz:** Wo diese Ausgabe erschienen ist. [mehr](https://musicbrainz.org/doc/Release) | Ein Ländercode von MusicBrainz, etwa `DE`, oder `XW` für die ganze Welt |

## Datenbanken

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| MusicBrainz: Aufnahme | `MusicBrainz Track Id` | `UFID`, – | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Aufnahme | `MUSICBRAINZ_TRACKID` |  | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Track auf der Veröffentlichung | `MusicBrainz Release Track Id` |  | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Track auf der Veröffentlichung | `MUSICBRAINZ_RELEASETRACKID` |  | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Veröffentlichung | `MusicBrainz Album Id` |  | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Veröffentlichung | `MUSICBRAINZ_ALBUMID` |  | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Veröffentlichungsgruppe | `MusicBrainz Release Group Id` |  | **MusicBrainz:** Alle Ausgaben eines Albums zusammen bei musicbrainz.org. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Veröffentlichungsgruppe | `MUSICBRAINZ_RELEASEGROUPID` |  | **MusicBrainz:** Alle Ausgaben eines Albums zusammen bei musicbrainz.org. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Künstler | `MusicBrainz Artist Id` |  | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Künstler | `MUSICBRAINZ_ARTISTID` |  | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Album-Künstler | `MusicBrainz Album Artist Id` |  | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| MusicBrainz: Album-Künstler | `MUSICBRAINZ_ALBUMARTISTID` |  | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| – | `MusicBrainz…` |  | **MusicBrainz:** Welcher Eintrag bei musicbrainz.org das ist. Damit muss niemand noch einmal suchen. [mehr](https://musicbrainz.org/doc/MusicBrainz_Identifier) |  |
| AcoustID | `Acoustid Id` |  | **AcoustID:** Die Nummer, unter der acoustid.org den Klang des Tracks kennt. [mehr](https://acoustid.org) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| AcoustID | `ACOUSTID_ID` |  | **AcoustID:** Die Nummer, unter der acoustid.org den Klang des Tracks kennt. [mehr](https://acoustid.org) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| – | `Acoustid…` |  | **AcoustID:** Der Fingerabdruck des Klangs oder seine Nummer bei acoustid.org. Daran lässt sich der Track erkennen. [mehr](https://acoustid.org) |  |
| MusicIP PUID | `MusicIP PUID` |  | **MusicIP:** Die Nummer des Klangs bei MusicIP, das es nicht mehr gibt. An seine Stelle ist AcoustID getreten. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | So eine ID hat 32 Zeichen von 0 bis 9 und a bis f in fünf Gruppen, etwa 1f9df192-a621-4f54-8850-2c5373b7eac9. |
| – | `Discogs…` |  | **Discogs:** Welcher Eintrag bei discogs.com das ist. [mehr](https://www.discogs.com) |  |
| Discogs: Veröffentlichung | `URL_DISCOGS_RELEASE_SITE` |  | **Discogs:** Die Seite dieser Veröffentlichung bei discogs.com. [mehr](https://www.discogs.com) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Wikipedia: Veröffentlichung | `URL_WIKIPEDIA_RELEASE_SITE` |  | **Wikipedia:** Die Seite dieser Veröffentlichung bei Wikipedia. [mehr](https://www.wikipedia.org) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| Webseite des Künstlers | `URL_OFFICIAL_ARTIST_SITE` |  | Die Seite des Künstlers im Internet. [mehr](https://picard-docs.musicbrainz.org/en/appendices/tag_mapping.html) | Hier sollte eine Adresse stehen, die mit http:// oder https:// anfängt. |
| TuneCortex-ID | `http://tunecortex.com` | `UFID`, – | **beaTunes:** Die Nummer des Tracks in der Datenbank von beaTunes. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| TuneCortex-ID | `TuneCortex` |  | **beaTunes:** Die Nummer des Tracks in der Datenbank von beaTunes. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Gracenote-ID | `http://www.cddb.com/id3/taginfo1.html` | `UFID`, – | **Gracenote:** Die Nummer des Tracks bei Gracenote, früher CDDB. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Beatport-ID | `http://www.beatport.com` | `UFID`, – | **Beatport:** Die Nummer des Tracks bei Beatport. [mehr](https://www.beatport.com) |  |

## DJ-Programme

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| Traktor | `TRAKTOR4` |  | **Traktor:** Beatgrid, Cue-Punkte, Wellenform und was Traktor sonst über den Track weiß. groovelint lässt das unverändert, außer du setzt einen Load-Marker. [mehr](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) | Nichts: groovelint zeigt es nur an. |
| Traktor, alte Version | `traktor@native-instruments.de` |  | **Traktor:** Cue-Punkte und was eine alte Version von Traktor über den Track wusste. [mehr](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) | Nichts: groovelint zeigt es nur an. |
| Erscheinungsdatum in Traktor | `TraktorReleaseDate` |  | **Traktor:** Das Erscheinungsdatum, wie Traktor es anzeigt. [mehr](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Remixer in Traktor | `TraktorRemixer` |  | **Traktor:** Wer diese Version gemacht hat, wie Traktor es anzeigt. [mehr](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Spitze in Traktor | `TraktorPeakDB` |  | **Traktor:** Die lauteste Stelle im Track, wie Traktor sie gemessen hat. [mehr](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Lautheit in Traktor | `TraktorPerceivedDB` |  | **Traktor:** Wie laut der Track wirkt, wie Traktor es gemessen hat. [mehr](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Traktor-ID | `TraktorID` |  | **Traktor:** Die Nummer des Tracks in Traktor. [mehr](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| – | `Traktor…` |  | **Traktor:** Schreibt Traktor für sich selbst. [mehr](https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html) |  |
| Serato: Tempo und Pegel | `Serato Autotags` |  | **Serato:** Das Tempo und der Pegel, die Serato gefunden hat. [mehr](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) | Nichts: groovelint zeigt es nur an. |
| Serato: Beatgrid | `Serato BeatGrid` |  | **Serato:** Wo die Schläge sind, für Serato. [mehr](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) | Nichts: groovelint zeigt es nur an. |
| Serato: Cue-Punkte | `Serato Markers_` |  | **Serato:** Cue-Punkte, Loops und die Farbe des Tracks, für Serato. [mehr](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) | Nichts: groovelint zeigt es nur an. |
| Serato: Cue-Punkte (neu) | `Serato Markers2` |  | **Serato:** Cue-Punkte, Loops und die Farbe des Tracks, für Serato. [mehr](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) | Nichts: groovelint zeigt es nur an. |
| Serato: Wellenform | `Serato Overview` |  | **Serato:** Die Wellenform des ganzen Tracks, für Serato. [mehr](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) | Nichts: groovelint zeigt es nur an. |
| Serato: Analyse | `Serato Analysis` |  | **Serato:** Welche Version von Serato den Track analysiert hat. [mehr](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) | Nichts: groovelint zeigt es nur an. |
| Serato: Stellen in der Datei | `Serato Offsets_` |  | **Serato:** Schreibt Serato für sich selbst, damit es sich in der Datei zurechtfindet. [mehr](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) | Nichts: groovelint zeigt es nur an. |
| Serato: Pegel | `SeratoGain` |  | **Serato:** Um wie viel Serato diesen Track lauter oder leiser macht, damit alle gleich laut sind. [mehr](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) | Nichts: groovelint zeigt es nur an. |
| – | `Serato…` |  | **Serato:** Beatgrid, Cue-Punkte, Loops oder die Wellenform für Serato. [mehr](https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html) | Nichts: groovelint zeigt es nur an. |
| PCDJ | `PCDJ…` |  | **PCDJ:** Cue-Punkte und die Lautheit für das DJ-Programm PCDJ. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Energie | `EnergyLevel` |  | **Mixed In Key, beaTunes:** Wie energiegeladen ein Track ist, von 1 bis 10. DJs bauen damit ein Set auf. [mehr](https://mixedinkey.com/workflows/add-key-and-bpm-tags/) | Eins davon: `1`, `2`, `3`, `4`, `5`, `6`, `7`, `8`, `9`, `10` |
| Energie | `ENERGY` |  | **Mixed In Key, beaTunes:** Wie energiegeladen ein Track ist, von 1 bis 10. DJs bauen damit ein Set auf. [mehr](https://mixedinkey.com/workflows/add-key-and-bpm-tags/) | Eins davon: `1`, `2`, `3`, `4`, `5`, `6`, `7`, `8`, `9`, `10` |
| Tonart | `Initial key` |  | Die Tonart der Musik, als Noten, auf dem Camelot-Rad oder als Open Key. DJs mischen Tracks, deren Tonarten zusammenpassen. [mehr](https://mixedinkey.com/workflows/add-key-and-bpm-tags/) | Eine Tonart, etwa `Am`, `8A` oder `1m` |
| BPM | `BPM (beats per minute)` |  | Das Tempo in Schlägen pro Minute. M4A-Dateien nehmen nur ganze Zahlen. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) | Hier sollte eine Zahl bis 999 stehen, etwa 128 oder 127.98. |

## beaTunes

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| BPM, genau | `fBPM` |  | **beaTunes:** Das Tempo mit Nachkommastellen, für Programme, die sonst nur ganze Zahlen kennen. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) | Hier sollte eine Zahl bis 999 stehen, etwa 128 oder 127.98. |
| BPM, wie sicher | `fBPMQuality` |  | **beaTunes:** Wie sicher sich beaTunes beim Tempo ist. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Stimmung des Tons | `Tuning` |  | **beaTunes:** Wie hoch der Track gestimmt ist, verglichen mit dem üblichen A mit 440 Hz. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Verfahren für die Stimmung | `TuningAlgorithm` |  | **beaTunes:** Mit welchem Verfahren die Stimmung ermittelt wurde. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Farbe | `beaTunes_COLOR` |  | **beaTunes:** Eine Farbe, die für den Klang des Tracks steht. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) | Eine Farbe mit sechs Zeichen von 0 bis 9 und a bis f, etwa `00b8ff` |
| Spektrum | `beaTunes_SPECTRUM` |  | **beaTunes:** Wie stark der Track in mehreren Bereichen von tief bis hoch ist. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| – | `beaTunes…` |  | **beaTunes:** Ein Ergebnis der Analyse von beaTunes, damit es nicht noch einmal rechnen muss. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Verfahren für die Tonart | `KeyAlgorithm` |  | **beaTunes:** Mit welchem Verfahren die Tonart erkannt wurde. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Verfahren für die Schläge | `BeatsAlgorithm` |  | **beaTunes:** Mit welchem Verfahren die Beats erkannt wurden. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Verfahren für die BPM | `BPMAlgorithm` |  | **beaTunes:** Mit welchem Verfahren das Tempo erkannt wurde. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Verfahren für die Taktart | `TimeSignatureAlgorithm` |  | **beaTunes:** Mit welchem Verfahren die Taktart erkannt wurde. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Schläge | `Beats` |  | **beaTunes:** Wo die Beats liegen. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Taktart | `Meter` |  | **beaTunes:** Die Taktart, z. B. 4/4. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) | Hier sollte eine Taktart stehen, etwa 4/4. |
| Ähnliche Teile | `Similarities` |  | **beaTunes:** Welche Teile des Tracks sich ähneln. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Lautheit, Durchschnitt | `RMSMean` |  | **beaTunes:** Wie laut der Track im Durchschnitt ist. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Lautheit, Schwankung | `RMSStandardDeviation` |  | **beaTunes:** Wie stark die Lautstärke schwankt. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Rauschen oder Töne | `RelativeSpectralEntropyMean` |  | **beaTunes:** Ob es eher nach Rauschen klingt (nahe 1) oder nach klaren Tönen (nahe 0). [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Helligkeit | `SpectralCentroidMean` |  | **beaTunes:** Wie hell der Track klingt: je höher, desto mehr Höhen. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Breite des Klangs | `SpectralSpreadMean` |  | **beaTunes:** Wie breit sich der Klang von tief bis hoch verteilt. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Stärke des Rhythmus | `SpectralFluctuationPeak` |  | **beaTunes:** Wie ausgeprägt der Rhythmus ist. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |
| Änderungen im Klang | `SpectralNoveltyMean` |  | **beaTunes:** Wie oft sich der Klang ändert. [mehr](https://help.beatunes.com/discussions/problems/60376-beatunes-adding-unwanted-id3-tags) |  |

## Lautheit

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| Lautheit des Tracks | `REPLAYGAIN_TRACK_GAIN` |  | **ReplayGain:** Um wie viel Player den Track lauter oder leiser stellen, damit alle gleich laut sind. Der Ton selbst bleibt unverändert. [mehr](https://wiki.hydrogenaud.io/index.php/ReplayGain) | Hier sollte eine Zahl mit dB stehen, etwa -7.35 dB. |
| Spitze des Tracks | `REPLAYGAIN_TRACK_PEAK` |  | **ReplayGain:** Die lauteste Stelle im Track, 1 ist das Maximum. Damit übersteuern Player nicht, wenn sie ihn lauter stellen. [mehr](https://wiki.hydrogenaud.io/index.php/ReplayGain) | Hier sollte eine Zahl stehen, etwa 0.988. |
| Lautheit des Albums | `REPLAYGAIN_ALBUM_GAIN` |  | **ReplayGain:** Dasselbe für das ganze Album, damit leise Tracks darauf leise bleiben. [mehr](https://wiki.hydrogenaud.io/index.php/ReplayGain) | Hier sollte eine Zahl mit dB stehen, etwa -7.35 dB. |
| Spitze des Albums | `REPLAYGAIN_ALBUM_PEAK` |  | **ReplayGain:** Die lauteste Stelle auf dem ganzen Album. [mehr](https://wiki.hydrogenaud.io/index.php/ReplayGain) | Hier sollte eine Zahl stehen, etwa 0.988. |
| – | `ReplayGain…` |  | **ReplayGain:** Damit alle Tracks gleich laut abgespielt werden. [mehr](https://wiki.hydrogenaud.io/index.php/ReplayGain) |  |
| – | `MP3Gain…` |  | **MP3Gain:** MP3Gain hat die Lautstärke geändert und kann das hiermit zurücknehmen. [mehr](https://wiki.hydrogenaud.io/index.php/ReplayGain) |  |

## iTunes und Apple Music

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| Lautstärke anpassen | `iTunNORM` |  | **iTunes, Apple Music:** Die Lautstärke für „Lautstärke anpassen“ (Sound Check), damit alle Tracks gleich laut sind. [mehr](https://community.mp3tag.de/t/itunes-special-tags/12409) | Nichts: groovelint zeigt es nur an. |
| Pausen | `iTunSMPB` |  | **iTunes, Apple Music:** Wie viel Stille am Anfang und am Ende ist, für die Wiedergabe ohne Lücken. [mehr](https://community.mp3tag.de/t/itunes-special-tags/12409) | Nichts: groovelint zeigt es nur an. |
| Ohne Pausen | `iTunPGAP` |  | **iTunes, Apple Music:** Der Track gehört zu einem Album ohne Lücken. [mehr](https://community.mp3tag.de/t/itunes-special-tags/12409) | Nichts: groovelint zeigt es nur an. |
| Ohne Pausen | `ITUNESGAPLESS` | –, `pgap` | **iTunes, Apple Music:** Ob der Track ohne Pause in den nächsten übergeht. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | Eins davon: `1` Ja, `0` Nein |
| Expliziter Text | `ITUNESADVISORY` | –, `rtng` | **iTunes, Apple Music:** Ob der Liedtext nicht für Kinder gedacht ist. Apple zeigt dann ein E an. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | Eins davon: `0` Keine Angabe, `1` Explizit, `2` Bereinigte Fassung, `4` Explizit (alter Wert) |
| Expliziter Text | `PARENTALADVISORY` |  | **iTunes, Apple Music:** Ob der Liedtext nicht für Kinder gedacht ist. Apple zeigt dann ein E an. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | Eins davon: `0` Keine Angabe, `1` Explizit, `2` Bereinigte Fassung, `4` Explizit (alter Wert) |
| Art des Mediums | `ITUNESMEDIATYPE` | –, `stik` | **iTunes, Apple Music:** Wo iTunes die Datei einordnet: zum Beispiel Musik, Hörbücher oder Videos. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | Eins davon: `0` Film (alter Wert), `1` Musik, `2` Hörbuch, `6` Musikvideo, `9` Film, `10` Fernsehsendung, `11` Booklet, `14` Klingelton, `21` Podcast, `23` iTunes U |
| CD des Imports | `iTunes_CDDB…` |  | **iTunes, Apple Music:** Von welcher CD der Track importiert wurde. [mehr](https://community.mp3tag.de/t/itunes-special-tags/12409) | Nichts: groovelint zeigt es nur an. |
| – | `iTun…` |  | **iTunes, Apple Music:** Schreibt iTunes für sich selbst. [mehr](https://community.mp3tag.de/t/itunes-special-tags/12409) | Nichts: groovelint zeigt es nur an. |
| Konto des Kaufs | `apID` | –, `apID` | **iTunes, Apple Music:** Mit welchem Konto der Track gekauft wurde. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| Konto des Kaufs | `account_id` |  | **iTunes, Apple Music:** Mit welchem Konto der Track gekauft wurde. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| Käufer | `ownr` | –, `ownr` | **iTunes, Apple Music:** Wer den Track gekauft hat. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| Art des Kontos | `akID` | –, `akID` | **iTunes, Apple Music:** Mit welcher Art von Konto der Track gekauft wurde. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | Eins davon: `0` iTunes, `1` AOL |
| Art des Kontos | `account_type` |  | **iTunes, Apple Music:** Mit welcher Art von Konto der Track gekauft wurde. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | Eins davon: `0` iTunes, `1` AOL |
| Art des Mediums | `media_type` |  | **iTunes, Apple Music:** Wo iTunes die Datei einordnet: zum Beispiel Musik, Hörbücher oder Videos. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | Eins davon: `0` Film (alter Wert), `1` Musik, `2` Hörbuch, `6` Musikvideo, `9` Film, `10` Fernsehsendung, `11` Booklet, `14` Klingelton, `21` Podcast, `23` iTunes U |
| Land des Stores | `sfID` | –, `sfID` | **iTunes, Apple Music:** In welchem iTunes Store der Track gekauft wurde. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) | Eins davon: `143441` USA, `143442` Frankreich, `143443` Deutschland, `143444` Vereinigtes Königreich, `143445` Österreich, `143446` Belgien, `143447` Finnland, `143448` Griechenland, `143449` Irland, `143450` Italien, `143451` Luxemburg, `143452` Niederlande, `143453` Portugal, `143454` Spanien, `143455` Kanada, `143456` Schweden, `143457` Norwegen, `143458` Dänemark, `143459` Schweiz, `143460` Australien, `143461` Neuseeland, `143462` Japan |
| Kaufdatum | `purd` | –, `purd` | **iTunes, Apple Music:** Wann der Track gekauft wurde. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| iTunes: Track-ID | `cnID` | –, `cnID` | **iTunes, Apple Music:** Die Nummer im iTunes Store. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| iTunes: Künstler-ID | `atID` | –, `atID` | **iTunes, Apple Music:** Die Nummer im iTunes Store. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| iTunes: Album-ID | `plID` | –, `plID` | **iTunes, Apple Music:** Die Nummer im iTunes Store. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| iTunes: Genre-ID | `geID` | –, `geID` | **iTunes, Apple Music:** Die Nummer im iTunes Store. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| iTunes: Komponisten-ID | `cmID` | –, `cmID` | **iTunes, Apple Music:** Die Nummer im iTunes Store. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| ID des Lieferanten | `xid` | –, `xid` | **iTunes, Apple Music:** Die Nummer, die die Plattenfirma dem Track gegeben hat. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| ID des Lieferanten | `AppleXid` |  | **iTunes, Apple Music:** Die Nummer, die die Plattenfirma dem Track gegeben hat. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| Qualität beim Kauf | `flvr` | –, `flvr` | **iTunes, Apple Music:** In welcher Qualität der Track gekauft wurde. [mehr](https://github.com/sergiomb2/libmp4v2/wiki/iTunesMetadata) |  |
| Format der ursprünglichen Datei | `major_brand` |  | **FFmpeg:** Übrig vom Umwandeln einer M4A- oder MP4-Datei. Das braucht niemand. [mehr](https://ffmpeg.org/ffmpeg-formats.html) |  |
| Version der ursprünglichen Datei | `minor_version` |  | **FFmpeg:** Übrig vom Umwandeln einer M4A- oder MP4-Datei. Das braucht niemand. [mehr](https://ffmpeg.org/ffmpeg-formats.html) |  |
| Formate der ursprünglichen Datei | `compatible_brands` |  | **FFmpeg:** Übrig vom Umwandeln einer M4A- oder MP4-Datei. Das braucht niemand. [mehr](https://ffmpeg.org/ffmpeg-formats.html) |  |

## Windows Media Player

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| Art des Mediums | `WM/MediaClassPrimaryID` |  | **Windows Media Player:** Ob es Musik, Sprache oder Video ist. Andere Programme brauchen das nicht. [mehr](https://learn.microsoft.com/en-us/windows/win32/wmformat/wm-mediaprimaryid) |  |
| Art des Mediums, genauer | `WM/MediaClassSecondaryID` |  | **Windows Media Player:** Genauer: z. B. ein Hörbuch, Nachrichten oder Ton aus einem Spiel. [mehr](https://learn.microsoft.com/en-us/windows/win32/wmformat/wm-mediasecondaryid) |  |
| Quelle der Tags | `WM/Provider` |  | **Windows Media Player:** Aus welcher Datenbank die Tags stammen. [mehr](https://learn.microsoft.com/en-us/windows/win32/wmp/commonly-used-windows-media-file-attributes) |  |
| – | `WM/…` |  | **Windows Media Player:** Schreibt der Windows Media Player für sich selbst. [mehr](https://learn.microsoft.com/en-us/windows/win32/wmp/commonly-used-windows-media-file-attributes) |  |
| Zune-ID | `Zune…` |  | **Zune:** Die Nummer des Tracks, des Albums oder des Künstlers im Store von Microsoft, den es nicht mehr gibt. [mehr](https://learn.microsoft.com/en-us/windows/win32/wmp/commonly-used-windows-media-file-attributes) |  |
| Lautheit, Durchschnitt | `AverageLevel` |  | **Windows Media Player:** Wie laut der Track im Durchschnitt ist, damit alle gleich laut abgespielt werden. [mehr](https://www.exiftool.org/TagNames/ID3.html) |  |
| Spitze | `PeakValue` |  | **Windows Media Player:** Die lauteste Stelle im Track, damit alle gleich laut abgespielt werden. [mehr](https://www.exiftool.org/TagNames/ID3.html) |  |

## Andere Programme

| Name | In der Datei | MP3, M4A | Was es sagt | Was hineingehört |
|---|---|---|---|---|
| Bewertung | `FMPS_Rating` |  | **Amarok, Clementine:** Die Bewertung von 0 bis 1, für freie Player. [mehr](https://www.freedesktop.org/wiki/Specifications/free-media-player-specs/) | Hier sollte eine Zahl von 0 bis 1 stehen, etwa 0.8. |
| Compilations | `FMPS_Albums_Compilations` |  | **Amarok:** Auf welchen Zusammenstellungen der Track ist, für freie Player. [mehr](https://www.freedesktop.org/wiki/Specifications/free-media-player-specs/) |  |
| ACID | `SfAcid…` |  | **ACID:** Tempo, Schläge und Tonart für das Programm ACID. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Sound Forge: Marken | `SfMarkers` |  | **Sound Forge:** Markierte Stellen für das Programm Sound Forge. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| RealPlayer | `RealJukebox…` |  | **RealPlayer:** Tags des alten RealPlayers. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Google Play Music | `Google/Store…` |  | **Google Play Music:** Eine Nummer aus dem Store von Google, den es nicht mehr gibt. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| XMP | `XMP` |  | **Adobe:** Tags von Adobe-Programmen wie Audition. [mehr](https://www.exiftool.org/TagNames/ID3.html) |  |
| Datum des Rippens | `Rip date` |  | Wann der Track von der CD oder Platte kopiert wurde. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Programm zum Rippen | `Ripping tool` |  | Mit welchem Programm der Track von der CD oder Platte kopiert wurde. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Encoder | `tool` |  | Das Programm, das die Datei gemacht hat, und seine Einstellungen. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Encoder | `SOFTWARE` |  | Das Programm, das die Datei gemacht hat, und seine Einstellungen. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Encoder | `Encoding Tool` |  | Das Programm, das die Datei gemacht hat, und seine Einstellungen. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Quelle | `Source` |  | Wovon der Track kopiert wurde, etwa von CD oder Vinyl. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Art der Veröffentlichung | `Release type` |  | Ob es zum Beispiel ein Album, eine Single oder eine EP ist. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| Lieferant | `Supplier` |  | Wer die Datei ins Internet gestellt hat. [mehr](https://mutagen-specs.readthedocs.io/en/latest/id3/id3v2.4.0-frames.html) |  |
| – | `Songs-DB_…` |  | **MediaMonkey:** Ein Feld von MediaMonkey zur freien Verwendung. [mehr](https://www.mediamonkey.com) |  |
