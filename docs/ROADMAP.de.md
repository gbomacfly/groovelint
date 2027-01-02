# Roadmap: groovelint

[English](ROADMAP.md) · **Deutsch**

Eine Zentrale für Musiksammlungen: nach eigenen Regeln prüfen, reparieren, taggen, sortieren, ergänzen und für Player und DJ-Software bereitstellen. Angefangen hat es als Linter, daher der Name. Dauerhaft, im Hintergrund, mit Web-UI. Idee von [bliss](https://www.blisshq.com/), neu gebaut in Rust, Open Source, ohne Fix-Kontingent.

Stand: 02.01.2027. v0.25.2: Fast alles ändern, was in einer Datei steht, App und Integration für Home Assistant, Namen, Listen und Hinweise für über 200 Tags, Liedtext bearbeiten, Ordner umbenennen, neue Künstler finden, Fehlendes mit Prowlarr suchen und laden, Statistikseite, MCP-Schnittstelle für Assistenten, Load-Marker für Traktor, Umbenennen von Hand und nach Tags, Erklärungen zu fremden Feldern, Farbwähler, Sortieren auf der Ordnerseite, Consume-Ordner auf eigenem Laufwerk, Suche über alles, Anmeldung mit OpenID Connect, Betrieb unter einem Unterpfad, Farbthemen, API mit Schlüsseln und OpenAPI-Beschreibung, festes Format der Konfiguration, Qualitätsprüfung, Duplikate finden mit Papierkorb, BPM und Tonart erkennen, Hilfe auf jeder Seite, Datenbank klein halten, Prüfen und Umwandeln mit Tdarr, Anbindung an Plex, Jellyfin, Emby, Navidrome, Lidarr, Music Assistant, Kodi, Lyrion und MPD, Benachrichtigungen über Apprise und Webhooks, Eingangsordner mit eigenen Regeln und sofortiges Bemerken neuer Dateien, Oberfläche auf Deutsch mit Sprachdateien, Menü in Gruppen, Hell/Dunkel-Schalter, Aktivität mit Warteschlange, Doku-Webseite, Gesamtprüfung, Namen in eigener Schrift und Sprache, Erkennen am Klang, Matching mit MusicBrainz, auch für unvollständige Alben, Cover aus dem Netz, gespeicherte Netz-Infos mit Refresh, Alben als eine Datei mit Cue-Sheet, neue Dateien automatisch einsortieren, DJ-Laufwerk mit festen Pfaden, Smart Playlists, Vorhören, Playlists, Export, Umwandeln zwischen ID3v2.3 und v2.4, freie Felder, mehrere Künstler, alle Dateiformate schreibbar, Seiten für Künstler, Alben und Genres mit Infos aus MusicBrainz und Wikipedia, Genres mit bearbeitbarer Zuordnung, Tags aus Dateinamen, Cover, Dateibrowser mit Tag-Editor, Backup, Login, Suchen und Ersetzen, Aktionsgruppen, ID3-Abgleich, Assistent, abschaltbare Funktionen und Sortieren nach Pfadvorlagen fertig. Damit ist alles bis v1.0 gebaut; es fehlt die Praxisphase mit einer großen echten Sammlung. Danach v1.1. Die Meilensteine auf GitHub kommen aus `.github/milestones.json`. Offen aus M0: der Vergleich mit bliss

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

**Fertig:** Fundament und „Genres zusammenführen“ (v0.3.0), Tags aus dem Dateinamen, neue Tags für MP3s ohne Tag, Genre für Dateien ohne Genre, Begrenzung auf einen Ordner (v0.3.1), Cover (v0.3.5), Dateibrowser mit Ansichten, Vorschlägen, Nummerieren und Tag → Tag (v0.3.6), Suchen und Ersetzen, Schreibweise, Aktionsgruppen, Abgleich von ID3v1 und ID3v2, erste Ein-Klick-Korrekturen, Anleitung und Breitbild (v0.3.8/v0.3.9). MP3 läuft über einen eigenen Editor, der nur die gewünschten Felder austauscht; geprüft mit echten Dateien aus Traktor und Serato, Undo ist dort byte-identisch. Umwandeln zwischen ID3v2.3 und v2.4 samt v2.2, freie und mehrfach belegte Felder, WAV, AIFF, AAC, APE, Musepack, WavPack, DSF und DFF sowie MP3s nur mit APE-Tag (v0.4.5). Vorhören im Browser (v0.4.6). Ein-Klick-Korrekturen für alle Regeln, die sich sicher beantworten lassen, sind seit v0.4.1 da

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
- **Dateibrowser:** links Ordner und Dateien, ein Klick zeigt rechts alle Metadaten samt Cover, dort ist alles direkt änderbar, für eine oder viele Dateien
- Umschalten der Ansicht per Knopf: Ordner, Genre, Künstler, Album, Jahr; ein Klick auf einen Wert zeigt alle Dateien damit
- **Vorschläge beim Tippen** aus der eigenen Sammlung: „T“ bietet Techhouse und Techno an, ebenso bei Künstler, Album und Album-Künstler
- Dateien, deren Name zu keinem Muster passt, lassen sich anklicken und gleich bearbeiten: mit einem Muster nur für diese Datei oder von Hand
- **Alle Felder**, auch freie und mehrfach belegte (mehrere Künstler oder Genres), nicht nur eine feste Liste
- **Suchen und Ersetzen** über Felder, z. B. „feat.“ statt „ft.“ in allen Titeln
- Format, Bitrate und Länge in der Dateiliste; kurzes Vorhören der gewählten Datei
- **Spalten der Dateiliste und Felder rechts frei wählbar**, sortierbar, Auswahl wird gemerkt
- **Nummerieren:** Track- und Discnummern für viele Dateien auf einmal, nach Reihenfolge der Liste, pro Ordner neu beginnend, mit Gesamtzahl
- **Tag → Tag:** Felder kopieren, tauschen oder aus anderen zusammensetzen, z. B. Album-Künstler aus Künstler; auch von einer Datei auf andere
- **Aktionsgruppen:** mehrere Schritte (Ersetzen, Groß-/Kleinschreibung, Tag → Tag, Nummerieren, Cover) als benannte Abfolge speichern, mit einer gemeinsamen Vorschau und einem Undo. Dieselben Gruppen nutzt später die Automatik (M6)
- Stapelbearbeitung für ID3v1, v2.3 und v2.4, MP4, Vorbis Comments und APE; reine APE-Tags in MP3 inklusive
- **ID3v1 und ID3v2 abgleichen:** pro Bibliothek einstellbar, ob von Hand oder automatisch bei jeder Änderung, und in welche Richtung: v2 → v1, v1 → v2 oder beide. „Beide“ füllt nur Lücken und meldet Widersprüche. ID3v1 kennt höchstens 30 Zeichen pro Feld, darf also nie einen längeren v2-Wert ersetzen. Dazu: ID3v1 ganz entfernen
- **Tags aus dem Dateinamen:** `Avoure - Aura (Extended Remix).mp3` wird zu Künstler und Titel, mit frei wählbarem Muster
- Ein-Klick-Korrekturen für Leerzeichen, HTML-Reste, Album-Künstler, Disc- und Tracknummern, einheitliche Schreibweise

**Backup der Datenbank** (fertig in v0.3.7, externe Ziele über rclone)
- `groovelint backup ZIEL` und ein Zeitplan in der Konfiguration, ohne Cronjob auf dem Host; ein eigener Cronjob geht auch
- Kopie im laufenden Betrieb, danach geprüft; enthalten sind Undo-Historie samt alter Cover, Ausnahmen und Konfiguration
- Rotation, z. B. 7 tägliche, 4 wöchentliche, 6 monatliche
- Ziel extern: ein eingebundener Ordner (NAS, rclone-Mount); weitere Ziele wie SFTP oder S3 zu prüfen
- `groovelint restore`; Alter des letzten Backups und Fehler in der Web-UI

**Alles abschaltbar, mit Assistent** (fertig in v0.3.10; die Frage nach genutzten Programmen kommt mit der ersten Funktion, die sie braucht)
- Jede Funktion ist einzeln an- und abschaltbar; Abgeschaltetes verschwindet aus dem Menü
- Beim ersten Start führt ein Assistent durch Musikordner, Schreibrechte, genutzte Programme, Regeln und Automatik; er lässt sich jederzeit wieder öffnen, auch für einzelne Schritte

**Login** (fertig in v0.3.7; vorgezogen aus v1.0, weil groovelint inzwischen Dateien ändert)
- Optionales Passwort, Geheimnisse auch als Datei oder Umgebungsvariable; OIDC bleibt in v1.0

**Fertig, wenn:** ein Abbruch an jeder Stelle keine beschädigte Datei hinterlässt und Undo die Tags exakt wiederherstellt

### M4: Sortieren (v0.4)
**Fertig in v0.4.6:** Playlists (anzeigen, ändern, reparieren, automatisch nach Regeln), Export als Liste und als Kopie mit gespeicherten Profilen. Noch offen dort: Umwandeln beim Export.

**Fertig in v0.4.10:** Alben und Mixe als eine Datei mit Cue-Sheet: erkennen, zusammenhalten, Dateinamen im Sheet berichtigen, Tracks anzeigen und anspielen. Offen: Aufteilen (erst nach einem Prototyp), eingebettete Cue-Sheets.

**Fertig in v0.4.9:** Neue Dateien nach dem Scan einsortieren, nach Tag-Änderungen den neuen Platz vorschlagen oder gleich verschieben; beides abschaltbar. Offen: eigene Vorlagen pro Bibliothek.

**Fertig in v0.4.8:** DJ-Laufwerk: Kopien behalten ihren Platz, auch nach dem Umsortieren; Cue-Punkte und andere fremde Daten in der Kopie bleiben; Platzbedarf in der Vorschau; `groovelint export` für Cronjob und Mac. Offen: Test mit einer echten Traktor-Sammlung.

**Fertig in v0.4.7:** Smart Playlists mit eigener Seite und Live-Vorschau, Regel „Tage in der Bibliothek“, mehrere Werte pro Regel, Zufall, Grenzen nach Minuten, MB und Künstler, Export direkt aus den Regeln. Seit v0.7.0 auch Regeln für BPM und Tonart.

**Fertig in v0.4.0:** Vorlagen, Vorschau, Begleitdateien, Anpassen von M3U, PLS und Cue, Undo, Presets, Regel `path-wrong`. Offen: Musikordner umziehen.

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

- Album als eine Datei mit `.cue`: als Album erkennen, `.cue` mitnehmen und den Dateinamen darin anpassen; Aufteilen erst nach einem Prototyp
- Gleich geschriebene Ordner, die sich nur in Groß-/Kleinschreibung unterscheiden, zusammenführen; Schreibweise unabhängig vom Dateisystem
- Unterscheidung gleichnamiger Künstler im Pfad
- Musikordner umziehen: neuer Pfad, Historie und Ausnahmen bleiben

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

**Playlists**
- M3U, M3U8, PLS und XSPF lesen, anlegen und bearbeiten; fehlende Einträge finden und über Tags wieder zuordnen
- Automatische Playlists nach Regeln, z. B. „Genre Techno und neu seit 30 Tagen“

**Export**, als Liste oder als Kopie der Dateien
- Auswahl nach Album, Künstler, Genre, Playlist, Ordner oder Suche; das Ergebnis lässt sich als benanntes Profil speichern und wiederholen, auch per Zeitplan
- Listen: CSV, JSON, HTML, M3U8; Spalten wählbar
- Dateien: Ordnerstruktur über die Pfadvorlagen, Cover-Größe, ID3-Version, erlaubte Zeichen (z. B. FAT32/exFAT), relative oder absolute Pfade in Playlists
- Profile für Software: Traktor (NML), rekordbox (XML), Serato (Crates), Jellyfin, Navidrome, Plex, Autoradio und USB-Stick. Aufbau und Import jeweils vor dem Bau an echten Dateien prüfen
- Umwandeln beim Export (z. B. FLAC → MP3) mit der Tdarr-Anbindung aus M6

**DJ-Platte** (Export-Profil: Kopie für Traktor auf einer externen Festplatte)
- `groovelint export` kopiert ausgewählte Genres, Ordner oder Playlists; läuft auch auf dem Mac, mit der Musik als Netzlaufwerk
- groovelint merkt sich, welche Datei wo auf der Platte liegt. Wird die Sammlung umsortiert, **bleibt der Pfad auf der Platte gleich**, sonst verliert Traktor die Verknüpfung
- Geänderte Tags und Cover werden auf der Platte nachgezogen, ohne die von Traktor geschriebenen Daten zu überschreiben
- Nie automatisch löschen: Was in der Sammlung fehlt, wird nur aufgelistet
- Vorschau mit Platzbedarf vor jedem Lauf

**Fertig, wenn:** eine komplette Umsortierung samt Undo wieder exakt den Ausgangszustand ergibt und Traktor nach einem Sync alle Tracks samt Cue-Punkten findet

### M5: Cover und Daten aus dem Netz (v0.5)
**Fertig in v0.5.0: Cover.** Suche nach Künstler und Album bei Cover Art Archive, Deezer und iTunes. Vorschläge nebeneinander, ein Klick übernimmt, auch für Einzeltracks; dazu ein Lauf über alle Alben ohne Cover. Jeder Dienst hat einen eigenen Schalter.

**Fertig in v0.5.1: Matching ganzer Alben**, über dieselbe Vorschau und dasselbe Journal wie jede andere Änderung: IDs aus den Tags, Textsuche, eingefügte Adresse, Bewertung mit Gründen, gemerkte Ablehnungen, Wahl je Feld, Lauf über alle Alben. Offen: Lidarr-IDs, Barcode/Katalognummer/ISRC.

**Finden, von sicher nach unsicher:**
1. Vorhandene MusicBrainz-IDs in den Tags
2. IDs aus Lidarr per API: Was Lidarr verwaltet, ist schon zugeordnet
3. Barcode, Katalognummer, ISRC
4. Textsuche mit bereinigten Namen (ohne „Deluxe“, „Remastered“, „feat.“, Umlaut- und Schreibvarianten)
5. Fingerprint über AcoustID, auch bei einzelnen Tracks (fertig in v0.5.3)
6. Weitere Quellen als Provider: Discogs, Deezer, iTunes (Cover, Datenlücken)
7. Handzuordnung: MusicBrainz-URL einfügen, wird dauerhaft gemerkt

**Bewerten:**
- Trackanzahl, Tracklängen, Reihenfolge, Titel, Künstler, Jahr und Medium fließen gemeinsam ein
- Harte Ausschlüsse, z. B. deutlich abweichende Tracklängen
- Automatisch nur bei hohem Score **und** klarem Abstand zum Zweitplatzierten
- Album und konkrete Pressung getrennt bewerten: Ist nur die Pressung unklar, bleiben deren Felder leer
- Begründung je Treffer sichtbar; abgelehnte Treffer kommen nicht wieder
- „Meine Tags haben Vorrang“ pro Feld
- **Unvollständige Alben** zuordnen, auch wenn nur 3 von 12 Tracks da sind (fertig in v0.5.2)
- Namen in gewünschter Sprache oder Schrift (Alias aus MusicBrainz), z. B. lateinisch statt kyrillisch (fertig in v0.5.4)

**Seiten für Künstler, Alben und Genres** (fertig in v0.4.3; offen: Pressungen einzeln, verwandte Genres):
- Oben Infos aus dem Netz: beim Künstler Herkunft, Jahre, Mitglieder, Kurztext, Bild und verwandte Künstler; beim Album Datum, Label, Katalognummer, Pressungen und Trackliste; beim Genre Kurztext und verwandte Genres
- Links zu den Quellen und zum Künstler selbst: MusicBrainz, Wikipedia, Discogs, Bandcamp, Homepage
- Darunter der eigene Bestand: Alben mit Cover, Einzeltracks, Genres, Jahre, Probleme, jeweils mit Link in den Dateibrowser
- Alben, die im Bestand fehlen, auf Wunsch ausgegraut dazu
- Bei gleichnamigen Künstlern einmal wählen, die Wahl wird gemerkt
- Der eigene Bestand ist sofort da, die Netz-Infos kommen nach und bleiben gespeichert, mit Datum und Refresh von Hand oder automatisch (fertig in v0.5.0)
- Abschaltbar, denn dafür gehen Namen aus der Sammlung an die Quellen; Texte aus Wikipedia nur mit Quellenangabe

**Oberfläche** (fertig in v0.5.6): Menü in Gruppen, Sprachdateien (Deutsch, Englisch, eigene ohne Build), Umschalter für Hell und Dunkel, Seite *Aktivität* mit laufenden, wartenden und fertigen Aufträgen, Doku-Webseite mit Suche.

**Technik:** zentraler Rate-Limiter je Quelle, dauerhafter Cache, Backoff, eigener MusicBrainz-Mirror per URL.

**Fertig, wenn:** auf einem handgeprüften Testset von mindestens 300 Alben (Compilations, Deluxe, Live, deutsche Titel, Einzeltracks)
- mindestens 99 % der automatischen Zuordnungen stimmen
- mindestens 90 % der in den Quellen vorhandenen Alben gefunden werden
- beide Werte besser sind als bei bliss auf demselben Set

Das Testset läuft in der CI mit aufgezeichneten Antworten. Jeder gemeldete Fehltreffer wird ein neuer Testfall.

### M6: Automatik und Integrationen (v0.6)
- **Datenbank klein halten (fertig in v0.6.4):** regelmäßig aufräumen, ohne Undo unbemerkt wegzuwerfen: nie benutzte Vorschauen, alte Undo-Daten samt Bildern nach wählbarer Zeit oder Größe, abgelaufene Antworten aus dem Netz; danach den Platz freigeben. Die Einstellungen zeigen, was wie viel belegt
**Fertig in v0.6.0:** Eingangsordner mit eigenen Regeln (Muster, Genre, Aktionsgruppe, MusicBrainz, Vorlage), Ordner für Unklares, Dateiwächter samt Nachsehen auf Netzlaufwerken. **In v0.6.1:** Benachrichtigungen über Apprise und Webhooks, gebündelt. **In v0.6.2:** Lidarr und Medienserver. **In v0.6.3:** Tdarr. **In v0.6.4:** Hilfe auf jeder Seite, Aufräumen der Datenbank.

- **Eingangsordner:** Neues hineinwerfen, groovelint prüft, ergänzt und sortiert nach dem Standardpfad ein; Unklares bleibt liegen
- Unklares wandert auf Wunsch in einen eigenen Ordner; Nachricht, wenn eine Entscheidung gebraucht wird
- **Regeln pro überwachtem Ordner:** eigenes Muster für Dateinamen, Genre-Zuordnung und Sortier-Preset, z. B. `Eingang/Techno` anders als `Eingang/Alben`
- Dateiwatcher plus periodischer Scan (inotify sieht Änderungen auf NFS/CIFS nicht zuverlässig)
- Automatik pro Regel mit Ruhezeit, damit halbfertige Alben unberührt bleiben
- **Lidarr (fertig):** Webhook beim Import, Rescan nach Änderungen. Pfade ändert in Lidarr-Bibliotheken nur Lidarr, sonst hält es Dateien für fehlend und lädt sie womöglich neu
- **Plex, Jellyfin, Emby, Navidrome, Music Assistant, Kodi, Lyrion, MPD (fertig):** Scan nach Änderungen auslösen, gebündelt
- **Tdarr (fertig)**, beides einzeln schaltbar:
  - *Umwandeln:* Regeln wie „WAV → FLAC“; groovelint stößt Tdarr per API an und prüft danach, ob Tags und Cover noch da sind. Fehlendes wird aus dem Journal wiederhergestellt
  - *Prüfen:* Dateien auf Defekte testen lassen; Fehler erscheinen als eigener Befund neben `unreadable`
- Benachrichtigungen über Apprise und einfache Webhooks: Neues einsortiert, etwas unklar, Fehler, Backup fehlgeschlagen; auf Wunsch gebündelt (**fertig**)
- **Fertig, wenn:** eine neue Datei ohne Handgriff richtig getaggt und einsortiert in Jellyfin ankommt

**Weitere Formate**
- Schreiben: AIFF, WAV, AAC, APE, Musepack, WavPack (Lesen geht schon)
- Neu: DSF und DFF, die Tag-Bibliothek kennt beide schon
- MKA und WebM (nur Ton): dafür fehlt eine fertige Grundlage, zuerst als Prototyp. MKV und M4V sind Video und bleiben außen vor

### M7: Qualität und Duplikate (v0.7)
**Fertig in v0.7.0:** BPM und Tonart mit eigener Seite, Vergleich mit vorhandenen Tags, Schreibweise je Programm. Offen: Gegenprobe mit den DJ-Programmen selbst.

- **Fertig in v0.7.1:** Duplikate nach Fingerprint, Qualität und Dauer; Deluxe-Discs, Remixe und Live-Versionen gelten nicht als Duplikat
- **Fertig in v0.7.1:** Derselbe Track in mehreren Formaten oder Bitraten in einem Ordner; Regel, was bleibt
- **Fertig in v0.7.1:** Duplikate landen im Papierkorb, nie direkt gelöscht; mit Wiederherstellen und einstellbarer Frist
- **BPM erkennen (fertig in v0.7.0)** und so schreiben, wie es die in den Einstellungen gewählten Programme lesen (Traktor, rekordbox, Serato, Mixxx, Engine DJ): ganzzahlig, mit Nachkommastellen oder beides, im passenden Feld je Format. Vorhandene Werte bleiben, außer man will sie ersetzen; halbes und doppeltes Tempo werden gemeldet. Vor dem Bau an echten Dateien der Programme prüfen
- **Tonart erkennen (fertig in v0.7.0)**, im selben Durchgang wie BPM, denn beides braucht das dekodierte Audio. Schreibweise wählbar oder passend zum Programm: musikalisch (`Am`), Camelot (`8A`) oder Open Key (`1m`). Vorhandene Werte bleiben, außer man will sie ersetzen. Unsichere Ergebnisse werden als solche gezeigt; Vergleich mit den Werten aus Traktor an echten Dateien
- **Qualitätsprüfung (fertig in v0.7.2):** niedrige Bitrate, abgeschnittene oder defekte Dateien, FLAC aus MP3 erkannt am Frequenzverlauf

### M8: v1.0
- **Fertig in v0.8.0:** Regelformat und API stabil, OpenAPI-Beschreibung, DB-Migrationen getestet
- **Fertig in v0.9.0:** Reverse-Proxy- und OIDC-tauglich, auch unter einem Unterpfad
- **Fertig in v0.11.0:** Load-Marker für Traktor auf dem Gridpunkt beim ersten Ton, Umbenennen von Hand und nach Tags, Erklärungen zu Feldern anderer Programme, Farbwähler, freie Sortierung auf der Ordnerseite
- **Fertig in v0.12.0:** MCP-Schnittstelle: Assistenten wie Claude sehen nach und bereiten Änderungen als Vorschau vor
- **Fertig in v0.13.0:** Alles seit einem Zeitpunkt zurücknehmen, Ordner auswählen statt tippen, Erklärung für ähnliche Genres
- **Fertig in v0.14.0:** NFO-Dateien für Jellyfin, Emby und Kodi, Links zu den API-Schlüsseln, einfachere Ordnerzuordnung
- **Fertig in v0.25.0:** Webseiten, benannte Kommentare, Sterne, IDs von Datenbanken und Daten des iTunes Stores lassen sich ändern und leeren
- **Fertig in v0.24.0:** App für Home Assistant mit eigenem Image und die Integration `ha-groovelint`
- **Fertig in v0.23.0:** Namen, Erklärungen, Listen und Hinweise für über 200 Tags, eine Seite mit allen Tags; Liedtext bearbeiten; Ordner umbenennen; Fortschritt beim Speichern
- **Fertig in v0.22.0:** ID der Aufnahme bei MusicBrainz auch in MP3- und M4A-Dateien
- **Fertig in v0.21.1:** Knöpfe zum Markieren im Dateibrowser, markierte Dateien von dort sortieren
- **Fertig in v0.21.0:** Künstler suchen, die noch nicht in der Bibliothek sind, mit Übersicht wie bei vorhandenen; Tags vieler Dateien gleichzeitig schreiben
- **Fertig in v0.20.3:** Künstler und Alben im Dateibrowser führen auf ihre Seite; Tags aller Tracks auf der Albumseite ändern
- **Fertig in v0.20.2:** Der Eingang nimmt auch Dateien anderer Benutzer an
- **Fertig in v0.20.1:** Der Eingang lässt unfertige und fehlgeschlagene Downloads liegen; alle Dokumente auf Deutsch
- **Fertig in v0.19.0:** Beim Sortieren folgt der Dateibrowser der ausgewählten Datei auf ihre neue Seite; Erklärungen schließen mit Esc
- Praxistest mit echter Musik und den echten Programmen
- Testset aus 300 Alben für das Matching, Benchmarks mit einer echten Sammlung und gegen bliss
- Barrierefreiheit: Test mit einem Screenreader

### v1.1: DJ-Paket
- BPM und Tonart als Schritt in Aktionsgruppen und Eingangsordnern
- Passende Tracks nach Tonart (Camelot) und BPM vorschlagen, auf Wunsch gleich als Playlist
- Pfade direkt in Traktor- und rekordbox-Sammlungen anpassen, mit Vorschau, Backup der Sammlung und Rückgängig
- Playlists für Traktor (NML), rekordbox (XML) und Serato (Crates) exportieren

### v1.2: Lautheit und Songtexte
- ReplayGain messen (EBU R128) und in die Tags schreiben, der Ton bleibt unverändert
- **Fertig in v0.23.0:** Songtexte in den Tags ansehen und bearbeiten
- Songtexte als `.lrc` neben der Datei; Suche im Netz nur auf Wunsch

### v1.3: Zahlen
- **Fertig in v0.14.0:** Statistikseite mit Wachstum, Verteilungen, Rekorden und Verlauf, auch über API und MCP
- Prometheus-Endpoint `/metrics`, mit API-Schlüssel und anfangs aus

### v1.4: Abgleich ohne Netz
- Offline-Index aus den MusicBrainz-Dumps, zuerst als Prototyp

### v1.5: Gefunden werden
- Unraid und TrueNAS: Vorlagen sind fertig, müssen noch bei den Katalogen eingereicht werden
- **Fertig in v0.22.0:** Paketquelle für apt, gemeinsam mit WatchYourLAN und rbtop
- **Fertig in v0.22.0:** eigenes Skript für Proxmox VE
- **Fertig in v0.20.0:** Homebrew-Tap, `.deb` mit systemd-Dienst, crates.io mit `cargo binstall`, Docker Hub
- AUR (Arch Linux)
- Verzeichnisse für MCP-Server
- Mit genug Sternen: offizielles Homebrew (225 bei eigener Einreichung) und awesome-rust (50, oder 2000 Downloads auf crates.io)
- Skript für Proxmox (community-scripts), frühestens ab 22.06.2027 und mit 600 Sternen
- Einträge bei awesome-selfhosted (frühestens ab 23.04.2027), selfh.st und anderen Verzeichnissen

### v1.6: Dateien und Formate
- Umwandeln beim Export (z. B. FLAC → MP3) mit Tdarr, Export nach Zeitplan
- Alben in einer Datei am Cue-Sheet aufteilen, zuerst als Prototyp; eingebettete Cue-Sheets lesen
- Opus, APE, Musepack, WavPack und DSD anhören und auswerten
- MKA, WebM und der Ton aus MP4-Dateien, zuerst als Prototyp
- Eigene Pfadvorlagen pro Bibliothek, Musikordner umziehen
- Gleichnamige Künstler im Pfad unterscheiden

### v1.7: Besseres Matching
- Barcode, Katalognummer, ISRC und die IDs aus Lidarr nutzen, Discogs als weitere Quelle
- Ordner mit Einzeltracks und Alben in einer Datei vergleichen
- Pressungen, verwandte Künstler und Genres in der Bibliothek

### v1.8: Mehr von selbst
- Cover als Schritt in Aktionsgruppen und Eingangsordnern
- Pro Regel wählbar: Probleme ohne Nachfrage beheben

### Später
- Klassik-Regeln, eigene Regeln als Plugin (WASM)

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
| Homebrew-Tap, `.deb` mit systemd-Dienst, crates.io / `cargo binstall` | v0.20 |
| Paketquelle für apt (`gbomacfly/apt`), gemeinsam mit WatchYourLAN und rbtop | v0.22.0 |
| Skript für Proxmox VE, Vorlage für Unraid, eigene App für TrueNAS | v0.22.0 |
| App für Home Assistant mit eigenem Image und die Integration `ha-groovelint` | v0.24.0 |
| AUR, Proxmox-Skript bei community-scripts | geplant für v1.5 |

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

## Was Nutzer ähnlicher Projekte wollen

Durchgesehen am 23.12.2026, sortiert nach Daumen hoch auf GitHub. Die Zahlen sind klein und zeigen nur eine Richtung.

| Wunsch | Projekt | Daumen | Bei uns |
|---|---|---|---|
| Album als eine Datei mit `.cue` | [Lidarr #515](https://github.com/Lidarr/Lidarr/issues/515) | 58 | M4 |
| Namen als Alias in anderer Schrift | [Lidarr #3481](https://github.com/Lidarr/Lidarr/issues/3481) | 39 | M5 |
| Begleitdateien mitnehmen | [Lidarr #484](https://github.com/Lidarr/Lidarr/issues/484) | 27 | M4 |
| Pfade relativ zum Musikordner | [beets #133](https://github.com/beetbox/beets/issues/133) | 23 | vorhanden, Umzug in M4 |
| Mehrfach belegte Tags | [beets #505](https://github.com/beetbox/beets/issues/505), [metadata-remote #29](https://github.com/wow-signal-dev/metadata-remote/issues/29) | 20, 8 | M3 |
| Unvollständige Alben zuordnen | [wrtag #84](https://github.com/sentriz/wrtag/issues/84) | 19 | M5 |
| Warnung bei Hardlinks und Taggen | [Lidarr #1016](https://github.com/Lidarr/Lidarr/issues/1016) | 13 | vorhanden |
| Doppelte in verschiedenen Formaten | [beets #791](https://github.com/beetbox/beets/issues/791) | 13 | M7 |
| Cover für Einzeltracks | [beets #132](https://github.com/beetbox/beets/issues/132) | 9 | fertig in v0.5.0 |
| Suchen und Ersetzen in Tags | [metadata-remote #6](https://github.com/wow-signal-dev/metadata-remote/issues/6) | 7 | M3 |
| Rechte und Besitzer nicht ändern | [metadata-remote #51](https://github.com/wow-signal-dev/metadata-remote/issues/51) | 5 | vorhanden |
| Login | [metadata-remote #46](https://github.com/wow-signal-dev/metadata-remote/issues/46) | 4 | M3 |
| Nachricht, wenn Eingabe nötig | [betanin #74](https://github.com/sentriz/betanin/issues/74) | 4 | M6 |

Bewusst nicht: Streaming und Abspielstatistik, ein eigener Downloader (groovelint gibt Suchen nur an Prowlarr weiter), Wunschlisten aus Streaming-Diensten, mehrere Benutzer mit Rollen.

## Risiken

| Risiko | Gegenmaßnahme |
|---|---|
| Datenverlust beim Schreiben | Nur-Lesen als Standard, Journal, Abbruchtests in CI |
| Lidarr und wir arbeiten gegeneinander | Zuständigkeit pro Bibliothek, ab M3 |
| Umsortieren bricht Pfade in Playlists und DJ-Software | `.m3u` wird angepasst, Vorschau und Undo; auf der DJ-Platte bleiben die Pfade stabil (M4) |
| Falsche Online-Treffer | Schwelle plus Abstand zum Zweitplatzierten, Testset in CI |
| [AcoustID](https://acoustid.org/webservice) verlangt seit 1.1.2027 auch beim Nachschlagen einen Benutzer-Key; nur nicht-kommerziell, max. 3 Anfragen/s | Key in der Konfiguration, ohne Key läuft alles außer Fingerprints |
| Große Dateien werden für kleine Tag-Änderungen komplett neu geschrieben | Padding nutzen, Schreibvorgänge pro Datei bündeln |
| Scope wächst Richtung Player oder Downloader | Beides ist ausgeschlossen; das Laden übernehmen Prowlarr und seine Clients |

## Offen

- Größe und Formate der echten Bibliothek, für realistische Budgets
