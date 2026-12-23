# groovelint – a linter for your music library

[![CI](https://github.com/gbomacfly/groovelint/actions/workflows/ci.yml/badge.svg)](https://github.com/gbomacfly/groovelint/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

**English** · [Deutsch](README.de.md)

Define rules for your music library, see which albums break them, fix them after a
preview. Self-hosted, written in Rust, built for speed. The idea comes from
[bliss](https://www.blisshq.com/); groovelint is an independent project and shares no
code with it.

> [!NOTE]
> **Read-only until you allow changes.** So far groovelint can merge genres, fill in tags
> from file names and change covers, with preview and undo. More editing follows, then sorting files (v0.4) and matching (v0.5). Plan:
> [Roadmap (German)](docs/ROADMAP.de.md).

> [!WARNING]
> **Fully "vibe-coded".** All code, tests and this README were written by an AI
> (Claude, Anthropic). **No human has reviewed the code line by line.** Use at your own
> risk, see [LICENSE](LICENSE).

## Installation

**Docker Compose** (amd64 and arm64):

```sh
mkdir -p groovelint/config && cd groovelint
curl -fsSLO https://raw.githubusercontent.com/gbomacfly/groovelint/main/compose.yaml
vim compose.yaml          # set your music folder
docker compose up -d
```

Then open `http://<host>:3230`. The user in `compose.yaml` (1000:1000) must be able to
write to `config` and to read the music, which is mounted read-only.
To let groovelint change files, see [Changing files](#changing-files).

> [!IMPORTANT]
> There is no login. Only use it in your own network or behind a reverse proxy with one.

**Binaries** for Linux and macOS: [Releases](https://github.com/gbomacfly/groovelint/releases).
From source: `cargo install --git https://github.com/gbomacfly/groovelint groovelint`.

## Usage

```sh
groovelint serve /path/to/music          # web UI on http://127.0.0.1:3230
groovelint check /path/to/music          # scan and list all problems
groovelint check                         # again, reads only what has changed
groovelint check --json > report.json
groovelint check --no-scan | less        # result of the last scan
groovelint libraries                     # known music folders
groovelint forget /path/to/music         # remove one from the database
```

Exit codes: `0` no problems, `1` problems found, `2` error. The database is
`~/.local/share/groovelint/groovelint.db`; change it with `--db` or `GROOVELINT_DB`.

| Check | Finds |
|---|---|
| `unreadable` | damaged files |
| `tag-missing` | no title, artist, album, date or genre; no album artist if there are several artists; no track number if there are several tracks |
| `tag-inconsistent` | different album titles or album artists within an album |
| `whitespace` | spaces at the start or end of tags |
| `html-entity` | HTML code such as `&amp;` in tags |
| `disc-missing` | only some tracks of a set have a disc number |
| `track-missing` | gaps in the numbering, or fewer tracks than the tags say, if at least half of the album is there |
| `track-duplicate` | the same track number twice |
| `cover-small` | the best cover is smaller than 300 pixels |
| `genre-merged` | genres you have merged before that are back |
| `genre-unknown` | genres that are not in your list (off until you set one) |
| `filename-hidden` | invisible characters in file or folder names |
| `cover-missing` | neither a cover file (`cover`, `folder`, `front`, `album`) nor embedded art |

An album is a folder; disc folders such as `CD 01` belong to the album above them.
Single tracks without a common album count as loose tracks.

## Changing files

Off by default. To switch it on, remove `:ro` from the music folder in `compose.yaml`,
make sure the user may write there, and tick the folder under *Settings → Changing files*.
Leave it off for folders whose tags another program manages, such as Lidarr.

- Nothing changes without a preview. *Changes* lists everything and can undo it.
- The new file is built next to the original, compared with it, and only then takes its
  place in one step. If anything but the wanted field would change, the original stays.
- In MP3 files, everything else stays the same byte for byte, including the data of
  Traktor and Serato.
- Refused with a reason: files with hard links, MP3 with only an APE tag or with ID3v2.2,
  and files that were changed in the meantime. WAV and AIFF are left out for now.

It is still a young program: have a backup.

**Genres** merges several genres into one and remembers it for new files. **File names**
fills in missing tags from names such as `Avoure - Aura.mp3`; patterns can include folders:
`<genre>/<artist>/<album>/<track> - <title>`. `<skip>` stands for text to leave out.

**Files** is a file browser with a tag editor: choose files with the mouse or the keyboard,
edit their tags on the right, undo with one click.

**Covers** copies a cover from the same or another album, or takes an uploaded picture, for
the cover file and the tags. Old covers stay in the database for undoing, so it grows with
every changed cover.

## Configuration

`groovelint.toml` next to the database (in the container: `/config`). Everything can also
be set in the web UI. All entries are optional; these are the defaults, plus examples for
exceptions:

```toml
disabled = []                     # rules to switch off, e.g. ["cover-small"]
required_tags = ["title", "artist", "album", "album artist", "date", "genre", "track number"]
always_album_artist = false       # true: even if all tracks have the same artist
min_album_percent = 50            # track-missing only if this much of the album is there
min_cover_pixels = 300
genres = []                       # allowed genres, empty = all

writable = []                     # music folders in which files may be changed

[genre_map]                       # merged genres, filled by the web UI
"Hip-Hop" = "Hip Hop"

[[ignore]]                        # everything below this folder
folder = "Techno/My Mixes"

[[ignore]]                        # one rule for one artist
artist = "The Hacker"
rule = "cover-missing"
```

## Security

[SECURITY.md](SECURITY.md) says how to report problems and what to know when running it.
There is no login yet, so do not expose groovelint to the internet.

## Development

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

The test files hold three seconds of silence, so they are much smaller than real music.
Speeds measured with them are an upper limit.
