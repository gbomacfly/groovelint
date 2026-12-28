# groovelint übersetzen

[English](TRANSLATING.md) · **Deutsch**

Die Texte der Web-UI liegen in [`locales/`](https://github.com/gbomacfly/groovelint/tree/main/locales), eine Datei pro Sprache.
Englisch steht im Quellcode selbst, Deutsch ist vollständig. Um eine Sprache hinzuzufügen oder einzelne Wörter zu ändern,
brauchst du weder Rust noch musst du etwas kompilieren.

## Auf dem eigenen Server ausprobieren

1. Leg neben der Konfigurationsdatei den Ordner `locales` an, bei Docker ist das `config/locales`.
2. Kopier [`template.toml`](https://github.com/gbomacfly/groovelint/blob/main/locales/template.toml) dorthin und benenn sie
   nach der Sprache, etwa `fr.toml`. Es gelten die Kürzel der Browser: `fr`, `nl`, `pt`.
3. Trag oben den Namen der Sprache ein und übersetz so viel, wie du magst.
4. Starte groovelint neu und wähl die Sprache im Menü unter *Einstellungen*.

```toml
language = "Français"

[texts]
"Settings" = "Paramètres"
"{} of {} albums need attention" = "{} albums sur {} demandent votre attention"
"Nothing is running." = ""
```

- Links steht der englische Text. Er ist der Schlüssel und muss genau so bleiben.
- Rechts steht die Übersetzung. Leere oder fehlende Texte erscheinen auf Englisch.
- Eine Datei mit einem Fehler wird ganz ausgelassen, das Log nennt die Datei und den Grund.

Willst du nur ein paar Wörter einer vorhandenen Sprache wie `de` ändern, genügt eine Datei mit diesen Texten:

```toml
language = "Deutsch"

[texts]
"Covers" = "Plattenhüllen"
```

## Werte

`{}` steht für einen Wert, etwa eine Zahl oder einen Namen. In der Übersetzung müssen alle vorkommen. Braucht deine Sprache
eine andere Reihenfolge, nummerier sie:

```toml
"{} of {} files" = "von {2} Dateien {1}"
```

Braucht die Einzahl andere Wörter, schreib beide Formen mit `|` dazwischen, erst die für eins, dann die für mehrere. Der erste
Wert entscheidet:

```toml
"{} files" = "{} Datei|{} Dateien"
```

`<artist>`, `<title>` und Ähnliches sind Namen von Feldern in Mustern. Sie bleiben, wie sie sind.

## Einschicken

Öffne einen [Pull Request](https://github.com/gbomacfly/groovelint/pulls) mit der Datei in `locales/` oder ein
[Issue](https://github.com/gbomacfly/groovelint/issues) mit der Datei im Anhang. Vollständig muss sie nicht sein.

## Für Entwickler

Ein Text für Menschen läuft über ein Makro, damit er sich übersetzen lässt:

| | Wofür |
|---|---|
| `t!("{} files", n)` | Texte, die sofort angezeigt werden |
| `text!("{} files", n)` | Texte, die aufgehoben und erst später in Worte gefasst werden, etwa Probleme, die ein Scan findet |
| `n!("Artist")` | Tabellen mit Konstanten, zusammen mit `tr(…)` dort, wo sie angezeigt werden |
| `_("{} selected", n)` | JavaScript |

Eine neue Sprache braucht auch eine Zeile in `BUILT_IN` in `crates/groovelint-core/src/i18n.rs`. Nach Änderungen an Texten
trägt dieser Befehl neue in alle Dateien ein und entfernt alte, und ein Test nennt alles, was noch nicht auf Deutsch übersetzt
ist:

```sh
GROOVELINT_UPDATE_TEXTS=1 cargo test -p groovelint --test texts
```

Englisch bleiben: die Befehlszeile, das Log, die Namen der Regeln, Berichte als JSON und Meldungen des Betriebssystems.
