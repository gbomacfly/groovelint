# Roadmap: groovelint

**English** · [Deutsch](ROADMAP.de.md)

One place for music collections: check them by your own rules, repair, tag, sort and complete them, and prepare them for players and DJ software. It began as a linter, hence the name. Always running, in the background, with a web UI. The idea comes from [bliss](https://www.blisshq.com/), built anew in Rust, open source, without a limit on fixes.

As of 2027-01-02, v0.25.2. Done: changing nearly everything that is in a file, app and integration for Home Assistant, names, lists and notes for over 200 tags, editing lyrics, renaming folders, find new artists, search and download what is missing with Prowlarr, statistics page, MCP interface for assistants, load markers for Traktor, renaming by hand and by tags, explanations of fields of other programs, color picker, sorting on the folder page, consume folder on a drive of its own, search across everything, login with OpenID Connect, running under a subpath, color themes, API with keys and an OpenAPI description, fixed format of the configuration, quality check, finding duplicates with a trash, detecting BPM and key, help on every page, keeping the database small, checking and converting with Tdarr, connections to Plex, Jellyfin, Emby, Navidrome, Lidarr, Music Assistant, Kodi, Lyrion and MPD, notifications through Apprise and webhooks, inbox folders with rules of their own and new files noticed at once, German interface with language files, menu in groups, light/dark switch, activity with a queue, documentation website, complete check, names in your own script and language, recognizing by sound, matching with MusicBrainz, also for incomplete albums, covers from the internet, stored information from the internet with refresh, albums as a single file with a cue sheet, sorting new files automatically, DJ drive with fixed paths, smart playlists, listening, playlists, export, converting between ID3v2.3 and v2.4, free fields, several artists, all file formats writable, pages for artists, albums and genres with information from MusicBrainz and Wikipedia, genres with an editable mapping, tags from file names, covers, file browser with tag editor, backup, login, search and replace, action groups, ID3 sync, wizard, features that can be switched off, and sorting by path templates. With that, everything up to v1.0 is built; what is missing is the practical phase with a large real collection. After that, v1.1. The milestones on GitHub come from `.github/milestones.json`. Open from M0: the comparison with bliss.

## What we have to do better

From using bliss, in this order:

| Problem | Answer |
|---|---|
| Too slow | The budgets below, local check separate from the online matching, IDs instead of searching, later an offline index |
| Too many wrong matches | Compare the whole album instead of only the names, thresholds, distance to the second-best match (M5) |
| Some things are not found | Several search stages up to the fingerprint, several sources, matching by hand with a URL (M5) |

## Guiding principles

1. **Speed is a feature.** Every phase has measurements. If a budget is exceeded, the phase is not finished.
2. **Touch nothing without approval.** The default is only checking. Writing is enabled per rule.
3. **Everything can be undone.** Every change goes into the journal first.
4. **One binary, one SQLite file.** No Redis, no Postgres, no JVM.
5. **Developed independently.** bliss is proprietary. We rebuild the principle, not code, texts, logo or UI.

## Performance budgets

These are targets, not measurements yet. Reference: 50,000 tracks, reading from an SSD, 4 cores.

| Measure | Target |
|---|---|
| First scan (tags and cover information) | below 60 s |
| Next scan without changes | below 3 s |
| Evaluate all rules again (without access to files) | below 1 s |
| Open the album list, p95 | below 50 ms |
| RAM when idle | below 50 MB |
| RAM during the first scan | below 200 MB |
| Container image | below 30 MB |

**Where Rust does not help:** MusicBrainz allows about 1 request per second and IP on average. 2,000 unknown albums with 2 requests each therefore take a good 65 minutes. That is why the local check and the online matching are strictly separate: the UI can be used at once, the matching trickles in afterwards in the background, with a persistent cache.

**First measurement (M0):** Just listing files and reading tags manages 50,012 synthetic tracks in 0.8 s (2 cores, files in the cache, tiny audio data). That is the upper limit without a database and real disks; it only shows that the library `lofty` will not be the bottleneck.

**Measurement M1:** 50,012 synthetic tracks, 2 cores, files in the cache: first scan 1.2 s, next scan 0.3 s, check 0.2 s, at most 42 MB of RAM. Real music on hard disks will be slower.

**Measurement with real music:** 900 files on a very busy hard disk, cache emptied: 29 s with 4, 26 s with 16 and 25 s with 48 threads. More parallelism hardly helps there, so the time budget for the first scan only applies to SSDs.

**Measurement M2:** Web UI with 50,015 tracks: pages in 1 to 3 ms, at most 49 MB of RAM including the first scan.

## Architecture

```
Files ──> Scanner ──> SQLite ──> Rule engine ──> Findings ──> Inbox (UI/API/CLI)
             ^                        ^                            │ approval
        Watcher/timer          Providers + cache                   v
                               (MusicBrainz, CAA)           Fixer + journal ──> Files
```

| Area | Choice | Reason |
|---|---|---|
| Tags | `lofty` | Reads and writes MP3, FLAC, MP4, Opus, Vorbis, WAV, AIFF and others through one API |
| Database | SQLite (WAL), `rusqlite` | No second container, fast enough |
| Server | `axum`, `tokio` | Scanning runs separately in a thread pool of its own |
| UI | HTML from the server (`maud`) with a little JavaScript of our own, embedded in the binary | No Node at runtime, pages build fast |
| Images | `image` | Check the size, scale, convert |
| Fingerprints | `symphonia`, `rusty-chromaprint` | Pure Rust, no ffmpeg in the image |

Cargo workspace: today `groovelint-core`, `groovelint` (CLI) and `testlib`. Further crates (`fix`, `providers`, `server`) only come with their milestone.

## Milestones

### M0: Foundation
- Repo, license (Apache-2.0), CI (fmt, clippy, tests, Linux amd64/arm64, macOS arm64)
- Generator for synthetic test libraries with deliberate errors
- Benchmark harness; measure bliss on the same library: time, wrong and missing matches
- **Done when:** the CI is green and there is a baseline for bliss

### M1: Scanner and CLI (v0.1)
- Parallel scan, changes detected by size, mtime and ctime (ctime because taggers can reset the mtime; no inode because some network and union file systems assign it anew)
- Grouping into albums including compilations and multi-disc (`CD1/`, `CD2/`)
- Several libraries
- `groovelint scan`, `groovelint check --json`, exit code for scripts
- Fixed basic checks: unreadable, missing and inconsistent tags, spaces, HTML remains, gaps in the track numbers, duplicates, missing cover
- An empty or unmounted music folder deletes nothing from the database
- **Only reads**
- **Done when:** the scan budgets are met and broken files are reported instead of stopping the scan

### M2: Rule engine and web UI (v0.2, first Docker release)
- Rules as TOML, editable in the UI just the same
- Local rules: cover size, genre list, required tags, invisible characters in names, plus all checks from M1
- Postponed: consistent capitalization (comes with M3), path scheme (comes with M4)
- Album list with a filter by rule, detail page with the reason for every finding
- Exceptions per album, artist or rule
- `docker compose up -d` as the standard way
- **Done when:** the UI stays within the budget with 50,000 tracks

### M3: Editing (v0.3)
From here on, groovelint writes, if you allow it. Everything else builds on that.

**Done:** Foundation and "merge genres" (v0.3.0), tags from the file name, new tags for MP3s without a tag, genre for files without one, limit to a folder (v0.3.1), covers (v0.3.5), file browser with views, suggestions, numbering and tag → tag (v0.3.6), search and replace, spelling, action groups, sync of ID3v1 and ID3v2, first one-click fixes, guide and wide screen (v0.3.8/v0.3.9). MP3 uses an editor of its own that only replaces the wanted fields; checked with real files from Traktor and Serato, undo is byte-identical there. Converting between ID3v2.3 and v2.4 including v2.2, free fields and fields with several values, WAV, AIFF, AAC, APE, Musepack, WavPack, DSF and DFF, and MP3s with only an APE tag (v0.4.5). Listening in the browser (v0.4.6). One-click fixes for all rules that can be answered safely have been there since v0.4.1.

**Foundation**
- Writing is off until it is switched on per library; the music folder has to be mounted without `:ro` for that
- Every change first as a preview (before/after), then approval one by one or for all
- Journal with undo per change and per run
- Safe writing: temporary file, fsync, rename; permissions, owner and xattrs are kept
- Detect hard links and leave them alone by default
- **Tag fields of others stay untouched**, even unknown ones. DJ software stores beat grids and cue points there, for example; a test with real Traktor files makes sure of it
- **Responsibility per library:** Lidarr or groovelint. In Lidarr folders, writing stays locked as long as Lidarr writes tags there; it would overwrite the changes again otherwise

**Merge genres**
- Page with all genres and their number, similar spellings are next to each other
- Tick several, choose the target genre, all files concerned get it
- The mapping is remembered (`Hip-Hop`, `HipHop`, `Rap` → `Hip Hop`) and suggested again for new files
- Files with several genres: replace only the chosen one, or everything with the target genre
- Set an empty genre for whole folders or artists

**Covers**
- Copy from a file, an album or an image file to others, also by upload
- Embed `cover.jpg` into all tracks, or save the embedded cover as a file
- Shrink images that are too large, if wanted

**Tags**
- **File browser:** folders and files on the left, a click shows all metadata including the cover on the right, where everything can be changed directly, for one or many files
- Switch the view with a button: folder, genre, artist, album, year; a click on a value shows all files with it
- **Suggestions while typing** from your own collection: "T" offers Techhouse and Techno, the same for artist, album and album artist
- Files whose name fits no pattern can be clicked and edited at once: with a pattern only for this file, or by hand
- **All fields**, also free ones and those with several values (several artists or genres), not only a fixed list
- **Search and replace** across fields, for example "feat." instead of "ft." in all titles
- Format, bitrate and length in the file list; listen briefly to the chosen file
- **Columns of the file list and fields on the right are up to you**, sortable, the choice is remembered
- **Numbering:** track and disc numbers for many files at once, in the order of the list, starting anew per folder, with the total
- **Tag → tag:** copy or swap fields or compose them from others, for example album artist from artist; also from one file to others
- **Action groups:** save several steps (replace, capitalization, tag → tag, numbering, cover) as a named sequence, with one preview and one undo. The automation uses the same groups later (M6)
- Batch editing for ID3v1, v2.3 and v2.4, MP4, Vorbis Comments and APE, including plain APE tags in MP3
- **Sync ID3v1 and ID3v2:** can be set per library, by hand or automatically with every change, and in which direction: v2 → v1, v1 → v2 or both. "Both" only fills gaps and reports contradictions. ID3v1 knows at most 30 characters per field, so it must never replace a longer v2 value. Also: remove ID3v1 entirely
- **Tags from the file name:** `Avoure - Aura (Extended Remix).mp3` becomes artist and title, with a pattern of your choice
- One-click fixes for spaces, HTML remains, album artist, disc and track numbers, consistent spelling

**Backup of the database** (done in v0.3.7, external targets through rclone)
- `groovelint backup TARGET` and a schedule in the configuration, without a cron job on the host; a cron job of your own works as well
- Copy while running, checked afterwards; it contains the undo history including old covers, exceptions and the configuration
- Rotation, for example 7 daily, 4 weekly, 6 monthly
- External target: a mounted folder (NAS, rclone mount); further targets such as SFTP or S3 to be looked into
- `groovelint restore`; age of the last backup and errors in the web UI

**Everything can be switched off, with a wizard** (done in v0.3.10; the question about the programs in use comes with the first feature that needs it)
- Every feature can be switched on and off; what is off disappears from the menu
- At the first start, a wizard leads through music folders, write permission, programs in use, rules and automation; it can be opened again at any time, also for single steps

**Login** (done in v0.3.7; moved forward from v1.0 because groovelint changes files by now)
- Optional password, secrets also as a file or environment variable; OIDC stays in v1.0

**Done when:** an interruption at any point leaves no damaged file, and undo restores the tags exactly

### M4: Sorting (v0.4)
**Done in v0.4.6:** Playlists (show, change, repair, automatically by rules), export as a list and as a copy with saved profiles. Still open there: converting when exporting.

**Done in v0.4.10:** Albums and mixes as a single file with a cue sheet: recognize them, keep them together, correct file names in the sheet, show and play tracks. Open: splitting (only after a prototype), embedded cue sheets.

**Done in v0.4.9:** Sort new files after the scan, suggest the new place after changes of tags or move at once; both can be switched off. Open: templates per library.

**Done in v0.4.8:** DJ drive: copies keep their place, also after sorting anew; cue points and other foreign data in the copy stay; space needed in the preview; `groovelint export` for cron jobs and the Mac. Open: test with a real Traktor collection.

**Done in v0.4.7:** Smart playlists with a page of their own and a live preview, rule "days in the library", several values per rule, random, limits by minutes, MB and artists, export directly from the rules. Since v0.7.0 also rules for BPM and key.

**Done in v0.4.0:** Templates, preview, accompanying files, adjusting M3U, PLS and cue, undo, presets, rule `path-wrong`. Open: moving a music folder.

**Paths from tokens**, one template per case instead of conditions in a single line:

```toml
[sort]
album       = "<genre>/<albumartist>/<album>[ (<year>)]/<track> - <title>"
multidisc   = "<genre>/<albumartist>/<album>[ (<year>)]/CD <disc>/<track> - <title>"
compilation = "<genre>/Various Artists/<album>[ (<year>)]/<track> - <artist> - <title>"
single      = "<genre>/<artist>/<artist> - <title>"
album_from_percent = 50   # from this share of the album on it counts as an album, otherwise as a single track
```

- Parts in `[ ]` are left out if the token is empty; the extension comes by itself
- If a needed tag is missing, the file stays where it is and is reported, instead of ending up under "Unknown"
- Preview as a folder tree before anything moves
- Collisions, names that are too long, forbidden and invisible characters (also those from Macs on network drives) are handled
- Accompanying files (covers, `.lrc`, `.cue`, booklets) move along, empty folders are removed, undo as with tags
- `.m3u` playlists in the library are adjusted to the new paths

- Album as a single file with `.cue`: recognize it as an album, take the `.cue` along and adjust the file name in it; splitting only after a prototype
- Merge folders that only differ in upper and lower case; spelling independent of the file system
- Tell artists of the same name apart in the path
- Move a music folder: new path, history and exceptions stay

**Presets**

| Preset | Structure |
|---|---|
| Universal (default) | `Artist/Album (Year)/01 - Title`; single tracks in a folder of their own |
| Jellyfin | like Universal, discs in subfolders |
| Plex | `Artist/Album/01 - Title`, discs as `301 - Title` |
| Navidrome, Kodi, Lidarr, Picard | by their documentation, to be checked before building |
| Genre first (DJ) | `Genre/Artist/...` as above |

Limitation: Jellyfin expects exactly one album per folder ([documentation](https://jellyfin.org/docs/general/server/media/music)). Several single tracks in `Genre/Artist/` can merge into a wrong album there. The preview warns about it, the Universal preset avoids it.

**Standard path**
- One template per library; a new rule `path-wrong` shows what is in the wrong place
- After a change (for example a new genre), groovelint suggests the new place along with it; without asking, if wanted

**Playlists**
- Read, create and edit M3U, M3U8, PLS and XSPF; find missing entries and assign them again by tags
- Automatic playlists by rules, for example "genre Techno and new within 30 days"

**Export**, as a list or as a copy of the files
- Selection by album, artist, genre, playlist, folder or search; the result can be saved as a named profile and repeated, also by schedule
- Lists: CSV, JSON, HTML, M3U8; columns can be chosen
- Files: folder structure through the path templates, cover size, ID3 version, allowed characters (for example FAT32/exFAT), relative or absolute paths in playlists
- Profiles for software: Traktor (NML), rekordbox (XML), Serato (crates), Jellyfin, Navidrome, Plex, car radio and USB stick. Check structure and import with real files before building each
- Converting when exporting (for example FLAC → MP3) with the Tdarr connection from M6

**DJ disk** (export profile: copy for Traktor on an external hard disk)
- `groovelint export` copies chosen genres, folders or playlists; also runs on the Mac, with the music as a network drive
- groovelint remembers which file is where on the disk. If the collection is sorted anew, **the path on the disk stays the same**, otherwise Traktor loses the link
- Changed tags and covers are updated on the disk, without overwriting the data written by Traktor
- Never delete automatically: what is missing in the collection is only listed
- Preview with the space needed before every run

**Done when:** sorting everything anew and undoing it gives exactly the original state again, and Traktor finds all tracks including cue points after a sync

### M5: Covers and data from the internet (v0.5)
**Done in v0.5.0: covers.** Search by artist and album at the Cover Art Archive, Deezer and iTunes. Suggestions side by side, one click takes one, also for single tracks; plus a run over all albums without a cover. Every service has its own switch.

**Done in v0.5.1: matching whole albums**, through the same preview and the same journal as every other change: IDs from the tags, text search, pasted address, rating with reasons, remembered rejections, choice per field, run over all albums. Open: Lidarr IDs, barcode/catalogue number/ISRC.

**Finding, from certain to uncertain:**
1. MusicBrainz IDs that are already in the tags
2. IDs from Lidarr through its API: what Lidarr manages is already matched
3. Barcode, catalogue number, ISRC
4. Text search with cleaned names (without "Deluxe", "Remastered", "feat.", variants of umlauts and spelling)
5. Fingerprint through AcoustID, also for single tracks (done in v0.5.3)
6. Further sources as providers: Discogs, Deezer, iTunes (covers, gaps in the data)
7. Matching by hand: paste a MusicBrainz URL, it is remembered permanently

**Rating:**
- Number of tracks, track lengths, order, titles, artists, year and medium count together
- Hard exclusions, for example clearly different track lengths
- Automatically only with a high score **and** a clear distance to the second place
- Rate the album and the exact release separately: if only the release is unclear, its fields stay empty
- The reason for every match is visible; rejected matches do not come back
- "My tags have priority" per field
- Match **incomplete albums**, even if only 3 of 12 tracks are there (done in v0.5.2)
- Names in the wanted language or script (alias from MusicBrainz), for example Latin instead of Cyrillic (done in v0.5.4)

**Pages for artists, albums and genres** (done in v0.4.3; open: single releases, related genres):
- Information from the internet at the top: for artists origin, years, members, short text, picture and related artists; for albums date, label, catalogue number, releases and track list; for genres a short text and related genres
- Links to the sources and to the artists themselves: MusicBrainz, Wikipedia, Discogs, Bandcamp, homepage
- Below, your own collection: albums with covers, single tracks, genres, years, problems, each with a link to the file browser
- Albums missing in the collection shown greyed out, if wanted
- Choose once for artists of the same name, the choice is remembered
- Your own collection is there at once, the information from the internet follows and stays stored, with a date and a refresh by hand or automatically (done in v0.5.0)
- Can be switched off, because names from the collection go to the sources for it; texts from Wikipedia only with attribution

**Interface** (done in v0.5.6): menu in groups, language files (German, English, your own without a build), switch for light and dark, page *Activity* with running, waiting and finished jobs, documentation website with search.

**Technology:** central rate limiter per source, permanent cache, backoff, MusicBrainz mirror of your own by URL.

**Done when:** on a test set of at least 300 albums checked by hand (compilations, deluxe, live, German titles, single tracks)
- at least 99 % of the automatic matches are right
- at least 90 % of the albums that exist in the sources are found
- both values are better than those of bliss on the same set

The test set runs in the CI with recorded answers. Every reported wrong match becomes a new test case.

### M6: Automation and integrations (v0.6)
- **Keep the database small (done in v0.6.4):** clean up regularly, without silently throwing away undo: previews never used, old undo data including images after a time or size of your choice, expired answers from the internet; then free the space. The settings show what takes how much

**Done in v0.6.0:** Inbox folders with rules of their own (pattern, genre, action group, MusicBrainz, template), folder for unclear files, file watcher and looking again on network drives. **In v0.6.1:** notifications through Apprise and webhooks, bundled. **In v0.6.2:** Lidarr and media servers. **In v0.6.3:** Tdarr. **In v0.6.4:** help on every page, cleaning up the database.

- **Inbox folder:** throw in something new, groovelint checks, completes and sorts it to the standard path; what is unclear stays
- What is unclear moves to a folder of its own, if wanted; message when a decision is needed
- **Rules per watched folder:** a pattern for file names, genre mapping and sorting preset of its own, for example `Inbox/Techno` different from `Inbox/Albums`
- File watcher plus periodic scan (inotify does not see changes on NFS/CIFS reliably)
- Automation per rule with a rest period, so half-finished albums are left alone
- **Lidarr (done):** webhook on import, rescan after changes. In Lidarr libraries, only Lidarr changes paths, otherwise it takes files for missing and may download them again
- **Plex, Jellyfin, Emby, Navidrome, Music Assistant, Kodi, Lyrion, MPD (done):** start a scan after changes, bundled
- **Tdarr (done)**, both can be switched separately:
  - *Converting:* rules such as "WAV → FLAC"; groovelint starts Tdarr through its API and then checks whether tags and cover are still there. What is missing is restored from the journal
  - *Checking:* have files tested for defects; errors show up as a finding of their own next to `unreadable`
- Notifications through Apprise and simple webhooks: something new sorted, something unclear, errors, backup failed; bundled, if wanted (**done**)
- **Done when:** a new file arrives in Jellyfin properly tagged and sorted without any help

**Further formats**
- Writing: AIFF, WAV, AAC, APE, Musepack, WavPack (reading works already)
- New: DSF and DFF, the tag library already knows both
- MKA and WebM (only sound): there is no ready-made foundation for them, a prototype first. MKV and M4V are video and stay out

### M7: Quality and duplicates (v0.7)
**Done in v0.7.0:** BPM and key with a page of their own, comparison with existing tags, notation per program. Open: cross-check with the DJ programs themselves.

- **Done in v0.7.1:** Duplicates by fingerprint, quality and length; deluxe discs, remixes and live versions do not count as duplicates
- **Done in v0.7.1:** The same track in several formats or bitrates in one folder; a rule for what stays
- **Done in v0.7.1:** Duplicates go to the trash, never deleted directly; with restoring and an adjustable period
- **Detect BPM (done in v0.7.0)** and write it the way the programs chosen in the settings read it (Traktor, rekordbox, Serato, Mixxx, Engine DJ): whole numbers, with decimals or both, in the right field for each format. Existing values stay unless you want to replace them; half and double tempo are reported. Check with real files of the programs before building
- **Detect the key (done in v0.7.0)**, in the same pass as BPM, because both need the decoded audio. Notation can be chosen or fits the program: musical (`Am`), Camelot (`8A`) or Open Key (`1m`). Existing values stay unless you want to replace them. Uncertain results are shown as such; comparison with the values from Traktor on real files
- **Quality check (done in v0.7.2):** low bitrate, cut off or damaged files, FLAC from MP3 recognized by the frequency spectrum

### M8: v1.0
- **Done in v0.8.0:** Rule format and API stable, OpenAPI description, database migrations tested
- **Done in v0.9.0:** Ready for reverse proxies and OIDC, also under a subpath
- **Done in v0.11.0:** Load markers for Traktor on the grid point at the first sound, renaming by hand and by tags, explanations of fields of other programs, color picker, free sorting on the folder page
- **Done in v0.12.0:** MCP interface: assistants such as Claude look things up and prepare changes as a preview
- **Done in v0.13.0:** Undo everything since a point in time, choose folders instead of typing them, explanation for similar genres
- **Done in v0.14.0:** NFO files for Jellyfin, Emby and Kodi, links to the API keys, simpler mapping of folders
- **Done in v0.25.0:** Websites, named comments, stars, IDs of databases and data of the iTunes Store can be changed and emptied
- **Done in v0.24.0:** App for Home Assistant with an image of its own, and the integration `ha-groovelint`
- **Done in v0.23.0:** Names, explanations, lists and notes for over 200 tags, a page with all tags; edit lyrics; rename folders; progress while saving
- **Done in v0.22.0:** ID of the recording at MusicBrainz in MP3 and M4A files, too
- **Done in v0.21.1:** Buttons for selecting in the file browser, sort selected files from there
- **Done in v0.21.0:** Search for artists that are not in the library yet, with an overview like that of existing ones; write tags of many files at the same time
- **Done in v0.20.3:** Artists and albums in the file browser lead to their page; change tags of all tracks on the album page
- **Done in v0.20.2:** The inbox also takes files of other users
- **Done in v0.20.1:** The inbox leaves unfinished and failed downloads alone; all documents in German
- **Done in v0.19.0:** When sorting, the file browser follows the selected file to its new page; explanations close with Esc
- Practical test with real music and the real programs
- Test set of 300 albums for the matching, benchmarks with a real collection and against bliss
- Accessibility: test with a screen reader

### v1.1: DJ package
- BPM and key as a step in action groups and inbox folders
- Suggest fitting tracks by key (Camelot) and BPM, as a playlist at once, if wanted
- Adjust paths directly in Traktor and rekordbox collections, with preview, backup of the collection and undo
- Export playlists for Traktor (NML), rekordbox (XML) and Serato (crates)

### v1.2: Loudness and lyrics
- Measure ReplayGain (EBU R128) and write it to the tags, the sound stays unchanged
- **Done in v0.23.0:** View and edit lyrics in the tags
- Lyrics as `.lrc` beside the file; search on the internet only if wanted

### v1.3: Numbers
- **Done in v0.14.0:** Statistics page with growth, distributions, records and history, also through API and MCP
- Prometheus endpoint `/metrics`, with an API key and off at first

### v1.4: Matching without the internet
- Offline index from the MusicBrainz dumps, a prototype first

### v1.5: Getting found
- Unraid and TrueNAS: templates are ready, still to be submitted to their catalogues
- **Done in v0.22.0:** package source for apt, shared with WatchYourLAN and rbtop
- **Done in v0.22.0:** script of our own for Proxmox VE
- **Done in v0.20.0:** Homebrew tap, `.deb` with a systemd service, crates.io with `cargo binstall`, Docker Hub
- AUR (Arch Linux)
- Directories of MCP servers
- With enough stars: official Homebrew (225 when submitted by the author) and awesome-rust (50, or 2000 downloads on crates.io)
- Script for Proxmox (community-scripts), from 2027-06-22 at the earliest and with 600 stars
- Entries at awesome-selfhosted (from 2027-04-23 at the earliest), selfh.st and other directories

### v1.6: Files and formats
- Converting when exporting (for example FLAC → MP3) with Tdarr, export by schedule
- Split albums in a single file by their cue sheet, a prototype first; read embedded cue sheets
- Listen to and analyse Opus, APE, Musepack, WavPack and DSD
- MKA, WebM and the sound of MP4 files, a prototype first
- Path templates per library, moving a music folder
- Tell artists of the same name apart in the path

### v1.7: Better matching
- Use barcode, catalogue number, ISRC and the IDs from Lidarr, Discogs as another source
- Compare folders with single tracks and albums in a single file
- Releases, related artists and genres in the library

### v1.8: More by itself
- Covers as a step in action groups and inbox folders
- Can be chosen per rule: fix problems without asking

### Later
- Rules for classical music, rules of your own as plugins (WASM)

## Installation

**Standard: Docker Compose**, image on GHCR for amd64 and arm64.

```yaml
services:
  groovelint:
    image: ghcr.io/gbomacfly/groovelint:latest
    container_name: groovelint
    restart: unless-stopped
    user: "1000:1000"
    ports:
      - "3230:3230"
    volumes:
      - ./config:/config
      - /path/to/music:/music:ro   # remove :ro as soon as fixes are allowed
```

| Way | Since |
|---|---|
| Release binaries (Linux static, macOS) | v0.1 |
| Docker Compose | v0.2 |
| Homebrew tap, `.deb` with a systemd service, crates.io / `cargo binstall` | v0.20 |
| Package source for apt (`gbomacfly/apt`), shared with WatchYourLAN and rbtop | v0.22.0 |
| Script for Proxmox VE, template for Unraid, custom app for TrueNAS | v0.22.0 |
| App for Home Assistant with an image of its own, and the integration `ha-groovelint` | v0.24.0 |
| AUR, Proxmox script at community-scripts | planned for v1.5 |

## What the users of bliss wanted

Votes from the [bliss ideas forum](https://ideas.blisshq.com/forums/21939-bliss/status/124669). Some of it has been built there by now; the numbers show what matters to people.

| Wish | Votes | Here |
|---|---|---|
| Exempt albums from rules | 149 | M2 |
| Fill in the album artist automatically | 129 | M3 |
| Filter by broken rule | 101 | M2 |
| Consistent capitalization | 94 | M3 |
| Several libraries | 83 | M1 |
| Clean tags (spaces, HTML) | 80 | M2 / M3 |
| Correct track numbers automatically | 78 | M2 / M3 |
| Recognize untagged files | 62 | M3 / M5 |
| See what was changed | 53 | M3 |

## What users of similar projects want

Looked through on 2026-12-23, sorted by thumbs up on GitHub. The numbers are small and only show a direction.

| Wish | Project | Thumbs | Here |
|---|---|---|---|
| Album as a single file with `.cue` | [Lidarr #515](https://github.com/Lidarr/Lidarr/issues/515) | 58 | M4 |
| Names as an alias in another script | [Lidarr #3481](https://github.com/Lidarr/Lidarr/issues/3481) | 39 | M5 |
| Take accompanying files along | [Lidarr #484](https://github.com/Lidarr/Lidarr/issues/484) | 27 | M4 |
| Paths relative to the music folder | [beets #133](https://github.com/beetbox/beets/issues/133) | 23 | there, moving in M4 |
| Tags with several values | [beets #505](https://github.com/beetbox/beets/issues/505), [metadata-remote #29](https://github.com/wow-signal-dev/metadata-remote/issues/29) | 20, 8 | M3 |
| Match incomplete albums | [wrtag #84](https://github.com/sentriz/wrtag/issues/84) | 19 | M5 |
| Warning about hard links and tagging | [Lidarr #1016](https://github.com/Lidarr/Lidarr/issues/1016) | 13 | there |
| Duplicates in different formats | [beets #791](https://github.com/beetbox/beets/issues/791) | 13 | M7 |
| Covers for single tracks | [beets #132](https://github.com/beetbox/beets/issues/132) | 9 | done in v0.5.0 |
| Search and replace in tags | [metadata-remote #6](https://github.com/wow-signal-dev/metadata-remote/issues/6) | 7 | M3 |
| Do not change permissions and owner | [metadata-remote #51](https://github.com/wow-signal-dev/metadata-remote/issues/51) | 5 | there |
| Login | [metadata-remote #46](https://github.com/wow-signal-dev/metadata-remote/issues/46) | 4 | M3 |
| Message when input is needed | [betanin #74](https://github.com/sentriz/betanin/issues/74) | 4 | M6 |

Deliberately not: streaming and listening statistics, a downloader of our own (groovelint only hands searches to Prowlarr), wish lists from streaming services, several users with roles.

## Risks

| Risk | Countermeasure |
|---|---|
| Data loss when writing | Read-only by default, journal, interruption tests in the CI |
| Lidarr and we work against each other | Responsibility per library, from M3 |
| Sorting anew breaks paths in playlists and DJ software | `.m3u` is adjusted, preview and undo; on the DJ disk the paths stay stable (M4) |
| Wrong online matches | Threshold plus distance to the second place, test set in the CI |
| [AcoustID](https://acoustid.org/webservice) requires a user key also for lookups since 2027-01-01; only non-commercial, at most 3 requests/s | Key in the configuration, without a key everything but fingerprints works |
| Large files are rewritten completely for small changes of tags | Use padding, bundle write operations per file |
| The scope grows towards a player or downloader | Both are excluded; downloads are left to Prowlarr and its clients |

## Open

- Size and formats of the real library, for realistic budgets
