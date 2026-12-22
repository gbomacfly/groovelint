# Roadmap: groovelint

Ein Linter für Musiksammlungen: Regeln festlegen, Bibliothek dagegen prüfen, Abweichungen anzeigen und auf Wunsch reparieren. Dauerhaft, im Hintergrund, mit Web-UI. Idee von [bliss](https://www.blisshq.com/), neu gebaut in Rust, Open Source, ohne Fix-Kontingent.

Stand: 22.12.2026. M0 fertig bis auf den Vergleich mit bliss, M1 fertig bis auf den Test mit echter Musik

## Was wir besser machen müssen

Aus der Praxis mit bliss, in dieser Reihenfolge:

| Problem | Antwort |
|---|---|
| Zu langsam | Budgets unten, lokale Prüfung getrennt vom Online-Abgleich, IDs statt Suche, später Offline-Index |
| Zu viele falsche Treffer | Vergleich des ganzen Albums statt nur der Namen, Schwellen, Abstand zum zweitbesten Treffer (M3) |
| Manches wird nicht gefunden | Mehrere Suchstufen bis zum Fingerprint, mehrere Quellen, Handzuordnung per URL (M3) |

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
| UI | Serverseitiges HTML, htmx, SSE, ins Binary eingebettet | Kein Node zur Laufzeit, schneller Seitenaufbau |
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
- Lokale Regeln: Cover vorhanden/Größe/eingebettet, Pflicht-Tags, Album-Artist, Tracknummern (Lücken, Padding), Leerzeichen und HTML-Reste, Schreibweise, Genre-Liste, Pfadschema
- Albumliste mit Filter nach Regel, Detailseite mit Begründung je Befund
- Ausnahmen pro Album, Künstler oder Regel
- `docker compose up -d` als Standardweg
- **Fertig, wenn:** die UI bei 50.000 Tracks im Budget bleibt

### M3: Matching (v0.3), das Kernstück
Zeigt Treffer nur an, geschrieben wird erst ab M4.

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

### M4: Fixer (v0.4)
- Inbox mit Vorher/Nachher-Diff; Einzel-, Mehrfach- und „alle dieser Regel“-Freigabe
- Fixes getrennt nach Feld (Jahr annehmen, Genre ablehnen)
- Journal mit Undo pro Änderung und pro Lauf
- Sicheres Schreiben: temporäre Datei, fsync, rename; Rechte, Besitzer und xattrs bleiben erhalten
- Hardlinks erkennen und standardmäßig nicht anfassen
- Umbenennen mit Kollisionsprüfung; Begleitdateien (`.lrc`, `.cue`, Booklets) wandern mit
- **Fertig, wenn:** Prozessabbruch an jeder Stelle keine beschädigte Datei hinterlässt und Fix plus Undo die Tags exakt wiederherstellt

### M5: Dauerbetrieb und Integrationen (v0.5)
- Dateiwatcher plus periodischer Scan (inotify sieht Änderungen auf NFS/CIFS nicht zuverlässig)
- Automatik pro Regel mit Ruhezeit nach dem Import, damit halbfertige Alben unberührt bleiben
- **Lidarr:** Webhook beim Import, Rescan nach Änderungen; Pfade ändert nur Lidarr, sonst hält es umbenannte Dateien für fehlend und lädt sie womöglich neu. Tags schreibt nur eines von beiden
- **Lidarr-Tag-Modus prüfen (schon ab M4):** Steht Lidarr auf „All files; keep in sync with MusicBrainz“, kann es Fixes wieder überschreiben; mit „Vorhandene Tags entfernen“ gehen dabei alle übrigen Felder verloren. groovelint liest die Einstellung per API und sperrt Tag-Fixes für diese Alben, solange Lidarr Tags schreibt
- **Jellyfin:** Scan nach Änderungen auslösen, gebündelt
- Benachrichtigungen über Apprise, Prometheus-Endpoint `/metrics`
- **Fertig, wenn:** ein Import über Lidarr ohne Umbenennungs-Pingpong in Jellyfin ankommt

### M6: Offline-Index und Duplikate (v0.6)
- Optionaler lokaler Suchindex aus den MusicBrainz-Dumps, damit der Abgleich nicht mehr am Anfragelimit hängt; Machbarkeit und Größe zuerst als Prototyp prüfen
- Duplikate nach Fingerprint, Qualität und Dauer; Deluxe-Discs und Live-Versionen gelten nicht als Duplikat
- Duplikate landen im Papierkorb, nie direkt gelöscht

### M7: v1.0
- Regelformat und API stabil, OpenAPI-Beschreibung, DB-Migrationen getestet
- Login optional, Reverse-Proxy- und OIDC-tauglich
- Doku, Regel-Vorlagen (Jellyfin, Navidrome, „nur Cover“)

### Danach
Playlists reparieren (`.m3u`), Klassik-Regeln, ReplayGain, Lyrics, Regeln als Plugin (WASM).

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
| Homebrew-Tap, crates.io / `cargo binstall` | v0.2 |
| `.deb` mit systemd-Unit | v0.3 |
| Proxmox-LXC (auf Basis des `.deb`) | v0.5 |

## Was die bliss-Nutzer wollten

Stimmen aus dem [bliss-Ideenforum](https://ideas.blisshq.com/forums/21939-bliss/status/124669). Ein Teil davon ist dort inzwischen umgesetzt; die Zahlen zeigen, was den Leuten wichtig ist.

| Wunsch | Stimmen | Bei uns |
|---|---|---|
| Alben von Regeln ausnehmen | 149 | M2 |
| Album-Artist automatisch ergänzen | 129 | M2 / M3 |
| Nach Regelverstoß filtern | 101 | M2 |
| Einheitliche Groß-/Kleinschreibung | 94 | M2 |
| Mehrere Bibliotheken | 83 | M1 |
| Tags säubern (Leerzeichen, HTML) | 80 | M2 |
| Tracknummern automatisch korrigieren | 78 | M2 / M4 |
| Ungetaggte Dateien erkennen | 62 | M3 |
| Sehen, was geändert wurde | 53 | M4 |

## Risiken

| Risiko | Gegenmaßnahme |
|---|---|
| Datenverlust beim Schreiben | Nur-Lesen als Standard, Journal, Abbruchtests in CI |
| Lidarr und wir benennen gegeneinander um | Nur ein Werkzeug besitzt die Pfade |
| Falsche Online-Treffer | Schwelle plus Abstand zum Zweitplatzierten, Testset in CI |
| [AcoustID](https://acoustid.org/webservice) verlangt ab 1.1.2027 auch beim Nachschlagen einen Benutzer-Key; nur nicht-kommerziell, max. 3 Anfragen/s | Key in der Konfiguration, ohne Key läuft alles außer Fingerprints |
| Große Dateien werden für kleine Tag-Änderungen komplett neu geschrieben | Padding nutzen, Schreibvorgänge pro Datei bündeln |
| Scope wächst Richtung Player oder Downloader | Beides ist ausgeschlossen |

## Offen

- Ab M4: Wer schreibt die Tags, Lidarr oder groovelint? Bis dahin bleibt Lidarr, wie es ist
- Größe und Formate der echten Bibliothek, für realistische Budgets
