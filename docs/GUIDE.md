# User guide

**English** · [Deutsch](GUIDE.de.md) · [Back to the README](../README.md)

Easier to read and with a search: [gbomacfly.github.io/groovelint](https://gbomacfly.github.io/groovelint/), always
for the latest version. For another version, choose its tag on GitHub.

- [First steps](#first-steps)
- [Proxmox, Unraid and TrueNAS](#proxmox-unraid-and-truenas)
- [Home Assistant](#home-assistant)
- [Finding and fixing problems](#finding-and-fixing-problems)
- [Search](#search)
- [Library](#library)
- [Statistics](#statistics)
- [File browser](#file-browser)
- [Genres](#genres)
- [Tags from file names](#tags-from-file-names)
- [Matching](#matching)
- [Recognize by sound](#recognize-by-sound)
- [Covers](#covers)
- [NFO files](#nfo-files)
- [BPM and key](#bpm-and-key)
- [Duplicates](#duplicates)
- [Quality](#quality)
- [Sorting files](#sorting-files)
- [Playlists](#playlists)
- [Export](#export)
- [Action groups](#action-groups)
- [Inbox](#inbox)
- [ID3v1 and ID3v2](#id3v1-and-id3v2)
- [Preview and undo](#preview-and-undo)
- [Activity](#activity)
- [Notifications](#notifications)
- [Other programs](#other-programs)
- [Prowlarr](#prowlarr)
- [Tdarr](#tdarr)
- [Settings](#settings)
- [Login](#login)
- [Login with OpenID Connect](#login-with-openid-connect)
- [API](#api)
- [MCP](#mcp)
- [Database](#database)
- [Language and colours](#language-and-colours)
- [Backup and moving to another server](#backup-and-moving-to-another-server)
- [What goes to the internet](#what-goes-to-the-internet)
- [Behind a reverse proxy](#behind-a-reverse-proxy)
- [Switching features off](#switching-features-off)
- [Questions and problems](#questions-and-problems)

## First steps

1. Install groovelint as described in the [README](../README.md#installation) and open
   `http://<host>:3230`. It reads your music right away; the top bar shows the progress.
2. The setup asks which folders may be changed, which features and rules you want, and about backups
   and a password. You can skip it, and open it again under *Settings → Setup*.
3. Look at *Problems*. At first there are often many; under *Settings* you can switch off rules
   that do not matter to you.
4. To let groovelint change files:
   - remove `:ro` from the music folder in `docker-compose.yaml` and run `docker compose up -d`,
   - tick the folder under *Settings → Rules and files*.
5. Try it with one album first. Everything can be undone under *Changes*.

What groovelint found is also in the log: `docker compose logs groovelint` shows the version, the
database and its size, the music folders and whether they may be changed.

> [!TIP]
> Leave changing off for folders that Lidarr manages. Otherwise both programs overwrite each
> other's tags.

### If the music belongs to another group

groovelint leaves the owner and the group of a file as they are. It can only do so if it is in that group itself. It often works
without, because new files in some folders inherit the group of the folder. In all others, changing files fails.

`stat -c '%u:%g' FILE` on the server shows the numbers. If it says `1000:100`, for example, add the group `100` below `user` in
`docker-compose.yaml` and run `docker compose up -d`:

```yaml
    user: "1000:1000"
    group_add: ["100"]
```

## Proxmox, Unraid and TrueNAS

None of the three has been tried on a real server yet, only with stand-ins. If something does not work, please
[tell us](https://github.com/gbomacfly/groovelint/issues).

### Proxmox VE

This script creates a small Debian container with groovelint, without Docker. Run it in the shell of the Proxmox host:

```sh
bash -c "$(wget -qO- https://raw.githubusercontent.com/gbomacfly/groovelint/main/packaging/proxmox/create.sh)"
```

It asks for the folder with your music on the host, and whether groovelint may change the files. Without that, the
folder is read-only in the container. The user in the container gets the numbers of the owner of the folder, so nothing
has to change in the permissions of your music. If the folder belongs to root, groovelint can only read it.

Afterwards, the script shows the address. Set a password there first, under *Settings → Login*. Updates come with
`apt update && apt upgrade` in the container.

To answer the questions beforehand, put variables in front, for example `YES=1 MUSIC=/tank/music WRITE=1`. All of them
are at the top of the [script](https://github.com/gbomacfly/groovelint/blob/main/packaging/proxmox/create.sh).

### Unraid

1. The template is not in Community Applications yet, because it is still being tested. The command that gets it is in
   [this pull request](https://github.com/gbomacfly/unraid-templates/pull/1). Run it in a terminal on the server.
2. Open *Docker → Add Container* and choose *groovelint* under *Template*.
3. Check the folder with your music and click *Apply*.

groovelint runs as `nobody:users` (99:100), like most apps on Unraid. To let it change files, set the access mode of the
music folder to *Read/Write* and allow it in groovelint under *Settings → Rules and files*.

### TrueNAS

For version 24.10 or newer, as a custom app:

1. Under *Datasets*, create one dataset each for the configuration and the backups. The user `apps` (568) must be able to
   write to both, and to read the music.
2. Open *Apps → Discover Apps*, then the menu with the three dots, and choose *Install via YAML*.
3. Enter `groovelint` as the name and paste this, with your own paths:

   ```yaml
   services:
     groovelint:
       image: ghcr.io/gbomacfly/groovelint:latest
       user: "568:568"
       restart: unless-stopped
       ports:
         - "3230:3230"
       environment:
         TZ: Europe/Berlin
       volumes:
         - /mnt/tank/groovelint/config:/config
         - /mnt/tank/groovelint/backup:/backup
         - /mnt/tank/music:/music:ro
       read_only: true
       cap_drop: [ALL]
       security_opt: ["no-new-privileges:true"]
   ```

4. When the app is running, open `http://<address of the server>:3230`.

To let groovelint change files, remove `:ro`, give `apps` write access to the music, and allow it in groovelint under
*Settings → Rules and files*.

### Portainer, Synology and others

Whatever takes a Compose file can use the [one of groovelint](https://github.com/gbomacfly/groovelint/blob/main/docker-compose.yaml).
Replace `./config` and `./backup` with full paths, create both folders beforehand, and set `user` to the owner of them.

## Home Assistant

There are two parts, and each works without the other: the app runs groovelint in Home Assistant, and the integration
shows its numbers there.

### App

For Home Assistant OS, with the music on the same device or on a network drive. Apps were called add-ons before.

1. Open *Settings → Apps → Install app*, choose *Repositories* in the menu at the top right and add
   `https://github.com/gbomacfly/ha-apps`.
2. Install *groovelint*. Under *Configuration*, enter the folders with your music, for example `/media/music`.
3. Start the app and turn on *Show in sidebar*.

Your music has to be in the folder `media` or `share` of Home Assistant. Add a network drive under
*Settings → System → Storage* with the usage *Media*. If it is called `music` there, its folder is `/media/music`.

You change the folder in the same place later. Restart the app afterwards and allow groovelint to change files in the new folder, too,
under *Settings*.

- **Login:** in Home Assistant, groovelint needs no password, because you are logged in there already. Only administrators
  see the app.
- **Port:** the port 3230 is closed. Open it under *Configuration → Network* if you want to reach groovelint without Home
  Assistant, for example for [MCP](#mcp), and set a [password](#login) before.
- **Changing files:** allow it in groovelint under *Settings → Rules and files*.
- **Backup:** the backups of Home Assistant contain the database and settings of groovelint, but not your music.

### Integration

[ha-groovelint](https://github.com/gbomacfly/ha-groovelint) shows problems, waiting previews, the size of your collection
and running tasks as entities, and has buttons for scans and backups. It works with the app and with groovelint on any other server.

### Without the integration

This shows the number of problems and adds an action that starts a scan. Put the key into `secrets.yaml` as
`groovelint: "Bearer KEY"`:

```yaml
rest:
  - resource: http://SERVER:3230/api/v1/summary
    headers:
      Authorization: !secret groovelint
    scan_interval: 600
    sensor:
      - name: Problems in the music library
        value_template: "{{ value_json.problems }}"
        state_class: measurement

rest_command:
  groovelint_scan:
    url: http://SERVER:3230/api/v1/scan
    method: post
    headers:
      Authorization: !secret groovelint
```

The key needs the right *Start tasks* for the scan, *Read* is enough for the sensor.

## Finding and fixing problems

*Problems* lists all albums that break a rule. The buttons at the top show one rule only, the
search looks at album, artist and folder. A click opens the album with all tracks.

There you can:

- fix many problems with one click and a preview, see below,
- choose a cover with *Change cover*,
- sort the list by a click on a column, a second click turns it round; *Clear sorting* leads back to the order of the album,
- name all files after their tags, see [Renaming](#renaming),
- set a load marker, if [Traktor](#load-marker-for-traktor) knows the files,
- ignore a rule for this folder or artist. The exceptions are listed under *Settings*.

The button *Fix* appears where the album itself or the file names say what is right:

| Problem | What *Fix* does |
|---|---|
| Missing tags | Album artist, album, date and genre come from the other tracks, title, artist and track number from the file name |
| Different spellings of album title or album artist | the most frequent one for all |
| Missing disc number | if only one disc is possible |
| The same track number twice | the numbers from the file names |
| Titles in CAPITALS or lower case | Every Word In Capitals; the rule is off until you switch it on in the settings |
| Spaces, HTML codes, genres merged before | cleans up |
| Hidden characters in file or folder names | renames: `:` becomes `-`, forbidden and invisible ones go. A folder moves with everything in it, and playlists follow |
| Genre not in your list | takes the spelling of the list, if only that differs; otherwise a button leads to *Genres* |

These have a button of their own:

- **Unreadable or damaged files:** *To the trash*, with cover and lyrics if nothing else is left in the folder. Before that,
  groovelint listens to files with an unreadable tag. If the sound is fine, they stay. The trash is under *Duplicates*.
- **Missing or small cover:** *Search a cover*.
- **Wrong place:** *Sort*, if you have switched on that rule.

Numbers from file names are only used if all names of the disc have different ones and agree with the
other tags. What remains needs your eyes: edit it in the file browser.

If you filter the list by such a rule, one button fixes all albums at once.

Files are read again every six hours, or at once with *Scan now*. Only new and changed files are
read, so this is quick.

## Search

The field at the top of every page searches everything at once: artists, albums, tracks, genres and playlists, but also
pages, settings, rules and the chapters of this guide.

- `/` or Ctrl+K (⌘K on a Mac) jumps into the field from anywhere. In the file browser, `/` is for its own search.
- Several words narrow it down, in any order: `avener lines` finds the track by that artist.
- Accents and upper case do not matter: `bjork` finds *Björk*, and `strasse` finds *Straße*.
- What begins with your words comes first. For each kind you see the best 12, and a link to all others.
- Tracks can be played right there, and lead to the file browser.

*Files* and *Library* have a search of their own for longer lists.

## Library

*Library* lists artists, albums and genres. Each has a page with what you have of it: albums with
covers, tracks, genres, years, and folders with problems. *Show in the file browser* opens the files.

**Change a whole album:** *Change tags of all tracks* on the page of an album shows genre, date, album and album artist. What you
change there applies to all its tracks, what you leave alone stays as it is, even where the tracks differ. *Save* writes at
once and offers to undo, *Preview* shows the changes first. All other tags are in the [file browser](#file-browser).

With *Switch on*, or under *Settings → Information from the internet*, the page also shows what is known
elsewhere:

- **Artist:** a short text and a picture from Wikipedia, dates, origin, members, links, and the
  discography. Albums you do not have are grey and lead to MusicBrainz.
- **Album:** date, label, catalogue number, and the track list with the tracks you do not have in grey.
- **Genre:** a short text.

The page of a folder shows the facts about its album beside the cover: dates, label, discs, tracks, length, quality of the
files and more. They come from the tags. What is missing there comes from MusicBrainz if information from the internet
is switched on; it is marked, because MusicBrainz may mean another edition. Tracks you do not have are listed by name. A
track counts as there if its title fits, or its number and length. Below are links to Wikipedia, MusicBrainz, Discogs and
others; if the right page is not known, a link opens a search there.

The flag of an artist leads to all artists and albums from that country. *Countries* lists them all. The
country is not in your files, so groovelint only knows it for artists whose page you have opened. *Look
them up* asks MusicBrainz for all the others, in the background and at about one per second.

**Artists you do not have yet:** *Find new artists* searches MusicBrainz by name, also by other spellings. A click on a result
opens a page like those of your own artists, with text, picture, facts, links and the discography. All albums are grey
there; if [Prowlarr](#prowlarr) is set up, two icons beside each of them search and download it. Artists you already have are
marked and lead to their own page. If the search of the library or the one at the top does not find an artist, a link leads
there with the same words.

If several artists have the same name, groovelint takes the one whose albums you have. If that does not
help, it asks once. Under *Not the right one, or out of date?* you can paste the address of the right one
or ask again.

Good to know:

- It is off at first, because names are sent to MusicBrainz and Wikipedia. Only those of pages you open
  are sent, what you type under *Find new artists*, or all artists if you use *Look them up*; never files.
- MusicBrainz allows one request per second. The first visit to a page takes a few seconds, afterwards the
  answer is stored in `groovelint.online.db` next to the database. You may delete that file.
- Below the information you see from when it is, and *Refresh* gets it anew. After 30 days, opening the
  page does that by itself. In the settings you can change the number of days, refresh everything at once,
  or switch on the refresh in the background. If nobody answers, the old information stays.
- Nothing is written to your files.
- Set the language of the texts in the settings, such as `de`. Without a text in it, you get
  the English one, or else one in another language.

## Statistics

*Collection → Statistics* shows what is in your music: totals, growth, genres, artists, albums, years, decades, lengths, BPM, keys,
file types, bitrates, folders, how complete the tags are, and records such as the longest track.

- **Tracks, playing time or size:** the buttons at the top choose what the charts count. Everything is in the box that appears when you
  point at a bar, and *As a table* lists the numbers.
- **Only a part:** a folder, a genre, or one of several music folders.
- **Click a bar** to see its files. Most open as rules of a [smart playlist](#smart-playlists), which you can save right away.
- **Added by month** counts since when groovelint knows a file. For what was there at the first scan, it takes the date of the file,
  which other programs may have changed.
- **Spellings** that differ only in capitals count as one, under the more frequent name.
- **Countries** appear as far as they have been looked up under *Library → Countries*.
- **Tracks and problems by day** begin with version 0.14, because groovelint did not keep count before. They appear from the second day on.

## File browser

On the left, choose between folders, genre, artist, album artist, album and year. The files are in
the middle, their tags on the right. With several files selected, you change all of them at once;
fields you leave alone stay as they are.

Files, folders and albums have a small cover; hide it under *Columns → Picture*. The selected file shows
a large one, with *Change cover* below. If the file has no embedded picture, it is the cover of the
folder, and the page says so.

While you type, groovelint suggests values from your own library. *Save* writes at once and offers
to undo; *Preview* shows the changes first. Several genres are separated by a semicolon.

| Key | Effect |
|---|---|
| ↑ ↓ | move; with Shift extend the selection |
| Home, End | first, last file |
| Ctrl/⌘ A | select all |
| Ctrl/⌘ click, Space | add or remove one file |
| Shift click | select up to here |
| Enter | edit the tags |
| Esc | close an explanation or a small menu, otherwise back to the list |
| Ctrl/⌘ S | save |
| Ctrl/⌘ Enter | save and go to the next file |
| ← → | switch between groups and files |
| P | listen to the current file, pause |
| . and , | 10 seconds ahead, back; Shift . is 30 ahead |
| F2 | rename the file |
| / | search |

The buttons above the list do the same with the mouse or a finger: *Select all*, *Select none* and *Invert selection*, which
swaps selected and other files. They count for the files the list shows. If it has several pages, that is the current one.

A click on a column sorts the list, a second click turns it round. *Clear sorting* leads back to the order of
the album: folder, disc, track. The selected file stays selected: if it is on another page of the list afterwards,
that page opens.

A click on the name of an artist, album artist or album opens its page in the [library](#library), and *Back* returns to the
file. To select the file instead, click beside the name.

**Listening:** the button on the picture of a file, or `P`, starts the player at the bottom. It goes on
while you select other files or edit tags. With *Play on*, the next file of the list follows. The browser
itself plays the files: MP3, FLAC, AAC, Ogg and WAV work nearly everywhere, AIFF and Apple Lossless only
in Safari, APE, Musepack, WavPack, DSF and DFF nowhere.

Below the tags there are tools for the selected files, all with a preview:

| Tool | Use |
|---|---|
| Action group | several steps at once, [see below](#action-groups) |
| Search and replace | in one field or the main fields, also with regular expressions |
| Upper and lower case | `Every Word`, `Only the first`, `UPPER CASE`, `lower case` |
| Clean up | needless spaces and codes such as `&amp;` |
| Copy a field | for example artist to album artist, if you like only where it is empty |
| Build a field from others | for example `<artist> - <title>` as comment |
| From the file name | automatically or with a pattern |
| ID3v1 and ID3v2 | bring the two tags of an MP3 together |
| ID3 version | convert to ID3v2.3 or ID3v2.4, [see below](#id3v1-and-id3v2) |
| Number the tracks | in the order of the list, per folder, with total |
| Load marker for Traktor | only for files Traktor knows, [see below](#load-marker-for-traktor) |
| File name from the tags | [see below](#renaming) |
| Sort into folders | moves the files to the places that the [templates](#sorting-files) name; an album moves as a whole, also if only some of its tracks are chosen |

Artist, album artist, composer, remixer, genre and your own fields can have several values: separate
them with a semicolon. Many players and DJ programs only show the first artist, so write
`A feat. B` or `A & B` as one if yours does.

*More fields* lists everything else with a name, for example `ISRC` or `COPYRIGHT`. Change it there, empty
it to remove it, or add a field of your own with a name and a value. In the tools, choose *another
field …* and enter its name. Upper and lower case do not matter in names. With more than 40 files
selected, only the main fields are shown.

groovelint calls about 200 fields by a readable name and says behind the ⓘ what they are for, who writes them and
how they are called in the file, with a link to read more. Point at the sign or tap it. If there is none,
groovelint does not know the field. The page [All tags](TAGS.md) lists them all, with what belongs in them.

- **Lists:** where only certain values make sense, you choose from a list, for example the key, *Compilation*,
  *Energy* or the country of a MusicBrainz release. What is in the file but not on the list stays until you choose
  something else.
- **Notes:** if a date, an ISRC or a web address does not look as it should, a note below the field says how
  it has to look. Usually you can save it all the same. What the file format
  cannot hold, such as a wrong date in an MP3 file, is refused.
- **Lyrics** can have several lines.
- **Entries with a name of their own** in MP3 files: websites, comments, lyrics, ratings and IDs of databases can be there
  several times, each with a name. It stands in brackets behind the field, and every one can be changed or emptied alone.
  Websites that sell or share music often leave their advertising there.
- **Stars** are a list. Every program counts them in its own way, so each has a field of its own. The play counter stays.
- **Colours:** fields such as `beaTunes_COLOR` have a colour picker. Anything else than a colour is refused.

*Other data* shows what programs have calculated for themselves, such as the beat grids of Traktor and Serato or the
loudness of iTunes. groovelint does not change it, apart from the load marker for Traktor.

### Renaming

**One file:** click the pencil ✎ behind its name on the right, or press `F2`. The ending stays. It happens at
once, with undo. Characters that cause trouble on other systems are replaced, `:` by `-` for example.

**A folder:** on the page of the folder, *Rename folder*, with a preview. Change the end of the path to give it
another name, or what stands before it to move it. Everything in it comes along, and playlists get the new paths.

**Several files, from their tags:** *File name from the tags* below the tags in the file browser, or the button of
the same kind on the page of a folder. Choose a pattern such as `[<disc>-]<track> - <title>` or write your own
with the [fields for sorting](#sorting-files). There is always a preview.

The files stay in their folder; to move them, use [Sort](#sorting-files). Lyrics and cue sheets with the same name
come along. A file stays as it is if its new name is taken, if a tag for it is missing, or if its folder is one in
which nothing may be moved.

### Load marker for Traktor

With a load marker, Traktor starts at a certain point when it loads a track. groovelint sets it on the **line
of the beat grid that is nearest to the first tone**, so the silence at the beginning is skipped and the track
still starts on the beat.

- Traktor must have analyzed the track and written its data into the file. If there is no beat grid in it, the file is left out,
  unless you tick *Without a beat grid: directly on the first tone*.
- MP3, AIFF and WAV work.
- Beat grid, cue points and loops stay. A marker that is there already stays too, unless you choose to move it.
- In Traktor, *Initially cue to Load Marker* has to be on, in the preferences under *Loading*.
- Close Traktor before. For tracks that are in its collection already, it may prefer what it knows itself.
  **Try it with one track first.**

The marker takes the first free hotcue, as in Traktor. Undo brings back what was there before.

## Genres

Tick the genres that mean the same, enter the one they should get, and look at the preview. Similar
spellings are next to each other. With *Remember for new files*, groovelint reports the old genres
when they turn up again.

*Edit the mapping* shows everything that is remembered. You can also enter genres there that your files
do not have yet, change or remove entries, fill in similar spellings, or edit the whole mapping as text
(`Techhouse → Tech House`, one per line), for example to copy it. Saving changes no files, *Save and
preview* shows what would happen to them. Upper and lower case matter: `techno` and `Techno` are two
genres.

**Highlighted genres** are probably the same one in different spellings, such as `Techno` and `techno`. The arrow below them ticks
the group and fills in the most frequent spelling. *Merge all of them at once* leads to the mapping with all groups filled
in. The mark `␣` is a space at the beginning or the end of a genre.

A list of allowed genres under *Settings* switches on the rule `genre-unknown`.

## Tags from file names

*File names* fills in missing tags. *Automatic* recognises common names such as
`01 - Artist - Title.mp3`. For everything else there are patterns:

| Pattern | Fits |
|---|---|
| `<artist> - <title>` | `Avoure - Aura.mp3` |
| `<track>. <title>` | `03. Aura.mp3` |
| `<genre>/<artist>/<album>/<track> - <title>` | also reads the folders above |
| `<skip> - <artist> - <title>` | `<skip>` is left out |

Fields: `<artist>`, `<title>`, `<album>`, `<album artist>`, `<track>`, `<genre>`. There must be
something between two fields. Files that fit no pattern are listed; a click opens them in the file
browser.

## Matching

*Compare with MusicBrainz* on the page of an album finds out which release it is, and takes over its tags
after a preview. groovelint compares the whole album, not single tracks: titles, lengths, order, number of
tracks, artist and year. Below the hits you see

- the score and the reasons: ✓ fits, ? is doubtful, ✗ does not fit,
- which file is which track, what is missing here, and which files are not on this release,
- for each kind of tag: *from MusicBrainz*, *only if empty* or *keep mine*. Your choice is remembered.

A release is one edition of an album. Often several fit equally well, for example the CD and the download.
If you know yours, choose it at the top.

*Not this album* and *Not this edition* reject a hit for good; *Rejected* at the bottom takes that back. If
nothing fits, open *Look for something else* and correct artist and title, or paste the address of the
album or edition from [MusicBrainz](https://musicbrainz.org).

**All albums:** *Matching* in the menu compares them in the background, about 15 per minute, because
MusicBrainz allows one question per second. You can stop at any time; the results stay. *Hardly any doubt*
means: 90 % or more, no file left over, no length more than 10 seconds off, and no other album
that fits nearly as well. For these, *Take over what is sure* makes one preview. If the edition is open, it
leaves out label, barcode and the ID of the edition, and takes the date of the first edition. Everything
else is listed under *Please have a look*.

**Names in your script or language:** Normally, names are written as on the release. Under *What to take over*
you can choose instead:

- *in my script, if they are in another one*: "Кино" becomes "Kino", everything you can read stays as it is.
- *in my language, if there is such a name*: also "Vienna Philharmonic" becomes "Wiener Philharmoniker".

Your language is the one under *Settings → Information from the internet*. If MusicBrainz knows no name in it,
names in another script become English. Titles of albums and tracks change only if MusicBrainz has an edition
with transliterated or translated titles; groovelint does not transliterate by itself.

**Incomplete albums** work as well. If the tags say 2, 5 and 7, groovelint knows that tracks are missing and
does not look for something with three tracks. They count as sure only if every file fits in title, length
(5 seconds) and place, and if there are at least three files or the tags name the right number of tracks. The
table shows what is missing. If the edition is known, the number of tracks is written as well, so afterwards
*Problems* lists the gaps. In the preview for many albums you can leave out incomplete ones.

Good to know:

- It needs the switch for information from the internet. Artists and titles are sent, never files.
- Genres stay as they are. Genres of MusicBrainz are often too rough or missing.
- Folders with loose tracks and albums in a single file with a cue sheet cannot be compared yet.
- The IDs are stored the way Picard does it. The ID of the recording is called `MUSICBRAINZ_TRACKID` in FLAC and Ogg files,
  `MusicBrainz Track Id` in M4A files, and is a `UFID` frame in MP3 files.

## Recognize by sound

For files whose tags and names say nothing. groovelint listens to the first two minutes, makes a fingerprint
of them and asks [AcoustID](https://acoustid.org) which recording it is.

**Set it up once:** You need two free keys. Register [an application](https://acoustid.org/new-application)
and get [your own key](https://acoustid.org/api-key), then enter both under *Settings → Recognize music by its
sound*. AcoustID answers only with both. The service is free for non-commercial use.

**Single tracks:** *Recognize by sound* in the file browser (next to the picture) or on the page of a folder.
*Listen* takes about half a second per file. Then choose what each file is; the percentage says how similar it
sounds, the number of people how many have confirmed it. For files without title or artist, a clear hit is
already chosen. *Preview* fills in title and artist, by default only where there is nothing, and the IDs of
recording and artist at MusicBrainz.

**Albums:** If several files are on the same album, the page names it, and *Compare as an album* leads to the
[matching](#matching), which then knows by the sound which file is which track. This also works without any
tags. *Matching → Listen to the files where the tags are not enough* does it for all albums.

Good to know:

- Works with MP3, FLAC, Ogg Vorbis, WAV, AIFF, AAC and M4A, not yet with Opus, WMA, APE, Musepack, WavPack and DSD.
- Files under 10 seconds are too short. DJ mixes and very new or rare tracks are often unknown.
- Different versions can sound the same to it. Check mixes and edits in the preview.
- Sent are fingerprint and length of the file, and your IP address, never the music itself, names or tags.

## Covers

Open an album and choose *Change cover*, or start from *Covers* in the menu. A cover can come from the
album itself, from another album or from your computer, and can be used for the file in the folder,
for chosen tracks or both.

For a folder or the whole library, groovelint embeds cover files into tracks that have no picture,
or saves embedded covers as files.

**Covers from the internet:** Once you have switched on the services, the page of the cover searches by itself
when you open it: the Cover Art Archive of MusicBrainz, Deezer and iTunes. Artist and title come from the tags,
or from the name of the file if they are missing. If nothing is found, correct them and click *Search online*.
*fits* marks a cover that hardly leaves any doubt. If a folder holds several tracks without an album, choose *Change cover* in the file
browser, and groovelint looks for that track.

*Covers → Find covers online* does it for all albums without a cover, on request also for those with a small
one. It runs in the background and ends with one preview. Only covers beyond doubt are in it; for the rest,
open the album from the list below and choose yourself. iTunes allows about 20 requests per minute, so many
albums take a while. Results are kept for 30 days, so a second run is quick.

At first, nobody is asked. You switch on each service, on the page or in the settings. From then on, opening the
page of a cover asks them as well. They get artist and
title and see your IP address.

Old covers stay in the database so that they can be restored. It grows with every changed cover.

## NFO files

NFO files are small text files beside the music that Jellyfin, Emby and Kodi read: `album.nfo` in the folder of an album, `artist.nfo` in
that of an artist. All three use the format of Kodi and ignore what they do not know, so one file is enough for all.
*Tidy up → NFO files* writes them, with a preview and undo.

| File | Content | Where |
|---|---|---|
| `album.nfo` | title, artist, genres, date, label, text, running time, tracks, IDs of MusicBrainz | folders with exactly one album |
| `artist.nfo` | name, genres, dates, text, ID of MusicBrainz, your albums | folders named after the artist that only hold albums by them |

- **Texts, labels and IDs** come from what groovelint has looked up already, for the artists and albums whose page you have opened in the
  [library](#library). Nobody is asked for the NFO files themselves. Texts from Wikipedia name their source.
- **Files of others,** such as those Jellyfin has saved, stay unless you tick *Also replace files that others have written*. groovelint
  knows its own by a mark in them and keeps them up to date.
- **Without asking:** groovelint writes and renews them after every scan. Only what has changed is written.
- In Jellyfin and Emby, tick *Nfo* among the metadata readers of your music library. Titles and names in the tags of the music count more
  there than NFO files, so good tags remain the most important thing.
- When albums are sorted, their NFO files come along.

## BPM and key

*Tidy up → BPM and key* listens to your music and finds tempo and key. All of it happens on your server, nothing is
sent anywhere. Your files stay as they are until you apply a preview, and that can be undone.

1. Press *Listen to … files*. It runs in the background on half of the processors. Stop it whenever you like: what is
   done stays, and the next time only the rest is left.
2. Look at the lists. *New* is what the tags do not have yet.
3. Press *Preview*, look at it and apply it.

| List | What is in it |
|---|---|
| New | found, and missing in the tags |
| Unsure | found, but the sound is not clear; these have a question mark |
| Tag says something else | another tempo or another key in the tag. Listen before you replace it |
| Half or double tempo | the same beat, counted in another way |
| Changing tempo | played by hand, or with a change in the middle: the tempo is an average |
| Other notation | a key that is written in another way than in the settings, such as `8A` instead of `Am` |

Existing values are only replaced from the lists *Tag says something else* and *Half or double tempo*. With
*Preview only for chosen files* you decide one by one.

### Settings for BPM and key

- **Range:** whether a track has 70 or 140 BPM is a matter of taste. groovelint doubles or halves until the tempo is in
  the range. With *Look at the genre*, drum and bass and hardcore stay fast, hip hop and reggae slow.
- **Digits:** `127.97` is better for mixing than `128`, as the beats drift apart otherwise. Choose whole numbers if a
  program does not understand digits after the point. M4A files only have room for whole numbers.
- **Notation of the key:** musical (`Am`), Camelot (`8A`) or Open Key (`1m`). *Other notation* rewrites what is there.
- **Programs:** a button for each sets digits and notation: Open Key for Traktor, which writes it that way itself,
  musical for rekordbox, Serato, Engine DJ and Mixxx, whole numbers for Apple Music.
- **By itself:** new files are listened to after every scan. The preview remains yours to make.

The values are in the usual fields: `TBPM` and `TKEY` in MP3, WAV and AIFF, `BPM` and `INITIALKEY` in FLAC and Ogg,
`tmpo` and `initialkey` in M4A. DJ software often measures itself as well and then shows its own values; have it read
the tags again after a change.

### How good is it?

If your files already have values, for example from Traktor, the page compares them: how many tempos and keys are the
same. In tests with 66 songs of known tempo, all were right up to half or double. Keys are harder: about two of
three are exactly right, and nine of ten are right or related, so that they fit in a mix. That was measured with 70
tracks made for the test. Live music, classical music and very
quiet pieces often have no result, or an unsure one.

MP3, FLAC, Ogg Vorbis, WAV, AIFF, AAC and M4A can be listened to, Opus, APE, Musepack, WavPack and DSD cannot yet.

## Duplicates

*Tidy up → Duplicates* finds the same recording twice by comparing the sound, whatever names and tags say: as FLAC and MP3 in
one folder, as a copy in *Downloads*, or as a whole second album. All of it happens on your server.

1. Press *Listen to … files*. groovelint listens to one minute of every file, and to all of it where something could be the
   same.
2. Look at the lists and tick what should go.
3. Press *Preview: ticked files to the trash* and apply it.

| List | What is in it | Ticked at first |
|---|---|---|
| Twice the same | the same recording at the same place of an album, or a file without an album | everything but the best |
| Better have a look | almost the same: a muted word, another ending, or a title that names another version | nothing |
| On several albums | the same recording on an album and a compilation, or on two editions | nothing |

Remixes, live recordings and longer versions are other recordings, so they do not appear at all. *Keep all, no duplicates*
removes a group from the lists for good.

**What stays:** files in folders of your choice first, then file types of your choice, both in the settings of the page.
Otherwise lossless before lossy, then the higher quality, then the file with more tags, then the older one. Files that
Lidarr or another program manages (*Settings → Other programs*) always stay. A FLAC made from an MP3 only counts as
that MP3 once its [quality](#quality) has been checked, so do that first.

### Trash

Nothing is deleted at once. Files go to the hidden folder `.groovelint-trash` in the same music folder, so they still take up space.
Lyrics go along, and covers too if no music is left in the folder. Playlists and cue sheets then name the file that stays.

- **Bring back:** *Duplicates → Open the trash*, or *Undo* under *Changes*. The files go back to where they were, and are known as
  before.
- **Delete for good:** by hand on the same page, after a question. Or by itself after as many days as you set, at least 7. That is
  off by default.
- As long as something is in the trash, the data for undoing it is not tidied up either.

For safety, one file of each group always stays, and groovelint checks right before every move that it is really there.

MP3, FLAC, Ogg Vorbis, WAV, AIFF, AAC and M4A can be compared, from 10 seconds of length. Opus, APE, Musepack, WavPack and DSD cannot yet.

## Quality

*Tidy up → Quality* reads every file from the beginning to the end and looks for damage and low quality. It only looks: no file is
changed. BPM and key are found on the way, and the other way round, so that no file is read twice.

| List | What is in it | What to do |
|---|---|---|
| Damaged | cut off, pieces that cannot be decoded, or a wrong checksum in FLAC files | get them again; also listed under *Problems* |
| Lossless, made from MP3 | FLAC, WAV and others whose highest tones are cut off sharply below 19.8 kHz | get a real one, or convert back to a small file |
| Perhaps made from MP3 | the same at about 20 kHz: MP3 with 320 kbit/s, but also some CDs | nothing, mostly |
| High bitrate, little in it | MP3 with 224 kbit/s and more that sounds like 128 | probably encoded twice |
| Low bitrate | below the limit in the settings, at first 160 kbit/s for MP3 and two thirds of it for AAC, Ogg and Opus | as you like |
| High rate without use | 88 kHz and more, with nothing above what a CD can hold | nothing |

*What is ticked is fine* removes files from the lists and from *Problems* until you show them again. A damaged file that you replace is checked again.

**Duplicates** use the results: a FLAC made from an MP3 no longer wins against a better MP3, and a damaged file is never
the best one. So check the quality first, then tidy up duplicates.

### What it can and cannot find

- MP3 encoders cut off the highest tones, and nothing brings them back. groovelint finds that edge. In tests, 25 of 27 real lossless
  recordings had none, and the other two were probably made from lossy files before.
- **AAC with a high bitrate and MP3 with V0 leave no edge.** An empty list is therefore no proof that all files are real.
- Radio recordings, old tapes and some synthesizers end at 15 or 16 kHz by themselves. Listen before you delete anything.
- A cut off file is noticed if it says how long it should be: FLAC, WAV, AIFF, M4A, and MP3 with a Xing or LAME header, which
  nearly all have. Ogg files do not say it.
- Wrong samples in the middle of WAV and AIFF cannot be noticed, as these have no checksum. FLAC has one.
- Opus, APE, Musepack, WavPack and DSD are only checked for their bitrate.

[Tdarr](#tdarr) can look for damage as well. If you use both, the rule `damaged` shows what either has found.

## Sorting files

*Sort* moves files into folders built from their tags. There is one template for each case:

| Template | For |
|---|---|
| Albums | one disc |
| Albums with several discs | as soon as a disc number above 1, or more than one, appears |
| Compilations | albums with different artists |
| Single tracks | everything else, also albums of which less than half is there (adjustable) |

Choose a set to start with (genre first, artist first, Plex, Lidarr) and change it as you like. Fields
are in `< >`, folders are separated by `/`. What is in `[ ]` vanishes if its field is empty, so
`<album>[ (<year>)]` also works without a year. The preview lists every move and all new folders.

What you can rely on:

- An album moves as a whole or not at all. If one track lacks a tag that the template needs, the album
  stays, and the list says which track and which tag.
- Nothing is overwritten. If two files would get the same place, one stays. Of two copies of an album,
  only one is sorted.
- Covers, lyrics, booklets and cue sheets come along. Empty folders are removed. A folder that still
  holds something else, even a hidden file such as `.DS_Store`, stays.
- Playlists (M3U, M3U8, PLS, XSPF) and cue sheets in the music folder get the new paths.
- Characters that Windows, network shares or USB sticks do not allow are replaced: `AC/DC` becomes
  `AC-DC`.
- Undo brings everything back, also tags you had changed before sorting.

With *Report files that are elsewhere*, such files show up under *Problems* as `path-wrong`, with a
button to sort just that album.

### Albums in a single file

Some albums and mixes are one long file with a cue sheet (`.cue`) that lists the tracks. groovelint
recognises them if the sheet names one file and has at least two tracks. It also finds the file if only
the ending is another one, such as `Album.wav` for `Album.flac`, or if both have the same name.

- They count as whole albums and go to the folder of the album, as `Artist - Album.flac`, with several
  discs as `Artist - Album (CD 2).flac`.
- The cue sheet comes along, gets the same name, and names the file correctly afterwards. Copies made by
  *Export* get their cue sheet, too.
- The tracks are shown with the album and in the file browser, where the player can start each of them.
- If the sheet names a file that is not there, the problem is called `cue-wrong`, and *Fix* repairs it.
- Missing album, artist, genre and date can be filled in from the sheet with *Fix* at `tag-missing`.

groovelint does not split such files. Cue sheets that are embedded in a file are not read.

### Without asking

Both are off at first and use the same templates. Save them with *Only save*. What they do appears under
*Changes* and can be undone.

**Sort new files** moves files that a scan finds for the first time:

- Only new ones. What is there already stays where it is.
- groovelint waits until a file and the others in its folder have been unchanged for a minute, so that it
  does not move an album while it is still being copied (`GROOVELINT_SETTLE_SECONDS`).
- A late track joins its album if that is in the right place already.
- Files without the needed tags wait. *Sort* lists them with the reason, and they go as soon as their tags
  allow it.
- If you undo it or move a file yourself, it stays there.

New files are noticed within seconds. On network drives they are found by the scan, every 6 hours
(`GROOVELINT_SCAN_HOURS`) or with *Scan now*. For tags as well as places, there is the [inbox](#inbox).

**Move files when their tags change** also moves the rest of the album, for example to the folder of its
new genre. Without it, the page of the change has a button that shows where the files belong now.

Exceptions for `path-wrong` also count here: such folders are left alone.

**Other programs find your music by its path.** Traktor and rekordbox have to look for the moved files
again. Protect folders that [Lidarr](#lidarr) manages: it would take moved files for missing. Jellyfin wants
a folder of its own for each album, so use *Artist first* there.

**Folders that stay as they are:** Under *Other programs → Rules* you can name folders in which nothing is moved, with the
whole path as groovelint sees it, such as `/music/Lidarr`, or choose them with `+`. That is for music that another program manages, and for
recordings of your own to which other programs refer. Folders in it are included, and tags can still be changed. The page
*Sort* lists them.

## Playlists

*Playlists* lists all M3U, M3U8, PLS and XSPF files in your music folders.

- **New, or more files:** select files in the file browser and open *Add to a playlist*. Files that are in
  it already are not added again. New playlists go to the folder `Playlists`, which you can change at
  the bottom of the page.
- **Order:** drag the entries or use the arrows, tick what should go, and save. All of it can be undone.
- **Repair:** entries that lead nowhere are marked. groovelint looks for the file by its name, then by
  artist and title, and compares the length. If only one file fits, *Repair* takes it. Otherwise you
  choose. This also works for lists from another computer with paths such as `/Volumes/Music/…`.
- **Other formats:** download the playlist, or save a copy next to it.

### Smart playlists

They fill themselves by rules, always with what is in the library now. Start with one of the examples
under *Playlists*, or with *Smart playlist* on the page of an artist or genre. While you change the
rules, you see on the right what fits, and can listen to it.

| Setting | Example |
|---|---|
| Several rules | Genre is `Techno` and Year is at least `2020` |
| Several values in one rule | Genre is `Techno; House`: one of them is enough |
| New music | Days in the library is at most `30` |
| Fits together | *BPM* is at least `124`, *BPM* is at most `128`, *Musical key* is `8A; 7A; 9A; 8B` |
| Without some of it | Artist does not contain `Remix; Live` |
| Random order | another one every day |
| Minutes, MB, tracks at most | a mix for two hours, or as much as fits on a stick |
| Per artist at most | more variety |

If a track is too long or too big for the rest, the next one that fits is taken.

**Export:** the page of a saved smart playlist offers it as M3U8, M3U, PLS, XSPF and CSV. *More formats,
other paths* also has JSON and web pages, and playlists for other computers. *Copy the files* puts the
tracks and the playlist on another drive; with every run, the copy follows the rules.

**As a file:** if you want, groovelint also keeps a playlist file in the music folder up to date, for
players and media servers, after every scan and every change. Do not edit it by hand. A playlist with the
same name that is not its own is never replaced. *Turn into an ordinary playlist* keeps the file without
the rules.

For files that were there before version 0.4.7, or at the first scan, the time of the file counts as
the day it was added.

## Export

**Lists to download** as CSV, web page, JSON or M3U8, with tracks or albums. In the file browser, *Export*
takes over what you are looking at. For a playlist on another computer, enter where the music folder is
there, such as `/Volumes/Music` or `M:\`.

**Copies of files** put music on another drive. Your library is only read. To set it up:

1. Mount the drive in `docker-compose.yaml`, for example `- /path/to/drive:/export`. The user of the
   container must be able to write there.
2. Choose *DJ software*, *USB stick*, *Car radio* or *Your own*, and what to copy: *Choose* lists the genres, artists,
   albums, playlists or folders of your library, with a search. The target folder can be chosen as well. Everything can be
   changed: folders and names, plain letters, length of names, file types, size of covers, ID3 version,
   playlists.
3. Look at the preview, then copy. You can go on working in the meantime, or stop it.

The next time, only new and changed files are copied. For this, groovelint keeps a file
`.groovelint-export.json` in the target. It never replaces or removes files there that it has not put there
itself. *Remove copies that no longer belong there* is off at first. If the drive is not mounted, nothing
happens.

If there is not enough space, the export does not start. Files are not converted to other formats.

### A drive for DJ software

Traktor, rekordbox and Serato remember where a file is, and write cue points into it. For them there is
*For DJ software: copies keep their place*, which is on in the preset *DJ software*:

- A copy stays where it was put the first time, under the same name, even if you sort the library anew,
  rename files or change the tags its name was made of. Only new files follow the template.
- As long as nobody has written into a copy, it is replaced when the file in the library changes.
- If another program has written into it, only tags and covers that have changed in the library since
  are put into the copy. Cue points, beat grids and everything else in it stay. BPM, key and comment
  stay, too, unless they are empty there.
- If the file in the library is another recording now, for example a longer version, such a copy is left
  alone, and the export tells you. Delete the copy if you want the new one.
- What is gone from the library or no longer chosen stays on the drive; the preview lists it.

Close the DJ software before copying. With an export from before version 0.4.8, switch it on under
*Edit*: the copies that are there keep their places.

### On the command line

```sh
docker exec groovelint /groovelint export                         # list the exports
docker exec groovelint /groovelint export "DJ software" --dry-run  # what there is to do
docker exec groovelint /groovelint export "DJ software"
```

It reads new and changed files first. With `--to DIR`, the target is another one. The exit code is 0 if
all went well, otherwise 2.

If the drive is connected to a Mac and the music is on a network drive, groovelint can run on the Mac, with
a database of its own:

```sh
groovelint scan /Volumes/Music
groovelint export --preset dj --to /Volumes/DRIVE --dry-run
groovelint export --preset dj --to /Volumes/DRIVE
```

Always use the same groovelint for a drive.

## Action groups

An action group is a list of steps with a name, for example *Tidy up new music*: clean up, replace
`ft.` with `feat.`, copy the artist to an empty album artist. The steps run one after the other but
give one preview and one undo.

Create groups under *Actions*. Run them there for a folder or the whole library, or in the file
browser for chosen files.

## Inbox

An inbox, or consume folder, is a folder into which you throw new music, by hand or from a download. groovelint
fills in the tags and sorts it. *Inbox* in the menu creates one; there can be several, such as `Inbox/Techno` and
`Inbox/Albums`, each with its own rules. If one is inside another, the inner one counts.

**What happens**, in this order:

1. groovelint waits until nothing has changed in the folder of an album for a few minutes. As long as there are
   files such as `.part`, it waits as well. It leaves folders called `_UNPACK_…` and `_FAILED_…` alone: SABnzbd is still at
   work on the former, the latter have failed.
2. Missing tags come from the file names, with a pattern of your own or automatically. Then the steps of an action
   group run, if you have chosen one.
3. Files without a genre get the one of the inbox, and old genres become the new ones: first by the list of the
   inbox, then by the mapping under *Genres*.
4. If you like, files without a title or an artist are [recognized by their sound](#recognize-by-sound). They only get
   a name if nearly everybody at AcoustID gives this sound the same one, and nothing in the tags says otherwise.
5. If you like, MusicBrainz is asked about whole albums. Tags are only taken over without any doubt, with your
   choices under *Matching*. That has to be switched on in the settings. If MusicBrainz does not answer, the files
   wait.
6. The files go to their places, by the templates under *Sort* or by those of a preset. Covers, lyrics and cue
   sheets come along.

**Try it first:** *Preview* shows for all files that are in the folder now what they would get and where they would
go, without saving anything.

**Unclear files** lack a tag that the template needs, or their place is taken. They stay, or go to a folder of
their own. The page lists them with the reason. As soon as you have fixed the tags, they are sorted, even from the
other folder.

**Undo:** Every run is under *Changes*. What you undo lies in the inbox again and stays there until you choose
*Once more*.

**Messages:** If you like, groovelint tells you what has been sorted and what is unclear, see
[Notifications](#notifications).

groovelint needs permission to change files, see [First steps](#first-steps). The folder is created if it is not
there, and it stays when it is empty.

### A folder outside of your music

The folder for new music can be anywhere, also on another drive. Mount it into the music folder:

```yaml
    volumes:
      - /path/to/music:/music
      - ./consume:/music/Consume
```

Create `consume` before the first start, so that it belongs to you and not to root, and enter `Consume` as the folder of the inbox. From then on it
is enough to copy something to `./consume`.

- Between two drives, a file is copied, and the original only goes once the copy is complete and written to the disk.
  Even if the power fails in the middle, one of them is whole.
- Other files, such as `.nfo` or `.txt`, stay in the folder. groovelint does not delete anything.
- If the folder is on a network drive, new files are noticed after a few minutes, see `GROOVELINT_INBOX_SECONDS`.

## ID3v1 and ID3v2

MP3 files can have two tags. ID3v2 at the start holds everything. ID3v1 at the end is old, holds only
30 characters per field, and is still read by some devices. If both differ, ID3v2 wins.

Under *Settings → ID3v1 in MP3 files* you choose what happens with every change:

| Setting | Effect |
|---|---|
| Only follow where it said the same before | default; ID3v1 is never created |
| ID3v2 → ID3v1 | ID3v1 becomes a copy |
| ID3v1 → ID3v2 | fills gaps in ID3v2 |
| Both directions | first fills gaps in ID3v2, then copies it to ID3v1 |
| Remove ID3v1 | first fills gaps in ID3v2 |

For files you do not change otherwise, use the tool in the file browser or an action group.

groovelint keeps the version of ID3v2 that the file has. The tool *ID3 version* converts it, also in
WAV, AIFF, AAC, DSF and DFF files:

- **ID3v2.3** is understood by every program.
- **ID3v2.4** is newer and stores accented letters in less space.
- **ID3v2.2** is what very old versions of iTunes wrote. groovelint changes such files only after
  converting them.

Covers, cue points and beat grids stay as they are, and undoing restores every byte. ID3v2.3 knows no
seconds in dates. Files are refused if something would get lost, for example a date without a day.
Undo later changes to the same file first.

### Other kinds of files

WAV and AIFF files get an ID3v2 tag, which DJ programs read. Their own short texts, which some older
programs read, follow where they said the same. APE, Musepack and WavPack files have APE tags.

## Preview and undo

A preview shows the old and the new value for every file. You can leave out single files. Nothing is
written before you confirm.

*Changes* lists every run with its files. You can undo a single file or the whole run, even after a
restart or months later. If another program has changed the file since, groovelint refuses and leaves
it alone.

**Everything since a point in time:** *Take back several* on the same page offers the last hour, 3 hours or 24 hours, or a day
and time of your choice. What counts is when a change was applied. You see the list first, then the changes go back one
after the other, the last one first. To go back to just before a certain change, open it and choose *Undo this and
everything after it*.

## Activity

*Activity* shows what groovelint is doing in the background; the menu has the number of jobs beside it.

- **Running:** scans, changes, copies for another drive, backups and searches on the internet, with their
  progress. Searches and exports can be stopped here.
- **Waiting:** scans and changes run one after the other. *Take out* removes one that has not begun; its preview
  stays.
- **By itself:** the next scan and the next backup.
- **Finished since the start:** the last 20 jobs with how long they took and what went wrong.

You can close the browser at any time, everything goes on.

## Notifications

groovelint can tell you what happens while nobody is looking. *Settings → Notifications* has the targets; without
one, nothing is sent.

| Event | When |
|---|---|
| New files have been sorted | after an [inbox](#inbox) or [sorting without asking](#without-asking) has moved something |
| Files in an inbox are unclear | once for each file, with the reason |
| A problem | a scan, an automatic change, an inbox or an export has not worked |
| A backup has failed | at every failed attempt |

What you do yourself in the web UI is no news. Each target has its own choice of events, so your phone can get
the unclear files and Home Assistant everything. What happens within five minutes becomes one message; the time can
be changed, 0 sends at once.

**Apprise** passes messages on to Telegram, Signal, ntfy, Pushover, mail and many others. It runs as a container of
its own, for example in the same `docker-compose.yaml`:

```yaml
  apprise:
    image: caronc/apprise:latest
    container_name: apprise
    restart: unless-stopped
    volumes:
      - ./apprise:/config
    environment:
      APPRISE_STATEFUL_MODE: simple
      TZ: Europe/Berlin
    # to open its page and store services; it has no password
    ports:
      - "8000:8000"
```

There are two ways:

- Store your services in Apprise under a key such as `groovelint`, at `http://SERVER:8000/cfg/groovelint`. The
  address in groovelint is then `http://apprise:8000/notify/groovelint`.
- Or enter `http://apprise:8000/notify/` and the services in groovelint, one per line, such as
  `ntfy://ntfy.sh/my-topic`. The [Apprise documentation](https://appriseit.com/services/) shows how each one is
  written.

If Apprise runs somewhere else, use its address instead of `apprise`. Inside the container, `localhost` is
groovelint itself.

**Webhook** sends JSON to any address:

```json
{
  "title": "groovelint: 2 files sorted, 1 file unclear",
  "text": "2 files sorted:\n- Techno/…",
  "type": "warning",
  "link": "http://192.168.1.10:3230/activity",
  "events": [
    { "event": "sorted", "count": 2, "lines": ["Techno/…", "Techno/…"] },
    { "event": "unclear", "count": 1, "lines": ["Inbox/x.mp3: no artist"] }
  ]
}
```

`event` is `sorted`, `unclear`, `problem` or `backup_failed`; `type` is `success`, `warning`, `failure`, or `info`
for the test. There are at most 100 `lines` per event. In Home Assistant, an automation with a webhook trigger gets
it as `trigger.json`, for example `{{ trigger.json.title }}`; the address is
`http://homeassistant.local:8123/api/webhook/YOUR_ID`.

*Send a test* shows at once whether it works. If a message does not arrive, groovelint tries again after 1, 10 and
60 minutes; messages that wait are lost with a restart. If Apprise reaches only some of several services, there is
no second try, so that nobody gets a message twice.

Services often hold passwords, so the page never shows them again; the address is shown when you edit the target. They are in `groovelint.toml`, which
only its owner may read once groovelint has saved a target, and in backups.

## Other programs

Media servers and players have to look at your files again after groovelint has changed them. *Settings → Other
programs* does that by itself: after tags or covers have been changed, files moved, or something undone. groovelint
waits until nothing has happened for a minute, so that a long run leads to one scan.

| Program | You need | Only changed folders |
|---|---|---|
| Plex | the X-Plex-Token | yes |
| Jellyfin, Emby | an API key | yes |
| Navidrome, Gonic, Airsonic and others with the API of Subsonic | user and password of an administrator | no, but Navidrome skips what has not changed |
| Lidarr | the API key | yes |
| Music Assistant | a long-lived token | no; only sources with files, no streaming services |
| Kodi | control via HTTP, with user and password if set | yes, if it is one folder |
| Lyrion Music Server, MPD | a password if set | no |
| Webhook | – | sends the list |

**Names such as `music.lan`:** groovelint asks the DNS server that Docker gives it, which is the one of the computer it
runs on. If only your Pi-hole or router knows the name, add it to groovelint in `docker-compose.yaml` and run
`docker compose up -d`:

```yaml
    dns:
      - 192.168.1.2
```

An IP address in place of the name works without that. With `https://`, the certificate must come from a public authority;
one of your own is not accepted. In your own network, use the direct address of the program with `http://`.

**Folders:** The same music often has another name in another container. If it is `/music` here and `/data/music`
in Plex, enter both paths side by side; the one of groovelint is filled in already. Then only changed folders are looked at, which is much quicker for large
libraries. Without it, the program looks at everything.

**Keys:** As soon as the address is entered, a link leads to the page that makes the key in Jellyfin, Emby, Lidarr or Music
Assistant. If it does not open, the address only works between containers, such as `http://jellyfin:8096`; then use the one under
which you open the program otherwise. For all others, the page says where to find what is needed.

*Scan now* is also the test. If a program does not answer, groovelint tries again after 1 and 10 minutes, then it is
a problem for the [notifications](#notifications). *Activity* lists every scan.

**Webhook** is for everything else, such as an automation in Home Assistant. It gets
`{"event": "changed", "folders": ["/data/music/…"]}`; the list is only there if you have entered folders, and empty if
there are more than 50.

### Lidarr

Lidarr remembers where its files are. If they are moved, it takes them for missing and might download them again.
So tell groovelint which folders belong to Lidarr:

1. Add Lidarr under *Other programs*, with folders if they have other names there.
2. *Scan now* shows the folders of Lidarr. *Move nothing in these folders* protects them: neither *Sort* nor
   automatic sorting nor an [inbox](#inbox) moves files away from there, and *Problems* does not report their place.
   Tags and covers can still be changed.
3. In Lidarr, set *Settings → Metadata → Write metadata to audio files* so that it does not undo your changes, for
   example to *For new downloads only*.

An inbox may lie inside such a folder, and may sort into it.

**Lidarr tells groovelint:** On network drives, groovelint does not notice new files by itself. Under *Other programs*,
create an address and enter it in Lidarr under *Settings → Connect → + → Webhook*, method *POST*, with import, upgrade,
rename and retag. Every other program can use the address as well:

```
curl -X POST http://SERVER:3230/hook/KEY
```

It needs no login. Whoever knows it can start a scan, but see and change nothing.

## Prowlarr

[Prowlarr](https://prowlarr.com) searches many indexers at once. With it, you can get what is missing without leaving
groovelint. It is optional. Use it only for sources from which you may download.

Beside every missing track of an album, and every missing album of an artist, there are two icons:

- The **arrow** searches and hands the best result to your download client. What has come of it appears beside it.
- The **magnifying glass** opens the same search in Prowlarr, where you choose yourself.

To see what is missing, information from the internet has to be switched on, see [Library](#library).

*Settings → Prowlarr* leads through these steps and shows which are done.

### 1. Connect

1. Open Prowlarr and copy the address, usually with port 9696.
2. The key is under *Settings → General → Security → API Key*.
3. If groovelint uses an address that only works between containers, such as `http://prowlarr:9696`, also enter the one
   for your browser. The magnifying glass needs it.

### 2. A download client with a category of its own

Prowlarr hands the result to a download client. In Prowlarr, under *Settings → Download Clients → +*, add yours, even if
it is there already for something else, with *Name* `groovelint` and *Default Category* `groovelint`. Then choose it in
groovelint, together with the preferred format and the largest size.

### 3. One folder for both

The client puts finished downloads into a folder that groovelint sees as its [consume folder](#a-folder-outside-of-your-music):

```yaml
services:
  nzbget:                                # or sabnzbd, qbittorrent
    volumes:
      - /srv/downloads/groovelint:/consume

  groovelint:
    volumes:
      - /srv/music:/music
      - /srv/downloads/groovelint:/music/Consume
```

Create the folder first, so that both containers may write to it. For them to see it, both have to be **created again**
afterwards, restarting them with `docker compose restart` is not enough:

```sh
docker compose up -d --force-recreate nzbget groovelint
```

This command shows whether the folder has arrived. It has to print a line:

```sh
docker compose exec nzbget grep " /consume " /proc/mounts
```

`/consume` is only a name inside the container, you can take another one. It then has to be the same everywhere, in the volume
and in the settings of the client. These come next: [NZBGet](#setting-up-nzbget), [SABnzbd](#setting-up-sabnzbd), or
[qBittorrent](#setting-up-qbittorrent).

### 4. An inbox

Create an [inbox](#inbox) with the folder `Consume`, and switch on MusicBrainz and recognizing by sound there: downloads
often have poor tags. Tracks you have already are never overwritten. If a whole album comes for one missing track, the
others stay in the inbox as unclear, and you can delete them.

### 5. Try it

Press the arrow beside a missing track. The download appears in your client with the category `groovelint`, a few
minutes after its end it is in the inbox, and then in its place. *Changes* undoes it.

### Setting up NZBGet

1. *Settings → Paths*: `InterDir` must not be empty, and not inside `/consume`. NZBGet downloads and unpacks there, and only
   what is finished goes to `/consume`.
2. *Settings → Categories → Add*, change three fields:

   | Field | Value |
   |---|---|
   | `Name` | `groovelint` |
   | `DestDir` | `/consume` |
   | `Unpack` | `yes` |

3. Press *Save all changes* at the bottom and then *Reload NZBGet*, or the category does not count yet.

If NZBGet could not move a download, you need not download it again: remove the cause, open it under *History*, and choose
*Post-Process Again*.

### Setting up SABnzbd

1. *Config → Folders*: *Temporary Download Folder* must not be inside `/consume`.
2. *Config → Categories*, a new line:

   | Field | Value |
   |---|---|
   | *Category* | `groovelint` |
   | *Processing* | *+Delete* |
   | *Folder/Path* | `/consume` |

   The slash at the beginning matters. Without it, SABnzbd looks for the folder inside its own folder for finished downloads.
3. Press *Save* in this line.

If the containers run as different users of the same group, enter `775` under *Config → Folders → Permissions for completed
downloads*, so that groovelint may move the files.

### Setting up qBittorrent

groovelint moves files out of the folder. A torrent that still shares them would then lack them, so here groovelint gets a
copy:

1. On the left, under *Categories*, create the category `groovelint` with a right click. As the save path, take the folder
   where your torrents usually are, **not** `/consume`.
2. Save this as `groovelint.sh` in the config folder of qBittorrent, and make it executable with `chmod +x groovelint.sh`:

   ```sh
   #!/bin/sh
   # $1: category, $2: path of the finished torrent
   [ "$1" = groovelint ] || exit 0
   cp -r -- "$2" /consume/
   ```

3. *Options → Downloads → Run external program*: switch on *Run on torrent finished* and enter:

   ```sh
   /config/groovelint.sh "%L" "%F"
   ```

The copy needs the same space once more, until you delete the torrent.

### If the client runs as another user

The client may run as another user than groovelint, and can stay that way. In an inbox, groovelint makes the files its own. But it
has to be able to write in the folders of the client, and these often belong to the client alone. Then you see *Permission denied*
when a file is created or moved.

An additional permission (ACL) solves that for this one folder. The settings of the client and all its other folders stay as they
are. On the server, `1000` being the user of groovelint, the first number of `user` in `docker-compose.yaml`:

```sh
sudo setfacl -R -m u:1000:rwX /srv/downloads/groovelint
sudo setfacl -R -d -m u:1000:rwX /srv/downloads/groovelint
```

The first line is for what is there already, the second for everything the client puts there later. Then choose *Once more* in the
inbox. If `setfacl` is missing, install the package `acl`.

If the drive says *Operation not supported*, it knows no such permissions. Then give both containers the same group, and let the client
create folders in which the group may write: in NZBGet with *Settings → Security → UMask* `002`, in SABnzbd with `775`.

### Which result it takes

The name must have the artist and the title. If there is none, it searches for the album. It leaves out what is larger than
your limit, torrents without sources, and names with words such as karaoke, tribute, cover or discography, unless they
belong to the title. Then your preferred format counts, then the number of sources, then the smaller size. If nothing is
surely right, it takes nothing.

### If something does not work

| Problem | What helps |
|---|---|
| Prowlarr cannot be reached | From one container to another, `localhost` does not work: take the address of the server or the name of the container. A path such as `/prowlarr` belongs to the address |
| none is surely the right one | Choose yourself with the magnifying glass |
| The download is there, but nothing arrives | The client has put it into another folder: check the category in the client, and the volumes of both containers |
| Files stay in the inbox | The page of the inbox says why: tags are missing, or the track is there already |
| The client reports missing permissions, although the folder belongs to the right user | The container does not know the new volume yet. Create it again with `docker compose up -d --force-recreate`, restarting is not enough |
| No permission | groovelint has to be able to write in the folders of the client, see [If the client runs as another user](#if-the-client-runs-as-another-user) |

## Tdarr

[Tdarr](https://home.tdarr.io) runs FFmpeg for many files, on one or several computers. groovelint can use it for two
things, both optional: looking for damaged files, and converting WAV and others to FLAC. *Settings → Tdarr* leads through
the setup step by step, with your own folders in the instructions and a check whether everything is right.

### 1. Connect

1. Open Tdarr in the browser. groovelint needs the same address, with the port of the web UI, for example
   `http://192.168.1.10:8265`. Port 8266 is for the nodes.
2. If Tdarr asks for a login, create a key there under *Tools → API Keys*. Without a login, no key is needed.
3. Compare the volumes of both containers in `docker-compose.yaml`. The same folder on the server can have another name
   on the right side:

```
groovelint:  /srv/music:/music
Tdarr:       /srv/music:/media/music
```

   Then enter both paths side by side. If Tdarr has no volume with your music yet, add one, writable, and start its
   container again. Nodes on other computers have to reach the same files.

### 2. Workers

On the page *Tdarr*, every node has numbers for its workers. One *Health check CPU* is needed for finding damaged files, one
*Transcode CPU* for converting. Music needs no graphics card.

### 3. Library for finding damaged files

In Tdarr, *Libraries → Library+* creates one. Your other libraries stay as they are.

| In Tdarr | Value |
|---|---|
| Source folder | your music, as it is called in Tdarr |
| Process Library | on |
| Process transcodes | **off**, or Tdarr treats your music like films |
| Process health checks | on |
| Containers | `mp3,flac,m4a,aac,ogg,opus` |
| Health check | Thorough (FFmpeg); *Quick* cannot read music |
| Transcode cache | `/temp` |

Then choose it in groovelint. Under it is what still has to be changed.

Tdarr plays each file through once without sound. What it cannot read becomes a finding under *Problems*, *Tdarr has
found damage*. New files are looked at without asking, unless you switch that off. If a damaged file has been
replaced, it is looked at again. FFmpeg is strict: some MP3 files with a small flaw at the beginning play without any
trouble. Listen before you throw one away.

### 4. Plugin and library for converting

The plugin tells Tdarr how music becomes FLAC without loss. The page has the commands with the right address, for
example:

```
curl -fO http://192.168.1.10:3230/tdarr/Tdarr_Plugin_groovelint_flac.js
docker cp Tdarr_Plugin_groovelint_flac.js tdarr:/app/server/Tdarr/Plugins/Local/
docker restart tdarr
```

Then a second library, because a file can only be in one:

| In Tdarr | Value |
|---|---|
| Source folder | your music, as it is called in Tdarr |
| Process Library | on |
| Process transcodes | on |
| Process health checks | off |
| Folder watch, scan on start, hold files | **off** |
| Containers | only what is to be converted, such as `wav,aiff,aif` |
| Output folder | off |
| Transcode options | Classic plugin stack, all others removed, then *Local* with the name `Tdarr_Plugin_groovelint_flac` |

> [!IMPORTANT]
> Do not press *Scan* for this library in Tdarr. It would convert everything at once, without groovelint keeping the
> originals.

### 5. Try it, then convert

1. Copy an album with WAV files into a new folder in your music, such as `Test`.
2. Enter the folder under *Convert*. *Show files to convert* lists them. Nothing happens before you confirm.
3. Afterwards, there are FLAC files with the same tags and covers. Listen to one, then take the first real folder.

### What groovelint checks

Before Tdarr gets a file, groovelint notes its tags and cover and keeps the original under a hidden name next to it. On
the same drive, that takes no space. When the new file is there:

- The **sound** is compared: for WAV and AIFF with 16 or 24 bits, every single sample has to be the same, for others
  the length.
- **Tags and cover** that have been lost are restored; that is in *Changes* as *After converting*.
- **Playlists and cue sheets** lead to the new file.
- Only then is the original deleted. **That cannot be undone.**

If something is not right, the original stays, and the page asks you: take it back or keep the new file. If Tdarr
fails or leaves nothing, the original is back after ten minutes at the latest. It also works after a restart in between.

Left out are files in an [inbox](#inbox), in folders that [Lidarr](#lidarr) manages, and those next to a file of the
same name. Samples with floating point do not fit into FLAC, so the plugin leaves them alone.

### If something does not work

| Message or problem | What helps |
|---|---|
| Tdarr cannot be reached | Is the port 8265? From one container to another, `localhost` does not work: take the address of the server or the name of the container |
| the folder of the library is not in the music folders | The folders in step 1 are wrong. On the left is the path in groovelint, on the right the one in Tdarr |
| Files wait for ever | There is no worker of the right kind, the node is paused, or the schedule of the library has a gap now |
| there is nothing to do | The plugin is missing in the stack, or the file has samples with floating point |
| Tdarr could not convert it | Click on the file in Tdarr and open the job report: it has the message of FFmpeg. The original is untouched |
| the original cannot be kept | groovelint may not write in this folder, or the disk is full |

## Settings

Under *Settings → Rules and files* you decide what counts as a problem and what groovelint may do.

| Part | What it is for |
|---|---|
| Changing files | the folders in which groovelint may change anything. Without a tick, it only reads. The music must also be writable in the container, so without `:ro` in `docker-compose.yaml` |
| Rules | what is checked. A rule that you switch off no longer appears under *Problems* |
| Limits | the smallest cover, how many tracks make an album, and which tags have to be there |
| Allowed genres | if you enter some, all others are reported |
| Information from the internet | whether MusicBrainz, Wikipedia and shops for covers may be asked, and in which language |
| Recognize music by its sound | the two free keys for AcoustID |
| ID3v1 in MP3 files | whether old tags are kept, filled or removed, see [ID3v1 and ID3v2](#id3v1-and-id3v2) |
| Exceptions | what you have chosen to ignore under *Problems* |
| Features | what appears in the menu, see [Switching features off](#switching-features-off) |

Everything is also in the file `groovelint.toml` next to the database. It may be edited by hand; a mistake in it is
shown on every page, and the last good settings stay in use.

## Login

Without a password, everybody in your network who reaches the port has access. groovelint then only answers to
addresses and names of home networks.

*Settings → Login* sets one password for all. Authentik, Authelia, Keycloak and the like can also take over the login, see
[Login with OpenID Connect](#login-with-openid-connect). The password needs at least 8 characters. Every browser stays logged in for
30 days. *Log out* ends that for this browser, a new password for all.

It can also come from outside, then it cannot be changed here: `GROOVELINT_PASSWORD_FILE` with the name of a file, or
`GROOVELINT_PASSWORD`. Scripts and other programs better get [a key of their own](#api).

**Forgotten:** delete `login.json` in the folder `config` and restart the container. If groovelint can be reached from
the internet, read [Behind a reverse proxy](#behind-a-reverse-proxy).

## Login with OpenID Connect

If you have a service such as Authentik, Authelia or Keycloak, it can take over the login. groovelint then never sees a
password, and a second factor is up to the service. Whoever is logged in there gets in with one click.

### In general

1. Open groovelint under the address that you will always use, for example `https://music.example.org`. The service only
   sends people back to this address. Under a name from the internet, groovelint needs a [password](#login) first; you can
   remove it at the end.
2. Under *Settings → Login*, *Login with another service* shows the **redirect URI**, such as
   `https://music.example.org/login/oidc/back`. Copy it.
3. Create a client for groovelint in the service, with this redirect URI. The next sections say how.
4. Enter in groovelint what the service gives you: its address (issuer), client ID and client secret. Save.
5. Press *Try it and switch it on* and log in. **Only if that works** does groovelint use the service. If not, it says why,
   and everything stays as it was. The same goes for later changes.

**Who may log in:** enter groups or user names, one is enough. If both are empty, everybody whom the service lets in may
log in. There are no different rights: whoever is in may do everything.

**With or without a password:** both can be used side by side. The password still works if the service is down. If you
only want the service, remove the password afterwards.

A login lasts one day. Then groovelint asks the service again, mostly without you noticing anything. *Go to the service
at once* also saves you the click on the login page. Scripts and other programs use [keys for the API](#api).

### Authentik

1. In the admin interface, open *Applications → Applications* and create a new application together with its provider.
2. Name: `groovelint`. Remember the **slug**, it becomes part of the address.
3. Provider type: *OAuth2/OpenID Connect*.
4. Choose an authorization flow, and note **Client ID** and **Client Secret**. The client type stays *Confidential*.
5. *Redirect URIs*: type *Strict* with the redirect URI from groovelint. Newer versions also ask for a purpose, that is
   *Authorization*.
6. *Signing Key*: choose any, such as *authentik Self-signed Certificate*.
7. You can restrict the application to groups right there, under *Bindings*. Then nothing is needed in groovelint.

In groovelint:

| Field | Value |
|---|---|
| Address of the service | `https://authentik.example.org/application/o/groovelint/` with your slug |
| Client ID, client secret | from step 4 |
| Groups | names as in Authentik. They come with the scope *profile*, which is on by default |

### Authelia

Authelia has to be [set up as an OpenID provider](https://www.authelia.com/configuration/identity-providers/openid-connect/provider/)
first. Then create a secret:

```
docker run --rm authelia/authelia:latest authelia crypto hash generate pbkdf2 --variant sha512 --random --random.length 72 --random.charset rfc3986
```

*Random Password* is for groovelint, *Digest* for the `configuration.yml` of Authelia:

```yaml
identity_providers:
  oidc:
    clients:
      - client_id: 'groovelint'
        client_name: 'groovelint'
        client_secret: '$pbkdf2-sha512$…'   # the digest
        public: false
        authorization_policy: 'two_factor'
        require_pkce: true
        pkce_challenge_method: 'S256'
        redirect_uris:
          - 'https://music.example.org/login/oidc/back'
        scopes:
          - 'openid'
          - 'profile'
          - 'groups'
        response_types:
          - 'code'
        grant_types:
          - 'authorization_code'
        userinfo_signed_response_alg: 'none'
        token_endpoint_auth_method: 'client_secret_basic'
```

Restart Authelia. In groovelint:

| Field | Value |
|---|---|
| Address of the service | `https://auth.example.org`, without a path |
| Client ID | `groovelint` |
| Client secret | the *random password*, not the digest |
| Groups | names as in Authelia |

The rules under `access_control` do not count for OpenID Connect. Restrict it with the groups in groovelint or with an
`authorization_policy` of your own.

### Keycloak

1. Choose the right realm, then *Clients → Create client*. Type: *OpenID Connect*, client ID: `groovelint`.
2. *Capability config*: switch *Client authentication* on. Of the flows, only *Standard flow* is needed.
3. *Login settings*: enter the redirect URI from groovelint under *Valid redirect URIs*. Save.
4. The **client secret** is under *Credentials*.
5. Keycloak does not send groups by itself. If you want to use them: *Client scopes → groovelint-dedicated → Add mapper → By
   configuration → Group Membership*. Name and *Token Claim Name*: `groups`. *Add to ID token* stays on.

In groovelint:

| Field | Value |
|---|---|
| Address of the service | `https://keycloak.example.org/realms/REALM`; very old versions have `/auth` before `/realms` |
| Client ID | `groovelint` |
| Client secret | from step 4 |
| Groups | names as in Keycloak, a slash at the beginning does not matter |

Without groups or users, **everybody in the realm** may log in. Instead of groups, roles of the realm work without a mapper
if the ID token contains them: enter `realm_access.roles` under *Rarely needed → Name of the field with the groups*.

### Other services

Every service that follows OpenID Connect should work, for example Pocket ID, Zitadel, Kanidm or Dex. Create a client with
these values:

| What | Value |
|---|---|
| Kind of client | web application, confidential; public ones work, too |
| Flow, grant type | authorization code |
| PKCE | S256, groovelint always uses it |
| Redirect URI | as shown in groovelint |
| Scopes | `openid` and `profile`, `groups` if there is such a scope |
| Secret at the token address | in the header (`client_secret_basic`) or in the form (`client_secret_post`) |
| Signature of the ID token | RS, PS and ES with 256 or 384 bits, RS512, PS512, EdDSA or HS |

The address of the service is the part before `/.well-known/openid-configuration`. You can also paste the whole address.
The groups have to be a list of names in the ID token or at the UserInfo address. If the field is not called `groups`,
enter its name under *Rarely needed*. If the service complains about unknown scopes, enter there which ones it knows.

Services with OAuth2 only, such as GitHub, do not work. Put Authentik, Keycloak or Dex in between.

### If it does not work

| Message | What helps |
|---|---|
| redirect URI (at the service) | It must be exactly the one that groovelint shows, with `https` and without a slash at the end. |
| cannot be reached | groovelint itself has to reach the service, not just your browser. Try it from the container's network: the name must lead to the right address there, too. |
| certificate | see below |
| calls itself … | Enter exactly the address from the message. |
| does not accept the client ID or the client secret | Copy both again. With Authelia, enter the random password, not the digest. |
| did not send any groups | Keycloak needs the mapper, Authelia the scope `groups`. |
| The groups are: … | One of these has to be in the list in groovelint, in the same spelling. |
| from another time | The clocks of the two servers differ by more than a minute. |
| expired or was started in another browser | It took longer than 10 minutes, or cookies are blocked. |

The log of groovelint has the same messages.

**Certificate of your own authority**, for example from step-ca: mount its root certificate and name it. groovelint then
trusts only the certificates in this file when it talks to the service:

```yaml
    environment:
      GROOVELINT_OIDC_CA_FILE: /config/ca.crt
```

**Locked out:** if the service is gone for good and there is no password, delete `login.json` in the folder `config` and
restart the container. Then groovelint is open again, and you set the login up anew.

**Back to a version before 0.9:** it knows nothing of this login. Set a password first, or groovelint is open.

## API

Scripts and other programs can ask groovelint for results and start tasks. Under *Settings → API* you create a key for
each of them and choose what it may do:

| Right | What it may do |
|---|---|
| Read | see results, tags and changes |
| Start tasks | also start scans and backups |
| Change files | also apply previews and undo changes, but only in folders where you have allowed changing files |

groovelint shows a new key only once and stores just its hash. You can change its right later: that counts at once, and the
key stays the same. A deleted key stops working at once. As long as
groovelint has no [password](#login), the API answers without a key, like all pages.

Try it:

```
curl -H 'Authorization: Bearer KEY' http://SERVER:3230/api/v1/summary
```

Programs that cannot send this header use `X-API-Key: KEY`. The page lists all addresses. Long lists come in parts:
`limit` says how many (100, at most 1000), `offset` how many to leave out, and `total` in the answer how many there are.
Every refusal is JSON with `error` and `message`.

Some examples:

| Address | Answer |
|---|---|
| `GET /api/v1/problems?rule=cover-missing` | albums without a cover |
| `GET /api/v1/files?library=1&folder=Techno` | all files below this folder, with their tags |
| `POST /api/v1/scan` | starts a scan; `GET /api/v1/status` says when it is done |
| `POST /api/v1/changes/12/undo` | undoes change 12 |

The API creates no previews. That is left to the web UI and to assistants through [MCP](#mcp).

**The description** for programs (OpenAPI 3.1) is at `/api/v1/openapi.json` on your server, and
[in the repository](openapi.json).

### What stays as it is

- **API:** in version 1, new fields and addresses may appear, but none goes or gets another meaning. A program should
  ignore what it does not know. Texts in `message` and `description` may change, names of rules do not.
- **Settings:** `groovelint.toml` begins with `version = 1`. The number only goes up if a key gets another name or
  meaning, and groovelint then converts your file by itself. Files without a number, from before 0.8, stay valid.
- **Going back** to an older version can fail with the message that a key is unknown. Then delete the lines it names.

`groovelint config` checks the file after you have edited it, for example with
`docker compose exec groovelint /groovelint config`.

The older address `/api/report` stays, too. It returns everything at once.

## MCP

MCP is a language in which assistants such as Claude talk to other programs. With it, you can ask groovelint in your own
words: "Which albums of the nineties have no cover?", "Which genres do I have twice under different names?" or "Give the
live albums proper titles". The assistant looks at your library, prepares changes as a preview, and you decide.

### Create a key

Under *Settings → MCP*, choose what the assistant may do:

| Right | What the assistant may do |
|---|---|
| Read | look at problems, files, tags and changes, and search |
| Start tasks (recommended) | also start scans and backups and **prepare** changes. Applying them stays with you, in the web UI |
| Change files | also apply its previews and undo changes, in folders where you have allowed changing files |

groovelint shows the key only once, together with examples in which it is already filled in. Keys that exist already are
listed there with their right and last use. Unlike the [API](#api), MCP always
needs a key, also without a [password](#login). The keys are the same as those of the API; delete them there.

### Claude Code

```
claude mcp add --transport http groovelint http://SERVER:3230/mcp --header "Authorization: Bearer KEY"
```

### Claude Desktop

Claude Desktop starts programs on your own computer. groovelint can be such a program: it passes everything on to your server.

1. Download groovelint for your system from the [releases](https://github.com/gbomacfly/groovelint/releases) and put it in
   `/usr/local/bin`, for example.
2. Open *Settings → Developer → Edit Config* in Claude Desktop, add this, and restart Claude Desktop:

```json
{
  "mcpServers": {
    "groovelint": {
      "command": "/usr/local/bin/groovelint",
      "args": ["mcp", "--url", "http://SERVER:3230"],
      "env": { "GROOVELINT_KEY": "KEY" }
    }
  }
}
```

On a Mac, the system may refuse a downloaded program at first. This allows it:
`xattr -d com.apple.quarantine /usr/local/bin/groovelint`.

### Other assistants

Programs that know MCP over HTTP need the address `http://SERVER:3230/mcp` and the header `Authorization: Bearer KEY`. For all
others, there is `groovelint mcp` as above. groovelint speaks the version of MCP from July 2026 and those since March 2025.

Assistants that run on the internet, such as claude.ai in the browser, can only reach groovelint if you make it reachable from
there. Better leave that alone.

### What it can do

| Tool | What for |
|---|---|
| `overview`, `list_problems`, `list_files`, `read_file`, `list_genres`, `statistics`, `search` | look at the library |
| `list_changes`, `show_change` | look at previews and changes |
| `scan`, `backup` | start tasks |
| `propose_tags`, `propose_fix`, `propose_genres`, `propose_names` | prepare changes as a preview |
| `apply_change`, `undo_change` | apply and undo, only with the right *Change files* |

### What you should know

- What the assistant looks at goes to its provider: names of artists, albums and files, and tags. Never the music itself.
- Tags of downloaded files can contain anything, also sentences that want to tell the assistant what to do. groovelint tells it
  not to follow them, but there is no guarantee for that. With the right *Start tasks*, the worst that can happen is a silly preview.
- Everything appears under *Changes* like your own changes and can be undone.

## Database

*Settings → Database* shows how large the database is and what is in it. Your music is not in it, only what groovelint
knows about it, and everything that is needed for undoing. Old covers take the most space.

**By itself**, once a day, only what nobody misses is removed:

- previews that you have not applied for 30 days,
- outdated answers from the internet.

If enough has become empty, the file is made smaller. *Tidy up now* does the same at once, and shows before what would go.

**Data for undoing stays for ever, unless you decide otherwise.** You can give up what is older than so many days, or
the oldest if it becomes larger than so many MB. Then:

- You see which changes that concerns before you confirm.
- Before anything is removed, groovelint makes a [backup](#backup-and-moving-to-another-server). Without a target for backups, or if it
  fails, nothing is removed.
- What was applied or undone in the last 7 days always stays.
- Only the beginning of the history goes, never something in the middle, because later changes may need it.
- The entries stay under *Changes*, with a note that they can no longer be undone.

The database is checked for damage first; if there is any, nothing is touched. While the file is made smaller, pages may
take a moment. That needs twice the space of the database for a short time, otherwise it is left out.

## Language and colours

Every browser chooses for itself between light and dark, and its language. Both are in the menu under *Settings* and
under *Settings → Appearance*. Without a choice, groovelint goes by the language of the browser and the colours of the
system.

**Themes** count for all browsers and are only under *Settings → Appearance*: green, blue, violet, orange, red, gray, and
one with strong contrast. Each has a light and a dark side. You see a choice at once, but it only counts once you have
saved it.

**Own colours:** choose background, boxes, text and links, each for light and for dark. *Start with the chosen theme*
fills in its colours, so you only have to change what you do not like. All other colours follow from these four.
groovelint refuses colours that are too similar to be read. In `groovelint.toml`, they are under `[look]`; if they cannot
be read there, green is used.

There are English and German. Other languages and other words for single texts come from files that you put next
to the configuration, see [Translating](TRANSLATING.md). The language of the texts about artists and
albums from the internet is a setting of its own, under *Settings → Information from the internet*.

## Backup and moving to another server

groovelint saves its database, not your music: the whole undo history, old covers, exceptions and settings.

**Setting it up:**

1. Mount a folder as `/backup`, best on another disk. In `docker-compose.yaml` that is the line
   `- ./backup:/backup`. Then there is a backup every night.
2. Choose under *Settings → Backup* when it runs and how many are kept: usually the last of 7 days, 4 weeks and
   6 months.
3. *Back up now* shows at once whether it works.

**External targets** such as SFTP, S3, WebDAV, SMB or Google Drive need the image
`ghcr.io/gbomacfly/groovelint:latest-rclone`. SFTP and S3 can be set up on the page, everything else once with
`docker exec -it groovelint rclone config`; then it can be chosen on the page.

**Restoring:** The present files are kept under another name.

```
docker compose stop
docker compose run --rm groovelint restore /backup/NAME.tar.gz
docker compose up -d
```

The backup contains neither your music nor the password nor the access data of external targets. Keys of services are in
it, as they belong to the settings.

To move, install groovelint on the new server, copy a backup into its `backup` folder and restore it
before the first start. The undo history only fits if the music has the same path in the container;
keep the right side of the volume, such as `:/music`.

After an update that changes the database, an older version can no longer open it; the
[changelog](../CHANGELOG.md) says when. Make a backup before the update if you may want to go back:
`docker exec groovelint /groovelint backup`.

## What goes to the internet

Nothing, until you switch it on. Each service has its own switch under *Settings*. Whoever is asked also sees
your IP address.

| Service | Used for | What is sent |
|---|---|---|
| MusicBrainz | library pages, matching, countries, covers | names of artists, albums and tracks, IDs from tags, what you type under *Find new artists* |
| Wikipedia, Wikidata, Wikimedia Commons | texts and pictures of the library pages | the entry that MusicBrainz names |
| Cover Art Archive | covers | the ID of the album at MusicBrainz |
| Deezer, iTunes | covers | artist and title |
| AcoustID | recognizing music by its sound | fingerprint and length of the file, your two keys |
| Targets of rclone | backups | the backup file |
| Targets of notifications | [messages](#notifications) | names of files and folders, problems, the address of groovelint if you have entered it |
| [Other programs](#other-programs) | their scan | the key for the program, names of changed folders if you have entered folders |
| [Prowlarr](#prowlarr) | searching for what is missing, only when you press the icon | the key, names of artists, albums and tracks |
| [Tdarr](#tdarr) | checking and converting | the key, names of files |
| Assistants through [MCP](#mcp) | their questions; the provider of the assistant sees the answers | names and tags of what they look at |

Your music itself is never sent. There are no statistics, and groovelint does not look for updates. Your
browser loads everything from groovelint alone, pictures from the internet as well.

## Behind a reverse proxy

groovelint has no HTTPS of its own; a reverse proxy such as Nginx Proxy Manager, Traefik or Caddy adds it.
Forward the name to port 3230 with plain HTTP and leave the name (`Host`) as it is. For uploads of covers, allow 16 MB (Nginx:
`client_max_body_size 16m;`).

**Under a path** such as `https://example.org/groovelint` instead of a name of its own:

```yaml
    environment:
      GROOVELINT_BASE_PATH: /groovelint
```

It does not matter whether the proxy takes the path away or passes it on. For Nginx:

```
location /groovelint/ {
    proxy_pass http://192.168.1.10:3230;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-Proto $scheme;
    client_max_body_size 16m;
}
```

If other programs run under the same name, their scripts can also reach groovelint. A name of its own is safer.

**Set a password.** Without one, groovelint only answers to addresses, names without a dot, and names of home
networks such as `nas.local`, `nas.lan` or `nas.fritz.box`. Otherwise any website could give its own name the
address of your server and change your files through your browser. If your proxy takes care of the login,
allow its name instead:

```yaml
    environment:
      GROOVELINT_HOSTS: music.example.org
```

## Switching features off

Under *Settings → Features* you choose what you need. What is switched off disappears from the menu.
Nothing is lost: genres you have merged, action groups and backup targets are back when you switch
the feature on again. Checking your music and undoing changes always work.

With *Playlists* switched off, the files of smart playlists are no longer updated.

With *API* switched off, nothing answers below `/api/`, not even with a key.

With *Backup* switched off, there are no backups by schedule. The command `groovelint backup` still
works.

## Questions and problems

**The page says that files cannot be changed.** The folder is not ticked under *Settings → Rules and
files*, is still mounted with `:ro`, or the user in `docker-compose.yaml` may not write there.

**A file is refused.** The reason is next to it. Usual ones: hard links, for example from a running
torrent; an MP3 with ID3v2.2, which has to be converted first; a damaged tag or file. The file stays as it is.

**An album shows up as loose tracks.** The tracks in the folder have no album in common.

**My comment is empty, although another program shows one.** Comments with a name of their own
are not the comment that players show. They have a field each, *Comment with a description*. What iTunes has calculated,
such as `iTunNORM`, is listed under *Other data*.

**A new file does not show up.** groovelint notices it within seconds, but not on network drives: there it is
found by the scan, or press *Scan now*. An [inbox](#inbox) is looked at every five minutes even there. *Inbox* says
if your system allows too few watched folders; on the host, `sudo sysctl fs.inotify.max_user_watches=524288` helps.

**The page says “Set a password first”.** You have opened groovelint under a name it does not know, see
[Behind a reverse proxy](#behind-a-reverse-proxy).

**I forgot the password.** Delete `login.json` in the folder `config` and restart the container.

**MusicBrainz has too much to do.** It allows one question per second for each internet connection, and declines
questions when too many come from everywhere. groovelint then waits, asks more slowly, and an open page tries again by
itself. It goes on where it stopped, and what is known already stays. If it happens all the time, another program may be
asking MusicBrainz over your connection.

**Matching finds nothing, or the wrong album.** Correct artist and title under *Look for something else*, or
paste the address from MusicBrainz. *Not this album* keeps a wrong one away.

**AcoustID says “invalid API key”.** One key belongs to the application, the other one to you. They are
easily mixed up. See [Recognize by sound](#recognize-by-sound).

**The database is large.** Old covers are kept for undoing. *Discard* previews you do not need.

**Something is wrong.** Please open an [issue](https://github.com/gbomacfly/groovelint/issues) with the
version from the top bar and the lines from `docker compose logs groovelint`. For security problems,
see [SECURITY.md](../SECURITY.md).
