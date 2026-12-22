# groovelint – a linter for your music library

[![CI](https://github.com/gbomacfly/groovelint/actions/workflows/ci.yml/badge.svg)](https://github.com/gbomacfly/groovelint/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

**English** · [Deutsch](README.de.md)

Define rules for your music library, see which albums break them, fix them after a
preview. Self-hosted, written in Rust, built for speed. The idea comes from
[bliss](https://www.blisshq.com/); groovelint is an independent project and shares no
code with it.

> [!NOTE]
> **Early version, strictly read-only.** v0.1 is a command line tool that finds problems.
> The web UI, Docker image and configurable rules come with v0.2, fixes with v0.4. Plan:
> [Roadmap (German)](docs/ROADMAP.de.md).

> [!WARNING]
> **Fully "vibe-coded".** All code, tests and this README were written by an AI
> (Claude, Anthropic). **No human has reviewed the code line by line.** Use at your own
> risk, see [LICENSE](LICENSE).

## Usage

Linux and macOS, binaries under
[Releases](https://github.com/gbomacfly/groovelint/releases), or from source:

```sh
cargo install --git https://github.com/gbomacfly/groovelint groovelint
```

```sh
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
| `cover-missing` | neither a cover file (`cover`, `folder`, `front`, `album`) nor embedded art |

An album is a folder; disc folders such as `CD 01` belong to the album above them.
Single tracks without a common album count as loose tracks.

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
