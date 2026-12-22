# groovelint – ein Linter für deine Musiksammlung

[![CI](https://github.com/gbomacfly/groovelint/actions/workflows/ci.yml/badge.svg)](https://github.com/gbomacfly/groovelint/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

[English](README.md) · **Deutsch**

Regeln für die Musiksammlung festlegen, Alben mit Verstößen sehen und nach einer Vorschau
reparieren. Selbst gehostet, in Rust, auf Geschwindigkeit ausgelegt. Die Idee stammt von
[bliss](https://www.blisshq.com/); groovelint ist ein eigenständiges Projekt und enthält
keinen Code davon.

> [!NOTE]
> **Frühe Version, liest nur.** v0.1 ist ein Kommandozeilenprogramm, das Probleme findet.
> Web-UI, Docker-Image und eigene Regeln kommen mit v0.2, Reparaturen mit v0.4. Plan:
> [Roadmap](docs/ROADMAP.de.md).

> [!WARNING]
> **Komplett „vibe-gecoded“.** Code, Tests und dieses README stammen von einer KI
> (Claude, Anthropic). **Kein Mensch hat den Code Zeile für Zeile geprüft.** Nutzung auf
> eigene Gefahr, siehe [LICENSE](LICENSE).

## Benutzung

Linux und macOS, Binaries unter
[Releases](https://github.com/gbomacfly/groovelint/releases), oder aus dem Quellcode:

```sh
cargo install --git https://github.com/gbomacfly/groovelint groovelint
```

```sh
groovelint check /pfad/zur/musik         # scannen und alle Probleme auflisten
groovelint check                         # noch einmal, liest nur Geändertes
groovelint check --json > bericht.json
groovelint check --no-scan | less        # Ergebnis des letzten Scans
groovelint libraries                     # bekannte Musikordner
groovelint forget /pfad/zur/musik        # einen aus der Datenbank entfernen
```

Exit-Codes: `0` keine Probleme, `1` Probleme gefunden, `2` Fehler. Die Datenbank ist
`~/.local/share/groovelint/groovelint.db`; ändern mit `--db` oder `GROOVELINT_DB`.

| Prüfung | Findet |
|---|---|
| `unreadable` | beschädigte Dateien |
| `tag-missing` | kein Titel, Künstler, Album, Datum oder Genre; kein Album-Künstler bei mehreren Künstlern; keine Tracknummer bei mehreren Tracks |
| `tag-inconsistent` | verschiedene Albumtitel oder Album-Künstler innerhalb eines Albums |
| `whitespace` | Leerzeichen am Anfang oder Ende von Tags |
| `html-entity` | HTML-Code wie `&amp;` in Tags |
| `disc-missing` | nur ein Teil der Tracks hat eine Disc-Nummer |
| `track-missing` | Lücken in der Nummerierung oder weniger Tracks als in den Tags angegeben, wenn mindestens das halbe Album da ist |
| `track-duplicate` | dieselbe Tracknummer doppelt |
| `cover-missing` | weder Cover-Datei (`cover`, `folder`, `front`, `album`) noch eingebettetes Bild |

Ein Album ist ein Ordner; Disc-Ordner wie `CD 01` gehören zum Album darüber.
Einzelne Tracks ohne gemeinsames Album zählen als lose Tracks.

## Entwicklung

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

Die Testdateien enthalten drei Sekunden Stille und sind damit viel kleiner als echte
Musik. Damit gemessene Geschwindigkeiten sind eine Obergrenze.
