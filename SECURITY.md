# Security

**English** · [Deutsch](SECURITY.de.md)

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

- **Set a password** under *Settings → Login*. Without one, everybody who can reach the port can
  read your library and, where you have allowed it, change files.
- Do not expose it directly to the internet. The password has no second factor (a service with OpenID Connect can), and
  no HTTPS. For access from outside, use a VPN or a reverse proxy with HTTPS.
- Changing files is off until you allow it for a music folder. If you only want checks, mount
  the music read-only (`:ro`).
- The container needs no root rights: run it with your own user and group, as in
  [docker-compose.yaml](docker-compose.yaml).
- The configuration folder holds the hash of the password (`login.json`) and the access data of
  external backup targets (`rclone.conf`). Neither is part of the backups. rclone only obscures
  passwords, it does not encrypt them.
- When adding an SFTP target, enter the host key. Without it, groovelint cannot notice if another
  computer pretends to be your server.
- `groovelint.toml` can hold your keys for AcoustID, addresses for notifications, and keys and passwords of other
  programs. Once groovelint has saved one, only the owner may read the file. Backups contain it. The web UI never
  shows them again.
- `/hook/KEY` needs no login, but a random key that you have to create first. It can only start a scan.
- Every program gets its own key for the API, with as few rights as possible: reading, starting scans and backups, or
  changing files. `api.json` next to the database holds only hashes of the keys, and is not part of the backups. A new
  password does not end keys, delete them under *Settings → API*. Without a password, the API needs no key either.
- Assistants that connect through MCP always need a key. *Start tasks* is enough: they can then prepare changes, and only you can
  apply them. Tags can contain text that tries to give orders to an assistant.
- Login with OpenID Connect uses the code flow with PKCE, state and nonce, bound to the browser. Signature, issuer, audience and
  time of the ID token are checked. The client secret is in `login.json`, readable only for the user of the container, and
  never shown. Such a login lasts one day.
- Without a password, groovelint only answers to addresses and names of home networks, so that no website
  can pretend to be your server (DNS rebinding). `GROOVELINT_HOSTS` allows further names; use it only if
  something else in front of it asks for a login.
- The database contains tags, file names and old covers for undoing. Treat it like the music.

## What counts as a security problem

- Reading or writing files outside the music folders and the configuration folder
- Changing something from another website that is open in the same browser (CSRF), or running
  scripts through tags, file names or pictures (XSS)
- Code execution, or lasting damage to files, caused by a crafted music file or picture
- Changing files in a folder for which this is not allowed
- Getting past the login

Not a security problem: access without a password as long as none is set, or a crash of the scan on
a damaged file that is reported properly. For those, a normal issue is fine.
