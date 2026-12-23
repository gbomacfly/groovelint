# Security

## Reporting a problem

Please report security problems privately, not as a public issue:
[Report a vulnerability](https://github.com/gbomacfly/groovelint/security/advisories/new).

Helpful are the version (shown next to the name in the web UI), how groovelint is installed,
and the steps to reproduce it. If a certain music file or picture causes the problem, attach
it only if you may share it.

This is a spare-time project, so there is no promised response time. Fixes come as a new
version, with a note in the [changelog](CHANGELOG.md).

## Supported versions

Only the latest version gets fixes.

## What to know when running it

- **There is no login yet.** Everybody who can reach the port can read your library and, where
  you have allowed it, change files. Do not expose it to the internet. For access from outside,
  use a VPN or a reverse proxy with a login.
- Changing files is off until you allow it for a music folder. If you only want checks, mount
  the music read-only (`:ro`).
- The container needs no root rights: run it with your own user and group, as in
  [compose.yaml](compose.yaml).
- The database contains tags, file names and old covers for undoing. Treat it like the music.

## What counts as a security problem

- Reading or writing files outside the music folders and the configuration folder
- Changing something from another website that is open in the same browser (CSRF), or running
  scripts through tags, file names or pictures (XSS)
- Code execution, or lasting damage to files, caused by a crafted music file or picture
- Changing files in a folder for which this is not allowed

Not a security problem: the missing login itself, as described above, or a crash of the scan on
a damaged file that is reported properly. For those, a normal issue is fine.
