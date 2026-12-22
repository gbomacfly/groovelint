# Changelog

All notable changes to groovelint. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
versions follow [Semantic Versioning](https://semver.org/).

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
