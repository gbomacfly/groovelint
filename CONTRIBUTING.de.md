# Mitmachen

[English](CONTRIBUTING.md) · **Deutsch**

Danke, dass du helfen willst. Programmieren musst du dafür nicht können.

## Ohne Programmieren

- **Etwas stimmt nicht:** [Eröffne ein Issue](https://github.com/gbomacfly/groovelint/issues/new/choose). Am meisten helfen
  Version, Art der Installation und die Zeilen aus dem Log. Häng bitte nie Musik an, die du nicht weitergeben darfst.
- **Sicherheitsprobleme** gehören [vertraulich hierhin](SECURITY.de.md), nicht in ein Issue.
- **Fragen und Ideen:** [Discussions](https://github.com/gbomacfly/groovelint/discussions), auch auf Deutsch. Was geplant ist,
  steht in der [Roadmap](docs/ROADMAP.de.md) und in den [Meilensteinen](https://github.com/gbomacfly/groovelint/milestones).
- **Deine Sprache fehlt:** Eine Textdatei genügt, siehe [Übersetzen](docs/TRANSLATING.de.md).

## Mit Programmieren

Besprich größere Änderungen zuerst in einem Issue, damit niemand umsonst arbeitet.

Du brauchst ein aktuelles stabiles [Rust](https://rustup.rs), sonst nichts.

```sh
cargo run --release -p groovelint-testlib -- generate /tmp/lib --tracks 1000   # Musik zum Ausprobieren
cargo run --release -p groovelint -- --db /tmp/g.db serve /tmp/lib
```

Vor einem Pull Request:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --release --locked
```

Worauf es hier ankommt, in dieser Reihenfolge:

1. **Keine Datei darf je beschädigt werden.** Was Dateien ändert, läuft über eine Vorschau und das Journal und lässt sich
   zurücknehmen. Die neue Datei entsteht neben der alten und wird mit ihr verglichen. Dafür gibt es Tests, neue Arten von
   Änderungen brauchen eigene.
2. **Nichts geht ins Internet**, solange es niemand eingeschaltet hat.
3. **Niemand soll suchen müssen.** Neue Seiten bekommen ein Kapitel in der [Anleitung](docs/GUIDE.de.md), auf Englisch und,
   wenn du kannst, auf Deutsch. Sie funktionieren auf dem Handy, auf einem breiten Monitor, mit der Tastatur und mit einem
   Screenreader.
4. **Schnell.** `bench/scan.sh 50000` sollte nicht langsamer werden.

Texte in der Web-UI laufen über `t!("…")`. Wenn du welche hinzugefügt hast, starte
`GROOVELINT_UPDATE_TEXTS=1 cargo test -p groovelint --test texts` und füll die neuen Zeilen in `locales/de.toml` aus, oder
sag dazu, dass du kein Deutsch sprichst.

Die Dokumente gibt es auf Englisch und Deutsch, `X.md` und `X.de.md`. Wenn du eins änderst, ändere das andere mit oder sag
dazu, dass es noch fehlt.

Den Code hat eine KI geschrieben (Claude, Anthropic), und auch bei Beiträgen ist KI willkommen. Verantwortlich für das, was du
einreichst, bist du: Lies es, probier es aus und schreib das in den Pull Request.

## Veröffentlichen

Ein Tag `vX.Y.Z` auf einem Commit, der durch die CI gekommen ist, veröffentlicht alles, sobald die Tests noch einmal durch sind:
Programme, `.deb` und Images, danach crates.io, die Paketquelle für apt und die App für Home Assistant, und mit den Programmen für
macOS den Homebrew-Tap. Jedes dieser Secrets schaltet einen Ort ein, ohne Secret wird er
ausgelassen:

| Secret | Wofür |
|---|---|
| `DOCKERHUB_USERNAME`, `DOCKERHUB_TOKEN` | Docker Hub, ein Access Token, das lesen, schreiben und löschen darf; das Letzte braucht die Beschreibung dort |
| `TAP_KEY` | der private Teil eines Deploy Keys von `homebrew-tap` |
| `APT_KEY` | der private Teil eines Deploy Keys von [`apt`](https://github.com/gbomacfly/apt), der Paketquelle für Debian und Ubuntu |
| `HA_APPS_KEY` | der private Teil eines Deploy Keys von [`ha-apps`](https://github.com/gbomacfly/ha-apps), den Apps für Home Assistant |

crates.io braucht kein Secret: Beide Crates vertrauen dem Workflow `ci.yml` dieses Repositorys (dort *Settings → Trusted
Publishing*).

Mit deinem Beitrag stimmst du zu, dass er unter der [Apache License 2.0](LICENSE) steht.
Lies bitte auch den [Verhaltenskodex](CODE_OF_CONDUCT.de.md).
