<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
    <img src="docs/images/logo-light.svg" alt="groovelint" width="420">
  </picture>
</p>

**Your music library, in order.** Check, tag, sort and complete it, and take it to your players and DJ software.

[![CI](https://github.com/gbomacfly/groovelint/actions/workflows/ci.yml/badge.svg)](https://github.com/gbomacfly/groovelint/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/gbomacfly/groovelint)](https://github.com/gbomacfly/groovelint/releases)
[![crates.io](https://img.shields.io/crates/v/groovelint.svg)](https://crates.io/crates/groovelint)
[![Docker](https://img.shields.io/badge/ghcr.io-groovelint-blue.svg?logo=docker&logoColor=white)](https://github.com/gbomacfly/groovelint/pkgs/container/groovelint)
[![Docker Hub](https://img.shields.io/badge/Docker%20Hub-gbomacfly%2Fgroovelint-blue.svg?logo=docker&logoColor=white)](https://hub.docker.com/r/gbomacfly/groovelint)
[![Guide](https://img.shields.io/badge/guide-online-0b6b5d)](https://gbomacfly.github.io/groovelint/)
[![Rust](https://img.shields.io/badge/made%20with-Rust-b7410e?logo=rust)](Cargo.toml)
[![Languages](https://img.shields.io/badge/languages-English%20%7C%20Deutsch-555)](docs/TRANSLATING.md)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

**English** · [Deutsch](README.de.md)

groovelint is a self-hosted web app that looks after a music collection. It finds what is wrong, fixes it after a preview,
fills in what is missing, puts new music in its place and keeps your players informed. It began as a linter,
hence the name.

<p align="center">
  <img src="docs/images/demo.gif" alt="A few seconds of groovelint: a problem is fixed after a preview, a file is renamed, the search finds an album" width="960">
</p>

| | |
|---|---|
| **Check** | 17 rules for tags, covers, numbering, spelling, damaged files and more; each can be switched off or ignored for a folder |
| **Fix** | one click for many problems, tag editor for thousands of files, genres, covers, renaming, search and replace |
| **Complete** | compare with MusicBrainz, recognize by sound, covers online, BPM and key |
| **Tidy up** | sort into folders by your template, find duplicates by their sound, unmask fake lossless files |
| **Automate** | inbox for new music, action groups, backups, notifications, API |
| **Ask** | connect Claude or another assistant through [MCP](docs/GUIDE.md#mcp): it looks, prepares changes, and you decide |
| **Use** | search, statistics, pages for artists and albums, player, playlists that fill themselves, copies for USB sticks and DJ drives |
| **DJs** | keeps cue points and beat grids of Traktor and Serato, sets load markers for Traktor, explains the fields of other programs |
| **Connect** | Plex, Jellyfin, Emby, Navidrome, Lidarr, Music Assistant, Kodi, Lyrion, MPD, Prowlarr, Tdarr, Home Assistant |

## Why groovelint

- **Nothing gets lost.** Every change can be undone, also weeks later, and tools for many files show a preview first. The new file is built beside the old one,
  compared with it, and takes its place in one step. A power failure in the middle leaves a whole file.
- **It leaves alone what it does not know.** In MP3 files, everything but the changed field stays the same byte for byte.
- **Fast.** 50,000 tracks are read in seconds, and read again in less than one, see [Benchmarks](#benchmarks).
- **Private.** Read-only until you allow changes, nothing goes to the internet until you switch it on, no account, no tracking.
- **Small.** One program with everything in it, no other services, no database server. The standard image holds only that.
- **You need not search.** Every page has its chapter of the guide, in English and German, also offline.
- **Only what you want.** Every feature can be switched off, a wizard asks at the first start.
- **All common formats, for reading and writing:** MP3, FLAC, M4A, Ogg Vorbis, Opus, WAV, AIFF, AAC, APE, Musepack, WavPack,
  DSF and DFF.

> [!NOTE]
> The idea comes from [bliss](https://www.blisshq.com/); groovelint is an independent project and shares no code with it.
> What comes next: [Roadmap](docs/ROADMAP.md) and [milestones](https://github.com/gbomacfly/groovelint/milestones).

<details>
<summary>More pictures</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/problems-dark.png">
  <img src="docs/images/problems-light.png" alt="List of albums with problems such as missing covers, gaps in the track numbers and different spellings">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/files-dark.png">
  <img src="docs/images/files-light.png" alt="File browser with a list of tracks, the cover and fields for the tags">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/matching-dark.png">
  <img src="docs/images/matching-light.png" alt="Comparison of an album with MusicBrainz, with a score and the reasons">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/album-dark.png">
  <img src="docs/images/album-light.png" alt="Page of an album with its cover, a problem with a button to fix it, and all tracks">
</picture>

</details>

> [!WARNING]
> **Fully "vibe-coded".** All code, tests and this README were written by an AI
> (Claude, Anthropic). **No human has reviewed the code line by line.** Use at your own
> risk, see [LICENSE](LICENSE).

## Installation

**Docker Compose** (amd64 and arm64):

```sh
mkdir -p groovelint/config groovelint/backup && cd groovelint
curl -fsSLO https://raw.githubusercontent.com/gbomacfly/groovelint/main/docker-compose.yaml
vim docker-compose.yaml   # set your music folder
docker compose up -d
```

Then open `http://<host>:3230`. The user in `docker-compose.yaml` (1000:1000) must be able to
write to `config` and `backup` and to read the music, which is mounted read-only.
To let groovelint change files, see [Changing files](#changing-files).

The same images are on [Docker Hub](https://hub.docker.com/r/gbomacfly/groovelint): `gbomacfly/groovelint`.

> [!IMPORTANT]
> Without a password, everybody in your network can use groovelint. Set one under
> *Settings → Login*.

**Proxmox VE, Unraid, TrueNAS, Portainer:** a script, a template and instructions are in the
[guide](docs/GUIDE.md#proxmox-unraid-and-truenas).

**Home Assistant:** there is an [app](docs/GUIDE.md#home-assistant) that runs groovelint in it, and an
[integration](https://github.com/gbomacfly/ha-groovelint) that shows its numbers as entities.

**Without Docker:**

| | |
|---|---|
| Mac | `brew install gbomacfly/tap/groovelint` |
| Debian, Ubuntu, Proxmox container | `apt install groovelint` from the [package source](https://github.com/gbomacfly/apt), see below |
| With Rust | `cargo binstall groovelint` gets the finished program, `cargo install --locked groovelint` compiles it (needs a C compiler) |
| Anything else | programs for Linux and macOS from the [releases](https://github.com/gbomacfly/groovelint/releases) |

Then `groovelint serve ~/Music` starts it, and `http://127.0.0.1:3230` opens it. On Debian and
Ubuntu, a systemd service comes along, and updates with `apt upgrade`. The package source is the same as for
[WatchYourLAN](https://github.com/gbomacfly/WatchYourLAN) and [rbtop](https://github.com/gbomacfly/rbtop): if you have it already, start with `apt update`.

```sh
sudo install -d -m 755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/gbomacfly.asc https://gbomacfly.github.io/apt/gbomacfly.asc
sudo curl -fsSLo /etc/apt/sources.list.d/gbomacfly.sources https://gbomacfly.github.io/apt/gbomacfly.sources
sudo apt update && sudo apt install groovelint
sudo vim /etc/default/groovelint   # your music folder, and who may open the web UI
sudo systemctl enable --now groovelint
```

It runs as the user `groovelint`, who must be able to read your music, and to write it if groovelint is to change files. To
run it as somebody else, `sudo systemctl edit groovelint` and enter `[Service]` and `User=name`. The database is in
`/var/lib/groovelint` and stays when you remove the package. Without the package source, install the
`.deb` from the [releases](https://github.com/gbomacfly/groovelint/releases), also for each update.

## Compared with others

Each of these is good at something else, and most of them get along with groovelint.

| | groovelint | [Picard](https://picard-docs.musicbrainz.org/en/about_picard/introduction.html) | [beets](https://beets.readthedocs.io/en/stable/plugins/index.html) | [Mp3tag](https://www.mp3tag.de/en/) | [Lidarr](https://lidarr.audio/) | [bliss](https://www.blisshq.com/) |
|---|---|---|---|---|---|---|
| Web interface | yes | – | plugin, experimental | – | yes | yes |
| Checks the whole collection by rules | yes | – | in part, by plugins | – | – | yes |
| Tags from MusicBrainz | yes | yes | yes | yes | – | – |
| Recognizes music by its sound | yes | yes | plugin | – | – | – |
| Covers from the internet | yes | yes | plugin | yes | – | yes |
| Names files by a pattern | yes | yes | yes | yes | yes | yes |
| Finds duplicates | by sound | no | plugin | – | – | – |
| Tells players about changes | yes | – | plugins | – | – | – |
| Gets new music | on a click, with [Prowlarr](docs/GUIDE.md#prowlarr) | – | – | – | yes, also by itself | – |

"–" means that the linked page does not mention it, as of 27 December 2026. Is something wrong or out of date? [Tell us](https://github.com/gbomacfly/groovelint/issues/new/choose).

In short: **Picard** if you want to pick the exact release for every album by hand. **beets** if you live on the command line and
like to build your own. **Mp3tag** for quick work on a few files on your desktop. **Lidarr** if new albums should
arrive by themselves; groovelint can [work beside it](docs/GUIDE.md#lidarr). **groovelint** if you have a large collection on a server and want it to
stay in order.

## Benchmarks

50,012 tracks in 4,119 albums, on two cores of a rented server (Xeon, 2.1 GHz):

| | |
|---|---|
| First scan, all tags and covers | 1.6 s |
| Scan again, nothing changed | 0.3 s |
| Check all rules | 0.3 s |
| Page with all problems | 1 ms |
| File browser, grouped by genre | 17 ms |
| Search in everything | 0.14 s |
| Memory of the server after all of this | 80 MB |
| Database | 13 MB |

These are synthetic files with little sound in them, already in the cache of the system, so this is what groovelint itself
needs. With real music, the first scan mostly waits for the drive. Try it yourself: `bench/scan.sh 50000`.

## Usage

The web UI is explained in the **[user guide](https://gbomacfly.github.io/groovelint/)**, also
[on GitHub](docs/GUIDE.md). On the command line:

```sh
groovelint serve /path/to/music          # web UI on http://127.0.0.1:3230
groovelint scan /path/to/music           # only read new and changed files
groovelint check /path/to/music          # scan and list all problems
groovelint check                         # again, reads only what has changed
groovelint check --json > report.json
groovelint check --no-scan | less        # result of the last scan
groovelint libraries                     # known music folders
groovelint forget /path/to/music         # remove one from the database
groovelint export "USB stick" --dry-run  # see the guide
groovelint config                        # check the configuration file for mistakes
groovelint backup                        # now; "restore FILE" puts one back
groovelint mcp --url http://<host>:3230  # connects an assistant on this computer
```

Exit codes: `0` no problems, `1` problems found, `2` error. The database is
`~/.local/share/groovelint/groovelint.db`; change it with `--db` or `GROOVELINT_DB`.

| Check | Finds |
|---|---|
| `unreadable` | damaged files whose tags cannot be read |
| `damaged` | damaged or cut off files, found by the page *Quality* or by Tdarr |
| `tag-missing` | no title, artist, album, date or genre; no album artist if there are several artists; no track number if there are several tracks |
| `tag-inconsistent` | different album titles or album artists within an album |
| `tag-case` | most titles of an album in CAPITALS or all in lower case (off until you switch it on) |
| `whitespace` | spaces at the start or end of tags |
| `html-entity` | HTML code such as `&amp;` in tags |
| `disc-missing` | only some tracks of a set have a disc number |
| `track-missing` | gaps in the numbering, or fewer tracks than the tags say, if at least half of the album is there |
| `track-duplicate` | the same track number twice |
| `cover-small` | the best cover is smaller than 300 pixels |
| `genre-merged` | genres you have merged before that are back |
| `genre-unknown` | genres that are not in your list (off until you set one) |
| `filename-hidden` | invisible characters in file or folder names |
| `cue-wrong` | the cue sheet of an album in one file names another file, such as the WAV file it was made from |
| `path-wrong` | files that are not where your path template puts them (off until you switch it on under *Sort*) |
| `cover-missing` | neither a cover file (`cover`, `folder`, `front`, `album`) nor embedded art |

An album is a folder; disc folders such as `CD 01` belong to the album above them.
Single tracks without a common album count as loose tracks.

## Changing files

Off by default. To switch it on, remove `:ro` from the music folder in `docker-compose.yaml`,
make sure the user may write there, and tick the folder under *Settings → Rules and files*.
Leave it off for folders whose tags another program manages, such as Lidarr.

- Nothing changes without a preview, unless you set up an *Inbox* or automatic sorting. *Changes* lists everything and can undo it.
- The new file is built next to the original, compared with it, and only then takes its
  place in one step. If anything but the wanted field would change, the original stays.
- In MP3 files, everything else stays the same byte for byte, including the data of
  Traktor and Serato.
- All formats can be changed: MP3, FLAC, M4A, Ogg Vorbis, Opus, WAV, AIFF, AAC, APE, Musepack,
  WavPack, DSF and DFF.
- Refused with a reason: files with hard links, damaged files, and files that were changed in
  the meantime. ID3v2.2 has to be converted first, which *ID3 version* does.

It is still a young program: have a backup.

**Genres** merges several genres into one and remembers it for new files. **File names**
fills in missing tags from names such as `Avoure - Aura.mp3`; patterns can include folders:
`<genre>/<artist>/<album>/<track> - <title>`. `<skip>` stands for text to leave out.

**Library** has a page for every artist, album and genre with what you have of it. If you switch it on,
it also shows what MusicBrainz and Wikipedia know. See the [guide](docs/GUIDE.md#library).

**Files** is a file browser with a tag editor: choose files with the mouse or the keyboard,
edit their tags on the right, undo with one click. Tools for many files at once: search and replace,
upper and lower case, clean up, copy and build fields, number tracks, rename files after their tags. A player lets you listen to them.

**Actions** are several of these steps under one name, with one preview and one undo.

**ID3v1 and ID3v2** can be brought together with every change or by hand, in either direction.

**Sort** moves files into folders built from their tags, with templates for albums, several discs,
compilations and single tracks. Covers, lyrics and booklets come along, playlists and cue sheets get
the new paths. See the [guide](docs/GUIDE.md#sorting-files).

**Search** at the top of every page (key `/`) finds artists, albums, tracks, genres, playlists, settings and help.

**Inbox** is the consume folder for new music, also on another drive: what lands in a folder gets its tags from the file name, your genres and, if you
like, MusicBrainz, and goes to its place. Unclear files wait for you. See the [guide](docs/GUIDE.md#inbox).

**Notifications** tell you through Apprise (Telegram, Signal, ntfy, mail and many more) or a webhook what has been
sorted, what is unclear and what has failed. See the [guide](docs/GUIDE.md#notifications).

**Other programs** are told after changes, so that Plex, Jellyfin, Emby, Navidrome, Lidarr, Music Assistant, Kodi,
Lyrion and MPD look at the files again. Lidarr can also report new music, and files that it manages stay where they
are. See the [guide](docs/GUIDE.md#other-programs).

**Tdarr** looks for damaged files and converts WAV, AIFF and others to FLAC. groovelint keeps the originals until it
has compared the sound sample by sample, and restores lost tags and covers. See the [guide](docs/GUIDE.md#tdarr).

**Database** shows what takes up space and tidies up once a day, without giving up anything that can be undone, unless
you want that. See the [guide](docs/GUIDE.md#database).

**Help** at the top of every page opens the chapter of the guide for it, also without the internet.

**Playlists** shows, changes and repairs M3U, M3U8, PLS and XSPF files, and has smart playlists that
fill themselves by rules. **Export** makes lists as CSV, web page or JSON, and keeps copies for DJ software,
USB sticks and car radios up to date. Copies for DJ software keep their place and cue points. See the [guide](docs/GUIDE.md#playlists).

**Matching** compares whole albums with MusicBrainz, shows the reasons, and takes over what you choose.
**Recognize by sound** does it for files without tags. See the [guide](docs/GUIDE.md#matching).

**Covers** finds covers online, copies a cover from the same or another album, or takes an uploaded picture, for
the cover file and the tags. Old covers stay in the database for undoing, so it grows with
every changed cover.

## Backup

If a folder is mounted as `/backup`, as in `docker-compose.yaml`, groovelint saves the database with
the whole undo history, old covers, exceptions and settings every night. It keeps the last 7
days, 4 weeks and 6 months. Time, number and targets are under *Settings → Backup*.

**External targets** such as SFTP, S3, WebDAV, SMB or Google Drive work with
[rclone](https://rclone.org), which is only in the image `ghcr.io/gbomacfly/groovelint:latest-rclone`.
SFTP and S3 can be set up in the web UI, everything else once with
`docker exec -it groovelint rclone config`. Servers that only know SCP mostly offer SFTP as well.

```sh
docker exec groovelint /groovelint backup      # now, for example from your own cron job
docker compose stop                            # to restore, stop it first
docker compose run --rm groovelint restore /backup/groovelint-20261223T023000Z.tar.gz
docker compose up -d
```

Restoring keeps the present files under another name. With rclone, a file can also be fetched
directly: `restore target:folder/file`. The backup contains neither your music nor passwords
nor the access data of external targets (`rclone.conf`). Keys for AcoustID are in it, as they belong to
the settings.

## Login

Optional, under *Settings → Login*: one password, or a service with OpenID Connect such as
[Authentik, Authelia or Keycloak](docs/GUIDE.md#login-with-openid-connect). The password can also come from outside: set
`GROOVELINT_PASSWORD_FILE` or `GROOVELINT_PASSWORD`. If you forget it, delete `login.json` next
to the database and restart.

## API

Scripts and other programs, such as Home Assistant, get results and start tasks under `/api/v1/`. Keys with rights are
under *Settings → API*, examples in the [guide](docs/GUIDE.md#api), and everything is described in
[docs/openapi.json](docs/openapi.json):

```sh
curl -H 'Authorization: Bearer KEY' http://<host>:3230/api/v1/summary
```

## Assistants (MCP)

Claude and other assistants can look at the library and prepare changes as a preview; applying them stays with you, unless you
want it otherwise. *Settings → MCP* creates a key and shows what to enter, details are in the [guide](docs/GUIDE.md#mcp):

```sh
claude mcp add --transport http groovelint http://<host>:3230/mcp --header "Authorization: Bearer KEY"
```

## Configuration

`groovelint.toml` next to the database (in the container: `/config`). Everything can also
be set in the web UI. All entries are optional; these are the defaults, plus examples for
exceptions. Profiles for exports are in there, too, as `[[export]]`:

```toml
version = 1                       # format of this file, groovelint takes care of it
disabled = []                     # rules to switch off, e.g. ["cover-small"]
required_tags = ["title", "artist", "album", "album artist", "date", "genre", "track number"]
always_album_artist = false       # true: even if all tracks have the same artist
min_album_percent = 50            # track-missing only if this much of the album is there
min_cover_pixels = 300
check_case = false                # true: rule tag-case
genres = []                       # allowed genres, empty = all

writable = []                     # music folders in which files may be changed
features_off = []                 # "library", "statistics", "files", "genres", "file_names", "matching", "covers", "nfo", "analysis", "duplicates", "quality", "sort", "listen", "playlists", "export", "fixes", "actions", "inbox", "backup", "api", "mcp"
id3v1 = "off"                     # with every change: "to_v1", "to_v2", "both" or "remove"

[online]                          # information from the internet
enabled = false                   # true: ask MusicBrainz and Wikipedia
language = "en"                   # of the texts
musicbrainz = "https://musicbrainz.org"   # or a mirror of your own
refresh_days = 30                 # ask again after this time; 0: only by hand
refresh = false                   # true: also in the background
covers = []                       # who is asked for covers: "musicbrainz", "deezer", "itunes"
acoustid_key = ""                 # to recognize music by its sound: key of the program,
acoustid_user = ""                # and your own, both free from acoustid.org

[matching]                        # what is taken from MusicBrainz when matching
replace = ["title", "artist", "album", "album_artist", "numbers", "date", "ids"]   # replaces your tags
fill = ["label"]                  # only where there is nothing
first_date = false                # true: date of the first edition
names = "as_released"             # or "my_script" (Kino, not Кино) or "my_language"; see [online] language

[sort]                            # what is in [ ] vanishes if its field is empty
album = "<genre>/<album artist>/<album>[ (<year>)]/<track> - <title>"
multidisc = "<genre>/<album artist>/<album>[ (<year>)]/CD <disc>/<track> - <title>"
compilation = "<genre>/Various Artists/<album>[ (<year>)]/[<disc>-]<track> - <artist> - <title>"
single = "<genre>/<artist>/<artist> - <title>"
album_from_percent = 50           # less of an album than this: single tracks
check = false                     # true: rule path-wrong
new_files = false                 # true: sort new files after each scan
after_changes = false             # true: move files when their tags change

[playlists]
folder = "Playlists"              # for new ones, in the music folder
format = "m3u8"                   # "m3u8", "m3u", "pls", "xspf"

[[playlists.automatic]]           # a smart playlist; easier in the web UI
name = "New Techno"
sort = "added"
descending = true
limit = 100                       # 0: all, as for the next three
minutes = 0
megabytes = 0
per_artist = 2
random = false                    # true: another order every day
file = true                       # false: only for exports
rules = [{ field = "genre", is = "equal", value = "Techno; House" }, { field = "added", is = "at_most", value = "30" }]

[backup]
every = "day"                     # or "week" (on Sundays), "never"
time = "03:30"                    # in the time zone TZ
keep_days = 7
keep_weeks = 4
keep_months = 6
remotes = []                      # targets of rclone, e.g. ["nas:backup/groovelint"]
# folder = "/backup"              # instead of GROOVELINT_BACKUP

[genre_map]                       # old = new; can be edited under Genres
"Hip-Hop" = "Hip Hop"

[[action_group]]                  # filled under Actions
name = "Tidy up new music"
steps = [
  { do = "clean" },
  { do = "replace", find = "ft.", with = "feat.", whole_words = true },
  { do = "copy", from = "artist", to = "album_artist", only_empty = true },
]

[[inbox]]                         # easier in the web UI
folder = "Inbox/Techno"
quiet_minutes = 5
names = true                      # fill in tags from the file names
pattern = ""                      # empty: automatic
genre = "Techno"                  # for files without one
group = "Tidy up new music"
sound = false                     # recognize files without a name by their sound
musicbrainz = false
sort = "own"                      # or "genre", "artist", "plex", "lidarr", "stay"
unclear = "Inbox/_unclear"        # empty: they stay

[notify]                          # easier in the web UI
bundle_minutes = 5                # what happens in this time becomes one message
language = "en"
address = "http://192.168.1.10:3230" # of groovelint, for links; empty: none

[[notify.target]]
name = "phone"
kind = "apprise"                  # or "webhook"
url = "http://apprise:8000/notify/groovelint"
services = []                     # only if Apprise has none stored, such as "ntfy://ntfy.sh/topic"
events = ["sorted", "unclear", "problem", "backup_failed"]

[connect]                         # easier in the web UI
wait_seconds = 60                 # so long nothing may have changed before others are told
fixed = ["/music/Lidarr"]         # nothing is moved in these folders

[[connect.program]]
name = "Plex"
kind = "plex"                     # or jellyfin, emby, subsonic, lidarr,
                                  # music_assistant, lyrion, kodi, mpd, webhook
url = "http://plex:32400"
secret = "x"                      # token, API key or password; "user" where needed
folders = [{ here = "/music", there = "/data/music" }]

[prowlarr]                        # easier in the web UI
url = "http://prowlarr:9696"
key = "x"
page = ""                         # address for the browser, if it is another one
client = 0                        # ID of its download client; 0: Prowlarr decides
prefer = "any"                    # or "flac", "mp3"
max_mb = 2000                     # 0: no limit
categories = [3000]

[tdarr]                           # easier in the web UI
url = "http://tdarr:8265"
key = ""                          # only if Tdarr has a login
folders = [{ here = "/music", there = "/media/music" }]
check = ""                        # ID of its library that looks for damage; empty: off
check_new = true
convert = ""                      # ID of its library that converts; empty: off
formats = ["wav", "aiff", "aif"]  # or "ape", "wv"

[tidy]                            # easier in the web UI
automatic = true                  # once a day
preview_days = 30                 # previews that were not applied go after so many days; 0: never
undo_days = 0                     # after so many days, changes can no longer be undone; 0: always
undo_megabytes = 0                # the oldest go if data for undoing is larger; 0: no limit

[analysis]                        # easier in the web UI
bpm = true                        # what to look for
key = true
automatic = false                 # listen to new files after every scan
lowest_bpm = 88                   # from here up to twice of it
by_genre = true                   # drum and bass fast, hip hop slow, whatever the range says
decimals = true                   # 127.97 instead of 128
notation = "musical"              # Am; or "camelot": 8A, "open_key": 1m

[duplicates]                      # easier in the web UI
automatic = false                 # listen to new files after every scan
folders = []                      # files in these folders stay first
formats = []                      # these file types stay first, such as "aiff"; empty: the better sound
trash_days = 0                    # the trash deletes for good after so many days, at least 7; 0: never

[quality]                         # easier in the web UI
automatic = false                 # check new files after every scan
min_bitrate = 160                 # list MP3 files below that, others below two thirds of it; 0: none

[nfo]                             # easier in the web UI
albums = true                     # album.nfo
artists = true                    # artist.nfo
replace = false                   # true: also replace files that others have written
automatic = false                 # write and renew them after every scan

[look]
colors = "green"                  # green, blue, violet, orange, red, gray, contrast or own

[look.light]                      # only for own; everything else follows from these four
background = "#f5f7f6"
card = "#ffffff"
text = "#1a2423"
accent = "#0b6b5d"

[look.dark]
background = "#111817"
card = "#1a2322"
text = "#e4ebe9"
accent = "#5cc9b5"

[[ignore]]                        # everything below this folder
folder = "Techno/My Mixes"

[[ignore]]                        # one rule for one artist
artist = "The Hacker"
rule = "cover-missing"
```

### Environment variables

For `docker-compose.yaml`. On the command line, most of them are also options, see `groovelint serve --help`.

| Variable | Meaning | In the image |
|---|---|---|
| `GROOVELINT_HOSTS` | names under which it may be opened without a password, such as `music.example.org`; several with commas, see the [guide](docs/GUIDE.md#behind-a-reverse-proxy) | – |
| `GROOVELINT_PASSWORD`, `GROOVELINT_PASSWORD_FILE` | password for the login; then it cannot be changed in the web UI | – |
| `GROOVELINT_BASE_PATH` | path under which a reverse proxy offers it, such as `/groovelint` | – |
| `GROOVELINT_OIDC_CA_FILE` | certificates of your own authority, for the [login with OpenID Connect](docs/GUIDE.md#login-with-openid-connect) | – |
| `GROOVELINT_SCAN_HOURS` | hours between two scans, 0: only on request | `6` |
| `GROOVELINT_SETTLE_SECONDS` | how long a new file must be unchanged before it is sorted | `60` |
| `GROOVELINT_INBOX_SECONDS` | how often inboxes are looked at, for network drives that do not report changes; 0: never | `300` |
| `GROOVELINT_BACKUP` | folder for backups | `/backup` |
| `GROOVELINT_DB` | database; everything else lies next to it | `/config/groovelint.db` |
| `GROOVELINT_CONFIG` | configuration file | `/config/groovelint.toml` |
| `GROOVELINT_LISTEN` | address and port | `0.0.0.0:3230` |
| `TZ` | time zone for the backups | UTC |

### Language

The web UI speaks English and German; the menu under *Settings* switches. Other languages and your own words come
from files in the folder `locales` beside the configuration, see [Translating](docs/TRANSLATING.md). Translations
are welcome and need no Rust.

## Security

[SECURITY.md](SECURITY.md) says how to report problems and what to know when running it.
Set a password before others can reach groovelint, and do not expose it directly to the internet.

## Development

Help is welcome, also without programming: see [CONTRIBUTING.md](CONTRIBUTING.md). Questions and ideas have a place in the
[Discussions](https://github.com/gbomacfly/groovelint/discussions). [ACCESSIBILITY.md](ACCESSIBILITY.md) says how groovelint
works with keyboard and screen reader.

```sh
cargo test --workspace --release
bench/probe.sh 10000      # raw tag reading speed
bench/scan.sh 50000       # scan and check
bench/bliss.sh 10000      # bliss on the same library, needs Docker
```

Test library with known defects; `manifest.json` in it lists all of them:

```sh
cargo run --release -p groovelint-testlib -- generate /tmp/lib --tracks 1000
```

| Crate | Purpose |
|---|---|
| `groovelint` | the program |
| `groovelint-core` | scanner, database, albums, checks |
| `testlib` | test libraries and read benchmark |

Files with broken and rare tags are in [jamp3-testfiles](https://github.com/ffalt/jamp3-testfiles)
and [id3-test-files](https://github.com/miniBill/id3-test-files). This changes copies of them, takes
everything back and compares; refused files are fine, `WRONG` is not:

```sh
git clone --depth 1 https://github.com/ffalt/jamp3-testfiles /tmp/corpus
cargo run --release -p groovelint-core --example corpus -- /tmp/corpus "$(mktemp -d)"
```

The test files hold three seconds of silence, so they are much smaller than real music.
Speeds measured with them are an upper limit.

## License

[Apache-2.0](LICENSE). The program contains [Symphonia](https://github.com/pdeljanov/Symphonia) (MPL-2.0) for
decoding music, unchanged; its source code is there.
