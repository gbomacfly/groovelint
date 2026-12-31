# groovelint

**Your music library, in order.** groovelint is a self-hosted web app that finds what is wrong in a music collection, fixes it after a preview, fills in what is missing and keeps your players informed. In English and German.

**English** · [Deutsch](#deutsch)

![groovelint](https://raw.githubusercontent.com/gbomacfly/groovelint/main/docs/images/problems-light.png)

## Run

```sh
mkdir -p groovelint/config groovelint/backup && cd groovelint
curl -fsSLO https://raw.githubusercontent.com/gbomacfly/groovelint/main/docker-compose.yaml
vim docker-compose.yaml   # set your music folder
docker compose up -d
```

Then open `http://<host>:3230`. The file takes the image from `ghcr.io/gbomacfly/groovelint`; `gbomacfly/groovelint` is the same image here.

The user in `docker-compose.yaml` (1000:1000) must be able to write to `config` and `backup` and to read the music. The music is mounted read-only until you decide that groovelint may change files.

**Without a password, everybody in your network can use groovelint.** Set one under *Settings → Login*.

## Tags

- `latest`: the newest release
- `X.Y.Z`: a fixed version, `X.Y`: its newest patch
- with `-rclone` at the end, such as `latest-rclone`: also contains [rclone](https://rclone.org), for backups to SFTP, S3 and many other places

For amd64 and arm64.

## Links

- [Source and issues](https://github.com/gbomacfly/groovelint)
- [Guide](https://gbomacfly.github.io/groovelint/)
- [Changelog](https://github.com/gbomacfly/groovelint/blob/main/CHANGELOG.md)

All code was written by an AI (Claude, Anthropic) and has not been reviewed line by line by a human. License: Apache-2.0.

## Deutsch

**Deine Musiksammlung, in Ordnung.** groovelint ist eine selbst gehostete Web-App. Es findet, was in einer Musiksammlung nicht stimmt, behebt es nach einer Vorschau, ergänzt, was fehlt, und sagt deinen Playern Bescheid. Auf Deutsch und Englisch.

Die Startbefehle stehen oben, danach `http://<host>:3230` öffnen. Die Datei holt das Image von `ghcr.io/gbomacfly/groovelint`, `gbomacfly/groovelint` ist hier dasselbe Image.

Der Benutzer in `docker-compose.yaml` (1000:1000) muss `config` und `backup` schreiben und die Musik lesen können. Die Musik ist nur lesend eingebunden, bis du groovelint erlaubst, Dateien zu ändern.

**Ohne Passwort kann jeder in deinem Netz groovelint benutzen.** Setz eins unter *Einstellungen → Anmeldung*.

`latest` ist die neueste Version, `X.Y.Z` eine feste, `X.Y` deren neueste Korrektur. Mit `-rclone` am Ende, etwa `latest-rclone`, ist [rclone](https://rclone.org) dabei, für Backups auf SFTP, S3 und viele andere Ziele. Für amd64 und arm64.

[Deutsche Anleitung](https://gbomacfly.github.io/groovelint/de/) · [Changelog](https://github.com/gbomacfly/groovelint/blob/main/CHANGELOG.de.md)

Der Code stammt komplett von einer KI (Claude, Anthropic) und wurde nicht Zeile für Zeile von einem Menschen geprüft. Lizenz: Apache-2.0.
