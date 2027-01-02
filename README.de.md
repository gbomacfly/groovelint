<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
    <img src="docs/images/logo-light.svg" alt="groovelint" width="420">
  </picture>
</p>

**Deine Musiksammlung, in Ordnung.** Prüfen, taggen, sortieren, ergänzen und an Player und DJ-Software weitergeben.

[![CI](https://github.com/gbomacfly/groovelint/actions/workflows/ci.yml/badge.svg)](https://github.com/gbomacfly/groovelint/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/gbomacfly/groovelint)](https://github.com/gbomacfly/groovelint/releases)
[![crates.io](https://img.shields.io/crates/v/groovelint.svg)](https://crates.io/crates/groovelint)
[![Docker](https://img.shields.io/badge/ghcr.io-groovelint-blue.svg?logo=docker&logoColor=white)](https://github.com/gbomacfly/groovelint/pkgs/container/groovelint)
[![Docker Hub](https://img.shields.io/badge/Docker%20Hub-gbomacfly%2Fgroovelint-blue.svg?logo=docker&logoColor=white)](https://hub.docker.com/r/gbomacfly/groovelint)
[![Anleitung](https://img.shields.io/badge/Anleitung-online-0b6b5d)](https://gbomacfly.github.io/groovelint/)
[![Rust](https://img.shields.io/badge/made%20with-Rust-b7410e?logo=rust)](Cargo.toml)
[![Sprachen](https://img.shields.io/badge/Sprachen-Deutsch%20%7C%20English-555)](docs/TRANSLATING.de.md)
[![Lizenz](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

[English](README.md) · **Deutsch**

groovelint ist eine selbst gehostete Web-App, die sich um deine Musiksammlung kümmert. Es findet, was nicht stimmt,
behebt es nach einer Vorschau, ergänzt, was fehlt, legt neue Musik an ihren Platz und sagt deinen Playern Bescheid.
Angefangen hat es als Linter, daher der Name.

<p align="center">
  <img src="docs/images/de/demo.gif" alt="Ein paar Sekunden groovelint: Ein Problem wird nach einer Vorschau behoben, eine Datei umbenannt, die Suche findet ein Album" width="960">
</p>

| | |
|---|---|
| **Prüfen** | 17 Regeln für Tags, Cover, Nummerierung, Schreibweisen, defekte Dateien und mehr, jede abschaltbar oder pro Ordner ausnehmbar |
| **Beheben** | ein Klick für viele Probleme, Tag-Editor für Tausende Dateien, Genres, Cover, Umbenennen, Suchen und Ersetzen |
| **Ergänzen** | Abgleich mit MusicBrainz, Erkennen am Klang, Cover aus dem Netz, BPM und Tonart |
| **Aufräumen** | in Ordner nach deiner Vorlage sortieren, Duplikate am Klang finden, falsche FLACs entlarven |
| **Automatisch** | Eingangsordner für neue Musik, Aktionsgruppen, Backups, Benachrichtigungen, API |
| **Fragen** | Claude oder einen anderen Assistenten über [MCP](docs/GUIDE.de.md#mcp) verbinden: Er sieht nach und bereitet Änderungen vor, du entscheidest |
| **Nutzen** | Suche, Statistik, Seiten für Künstler und Alben, Player, Playlists, die sich selbst füllen, Kopien für USB-Sticks und DJ-Laufwerke |
| **DJs** | erhält Cue-Punkte und Beatgrids von Traktor und Serato, setzt Load-Marker für Traktor, erklärt Felder anderer Programme |
| **Verbinden** | Plex, Jellyfin, Emby, Navidrome, Lidarr, Music Assistant, Kodi, Lyrion, MPD, Prowlarr, Tdarr, Home Assistant |

## Warum groovelint

- **Nichts geht verloren.** Jede Änderung lässt sich zurücknehmen, auch Wochen später, und Werkzeuge für viele Dateien zeigen vorher eine Vorschau. Die neue Datei entsteht neben der
  alten, wird mit ihr verglichen und nimmt in einem Schritt ihren Platz ein. Fällt mittendrin der Strom aus, bleibt eine ganze Datei.
- **Was es nicht kennt, lässt es in Ruhe.** In MP3-Dateien bleibt alles außer dem geänderten Feld Byte für Byte gleich.
- **Schnell.** 50.000 Tracks sind in Sekunden eingelesen, beim nächsten Mal in weniger als einer, siehe [Benchmarks](#benchmarks).
- **Privat.** Liest nur, bis du Änderungen erlaubst, schickt nichts ins Internet, bis du es einschaltest, kein Konto, kein Tracking.
- **Klein.** Ein Programm, in dem alles steckt, ohne weitere Dienste und ohne Datenbankserver. Im Standard-Image ist nur das.
- **Man muss nicht suchen.** Jede Seite hat ihr Kapitel der Anleitung, auf Deutsch und Englisch, auch offline.
- **Nur, was du willst.** Jede Funktion ist abschaltbar, beim ersten Start fragt ein Assistent.
- **Alle gängigen Formate, lesen und schreiben:** MP3, FLAC, M4A, Ogg Vorbis, Opus, WAV, AIFF, AAC, APE, Musepack, WavPack,
  DSF und DFF.

> [!NOTE]
> Die Idee stammt von [bliss](https://www.blisshq.com/); groovelint ist ein eigenständiges Projekt und enthält keinen Code davon.
> Was als Nächstes kommt: [Roadmap](docs/ROADMAP.de.md) und [Meilensteine](https://github.com/gbomacfly/groovelint/milestones).

<details>
<summary>Mehr Bilder</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/de/problems-dark.png">
  <img src="docs/images/de/problems-light.png" alt="Liste von Alben mit Problemen wie fehlenden Covern, Lücken in der Nummerierung und verschiedenen Schreibweisen">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/de/files-dark.png">
  <img src="docs/images/de/files-light.png" alt="Dateibrowser mit Trackliste, Cover und Feldern für die Tags">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/de/matching-dark.png">
  <img src="docs/images/de/matching-light.png" alt="Vergleich eines Albums mit MusicBrainz, mit Bewertung und Gründen">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/de/album-dark.png">
  <img src="docs/images/de/album-light.png" alt="Seite eines Albums mit Cover, einem Problem mit Knopf zum Beheben und allen Tracks">
</picture>

</details>

> [!WARNING]
> **Komplett „vibe-gecoded“.** Code, Tests und dieses README stammen von einer KI
> (Claude, Anthropic). **Kein Mensch hat den Code Zeile für Zeile geprüft.** Nutzung auf
> eigene Gefahr, siehe [LICENSE](LICENSE).

## Installation

**Docker Compose** (amd64 und arm64):

```sh
mkdir -p groovelint/config groovelint/backup && cd groovelint
curl -fsSLO https://raw.githubusercontent.com/gbomacfly/groovelint/main/docker-compose.yaml
vim docker-compose.yaml   # Musikordner eintragen
docker compose up -d
```

Danach `http://<host>:3230` öffnen. Der Benutzer in `docker-compose.yaml` (1000:1000) muss
`config` und `backup` schreiben und die Musik lesen können. Die Musik ist nur lesend eingebunden.
Wie groovelint Dateien ändern darf, steht unter [Dateien ändern](#dateien-ändern).

Dieselben Images gibt es auf [Docker Hub](https://hub.docker.com/r/gbomacfly/groovelint): `gbomacfly/groovelint`.

> [!IMPORTANT]
> Ohne Passwort kann jeder in deinem Netz groovelint benutzen. Setz eins unter
> *Einstellungen → Anmeldung*.

**Proxmox VE, Unraid, TrueNAS, Portainer:** Skript, Vorlage und Anleitung stehen in der
[Anleitung](docs/GUIDE.de.md#proxmox-unraid-und-truenas).

**Home Assistant:** Es gibt eine [App](docs/GUIDE.de.md#home-assistant), die groovelint darin laufen lässt, und eine
[Integration](https://github.com/gbomacfly/ha-groovelint), die seine Zahlen als Entitäten zeigt.

**Ohne Docker:**

| | |
|---|---|
| Mac | `brew install gbomacfly/tap/groovelint` |
| Debian, Ubuntu, Proxmox-Container | `apt install groovelint` aus der [Paketquelle](https://github.com/gbomacfly/apt), siehe unten |
| Mit Rust | `cargo binstall groovelint` holt das fertige Programm, `cargo install --locked groovelint` kompiliert es (braucht einen C-Compiler) |
| Alles andere | Programme für Linux und macOS aus den [Releases](https://github.com/gbomacfly/groovelint/releases) |

Danach startet es `groovelint serve ~/Music`, und `http://127.0.0.1:3230` öffnet es. Unter Debian und
Ubuntu ist ein systemd-Dienst dabei, und Updates kommen mit `apt upgrade`. Die Paketquelle ist dieselbe wie für
[WatchYourLAN](https://github.com/gbomacfly/WatchYourLAN) und [rbtop](https://github.com/gbomacfly/rbtop): Hast du sie schon, beginne bei `apt update`.

```sh
sudo install -d -m 755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/gbomacfly.asc https://gbomacfly.github.io/apt/gbomacfly.asc
sudo curl -fsSLo /etc/apt/sources.list.d/gbomacfly.sources https://gbomacfly.github.io/apt/gbomacfly.sources
sudo apt update && sudo apt install groovelint
sudo vim /etc/default/groovelint   # dein Musikordner, und wer die Web-UI öffnen darf
sudo systemctl enable --now groovelint
```

Der Dienst läuft als Benutzer `groovelint`. Der muss deine Musik lesen können, und schreiben, wenn groovelint Dateien ändern
soll. Für einen anderen Benutzer: `sudo systemctl edit groovelint` und dort `[Service]` und `User=name` eintragen. Die Datenbank
liegt in `/var/lib/groovelint` und bleibt, wenn du das Paket entfernst. Ohne die Paketquelle
installierst du das `.deb` aus den [Releases](https://github.com/gbomacfly/groovelint/releases), auch bei jedem Update.

## Im Vergleich

Jedes dieser Programme kann etwas anderes gut, und die meisten vertragen sich mit groovelint.

| | groovelint | [Picard](https://picard-docs.musicbrainz.org/en/about_picard/introduction.html) | [beets](https://beets.readthedocs.io/en/stable/plugins/index.html) | [Mp3tag](https://www.mp3tag.de/en/) | [Lidarr](https://lidarr.audio/) | [bliss](https://www.blisshq.com/) |
|---|---|---|---|---|---|---|
| Weboberfläche | ja | – | Plugin, experimentell | – | ja | ja |
| Prüft die ganze Sammlung nach Regeln | ja | – | teilweise, mit Plugins | – | – | ja |
| Tags aus MusicBrainz | ja | ja | ja | ja | – | – |
| Erkennt Musik am Klang | ja | ja | Plugin | – | – | – |
| Cover aus dem Netz | ja | ja | Plugin | ja | – | ja |
| Benennt Dateien nach Muster | ja | ja | ja | ja | ja | ja |
| Findet Duplikate | am Klang | nein | Plugin | – | – | – |
| Sagt Playern Bescheid | ja | – | Plugins | – | – | – |
| Beschafft neue Musik | auf Klick, mit [Prowlarr](docs/GUIDE.de.md#prowlarr) | – | – | – | ja, auch von selbst | – |

„–“ heißt: Auf der verlinkten Seite steht nichts davon, Stand 27.12.2026. Stimmt etwas nicht (mehr)? [Sag Bescheid](https://github.com/gbomacfly/groovelint/issues/new/choose).

Kurz: **Picard**, wenn du für jedes Album die genaue Veröffentlichung von Hand wählen willst. **beets**, wenn du auf der
Kommandozeile zu Hause bist und gern selbst baust. **Mp3tag** für schnelle Arbeit an ein paar Dateien am Schreibtisch.
**Lidarr**, wenn neue Alben von selbst kommen sollen; groovelint kann [daneben arbeiten](docs/GUIDE.de.md#lidarr). **groovelint**, wenn du
eine große Sammlung auf einem Server hast und sie in Ordnung bleiben soll.

## Benchmarks

50.012 Tracks in 4.119 Alben, auf zwei Kernen eines gemieteten Servers (Xeon, 2,1 GHz):

| | |
|---|---|
| Erster Scan, alle Tags und Cover | 1,6 s |
| Erneuter Scan ohne Änderungen | 0,3 s |
| Alle Regeln prüfen | 0,3 s |
| Seite mit allen Problemen | 1 ms |
| Dateibrowser, nach Genre gruppiert | 17 ms |
| Suche über alles | 0,14 s |
| Speicher des Servers nach alldem | 80 MB |
| Datenbank | 13 MB |

Das sind künstliche Dateien mit wenig Ton, die schon im Cache des Systems lagen. Die Zahlen zeigen also, was groovelint selbst
braucht. Bei echter Musik wartet der erste Scan vor allem auf das Laufwerk. Selbst messen: `bench/scan.sh 50000`.

## Benutzung

Die Web-UI erklärt die **[Anleitung](https://gbomacfly.github.io/groovelint/de/)**, auch
[auf GitHub](docs/GUIDE.de.md). Auf der Kommandozeile:

```sh
groovelint serve /pfad/zur/musik         # Web-UI auf http://127.0.0.1:3230
groovelint scan /pfad/zur/musik          # nur neue und geänderte Dateien lesen
groovelint check /pfad/zur/musik         # scannen und alle Probleme auflisten
groovelint check                         # noch einmal, liest nur Geändertes
groovelint check --json > bericht.json
groovelint check --no-scan | less        # Ergebnis des letzten Scans
groovelint libraries                     # bekannte Musikordner
groovelint forget /pfad/zur/musik        # einen aus der Datenbank entfernen
groovelint export "USB stick" --dry-run  # siehe Anleitung
groovelint config                        # Konfigurationsdatei auf Fehler prüfen
groovelint backup                        # sofort; "restore DATEI" spielt eins zurück
groovelint mcp --url http://<host>:3230  # verbindet einen Assistenten auf diesem Rechner
```

Exit-Codes: `0` keine Probleme, `1` Probleme gefunden, `2` Fehler. Die Datenbank ist
`~/.local/share/groovelint/groovelint.db`; ändern mit `--db` oder `GROOVELINT_DB`.

| Prüfung | Findet |
|---|---|
| `unreadable` | beschädigte Dateien, deren Tags sich nicht lesen lassen |
| `damaged` | beschädigte oder abgeschnittene Dateien, gefunden von der Seite *Qualität* oder von Tdarr |
| `tag-missing` | kein Titel, Künstler, Album, Datum oder Genre; kein Album-Künstler bei mehreren Künstlern; keine Tracknummer bei mehreren Tracks |
| `tag-inconsistent` | verschiedene Albumtitel oder Album-Künstler innerhalb eines Albums |
| `tag-case` | die meisten Titel eines Albums in GROSSBUCHSTABEN oder ganz klein geschrieben (aus, bis du es einschaltest) |
| `whitespace` | Leerzeichen am Anfang oder Ende von Tags |
| `html-entity` | HTML-Code wie `&amp;` in Tags |
| `disc-missing` | nur ein Teil der Tracks hat eine Disc-Nummer |
| `track-missing` | Lücken in der Nummerierung oder weniger Tracks als in den Tags angegeben, wenn mindestens das halbe Album da ist |
| `track-duplicate` | dieselbe Tracknummer doppelt |
| `cover-small` | das beste Cover ist kleiner als 300 Pixel |
| `genre-merged` | schon einmal zusammengeführte Genres, die wieder auftauchen |
| `genre-unknown` | Genres, die nicht in deiner Liste stehen (aus, bis du eine anlegst) |
| `filename-hidden` | unsichtbare Zeichen in Datei- oder Ordnernamen |
| `cue-wrong` | das Cue-Sheet eines Albums in einer Datei nennt eine andere Datei, z. B. die WAV-Datei von früher |
| `path-wrong` | Dateien, die nicht dort liegen, wo deine Pfadvorlage sie hinlegt (aus, bis du sie unter *Sortieren* einschaltest) |
| `cover-missing` | weder Cover-Datei (`cover`, `folder`, `front`, `album`) noch eingebettetes Bild |

Ein Album ist ein Ordner; Disc-Ordner wie `CD 01` gehören zum Album darüber.
Einzelne Tracks ohne gemeinsames Album zählen als lose Tracks.

## Dateien ändern

Standardmäßig aus. Zum Einschalten in `docker-compose.yaml` das `:ro` beim Musikordner entfernen,
sicherstellen, dass der Benutzer dort schreiben darf, und den Ordner unter *Einstellungen → Regeln und Dateien* anhaken. Für Ordner, deren Tags ein anderes Programm wie Lidarr verwaltet,
bleibt es besser aus.

- Nichts ändert sich ohne Vorschau, außer du richtest einen *Eingang* oder automatisches Sortieren ein. *Änderungen* listet alles auf und macht es rückgängig.
- Die neue Datei entsteht neben dem Original, wird damit verglichen und ersetzt es erst
  dann in einem Schritt. Würde sich mehr als das gewünschte Feld ändern, bleibt das Original.
- In MP3-Dateien bleibt alles andere Byte für Byte gleich, auch die Daten von Traktor und
  Serato.
- Alle Formate lassen sich ändern: MP3, FLAC, M4A, Ogg Vorbis, Opus, WAV, AIFF, AAC, APE,
  Musepack, WavPack, DSF und DFF.
- Mit Begründung abgelehnt werden: Dateien mit Hardlinks, beschädigte Dateien und solche, die
  sich inzwischen geändert haben. ID3v2.2 muss erst umgewandelt werden, das macht *ID3-Version*.

Das Programm ist noch jung: Halte ein Backup bereit.

**Genres** führt mehrere Genres zu einem zusammen und merkt es sich für neue Dateien.
**Dateinamen** ergänzt fehlende Tags aus Namen wie `Avoure - Aura.mp3`; Muster können auch
Ordner enthalten: `<genre>/<artist>/<album>/<track> - <title>`. `<skip>` steht für Text, der
wegbleibt.

**Bibliothek** hat eine Seite für jeden Künstler, jedes Album und jedes Genre mit dem, was du davon hast.
Auf Wunsch zeigt sie auch, was MusicBrainz und Wikipedia wissen. Mehr in der
[Anleitung](docs/GUIDE.de.md#bibliothek).

**Dateien** ist ein Dateibrowser mit Tag-Editor: Dateien mit Maus oder Tastatur wählen, rechts
die Tags ändern, mit einem Klick zurücknehmen. Werkzeuge für viele Dateien: Suchen und Ersetzen,
Groß- und Kleinschreibung, Aufräumen, Felder kopieren und zusammensetzen, Tracks nummerieren, Dateien nach ihren Tags benennen.
Mit dem Player kannst du sie anhören.

**Aktionen** sind mehrere dieser Schritte unter einem Namen, mit einer Vorschau und einem Undo.

**ID3v1 und ID3v2** lassen sich bei jeder Änderung oder von Hand abgleichen, in jede Richtung.

**Sortieren** verschiebt Dateien in Ordner, die aus ihren Tags entstehen, mit Vorlagen für Alben, mehrere
Discs, Compilations und Einzeltracks. Cover, Songtexte und Booklets kommen mit, Playlists und
Cue-Sheets bekommen die neuen Pfade. Mehr in der [Anleitung](docs/GUIDE.de.md#dateien-sortieren).

**Suche** oben auf jeder Seite (Taste `/`) findet Künstler, Alben, Titel, Genres, Playlists, Einstellungen und Hilfe.

**Eingang** ist der Consume-Ordner für neue Musik, auch auf einem anderen Laufwerk: Was in einem Ordner landet, bekommt Tags aus dem Dateinamen, deine Genres und auf
Wunsch die Daten von MusicBrainz und kommt an seinen Platz. Unklares wartet auf dich. Siehe
[Anleitung](docs/GUIDE.de.md#eingang).

**Benachrichtigungen** melden dir über Apprise (Telegram, Signal, ntfy, E-Mail und viele mehr) oder einen Webhook,
was einsortiert wurde, was unklar ist und was nicht geklappt hat. Siehe
[Anleitung](docs/GUIDE.de.md#benachrichtigungen).

**Andere Programme** erfahren von Änderungen: Plex, Jellyfin, Emby, Navidrome, Lidarr, Music Assistant, Kodi, Lyrion
und MPD lesen die Dateien danach neu. Lidarr kann außerdem neue Musik melden, und Dateien, die es verwaltet, bleiben
an ihrem Ort. Siehe [Anleitung](docs/GUIDE.de.md#andere-programme).

**Tdarr** findet beschädigte Dateien und wandelt WAV, AIFF und andere in FLAC um. groovelint sichert die Originale,
bis es den Ton Sample für Sample verglichen hat, und stellt verlorene Tags und Cover wieder her. Siehe
[Anleitung](docs/GUIDE.de.md#tdarr).

**Datenbank** zeigt, was Platz braucht, und räumt einmal am Tag auf, ohne etwas aufzugeben, das sich zurücknehmen lässt,
außer du willst das. Siehe [Anleitung](docs/GUIDE.de.md#datenbank).

**Hilfe** oben auf jeder Seite öffnet das passende Kapitel der Anleitung, auch ohne Internet.

**Playlists** zeigt, ändert und repariert M3U-, M3U8-, PLS- und XSPF-Dateien und hat Smart
Playlists, die sich nach Regeln selbst füllen. **Export** erstellt Listen als CSV, Webseite oder JSON und hält Kopien
für DJ-Software, USB-Sticks und Autoradios aktuell. Kopien für DJ-Software behalten Platz und Cue-Punkte. Mehr in der [Anleitung](docs/GUIDE.de.md#playlists).

**Matching** vergleicht ganze Alben mit MusicBrainz, nennt die Gründe und übernimmt, was du auswählst.
**Am Klang erkennen** macht das für Dateien ohne Tags. Siehe [Anleitung](docs/GUIDE.de.md#matching).

**Cover** findet Cover online, übernimmt ein Cover aus demselben oder einem anderen Album oder ein hochgeladenes
Bild, für die Bilddatei im Ordner und für die Tags. Alte Cover bleiben fürs Undo in der
Datenbank, sie wächst also mit jedem geänderten Cover.

## Backup

Ist wie in `docker-compose.yaml` ein Ordner als `/backup` eingebunden, sichert groovelint jede Nacht
die Datenbank mit der ganzen Undo-Historie, alten Covern, Ausnahmen und Einstellungen. Behalten
werden die letzten 7 Tage, 4 Wochen und 6 Monate. Zeit, Anzahl und Ziele stehen unter
*Einstellungen → Backup*.

**Externe Ziele** wie SFTP, S3, WebDAV, SMB oder Google Drive laufen über
[rclone](https://rclone.org). Das steckt nur im Image `ghcr.io/gbomacfly/groovelint:latest-rclone`.
SFTP und S3 richtest du in der Web-UI ein, alles andere einmalig mit
`docker exec -it groovelint rclone config`. Server mit SCP bieten fast immer auch SFTP an.

```sh
docker exec groovelint /groovelint backup      # sofort, z. B. aus einem eigenen Cronjob
docker compose stop                            # vor dem Wiederherstellen anhalten
docker compose run --rm groovelint restore /backup/groovelint-20261223T023000Z.tar.gz
docker compose up -d
```

Beim Wiederherstellen bleiben die bisherigen Dateien unter anderem Namen erhalten. Mit rclone
geht es auch direkt vom Ziel: `restore ziel:ordner/datei`. Nicht im Backup sind deine Musik,
Passwörter und die Zugangsdaten externer Ziele (`rclone.conf`). Keys für AcoustID sind drin, denn sie
gehören zu den Einstellungen.

## Login

Optional, unter *Einstellungen → Anmeldung*: ein Passwort oder ein Dienst mit OpenID Connect wie
[Authentik, Authelia oder Keycloak](docs/GUIDE.de.md#anmeldung-mit-openid-connect). Das Passwort kann auch von außen kommen:
`GROOVELINT_PASSWORD_FILE` oder `GROOVELINT_PASSWORD`. Vergessen? `login.json` neben der Datenbank
löschen und neu starten.

## API

Skripte und andere Programme wie Home Assistant bekommen unter `/api/v1/` Ergebnisse und starten Aufgaben. Schlüssel mit
Rechten gibt es unter *Einstellungen → API*, Beispiele in der [Anleitung](docs/GUIDE.de.md#api), und alles beschreibt
[docs/openapi.json](docs/openapi.json):

```sh
curl -H 'Authorization: Bearer SCHLÜSSEL' http://<host>:3230/api/v1/summary
```

## Assistenten (MCP)

Claude und andere Assistenten können die Sammlung ansehen und Änderungen als Vorschau vorbereiten; anwenden kannst nur du, außer
du willst es anders. *Einstellungen → MCP* legt einen Schlüssel an und zeigt, was du eintragen musst, mehr dazu in der
[Anleitung](docs/GUIDE.de.md#mcp):

```sh
claude mcp add --transport http groovelint http://<host>:3230/mcp --header "Authorization: Bearer SCHLÜSSEL"
```

## Konfiguration

`groovelint.toml` neben der Datenbank (im Container: `/config`). Alles lässt sich auch in
der Web-UI einstellen. Alle Einträge sind optional; das sind die Standardwerte, dazu
Beispiele für Ausnahmen. Auch die Export-Profile stehen dort, als `[[export]]`:

```toml
version = 1                       # Format dieser Datei, darum kümmert sich groovelint
disabled = []                     # abgeschaltete Regeln, z. B. ["cover-small"]
required_tags = ["title", "artist", "album", "album artist", "date", "genre", "track number"]
always_album_artist = false       # true: auch wenn alle Tracks denselben Künstler haben
min_album_percent = 50            # track-missing nur, wenn so viel vom Album da ist
min_cover_pixels = 300
check_case = false                # true: Regel tag-case
genres = []                       # erlaubte Genres, leer = alle

writable = []                     # Musikordner, in denen geändert werden darf
features_off = []                 # "library", "statistics", "files", "genres", "file_names", "matching", "covers", "nfo", "analysis", "duplicates", "quality", "sort", "listen", "playlists", "export", "fixes", "actions", "inbox", "backup", "api", "mcp"
id3v1 = "off"                     # bei jeder Änderung: "to_v1", "to_v2", "both" oder "remove"

[online]                          # Infos aus dem Netz
enabled = false                   # true: MusicBrainz und Wikipedia fragen
language = "en"                   # Sprache der Texte, z. B. "de"
musicbrainz = "https://musicbrainz.org"   # oder ein eigener Mirror
refresh_days = 30                 # nach dieser Zeit neu fragen; 0: nur von Hand
refresh = false                   # true: auch im Hintergrund
covers = []                       # wer nach Covern gefragt wird: "musicbrainz", "deezer", "itunes"
acoustid_key = ""                 # um Musik am Klang zu erkennen: Key des Programms
acoustid_user = ""                # und dein eigener, beide kostenlos von acoustid.org

[matching]                        # was beim Matching von MusicBrainz kommt
replace = ["title", "artist", "album", "album_artist", "numbers", "date", "ids"]   # ersetzt deine Tags
fill = ["label"]                  # nur wo noch nichts steht
first_date = false                # true: Datum der Erstausgabe
names = "as_released"             # oder "my_script" (Kino statt Кино) oder "my_language"; siehe [online] language

[sort]                            # was in [ ] steht, fällt weg, wenn das Feld leer ist
album = "<genre>/<album artist>/<album>[ (<year>)]/<track> - <title>"
multidisc = "<genre>/<album artist>/<album>[ (<year>)]/CD <disc>/<track> - <title>"
compilation = "<genre>/Various Artists/<album>[ (<year>)]/[<disc>-]<track> - <artist> - <title>"
single = "<genre>/<artist>/<artist> - <title>"
album_from_percent = 50           # weniger vom Album vorhanden: Einzeltracks
check = false                     # true: Regel path-wrong
new_files = false                 # true: neue Dateien nach jedem Scan einsortieren
after_changes = false             # true: Dateien verschieben, wenn sich ihre Tags ändern

[playlists]
folder = "Playlists"              # für neue, im Musikordner
format = "m3u8"                   # "m3u8", "m3u", "pls", "xspf"

[[playlists.automatic]]           # eine Smart Playlist; bequemer in der Web-UI
name = "New Techno"
sort = "added"
descending = true
limit = 100                       # 0: alle, auch bei den nächsten drei
minutes = 0
megabytes = 0
per_artist = 2
random = false                    # true: jeden Tag andere Reihenfolge
file = true                       # false: nur für Exporte
rules = [{ field = "genre", is = "equal", value = "Techno; House" }, { field = "added", is = "at_most", value = "30" }]

[backup]
every = "day"                     # oder "week" (sonntags), "never"
time = "03:30"                    # in der Zeitzone TZ
keep_days = 7
keep_weeks = 4
keep_months = 6
remotes = []                      # Ziele von rclone, z. B. ["nas:backup/groovelint"]
# folder = "/backup"              # statt GROOVELINT_BACKUP

[genre_map]                       # alt = neu; änderbar unter Genres
"Hip-Hop" = "Hip Hop"

[[action_group]]                  # füllt die Seite Actions
name = "Neue Musik aufräumen"
steps = [
  { do = "clean" },
  { do = "replace", find = "ft.", with = "feat.", whole_words = true },
  { do = "copy", from = "artist", to = "album_artist", only_empty = true },
]

[[inbox]]                         # bequemer in der Web-UI
folder = "Inbox/Techno"
quiet_minutes = 5
names = true                      # Tags aus den Dateinamen ergänzen
pattern = ""                      # leer: automatisch
genre = "Techno"                  # für Dateien ohne Genre
group = "Neue Musik aufräumen"
sound = false                     # Dateien ohne Namen am Klang erkennen
musicbrainz = false
sort = "own"                      # oder "genre", "artist", "plex", "lidarr", "stay"
unclear = "Inbox/_unclear"        # leer: sie bleiben liegen

[notify]                          # einfacher in der Oberfläche
bundle_minutes = 5                # was in dieser Zeit passiert, wird eine Nachricht
language = "de"
address = "http://192.168.1.10:3230" # von groovelint, für Links; leer: keine

[[notify.target]]
name = "Handy"
kind = "apprise"                  # oder "webhook"
url = "http://apprise:8000/notify/groovelint"
services = []                     # nur falls in Apprise keine gespeichert sind, etwa "ntfy://ntfy.sh/thema"
events = ["sorted", "unclear", "problem", "backup_failed"]

[connect]                         # einfacher in der Oberfläche
wait_seconds = 60                 # so lange darf sich nichts geändert haben, bevor es andere erfahren
fixed = ["/music/Lidarr"]         # in diesen Ordnern wird nichts verschoben

[[connect.program]]
name = "Plex"
kind = "plex"                     # oder jellyfin, emby, subsonic, lidarr,
                                  # music_assistant, lyrion, kodi, mpd, webhook
url = "http://plex:32400"
secret = "x"                      # Token, API-Schlüssel oder Passwort; "user", wo nötig
folders = [{ here = "/music", there = "/data/music" }]

[prowlarr]                        # einfacher in der Oberfläche
url = "http://prowlarr:9696"
key = "x"
page = ""                         # Adresse für den Browser, falls es eine andere ist
client = 0                        # ID seines Download-Clients; 0: Prowlarr entscheidet
prefer = "any"                    # oder "flac", "mp3"
max_mb = 2000                     # 0: keine Grenze
categories = [3000]

[tdarr]                           # einfacher in der Oberfläche
url = "http://tdarr:8265"
key = ""                          # nur, wenn Tdarr eine Anmeldung hat
folders = [{ here = "/music", there = "/media/music" }]
check = ""                        # ID der Bibliothek, die auf Schäden prüft; leer: aus
check_new = true
convert = ""                      # ID der Bibliothek, die umwandelt; leer: aus
formats = ["wav", "aiff", "aif"]  # oder "ape", "wv"

[tidy]                            # einfacher in der Oberfläche
automatic = true                  # einmal am Tag
preview_days = 30                 # nicht angewendete Vorschauen gehen nach so vielen Tagen; 0: nie
undo_days = 0                     # nach so vielen Tagen lassen sich Änderungen nicht mehr zurücknehmen; 0: immer
undo_megabytes = 0                # die ältesten gehen, wenn die Undo-Daten größer sind; 0: keine Grenze

[analysis]                        # einfacher in der Oberfläche
bpm = true                        # wonach gesucht wird
key = true
automatic = false                 # neue Dateien nach jedem Scan anhören
lowest_bpm = 88                   # von hier bis zum Doppelten
by_genre = true                   # Drum and Bass schnell, Hip-Hop langsam, egal was der Bereich sagt
decimals = true                   # 127.97 statt 128
notation = "musical"              # Am; oder "camelot": 8A, "open_key": 1m

[duplicates]                      # einfacher in der Oberfläche
automatic = false                 # neue Dateien nach jedem Scan anhören
folders = []                      # Dateien in diesen Ordnern bleiben zuerst
formats = []                      # diese Dateitypen bleiben zuerst, etwa "aiff"; leer: der bessere Klang
trash_days = 0                    # der Papierkorb löscht nach so vielen Tagen endgültig, mindestens 7; 0: nie

[quality]                         # einfacher in der Oberfläche
automatic = false                 # neue Dateien nach jedem Scan prüfen
min_bitrate = 160                 # MP3 darunter auflisten, andere unter zwei Dritteln davon; 0: keine

[nfo]                             # einfacher in der Oberfläche
albums = true                     # album.nfo
artists = true                    # artist.nfo
replace = false                   # true: auch Dateien ersetzen, die andere geschrieben haben
automatic = false                 # nach jedem Scan schreiben und erneuern

[look]
colors = "green"                  # green, blue, violet, orange, red, gray, contrast oder own

[look.light]                      # nur für own; alles andere ergibt sich aus diesen vier
background = "#f5f7f6"
card = "#ffffff"
text = "#1a2423"
accent = "#0b6b5d"

[look.dark]
background = "#111817"
card = "#1a2322"
text = "#e4ebe9"
accent = "#5cc9b5"

[[ignore]]                        # alles unterhalb dieses Ordners
folder = "Techno/Meine Mixe"

[[ignore]]                        # eine Regel für einen Künstler
artist = "The Hacker"
rule = "cover-missing"
```

### Umgebungsvariablen

Für `docker-compose.yaml`. Auf der Kommandozeile gibt es die meisten auch als Option, siehe
`groovelint serve --help`.

| Variable | Bedeutung | Im Image |
|---|---|---|
| `GROOVELINT_HOSTS` | Namen, unter denen es ohne Passwort geöffnet werden darf, z. B. `music.example.org`; mehrere mit Komma, siehe [Anleitung](docs/GUIDE.de.md#hinter-einem-reverse-proxy) | – |
| `GROOVELINT_PASSWORD`, `GROOVELINT_PASSWORD_FILE` | Passwort fürs Login; in der Web-UI ist es dann nicht änderbar | – |
| `GROOVELINT_BASE_PATH` | Pfad, unter dem ein Reverse Proxy es anbietet, z. B. `/groovelint` | – |
| `GROOVELINT_OIDC_CA_FILE` | Zertifikate deiner eigenen CA, für die [Anmeldung mit OpenID Connect](docs/GUIDE.de.md#anmeldung-mit-openid-connect) | – |
| `GROOVELINT_SCAN_HOURS` | Stunden zwischen zwei Scans, 0: nur auf Wunsch | `6` |
| `GROOVELINT_SETTLE_SECONDS` | wie lange eine neue Datei unverändert sein muss, bevor sie sortiert wird | `60` |
| `GROOVELINT_INBOX_SECONDS` | wie oft in den Eingängen nachgesehen wird, für Netzlaufwerke, die Änderungen nicht melden; 0: nie | `300` |
| `GROOVELINT_BACKUP` | Ordner für Backups | `/backup` |
| `GROOVELINT_DB` | Datenbank; alles andere liegt daneben | `/config/groovelint.db` |
| `GROOVELINT_CONFIG` | Konfigurationsdatei | `/config/groovelint.toml` |
| `GROOVELINT_LISTEN` | Adresse und Port | `0.0.0.0:3230` |
| `TZ` | Zeitzone für die Backups | UTC |

### Sprache

Die Web-UI gibt es auf Deutsch und Englisch, umschaltbar im Menü unter *Einstellungen*. Weitere Sprachen und eigene
Wörter kommen aus Dateien im Ordner `locales` neben der Konfiguration, siehe [Übersetzen](docs/TRANSLATING.de.md).
Übersetzungen sind willkommen, dafür braucht es kein Rust.

## Sicherheit

[SECURITY.de.md](SECURITY.de.md) beschreibt, wie du Probleme meldest und worauf du beim
Betrieb achten solltest. Setz ein Passwort, bevor andere groovelint erreichen, und stell es nicht direkt ins Internet.

## Entwicklung

Hilfe ist willkommen, auch ohne Programmieren: siehe [CONTRIBUTING.de.md](CONTRIBUTING.de.md). Fragen und Ideen gehören in
die [Discussions](https://github.com/gbomacfly/groovelint/discussions), Deutsch ist dort völlig in Ordnung.

```sh
cargo test --workspace --release
bench/probe.sh 10000      # reine Lesegeschwindigkeit der Tags
bench/scan.sh 50000       # Scan und Prüfung
bench/bliss.sh 10000      # bliss auf derselben Bibliothek, braucht Docker
```

Testbibliothek mit bekannten Fehlern; `manifest.json` darin listet alle auf:

```sh
cargo run --release -p groovelint-testlib -- generate /tmp/lib --tracks 1000
```

| Crate | Zweck |
|---|---|
| `groovelint` | das Programm |
| `groovelint-core` | Scanner, Datenbank, Alben, Prüfungen |
| `testlib` | Testbibliotheken und Lese-Benchmark |

Dateien mit kaputten und seltenen Tags gibt es in
[jamp3-testfiles](https://github.com/ffalt/jamp3-testfiles) und
[id3-test-files](https://github.com/miniBill/id3-test-files). Das hier ändert Kopien davon, nimmt alles
zurück und vergleicht; abgelehnte Dateien sind in Ordnung, `WRONG` nicht:

```sh
git clone --depth 1 https://github.com/ffalt/jamp3-testfiles /tmp/corpus
cargo run --release -p groovelint-core --example corpus -- /tmp/corpus "$(mktemp -d)"
```

Die Testdateien enthalten drei Sekunden Stille und sind damit viel kleiner als echte
Musik. Damit gemessene Geschwindigkeiten sind eine Obergrenze.

## Lizenz

[Apache-2.0](LICENSE). Das Programm enthält [Symphonia](https://github.com/pdeljanov/Symphonia) (MPL-2.0) zum
Dekodieren von Musik, unverändert; der Quellcode liegt dort.
