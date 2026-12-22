# groovelint – ein Linter für deine Musiksammlung

[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

[English](README.md) · **Deutsch**

Regeln für die Musiksammlung festlegen, Alben mit Verstößen sehen und nach einer Vorschau
reparieren. Selbst gehostet, in Rust, auf Geschwindigkeit ausgelegt. Die Idee stammt von
[bliss](https://www.blisshq.com/); groovelint ist ein eigenständiges Projekt und enthält
keinen Code davon.

> [!NOTE]
> **Noch nicht benutzbar.** Das hier ist das Grundgerüst (Meilenstein M0): Tags lesen,
> ein Generator für Testbibliotheken und ein Benchmark. Die erste nutzbare Version ist
> v0.1. Plan: [Roadmap](docs/ROADMAP.de.md).

> [!WARNING]
> **Komplett „vibe-gecoded“.** Code, Tests und dieses README stammen von einer KI
> (Claude, Anthropic). **Kein Mensch hat den Code Zeile für Zeile geprüft.** Nutzung auf
> eigene Gefahr, siehe [LICENSE](LICENSE).

## Entwicklung

```sh
cargo test --workspace --release
bench/probe.sh 10000      # reine Lesegeschwindigkeit der Tags
bench/bliss.sh 10000      # bliss auf derselben Bibliothek, braucht Docker
```

Testbibliothek mit bekannten Fehlern; `manifest.json` darin listet alle auf:

```sh
cargo run --release -p groovelint-testlib -- generate /tmp/lib --tracks 1000
```

| Crate | Zweck |
|---|---|
| `groovelint` | das Programm |
| `groovelint-core` | Dateien finden, Tags lesen |
| `testlib` | Testbibliotheken und Lese-Benchmark |

Die Testdateien enthalten drei Sekunden Stille und sind damit viel kleiner als echte
Musik. Damit gemessene Geschwindigkeiten sind eine Obergrenze.
