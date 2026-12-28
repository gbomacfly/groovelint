# Translating groovelint

**English** · [Deutsch](TRANSLATING.de.md)

The texts of the web UI are in [`locales/`](https://github.com/gbomacfly/groovelint/tree/main/locales), one file
per language. English is in the source itself, German is complete. You need neither Rust nor a build to add a
language or to change single words.

## Try it on your own server

1. Create the folder `locales` next to the configuration file, in Docker that is `config/locales`.
2. Copy [`template.toml`](https://github.com/gbomacfly/groovelint/blob/main/locales/template.toml) there and
   name it after the language, such as `fr.toml`. The code is the one browsers use: `fr`, `nl`, `pt`.
3. Enter the name of the language at the top and translate as much as you like.
4. Restart groovelint and choose the language in the menu under *Settings*.

```toml
language = "Français"

[texts]
"Settings" = "Paramètres"
"{} of {} albums need attention" = "{} albums sur {} demandent votre attention"
"Nothing is running." = ""
```

- Left is the English text. It is the key and must stay exactly as it is.
- Right is the translation. Empty or missing texts are shown in English.
- A file with a problem is left out as a whole; the log names the file and the reason.

To change a few words of a language that exists, such as `de`, a file with only those texts is enough:

```toml
language = "Deutsch"

[texts]
"Covers" = "Plattenhüllen"
```

## Values

`{}` stands for a value, such as a number or a name. All of them must be in the translation. If your language
needs another order, number them:

```toml
"{} of {} files" = "von {2} Dateien {1}"
```

If a single thing needs other words, write both forms with `|` between them, first for one, then for several.
The first value decides:

```toml
"{} files" = "{} Datei|{} Dateien"
```

`<artist>`, `<title>` and the like are names of fields in patterns. They stay as they are.

## Send it in

Open a [pull request](https://github.com/gbomacfly/groovelint/pulls) with the file in `locales/`, or an
[issue](https://github.com/gbomacfly/groovelint/issues) with the file attached. It does not have to be complete.

## For developers

A text for people goes through a macro, so that it can be translated:

| | For |
|---|---|
| `t!("{} files", n)` | texts that are shown at once |
| `text!("{} files", n)` | texts that are kept and put into words later, such as problems found by a scan |
| `n!("Artist")` | tables of constants, together with `tr(…)` where they are shown |
| `_("{} selected", n)` | JavaScript |

A new language also needs a line in `BUILT_IN` in `crates/groovelint-core/src/i18n.rs`. After changing texts,
this adds new ones to all files, removes old ones, and a test names what has no German translation yet:

```sh
GROOVELINT_UPDATE_TEXTS=1 cargo test -p groovelint --test texts
```

What stays English: the command line, the log, the names of rules, reports as JSON, and messages of the operating
system.
