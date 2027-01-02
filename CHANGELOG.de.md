# Changelog

[English](CHANGELOG.md) · **Deutsch**

Alle nennenswerten Änderungen an groovelint. Das Format folgt [Keep a Changelog](https://keepachangelog.com/de/1.1.0/), die
Versionen folgen [Semantic Versioning](https://semver.org/lang/de/).

## [Unreleased]

## [0.25.2] - 2027-01-02

### Geändert
- Die Cover-Seite sucht beim Öffnen von selbst online, wenn die Dienste eingeschaltet sind.
- Künstler und Titel stehen dort auch bei einer einzelnen Datei ohne Album schon da. Fehlen die Tags, kommen sie aus dem
  Dateinamen, auch in der Form `Künstler ｜ Titel`.
- Beim ersten Scan erscheinen Treffer schon nach 64 statt 1024 Dateien, und die Zahl der Dateien steht vorher da. Das hilft vor allem
  bei Netzlaufwerken.

### Behoben
- Die App für Home Assistant startete nicht mehr, wenn du in der Konfiguration statt `/media` einen Ordner darin eingetragen hast. Jetzt
  gilt, was dort steht. groovelint liest den neuen Ordner neu ein, deine Dateien und das Undo bleiben.
- Beim Speichern im Dateibrowser stand dunkle Schrift auf dunklem Grund. Solange groovelint auf einen Scan wartet, bleibt unter dem
  Balken auch kein leerer Platz mehr.

## [0.25.1] - 2027-01-02

### Behoben
- In der App für Home Assistant ließ sich nichts speichern: Schon das erste *Weiter* im Assistenten meldete
  *Anfrage von einer anderen Webseite*.
- Ordner, die groovelint beim Umbenennen oder Sortieren anlegt, geben ihre Gruppe wieder an neue Dateien weiter, wenn der alte Ordner das
  tat. Bisher ging das verloren, wenn groovelint nicht in dieser Gruppe ist, und die Dateien darin ließen sich nicht mehr ändern.
- Gehört eine Datei einer Gruppe, in der groovelint nicht ist, sagt die Meldung das jetzt und nennt die Lösung, statt nur
  *Operation not permitted*. Die [Anleitung](docs/GUIDE.de.md#wenn-die-musik-einer-anderen-gruppe-gehört) erklärt es.

## [0.25.0] - 2027-01-01

### Neu
- Fast alles, was *Andere Daten* bisher nur anzeigte, lässt sich jetzt im *Dateibrowser* ändern und leeren, auch für viele Dateien auf einmal:
  Webseiten, Kommentare und Liedtexte mit Beschreibung, Sterne, Abspielzähler, Nutzungsbedingungen, IDs von Datenbanken und was der
  iTunes Store geschrieben hat. Nur was Programme für sich selbst berechnet haben, bleibt, wie es ist, etwa Beatgrids.
- Produzent, Toningenieur, Arrangeur und andere stehen in MP3-Dateien dort, wo andere Programme sie suchen. Mehr Felder haben einen eigenen
  Platz, darunter die Erstveröffentlichung, Podcasts und klassische Werke.
- Die Seite [Alle Tags](docs/TAGS.de.md) sagt, welche Einträge groovelint nur anzeigt.

### Behoben
- Die Seite [Alle Tags](docs/TAGS.de.md) nannte die wichtigsten Felder so, wie groovelint sie nennt, und nicht so, wie sie in der Datei heißen.
  Mehrere Erklärungen dort und im *Dateibrowser* sind klarer, etwa die der Tracknummer.

## [0.24.0] - 2027-01-01

### Neu
- groovelint läuft als App in Home Assistant: in der Seitenleiste, ohne zweite Anmeldung und mit einem eigenen Image,
  `ghcr.io/gbomacfly/ha-groovelint`. Die [Anleitung](docs/GUIDE.de.md#home-assistant) zeigt, wie du sie installierst.
- Die Integration [ha-groovelint](https://github.com/gbomacfly/ha-groovelint) zeigt Probleme, wartende Vorschauen und laufende Aufgaben
  als Entitäten in Home Assistant und startet Scans und Backups.

## [0.23.0] - 2027-01-01

### Neu
- Der *Dateibrowser* kennt rund 200 Felder: Er gibt ihnen einen lesbaren Namen und sagt, wofür sie gut sind, wer sie schreibt und wie
  sie in der Datei heißen. Die neue Seite [Alle Tags](docs/TAGS.de.md) listet alle auf.
- Wo nur bestimmte Werte Sinn ergeben, wählst du aus einer Liste: Tonart, *Zusammenstellung*, Energie, expliziter Text, Art des Mediums
  sowie Status und Land einer Veröffentlichung bei MusicBrainz. Ein Hinweis erscheint, wenn ein Datum, ein ISRC, ein Barcode, eine ID oder
  eine Webadresse nicht so aussieht, wie sie soll.
- *Zusammenstellung*, *Ohne Pausen*, *Expliziter Text* und *Art des Mediums* lassen sich jetzt auch in M4A-Dateien ändern.
- Liedtexte lassen sich im *Dateibrowser* lesen, ändern und entfernen.
- *Ordner umbenennen* auf der Seite eines Ordners gibt ihm einen anderen Namen oder Platz, mit allem darin, Vorschau und Undo.
- *Andere Daten* zeigt auch, was der iTunes Store geschrieben hat, Abspielzähler, Webseiten und IDs anderer Datenbanken, und in Worten, was
  Zahlen bedeuten.

### Geändert
- Während der *Dateibrowser* speichert oder etwas rückgängig macht, zeigt er, was gerade passiert: den Fortschritt mit Balken, die Datei,
  die gerade dran ist, wie lange es ungefähr noch dauert und worauf er wartet, etwa auf einen Scan.

### Behoben
- Stand in einer MP3-Datei ein Wort statt der Zahl der Discs oder Tracks, ließ sich dieses Feld nicht leeren.

## [0.22.0] - 2027-01-01

### Neu
- Eine [Paketquelle für apt](https://github.com/gbomacfly/apt), dieselbe wie für [WatchYourLAN](https://github.com/gbomacfly/WatchYourLAN) und [rbtop](https://github.com/gbomacfly/rbtop): Unter Debian,
  Ubuntu und Proxmox VE aktualisiert `apt upgrade` jetzt auch groovelint.
- Für Proxmox VE legt ein [Skript](packaging/proxmox/create.sh) einen Container mit groovelint an und bindet deinen Musikordner ein.
  Die [Anleitung](docs/GUIDE.de.md#proxmox-unraid-und-truenas) beschreibt auch Unraid, TrueNAS und Portainer. Noch nicht auf echten Servern ausprobiert.
- `man groovelint` erklärt alle Befehle und Optionen, auf Deutsch und Englisch. Die Seite kommt mit dem Paket für Debian und Ubuntu und
  mit Homebrew und liegt in den Archiven der Releases.
- Die ID der Aufnahme bei MusicBrainz liest und schreibt groovelint jetzt auch in MP3-, AAC-, WAV-, AIFF- und DSF-Dateien (`UFID`) und in
  M4A-Dateien (`MusicBrainz Track Id`), so wie Picard. Bisher bekamen sie nur FLAC-, Ogg- und Opus-Dateien, und eine alte ID blieb neben einem neuen Titel stehen. (#160)

### Behoben
- Ein Fortschritt wie *Hört an: 38 von 95 Dateien* bleibt nicht mehr stehen, nachdem du in der Liste etwas ausgewählt hast. Er läuft
  weiter, und am Ende zeigt ein Knopf das Ergebnis. Eine aufgeklappte Liste, etwa die der ausgelassenen Dateien, bleibt offen.
- *Am Klang erkennen* scheiterte bei manchen MP3-Dateien mit „die neuen Werte kommen nicht richtig zurück“: wenn ein Künstler doppelt
  genannt ist, etwa bei einem Medley, und die Datei einen ID3v1-Tag hat. Die Datei blieb, wie sie war. Auch ein neuer Versuch klappt jetzt.

## [0.21.1] - 2026-12-28

### Neu
- Der *Dateibrowser* hat Knöpfe über der Liste: *Alle markieren*, *Nichts markieren* und *Markierung invertieren*. (#149)
- *In Ordner sortieren* im *Dateibrowser* sortiert die markierten Dateien nach deinen Vorlagen, mit Vorschau. (#150)

## [0.21.0] - 2026-12-28

### Neu
- *Bibliothek → Neue Künstler finden* sucht bei MusicBrainz nach Künstlern, von denen du noch nichts hast. Ihre Seite zeigt Text, Bild,
  Eckdaten, Links und die Diskografie, und Prowlarr kann jedes Album holen. Auch beide Suchen führen dorthin. (#147)

### Geändert
- Tags vieler Dateien zu ändern geht auf einer beschäftigten oder langsamen Platte viel schneller: groovelint schreibt bis zu acht
  Dateien gleichzeitig und vermerkt 24 auf einmal im Journal, statt für jede Datei fünfmal auf die Platte zu warten. Rückgängig machen
  profitiert genauso. Nach einem Absturz ist weiterhin für jede Datei klar, was mit ihr passiert ist. (#148)

## [0.20.3] - 2026-12-28

### Neu
- Im *Dateibrowser* öffnet ein Klick auf Künstler, Album-Künstler oder Album die passende Seite der Bibliothek. Ein Klick neben
  den Namen wählt die Datei wie bisher aus. (#145)
- *Tags aller Tracks ändern* auf der Seite eines Albums setzt Genre, Datum, Album und Album-Künstler für das ganze Album auf
  einmal, mit Vorschau und Rückgängig. (#146)

## [0.20.2] - 2026-12-28

### Behoben
- Ein *Eingang* nimmt auch Dateien an, die einem anderen Benutzer gehören, etwa von einem Download-Client mit eigenem Benutzer.
  Bisher scheiterte das mit „Besitzer der Datei behalten: Operation not permitted“. Die Dateien gehören danach groovelint und
  behalten ihre Rechte und, wenn möglich, ihre Gruppe. (#144)

## [0.20.1] - 2026-12-28

### Neu
- Die Anleitung richtet NZBGet, SABnzbd und qBittorrent Schritt für Schritt ein, jeden in einem eigenen Abschnitt. Sie und
  *Einstellungen → Prowlarr* sagen jetzt, dass ein Container neu angelegt werden muss, bevor er ein neues Volume kennt. (#134)
- Changelog, Sicherheit, Mitmachen, Verhaltenskodex, Barrierefreiheit und Übersetzen gibt es auch auf Deutsch. (#143)

### Behoben
- Ein *Eingang* lässt Ordner in Ruhe, an denen SABnzbd oder NZBGet noch arbeitet oder deren Download fehlgeschlagen ist
  (`_UNPACK_…`, `_FAILED_…`, `_unpack`). Bisher konnte ein halbes Album einsortiert werden. Die Seite sagt, wie viele Dateien
  dort liegen. (#142)

## [0.20.0] - 2026-12-28

### Neu
- Installieren ohne Docker: `brew install gbomacfly/tap/groovelint` auf dem Mac, ein `.deb` mit systemd-Dienst für Debian und
  Ubuntu und `cargo binstall groovelint` oder `cargo install groovelint` von crates.io. (#103)
- Neue Versionen gibt es auch auf Docker Hub, mit denselben Tags wie auf ghcr.io. (#138)

### Behoben
- Die Programme für macOS sind wieder dabei. In 0.18.0 und 0.19.0 fehlten sie, weil GitHub keinen Mac frei hatte. (#103)

## [0.19.0] - 2026-12-27

### Neu
- Esc schließt die Erklärungen zu Feldern anderer Programme, ebenso *Spalten* und *Tasten* im Dateibrowser. Diese beiden
  schließt auch ein Klick daneben. Den Link in einer Erklärung erreichst du mit der Tabulatortaste. (#100)

### Geändert
- Rutscht die ausgewählte Datei beim Sortieren auf eine andere Seite der Liste, öffnet der Dateibrowser diese Seite, und die
  Datei bleibt ausgewählt. Bei mehreren folgt er der, bei der du zuletzt warst, und sagt, wie viele auf anderen Seiten sind.
  Dasselbe gilt, wenn ein neuer Name eine Datei auf eine andere Seite bringt. (#101)
- Screenreader: Der Dateibrowser sagt, bei welcher Datei die Tastatur ist, ob sie ausgewählt ist und wie viele es sind. (#100)

### Behoben
- Screenreader: Die Säulen der Statistik, die zu ihren Dateien führen, haben einen Namen. (#100)

## [0.18.0] - 2026-12-27

### Neu
- Das Recht eines Schlüssels für API und MCP lässt sich ändern. Es gilt sofort, und der Schlüssel bleibt derselbe. (#137)

## [0.17.1] - 2026-12-27

### Geändert
- *Einstellungen → MCP* zeigt die vorhandenen Schlüssel mit ihrem Recht und der letzten Nutzung und führt zu ihnen. (#135)

### Behoben
- Die Suche nach `ACDC` findet AC/DC: Zeichen innerhalb eines Namens musst du nicht mittippen. (#136)

## [0.17.0] - 2026-12-27

### Neu
- Prowlarr: Neben fehlenden Titeln und Alben sucht ein Pfeil und gibt den besten Treffer an deinen Download-Client, eine Lupe
  öffnet die Suche in Prowlarr. Ein Eingang sortiert ein, was ankommt. *Einstellungen → Prowlarr* führt Schritt für Schritt
  durch die Einrichtung, für NZBGet, SABnzbd und qBittorrent. (#134)
- Die Seite eines Albums zeigt alles, was darüber bekannt ist: Datum, Erstveröffentlichung, Art, Label, Katalognummer,
  Barcode, Medium, Land, Genres, Komponist, CDs, Titel und Länge jeder CD, BPM, Art und Qualität der Dateien und seit wann es
  da ist. Sind Infos aus dem Internet eingeschaltet, ergänzt MusicBrainz, was die Dateien nicht sagen, und das ist
  gekennzeichnet. (#133)
- Links zu Wikipedia, MusicBrainz, Discogs und anderen, die Flagge des Künstlers und fehlende Titel mit Namen. (#133)

## [0.15.0] - 2026-12-27

### Neu
- Klicken statt tippen: Genres, Künstler, Alben, Jahre, Playlists und Ordner für einen Export hakst du in einer Liste mit
  Suche an. Dieselbe Liste gibt es für Smart Playlists, erlaubte Genres, Dateitypen und das Genre eines Eingangs. Der Zielordner
  einer Kopie lässt sich auswählen, und ein Klick setzt ein Feld in eine Vorlage ein. (#132)

### Geändert
- Ein Export zeigt nur die Felder, die seine Auswahl braucht. (#132)

## [0.14.2] - 2026-12-27

### Behoben
- Lehnt MusicBrainz Anfragen ab, hat groovelint mehr Geduld: Es wartet bis zu 25 Sekunden, fragt danach langsamer, und offene
  Seiten versuchen es von selbst noch einmal. Antworten, die es schon hat, bleiben erhalten, der nächste Versuch macht also
  dort weiter, wo der letzte aufgehört hat. (#131)

## [0.14.1] - 2026-12-27

### Behoben
- Änderst du nur die Adresse eines anderen Programms oder von Tdarr, bleibt der gespeicherte Schlüssel erhalten. Ohne Anmeldung
  für groovelint geht ein Schlüssel weiterhin nur an einen anderen Server, wenn du ihn neu einträgst, aber jetzt sagt die Seite
  das und warum. (#128)
- Eine Adresse mit `https://` für ein Programm, das nur `http` spricht, und ein Zertifikat, dem nicht vertraut wird, werden
  so erklärt, dass es weiterhilft. (#128)
- Ein Name wie `music.lan`, der sich nicht finden lässt, führt zu einer Erklärung. `docker-compose.yaml` und die Anleitung
  zeigen, wie du deinen eigenen DNS-Server einträgst. (#129)
- *Jetzt scannen* für Music Assistant fragt nach, ob der Scan wirklich läuft, und sagt Bescheid, wenn es keine Quelle zum
  Durchsuchen gibt. (#130)
- *Jetzt scannen* für Jellyfin und Emby sagt nur dann, dass eine Bibliothek den Ordner hat, wenn sich das prüfen ließ. (#128)

## [0.14.0] - 2026-12-27

### Neu
- *Sammlung → Statistik*: Summen, Wachstum, Genres, Künstler, Alben, Jahre, Jahrzehnte, Längen, BPM, Tonarten, Dateitypen,
  Bitraten, Ordner, Länder, wie vollständig die Tags sind, Rekorde wie der längste Titel, Probleme und was groovelint getan
  hat. Gezählt nach Titeln, Spielzeit oder Größe, für alles oder nur für einen Ordner oder ein Genre. Fast jede Säule führt zu
  ihren Dateien. (#72)
- groovelint merkt sich ab jetzt die Zahl der Titel und Probleme jedes Tages und zeigt, wie sie sich entwickeln. (#72)
- Dieselben Zahlen für Programme unter `/api/v1/statistics` und für Assistenten über MCP. (#72)
- *Aufräumen → NFO-Dateien* schreibt `album.nfo` und `artist.nfo` für Jellyfin, Emby und Kodi, mit Vorschau und Undo oder von
  selbst nach jedem Scan. Dateien von anderen bleiben, außer du willst sie ersetzen. (#126)
- Unter *Andere Programme* führt ein Link zu der Seite von Jellyfin, Emby, Lidarr oder Music Assistant, die den Schlüssel
  erzeugt, sobald die Adresse eingetragen ist. Bei den anderen steht dabei, wo du ihn findest. Dasselbe gilt für Tdarr. (#127)

### Geändert
- Ordner, die in einem anderen Programm einen anderen Pfad haben, sind zwei Felder nebeneinander statt eines Textes mit
  Pfeilen. Das erste ist schon ausgefüllt. (#127)
- Neue Programme haben schon ihren Namen. (#127)
- Die gespeicherte Adresse eines Ziels für Benachrichtigungen steht beim Bearbeiten da. Dienste mit ihren Passwörtern bleiben
  verborgen. (#127)
- *Jetzt scannen* für Jellyfin und Emby verlässt sich nicht mehr auf die bloße Antwort, die für jeden Ordner gleich ist:
  groovelint prüft, ob eine Bibliothek den Ordner hat oder der Scan wirklich läuft. (#127)

## [0.13.0] - 2026-12-27

### Neu
- Alles seit einem Zeitpunkt zurücknehmen: die letzte Stunde, 3 oder 24 Stunden oder seit einem Tag und einer Uhrzeit deiner
  Wahl, unter *Änderungen → Mehrere zurücknehmen*. Auf der Seite einer Änderung: *Diese und alle späteren zurücknehmen*. Du
  siehst vorher, was zurückgeht. (#123)
- Ordner lassen sich mit `+` auswählen statt eintippen, überall, wo nach einem Ordner deiner Musik gefragt wird: Ordner, die
  bleiben, wie sie sind, *Nur in diesem Ordner*, Eingänge, Playlists und Duplikate. (#125)

### Geändert
- *Genres* sagt, warum manche hervorgehoben sind: Sie sind wahrscheinlich dasselbe Genre in anderer Schreibweise. Ein Klick
  hakt so eine Gruppe an und trägt den Namen ein, oder alle werden auf einmal zusammengeführt. Auch das Zeichen für Leerzeichen
  ist erklärt. (#124)
- *Änderungen* zeigt auch die Uhrzeit und wann etwas angewendet wurde, nicht wann seine Vorschau entstand. (#123)

### Behoben
- Bei ähnlichen Genres wird nie eine Schreibweise mit einem Leerzeichen am Rand als neuer Name vorgeschlagen. (#124)
- Auf breiten Monitoren ist *Änderungen* wieder eine Liste, untereinander mit Zeit, Titel und Ergebnis, statt zwei Spalten
  nebeneinander. *Probleme* bekommt erst ab neun Alben eine zweite Spalte. Einzelne Kästen und Eingabefelder ziehen sich nicht
  mehr über den ganzen Monitor. (#122)

## [0.12.0] - 2026-12-27

### Neu
- Assistenten wie Claude können groovelint über MCP benutzen: Probleme, Dateien und Tags ansehen, suchen und Änderungen als
  Vorschau vorbereiten. Das Anwenden bleibt bei dir, außer der Schlüssel erlaubt mehr. *Einstellungen → MCP* legt einen
  Schlüssel an und zeigt, was du eintragen musst. `groovelint mcp` verbindet Assistenten, die nur Programme auf ihrem eigenen
  Rechner starten. (#86)
- Der *Load-Marker für Traktor* geht auf Wunsch auch ohne Beatgrid: direkt auf dem ersten Ton. (#87)
- Ein neues Logo, neue Bilder und eine Animation in der README und ein Vergleich mit anderen Programmen. (#88)
- Wie du mitmachen kannst, ein Verhaltenskodex, eine Seite zur Barrierefreiheit und eine Vorlage für Pull Requests. (#89)

### Geändert
- Umbenennen und Verschieben geht in großen Sammlungen und auf langsamen Laufwerken viel schneller. groovelint durchsucht nicht
  mehr jedes Mal die ganze Sammlung nach Playlists, sondern kennt sie vom letzten Scan. (#91)

### Behoben
- Die Knöpfe unter den Tags im Dateibrowser werden nicht mehr abgeschnitten, wenn der Kopf der Seite zwei Zeilen braucht. (#88)
- *Ordner, in denen nichts verschoben wird* nimmt auch den Pfad eines Links an, der in den Musikordner führt. (#90)
- Die Tests laufen wieder unter macOS, also gibt es Programme für den Mac. (#90)

## [0.11.0] - 2026-12-27

### Neu
- Die Liste auf der Seite eines Ordners lässt sich nach jeder Spalte sortieren. *Sortierung löschen* führt dort und im
  Dateibrowser zurück zur Reihenfolge des Albums. (#79)
- *Weitere Felder* und *Andere Daten* erklären, was die Einträge anderer Programme bedeuten: wer sie schreibt und wofür, mit
  einem Link. Bekannt sind unter anderem Traktor, Serato, beaTunes, Mixed In Key, iTunes, Windows Media Player und
  ReplayGain. (#80)
- Felder für Farben wie `beaTunes_COLOR` haben einen Farbwähler, und es kommt nichts anderes als eine Farbe hinein. (#81)
- Eine Datei umbenennen: mit dem Stift hinter ihrem Namen im Dateibrowser oder mit `F2`. Songtexte und Cue-Sheets kommen mit,
  und es lässt sich zurücknehmen. (#82)
- *Dateiname aus den Tags*, für die ausgewählten Dateien im Dateibrowser und für alle auf der Seite eines Ordners, mit sechs
  Mustern oder deinem eigenen und einer Vorschau. (#82)
- Load-Marker für Traktor: Traktor beginnt beim Laden eines Titels am ersten Ton, auf der nächstgelegenen Linie des Beatgrids.
  Für Dateien, in denen Traktor ein Beatgrid hinterlassen hat, auch als Schritt einer Aktionsgruppe. (#83)

### Geändert
- README und Beschreibungen sagen, was aus groovelint geworden ist, mit gemessenen Geschwindigkeiten. (#84)

### Behoben
- Ausgewählte Dateien im Dateibrowser bleiben ausgewählt, wenn die Liste sortiert wird. (#79)
- Beim Scrollen verdeckt kein Bild mehr den Kopf der Liste im Dateibrowser. (#79)
- Zeilenumbrüche in *Andere Daten* sind Zeilenumbrüche statt `<U+000A>`. (#80)
- Eine Datei lässt sich auf denselben Namen in anderer Groß- und Kleinschreibung umbenennen. (#82)

## [0.10.0] - 2026-12-27

### Neu
- Ein *Eingang* kann ein Consume-Ordner auf einem anderen Laufwerk sein: Binde ihn in den Musikordner ein, wirf Dateien hinein,
  und sie werden getaggt und einsortiert. Zwischen Laufwerken wird die Datei kopiert, und in jedem Moment gibt es eine ganze,
  auch nach einem Stromausfall. Nach einer Unterbrechung macht der Eingang von selbst weiter. Fehlt der Ordner, wird er
  angelegt, und er bleibt, wenn er leer ist. (#75)
- Ein *Eingang* kann Dateien ohne Titel oder Künstler am Klang erkennen, wo es keinen Zweifel gibt. (#75)
- Suche nach allem oben auf jeder Seite (Taste `/` oder Strg+K): Künstler, Alben, Titel, Genres und Playlists, aber auch Seiten,
  Einstellungen, Regeln und die Anleitung. Akzente spielen keine Rolle. (#76)
- *Probleme* sagt, wie viele Dateien in deinen Ordnern keine Musik sind und welche Arten es sind. (#77)
- *Sortieren* zeigt die Ordner, in denen nichts verschoben wird, und ein Tippfehler in einem davon fällt auf. (#77)

### Geändert
- Titel stehen in der Reihenfolge des Albums, nach CD und Tracknummer, auf der Seite eines Albums, in der Bibliothek und im
  Dateibrowser. Andere Spalten kannst du dort weiterhin wählen. (#78)
- Gespeicherte Änderungen sind sichtbar: Die Seite der Änderung sagt es und führt zurück zum Album, und offene Seiten mit
  Dateien zeigen den neuen Stand von selbst, auch wenn du im Browser zurückgehst. (#78)
- *Einstellungen* im Menü führt auch zu *API*, *Aussehen* und *Einrichtung*. (#77)
- Viele Dateien aus dem Papierkorb zurückzuholen ist ein Schritt statt einer pro Datei. (#77)

### Behoben
- Falsche Eingaben in den Einstellungen, etwa eine unbekannte Sprache, werden erklärt, statt mit „Etwas ist schiefgegangen“ zu
  enden. (#77)
- Eine Datei, die die gewünschte ID3-Version schon hat, wird beim Umwandeln ausgelassen. Vorher entstand eine Änderung, die
  sich nie zurücknehmen ließ. (#77)
- Der Healthcheck des Containers funktioniert, wenn `GROOVELINT_LISTEN` eine einzelne Adresse ist. (#77)
- Seiten der Anleitung sind nicht mehr breiter als ein Handy, und Screenreader verstehen Überschriften, Tabellen und Listen
  besser. (#77)

## [0.9.1] - 2026-12-26

### Neu
- Mehr Probleme haben einen Knopf neben sich: Genres, die nur anders geschrieben sind als in deiner Liste (*Beheben*), kaputte
  Dateien (*In den Papierkorb*, immer für ein Album), fehlende oder kleine Cover (*Cover suchen*) und unbekannte Genres
  (*Genres zusammenführen*). Die gefilterte Liste führt zur Suche nach allen Covern und sortiert alle Dateien ein, die am
  falschen Platz liegen. (#65)

### Behoben
- Ein einzelner kaputter Eintrag in einem ID3v2-Tag, etwa eine leere Liste der Beteiligten, macht nicht mehr die ganze Datei
  `unreadable`. groovelint lässt diesen Eintrag weg, wie es Player auch tun. Solche Dateien werden beim nächsten Scan noch
  einmal gelesen. (#66)

## [0.9.0] - 2026-12-26

### Neu
- Anmeldung über einen anderen Dienst mit OpenID Connect, etwa Authentik, Authelia oder Keycloak, mit oder ohne Passwort
  daneben. Gruppen oder Benutzernamen entscheiden, wer hineindarf. Neue Einstellungen gelten erst, wenn eine Anmeldung damit
  geklappt hat, so sperrt sich niemand aus. Die Anleitung hat ein Kapitel für jeden Dienst. (#36)
- `GROOVELINT_BASE_PATH` betreibt groovelint unter einem Pfad wie `https://example.org/groovelint`. (#36)
- *Beheben* für versteckte Zeichen in Datei- und Ordnernamen, für ein Album oder überall. Das geht auch bei Dateien, die sich
  nicht lesen lassen, nimmt Cover und Playlists mit, hat eine Vorschau und lässt sich zurücknehmen. (#64)

### Geändert
- Nach dem Abmelden zeigt groovelint die Anmeldeseite. (#36)
- Adressen in Beispielen beginnen mit `https`, wenn die Seite so geöffnet wurde. (#36)

### Hinweis
- Ältere Versionen kennen die Anmeldung mit OpenID Connect nicht. Setz ein Passwort, bevor du zu einer zurückgehst, sonst ist
  groovelint offen. (#36)

## [0.8.1] - 2026-12-26

### Neu
- *Einstellungen → Aussehen* hat sieben Farbthemen, jedes hell und dunkel, eins davon mit starkem Kontrast. (#35)
- Eigene Farben: Wähl vier, alle anderen ergeben sich daraus. Eine Vorschau zeigt sie vor dem Speichern, und Farben, die sich
  nicht lesen lassen, werden abgelehnt. (#35)

## [0.8.0] - 2026-12-26

### Neu
- Eine API für Skripte und andere Programme unter `/api/v1/`: Zahlen, Probleme, Regeln, Genres, Dateien mit ihren Tags und
  Änderungen, dazu Scans und Backups starten, Vorschauen anwenden und Änderungen zurücknehmen. Beschrieben ist sie mit OpenAPI
  3.1 in `docs/openapi.json`, auch auf deinem eigenen Server. (#34)
- *Einstellungen → API* legt Schlüssel an: einen pro Programm, zum Lesen, zum Starten von Aufgaben oder zum Ändern von Dateien.
  Die Anleitung hat ein Beispiel für Home Assistant. (#34)
- `groovelint config` prüft die Konfigurationsdatei. (#34)

### Geändert
- `groovelint.toml` enthält jetzt die Version ihres Formats. Vorhandene Dateien bleiben gültig. Namen von Einstellungen, Regeln
  und Feldern der API bleiben ab jetzt bestehen, und die Anleitung sagt, worauf du dich verlassen kannst. (#34)
- Datenbanken aller Versionen seit 0.1 sind Teil der Tests: Sie werden auf den neuen Stand gebracht, und alte Änderungen lassen
  sich weiterhin zurücknehmen. (#34)

### Behoben
- Zwei Anfragen nach einem Backup im selben Moment erzeugen nicht mehr zwei. (#34)

## [0.7.2] - 2026-12-26

### Neu
- *Aufräumen → Qualität* liest jede Datei bis zum Ende und findet abgeschnittene und beschädigte, verlustfreie Dateien, die aus
  MP3 entstanden sind, hohe Bitraten mit wenig darin, niedrige Bitraten und hohe Abtastraten ohne Nutzen. Beschädigte Dateien
  stehen auch unter *Probleme*. (#33)
- Duplikate nutzen die Ergebnisse: Ein FLAC, das aus einem MP3 entstanden ist, gewinnt nicht mehr gegen eine bessere Datei, und
  eine beschädigte gewinnt nie. (#33, #32)

### Geändert
- Die Suche nach BPM und Tonart prüft nebenbei die Qualität, und umgekehrt. (#33, #31)

## [0.7.1] - 2026-12-26

### Neu
- *Aufräumen → Duplikate* findet doppelte Aufnahmen am Klang, auf deinem Server: in mehreren Formaten, als Kopie oder als ganzes
  Album. Die beste Datei bleibt, nach Qualität oder nach Ordnern und Dateitypen deiner Wahl. Dieselbe Aufnahme auf mehreren Alben
  und fast gleiche, etwa Clean-Versionen, haben eigene Listen, in denen nichts angehakt ist. (#32)
- Ein Papierkorb: Nichts wird sofort gelöscht. Dateien kommen mit einem Klick an ihren alten Platz zurück, Playlists nennen
  solange die Datei, die bleibt, und endgültig gelöscht wird nur von Hand oder nach einer Zeit, die du festlegst. (#32)

## [0.7.0] - 2026-12-26

### Neu
- *Aufräumen → BPM und Tonart*: groovelint hört sich deine Dateien an, auf deinem Server, und findet das Tempo mit zwei Stellen
  nach dem Komma. Eine Vorschau ergänzt, was fehlt. Bereich, Stellen und Genre entscheiden zwischen halbem und doppeltem Tempo,
  und die Seite vergleicht die Ergebnisse mit Werten, die schon in den Tags stehen. (#31)
- Die Tonart wird gleich mitgefunden und als `Am`, `8A` oder `1m` geschrieben, mit einem Knopf pro DJ-Programm für die übliche
  Schreibweise. Tonarten in anderer Schreibweise lassen sich umschreiben. Unklare Ergebnisse sind gekennzeichnet. (#50)
- BPM und Tonart als Spalten im Dateibrowser und als Regeln und Reihenfolge für Smart Playlists: 8A, Am und 1m sind dort
  dasselbe, und die Reihenfolge geht einmal ums Rad. (#31, #50)

### Geändert
- Der erste Scan nach dem Update liest alle Tags einmal, um BPM und Tonart zu kennen. (#31, #50)

## [0.6.4] - 2026-12-26

### Neu
- *Hilfe* oben auf jeder Seite öffnet das passende Kapitel der Anleitung, neben der Seite und auch ohne Internet. Die Anleitung
  hat neue Kapitel über Einstellungen, Anmeldung, Backup und die Datenbank. (#30, #51)
- *Einstellungen → Tdarr* führt Schritt für Schritt durch die Einrichtung: mit deinen eigenen Ordnern in der Anleitung, dem
  Plugin und allen Befehlen zum Kopieren, einer Prüfung der Bibliotheken in Tdarr, einem ersten Versuch und Hilfe, wenn etwas
  nicht klappt. (#30)
- *Einstellungen → Datenbank* zeigt, was wie viel Platz braucht. Einmal am Tag verschwinden Vorschauen, die 30 Tage lang niemand
  angewendet hat, und veraltete Antworten aus dem Internet, und der Platz wird frei. (#51)
- Daten zum Zurücknehmen bleiben für immer, außer du wählst ein Alter oder eine Größe. Dann zeigt groovelint vorher, was
  wegfällt, macht zuerst ein Backup und entfernt ohne Backup nichts, behält in jedem Fall die letzten 7 Tage und lässt die
  Einträge in der Liste. (#51)

### Behoben
- Die Programme für macOS von 0.6.2 und 0.6.3 fehlen, weil ein Test den temporären Ordner dort nicht kannte. (#29)

## [0.6.3] - 2026-12-26

### Neu
- *Einstellungen → Tdarr*: Tdarr kann nach beschädigten Dateien suchen, die dann unter *Probleme* stehen, und WAV, AIFF, APE und
  WavPack in FLAC umwandeln. groovelint behält jedes Original, bis es den Klang verglichen hat, bei WAV und AIFF Sample für
  Sample, stellt verlorene Tags und Cover wieder her und führt Playlists und Cue-Sheets zu den neuen Dateien. Stimmt etwas
  nicht, kommt das Original zurück, oder du entscheidest. Beides ist freiwillig. (#30)
- Ein Plugin für Tdarr, das verlustfrei umwandelt, in [docs/tdarr](docs/tdarr). (#30)

## [0.6.2] - 2026-12-26

### Neu
- *Einstellungen → Andere Programme*: Hat groovelint Dateien geändert, verschoben oder wiederhergestellt, sehen Plex, Jellyfin,
  Emby, Navidrome (und andere mit der API von Subsonic), Lidarr, Music Assistant, Kodi, Lyrion Music Server und MPD nach
  Änderungen, oder ein Webhook bekommt die Liste. Viele Änderungen führen zu einem Scan, und wo das Programm es kann, werden nur
  geänderte Ordner angesehen. (#29)
- Lidarr und andere können groovelint an einer Adresse mit eigenem Schlüssel um einen Scan bitten. (#29)
- Ordner, in denen nichts verschoben wird, für Musik, die Lidarr verwaltet. groovelint fragt Lidarr, welche das sind. (#29)

## [0.6.1] - 2026-12-26

### Neu
- *Einstellungen → Benachrichtigungen*: Nachrichten über deinen eigenen Apprise-Server (Telegram, Signal, ntfy, E-Mail und viele
  mehr) oder als JSON an einen Webhook, zum Beispiel von Home Assistant. Sie sagen, welche neuen Dateien ohne Nachfrage
  einsortiert wurden, welche in einem Eingang unklar sind und warum, und wann ein Scan, eine automatische Änderung, ein Export
  oder ein Backup nicht geklappt hat. Jedes Ziel wählt seine Ereignisse, und was innerhalb weniger Minuten passiert, wird eine
  Nachricht. (#28)

### Behoben
- Die Seite für Backups sagt jetzt, dass die Einstellungen in einem Backup Schlüssel von Diensten enthalten. (#28)

## [0.6.0] - 2026-12-26

### Neu
- *Eingang*: Neue Musik, die du in einen Ordner legst, bekommt ihre Tags und kommt ohne Handgriff an ihren Platz. Jeder Eingang
  hat sein eigenes Muster für Dateinamen, Genre, Genre-Zuordnung, Aktionsgruppe und Vorlage für Plätze und kann Tags von
  MusicBrainz übernehmen, wo es keinen Zweifel gibt. Unklare Dateien bleiben oder kommen in einen eigenen Ordner und werden
  einsortiert, sobald ihre Tags es zulassen. Eine Vorschau zeigt, was die Regeln tun würden, und jeder Lauf lässt sich
  zurücknehmen. (#27)
- Neue, geänderte und gelöschte Dateien fallen innerhalb von Sekunden auf statt erst beim Scan alle 6 Stunden. Auf
  Netzlaufwerken, die Änderungen nicht melden, wird alle 5 Minuten in den Eingängen nachgesehen (`GROOVELINT_INBOX_SECONDS`).
  Beides lässt sich unter *Einstellungen → Funktionen → Eingang* abschalten. (#27)

## [0.5.6] - 2026-12-26

### Neu
- Die Web-UI spricht Deutsch. Sie richtet sich nach der Sprache des Browsers, umschalten kannst du im Menü unter
  *Einstellungen*. Andere Sprachen und eigene Wörter kommen aus Dateien neben der Konfiguration, ohne etwas zu kompilieren,
  siehe [Übersetzen](docs/TRANSLATING.de.md). (#60)
- Hell und Dunkel lassen sich wählen und folgen nicht mehr nur dem System. (#61)
- *Aktivität* zeigt, was im Hintergrund läuft, was wartet, was als Nächstes kommt und was fertig ist, mit Knöpfen, um Aufgaben
  anzuhalten oder aus der Warteschlange zu nehmen. Das Menü zeigt, wie viele es sind. (#63)
- Die Dokumentation hat eine Webseite mit Suche, auf Englisch und Deutsch:
  [gbomacfly.github.io/groovelint](https://gbomacfly.github.io/groovelint/de/). *Hilfe* führt dorthin. (#62)

### Geändert
- Das Menü hat Gruppen: *Sammlung*, *Aufräumen* und *Einstellungen*. (#59)
- rclone 1.76.1 im größeren Image und neuere Versionen von sha2, base64 und mimalloc. (#46)

### Behoben
- Auf dem Handy konnten die Knöpfe neben einem Problem die Seite breiter machen als den Bildschirm. (#46)

## [0.5.5] - 2026-12-26

Nach einer Durchsicht des ganzen Programms: Sicherheit, Fehler, Geschwindigkeit und Dokumentation.

### Sicherheit
- Ohne Passwort antwortet groovelint jetzt nur noch auf Adressen, Namen ohne Punkt und Namen von Heimnetzen wie `nas.local`.
  Vorher konnte eine Webseite ihrem eigenen Namen die Adresse deines Servers geben und über deinen Browser Dateien ändern
  (DNS-Rebinding). **Öffnest du groovelint unter einem eigenen Namen wie `music.example.org`, setz ein Passwort oder
  `GROOVELINT_HOSTS`.** Mit Passwort ändert sich nichts. (#6)
- Viele falsche Passwörter auf einmal können nicht mehr alle Seiten warten lassen. (#6)
- Enthält die Konfigurationsdatei Schlüssel für AcoustID, darf nur ihr Besitzer sie lesen. (#25)

### Neu
- Das Menü zeigt, wo du bist, und die README hat Bilder, alle Befehle und alle Umgebungsvariablen. Die Anleitung hat neue Kapitel
  darüber, was ins Internet geht, und über Reverse Proxys. (#37)

### Geändert
- Seiten werden auf dem Weg zum Browser gepackt, lange Listen auf etwa ein Zehntel. Das hilft auf dem Handy und über ein
  VPN. (#46)

### Behoben
- Seiten mit einer laufenden Suche luden alle fünf Sekunden neu und verwarfen, was du ausgewählt hattest. (#25)
- *Am Klang erkennen* bot immer wieder an, Dateien anzuhören, die zu kurz sind oder sich nicht lesen lassen. (#25)
- Länder nachschlagen und Auffrischen ließen sich nach einem internen Fehler nicht noch einmal starten. (#46)
- Der Vergleich aller Alben wurde mit jedem Album langsamer, weil er jedes Mal alle Ergebnisse las. (#46)
- Ein unvollständiges Album kann nicht mehr 100 % erreichen. (#24)

## [0.5.4] - 2026-12-26

### Neu
- Matching kann Namen in deiner Schrift oder Sprache schreiben, zum Beispiel „Kino“ statt „Кино“. Künstler bekommen den Namen,
  den MusicBrainz für deine Sprache kennt, Titel den einer Ausgabe in Umschrift, wenn es eine gibt. Ohne diese Wahl bleibt alles
  wie auf der Veröffentlichung. (#26)

### Geändert
- Matching erkennt Alben auch dann, wenn deine Tags die Namen in einer anderen Schrift haben als MusicBrainz oder einen anderen
  bekannten Namen des Künstlers. (#26)

## [0.5.3] - 2026-12-25

### Neu
- *Am Klang erkennen* findet mit einem Fingerabdruck und AcoustID heraus, was eine Datei ohne brauchbare Tags ist. Du findest es
  im Dateibrowser und auf der Seite jedes Ordners. Du wählst für jede Datei den richtigen Treffer, Titel und Künstler werden nach
  einer Vorschau eingetragen. (#25)
- Auch Matching nutzt den Klang: Alben ganz ohne Tags lassen sich erkennen, und es ist klar, welche Datei welcher Titel ist. Beim
  Vergleich aller Alben kann es hinhören, wo die Tags nicht reichen. (#25)
- Es ist aus, bis du in den Einstellungen zwei kostenlose Schlüssel von AcoustID einträgst. Gesendet werden nur Fingerabdrücke
  und Längen, nie die Musik selbst, Namen oder Tags. (#25)

## [0.5.2] - 2026-12-25

### Neu
- Matching erkennt unvollständige Alben, auch wenn nur 3 von 12 Titeln da sind. An den Nummern in den Tags sieht es, dass etwas
  fehlt, und hält deshalb keine Single oder EP mit demselben Namen für das Album. (#24)
- Solche Alben gelten nur als sicher, wenn jede Datei in Titel, Länge und Position passt. Die Vorschau für alle Alben enthält
  sie, das lässt sich dort abschalten. (#24)

### Geändert
- Ein Album, dessen Tags eine andere Zahl von Titeln nennen als die Veröffentlichung, wird nicht mehr übernommen, ohne dass es
  sich jemand ansieht. (#24)
- Ist offen, welche Ausgabe es ist, kommen Zusätze wie „(Deluxe Edition)“ nicht in den Albumtitel. (#24)

### Behoben
- Titel, die sich nur in einer Zahl unterscheiden, etwa „Part 1“ und „Part 2“, galten beim Matching als fast gleich. (#24)

## [0.5.1] - 2026-12-25

### Neu
- *Matching* vergleicht ganze Alben mit MusicBrainz: Titel, Längen, Reihenfolge, Zahl der Titel, Künstler und Jahr. Jeder Treffer
  hat eine Wertung mit den Gründen dafür und dagegen, und eine Tabelle zeigt, welche Datei welcher Titel ist. (#23)
- *Nicht dieses Album* und *Nicht diese Ausgabe* werden gemerkt, auch nach dem Umbenennen der Dateien. (#23)
- Für jede Art von Tag wählst du, ob er von MusicBrainz kommt, nur Lücken füllt oder deiner bleibt. Wie immer gibt es zuerst eine
  Vorschau, und du kannst es zurücknehmen. (#23)
- Alle Alben lassen sich im Hintergrund vergleichen. Was kaum Zweifel lässt, wird eine Vorschau, der Rest steht in einer Liste,
  damit du entscheidest. Passen mehrere Ausgaben gleich gut, wird nichts geschrieben, worin sie sich unterscheiden. (#23)
- Wird nichts gefunden, korrigierst du Künstler und Titel für die Suche oder fügst eine Adresse von MusicBrainz ein. (#23)

### Behoben
- Nummern mit führenden Nullen wie „01“ wurden bei Formaten abgelehnt, die nur die Zahl speichern, etwa FLAC und M4A. (#23)
- Felder, die wie die Release-ID von MusicBrainz heißen, ließen sich nicht ändern. (#23)

## [0.5.0] - 2026-12-25

### Neu
- Cover online suchen beim Cover Art Archive, bei Deezer und iTunes, auf der Seite *Cover ändern*. Das beste ist vorausgewählt,
  wenn es kaum Zweifel gibt. Das geht auch für einzelne Titel. (#22)
- *Cover → Cover online suchen* sucht im Hintergrund für alle Alben ohne Cover, auf Wunsch auch für die mit einem kleinen. Es
  nimmt nur zweifelsfreie und macht daraus eine Vorschau. (#22)
- Jeder der drei Dienste hat seinen eigenen Schalter, und alle sind zuerst aus: Künstler und Titel werden dorthin
  gesendet. (#22)
- Infos über Künstler, Alben und Genres zeigen, von wann sie sind, und *Auffrischen* holt sie neu. In den Einstellungen gibt es
  *Jetzt alle auffrischen*, die Zahl der Tage bis zum Erneuern und ein Auffrischen im Hintergrund, das zuerst aus ist. (#49)

### Geändert
- Infos aus dem Internet bleiben gespeichert, bis es neuere gibt. Lassen sie sich nicht erneuern, siehst du die alten statt eines
  Fehlers. (#49)
- *Cover ändern* unter einer Datei, die zu keinem Album gehört, gilt nur diesem einen Titel. (#22)

## [0.4.10] - 2026-12-25

### Neu
- Alben und Mixe in einer einzigen Datei mit Cue-Sheet werden als ganze Alben erkannt: keine Klagen über einen fehlenden Titel
  oder eine fehlende Tracknummer, und *Sortieren* legt sie in den Ordner des Albums. (#21)
- Datei und Cue-Sheet bleiben beim Sortieren, Exportieren und Zurücknehmen zusammen, und das Cue-Sheet bekommt den neuen Namen
  der Datei. (#21)
- Die Titel eines Cue-Sheets stehen beim Album und im Dateibrowser. Der Player kann jeden davon starten, und seine Knöpfe für den
  vorigen und nächsten Titel gehen sie durch. (#21)
- Neue Regel `cue-wrong` mit Korrektur: Das Cue-Sheet nennt zum Beispiel noch die WAV-Datei, aus der die FLAC-Datei entstanden
  ist. (#21)
- Fehlendes Album, Künstler, Genre und Datum lassen sich aus dem Cue-Sheet ergänzen. (#21)

### Geändert
- Nimmst du das Verschieben einer einzelnen Datei zurück, kommen auch Songtext und Cue-Sheet zurück. (#21)

## [0.4.9] - 2026-12-25

### Neu
- *Neue Dateien einsortieren*: Nach jedem Scan kommen neue Dateien nach den Vorlagen an ihren Platz, zusammen mit Covern und
  Songtexten, sobald sie vollständig sind. Ein später Titel kommt zu seinem Album. Dateien ohne die nötigen Tags warten, und
  *Sortieren* sagt, warum. Zuerst aus. (#16)
- Gehören Dateien nach einer Änderung ihrer Tags woandershin, zeigt ein Knopf auf der Seite der Änderung, wohin. *Dateien
  verschieben, wenn sich ihre Tags ändern* erledigt das ohne Nachfrage. Zuerst aus. (#16)

### Geändert
- Einen einzelnen Ordner zu sortieren geht auch, wenn der Rest eines Albums schon am richtigen Platz liegt. (#16)

### Behoben
- In der Anleitung stand, dass XSPF-Playlists die neuen Pfade nicht bekommen. Seit 0.4.6 bekommen sie sie. (#17)

## [0.4.8] - 2026-12-25

### Neu
- Exporte für DJ-Software: Eine Kopie behält Platz und Namen für immer, auch wenn du die Bibliothek sortierst oder umbenennst,
  damit Traktor seine Dateien nicht verliert. Im Preset *DJ-Software* ist das an, bei vorhandenen Exporten schaltest du es unter
  *Bearbeiten* ein. (#20)
- Hat ein anderes Programm etwas in eine Kopie geschrieben, etwa Cue-Punkte, kommen nur die Tags hinein, die sich in der
  Bibliothek geändert haben. BPM, Tonart und Kommentar der Kopie bleiben. (#20)
- Die Vorschau zeigt, wie viel Platz nötig und frei ist und welche Kopien nicht mehr zum Export gehören. (#20)
- `groovelint export` startet Exporte auf der Befehlszeile, zum Beispiel aus einem Cronjob oder auf einem Mac, mit `--dry-run`
  als Vorschau. (#20)

### Geändert
- Ein Export beginnt nicht, wenn auf dem Ziel zu wenig Platz ist. (#20)
- Die Liste der Kopien auf dem Ziel wird seltener gespeichert, das ist auf USB-Sticks schneller. (#20)
- Die Datenbank kann verschobene Dateien erkennen. Ältere Versionen können sie danach nicht öffnen, ein Backup von vorher lässt
  sich wiederherstellen. (#20)

## [0.4.7] - 2026-12-25

### Neu
- *Smart Playlists*, bisher automatische Playlists genannt: eine eigene Seite, die beim Ändern der Regeln zeigt, was passt, mit
  Player. (#53)
- Mehr Regeln: Tage in der Bibliothek und mehrere Werte wie `Techno; House` in einer Regel. (#53)
- Zufällige Reihenfolge, jeden Tag neu. Grenzen für Minuten, MB und Titel pro Künstler. (#53)
- Smart Playlists direkt als M3U8, M3U, PLS, XSPF, CSV, JSON oder Webseite exportieren oder ihre Dateien auf ein anderes Laufwerk
  kopieren. Das geht auch, wenn groovelint deinen Musikordner nicht ändern darf. (#53)
- Seiten von Künstlern, Alben und Genres führen zu einer Smart Playlist dafür. (#53)
- Der Dateibrowser kann zeigen, wann eine Datei dazukam, und danach sortieren. (#53)

### Geändert
- Die Datenbank merkt sich, wann eine Datei dazukam. Bei Dateien, die schon da sind, nimmt sie die Zeit der Datei. Ältere
  Versionen können die Datenbank danach nicht öffnen, ein Backup von vorher lässt sich wiederherstellen. (#53)
- Smart Playlists brauchen keine Datei im Musikordner mehr. (#53)

## [0.4.6] - 2026-12-24

### Neu
- Dateien im Browser anhören: im Dateibrowser, in der Bibliothek, in Playlists und neben Problemen. Der Player bleibt unten,
  während du arbeitest, mit Knöpfen für 10 Sekunden zurück und 10 und 30 Sekunden vor. Tasten: `P`, `.` und `,`. (#52)
- *Playlists*: zeigt alle Dateien in M3U, M3U8, PLS und XSPF und was darin fehlt. Reihenfolge ändern, Einträge entfernen, in einem
  anderen Format speichern. Neue Playlists und weitere Dateien kommen aus dem Dateibrowser. (#17)
- Repariert Playlists: findet verschobene und umbenannte Dateien, auch in Listen von anderen Rechnern. (#17)
- Automatische Playlists, die sich nach Regeln selbst füllen, nach jedem Scan und jeder Änderung. (#17)
- *Export*: Listen von Titeln oder Alben als CSV, Webseite, JSON oder M3U8, für alles oder nach Playlist, Genre, Künstler, Album,
  Jahr, Ordner oder Suche. (#18)
- *Export*: Kopien von Dateien für DJ-Software, USB-Sticks und Autoradios, mit eigenen Ordnern und Namen, kleineren Covern, einer
  anderen ID3-Version und Playlists. Neu kopiert wird nur, was sich geändert hat. (#19)
- Anhören, Playlists und Export lassen sich abschalten wie alle anderen Funktionen. (#17, #18, #19)

### Geändert
- Beim Sortieren bekommen auch XSPF-Playlists die neuen Pfade. (#17)

## [0.4.5] - 2026-12-24

Diese Version ändert die Datenbank: Eine ältere kann sie danach nicht mehr öffnen. Mach vor dem Update ein Backup, wenn du
vielleicht zurückwillst. Der erste Scan liest alle Dateien neu.

### Neu
- *ID3-Version*: wandelt Tags zwischen ID3v2.3 und ID3v2.4 um, für einzelne Dateien, viele auf einmal und in Aktionsgruppen, mit
  Vorschau und Undo. Liest und wandelt auch ID3v2.2 um. Cover, Cue-Punkte und Beatgrids bleiben, wie sie sind. (#41)
- *Weitere Felder* im Dateibrowser: beliebige Felder ändern, hinzufügen und entfernen, etwa `ENERGY`, `ISRC` oder `COPYRIGHT`.
  Alle Werkzeuge und Aktionsgruppen können sie nutzen, dort als `other:ENERGY`. (#10)
- Mehrere Künstler, Albumkünstler, Komponisten und Remixer pro Datei, durch Semikolon getrennt wie Genres. Auch mehrere Werte in
  M4A-Dateien. (#10)
- Dateien in WAV, AIFF, AAC, APE, Musepack und WavPack lassen sich ändern, Cover eingeschlossen. Die kurzen Texte von WAV- und
  AIFF-Dateien ziehen mit, wo sie dasselbe sagten. (#12)
- DSF- und DFF-Dateien werden gescannt und lassen sich ändern. (#12)
- MP3-Dateien, die nur einen APE-Tag haben, lassen sich ändern. Der neue ID3v2-Tag übernimmt seinen Inhalt. (#12)

### Geändert
- Hat eine Datei weder den üblichen Tag noch ID3v2, zählt ein APE-Tag jetzt vor dem kürzeren ID3v1. (#12)
- ID3v2-Tags mit Unsynchronisation lassen sich ändern. (#41)

### Behoben
- Werkzeuge für Künstler lehnten Dateien mit mehreren Künstlern ab, weil sie nur den ersten kannten. (#10)
- Cover in APE-Tags wurden nicht gefunden. (#12)

## [0.4.4] - 2026-12-24

### Neu
- *Bibliothek* zeigt die Flagge des Landes, aus dem ein Künstler kommt. Ein Klick darauf listet alle Künstler und Alben von dort
  auf. (#49)
- *Bibliothek → Länder* listet alle Länder auf. Woher Künstler kommen, ist bekannt, sobald ihre Seite einmal geöffnet wurde. Ein
  Knopf schlägt alle übrigen im Hintergrund nach. (#49)

### Geändert
- Die Homepage ist der erste Link eines Künstlers. (#49)
- In der Liste der Künstler stehen auch die, die nur auf Compilations vorkommen. (#49)
- *Einschalten* nimmt für die Texte die Sprache des Browsers. (#49)

### Behoben
- Bei Künstlern ohne Artikel auf Englisch oder in der gewählten Sprache fehlte der Text. Jetzt nimmt groovelint einen in einer
  anderen Sprache und sagt, in welcher. (#49)
- Bilder aus Wikipedia fehlten, weil sie inzwischen von einem anderen Server kommen. (#49)
- Antwortet Wikipedia nicht, sagt die Seite das und fragt am nächsten Tag noch einmal. (#49)

## [0.4.3] - 2026-12-24

### Neu
- *Bibliothek*: eine Seite für jeden Künstler, jedes Album und jedes Genre mit dem, was du davon hast: Alben mit Covern, Titel,
  Genres, Jahre und Probleme, mit Links zum Dateibrowser. (#49)
- Wenn du es einschaltest, zeigen diese Seiten auch, was MusicBrainz und Wikipedia wissen: einen kurzen Text und ein Bild, Daten,
  Herkunft, Mitglieder, Label, Titelliste, Links und die Diskografie, mit den Alben, die du nicht hast, in Grau. Haben mehrere
  Künstler denselben Namen, vergleicht groovelint ihre Alben mit deinen oder fragt. Deine Wahl wird gemerkt. (#49)
- Einstellungen für die Sprache der Texte und für einen eigenen Spiegel von MusicBrainz. (#49)

## [0.4.2] - 2026-12-24

### Neu
- Die Genre-Zuordnung lässt sich in der Web-UI bearbeiten: *Genres*, *Zuordnung bearbeiten*. Einträge hinzufügen, ändern und
  entfernen, alles als Text bearbeiten oder groovelint ähnliche Schreibweisen eintragen lassen. Das geht auch für Genres, die
  noch nicht in deinen Dateien sind, mit einer Vorschau für die, die es sind. (#47)
- Der Dateibrowser zeigt Cover: kleine für Dateien, Ordner und Alben, ein großes für die ausgewählte Datei mit einem Link zum
  Ändern. Ohne eingebettetes Bild ist es das Cover des Ordners. Die kleinen lassen sich unter *Spalten* ausblenden. (#48)

## [0.4.1] - 2026-12-23

### Neu
- „Beheben“ für mehr Probleme, für ein Album oder überall auf einmal, mit Vorschau und Undo. Es nimmt nur, was das Album oder die
  Dateinamen sicher sagen (#11):
  - fehlende Tags: Albumkünstler, Album, Datum und Genre aus den anderen Titeln, dazu Titel, Künstler und Tracknummer aus dem
    Dateinamen
  - verschiedene Schreibweisen von Albumtitel und Albumkünstler: die häufigste für alle
  - fehlende CD-Nummern und doppelte Tracknummern
  - Genres, die du schon einmal zusammengeführt hast
- Neue Regel `tag-case` für Alben mit Titeln in GROSSBUCHSTABEN oder ganz in Kleinbuchstaben. Aus, bis du sie in den Einstellungen
  einschaltest. (#11)

### Geändert
- Fehlt der Tag, nimmt das Sortieren die CD-Nummer aus Ordnern wie `CD 2`. (#14)
- „Beheben“ achtet auf Ausnahmen und abgeschaltete Regeln. (#11)

## [0.4.0] - 2026-12-23

### Neu
- *Sortieren* verschiebt Dateien in Ordner, die aus ihren Tags entstehen, mit je einer Vorlage für Alben, Alben mit mehreren CDs,
  Compilations und einzelne Titel, mit Vorschau und Undo. Ein Album zieht ganz um oder gar nicht, nichts wird überschrieben, und
  bei Dateien, die bleiben müssen, steht der Grund. (#14)
- Cover, Songtexte, Booklets und Cue-Sheets kommen mit, leere Ordner werden entfernt. Playlists in M3U, M3U8 und PLS und
  Cue-Sheets im Musikordner bekommen die neuen Pfade. (#14)
- Vorlagen für den Anfang: Genre zuerst, Künstler zuerst (Jellyfin, Navidrome, Kodi), Plex und Lidarr. (#15)
- Neue Regel `path-wrong` für Dateien, die nicht dort liegen, wo die Vorlagen sie hinlegen, mit einem Knopf, der nur dieses Album
  sortiert. Aus, bis du sie unter *Sortieren* einschaltest. (#16)
- Ausnahmen für einen Ordner ziehen mit, wenn seine Musik umzieht. (#14)

### Geändert
- Das Zurücknehmen findet Dateien, die seitdem verschoben wurden. (#14)
- Die Liste der Änderungen ist auf dem Handy besser lesbar.
- Die Datenbank bekommt eine neue Version. Nach dem Update können ältere Versionen von groovelint sie nicht mehr öffnen.

## [0.3.11] - 2026-12-23

### Neu
- *Änderungen* hat Seiten. Bisher ließen sich dort nur die letzten 200 ansehen und zurücknehmen. (#46)

### Geändert
- Die Datenbank bekommt eine neue Version. Nach dem Update können ältere Versionen von groovelint sie nicht mehr öffnen.

### Behoben
- Ein einziger Dateiname, der kein gültiges UTF-8 ist, machte die Suche im Dateibrowser kaputt. (#42)
- Suchen und Ersetzen, Nummerieren und andere Aktionen wurden bei Dateien mit mehreren Künstlern abgelehnt oder wenn die Gesamtzahl
  der Titel unter zwei Namen stand. (#43)
- FLAC-, Opus- und Ogg-Dateien: Zurücknehmen stellt jetzt genau die alten Einträge wieder her, auch einen zweiten Namen für
  dasselbe Feld wie `YEAR` oder `TOTALTRACKS`. Eine Änderung des Titels teilt eine Tracknummer wie `03/12` nicht mehr in zwei
  Einträge. (#44)
- Der Knopf „Beheben“ eines Albums änderte auch die Alben in seinen Unterordnern, und bei losen Titeln direkt im Musikordner die
  ganze Bibliothek. Bei Ordnern mit einem Leerzeichen am Ende tat er nichts. (#45)
- MP3-Dateien: Wegen des Jahres `0000` in ID3v1 schlugen Änderungen fehl, wenn ID3v1 abgeglichen wird, und die Gesamtzahl der Titel
  ließ sich nicht setzen, wenn die Tracknummer mit einem Nullbyte endet. (#46)
- „Das letzte Backup ist fehlgeschlagen“ blieb für immer stehen, auch wenn das kaputte Ziel entfernt war. (#46)
- Abgebrochene Backups ließen eine Kopie der Datenbank zurück. (#46)
- Dateibrowser: Eine langsame Antwort konnte eine neuere ersetzen oder getippte Buchstaben verschlucken. (#46)

## [0.3.10] - 2026-12-23

### Neu
- Ein Assistent beim ersten Start: Musik, Dateien ändern, Funktionen, Regeln, Backup und Anmeldung. Er lässt sich unter
  *Einstellungen → Einrichtung* wieder öffnen, bei jedem Schritt. (#13)
- Funktionen lassen sich einzeln abschalten: Dateibrowser, Genres, Dateinamen, Cover, Korrekturen mit einem Klick, Aktionen und
  Backup. Was aus ist, verschwindet aus dem Menü und geht auch nicht über seine Adresse. (#13)

## [0.3.9] - 2026-12-23

### Behoben
- Dateinamen, Cover, Backup und Anmeldung blieben auf breiten Monitoren schmal. Jetzt nutzen alle Seiten den Platz, und ab etwa
  2200 Pixeln sind Text und Knöpfe etwas größer. (#38)

## [0.3.8] - 2026-12-23

### Neu
- ID3v1 und ID3v2 abgleichen: v2 nach v1, v1 nach v2, in beide Richtungen oder ID3v1 entfernen. Bei jeder Änderung oder von
  Hand. (#7)
- Suchen und Ersetzen in Tags, auch mit regulären Ausdrücken, Groß- und Kleinschreibung, Aufräumen, ein Feld aus anderen
  zusammensetzen. (#8)
- Aktionsgruppen: mehrere Schritte unter einem Namen, mit einer Vorschau und einem Undo. (#9)
- Korrekturen mit einem Klick für überflüssige Leerzeichen und HTML-Codes. (#11)
- Anleitung auf Englisch und Deutsch, im Menü als „Hilfe“ verlinkt. (#37)
- Das Log zeigt beim Start: Version, Datenbank mit Größe, Musikordner, Scan-Intervall, Backup und Anmeldung. (#39)

### Geändert
- Auf breiten Monitoren nutzen Listen, Einstellungen und Aktionen den Platz. (#38)
- `compose.yaml` heißt jetzt `docker-compose.yaml`. An einer vorhandenen Installation musst du nichts ändern. Lass aber nicht beide
  Dateien in einem Ordner, Docker nimmt lieber `compose.yaml`.
- Die Datenbank bekommt eine neue Version. Nach dem Update können ältere Versionen von groovelint sie nicht mehr öffnen.

### Behoben
- MP3-Dateien mit einem Kommentar eines anderen Programms, etwa `iTunNORM` von iTunes, wurden abgelehnt, wenn ihr Kommentar
  geändert wurde. Solche Kommentare stehen jetzt unter „Andere Daten“. (#40)
- Das Jahr 0000 und leere Tags zählen als fehlend. (#40)

## [0.3.7] - 2026-12-23

### Neu
- Backup der Datenbank mit der ganzen Geschichte zum Zurücknehmen, alten Covern, Ausnahmen und Einstellungen: jede Nacht, nach dem
  Schreiben geprüft, aufbewahrt nach Tagen, Wochen und Monaten. Im Container beginnt es, sobald ein Ordner als `/backup`
  eingebunden ist. (#5)
- Externe Ziele mit rclone: SFTP und S3 über die Web-UI, dazu alles andere, was rclone kann. Braucht das neue Image mit `-rclone`
  am Ende des Tags.
- Die Befehle `groovelint backup` und `groovelint restore`.
- Freiwillige Anmeldung mit einem Passwort, gesetzt in der Web-UI oder von außen. (#6)

### Geändert
- `compose.yaml` bindet `./backup` ein und setzt die Zeitzone.

## [0.3.6] - 2026-12-23

### Neu
- Dateibrowser: links Ordner, Genres, Künstler, Alben und Jahre, in der Mitte Dateien, rechts Tags. Auswählen mit Umschalt und
  Strg oder ⌘ oder nur mit der Tastatur. (#4)
- Tags einer oder vieler Dateien bearbeiten, mit Vorschlägen aus dem Rest der Bibliothek. Gespeichertes lässt sich sofort
  zurücknehmen.
- Neue Felder: Datum, CD, Gesamtzahlen, Komponist, Remixer, Label, Gruppierung, BPM, Tonart, Kommentar.
- Titel nummerieren, ein Feld in ein anderes kopieren, Tags aus dem Dateinamen für ausgewählte Dateien.
- Dateien, deren Namen nicht passen, lassen sich anklicken und bearbeiten.
- SECURITY.md: wie du Probleme meldest und worauf du beim Betrieb achten solltest.

## [0.3.5] - 2026-12-23

### Neu
- Cover: Nimm eins aus dem Album, aus einem anderen Album oder lad es hoch, und nutz es für die Cover-Datei und beliebige Titel. Mit
  Vorschau, kleinen Bildern und Undo. (#3)
- Für die ganze Bibliothek oder einen Ordner: Cover-Dateien in Titel ohne Bild einbetten und eingebettete Cover als Dateien
  speichern.
- Bilder in Tags werden verkleinert, wenn sie größer sind als die gewählte Größe, und WebP wird dort zu JPEG. Cover-Dateien behalten
  das Original.

### Geändert
- Die Datenbank bekommt eine neue Version. Nach dem Update können ältere Versionen von groovelint sie nicht mehr öffnen.

### Behoben
- FLAC-Dateien mit einem beschädigten Bild werden abgelehnt. Vorher hätte jede Änderung es verworfen.

## [0.3.4] - 2026-12-23

### Neu
- Dateinamen, die nicht passen, werden aufgelistet, auf der Seite „Dateinamen“ und statt einer Vorschau.
- Das Muster `<artist>/<title>`, für Ordner, die nach dem Künstler heißen.

## [0.3.3] - 2026-12-23

### Behoben
- Während Dateien geändert werden, zeigt die Seite den Fortschritt oder dass sie auf einen Scan wartet. Vorher sah es aus, als
  passiere nichts.
- Keine neue Vorschau, solange noch Dateien geändert werden: Sie enthielt nur die, die noch nicht fertig waren.
- Nach einem Datenbankfehler lässt sich die Datei, die gerade dran war, ohne Neustart ändern oder zurücknehmen.
- Nach einem Update benutzt der Browser nicht mehr bis zu eine Stunde lang das alte Skript und Aussehen.

## [0.3.2] - 2026-12-23

### Neu
- Die Web-UI zeigt die Version, mit einem Link zu den Hinweisen dazu.

### Behoben
- Auf dem Handy läuft das Menü nicht mehr über den Bildschirmrand hinaus.

## [0.3.1] - 2026-12-23

### Neu
- Tags aus Dateinamen: Künstler, Titel, Tracknummer, Album, Albumkünstler und Genre, mit automatischer Erkennung, fertigen Mustern
  oder deinem eigenen wie `<genre>/<artist>/<title> [<skip>]`. Füllt normalerweise nur Lücken, mit Vorschau und Undo. (#2)
- MP3-Dateien ohne Tag bekommen einen. Gibt es nur einen alten ID3v1-Tag, wird sein Inhalt übernommen.
- Genres: ein Genre für Titel ohne eins und Zusammenführen nur in einem Ordner.

### Geändert
- Alte APE- und ID3v1-Tags ändern sich nur dort, wo sie denselben Wert haben wie der Haupttag.

## [0.3.0] - 2026-12-23

Die erste Version, die Dateien ändern kann. Das ist aus, bis du es in den Einstellungen erlaubst.

### Neu
- Genres zusammenführen: mehrere auswählen, das neue eintragen, die Vorschau ansehen, anwenden. Geht bei MP3, FLAC, M4A, Opus und
  Ogg Vorbis. Zusammengeführte Genres werden gemerkt und wieder angeboten, wenn sie mit neuen Dateien zurückkommen
  (`genre-merged`). (#1)
- Eine Seite mit allen Änderungen, Zurücknehmen für einzelne Dateien oder einen ganzen Lauf.
- Jede Datei wird neben dem Original neu geschrieben, mit ihm verglichen und ersetzt es erst dann in einem Schritt. Würde sich etwas
  anderes als das Genre ändern, bleibt das Original.
- In MP3-Dateien bleiben alle anderen Daten Byte für Byte gleich, zum Beispiel Cue-Punkte und Beatgrids von Traktor und Serato. Alte
  APE- und ID3v1-Tags bekommen das neue Genre ebenfalls.
- Titel mit mehreren Genres werden erkannt.

### Geändert
- Der erste Scan nach dem Update liest alle Dateien neu, wegen der Titel mit mehreren Genres.

## [0.2.0] - 2026-12-23

### Neu
- Web-UI (`groovelint serve`): Probleme nach Regel, Suche, Albumseiten mit Cover und allen Tags, Fortschritt des Scans, Einstellungen.
  Scannt beim Start und alle 6 Stunden.
- Docker-Image für amd64 und arm64: `ghcr.io/gbomacfly/groovelint`, mit `compose.yaml`.
- Konfigurationsdatei `groovelint.toml`: Regeln abschalten, Pflicht-Tags, Grenzen, erlaubte Genres und Ausnahmen nach Ordner,
  Künstler und Regel. Die Web-UI bearbeitet dieselbe Datei.
- Neue Prüfungen: `cover-small` (unter 300 Pixeln), `genre-unknown` (wenn du eine Liste von Genres festlegst), `filename-hidden`
  (unsichtbare Zeichen in Namen, zum Beispiel von einem Mac).
- `/api/report` liefert dasselbe JSON wie `check --json`.

### Geändert
- Unsichtbare Zeichen in Namen erscheinen als `<U+F022>`, statt zu verschwinden.
- Der erste Scan nach dem Update liest alle Dateien neu, wegen der Größe der Cover.

## [0.1.2] - 2026-12-22

Weniger Fehlalarme, nach einem ersten Lauf auf einer echten Sammlung mit vielen einzelnen Titeln.

### Geändert
- `track-missing` nur, wenn mindestens die Hälfte des Albums da ist: Einzelne Titel aus einer Compilation werden nicht mehr gemeldet.
- Fehlender Albumkünstler nur, wenn die Titel verschiedene Künstler haben, fehlende Tracknummer nur, wenn es mehr als einen Titel
  gibt.
- Einzelne Titel ohne gemeinsames Album werden als „lose Titel“ zusammengefasst und nicht wie ein Album geprüft.
- Fehlende Tags stehen in einer Zeile, und Dateinamen werden nur genannt, wo sie helfen.

### Neu
- `disc-missing`: Manche Titel eines Sets haben keine CD-Nummer. Ersetzt die irreführenden Lücken und Dopplungen, die daraus folgen.
- `check --json`: `files` pro Album und die Art `loose`.

## [0.1.1] - 2026-12-22

### Behoben
- Die statischen Programme für Linux scannten etwa fünfmal langsamer als normal gebaute, weil die Speicherverwaltung von musl
  parallele Threads ausbremst. Sie nutzen jetzt mimalloc.

## [0.1.0] - 2026-12-22

Die erste brauchbare Version: nur Befehlszeile, ausschließlich lesend.

### Neu
- `groovelint scan`: liest Tags parallel in eine SQLite-Datenbank, spätere Scans lesen nur neue und geänderte Dateien. Mehrere
  Musikordner gehen.
- `groovelint check`: findet unlesbare Dateien, fehlende oder widersprüchliche Tags, überflüssige Leerzeichen, HTML-Codes in Tags,
  fehlende und doppelte Titel und fehlende Cover. `--json` für Skripte, Exitcode 1, wenn es Probleme gibt.
- Alben werden nach Ordnern zusammengefasst, auch mit CD-Ordnern (`CD 01`) und Compilations.
- Ein leerer oder unlesbarer Musikordner (fehlendes Mount) leert nie die Datenbank.
- `groovelint libraries` und `groovelint forget`.
