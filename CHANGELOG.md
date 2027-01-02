# Changelog

**English** · [Deutsch](CHANGELOG.de.md)

All notable changes to groovelint. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.25.2] - 2027-01-02

### Changed
- The page of a cover searches online by itself when you open it, if the services are switched on.
- Artist and title are filled in there for a single file without an album, too. Without tags, they come from the name of the
  file, also in the form `Artist ｜ Title`.
- In the first scan, results show up after 64 files instead of 1024, and the number of files is there before. This helps above all
  with network drives.

### Fixed
- The app for Home Assistant did not start any more if you replaced `/media` by a folder inside it in the configuration. Now
  what is written there counts. groovelint scans the new folder again; your files and the undo history stay.
- While saving in the file browser, dark text was on a dark background. While groovelint waits for a scan, there is no empty
  space below the bar any more.

## [0.25.1] - 2027-01-02

### Fixed
- In the app for Home Assistant, nothing could be saved: already the first *Next* in the setup said
  *request from another website*.
- Folders that groovelint creates when renaming or sorting hand on their group to new files again, if the old folder did. This got lost if
  groovelint is not in that group, and the files in them could no longer be changed.
- If a file belongs to a group that groovelint is not in, the message now says so and names the solution, instead of just
  *Operation not permitted*. The [guide](docs/GUIDE.md#if-the-music-belongs-to-another-group) explains it.

## [0.25.0] - 2027-01-01

### Added
- Nearly everything that *Other data* only showed can now be changed and emptied in the *file browser*, also for many files at once:
  websites, comments and lyrics with a description, stars, play counters, terms of use, IDs of databases, and what the iTunes Store has
  written. Only what programs have calculated for themselves stays as it is, such as beat grids.
- Producer, engineer, arranger and others are stored in MP3 files where other programs look for them. More fields have a place of their own,
  among them the first release, podcasts and classical works.
- The page [All tags](docs/TAGS.md) says which entries groovelint only shows.

### Fixed
- The page [All tags](docs/TAGS.md) named the most important fields as groovelint calls them, and not as they are called in the file. Several
  explanations there and in the *file browser* are clearer, such as that of the track number.

## [0.24.0] - 2027-01-01

### Added
- groovelint runs as an app in Home Assistant: in its sidebar, without a second login, and with an image of its own,
  `ghcr.io/gbomacfly/ha-groovelint`. The [guide](docs/GUIDE.md#home-assistant) shows how to install it.
- The integration [ha-groovelint](https://github.com/gbomacfly/ha-groovelint) shows problems, waiting previews and running tasks as
  entities in Home Assistant, and starts scans and backups.

## [0.23.0] - 2027-01-01

### Added
- The *File browser* knows about 200 fields: it gives them a readable name and says what they are for, who writes them and how they are
  called in the file. The new page [All tags](docs/TAGS.md) lists them all.
- Where only certain values make sense, you choose from a list: key, *Compilation*, energy, explicit lyrics, kind of media, and status and
  country of a MusicBrainz release. A note says so if a date, an ISRC, a barcode, an ID or a web address does not look as it should.
- *Compilation*, *Without gaps*, *Explicit lyrics* and *Kind of media* can now be changed in M4A files, too.
- Lyrics can be read, changed and removed in the *File browser*.
- *Rename folder* on the page of a folder gives it another name or place, with everything in it, a preview and undo.
- *Other data* also shows what the iTunes Store has written, play counters, websites and IDs of other databases, and in words what numbers
  mean.

### Changed
- While the *File browser* saves or undoes, it shows what is going on: the progress with a bar, the file it is working on, about how
  long it still takes, and what it is waiting for, such as a scan.

### Fixed
- If an MP3 file had a word instead of the number of discs or tracks, this field could not be emptied.

## [0.22.0] - 2027-01-01

### Added
- A [package source for apt](https://github.com/gbomacfly/apt), the same as for [WatchYourLAN](https://github.com/gbomacfly/WatchYourLAN) and [rbtop](https://github.com/gbomacfly/rbtop): on Debian,
  Ubuntu and Proxmox VE, `apt upgrade` now updates groovelint, too.
- For Proxmox VE, a [script](packaging/proxmox/create.sh) creates a container with groovelint and connects the folder with your music.
  The [guide](docs/GUIDE.md#proxmox-unraid-and-truenas) also covers Unraid, TrueNAS and Portainer. Not yet tried on real servers.
- `man groovelint` explains all commands and options, in English and German. The page comes with the package for Debian and Ubuntu and
  with Homebrew, and is in the archives of the releases.
- The ID of the recording at MusicBrainz is now also read and written in MP3, AAC, WAV, AIFF and DSF files (`UFID`) and in M4A files
  (`MusicBrainz Track Id`), the way Picard does it. Until now, only FLAC, Ogg and Opus files got it, and an old ID stayed beside a new title. (#160)

### Fixed
- Progress such as *Listening: 38 of 95 files* no longer stands still after you have chosen something in the list. It goes on, and at
  the end a button shows the result. A list that you have opened, such as the files left out, stays open.
- *Recognize by sound* failed for some MP3 files with "the new values are not read back correctly": with an artist who is named twice, as
  in a medley, and an ID3v1 tag. The file stayed as it was. Trying such a change again works now, too.

## [0.21.1] - 2026-12-28

### Added
- The *File browser* has buttons above the list: *Select all*, *Select none* and *Invert selection*. (#149)
- *Sort into folders* in the *File browser* sorts the chosen files by your templates, with preview. (#150)

## [0.21.0] - 2026-12-28

### Added
- *Library → Find new artists* searches MusicBrainz for artists you have nothing of yet. Their page shows text, picture, facts, links
  and the discography, and Prowlarr can fetch each album. Both searches lead there, too. (#147)

### Changed
- Changing the tags of many files is much faster on a drive that is busy or slow: groovelint writes up to eight files at the same
  time and notes 24 at once in its journal, instead of waiting for the drive five times for each file. Undoing gains as much. After
  a crash, it still knows what has happened to each file. (#148)

## [0.20.3] - 2026-12-28

### Added
- In the *File browser*, a click on an artist, an album artist or an album opens its page in the library. A click beside the name
  selects the file as before. (#145)
- *Change tags of all tracks* on the page of an album sets genre, date, album and album artist of the whole album at once, with preview
  and undo. (#146)

## [0.20.2] - 2026-12-28

### Fixed
- An *Inbox* also takes files that belong to another user, such as those of a download client that runs as a user of its own.
  Until now, that failed with "keeping the owner of the file: Operation not permitted". The files belong to groovelint then, and
  keep their permissions and, where possible, their group. (#144)

## [0.20.1] - 2026-12-28

### Added
- The guide sets up NZBGet, SABnzbd and qBittorrent step by step, each in a section of its own. It and *Settings → Prowlarr* now say
  that a container has to be created again before it knows a new volume. (#134)
- Changelog, security, contributing, code of conduct, accessibility and translating are there in German, too. (#143)

### Fixed
- An *Inbox* leaves folders alone in which SABnzbd or NZBGet is still at work, or whose download has failed (`_UNPACK_…`,
  `_FAILED_…`, `_unpack`). Until now, half an album could be sorted. The page says how many files are there. (#142)

## [0.20.0] - 2026-12-28

### Added
- Installing without Docker: `brew install gbomacfly/tap/groovelint` on the Mac, a `.deb` with a systemd service for Debian and Ubuntu, and
  `cargo binstall groovelint` or `cargo install groovelint` from crates.io. (#103)
- Releases are on Docker Hub, too, with the same tags as on ghcr.io. (#138)

### Fixed
- The programs for macOS are in the releases again. They were missing in 0.18.0 and 0.19.0, because GitHub had no Mac free. (#103)

## [0.19.0] - 2026-12-27

### Added
- The explanations of other programs' fields close with Esc, and so do *Columns* and *Keys* in the file browser. A click elsewhere closes
  those two as well. The link in an explanation can be reached with the Tab key. (#100)

### Changed
- When sorting moves the selected file to another page of the list, the file browser opens that page and the file stays selected.
  With several selected files, it follows the one you were at last, and says how many are on other pages. The same happens when a new
  name moves a file to another page. (#101)
- Screen readers: the file browser says which file the keyboard is at, whether it is selected, and how many are. (#100)

### Fixed
- Screen readers: the columns of the statistics that lead to their files have a name. (#100)

## [0.18.0] - 2026-12-27

### Added
- The right of a key for the API and MCP can be changed. It counts at once, and the key stays the same. (#137)

## [0.17.1] - 2026-12-27

### Changed
- *Settings → MCP* shows the keys that exist already, with their right and last use, and leads to them. (#135)

### Fixed
- Searching for `ACDC` finds AC/DC: signs within a name do not have to be typed. (#136)

## [0.17.0] - 2026-12-27

### Added
- Prowlarr: beside missing tracks and albums, an arrow searches and hands the best result to your download client, and a magnifying
  glass opens the search in Prowlarr. An inbox sorts what arrives. *Settings → Prowlarr* leads through the setup, step by step, for
  NZBGet, SABnzbd and qBittorrent. (#134)
- The page of an album shows everything that is known about it: date, first release, type, label, catalogue number, barcode, medium,
  country, genres, composer, discs, tracks and length of each disc, BPM, type and quality of the files, and since when it is there.
  With information from the internet switched on, MusicBrainz fills in what the files do not say, with a mark. (#133)
- Links to Wikipedia, MusicBrainz, Discogs and others, the flag of the artist, and missing tracks by their names. (#133)

## [0.15.0] - 2026-12-27

### Added
- Clicking instead of typing: genres, artists, albums, years, playlists and folders for an export are ticked in a list with a
  search. The same list is there for smart playlists, allowed genres, file types and the genre of an inbox. The target folder of a
  copy can be chosen, and a click puts a field into a template. (#132)

### Changed
- An export only shows the fields that its choice needs. (#132)

## [0.14.2] - 2026-12-27

### Fixed
- When MusicBrainz declines questions, groovelint is more patient: it waits up to 25 seconds, asks more slowly afterwards, and
  open pages try again by themselves. Answers it already has are kept, so the next try goes on where the last one stopped. (#131)

## [0.14.1] - 2026-12-27

### Fixed
- Changing only the address of another program or of Tdarr keeps the saved key. Without a login for groovelint, a key is still
  not sent to another server unless it is entered again, but now the page says so, and why. (#128)
- An address with `https://` for a program that only speaks `http`, and a certificate that is not trusted, are explained in words
  that help. (#128)
- A name such as `music.lan` that cannot be found leads to an explanation. `docker-compose.yaml` and the guide show how to enter
  your own DNS server. (#129)
- *Scan now* for Music Assistant asks whether the scan really runs, and says if there is no source to look through. (#130)
- *Scan now* for Jellyfin and Emby only says that a library has the folder if that could be checked. (#128)

## [0.14.0] - 2026-12-27

### Added
- *Collection → Statistics*: totals, growth, genres, artists, albums, years, decades, lengths, BPM, keys, file types, bitrates,
  folders, countries, how complete the tags are, records such as the longest track, problems, and what groovelint has done. Counted
  by tracks, playing time or size, for everything or only for a folder or a genre. Nearly every bar leads to its files. (#72)
- From now on, groovelint remembers the number of tracks and problems of every day and shows how they develop. (#72)
- The same numbers for programs at `/api/v1/statistics`, and for assistants through MCP. (#72)
- *Tidy up → NFO files* writes `album.nfo` and `artist.nfo` for Jellyfin, Emby and Kodi, with preview and undo, or by itself after
  every scan. Files of others stay unless you want them replaced. (#126)
- Under *Other programs*, a link leads to the page of Jellyfin, Emby, Lidarr or Music Assistant that makes the key, as soon as
  the address is entered. For the others, it is described where to find it. The same for Tdarr. (#127)

### Changed
- Folders that have another path in another program are two fields side by side instead of a text with arrows. The first one is
  filled in already. (#127)
- New programs already have their name. (#127)
- The saved address of a notification target is shown when you edit it. Services with their passwords stay hidden. (#127)
- *Scan now* for Jellyfin and Emby no longer trusts the bare answer, which is the same for every folder: groovelint checks that
  a library has the folder, or that the scan really runs. (#127)

## [0.13.0] - 2026-12-27

### Added
- Take back everything since a point in time: the last hour, 3 hours or 24 hours, or since a day and time of your choice, under
  *Changes → Take back several*. On the page of a change, *Undo this and everything after it*. You see before what goes
  back. (#123)
- Folders can be chosen instead of typed, with `+`, wherever a folder of your music is asked for: folders that stay as they are,
  *Only in this folder*, inboxes, playlists and duplicates. (#125)

### Changed
- *Genres* says why some are highlighted: they are probably the same genre in different spellings. One click ticks such a group
  and fills in the name, or all of them are merged at once. The mark for spaces is explained as well. (#124)
- *Changes* shows the time of day, too, and when something was applied instead of when its preview was made. (#123)

### Fixed
- Among similar genres, a spelling with a space around it is never suggested as the new name. (#124)
- On wide monitors, *Changes* is a list again, one below the other with time, title and result, instead of two columns next to
  each other. *Problems* gets a second column only from nine albums. Single boxes and input fields no longer stretch across
  the whole monitor. (#122)

## [0.12.0] - 2026-12-27

### Added
- Assistants such as Claude can use groovelint through MCP: look at problems, files and tags, search, and prepare changes as
  a preview. Applying them stays with you, unless its key allows more. *Settings → MCP* creates a key and shows what to
  enter; `groovelint mcp` connects assistants that only start programs on their own computer. (#86)
- *Load marker for Traktor* also works without a beat grid, if you want that: directly on the first tone. (#87)
- A new logo, new pictures and an animation in the README, and a comparison with other programs. (#88)
- How to contribute, a code of conduct, a page about accessibility, and a template for pull requests. (#89)

### Changed
- Renaming and moving files is much faster in large collections and on slow drives. groovelint no longer searches the whole
  collection for playlists every time, but knows them from the last scan. (#91)

### Fixed
- The buttons below the tags in the file browser are no longer cut off when the head of the page needs two lines. (#88)
- *Folders in which nothing is moved* also accepts the path of a link that leads into the music folder. (#90)
- The tests pass on macOS again, so there are programs for the Mac. (#90)

## [0.11.0] - 2026-12-27

### Added
- The list on the page of a folder can be sorted by every column. *Clear sorting*, there and in the file browser, leads back
  to the order of the album. (#79)
- *More fields* and *Other data* explain what the entries of other programs mean: who writes them and what for, with a
  link. Known are, among others, Traktor, Serato, beaTunes, Mixed In Key, iTunes, Windows Media Player and ReplayGain. (#80)
- Fields for colours, such as `beaTunes_COLOR`, have a colour picker, and nothing but a colour gets in. (#81)
- Rename a file with the pencil behind its name in the file browser, or with `F2`. Lyrics and cue sheets come along, and
  it can be undone. (#82)
- *File name from the tags*, for the selected files in the file browser and for all files on the page of a folder, with six
  patterns or your own, and a preview. (#82)
- Load marker for Traktor: Traktor starts at the first tone when it loads a track, on the line of the beat grid nearest to
  it. For files in which Traktor has left a beat grid, also as a step of an action group. (#83)

### Changed
- README and descriptions say what groovelint has become, with measured speeds. (#84)

### Fixed
- Selected files in the file browser stay selected when the list is sorted. (#79)
- The head of the list in the file browser is no longer covered by a picture when scrolling. (#79)
- Line breaks in *Other data* are line breaks, instead of `<U+000A>`. (#80)
- A file can be renamed to the same name in other capitals. (#82)

## [0.10.0] - 2026-12-27

### Added
- An *Inbox* can be a consume folder on another drive: mount it into the music folder, throw files in, and they are tagged
  and sorted. Moving between drives copies the file, and there is a whole one at every moment, also after a power
  failure. After an interruption, the inbox goes on by itself. The folder is created if it is not there, and stays when it
  is empty. (#75)
- An *Inbox* can recognize files without a title or an artist by their sound, where there is no doubt. (#75)
- Search for everything at the top of every page (key `/` or Ctrl+K): artists, albums, tracks, genres and playlists, but
  also pages, settings, rules and the guide. Accents do not matter. (#76)
- *Problems* says how many files in your folders are not music, and of which kinds they are. (#77)
- *Sort* shows the folders in which nothing is moved, and a typing error in one of them is noticed. (#77)

### Changed
- Tracks are listed as on the album, by disc and track number, on the page of an album, in the library and in the file
  browser. Other columns can still be chosen there. (#78)
- Saved changes are visible: the page of a change says so and leads back to the album, and open pages with files show
  the new state by themselves, also when you go back in the browser. (#78)
- *Settings* in the menu also leads to *API*, *Appearance* and *Setup*. (#77)
- Restoring many files from the trash takes one step instead of one for each file. (#77)

### Fixed
- Wrong input in the settings, such as an unknown language, is explained instead of ending with "Something went wrong". (#77)
- Converting a file that has the ID3 version already is skipped, instead of a change that can never be undone. (#77)
- The health check of the container works if `GROOVELINT_LISTEN` is a single address. (#77)
- Pages of the guide are no longer wider than a phone, and screen readers understand headings, tables and lists
  better. (#77)

## [0.9.1] - 2026-12-26

### Added
- More problems have a button beside them: genres that are only spelled differently than in your list (*Fix*), broken files
  (*To the trash*, for one album at a time), missing or small covers (*Search a cover*) and unknown genres (*Merge genres*).
  The filtered list leads to the search for all covers and sorts all files that are in the wrong place. (#65)

### Fixed
- A single broken entry in an ID3v2 tag, such as an empty list of involved people, no longer makes the whole file
  `unreadable`. groovelint leaves out that entry, as players do. Such files are read again with the next scan. (#66)

## [0.9.0] - 2026-12-26

### Added
- Login through another service with OpenID Connect, such as Authentik, Authelia or Keycloak, with or without a password
  beside it. Groups or user names decide who may log in. New settings only count after a login with them has worked, so
  nobody locks themselves out. The guide has a chapter for each service. (#36)
- `GROOVELINT_BASE_PATH` runs groovelint under a path such as `https://example.org/groovelint`. (#36)
- *Fix* for hidden characters in file and folder names, for one album or everywhere. It also works for files that cannot be
  read, takes covers and playlists along, has a preview and can be undone. (#64)

### Changed
- After logging out, groovelint shows the login page. (#36)
- Addresses in examples start with `https` if the page was opened that way. (#36)

### Note
- Older versions do not know the login with OpenID Connect. Set a password before you go back to one, or groovelint is
  open. (#36)

## [0.8.1] - 2026-12-26

### Added
- *Settings → Appearance* has seven themes, each light and dark, one of them with strong contrast. (#35)
- Own colours: choose four, all others follow from them. A preview shows them before saving, and colours that cannot be
  read are refused. (#35)

## [0.8.0] - 2026-12-26

### Added
- An API for scripts and other programs under `/api/v1/`: numbers, problems, rules, genres, files with their tags and
  changes, as well as starting scans and backups, applying previews and undoing changes. It is described with OpenAPI 3.1
  in `docs/openapi.json`, also on your own server. (#34)
- *Settings → API* creates keys: one per program, for reading, for starting tasks or for changing files. The guide
  has an example for Home Assistant. (#34)
- `groovelint config` checks the configuration file. (#34)

### Changed
- `groovelint.toml` now contains the version of its format. Existing files stay valid. Names of settings, rules and
  fields of the API stay from now on; the guide says what you can rely on. (#34)
- Databases of all versions since 0.1 are part of the tests: they are brought up to date, and old changes can still be
  undone. (#34)

### Fixed
- Two requests for a backup at the same moment no longer make two. (#34)

## [0.7.2] - 2026-12-26

### Added
- *Tidy up → Quality* reads every file to the end and finds those that are cut off or damaged, lossless files that were made
  from MP3, high bitrates with little in them, low bitrates, and high sample rates without any use. Damaged files also appear
  under *Problems*. (#33)
- Duplicates use the results: a FLAC made from an MP3 no longer wins against a better file, and a damaged one never
  does. (#33, #32)

### Changed
- The search for BPM and key checks the quality on the way, and the other way round. (#33, #31)

## [0.7.1] - 2026-12-26

### Added
- *Tidy up → Duplicates* finds the same recording twice by its sound, on your server: in several formats, as a copy or as a
  whole album. The best file stays, by quality or by folders and file types of your choice. The same recording on several
  albums, and almost the same ones such as clean versions, have lists of their own where nothing is ticked. (#32)
- A trash: nothing is deleted at once. Files come back to their old place with one click, playlists name the file that stays
  meanwhile, and files are only deleted for good by hand or after a time that you set. (#32)

## [0.7.0] - 2026-12-26

### Added
- *Tidy up → BPM and key*: groovelint listens to your files, on your server, and finds the tempo with two digits after
  the point. A preview fills in what is missing. Range, digits and genre decide between half and double tempo, and the
  page compares the results with values that are already in the tags. (#31)
- The key is found at the same time and written as `Am`, `8A` or `1m`, with one button per DJ program for the usual way.
  Keys that are written in another way can be rewritten. Results that are not clear are marked. (#50)
- BPM and key as columns in the file browser, and as rules and order for smart playlists: 8A, Am and 1m are the same
  there, and the order goes around the wheel. (#31, #50)

### Changed
- The first scan after the update reads all tags once, to know BPM and key. (#31, #50)

## [0.6.4] - 2026-12-26

### Added
- *Help* at the top of every page opens the chapter of the guide for it, beside the page and also without the
  internet. The guide has new chapters about settings, login, backup and the database. (#30, #51)
- *Settings → Tdarr* leads through the setup step by step: with your own folders in the instructions, the plugin and all
  commands to copy, a check of the libraries in Tdarr, a first try, and what helps if something does not work. (#30)
- *Settings → Database* shows what takes up how much space. Once a day, previews that nobody has applied for 30 days and
  outdated answers from the internet are removed, and the space is given back. (#51)
- Data for undoing stays for ever, unless you choose an age or a size. Then groovelint shows before what goes, makes a
  backup first and removes nothing without one, keeps the last 7 days in any case, and leaves the entries in the list. (#51)

### Fixed
- The binaries for macOS of 0.6.2 and 0.6.3 are missing, because a test did not know the temporary folder there. (#29)

## [0.6.3] - 2026-12-26

### Added
- *Settings → Tdarr*: Tdarr can look for damaged files, which then appear under *Problems*, and convert WAV, AIFF,
  APE and WavPack to FLAC. groovelint keeps every original until it has compared the sound, sample by sample for WAV
  and AIFF, restores lost tags and covers, and leads playlists and cue sheets to the new files. If something is wrong,
  the original comes back or you decide. Both are optional. (#30)
- A plugin for Tdarr that converts without loss, in [docs/tdarr](docs/tdarr). (#30)

## [0.6.2] - 2026-12-26

### Added
- *Settings → Other programs*: after groovelint has changed, moved or restored files, Plex, Jellyfin, Emby, Navidrome
  (and others with the API of Subsonic), Lidarr, Music Assistant, Kodi, Lyrion Music Server and MPD look for changes,
  or a webhook gets the list. Many changes lead to one scan, and only changed folders are looked at where the
  program can do that. (#29)
- Lidarr and others can ask groovelint for a scan at an address with a key of its own. (#29)
- Folders in which nothing is moved, for music that Lidarr manages. groovelint asks Lidarr which ones that are. (#29)

## [0.6.1] - 2026-12-26

### Added
- *Settings → Notifications*: messages through your own Apprise server (Telegram, Signal, ntfy, mail and many more)
  or as JSON to a webhook, for example of Home Assistant. They say which new files have been sorted without asking,
  which ones in an inbox are unclear and why, and when a scan, an automatic change, an export or a backup has
  failed. Every target chooses its events, and what happens within a few minutes becomes one message. (#28)

### Fixed
- The page for backups now says that the settings in a backup include keys of services. (#28)

## [0.6.0] - 2026-12-26

### Added
- *Inbox*: new music that you put into a folder gets its tags and goes to its place without a hand. Every inbox
  has its own pattern for file names, genre, genre mapping, action group and template for places, and can take
  over tags of MusicBrainz where there is no doubt. Unclear files stay or go to a folder of their own, and are
  sorted as soon as their tags allow it. A preview shows what the rules would do, and every run can be undone.
  (#27)
- New, changed and deleted files are noticed within seconds instead of only by the scan every 6 hours. On network
  drives, which do not report changes, inboxes are looked at every 5 minutes (`GROOVELINT_INBOX_SECONDS`). Both
  can be switched off under *Settings → Features → Inbox*. (#27)

## [0.5.6] - 2026-12-26

### Added
- The web UI speaks German. It goes by the language of the browser; the menu under *Settings* switches. Other
  languages and your own words come from files next to the configuration, without a build, see
  [Translating](docs/TRANSLATING.md). (#60)
- Light and dark can be chosen, not only follow the system. (#61)
- *Activity* shows what runs in the background, what waits, what comes next and what has ended, with buttons to
  stop jobs or take them out of the queue. The menu shows how many there are. (#63)
- The documentation has a website with a search, in English and German:
  [gbomacfly.github.io/groovelint](https://gbomacfly.github.io/groovelint/). *Help* leads there. (#62)

### Changed
- The menu has groups: *Collection*, *Tidy up* and *Settings*. (#59)
- rclone 1.76.1 in the larger image, and newer versions of sha2, base64 and mimalloc. (#46)

### Fixed
- On a phone, the buttons beside a problem could make the page wider than the screen. (#46)

## [0.5.5] - 2026-12-26

After a review of the whole program: safety, bugs, speed and documentation.

### Security
- Without a password, groovelint now answers only to addresses, names without a dot and names of home
  networks such as `nas.local`. Before, a website could give its own name the address of your server and
  change files through your browser (DNS rebinding). **If you open it under a name of your own, such as
  `music.example.org`, set a password or `GROOVELINT_HOSTS`.** With a password, nothing changes. (#6)
- Many wrong passwords at once can no longer keep all pages waiting. (#6)
- If the configuration file holds keys for AcoustID, only its owner may read it. (#25)

### Added
- The menu shows where you are, and the README has pictures, all commands and all environment variables.
  The guide has new chapters about what goes to the internet and about reverse proxies. (#37)

### Changed
- Pages are packed on the way to the browser, long lists to about a tenth. That helps on the phone and over
  a VPN. (#46)

### Fixed
- Pages with a running search reloaded every five seconds and threw away what you had chosen. (#25)
- *Recognize by sound* offered to listen to files again and again that are too short or cannot be read. (#25)
- Looking up countries and refreshing could not be started again after an internal error. (#46)
- Comparing all albums got slower with each one, because it read all results every time. (#46)
- An incomplete album can no longer reach 100 %. (#24)

## [0.5.4] - 2026-12-26

### Added
- Matching can write names in your script or language, for example "Kino" instead of "Кино". Artists get the
  name that MusicBrainz knows for your language, titles those of a transliterated edition if there is one.
  Without this choice, everything stays as on the release. (#26)

### Changed
- Matching recognizes albums also if your tags have the names in another script than MusicBrainz, or
  another known name of the artist. (#26)

## [0.5.3] - 2026-12-25

### Added
- *Recognize by sound* finds out what a file without usable tags is, with a fingerprint and AcoustID. It is
  in the file browser and on the page of each folder. You choose the right hit for each file; title and
  artist are filled in after a preview. (#25)
- Matching uses the sound as well: albums without any tags can be recognized, and it is clear which file is
  which track. When comparing all albums, it can listen where the tags are not enough. (#25)
- It is off until you enter two free keys of AcoustID in the settings. Only fingerprints and lengths are
  sent, never the music itself, names or tags. (#25)

## [0.5.2] - 2026-12-25

### Added
- Matching recognizes incomplete albums, even if only 3 of 12 tracks are there. The numbers in the tags
  tell it that something is missing, so a single or an EP of the same name is not mistaken for the album.
  (#24)
- Such albums count as sure only if every file fits in title, length and place. The preview for all
  albums includes them, which can be switched off there. (#24)

### Changed
- An album whose tags name another number of tracks than the release is no longer taken over without
  somebody looking at it. (#24)
- If it is open which edition it is, additions such as "(Deluxe Edition)" are not written to the album
  title. (#24)

### Fixed
- Titles that differ only in a number, such as "Part 1" and "Part 2", were seen as nearly the same when
  matching. (#24)

## [0.5.1] - 2026-12-25

### Added
- *Matching* compares whole albums with MusicBrainz: titles, lengths, order, number of tracks, artist and
  year. Each hit has a score and the reasons for and against it, and a table shows which file is which
  track. (#23)
- *Not this album* and *Not this edition* are remembered, also after renaming the files. (#23)
- For each kind of tag, choose whether to take it from MusicBrainz, only fill gaps, or keep your own. As
  always, there is a preview first, and undo. (#23)
- All albums can be compared in the background. What leaves hardly any doubt becomes one preview; the rest
  is listed for you to decide. If several editions fit equally well, nothing is written that differs
  between them. (#23)
- If nothing is found, correct artist and title for the search, or paste an address of MusicBrainz. (#23)

### Fixed
- Numbers with leading zeros, such as "01", were refused for formats that keep only the number, such as
  FLAC and M4A. (#23)
- Fields named like the release ID of MusicBrainz could not be changed. (#23)

## [0.5.0] - 2026-12-25

### Added
- Find covers online at the Cover Art Archive, Deezer and iTunes, on the page *Change cover*. The best
  one is preselected if there is hardly any doubt. Also for single tracks. (#22)
- *Covers → Find covers online* looks for all albums without a cover in the background, on request also
  for those with a small one. It takes only covers beyond doubt and makes one preview of them. (#22)
- Each of the three services has its own switch, and all are off at first: artist and title are sent
  there. (#22)
- Information about artists, albums and genres shows from when it is, and *Refresh* gets it anew. The
  settings have *Refresh all now*, the number of days until it is renewed, and a refresh in the
  background, which is off at first. (#49)

### Changed
- Information from the internet stays stored until there is something newer. If it cannot be renewed, you
  see the old one instead of an error. (#49)
- *Change cover* below a file that belongs to no album is about this one track. (#22)

## [0.4.10] - 2026-12-25

### Added
- Albums and mixes in a single file with a cue sheet are recognised as whole albums: no complaints about a
  missing title or track number, and *Sort* puts them into the folder of the album. (#21)
- File and cue sheet stay together when sorting, exporting and undoing, and the sheet gets the new name
  of the file. (#21)
- The tracks of a cue sheet are shown with the album and in the file browser. The player can start each of
  them, and its buttons for the previous and next track go through them. (#21)
- New rule `cue-wrong` with a fix: the cue sheet still names, for example, the WAV file from which the FLAC
  file was made. (#21)
- Missing album, artist, genre and date can be filled in from the cue sheet. (#21)

### Changed
- Undoing the move of a single file also takes back its lyrics and its cue sheet. (#21)

## [0.4.9] - 2026-12-25

### Added
- *Sort new files*: after each scan, new files go to their places by the templates, together with covers
  and lyrics, as soon as they are complete. A late track joins its album. Files without the needed tags
  wait, and *Sort* says why. Off at first. (#16)
- If files belong elsewhere after a change of their tags, a button on the page of the change shows where.
  *Move files when their tags change* does it without asking. Off at first. (#16)

### Changed
- Sorting a single folder also works if the rest of an album is in the right place already. (#16)

### Fixed
- The guide said that XSPF playlists do not get the new paths; they do since 0.4.6. (#17)

## [0.4.8] - 2026-12-25

### Added
- Exports for DJ software: a copy keeps its place and name for good, even if you sort or rename the
  library, so that Traktor does not lose its files. On in the preset *DJ software*; for exports you
  have already, switch it on under *Edit*. (#20)
- If another program has written into a copy, such as cue points, only the tags that have changed in
  the library are put into it. BPM, key and comment of the copy stay. (#20)
- The preview shows how much space is needed and free, and which copies are no longer part of the
  export. (#20)
- `groovelint export` runs exports on the command line, for example from a cron job or on a Mac, with
  `--dry-run` for a preview. (#20)

### Changed
- An export does not start if there is not enough space on the target. (#20)
- The list of copies on the target is saved less often, which is faster on USB sticks. (#20)
- The database can recognise moved files. Older versions cannot open it afterwards; a backup from
  before can be restored. (#20)

## [0.4.7] - 2026-12-25

### Added
- *Smart playlists*, so far called automatic playlists: a page of its own that shows what fits while you
  change the rules, with a player. (#53)
- More rules: days in the library, and several values such as `Techno; House` in one rule. (#53)
- Random order, new every day. Limits for minutes, MB and tracks per artist. (#53)
- Export smart playlists right away as M3U8, M3U, PLS, XSPF, CSV, JSON or web page, or copy their files
  to another drive. This also works if groovelint may not change your music folder. (#53)
- Pages of artists, albums and genres lead to a smart playlist for them. (#53)
- The file browser can show and sort by when a file was added. (#53)

### Changed
- The database remembers when a file was added. For files that are there already, it takes the time of
  the file. Older versions cannot open the database afterwards; a backup from before can be
  restored. (#53)
- Smart playlists need no file in the music folder any more. (#53)

## [0.4.6] - 2026-12-24

### Added
- Listen to files in the browser: in the file browser, the library, playlists and next to problems. The
  player stays at the bottom while you work, with buttons for 10 seconds back and 10 and 30 seconds
  ahead. Keys: `P`, `.` and `,`. (#52)
- *Playlists*: shows all M3U, M3U8, PLS and XSPF files with what is missing in them. Change the order,
  remove entries, save in another format. New ones and more files come from the file browser. (#17)
- Repairs playlists: finds files that have been moved or renamed, also in lists of other computers. (#17)
- Automatic playlists that fill themselves by rules, after every scan and every change. (#17)
- *Export*: lists of tracks or albums as CSV, web page, JSON or M3U8, for everything or by playlist,
  genre, artist, album, year, folder or search. (#18)
- *Export*: copies of files for DJ software, USB sticks and car radios, with their own folders and
  names, smaller covers, another ID3 version and playlists. Only what has changed is copied again. (#19)
- Listen, Playlists and Export can be switched off like all other features. (#17, #18, #19)

### Changed
- When files are sorted, XSPF playlists get the new paths, too. (#17)

## [0.4.5] - 2026-12-24

This version changes the database: an older version can no longer open it. Make a backup before the
update if you may want to go back. The first scan reads all files again.

### Added
- *ID3 version*: converts tags between ID3v2.3 and ID3v2.4, for single files, many at once, and in
  action groups, with preview and undo. Also reads and converts ID3v2.2. Covers, cue points and beat
  grids stay as they are. (#41)
- *More fields* in the file browser: change, add and remove any field, such as `ENERGY`, `ISRC` or
  `COPYRIGHT`. All tools and action groups can use them, there as `other:ENERGY`. (#10)
- Several artists, album artists, composers and remixers per file, separated by a semicolon like
  genres. Also several values in M4A files. (#10)
- WAV, AIFF, AAC, APE, Musepack and WavPack files can be changed, covers included. The short texts of
  WAV and AIFF files follow where they said the same. (#12)
- DSF and DFF files are scanned and can be changed. (#12)
- MP3 files with only an APE tag can be changed. The new ID3v2 tag takes over what it contains. (#12)

### Changed
- If a file has neither the usual tag nor ID3v2, an APE tag now counts before the shorter ID3v1. (#12)
- Unsynchronised ID3v2 tags can be changed. (#41)

### Fixed
- Tools for artists refused files with several artists, because they only knew the first one. (#10)
- Covers in APE tags were not found. (#12)

## [0.4.4] - 2026-12-24

### Added
- *Library* shows the flag of the country an artist is from. A click on it lists all artists and albums
  from there. (#49)
- *Library → Countries* lists all countries. Where artists come from is known once their page has been
  opened; a button looks up all the others in the background. (#49)

### Changed
- The homepage is the first link of an artist. (#49)
- The list of artists also has those who only appear on compilations. (#49)
- *Switch on* takes the language of the texts from the browser. (#49)

### Fixed
- The text of artists without an article in English or the chosen language was missing. Now
  groovelint takes one in another language, and says which. (#49)
- Pictures from Wikipedia were missing, because they come from another server by now. (#49)
- If Wikipedia does not answer, the page says so and asks again the next day. (#49)

## [0.4.3] - 2026-12-24

### Added
- *Library*: a page for every artist, album and genre with what you have of it: albums with covers,
  tracks, genres, years and problems, with links to the file browser. (#49)
- If you switch it on, these pages also show what MusicBrainz and Wikipedia know: a short text and a
  picture, dates, origin, members, label, track list, links, and the discography with the albums you
  do not have in grey. If several artists have the same name, groovelint compares their albums with
  yours or asks. Your choice is remembered. (#49)
- Settings for the language of the texts and for a MusicBrainz mirror of your own. (#49)

## [0.4.2] - 2026-12-24

### Added
- The genre mapping can be edited in the web UI: *Genres*, *Edit the mapping*. Add, change and remove
  entries, edit everything as text, or let groovelint fill in similar spellings. Also for genres that
  are not in your files yet, with a preview for those that are. (#47)
- The file browser shows covers: small ones for files, folders and albums, a large one for the selected
  file with a link to change it. Without an embedded picture, it is the cover of the folder. The small
  ones can be hidden under *Columns*. (#48)

## [0.4.1] - 2026-12-23

### Added
- “Fix” for more problems, for one album or everywhere at once, with preview and undo. It takes only
  what the album or the file names say for sure (#11):
  - missing tags: album artist, album, date and genre from the other tracks; title, artist and track
    number from the file name
  - different spellings of album title and album artist: the most frequent one for all
  - missing disc numbers and double track numbers
  - genres you have merged before
- New rule `tag-case` for albums with titles in CAPITALS or all in lower case. Off until you switch it
  on in the settings. (#11)

### Changed
- Sorting takes the disc number from folders such as `CD 2` if the tag is missing. (#14)
- “Fix” respects exceptions and rules that are switched off. (#11)

## [0.4.0] - 2026-12-23

### Added
- *Sort* moves files into folders built from their tags, with a template each for albums, albums
  with several discs, compilations and single tracks, with preview and undo. An album moves as a
  whole or not at all, nothing is overwritten, and files that have to stay come with the reason. (#14)
- Covers, lyrics, booklets and cue sheets come along; empty folders are removed. M3U, M3U8 and PLS
  playlists and cue sheets in the music folder get the new paths. (#14)
- Templates to start with: genre first, artist first (Jellyfin, Navidrome, Kodi), Plex and Lidarr. (#15)
- New rule `path-wrong` for files that are not where the templates put them, with a button to sort
  just that album. Off until you switch it on under *Sort*. (#16)
- Exceptions for a folder follow when its music moves. (#14)

### Changed
- Undoing finds files that have been moved since. (#14)
- The list of changes is easier to read on phones.
- The database gets a new version. After the update, older versions of groovelint can no
  longer open it.

## [0.3.11] - 2026-12-23

### Added
- *Changes* has pages. Until now, only the last 200 could be seen and undone there. (#46)

### Changed
- The database gets a new version. After the update, older versions of groovelint can no
  longer open it.

### Fixed
- A single file name that is no valid UTF-8 broke the search in the file browser. (#42)
- Search and replace, numbering and other actions were refused for files with several artists,
  or with the track total under two names. (#43)
- FLAC, Opus and Ogg files: undoing now restores the exact entries, also a second name for the
  same field such as `YEAR` or `TOTALTRACKS`. Changing the title no longer splits a track number
  such as `03/12` into two entries. (#44)
- The “Fix” button of an album also changed the albums in its subfolders, and for loose tracks
  in the music folder itself the whole library. It did nothing for folders with a space at the
  end. (#45)
- MP3 files: the year `0000` in ID3v1 made changes fail if ID3v1 is synchronised, and the track
  total could not be set if the track number ends with a zero byte. (#46)
- “The last backup failed” stayed for ever after the broken target had been removed. (#46)
- Backups that were cut off left a copy of the database behind. (#46)
- File browser: a slow answer could replace a newer one or swallow typed letters. (#46)

## [0.3.10] - 2026-12-23

### Added
- Setup wizard on the first start: music, changing files, features, rules, backup and login.
  It can be opened again under *Settings → Setup*, at any step. (#13)
- Features can be switched off one by one: file browser, genres, file names, covers, one-click
  fixes, actions and backup. What is off disappears from the menu and does not work by its
  address either. (#13)

## [0.3.9] - 2026-12-23

### Fixed
- File names, covers, backup and login stayed narrow on wide monitors. Now all pages use the
  space, and from about 2200 pixels on text and buttons are a little larger. (#38)

## [0.3.8] - 2026-12-23

### Added
- Bring ID3v1 and ID3v2 together: v2 to v1, v1 to v2, both ways, or remove ID3v1. With every
  change or by hand. (#7)
- Search and replace in tags, also with regular expressions; upper and lower case; clean up;
  build a field from others. (#8)
- Action groups: several steps under one name, with one preview and one undo. (#9)
- One-click fixes for needless spaces and HTML codes. (#11)
- User guide in English and German, linked as “Help” in the menu. (#37)
- The log shows at the start: version, database with size, music folders, scan interval, backup
  and login. (#39)

### Changed
- On wide monitors, lists, settings and actions use the space. (#38)
- `compose.yaml` is now called `docker-compose.yaml`. An existing installation needs no change;
  do not keep both files in one folder, Docker prefers `compose.yaml`.
- The database gets a new version. After the update, older versions of groovelint can no
  longer open it.

### Fixed
- MP3 files with a comment of another program, such as `iTunNORM` from iTunes, were refused when
  their comment was changed. Such comments are now listed under “Other data”. (#40)
- The year 0000 and empty tags count as missing. (#40)

## [0.3.7] - 2026-12-23

### Added
- Backup of the database with the whole undo history, old covers, exceptions and settings:
  every night, checked after writing, with rotation by days, weeks and months. In the
  container it starts as soon as a folder is mounted as `/backup`. (#5)
- External targets with rclone: SFTP and S3 from the web UI, everything else rclone can do.
  Needs the new image with `-rclone` at the end of the tag.
- Commands `groovelint backup` and `groovelint restore`.
- Optional login with a password, set in the web UI or from outside. (#6)

### Changed
- `compose.yaml` mounts `./backup` and sets the time zone.

## [0.3.6] - 2026-12-23

### Added
- File browser: folders, genres, artists, albums and years on the left, files in the
  middle, tags on the right. Select with Shift and Ctrl or ⌘, or only with the keyboard. (#4)
- Edit tags of one or many files, with suggestions from the rest of the library. Saving
  can be undone at once.
- New fields: date, disc, totals, composer, remixer, label, grouping, BPM, key, comment.
- Number tracks, copy one field to another, tags from the file name for chosen files.
- Files whose names do not fit can be clicked and edited.
- SECURITY.md: how to report problems and what to know when running it.

## [0.3.5] - 2026-12-23

### Added
- Covers: take one from the album, from another album or upload it, and use it for the
  cover file and any tracks. With preview, thumbnails and undo. (#3)
- For the whole library or a folder: embed cover files into tracks without a picture, and
  save embedded covers as files.
- Pictures in tags are made smaller if they are larger than the chosen size; WebP becomes
  JPEG there. Cover files keep the original.

### Changed
- The database gets a new version. After the update, older versions of groovelint can no
  longer open it.

### Fixed
- FLAC files with a damaged picture are refused; before, any change would have dropped it.

## [0.3.4] - 2026-12-23

### Added
- File names that do not fit are listed, on the page “File names” and instead of a preview.
- The pattern `<artist>/<title>`, for folders named after the artist.

## [0.3.3] - 2026-12-23

### Fixed
- While files are being changed, the page shows the progress, or that it waits for a scan.
  Before, it looked as if nothing happened.
- No new preview while files are still being changed: it listed only those not done yet.
- After a database error, the file in progress can be changed or undone without a restart.
- After an update, the browser no longer uses the old script and style for up to an hour.

## [0.3.2] - 2026-12-23

### Added
- The web UI shows the version, with a link to its release notes.

### Fixed
- On phones, the menu no longer runs over the edge of the screen.

## [0.3.1] - 2026-12-23

### Added
- Tags from file names: artist, title, track number, album, album artist and genre, with
  automatic recognition, ready-made patterns or your own such as
  `<genre>/<artist>/<title> [<skip>]`. Fills gaps by default, with preview and undo. (#2)
- MP3 files without a tag get one. If there is only an old ID3v1 tag, its contents are
  taken over.
- Genres: a genre for tracks without one, and merging limited to one folder.

### Changed
- Old APE and ID3v1 tags only change where they have the same value as the main tag.

## [0.3.0] - 2026-12-23

The first version that can change files. This is off until you allow it in the settings.

### Added
- Merge genres: select several, enter the new one, look at the preview, apply. Works for
  MP3, FLAC, M4A, Opus and Ogg Vorbis. Merged genres are remembered and offered again
  when they come back with new files (`genre-merged`). (#1)
- Changes page with everything that was changed; undo for single files or a whole run.
- Every file is rewritten next to the original, compared with it, and only then replaces
  it in one step. If anything but the genre would change, the original stays.
- In MP3 files, all other data stays the same byte for byte, for example cue points and
  beat grids of Traktor and Serato. Old APE and ID3v1 tags get the new genre as well.
- Tracks with several genres are recognised.

### Changed
- The first scan after the update reads all files again, for tracks with several genres.

## [0.2.0] - 2026-12-23

### Added
- Web UI (`groovelint serve`): problems by rule, search, album pages with cover and all
  tags, live scan progress, settings. Scans at the start and every 6 hours.
- Docker image for amd64 and arm64: `ghcr.io/gbomacfly/groovelint`, with `compose.yaml`.
- Configuration file `groovelint.toml`: switch rules off, required tags, limits, allowed
  genres, and exceptions by folder, artist and rule. The web UI edits the same file.
- New checks: `cover-small` (below 300 pixels), `genre-unknown` (if you set a list of
  genres), `filename-hidden` (invisible characters in names, for example from a Mac).
- `/api/report` returns the same JSON as `check --json`.

### Changed
- Invisible characters in names are shown as `<U+F022>` instead of vanishing.
- The first scan after the update reads all files again, for the cover sizes.

## [0.1.2] - 2026-12-22

Fewer false alarms, after a first run on a real collection with many single tracks.

### Changed
- `track-missing` only if at least half of the album is there: single tracks picked from
  a compilation are no longer reported.
- Missing album artist only if the tracks have different artists; missing track number
  only if there is more than one track.
- Single tracks without a common album are grouped as "loose tracks" and are not checked
  like an album.
- Missing tags are combined into one line, and file names are only listed where they help.

### Added
- `disc-missing`: some tracks of a set have no disc number. Replaces the misleading
  gaps and duplicates that follow from it.
- `check --json`: `files` per album, and the kind `loose`.

## [0.1.1] - 2026-12-22

### Fixed
- The static Linux binaries scanned about five times slower than a normal build, because
  the memory allocator of musl blocks parallel threads. They now use mimalloc.

## [0.1.0] - 2026-12-22

First usable version: command line only, strictly read-only.

### Added
- `groovelint scan`: reads tags in parallel into a SQLite database; later scans only read
  new and changed files. Several music folders are supported.
- `groovelint check`: finds unreadable files, missing or inconsistent tags, stray spaces,
  HTML code in tags, missing and duplicate tracks and missing covers. `--json` for
  scripts; exit code 1 if there are problems.
- Albums are grouped by folder, including disc folders (`CD 01`) and compilations.
- An empty or unreadable music folder (missing mount) never clears the database.
- `groovelint libraries` and `groovelint forget`.
