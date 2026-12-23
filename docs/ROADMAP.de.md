# Roadmap: groovelint

Ein Linter für Musiksammlungen: Regeln festlegen, Bibliothek dagegen prüfen, Abweichungen anzeigen und auf Wunsch reparieren. Dauerhaft, im Hintergrund, mit Web-UI. Idee von [bliss](https://www.blisshq.com/), neu gebaut in Rust, Open Source, ohne Fix-Kontingent.

Stand: 23.12.2026. v0.3.1: Genres und Tags aus Dateinamen fertig. Als Nächstes Cover, dann Tags von Hand (v0.3.x). Offen aus M0: der Vergleich mit bliss

## Was wir besser machen müssen

Aus der Praxis mit bliss, in dieser Reihenfolge:

| Problem | Antwort |
|---|---|
| Zu langsam | Budgets unten, lokale Prüfung getrennt vom Online-Abgleich, IDs statt Suche, später Offline-Index |
| Zu viele falsche Treffer | Vergleich des ganzen Albums statt nur der Namen, Schwellen, Abstand zum zweitbesten Treffer (M5) |
| Manches wird nicht gefunden | Mehrere Suchstufen bis zum Fingerprint, mehrere Quellen, Handzuordnung per URL (M5) |

## Leitplanken

1. **Speed ist ein Feature.** Jede Phase hat Messwerte. Wird ein Budget gerissen, gilt die Phase als nicht fertig.
2. **Nichts anfassen ohne Freigabe.** Standard ist Nur-Prüfen. Schreiben wird pro Regel aktiviert.
3. **Alles rückgängig machbar.** Jede Änderung landet vorher im Journal.
4. **Ein Binary, eine SQLite-Datei.** Kein Redis, kein Postgres, keine JVM.
5. **Eigenständig entwickelt.** bliss ist proprietär. Wir bauen das Prinzip nach, nicht Code, Texte, Logo oder UI.

## Performance-Budgets

Das sind Zielwerte, noch keine Messungen. Referenz: 50.000 Tracks, Lesen von SSD, 4 Kerne.

| Messgröße | Ziel |
|---|---|
| Erstscan (Tags und Cover-Infos) | unter 60 s |
| Folgescan ohne Änderungen | unter 3 s |
| Alle Regeln neu auswerten (ohne Dateizugriff) | unter 1 s |
| Albumliste öffnen, p95 | unter 50 ms |
| RAM im Leerlauf | unter 50 MB |
| RAM beim Erstscan | unter 200 MB |
| Container-Image | unter 30 MB |

**Wo Rust nicht hilft:** MusicBrainz erlaubt im Schnitt rund 1 Anfrage pro Sekunde und IP. 2.000 unbekannte Alben mit je 2 Anfragen dauern damit gut 65 Minuten. Deshalb laufen lokale Prüfung und Online-Abgleich strikt getrennt: Die UI ist sofort nutzbar, der Abgleich tröpfelt mit persistentem Cache im Hintergrund nach.

**Erste Messung (M0):** Reines Auflisten und Tag-Lesen schafft 50.012 synthetische Tracks in 0,8 s (2 Kerne, Dateien im Cache, winzige Audiodaten). Das ist die Obergrenze ohne Datenbank und echte Platten; es zeigt nur, dass die Bibliothek `lofty` nicht der Engpass wird.

**Messung M1:** 50.012 synthetische Tracks, 2 Kerne, Dateien im Cache: Erstscan 1,2 s, Folgescan 0,3 s, Prüfung 0,2 s, höchstens 42 MB RAM. Echte Musik auf Festplatten wird langsamer sein.

**Messung mit echter Musik:** 900 Dateien auf einer stark beschäftigten Festplatte, Cache geleert: 29 s mit 4, 26 s mit 16 und 25 s mit 48 Threads. Mehr Parallelität hilft dort also kaum, das Zeitbudget für den Erstscan gilt nur für SSDs.

**Messung M2:** Web-UI bei 50.015 Tracks: Seiten in 1 bis 3 ms, höchstens 49 MB RAM einschließlich Erstscan.

## Architektur

```
Dateien ──> Scanner ──> SQLite ──> Regel-Engine ──> Befunde ──> Inbox (UI/API/CLI)
               ^                        ^                            │ Freigabe
          Watcher/Timer          Provider + Cache                    v
                                 (MusicBrainz, CAA)           Fixer + Journal ──> Dateien
```

| Bereich | Wahl | Grund |
|---|---|---|
| Tags | `lofty` | Liest und schreibt MP3, FLAC, MP4, Opus, Vorbis, WAV, AIFF u. a. über eine API |
| Datenbank | SQLite (WAL), `rusqlite` | Kein zweiter Container, schnell genug |
| Server | `axum`, `tokio` | Scan-Arbeit läuft getrennt in einem eigenen Threadpool |
| UI | Serverseitiges HTML (`maud`) mit wenig eigenem JavaScript, ins Binary eingebettet | Kein Node zur Laufzeit, schneller Seitenaufbau |
| Bilder | `image` | Größe prüfen, skalieren, umwandeln |
| Fingerprints | `symphonia`, `rusty-chromaprint` | Reines Rust, kein ffmpeg im Image |

Cargo-Workspace: heute `groovelint-core`, `groovelint` (CLI) und `testlib`. Weitere Crates (`fix`, `providers`, `server`) entstehen erst mit ihrem Meilenstein.

## Meilensteine

### M0: Fundament
- Repo, Lizenz (Apache-2.0), CI (fmt, clippy, Tests, Linux amd64/arm64, macOS arm64)
- Generator für synthetische Testbibliotheken mit absichtlichen Fehlern
- Benchmark-Harness; bliss auf derselben Bibliothek messen: Dauer, falsche und fehlende Treffer
- **Fertig, wenn:** CI grün ist und eine Baseline für bliss vorliegt

### M1: Scanner und CLI (v0.1)
- Paralleler Scan, Änderungserkennung über Größe, mtime und ctime (ctime, weil Tagger die mtime zurücksetzen können; kein Inode, weil manche Netz- und Union-Dateisysteme ihn neu vergeben)
- Albumgruppierung inkl. Compilations und Multi-Disc (`CD1/`, `CD2/`)
- Mehrere Bibliotheken
- `groovelint scan`, `groovelint check --json`, Exit-Code für Skripte
- Feste Grundprüfungen: unlesbar, fehlende und uneinheitliche Tags, Leerzeichen, HTML-Reste, Tracklücken, Dubletten, fehlendes Cover
- Leerer oder nicht eingehängter Musikordner löscht nichts aus der Datenbank
- **Rein lesend**
- **Fertig, wenn:** Scan-Budgets eingehalten sind und kaputte Dateien gemeldet werden statt abzubrechen

### M2: Regel-Engine und Web-UI (v0.2, erstes Docker-Release)
- Regeln als TOML, identisch in der UI editierbar
- Lokale Regeln: Covergröße, Genre-Liste, Pflicht-Tags, unsichtbare Zeichen in Namen, dazu alle Prüfungen aus M1
- Verschoben: einheitliche Groß-/Kleinschreibung (kommt mit M3), Pfadschema (kommt mit M4)
- Albumliste mit Filter nach Regel, Detailseite mit Begründung je Befund
- Ausnahmen pro Album, Künstler oder Regel
- `docker compose up -d` als Standardweg
- **Fertig, wenn:** die UI bei 50.000 Tracks im Budget bleibt

### M3: Bearbeiten (v0.3)
Ab hier schreibt groovelint, wenn du es erlaubst. Alles Weitere baut darauf auf.

**Fertig:** Fundament und „Genres zusammenführen“ (v0.3.0), Tags aus dem Dateinamen, neue Tags für MP3s ohne Tag, Genre für Dateien ohne Genre, Begrenzung auf einen Ordner (v0.3.1). MP3 läuft über einen eigenen Editor, der nur die gewünschten Felder austauscht; geprüft mit echten Dateien aus Traktor und Serato, Undo ist dort byte-identisch. **Noch offen:** Cover, Tags von Hand, Ein-Klick-Korrekturen, WAV/AIFF

**Fundament**
- Schreiben ist aus, bis es pro Bibliothek eingeschaltet wird; der Musikordner muss dafür ohne `:ro` eingebunden sein
- Jede Änderung zuerst als Vorschau (vorher/nachher), dann Freigabe einzeln oder für alle
- Journal mit Undo pro Änderung und pro Lauf
- Sicheres Schreiben: temporäre Datei, fsync, rename; Rechte, Besitzer und xattrs bleiben erhalten
- Hardlinks erkennen und standardmäßig nicht anfassen
- **Fremde Tag-Felder bleiben unangetastet**, auch unbekannte. DJ-Software legt dort z. B. Beatgrids und Cue-Punkte ab; ein Test mit echten Traktor-Dateien sichert das ab
- **Zuständigkeit pro Bibliothek:** Lidarr oder groovelint. In Lidarr-Ordnern bleibt das Schreiben gesperrt, solange Lidarr dort Tags schreibt; es würde die Änderungen sonst wieder überschreiben

**Genres zusammenführen**
- Seite mit allen Genres und Anzahl, ähnliche Schreibweisen stehen beieinander
- Mehrere anhaken, Zielgenre wählen, alle betroffenen Dateien bekommen es
- Die Zuordnung wird gemerkt (`Hip-Hop`, `HipHop`, `Rap` → `Hip Hop`) und bei neuen Dateien wieder vorgeschlagen
- Dateien mit mehreren Genres: nur das gewählte ersetzen oder alles durch das Zielgenre
- Leeres Genre für ganze Ordner oder Künstler setzen

**Cover**
- Von einer Datei, einem Album oder einer Bilddatei auf andere kopieren, auch per Upload
- `cover.jpg` in alle Tracks einbetten oder eingebettetes Cover als Datei ablegen
- Auf Wunsch zu große Bilder verkleinern

**Tags**
- Felder für einen oder viele Tracks von Hand ändern
- **Tags aus dem Dateinamen:** `Avoure - Aura (Extended Remix).mp3` wird zu Künstler und Titel, mit frei wählbarem Muster
- Ein-Klick-Korrekturen für Leerzeichen, HTML-Reste, Album-Künstler, Disc- und Tracknummern, einheitliche Schreibweise

**Fertig, wenn:** ein Abbruch an jeder Stelle keine beschädigte Datei hinterlässt und Undo die Tags exakt wiederherstellt

### M4: Sortieren (v0.4)
**Pfade aus Tokens**, je eine Vorlage pro Fall statt Bedingungen in einer Zeile:

```toml
[sort]
album       = "<genre>/<albumartist>/<album>[ (<year>)]/<track> - <title>"
multidisc   = "<genre>/<albumartist>/<album>[ (<year>)]/CD <disc>/<track> - <title>"
compilation = "<genre>/Various Artists/<album>[ (<year>)]/<track> - <artist> - <title>"
single      = "<genre>/<artist>/<artist> - <title>"
album_from_percent = 50   # ab so viel vom Album gilt es als Album, sonst als Einzeltrack
```

- Teile in `[ ]` fallen weg, wenn der Token leer ist; die Endung kommt von selbst
- Fehlt ein nötiger Tag, bleibt die Datei liegen und wird gemeldet, statt unter „Unknown“ zu landen
- Vorschau als Ordnerbaum, bevor sich etwas bewegt
- Kollisionen, zu lange Namen, verbotene und unsichtbare Zeichen (auch die von Macs auf Netzlaufwerken) werden behandelt
- Begleitdateien (Cover, `.lrc`, `.cue`, Booklets) wandern mit, leere Ordner werden entfernt, Undo wie bei Tags
- `.m3u`-Playlists in der Bibliothek werden auf die neuen Pfade angepasst

**Presets**

| Preset | Aufbau |
|---|---|
| Universal (Standard) | `Künstler/Album (Jahr)/01 - Titel`; Einzeltracks im eigenen Ordner |
| Jellyfin | wie Universal, Discs in Unterordnern |
| Plex | `Künstler/Album/01 - Titel`, Discs als `301 - Titel` |
| Navidrome, Kodi, Lidarr, Picard | nach deren Doku, vor dem Bau zu prüfen |
| Genre zuerst (DJ) | `Genre/Künstler/...` wie oben |

Einschränkung: Jellyfin erwartet genau ein Album pro Ordner ([Doku](https://jellyfin.org/docs/general/server/media/music)). Mehrere Einzeltracks in `Genre/Künstler/` können dort zu einem falschen Album verschmelzen. Die Vorschau warnt davor, das Universal-Preset vermeidet es.

**Standardpfad**
- Eine Vorlage pro Bibliothek; eine neue Regel `path-wrong` zeigt, was falsch liegt
- Nach einer Änderung (z. B. neues Genre) schlägt groovelint den neuen Platz gleich mit vor; auf Wunsch ohne Nachfrage

**DJ-Platte** (Kopie für Traktor auf einer externen Festplatte)
- `groovelint sync /Volumes/PLATTE` kopiert ausgewählte Genres, Ordner oder Playlists; läuft auch auf dem Mac, mit der Musik als Netzlaufwerk
- groovelint merkt sich, welche Datei wo auf der Platte liegt. Wird die Sammlung umsortiert, **bleibt der Pfad auf der Platte gleich**, sonst verliert Traktor die Verknüpfung
- Geänderte Tags und Cover werden auf der Platte nachgezogen, ohne die von Traktor geschriebenen Daten zu überschreiben
- Nie automatisch löschen: Was in der Sammlung fehlt, wird nur aufgelistet
- Vorschau mit Platzbedarf vor jedem Lauf

**Fertig, wenn:** eine komplette Umsortierung samt Undo wieder exakt den Ausgangszustand ergibt und Traktor nach einem Sync alle Tracks samt Cue-Punkten findet

### M5: Cover und Daten aus dem Netz (v0.5)
**Zuerst Cover:** Suche nach Künstler und Album bei Cover Art Archive, Deezer und iTunes. Vorschläge mit Größe nebeneinander, ein Klick übernimmt. Braucht noch kein automatisches Matching.

**Dann das Matching**, über dieselbe Vorschau und dasselbe Journal wie jede andere Änderung.

**Finden, von sicher nach unsicher:**
1. Vorhandene MusicBrainz-IDs in den Tags
2. IDs aus Lidarr per API: Was Lidarr verwaltet, ist schon zugeordnet
3. Barcode, Katalognummer, ISRC
4. Textsuche mit bereinigten Namen (ohne „Deluxe“, „Remastered“, „feat.“, Umlaut- und Schreibvarianten)
5. Fingerprint über AcoustID, auch bei einzelnen Tracks
6. Weitere Quellen als Provider: Discogs, Deezer, iTunes (Cover, Datenlücken)
7. Handzuordnung: MusicBrainz-URL einfügen, wird dauerhaft gemerkt

**Bewerten:**
- Trackanzahl, Tracklängen, Reihenfolge, Titel, Künstler, Jahr und Medium fließen gemeinsam ein
- Harte Ausschlüsse, z. B. deutlich abweichende Tracklängen
- Automatisch nur bei hohem Score **und** klarem Abstand zum Zweitplatzierten
- Album und konkrete Pressung getrennt bewerten: Ist nur die Pressung unklar, bleiben deren Felder leer
- Begründung je Treffer sichtbar; abgelehnte Treffer kommen nicht wieder
- „Meine Tags haben Vorrang“ pro Feld

**Technik:** zentraler Rate-Limiter je Quelle, dauerhafter Cache, Backoff, eigener MusicBrainz-Mirror per URL.

**Fertig, wenn:** auf einem handgeprüften Testset von mindestens 300 Alben (Compilations, Deluxe, Live, deutsche Titel, Einzeltracks)
- mindestens 99 % der automatischen Zuordnungen stimmen
- mindestens 90 % der in den Quellen vorhandenen Alben gefunden werden
- beide Werte besser sind als bei bliss auf demselben Set

Das Testset läuft in der CI mit aufgezeichneten Antworten. Jeder gemeldete Fehltreffer wird ein neuer Testfall.

### M6: Automatik und Integrationen (v0.6)
- **Eingangsordner:** Neues hineinwerfen, groovelint prüft, ergänzt und sortiert nach dem Standardpfad ein; Unklares bleibt liegen
- Dateiwatcher plus periodischer Scan (inotify sieht Änderungen auf NFS/CIFS nicht zuverlässig)
- Automatik pro Regel mit Ruhezeit, damit halbfertige Alben unberührt bleiben
- **Lidarr:** Webhook beim Import, Rescan nach Änderungen. Pfade ändert in Lidarr-Bibliotheken nur Lidarr, sonst hält es Dateien für fehlend und lädt sie womöglich neu
- **Jellyfin, Navidrome:** Scan nach Änderungen auslösen, gebündelt
- **Tdarr**, beides einzeln schaltbar:
  - *Umwandeln:* Regeln wie „WAV → FLAC“; groovelint stößt Tdarr per API an und prüft danach, ob Tags und Cover noch da sind. Fehlendes wird aus dem Journal wiederhergestellt
  - *Prüfen:* Dateien auf Defekte testen lassen; Fehler erscheinen als eigener Befund neben `unreadable`
- Benachrichtigungen über Apprise, Prometheus-Endpoint `/metrics`
- **Fertig, wenn:** eine neue Datei ohne Handgriff richtig getaggt und einsortiert in Jellyfin ankommt

### M7: Qualität und Duplikate (v0.7)
- Duplikate nach Fingerprint, Qualität und Dauer; Deluxe-Discs, Remixe und Live-Versionen gelten nicht als Duplikat
- Duplikate landen im Papierkorb, nie direkt gelöscht
- **Qualitätsprüfung:** niedrige Bitrate, abgeschnittene oder defekte Dateien, FLAC aus MP3 erkannt am Frequenzverlauf
- Optionaler Offline-Index aus den MusicBrainz-Dumps, damit der Abgleich nicht am Anfragelimit hängt; zuerst als Prototyp prüfen

### M8: v1.0
- Regelformat und API stabil, OpenAPI-Beschreibung, DB-Migrationen getestet
- Login optional, Reverse-Proxy- und OIDC-tauglich
- Doku und Regel-Vorlagen

### Danach
- **DJ-Paket:** BPM und Tonart anzeigen, prüfen und in Tags schreiben; Pfade direkt in Traktor- und rekordbox-Sammlungen anpassen
- Statistikseite (Genres, Jahre, Formate, Wachstum), ReplayGain, Lyrics, Klassik-Regeln, Regeln als Plugin (WASM)

## Installation

**Standard: Docker Compose**, Image auf GHCR für amd64 und arm64.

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
      - /pfad/zur/musik:/music:ro   # :ro entfernen, sobald Fixes erlaubt sind
```

| Weg | Ab |
|---|---|
| Release-Binaries (Linux statisch, macOS) | v0.1 |
| Docker Compose | v0.2 |
| Homebrew-Tap, `.deb` mit systemd-Unit | v0.4 |
| crates.io / `cargo binstall`, Proxmox-LXC | v0.6 |

## Was die bliss-Nutzer wollten

Stimmen aus dem [bliss-Ideenforum](https://ideas.blisshq.com/forums/21939-bliss/status/124669). Ein Teil davon ist dort inzwischen umgesetzt; die Zahlen zeigen, was den Leuten wichtig ist.

| Wunsch | Stimmen | Bei uns |
|---|---|---|
| Alben von Regeln ausnehmen | 149 | M2 |
| Album-Artist automatisch ergänzen | 129 | M3 |
| Nach Regelverstoß filtern | 101 | M2 |
| Einheitliche Groß-/Kleinschreibung | 94 | M3 |
| Mehrere Bibliotheken | 83 | M1 |
| Tags säubern (Leerzeichen, HTML) | 80 | M2 / M3 |
| Tracknummern automatisch korrigieren | 78 | M2 / M3 |
| Ungetaggte Dateien erkennen | 62 | M3 / M5 |
| Sehen, was geändert wurde | 53 | M3 |

## Risiken

| Risiko | Gegenmaßnahme |
|---|---|
| Datenverlust beim Schreiben | Nur-Lesen als Standard, Journal, Abbruchtests in CI |
| Lidarr und wir arbeiten gegeneinander | Zuständigkeit pro Bibliothek, ab M3 |
| Umsortieren bricht Pfade in Playlists und DJ-Software | `.m3u` wird angepasst, Vorschau und Undo; auf der DJ-Platte bleiben die Pfade stabil (M4) |
| Falsche Online-Treffer | Schwelle plus Abstand zum Zweitplatzierten, Testset in CI |
| [AcoustID](https://acoustid.org/webservice) verlangt ab 1.1.2027 auch beim Nachschlagen einen Benutzer-Key; nur nicht-kommerziell, max. 3 Anfragen/s | Key in der Konfiguration, ohne Key läuft alles außer Fingerprints |
| Große Dateien werden für kleine Tag-Änderungen komplett neu geschrieben | Padding nutzen, Schreibvorgänge pro Datei bündeln |
| Scope wächst Richtung Player oder Downloader | Beides ist ausgeschlossen |

## Offen

- Größe und Formate der echten Bibliothek, für realistische Budgets
