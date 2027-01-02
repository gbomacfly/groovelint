# Anleitung

[English](GUIDE.md) · **Deutsch** · [Zurück zum README](../README.de.md)

Bequemer und mit Suche: [gbomacfly.github.io/groovelint/de](https://gbomacfly.github.io/groovelint/de/), immer zur
neuesten Version. Für eine andere wählst du auf GitHub deren Tag.

- [Erste Schritte](#erste-schritte)
- [Proxmox, Unraid und TrueNAS](#proxmox-unraid-und-truenas)
- [Home Assistant](#home-assistant)
- [Probleme finden und beheben](#probleme-finden-und-beheben)
- [Suche](#suche)
- [Bibliothek](#bibliothek)
- [Statistik](#statistik)
- [Dateibrowser](#dateibrowser)
- [Genres](#genres)
- [Tags aus Dateinamen](#tags-aus-dateinamen)
- [Matching](#matching)
- [Am Klang erkennen](#am-klang-erkennen)
- [Cover](#cover)
- [NFO-Dateien](#nfo-dateien)
- [BPM und Tonart](#bpm-und-tonart)
- [Duplikate](#duplikate)
- [Qualität](#qualität)
- [Dateien sortieren](#dateien-sortieren)
- [Playlists](#playlists)
- [Export](#export)
- [Aktionsgruppen](#aktionsgruppen)
- [Eingang](#eingang)
- [ID3v1 und ID3v2](#id3v1-und-id3v2)
- [Vorschau und Undo](#vorschau-und-undo)
- [Aktivität](#aktivität)
- [Benachrichtigungen](#benachrichtigungen)
- [Andere Programme](#andere-programme)
- [Prowlarr](#prowlarr)
- [Tdarr](#tdarr)
- [Einstellungen](#einstellungen)
- [Anmeldung](#anmeldung)
- [Anmeldung mit OpenID Connect](#anmeldung-mit-openid-connect)
- [API](#api)
- [MCP](#mcp)
- [Datenbank](#datenbank)
- [Sprache und Farben](#sprache-und-farben)
- [Backup und Umzug](#backup-und-umzug)
- [Was ins Internet geht](#was-ins-internet-geht)
- [Hinter einem Reverse Proxy](#hinter-einem-reverse-proxy)
- [Funktionen abschalten](#funktionen-abschalten)
- [Fragen und Probleme](#fragen-und-probleme)

## Erste Schritte

1. Installiere groovelint wie im [README](../README.de.md#installation) beschrieben und öffne
   `http://<host>:3230`. Es liest deine Musik sofort ein, oben steht der Fortschritt.
2. Der Assistent fragt, welche Ordner geändert werden dürfen, welche Funktionen und Regeln du willst,
   und nach Backup und Passwort. Du kannst ihn überspringen und unter *Einstellungen → Einrichtung* jederzeit
   wieder öffnen.
3. Sieh dir *Probleme* an. Am Anfang sind es oft viele. Regeln, die dir egal sind, schaltest du unter
   *Einstellungen* ab.
4. Damit groovelint Dateien ändern darf:
   - entferne in `docker-compose.yaml` das `:ro` beim Musikordner und starte mit
     `docker compose up -d` neu,
   - hak den Ordner unter *Einstellungen → Regeln und Dateien* an.
5. Probier es zuerst mit einem Album. Unter *Änderungen* lässt sich alles zurücknehmen.

Den Zustand beim Start zeigt auch das Log: `docker compose logs groovelint` nennt Version, Datenbank
samt Größe, Musikordner und ob dort geändert werden darf.

> [!TIP]
> Für Ordner, die Lidarr verwaltet, lass das Ändern aus. Sonst überschreiben sich beide Programme
> gegenseitig die Tags.

### Wenn die Musik einer anderen Gruppe gehört

groovelint lässt Besitzer und Gruppe einer Datei, wie sie sind. Das geht nur, wenn es selbst in dieser Gruppe ist. Oft klappt es
auch ohne, weil neue Dateien in manchen Ordnern deren Gruppe erben. In allen anderen scheitert das Ändern.

Die Nummern zeigt `stat -c '%u:%g' DATEI` auf dem Server. Steht dort zum Beispiel `1000:100`, trag die Gruppe `100` in der
`docker-compose.yaml` unter `user` ein und starte mit `docker compose up -d` neu:

```yaml
    user: "1000:1000"
    group_add: ["100"]
```

## Proxmox, Unraid und TrueNAS

Noch ist keiner der drei Wege auf einem echten Server ausprobiert, nur mit nachgestellten Umgebungen. Wenn etwas nicht
klappt, [sag bitte Bescheid](https://github.com/gbomacfly/groovelint/issues).

### Proxmox VE

Dieses Skript legt einen kleinen Debian-Container mit groovelint an, ohne Docker. Führ es in der Shell des Proxmox-Hosts aus:

```sh
bash -c "$(wget -qO- https://raw.githubusercontent.com/gbomacfly/groovelint/main/packaging/proxmox/create.sh)"
```

Es fragt nach dem Ordner mit deiner Musik auf dem Host und ob groovelint die Dateien ändern darf. Sonst ist der Ordner im
Container nur lesbar. Der Benutzer im Container bekommt die Nummern des Besitzers des Ordners, an den Rechten deiner Musik
muss sich also nichts ändern. Gehört der Ordner root, kann groovelint ihn nur lesen.

Am Ende zeigt das Skript die Adresse. Setz dort zuerst ein Passwort, unter *Einstellungen → Anmeldung*. Updates kommen im
Container mit `apt update && apt upgrade`.

Um die Fragen vorab zu beantworten, stell Variablen voran, zum Beispiel `YES=1 MUSIC=/tank/music WRITE=1`. Alle stehen
oben im [Skript](https://github.com/gbomacfly/groovelint/blob/main/packaging/proxmox/create.sh).

### Unraid

1. Die Vorlage ist noch nicht in den Community Applications, weil sie noch getestet wird. Der Befehl, der sie holt, steht in
   [diesem Pull Request](https://github.com/gbomacfly/unraid-templates/pull/1). Führ ihn in einem Terminal auf dem Server aus.
2. Öffne *Docker → Add Container* und wähle unter *Template* den Eintrag *groovelint*.
3. Prüfe den Ordner mit deiner Musik und klicke auf *Apply*.

groovelint läuft als `nobody:users` (99:100), wie die meisten Apps auf Unraid. Damit es Dateien ändern darf, stell den
Zugriff auf den Musikordner auf *Read/Write* und erlaube es in groovelint unter *Einstellungen → Regeln und Dateien*.

### TrueNAS

Ab Version 24.10 als eigene App:

1. Leg unter *Datasets* je ein Dataset für die Konfiguration und die Backups an. Der Benutzer `apps` (568) muss in beide
   schreiben und die Musik lesen können.
2. Öffne *Apps → Discover Apps*, dann das Menü mit den drei Punkten, und wähle *Install via YAML*.
3. Gib `groovelint` als Namen ein und füge das hier ein, mit deinen eigenen Pfaden:

   ```yaml
   services:
     groovelint:
       image: ghcr.io/gbomacfly/groovelint:latest
       user: "568:568"
       restart: unless-stopped
       ports:
         - "3230:3230"
       environment:
         TZ: Europe/Berlin
       volumes:
         - /mnt/tank/groovelint/config:/config
         - /mnt/tank/groovelint/backup:/backup
         - /mnt/tank/music:/music:ro
       read_only: true
       cap_drop: [ALL]
       security_opt: ["no-new-privileges:true"]
   ```

4. Wenn die App läuft, öffne `http://<Adresse des Servers>:3230`.

Damit groovelint Dateien ändern darf, entferne `:ro`, gib `apps` Schreibrechte auf die Musik und erlaube es in groovelint
unter *Einstellungen → Regeln und Dateien*.

### Portainer, Synology und andere

Alles, was eine Compose-Datei annimmt, kann die [von groovelint](https://github.com/gbomacfly/groovelint/blob/main/docker-compose.yaml) verwenden.
Ersetze `./config` und `./backup` durch vollständige Pfade, leg beide Ordner vorher an und trag bei `user` ihren
Besitzer ein.

## Home Assistant

Es gibt zwei Teile, und jeder geht auch ohne den anderen: Die App lässt groovelint in Home Assistant laufen, und die
Integration zeigt dort seine Zahlen.

### App

Für Home Assistant OS, mit der Musik auf demselben Gerät oder auf einem Netzlaufwerk. Apps hießen früher Add-ons.

1. Öffne *Einstellungen → Apps → App installieren*, wähle oben rechts im Menü *Repositories* und füge
   `https://github.com/gbomacfly/ha-apps` hinzu.
2. Installiere *groovelint*. Trag unter *Konfiguration* die Ordner mit deiner Musik ein, zum Beispiel `/media/musik`.
3. Starte die App und schalte *In Seitenleiste anzeigen* ein.

Deine Musik muss im Ordner `media` oder `share` von Home Assistant liegen. Ein Netzlaufwerk fügst du unter
*Einstellungen → System → Speicher* mit der Verwendung *Medien* hinzu. Heißt es dort `musik`, ist sein Ordner `/media/musik`.

Den Ordner änderst du später an derselben Stelle. Starte die App danach neu und erlaube groovelint unter *Einstellungen* auch für den
neuen Ordner, Dateien zu ändern.

- **Anmeldung:** In Home Assistant braucht groovelint kein Passwort, denn dort bist du schon angemeldet. Nur
  Administratoren sehen die App.
- **Port:** Der Port 3230 ist geschlossen. Öffne ihn unter *Konfiguration → Netzwerk*, wenn du groovelint ohne Home
  Assistant erreichen willst, etwa für [MCP](#mcp), und setz vorher ein [Passwort](#anmeldung).
- **Dateien ändern:** Erlaube es in groovelint unter *Einstellungen → Regeln und Dateien*.
- **Backup:** Die Backups von Home Assistant enthalten Datenbank und Einstellungen von groovelint, aber nicht deine Musik.

### Integration

[ha-groovelint](https://github.com/gbomacfly/ha-groovelint) zeigt Probleme, wartende Vorschauen, die Größe deiner Sammlung
und laufende Aufgaben als Entitäten und hat Knöpfe für Scans und Backups. Sie geht mit der App und mit groovelint auf jedem anderen Server.

### Ohne die Integration

Das zeigt die Anzahl der Probleme an und ergänzt eine Aktion, die einen Scan startet. Den Schlüssel trägst du in
`secrets.yaml` als `groovelint: "Bearer SCHLÜSSEL"` ein:

```yaml
rest:
  - resource: http://SERVER:3230/api/v1/summary
    headers:
      Authorization: !secret groovelint
    scan_interval: 600
    sensor:
      - name: Probleme in der Musiksammlung
        value_template: "{{ value_json.problems }}"
        state_class: measurement

rest_command:
  groovelint_scan:
    url: http://SERVER:3230/api/v1/scan
    method: post
    headers:
      Authorization: !secret groovelint
```

Für den Scan braucht der Schlüssel das Recht *Aufgaben starten*, für den Sensor reicht *Lesen*.

## Probleme finden und beheben

*Probleme* listet alle Alben, die gegen eine Regel verstoßen. Die Knöpfe oben zeigen nur eine Regel,
die Suche durchsucht Album, Künstler und Ordner. Ein Klick öffnet das Album mit allen Tracks.

Dort kannst du:

- viele Probleme mit einem Klick und Vorschau beheben, siehe unten,
- mit *Cover ändern* ein Cover wählen,
- die Liste mit einem Klick auf eine Spalte sortieren, ein zweiter Klick dreht sie um; *Sortierung löschen* führt zurück
  zur Reihenfolge des Albums,
- alle Dateien nach ihren Tags benennen, siehe [Umbenennen](#umbenennen),
- einen Load-Marker setzen, wenn [Traktor](#load-marker-für-traktor) die Dateien kennt,
- eine Regel für diesen Ordner oder Künstler ignorieren. Die Ausnahmen stehen unter *Einstellungen*.

Der Knopf *Beheben* erscheint, wo das Album selbst oder die Dateinamen sagen, was richtig ist:

| Problem | Was *Beheben* macht |
|---|---|
| Fehlende Tags | Album-Künstler, Album, Datum und Genre kommen von den anderen Tracks, Titel, Künstler und Tracknummer aus dem Dateinamen |
| Verschiedene Schreibweisen von Albumtitel oder Album-Künstler | die häufigste für alle |
| Fehlende Disc-Nummer | wenn nur eine Disc infrage kommt |
| Tracknummer doppelt | die Nummern aus den Dateinamen |
| Titel in GROSSBUCHSTABEN oder klein geschrieben | Jedes Wort Groß; die Regel ist aus, bis du sie in den Einstellungen einschaltest |
| Leerzeichen, HTML-Reste, früher zusammengeführte Genres | räumt auf |
| Versteckte Zeichen in Datei- oder Ordnernamen | benennt um: aus `:` wird `-`, verbotene und unsichtbare verschwinden. Ein Ordner zieht mit allem um, was darin ist, und Playlisten folgen |
| Genre nicht in deiner Liste | nimmt die Schreibweise der Liste, wenn nur die abweicht; sonst führt ein Knopf zu *Genres* |

Einen eigenen Knopf haben:

- **Unlesbare oder beschädigte Dateien:** *In den Papierkorb*, samt Cover und Songtext, wenn im Ordner sonst nichts bleibt.
  Vorher hört groovelint Dateien mit unlesbaren Tags an. Ist der Ton in Ordnung, bleiben sie. Der Papierkorb ist unter
  *Duplikate*.
- **Fehlendes oder kleines Cover:** *Cover suchen*.
- **Falscher Ort:** *Sortieren*, wenn du die Regel eingeschaltet hast.

Nummern aus Dateinamen gelten nur, wenn alle Namen der Disc verschiedene haben und zu den übrigen Tags
passen. Was übrig bleibt, musst du selbst ansehen: Bearbeite es im Dateibrowser.

Filterst du die Liste nach so einer Regel, korrigiert ein Knopf alle Alben auf einmal.

Alle sechs Stunden wird neu eingelesen, mit *Jetzt scannen* sofort. Gelesen werden nur neue und geänderte
Dateien, das geht schnell.

## Suche

Das Feld oben auf jeder Seite durchsucht alles auf einmal: Künstler, Alben, Titel, Genres und Playlists, aber auch
Seiten, Einstellungen, Regeln und die Kapitel dieser Anleitung.

- `/` oder Strg+K (⌘K am Mac) springt von überall in das Feld. Im Dateibrowser gehört `/` zu dessen eigener Suche.
- Mehrere Wörter grenzen ein, in beliebiger Reihenfolge: `avener lines` findet den Titel dieses Künstlers.
- Akzente, Umlautpunkte und Großschreibung sind egal: `bjork` findet *Björk*, und `strasse` findet *Straße*.
- Was mit deinen Wörtern beginnt, steht vorn. Von jeder Art siehst du die 12 besten und einen Link zu allen anderen.
- Titel kannst du gleich dort anhören, und sie führen in den Dateibrowser.

*Dateien* und *Bibliothek* haben für längere Listen eine eigene Suche.

## Bibliothek

*Bibliothek* listet Künstler, Alben und Genres. Jede Seite zeigt, was du davon hast: Alben mit Cover,
Tracks, Genres, Jahre und Ordner mit Problemen. *Im Dateibrowser zeigen* öffnet die Dateien.

**Ein ganzes Album ändern:** *Tags aller Tracks ändern* auf der Seite eines Albums zeigt Genre, Datum, Album und Album-Künstler.
Was du dort änderst, gilt für alle seine Tracks. Was du nicht anfasst, bleibt, auch wenn die Tracks sich darin
unterscheiden. *Speichern* schreibt sofort und bietet Undo an, *Vorschau* zeigt die Änderungen vorher. Alle anderen Tags
stehen im [Dateibrowser](#dateibrowser).

Mit *Einschalten* oder unter *Einstellungen → Infos aus dem Internet* zeigt die Seite auch, was
anderswo bekannt ist:

- **Künstler:** Kurztext und Bild aus Wikipedia, Jahre, Herkunft, Mitglieder, Links und die Diskografie.
  Alben, die dir fehlen, sind grau und führen zu MusicBrainz.
- **Album:** Datum, Label, Katalognummer und die Trackliste, fehlende Tracks grau.
- **Genre:** ein Kurztext.

Auf der Seite eines Ordners stehen die Angaben zum Album neben dem Cover: Datum, Label, Datenträger, Tracks, Dauer,
Qualität der Dateien und mehr. Sie kommen aus den Tags. Was dort fehlt, ergänzt MusicBrainz, wenn Infos aus dem Internet
eingeschaltet sind. Das ist gekennzeichnet, denn MusicBrainz meint vielleicht eine andere Ausgabe. Fehlende Titel stehen
mit Namen da. Ein Track gilt als vorhanden, wenn der Titel passt oder Nummer und Länge stimmen. Darunter führen Links zu
Wikipedia, MusicBrainz, Discogs und anderen. Ist die richtige Seite nicht bekannt, öffnet der Link dort eine Suche.

Die Flagge eines Künstlers führt zu allen Künstlern und Alben aus diesem Land. *Länder* listet alle
Länder. Das Land steht nicht in deinen Dateien, groovelint kennt es also nur für Künstler, deren Seite du
schon geöffnet hast. *Nachschlagen* fragt MusicBrainz nach allen übrigen, im Hintergrund und etwa einen
pro Sekunde.

**Künstler, die du noch nicht hast:** *Neue Künstler finden* sucht bei MusicBrainz nach dem Namen, auch in anderen
Schreibweisen. Ein Klick auf einen Treffer öffnet eine Seite wie bei deinen eigenen Künstlern, mit Text, Bild, Eckdaten, Links
und Diskografie. Dort sind alle Alben grau. Ist [Prowlarr](#prowlarr) eingerichtet, suchen und laden zwei Symbole daneben das
Album. Künstler, die du schon hast, sind gekennzeichnet und führen auf ihre eigene Seite. Findet die Suche der Bibliothek oder
die ganz oben einen Künstler nicht, führt ein Link mit denselben Worten dorthin.

Heißen mehrere Künstler gleich, nimmt groovelint den, dessen Alben du hast. Hilft das nicht, fragt es
einmal. Unter *Nicht das Richtige, oder veraltet?* kannst du die Adresse des richtigen einfügen oder neu
fragen lassen.

Gut zu wissen:

- Es ist zunächst aus, weil Namen an MusicBrainz und Wikipedia gehen. Gesendet werden nur die der Seiten,
  die du öffnest, was du unter *Neue Künstler finden* eintippst, oder alle Künstler, wenn du *Nachschlagen* benutzt; nie Dateien.
- MusicBrainz erlaubt eine Anfrage pro Sekunde. Der erste Besuch einer Seite dauert ein paar Sekunden,
  danach ist die Antwort in `groovelint.online.db` neben der Datenbank gespeichert. Diese Datei darfst du
  löschen.
- Unter den Infos steht, von wann sie sind, und *Auffrischen* holt sie neu. Nach 30 Tagen passiert das beim
  Öffnen der Seite von selbst. In den Einstellungen änderst du die Zahl der Tage, frischst alles auf einmal
  auf oder schaltest das Auffrischen im Hintergrund ein. Antwortet niemand, bleiben die alten Infos.
- In deine Dateien wird nichts geschrieben.
- Die Sprache der Texte stellst du in den Einstellungen ein, z. B. `de`. Fehlt ein Text darin, kommt der
  englische, sonst einer in einer anderen Sprache.

## Statistik

*Sammlung → Statistik* zeigt, was in deiner Musik steckt: Summen, Wachstum, Genres, Künstler, Alben, Jahre, Jahrzehnte, Längen, BPM,
Tonarten, Dateitypen, Bitraten, Ordner, wie vollständig die Tags sind, und Rekorde wie den längsten Track.

- **Tracks, Spielzeit oder Größe:** Die Knöpfe oben bestimmen, was die Diagramme zählen. Alle drei Werte stehen im Kästchen, das beim
  Zeigen auf einen Balken erscheint, und *Als Tabelle* listet die Zahlen auf.
- **Nur ein Teil:** ein Ordner, ein Genre oder einer von mehreren Musikordnern.
- **Ein Klick auf einen Balken** zeigt die Dateien dahinter. Die meisten öffnen sich als Regeln einer
  [Smart Playlist](#smart-playlists), die du gleich speichern kannst.
- **Dazugekommen pro Monat** zählt, seit wann groovelint eine Datei kennt. Was beim ersten Scan schon da war, zählt mit dem
  Dateidatum, das andere Programme verändert haben können.
- **Schreibweisen**, die sich nur in Groß- und Kleinbuchstaben unterscheiden, zählen als eine, unter dem häufigeren Namen.
- **Länder** erscheinen, soweit sie unter *Bibliothek → Länder* nachgeschlagen sind.
- **Tracks und Probleme pro Tag** beginnen mit Version 0.14, vorher hat groovelint nicht mitgezählt. Sie erscheinen ab dem zweiten Tag.

## Dateibrowser

Links wählst du zwischen Ordnern, Genre, Künstler, Album-Künstler, Album und Jahr. In der Mitte stehen
die Dateien, rechts ihre Tags. Sind mehrere Dateien gewählt, änderst du alle auf einmal; Felder, die du
nicht anfasst, bleiben, wie sie sind.

Dateien, Ordner und Alben haben ein kleines Cover; ausblenden kannst du es unter *Spalten → Bild*. Die
gewählte Datei zeigt es groß, darunter steht *Cover ändern*. Hat die Datei kein eingebettetes Bild, ist es
das Cover des Ordners, und das steht dann dabei.

Beim Tippen kommen Vorschläge aus deiner eigenen Sammlung. *Speichern* schreibt sofort und bietet Undo an,
*Vorschau* zeigt die Änderungen vorher. Mehrere Genres trennst du mit einem Semikolon.

| Taste | Wirkung |
|---|---|
| ↑ ↓ | bewegen, mit Shift Auswahl erweitern |
| Pos1, Ende | erste, letzte Datei |
| Strg/⌘ A | alle wählen |
| Strg/⌘ Klick, Leertaste | eine Datei dazu- oder wegnehmen |
| Shift Klick | bis hierher wählen |
| Enter | Tags bearbeiten |
| Esc | Erklärung oder kleines Menü schließen, sonst zurück zur Liste |
| Strg/⌘ S | speichern |
| Strg/⌘ Enter | speichern und nächste Datei |
| ← → | zwischen Gruppen und Dateien wechseln |
| P | aktuelle Datei anhören, Pause |
| . und , | 10 Sekunden vor, zurück; Umschalt . springt 30 vor |
| F2 | Datei umbenennen |
| / | suchen |

Mit Maus oder Finger geht das über die Knöpfe über der Liste: *Alle markieren*, *Nichts markieren* und *Markierung
invertieren*, das markierte und übrige Dateien tauscht. Sie gelten für die Dateien, die die Liste zeigt. Hat sie mehrere
Seiten, ist das die aktuelle.

Ein Klick auf eine Spalte sortiert die Liste, ein zweiter dreht sie um. *Sortierung löschen* führt zurück zur
Reihenfolge des Albums: Ordner, Disc, Track. Die ausgewählte Datei bleibt ausgewählt: Steht sie danach auf einer
anderen Seite der Liste, öffnet sich diese Seite.

Ein Klick auf den Namen von Künstler, Album-Künstler oder Album öffnet dessen Seite in der [Bibliothek](#bibliothek), *Zurück*
im Browser führt wieder zur Datei. Willst du die Datei stattdessen auswählen, klick neben den Namen.

**Anhören:** Der Knopf auf dem Bild einer Datei oder `P` startet den Player am unteren Rand. Er läuft
weiter, während du andere Dateien wählst oder Tags änderst. Mit *Weiterspielen* folgt danach die nächste
Datei der Liste. Abgespielt wird im Browser selbst: MP3, FLAC, AAC, Ogg und WAV gehen fast überall, AIFF
und Apple Lossless nur in Safari, APE, Musepack, WavPack, DSF und DFF nirgends.

Unter den Tags stehen Werkzeuge für die gewählten Dateien, alle mit Vorschau:

| Werkzeug | Wofür |
|---|---|
| Aktionsgruppe | mehrere Schritte auf einmal, [siehe unten](#aktionsgruppen) |
| Suchen und ersetzen | Suchen und Ersetzen in einem Feld oder den Hauptfeldern, auch mit regulären Ausdrücken |
| Groß- und Kleinschreibung | `Jedes Wort Groß`, `Nur das erste`, `GROSSBUCHSTABEN`, `kleinbuchstaben` |
| Aufräumen | überflüssige Leerzeichen und Codes wie `&amp;` |
| Feld kopieren | z. B. Künstler nach Album-Künstler, auf Wunsch nur wo es leer ist |
| Feld aus anderen bilden | z. B. `<artist> - <title>` als Kommentar |
| Aus dem Dateinamen | automatisch oder mit Muster |
| ID3v1 und ID3v2 | die beiden Tags einer MP3 abgleichen |
| ID3-Version | in ID3v2.3 oder ID3v2.4 umwandeln, [siehe unten](#id3v1-und-id3v2) |
| Tracks nummerieren | in der Reihenfolge der Liste, pro Ordner, mit Gesamtzahl |
| Load-Marker für Traktor | nur für Dateien, die Traktor kennt, [siehe unten](#load-marker-für-traktor) |
| Dateiname aus den Tags | [siehe unten](#umbenennen) |
| In Ordner sortieren | verschiebt die Dateien dorthin, wo die [Vorlagen](#dateien-sortieren) sie haben wollen; ein Album zieht immer ganz um, auch wenn nur einige Tracks markiert sind |

Künstler, Album-Künstler, Komponist, Remixer, Genre und eigene Felder können mehrere Werte haben:
Trenne sie mit einem Semikolon. Viele Player und DJ-Programme zeigen nur den ersten Künstler. Ist das
bei dir so, schreib `A feat. B` oder `A & B` als einen Wert.

*Weitere Felder* listet alles andere mit einem Namen, z. B. `ISRC` oder `COPYRIGHT`. Dort kannst du es
ändern, durch Leeren entfernen oder ein eigenes Feld mit Name und Wert anlegen. In den Werkzeugen wählst
du *anderes Feld …* und gibst den Namen ein. Groß- und Kleinschreibung ist bei Namen egal. Sind mehr
als 40 Dateien gewählt, erscheinen nur die Hauptfelder.

groovelint nennt rund 200 Felder mit einem lesbaren Namen und sagt hinter dem ⓘ, wofür sie gut sind, wer sie
schreibt und wie sie in der Datei heißen, mit einem Link zum Weiterlesen. Zeig auf das Zeichen oder tipp es an.
Fehlt es, kennt groovelint das Feld nicht. Die Seite [Alle Tags](TAGS.de.md) listet alle auf, mit dem, was hineingehört.

- **Listen:** Wo nur bestimmte Werte Sinn ergeben, wählst du aus einer Liste, zum Beispiel bei der Tonart, bei
  *Zusammenstellung*, *Energie* oder dem Land einer Veröffentlichung bei MusicBrainz. Was in der Datei, aber nicht auf der
  Liste steht, bleibt, bis du etwas anderes wählst.
- **Hinweise:** Sieht ein Datum, ein ISRC oder eine Webadresse nicht so aus, wie sie soll, steht unter dem Feld, wie
  es richtig wäre. Meist kannst du trotzdem speichern. Was das Dateiformat nicht
  aufnehmen kann, lehnt groovelint ab, etwa ein falsches Datum in einer MP3-Datei.
- **Liedtexte** können mehrere Zeilen haben.
- **Einträge mit eigenem Namen** in MP3-Dateien: Webseiten, Kommentare, Liedtexte, Bewertungen und IDs von Datenbanken kann
  es mehrfach geben, jeweils mit einem Namen. Er steht in Klammern hinter dem Feld, und jeder Eintrag lässt sich einzeln
  ändern oder leeren. Webseiten, die Musik verkaufen oder verteilen, lassen dort gern ihre Werbung zurück.
- **Sterne** wählst du aus einer Liste. Jedes Programm zählt sie anders, deshalb hat jedes sein eigenes Feld. Der
  Abspielzähler bleibt.
- **Farben:** Felder wie `beaTunes_COLOR` haben einen Farbwähler. Etwas anderes als eine Farbe wird nicht angenommen.

*Andere Daten* zeigt, was Programme für sich selbst berechnet haben, etwa die Beatgrids von Traktor und Serato oder die
Lautstärke von iTunes. groovelint ändert das nicht, bis auf den Load-Marker für Traktor.

### Umbenennen

**Eine Datei:** Klick rechts auf den Stift ✎ hinter ihrem Namen oder drück `F2`. Die Endung bleibt. Es passiert
sofort, mit Undo. Zeichen, die auf anderen Systemen Ärger machen, werden ersetzt, `:` z. B. durch `-`.

**Ein Ordner:** auf der Seite des Ordners *Ordner umbenennen*, mit Vorschau. Ändere das Ende des Pfads, um ihn
umzubenennen, oder was davor steht, um ihn zu verschieben. Alles darin kommt mit, und Playlisten bekommen die neuen Pfade.

**Mehrere Dateien, nach ihren Tags:** *Dateiname aus den Tags* unter den Tags im Dateibrowser oder der
entsprechende Knopf auf der Seite eines Ordners. Wähl ein Muster wie `[<disc>-]<track> - <title>` oder schreib ein
eigenes mit den [Feldern vom Sortieren](#dateien-sortieren). Es gibt immer eine Vorschau.

Die Dateien bleiben in ihrem Ordner; zum Verschieben ist [Sortieren](#dateien-sortieren) da. Songtexte und
Cue-Sheets mit demselben Namen kommen mit. Eine Datei bleibt, wie sie ist, wenn der neue Name vergeben ist, ein Tag
dafür fehlt oder in ihrem Ordner nichts verschoben werden darf.

### Load-Marker für Traktor

Mit einem Load-Marker startet Traktor an einer bestimmten Stelle, wenn es einen Track lädt. groovelint setzt
ihn auf den **Gridpunkt, der dem ersten Ton am nächsten liegt**: Die Stille am Anfang fällt weg, und der Track
beginnt trotzdem auf dem Beat.

- Traktor muss den Track analysiert und seine Daten in die Datei geschrieben haben. Ist kein Beatgrid darin, bleibt die Datei weg,
  außer du setzt den Haken bei *Ohne Beatgrid: direkt auf den ersten Ton*.
- MP3, AIFF und WAV gehen.
- Beatgrid, Cue-Punkte und Loops bleiben. Auch ein vorhandener Marker bleibt, außer du willst ihn versetzen.
- In Traktor muss *Initially cue to Load Marker* an sein, in den Einstellungen unter *Loading*.
- Schließ Traktor vorher. Bei Tracks, die schon in seiner Collection sind, nimmt es vielleicht lieber, was es
  selbst weiß. **Probier es zuerst mit einem Track.**

Der Marker bekommt den ersten freien Hotcue, wie in Traktor. Undo stellt her, was vorher da war.

## Genres

Hak die Genres an, die dasselbe meinen, trag das gewünschte ein und sieh dir die Vorschau an. Ähnliche
Schreibweisen stehen beieinander. Mit *Für neue Dateien merken* meldet groovelint die alten Genres, wenn
sie wieder auftauchen.

*Zuordnung bearbeiten* zeigt alles, was gemerkt ist. Dort kannst du auch Genres eintragen, die es in deinen
Dateien noch nicht gibt, Einträge ändern oder löschen, ähnliche Schreibweisen übernehmen oder die ganze
Zuordnung als Text bearbeiten (`Techhouse → Tech House`, eine pro Zeile), zum Beispiel zum Kopieren.
Speichern ändert keine Dateien, *Speichern und Vorschau* zeigt, was mit ihnen passieren würde. Groß- und
Kleinschreibung zählt: `techno` und `Techno` sind zwei Genres.

**Farbig hinterlegte Genres** sind vermutlich dasselbe in verschiedenen Schreibweisen, etwa `Techno` und `techno`. Der Pfeil
darunter hakt die Gruppe an und trägt die häufigste Schreibweise ein. *Alle auf einmal zusammenführen* öffnet die Zuordnung,
in der alle Gruppen schon eingetragen sind. Das Zeichen `␣` ist ein Leerzeichen am Anfang oder Ende eines Genres.

Eine Liste erlaubter Genres unter *Einstellungen* schaltet die Regel `genre-unknown` ein.

## Tags aus Dateinamen

*Dateinamen* ergänzt fehlende Tags. *Automatisch* erkennt übliche Namen wie `01 - Artist - Title.mp3`.
Für alles andere gibt es Muster:

| Muster | Passt auf |
|---|---|
| `<artist> - <title>` | `Avoure - Aura.mp3` |
| `<track>. <title>` | `03. Aura.mp3` |
| `<genre>/<artist>/<album>/<track> - <title>` | liest auch die Ordner darüber |
| `<skip> - <artist> - <title>` | `<skip>` fällt weg |

Felder: `<artist>`, `<title>`, `<album>`, `<album artist>`, `<track>`, `<genre>`. Zwischen zwei Feldern
muss etwas stehen. Dateien, zu denen kein Muster passt, werden aufgelistet; ein Klick öffnet sie im
Dateibrowser.

## Matching

*Mit MusicBrainz vergleichen* auf der Seite eines Albums findet heraus, welche Veröffentlichung es ist, und
übernimmt nach einer Vorschau deren Tags. Verglichen wird das ganze Album, nicht der einzelne Track: Titel,
Längen, Reihenfolge, Anzahl der Tracks, Künstler und Jahr. Unter den Treffern siehst du

- die Bewertung und die Gründe: ✓ passt, ? ist zweifelhaft, ✗ passt nicht,
- welche Datei welcher Track ist, was dir fehlt und welche Dateien nicht dazugehören,
- je Art von Tag: *von MusicBrainz*, *nur wenn leer* oder *meine behalten*. Deine Wahl wird gemerkt.

Ein Treffer ist eine bestimmte Ausgabe eines Albums. Oft passen mehrere gleich gut, etwa CD und Download.
Kennst du deine, wähl sie oben aus.

*Nicht dieses Album* und *Nicht diese Ausgabe* lehnen einen Treffer dauerhaft ab; *Abgelehnt* ganz unten nimmt das
zurück. Passt nichts, öffne *Etwas anderes suchen* und korrigier Künstler und Titel, oder füg die Adresse
des Albums oder der Ausgabe von [MusicBrainz](https://musicbrainz.org) ein.

**Alle Alben:** *Matching* im Menü vergleicht sie im Hintergrund, etwa 15 pro Minute, denn MusicBrainz
erlaubt eine Frage pro Sekunde. Du kannst jederzeit anhalten, die Ergebnisse bleiben. *Kaum ein Zweifel*
heißt: mindestens 90 %, keine Datei ist zu viel, keine Länge weicht mehr als 10 Sekunden ab, und
kein anderes Album passt fast genauso gut. Für diese macht *Sicheres übernehmen* eine gemeinsame
Vorschau. Ist die Ausgabe offen, bleiben Label, Barcode und die ID der Ausgabe weg, und das Datum ist das der
Erstausgabe. Alles andere steht unter *Bitte ansehen*.

**Namen in deiner Schrift oder Sprache:** Normalerweise werden Namen so geschrieben, wie sie auf der
Veröffentlichung stehen. Unter *Was übernommen wird* kannst du stattdessen wählen:

- *in meiner Schrift, wenn sie in einer anderen sind*: Aus „Кино“ wird „Kino“, alles Lesbare bleibt, wie es ist.
- *in meiner Sprache, wenn es so einen Namen gibt*: Auch aus „Vienna Philharmonic“ wird „Wiener Philharmoniker“.

Deine Sprache ist die unter *Einstellungen → Infos aus dem Internet*. Kennt MusicBrainz darin keinen Namen,
werden Namen in anderer Schrift englisch. Titel von Alben und Tracks ändern sich nur, wenn es bei MusicBrainz
eine Ausgabe mit umgeschriebenen oder übersetzten Titeln gibt; groovelint schreibt nichts selbst um.

**Unvollständige Alben** gehen auch. Stehen in den Tags die Nummern 2, 5 und 7, weiß groovelint, dass Tracks
fehlen, und sucht nicht nach etwas mit drei Tracks. Als sicher gelten sie nur, wenn jede Datei in Titel, Länge
(5 Sekunden) und Position passt und es mindestens drei Dateien sind oder die Tags die richtige Trackzahl
nennen. Die Tabelle zeigt, was fehlt. Steht die Ausgabe fest, wird auch die Trackzahl geschrieben, danach
führt *Probleme* die Lücken auf. In der Vorschau für viele Alben kannst du unvollständige weglassen.

Gut zu wissen:

- Dafür muss der Schalter für Infos aus dem Netz an sein. Gesendet werden Künstler und Titel, nie Dateien.
- Genres bleiben, wie sie sind. Die von MusicBrainz sind oft zu grob oder fehlen.
- Ordner mit losen Tracks und Alben als eine Datei mit Cue-Sheet lassen sich noch nicht vergleichen.
- Die IDs stehen dort, wo auch Picard sie ablegt. Die ID der Aufnahme heißt in FLAC- und Ogg-Dateien `MUSICBRAINZ_TRACKID`,
  in M4A-Dateien `MusicBrainz Track Id`, und in MP3-Dateien ist sie ein `UFID`-Eintrag.

## Am Klang erkennen

Für Dateien, deren Tags und Namen nichts verraten. groovelint hört sich die ersten zwei Minuten an, bildet
daraus einen Fingerabdruck und fragt [AcoustID](https://acoustid.org), welche Aufnahme das ist.

**Einmal einrichten:** Du brauchst zwei kostenlose Keys. Registrier
[eine Anwendung](https://acoustid.org/new-application), hol dir [deinen eigenen Key](https://acoustid.org/api-key)
und trag beide unter *Einstellungen → Musik am Klang erkennen* ein. AcoustID antwortet nur mit
beiden. Der Dienst ist für nicht-kommerzielle Nutzung kostenlos.

**Einzelne Tracks:** *Am Klang erkennen* im Dateibrowser (beim Bild) oder auf der Seite eines Ordners.
*Anhören* braucht etwa eine halbe Sekunde pro Datei. Danach wählst du, was jede Datei ist: Die Prozentzahl sagt,
wie ähnlich es klingt, die Zahl der Leute, wie viele es bestätigt haben. Bei Dateien ohne Titel oder Künstler
ist ein klarer Treffer schon ausgewählt. *Vorschau* trägt Titel und Künstler ein, normalerweise nur dort, wo
noch nichts steht, dazu die IDs von Aufnahme und Künstler bei MusicBrainz.

**Alben:** Liegen mehrere Dateien auf demselben Album, nennt die Seite es, und *Als Album vergleichen* führt zum
[Matching](#matching). Das weiß dann am Klang, welche Datei welcher Track ist, auch ganz ohne Tags. *Matching → Dateien anhören, wo die Tags nicht reichen* macht das für alle Alben.

Gut zu wissen:

- Geht mit MP3, FLAC, Ogg Vorbis, WAV, AIFF, AAC und M4A, noch nicht mit Opus, WMA, APE, Musepack, WavPack und DSD.
- Dateien unter 10 Sekunden sind zu kurz. DJ-Mixe und sehr neue oder seltene Tracks sind oft unbekannt.
- Verschiedene Versionen können gleich klingen. Schau dir Mixe und Edits in der Vorschau genau an.
- Gesendet werden Fingerabdruck und Länge der Datei und deine IP-Adresse, nie Musik, Namen oder Tags.

## Cover

Öffne ein Album und wähl *Cover ändern*, oder geh im Menü auf *Cover*. Ein Cover kann aus dem Album
selbst, aus einem anderen Album oder von deinem Rechner kommen, und in die Bilddatei im Ordner, in
gewählte Tracks oder beides.

Für einen Ordner oder die ganze Bibliothek bettet groovelint Cover-Dateien in Tracks ohne Bild ein oder
legt eingebettete Cover als Datei ab.

**Cover aus dem Netz:** Hast du die Dienste eingeschaltet, sucht die Cover-Seite beim Öffnen von selbst: im
Cover Art Archive von MusicBrainz, bei Deezer und iTunes. Künstler und Titel kommen aus den Tags, und wenn sie
fehlen, aus dem Dateinamen. Findet sich nichts, korrigier sie und klick auf *Online suchen*. *passt* steht an
Covern, bei denen es kaum Zweifel gibt. Liegen mehrere Tracks ohne Album im Ordner, wähl *Cover ändern* im Dateibrowser, dann sucht groovelint
nach diesem Track.

*Cover → Cover online suchen* erledigt das für alle Alben ohne Cover, auf Wunsch auch für die mit einem zu
kleinen. Das läuft im Hintergrund und endet mit einer gemeinsamen Vorschau. Darin sind nur zweifelsfreie
Cover; für den Rest öffnest du das Album aus der Liste darunter und wählst selbst. iTunes erlaubt etwa 20
Anfragen pro Minute, viele Alben brauchen also eine Weile. Ergebnisse bleiben 30 Tage gespeichert, ein
zweiter Lauf geht daher schnell.

Zunächst wird niemand gefragt. Du schaltest jeden Dienst einzeln ein, auf der Seite oder in den
Einstellungen. Ab dann wird auch beim Öffnen einer Cover-Seite gefragt. Die Dienste bekommen Künstler und Titel und sehen deine IP-Adresse.

Alte Cover bleiben in der Datenbank, damit sie sich wiederherstellen lassen. Sie wächst also mit jedem
geänderten Cover.

## NFO-Dateien

NFO-Dateien sind kleine Textdateien neben der Musik, die Jellyfin, Emby und Kodi lesen: `album.nfo` im Ordner eines Albums, `artist.nfo`
in dem eines Künstlers. Alle drei nutzen das Format von Kodi und übergehen, was sie nicht kennen, eine Datei reicht also für alle.
*Aufräumen → NFO-Dateien* schreibt sie, mit Vorschau und Undo.

| Datei | Inhalt | Wo |
|---|---|---|
| `album.nfo` | Titel, Künstler, Genres, Datum, Label, Text, Laufzeit, Tracks, IDs von MusicBrainz | Ordner mit genau einem Album |
| `artist.nfo` | Name, Genres, Daten, Text, ID von MusicBrainz, deine Alben | Ordner, die wie der Künstler heißen und nur Alben von ihm enthalten |

- **Texte, Labels und IDs** stammen aus dem, was groovelint schon nachgeschlagen hat, also von Künstlern und Alben, deren Seite du in der
  [Bibliothek](#bibliothek) geöffnet hast. Für die NFO-Dateien selbst wird niemand gefragt. Texte aus Wikipedia nennen ihre Quelle.
- **Dateien von anderen,** etwa die von Jellyfin gespeicherten, bleiben, außer du hakst *Auch Dateien ersetzen, die andere geschrieben
  haben* an. Die eigenen erkennt groovelint an einer Markierung und hält sie aktuell.
- **Ohne Nachfrage:** groovelint schreibt und erneuert sie nach jedem Scan, aber nur, wenn sich etwas geändert hat.
- In Jellyfin und Emby hakst du bei deiner Musikbibliothek unter den Metadaten-Lesern *Nfo* an. Titel und Namen in den Tags zählen dort mehr
  als NFO-Dateien, gute Tags bleiben also das Wichtigste.
- Beim Einsortieren von Alben kommen ihre NFO-Dateien mit.

## BPM und Tonart

*Aufräumen → BPM und Tonart* hört deine Musik an und findet Tempo und Tonart. Alles passiert auf deinem Server, nichts
wird irgendwohin geschickt. Deine Dateien bleiben, wie sie sind, bis du eine Vorschau anwendest, und auch das lässt sich
zurücknehmen.

1. Drück *… Dateien anhören*. Das läuft im Hintergrund auf der Hälfte der Prozessoren. Du kannst jederzeit stoppen: Was
   fertig ist, bleibt, und beim nächsten Mal ist nur noch der Rest dran.
2. Sieh dir die Listen an. Unter *Neu* steht, was in den Tags noch fehlt.
3. Drück *Vorschau*, sieh sie dir an und wende sie an.

| Liste | Was darin steht |
|---|---|
| Neu | gefunden, und in den Tags fehlt es |
| Unsicher | gefunden, aber der Klang ist nicht eindeutig; diese Werte haben ein Fragezeichen |
| Tag sagt etwas anderes | anderes Tempo oder andere Tonart im Tag. Hör hinein, bevor du es ersetzt |
| Halbes oder doppeltes Tempo | derselbe Takt, anders gezählt |
| Wechselndes Tempo | von Hand gespielt oder mit Wechsel mittendrin: Das Tempo ist ein Durchschnitt |
| Andere Schreibweise | eine Tonart, die anders geschrieben ist als in den Einstellungen, etwa `8A` statt `Am` |

Vorhandene Werte werden nur aus den Listen *Tag sagt etwas anderes* und *Halbes oder doppeltes Tempo* ersetzt. Mit
*Vorschau nur für ausgewählte Dateien* entscheidest du einzeln.

### Einstellungen für BPM und Tonart

- **Bereich:** Ob ein Track 70 oder 140 BPM hat, ist Geschmackssache. groovelint verdoppelt oder halbiert, bis das
  Tempo im Bereich liegt. Mit *Genre beachten* bleiben Drum and Bass und Hardcore schnell, Hip-Hop und Reggae langsam.
- **Nachkommastellen:** `127.97` ist zum Mixen besser als `128`, weil die Takte sonst auseinanderlaufen. Nimm ganze
  Zahlen, wenn ein Programm keine Nachkommastellen versteht. M4A-Dateien haben nur Platz für ganze Zahlen.
- **Schreibweise der Tonart:** musikalisch (`Am`), Camelot (`8A`) oder Open Key (`1m`). *Andere Schreibweise* schreibt um,
  was schon da ist.
- **Programme:** Ein Knopf je Programm stellt Nachkommastellen und Schreibweise ein: Open Key für Traktor, das selbst so
  schreibt, musikalisch für rekordbox, Serato, Engine DJ und Mixxx, ganze Zahlen für Apple Music.
- **Von selbst:** Neue Dateien werden nach jedem Scan angehört. Die Vorschau erstellst du weiterhin selbst.

Die Werte stehen in den üblichen Feldern: `TBPM` und `TKEY` in MP3, WAV und AIFF, `BPM` und `INITIALKEY` in FLAC und Ogg,
`tmpo` und `initialkey` in M4A. DJ-Software misst oft auch selbst und zeigt dann ihre eigenen Werte; lass sie nach einer
Änderung die Tags neu einlesen.

### Wie gut ist das?

Haben deine Dateien schon Werte, zum Beispiel aus Traktor, vergleicht die Seite sie: wie viele Tempi und Tonarten
gleich sind. In Tests mit 66 Songs mit bekanntem Tempo stimmten alle, bis auf halb oder doppelt. Tonarten sind
schwieriger: Etwa zwei von drei stimmen genau, neun von zehn genau oder verwandt, sodass sie im Mix
passen. Gemessen ist das an 70 eigens dafür gebauten Stücken. Livemusik,
Klassik und sehr leise Stücke haben oft kein oder nur ein unsicheres Ergebnis.

Angehört werden können MP3, FLAC, Ogg Vorbis, WAV, AIFF, AAC und M4A, noch nicht Opus, APE, Musepack, WavPack und DSD.

## Duplikate

*Aufräumen → Duplikate* findet dieselbe Aufnahme, indem es den Klang vergleicht, egal was Namen und Tags sagen: als FLAC und
MP3 im selben Ordner, als Kopie in *Downloads* oder als ganzes zweites Album. Alles passiert auf deinem Server.

1. Drück *… Dateien anhören*. groovelint hört eine Minute von jeder Datei, und alles, wo etwas gleich sein könnte.
2. Sieh dir die Listen an und hak an, was weg soll.
3. Drück *Vorschau: Angehakte in den Papierkorb* und wende sie an.

| Liste | Was darin steht | Am Anfang angehakt |
|---|---|---|
| Doppelt | dieselbe Aufnahme an derselben Stelle eines Albums oder eine Datei ohne Album | alles außer der besten |
| Lieber ansehen | fast gleich: ein stummes Wort, ein anderes Ende oder ein Titel, der eine andere Version nennt | nichts |
| Auf mehreren Alben | dieselbe Aufnahme auf Album und Sampler oder auf zwei Ausgaben | nichts |

Remixe, Live-Aufnahmen und längere Versionen sind andere Aufnahmen und tauchen gar nicht auf. *Alle behalten, keine Duplikate*
nimmt eine Gruppe dauerhaft aus den Listen.

**Was bleibt:** zuerst Dateien in Ordnern deiner Wahl, dann Dateitypen deiner Wahl, beides in den Einstellungen der Seite.
Sonst verlustfrei vor verlustbehaftet, dann die höhere Qualität, dann die Datei mit mehr Tags, dann die ältere. Dateien, die
Lidarr oder ein anderes Programm verwaltet (*Einstellungen → Andere Programme*), bleiben immer. Ein FLAC aus einem MP3 zählt
erst dann nur so viel wie dieses MP3, wenn die [Qualität](#qualität) geprüft ist. Mach das also zuerst.

### Papierkorb

Nichts wird sofort gelöscht. Dateien kommen in den versteckten Ordner `.groovelint-trash` im selben Musikordner und brauchen
dort weiter Platz. Songtexte gehen mit, Cover auch, wenn im Ordner keine Musik mehr ist. Playlists und Cue-Sheets nennen
danach die Datei, die bleibt.

- **Zurückholen:** *Duplikate → Papierkorb öffnen* oder *Zurücknehmen* unter *Änderungen*. Die Dateien kommen an ihren alten
  Platz und sind bekannt wie zuvor.
- **Endgültig löschen:** von Hand auf derselben Seite, nach einer Rückfrage. Oder von selbst nach so vielen Tagen, wie du
  einstellst, mindestens 7. Normalerweise ist das aus.
- Solange etwas im Papierkorb liegt, werden auch die Undo-Daten dafür nicht aufgeräumt.

Zur Sicherheit bleibt immer eine Datei jeder Gruppe, und groovelint prüft direkt vor jedem Verschieben, dass sie wirklich da ist.

Verglichen werden können MP3, FLAC, Ogg Vorbis, WAV, AIFF, AAC und M4A ab 10 Sekunden Länge, noch nicht Opus, APE, Musepack,
WavPack und DSD.

## Qualität

*Aufräumen → Qualität* liest jede Datei von Anfang bis Ende und sucht nach Schäden und schlechter Qualität. Es wird nur geschaut,
keine Datei wird geändert. BPM und Tonart werden dabei gleich mit gefunden und umgekehrt, damit keine Datei zweimal gelesen wird.

| Liste | Was darin steht | Was tun |
|---|---|---|
| Beschädigt | abgeschnitten, Teile nicht lesbar oder falsche Prüfsumme in FLAC-Dateien | neu besorgen; steht auch unter *Probleme* |
| Verlustfrei, aus MP3 gemacht | FLAC, WAV und andere, deren höchste Töne unter 19,8 kHz scharf abgeschnitten sind | eine echte besorgen oder wieder klein umwandeln |
| Vielleicht aus MP3 | dasselbe bei etwa 20 kHz: MP3 mit 320 kbit/s, aber auch manche CDs | meist nichts |
| Hohe Bitrate, wenig drin | MP3 ab 224 kbit/s, das nach 128 klingt | vermutlich zweimal kodiert |
| Niedrige Bitrate | unter der Grenze in den Einstellungen, anfangs 160 kbit/s für MP3 und zwei Drittel davon für AAC, Ogg und Opus | wie du magst |
| Hohe Rate ohne Nutzen | ab 88 kHz, aber nichts über dem, was eine CD kann | nichts |

*Angehakte sind in Ordnung* nimmt Dateien aus den Listen und aus *Probleme*, bis du sie wieder zeigst. Ersetzt du eine
beschädigte Datei, wird sie neu geprüft.

**Duplikate** nutzen die Ergebnisse: Ein FLAC aus einem MP3 gewinnt nicht mehr gegen ein besseres MP3, und eine beschädigte Datei
ist nie die beste. Prüf also zuerst die Qualität und räum dann die Duplikate auf.

### Was es finden kann und was nicht

- MP3-Encoder schneiden die höchsten Töne ab, und nichts bringt sie zurück. Diese Kante findet groovelint. In Tests hatten 25 von 27
  verlustfreien Aufnahmen keine, und die anderen beiden stammten vermutlich selbst aus verlustbehafteten Dateien.
- **AAC mit hoher Bitrate und MP3 mit V0 hinterlassen keine Kante.** Eine leere Liste beweist also nicht, dass alle Dateien echt sind.
- Radiomitschnitte, alte Bänder und manche Synthesizer enden von sich aus bei 15 oder 16 kHz. Hör hinein, bevor du etwas löschst.
- Eine abgeschnittene Datei fällt auf, wenn sie sagt, wie lang sie sein soll: FLAC, WAV, AIFF, M4A und MP3 mit Xing- oder
  LAME-Kopf, den fast alle haben. Ogg-Dateien sagen es nicht.
- Falsche Samples mitten in WAV und AIFF sind nicht zu erkennen, weil dort die Prüfsumme fehlt. FLAC hat eine.
- Bei Opus, APE, Musepack, WavPack und DSD wird nur die Bitrate geprüft.

Auch [Tdarr](#tdarr) kann nach Schäden suchen. Nutzt du beides, zeigt die Regel `damaged`, was eins von beiden gefunden hat.

## Dateien sortieren

*Sortieren* verschiebt Dateien in Ordner, die aus ihren Tags entstehen. Für jeden Fall gibt es eine Vorlage:

| Vorlage | Für |
|---|---|
| Albums | eine Disc |
| Albums with several discs | sobald eine Disc-Nummer über 1 oder mehr als eine vorkommt |
| Compilations | Alben mit verschiedenen Künstlern |
| Single tracks | alles andere, auch Alben, von denen weniger als die Hälfte da ist (einstellbar) |

Wähl einen Satz als Anfang (*Genre zuerst*, *Künstler zuerst*, *Plex*, *Lidarr*) und ändere ihn nach
Wunsch. Felder stehen in `< >`, Ordner trennt `/`. Was in `[ ]` steht, fällt weg, wenn das Feld leer
ist; `<album>[ (<year>)]` geht also auch ohne Jahr. Die Vorschau zeigt jede Verschiebung und alle neuen
Ordner.

Darauf kannst du dich verlassen:

- Ein Album zieht ganz um oder gar nicht. Fehlt einem Track ein Tag, den die Vorlage braucht, bleibt das
  Album liegen, und die Liste nennt Track und Tag.
- Nichts wird überschrieben. Hätten zwei Dateien denselben Platz, bleibt eine liegen. Von zwei Kopien
  eines Albums wird nur eine einsortiert.
- Cover, Songtexte, Booklets und Cue-Sheets kommen mit. Leere Ordner verschwinden. Ein Ordner, in dem noch
  etwas liegt, und sei es eine versteckte Datei wie `.DS_Store`, bleibt.
- Playlists (M3U, M3U8, PLS, XSPF) und Cue-Sheets im Musikordner bekommen die neuen Pfade.
- Zeichen, die Windows, Netzlaufwerke oder USB-Sticks nicht erlauben, werden ersetzt: Aus `AC/DC` wird
  `AC-DC`.
- Undo bringt alles zurück, auch Tags, die du vor dem Sortieren geändert hattest.

Mit *Dateien melden, die woanders liegen* erscheinen solche Dateien unter *Probleme* als `path-wrong`, mit
einem Knopf, der nur dieses Album einsortiert.

### Alben in einer Datei

Manche Alben und Mixe sind eine lange Datei mit einem Cue-Sheet (`.cue`), das die Tracks auflistet.
groovelint erkennt sie, wenn das Sheet eine Datei nennt und mindestens zwei Tracks hat. Es findet die Datei
auch, wenn nur die Endung anders ist, z. B. `Album.wav` für `Album.flac`, oder wenn beide gleich heißen.

- Sie gelten als ganze Alben und kommen in den Ordner des Albums, als `Künstler - Album.flac`, bei
  mehreren Discs als `Künstler - Album (CD 2).flac`.
- Das Cue-Sheet kommt mit, bekommt denselben Namen und nennt danach die richtige Datei. Auch Kopien aus
  *Export* bekommen ihr Cue-Sheet.
- Die Tracks stehen beim Album und im Dateibrowser; der Player kann jeden davon starten.
- Nennt das Sheet eine Datei, die es nicht gibt, heißt das Problem `cue-wrong`, und *Beheben* behebt es.
- Fehlende Angaben zu Album, Künstler, Genre und Datum übernimmt *Beheben* bei `tag-missing` aus dem Sheet.

groovelint teilt solche Dateien nicht auf. In eine Datei eingebettete Cue-Sheets liest es nicht.

### Ohne Nachfrage

Beides ist zunächst aus und nutzt dieselben Vorlagen. Gespeichert wird mit *Nur speichern*. Was passiert, steht
unter *Änderungen* und lässt sich zurücknehmen.

**Neue Dateien einsortieren** verschiebt Dateien, die ein Scan zum ersten Mal findet:

- Nur neue. Was schon da ist, bleibt liegen.
- groovelint wartet, bis eine Datei und die anderen in ihrem Ordner eine Minute lang unverändert sind,
  damit es kein Album verschiebt, das noch kopiert wird (`GROOVELINT_SETTLE_SECONDS`).
- Ein nachgelieferter Track kommt zu seinem Album, wenn das schon am richtigen Platz liegt.
- Dateien ohne die nötigen Tags warten. *Sortieren* nennt sie mit Grund, und sie ziehen um, sobald ihre Tags es
  erlauben.
- Nimmst du es zurück oder verschiebst du eine Datei selbst, bleibt sie dort.

Neue Dateien fallen nach Sekunden auf. Auf Netzlaufwerken findet sie der Scan, alle 6 Stunden
(`GROOVELINT_SCAN_HOURS`) oder mit *Jetzt scannen*. Für Tags und Ort zusammen gibt es den [Eingang](#eingang).

**Dateien verschieben, wenn sich ihre Tags ändern** nimmt auch den Rest des Albums mit, z. B. in den Ordner des neuen
Genres. Ohne diese Einstellung hat die Seite der Änderung einen Knopf, der zeigt, wo die Dateien jetzt
hingehören.

Ausnahmen für `path-wrong` gelten auch hier: Solche Ordner bleiben, wie sie sind.

**Andere Programme finden deine Musik über den Pfad.** Traktor und rekordbox müssen die verschobenen
Dateien neu suchen. Schütz Ordner, die [Lidarr](#lidarr) verwaltet: Es hielte verschobene Dateien für
fehlend. Jellyfin will für jedes Album einen eigenen Ordner; nimm dort *Künstler zuerst*.

**Ordner, die bleiben, wie sie sind:** Unter *Andere Programme → Regeln* kannst du Ordner nennen, in denen nichts
verschoben wird, mit dem ganzen Pfad, wie groovelint ihn sieht, zum Beispiel `/music/Lidarr`, oder mit `+` auswählen. Das ist für Musik gedacht,
die ein anderes Programm verwaltet, und für eigene Aufnahmen, auf die andere Programme verweisen. Unterordner sind
dabei, und Tags lassen sich weiter ändern. Die Seite *Sortieren* führt sie auf.

## Playlists

*Playlists* listet alle M3U-, M3U8-, PLS- und XSPF-Dateien in deinen Musikordnern.

- **Neu oder mehr Dateien:** Wähle Dateien im Dateibrowser und öffne *Zu einer Playlist hinzufügen*. Was schon
  drin ist, kommt nicht doppelt dazu. Neue Playlists landen im Ordner `Playlists`; das änderst du unten
  auf der Seite.
- **Reihenfolge:** Zieh die Einträge oder nimm die Pfeile, hake an, was weg soll, und speichere. Alles
  lässt sich zurücknehmen.
- **Reparieren:** Einträge, die ins Leere führen, sind markiert. groovelint sucht die Datei nach ihrem
  Namen, dann nach Künstler und Titel, und vergleicht die Länge. Passt nur eine, nimmt *Reparieren* sie.
  Sonst wählst du. Das geht auch bei Listen von anderen Rechnern mit Pfaden wie `/Volumes/Musik/…`.
- **Andere Formate:** Lade die Playlist herunter oder speichere eine Kopie daneben.

### Smart Playlists

Sie füllen sich nach Regeln, immer mit dem, was gerade in der Bibliothek ist. Fang mit einem der
Beispiele unter *Playlists* an oder mit *Smart Playlist* auf der Seite eines Künstlers oder Genres.
Während du die Regeln änderst, siehst du rechts, was passt, und kannst es anhören.

| Einstellung | Beispiel |
|---|---|
| Mehrere Regeln | Genre ist `Techno` und Jahr ist mindestens `2020` |
| Mehrere Werte in einer Regel | Genre ist `Techno; House`: Eins davon genügt |
| Neue Musik | *Tage in der Bibliothek* höchstens `30` |
| Passt zusammen | *BPM* mindestens `124`, *BPM* höchstens `128`, *Tonart* ist `8A; 7A; 9A; 8B` |
| Etwas weglassen | Künstler enthält nicht `Remix; Live` |
| Zufällige Reihenfolge | jeden Tag eine andere |
| Höchstens Minuten, MB, Tracks | ein Mix für zwei Stunden oder so viel, wie auf den Stick passt |
| Höchstens pro Künstler | mehr Abwechslung |

Ist ein Track zu lang oder zu groß für den Rest, kommt der nächste, der noch passt.

**Export:** Auf der Seite einer gespeicherten Smart Playlist bekommst du sie als M3U8, M3U, PLS, XSPF und
CSV. Unter *Weitere Formate, andere Pfade* gibt es auch JSON, Webseiten und Playlists für andere Rechner.
*Dateien kopieren* bringt die Tracks samt Playlist auf ein anderes Laufwerk; bei jedem Lauf folgt die Kopie
den Regeln.

**Als Datei:** Auf Wunsch hält groovelint auch eine Playlist-Datei im Musikordner aktuell, für Player und
Medienserver, nach jedem Scan und jeder Änderung. Ändere sie nicht von Hand. Eine gleichnamige Playlist,
die nicht von groovelint stammt, wird nie ersetzt. *In eine normale Playlist umwandeln* behält die Datei ohne
die Regeln.

Bei Dateien, die schon vor Version 0.4.7 oder beim ersten Scan da waren, zählt die Zeit der Datei als Tag
des Hinzufügens.

## Export

**Listen zum Herunterladen** gibt es als CSV, Webseite, JSON oder M3U8, mit Tracks oder Alben. Im
Dateibrowser übernimmt *Export* das, was du gerade siehst. Für eine Playlist auf einem anderen Rechner
gibst du an, wo dort der Musikordner liegt, z. B. `/Volumes/Musik` oder `M:\`.

**Kopien von Dateien** bringen Musik auf ein anderes Laufwerk. Deine Sammlung wird dabei nur gelesen.
So richtest du es ein:

1. Binde das Laufwerk in `docker-compose.yaml` ein, z. B. `- /pfad/zum/laufwerk:/export`. Der Benutzer
   des Containers muss dort schreiben dürfen.
2. Wähle *DJ-Software*, *USB-Stick*, *Autoradio* oder *Eigene* und was kopiert werden soll: *Auswählen* listet die Genres,
   Künstler, Alben, Playlists oder Ordner deiner Sammlung auf, mit Suche. Auch den Zielordner kannst du auswählen. Alles ist
   änderbar: Ordner und Namen, einfache Buchstaben, Länge der Namen, Dateitypen, Cover-Größe,
   ID3-Version, Playlists.
3. Sieh dir die Vorschau an und kopiere. Du kannst dabei weiterarbeiten oder es anhalten.

Beim nächsten Mal werden nur neue und geänderte Dateien kopiert. Dafür legt groovelint die Datei
`.groovelint-export.json` ins Ziel. Dateien, die es nicht selbst dort abgelegt hat, ersetzt oder löscht
es nie. *Kopien entfernen, die nicht mehr dazugehören* ist zunächst aus. Ist das Laufwerk nicht
eingebunden, passiert nichts.

Reicht der Platz nicht, startet der Export nicht. In andere Formate umgewandelt wird nicht.

### Ein Laufwerk für DJ-Software

Traktor, rekordbox und Serato merken sich, wo eine Datei liegt, und schreiben Cue-Punkte hinein. Dafür gibt
es *Für DJ-Software: Kopien behalten ihren Platz*, im Preset *DJ-Software* schon eingeschaltet:

- Eine Kopie bleibt unter demselben Namen da, wo sie zuerst abgelegt wurde, auch wenn du die Sammlung
  umsortierst, Dateien umbenennst oder die Tags änderst, aus denen ihr Name entstand. Nur neue Dateien
  folgen der Vorlage.
- Solange niemand in eine Kopie geschrieben hat, wird sie ersetzt, wenn sich die Datei in der Sammlung
  ändert.
- Hat ein anderes Programm hineingeschrieben, kommen nur die Tags und Cover in die Kopie, die sich in der
  Sammlung seitdem geändert haben. Cue-Punkte, Beatgrid und alles andere darin bleiben. Auch BPM, Tonart
  und Kommentar bleiben, außer sie sind dort leer.
- Ist die Datei in der Sammlung inzwischen eine andere Aufnahme, z. B. eine längere Version, bleibt so eine
  Kopie unverändert, und der Export sagt es dir. Lösch die Kopie, wenn du die neue willst.
- Was in der Sammlung fehlt oder nicht mehr ausgewählt ist, bleibt auf dem Laufwerk; die Vorschau listet
  es auf.

Schließ die DJ-Software vor dem Kopieren. Bei einem Export von vor Version 0.4.8 schaltest du es unter
*Bearbeiten* ein: Die vorhandenen Kopien behalten ihre Plätze.

### Auf der Kommandozeile

```sh
docker exec groovelint /groovelint export                         # Exporte auflisten
docker exec groovelint /groovelint export "DJ software" --dry-run  # was zu tun ist
docker exec groovelint /groovelint export "DJ software"
```

Neue und geänderte Dateien werden vorher eingelesen. Mit `--to ORDNER` geht es an ein anderes Ziel. Der
Exit-Code ist 0, wenn alles geklappt hat, sonst 2.

Hängt das Laufwerk am Mac und die Musik liegt auf einem Netzlaufwerk, kann groovelint auf dem Mac laufen, mit
eigener Datenbank:

```sh
groovelint scan /Volumes/Musik
groovelint export --preset dj --to /Volumes/PLATTE --dry-run
groovelint export --preset dj --to /Volumes/PLATTE
```

Nimm für ein Laufwerk immer dasselbe groovelint.

## Aktionsgruppen

Eine Aktionsgruppe ist eine Liste von Schritten mit einem Namen, z. B. *Neue Musik aufräumen*:
aufräumen, `ft.` durch `feat.` ersetzen, Künstler in leere Album-Künstler kopieren. Die Schritte laufen
nacheinander, ergeben aber eine Vorschau und ein Undo.

Angelegt werden sie unter *Aktionen*. Ausführen kannst du sie dort für einen Ordner oder die ganze
Bibliothek, oder im Dateibrowser für gewählte Dateien.

## Eingang

Ein Eingang oder Consume-Ordner ist ein Ordner, in den du neue Musik wirfst, von Hand oder per Download.
groovelint ergänzt die Tags und sortiert sie ein. Angelegt wird er im Menü unter *Eingang*; es kann mehrere geben,
z. B. `Eingang/Techno` und `Eingang/Alben`, jeder mit eigenen Regeln. Liegt einer in einem anderen, zählt der innere.

**Was passiert**, in dieser Reihenfolge:

1. groovelint wartet, bis sich im Ordner eines Albums ein paar Minuten nichts geändert hat. Solange dort Dateien
   wie `.part` liegen, wartet es auch. Ordner namens `_UNPACK_…` und `_FAILED_…` lässt es liegen: An den einen arbeitet
   SABnzbd noch, die anderen sind fehlgeschlagen.
2. Fehlende Tags kommen aus den Dateinamen, mit eigenem Muster oder automatisch. Danach laufen die Schritte einer
   Aktionsgruppe, wenn du eine gewählt hast.
3. Dateien ohne Genre bekommen das des Eingangs, und alte Genres werden zu den neuen: zuerst nach der Liste des
   Eingangs, dann nach der Zuordnung unter *Genres*.
4. Auf Wunsch werden Dateien ohne Titel oder Künstler [am Klang erkannt](#am-klang-erkennen). Einen Namen bekommen sie
   nur, wenn sich bei AcoustID fast alle über ihn einig sind und in den Tags nichts anderes steht.
5. Auf Wunsch wird MusicBrainz nach ganzen Alben gefragt. Übernommen wird nur, was zweifelsfrei ist, mit deiner
   Auswahl unter *Matching*. Das muss in den Einstellungen eingeschaltet sein. Antwortet MusicBrainz nicht, warten
   die Dateien.
6. Die Dateien kommen an ihren Platz, nach den Vorlagen unter *Sortieren* oder nach denen eines Presets. Cover,
   Songtexte und Cue-Sheets kommen mit.

**Probier es zuerst aus:** *Vorschau* zeigt für alle Dateien, die gerade im Ordner liegen, was sie bekämen und
wohin sie kämen, ohne etwas zu speichern.

**Unklaren Dateien** fehlt ein Tag, den die Vorlage braucht, oder ihr Platz ist belegt. Sie bleiben liegen oder
kommen in einen eigenen Ordner. Die Seite nennt sie mit Grund. Sobald du die Tags korrigiert hast, werden sie
einsortiert, auch aus dem anderen Ordner.

**Undo:** Jeder Lauf steht unter *Änderungen*. Was du zurücknimmst, liegt wieder im Eingang und bleibt dort, bis du
*Noch einmal* wählst.

**Nachrichten:** Auf Wunsch meldet dir groovelint, was einsortiert wurde und was unklar ist, siehe
[Benachrichtigungen](#benachrichtigungen).

groovelint muss Dateien ändern dürfen, siehe [Erste Schritte](#erste-schritte). Fehlt der Ordner, wird er
angelegt, und er bleibt, auch wenn er leer ist.

### Ein Ordner außerhalb deiner Musik

Der Ordner für neue Musik darf überall liegen, auch auf einem anderen Laufwerk. Binde ihn in den Musikordner ein:

```yaml
    volumes:
      - /pfad/zur/musik:/music
      - ./consume:/music/Consume
```

Leg `consume` vor dem ersten Start an, damit er dir gehört und nicht root, und trag beim Eingang als Ordner `Consume` ein. Ab dann genügt es, etwas nach `./consume` zu
kopieren.

- Zwischen zwei Laufwerken wird kopiert. Das Original geht erst, wenn die Kopie vollständig auf der Platte steht.
  Selbst wenn mittendrin der Strom ausfällt, ist eine von beiden ganz.
- Andere Dateien wie `.nfo` oder `.txt` bleiben im Ordner liegen. groovelint löscht nichts.
- Liegt der Ordner auf einem Netzlaufwerk, fallen neue Dateien erst nach ein paar Minuten auf, siehe
  `GROOVELINT_INBOX_SECONDS`.

## ID3v1 und ID3v2

MP3-Dateien können zwei Tags haben. ID3v2 am Anfang enthält alles. ID3v1 am Ende ist alt, fasst nur
30 Zeichen pro Feld und wird von manchen Geräten noch gelesen. Widersprechen sich beide, gilt ID3v2.

Unter *Einstellungen → ID3v1 in MP3-Dateien* legst du fest, was bei jeder Änderung passiert:

| Einstellung | Wirkung |
|---|---|
| Only follow where it said the same before | Standard; ID3v1 wird nie neu angelegt |
| ID3v2 → ID3v1 | ID3v1 wird eine Kopie |
| ID3v1 → ID3v2 | füllt Lücken in ID3v2 |
| Both directions | füllt erst Lücken in ID3v2, kopiert dann nach ID3v1 |
| Remove ID3v1 | füllt vorher Lücken in ID3v2 |

Für Dateien, die du sonst nicht änderst, nimm das Werkzeug im Dateibrowser oder eine Aktionsgruppe.

groovelint behält die Version von ID3v2 bei, die die Datei hat. Das Werkzeug *ID3-Version* wandelt sie
um, auch in WAV-, AIFF-, AAC-, DSF- und DFF-Dateien:

- **ID3v2.3** versteht jedes Programm.
- **ID3v2.4** ist neuer und speichert Umlaute und Akzente kürzer.
- **ID3v2.2** stammt aus sehr alten iTunes-Versionen. Solche Dateien ändert groovelint erst nach dem
  Umwandeln.

Cover, Cue-Punkte und Beatgrids bleiben, wie sie sind, und Undo stellt jedes Byte wieder her. ID3v2.3
kennt bei Datumsangaben keine Sekunden. Ginge etwas verloren, z. B. bei einem Datum ohne Tag, lehnt
groovelint die Datei ab. Spätere Änderungen an derselben Datei musst du zuerst zurücknehmen.

### Andere Dateitypen

WAV- und AIFF-Dateien bekommen einen ID3v2-Tag, den DJ-Programme lesen. Ihre eigenen kurzen Texte, die
manche ältere Programme lesen, ziehen mit, wo dort dasselbe stand. APE, Musepack und WavPack haben
APE-Tags.

## Vorschau und Undo

Die Vorschau zeigt für jede Datei den alten und den neuen Wert. Einzelne Dateien lassen sich auslassen.
Vor deiner Bestätigung wird nichts geschrieben.

*Änderungen* listet jeden Lauf mit seinen Dateien. Du kannst eine einzelne Datei oder den ganzen Lauf
zurücknehmen, auch nach einem Neustart oder Monate später. Hat ein anderes Programm die Datei seitdem
geändert, lehnt groovelint ab und lässt sie in Ruhe.

**Alles seit einem Zeitpunkt:** *Mehrere zurücknehmen* auf derselben Seite bietet die letzte Stunde, 3 oder 24 Stunden oder
Tag und Uhrzeit deiner Wahl. Es zählt, wann eine Änderung angewendet wurde. Du siehst zuerst die Liste, dann gehen die
Änderungen nacheinander zurück, die letzte zuerst. Willst du auf den Stand direkt vor einer bestimmten Änderung, öffne sie
und wähle *Diese und alle späteren zurücknehmen*.

## Aktivität

*Aktivität* zeigt, was groovelint im Hintergrund macht; im Menü steht die Zahl der Aufträge daneben.

- **Läuft gerade:** Scans, Änderungen, Kopien für ein anderes Laufwerk, Backups und Suchen im Netz, mit
  Fortschritt. Suchen und Exporte lassen sich hier stoppen.
- **Wartet:** Scans und Änderungen laufen nacheinander. *Herausnehmen* entfernt, was noch nicht begonnen hat;
  die Vorschau dazu bleibt.
- **Von selbst:** der nächste Scan und das nächste Backup.
- **Fertig seit dem Start:** die letzten 20 Aufträge mit Dauer und Problemen.

Den Browser kannst du jederzeit schließen, alles läuft weiter.

## Benachrichtigungen

groovelint kann dir melden, was passiert, während niemand hinsieht. Unter *Einstellungen → Benachrichtigungen*
stehen die Ziele; ohne Ziel wird nichts geschickt.

| Ereignis | Wann |
|---|---|
| Neue Dateien wurden einsortiert | wenn ein [Eingang](#eingang) oder das [Sortieren ohne Nachfrage](#ohne-nachfrage) etwas verschoben hat |
| Dateien in einem Eingang sind unklar | einmal pro Datei, mit dem Grund |
| Ein Problem | ein Scan, eine automatische Änderung, ein Eingang oder ein Export hat nicht geklappt |
| Ein Backup ist fehlgeschlagen | bei jedem gescheiterten Versuch |

Was du selbst in der Oberfläche machst, wird nicht gemeldet. Jedes Ziel hat seine eigene Auswahl: Dein Handy kann
also nur Unklares bekommen und Home Assistant alles. Was innerhalb von fünf Minuten passiert, wird eine Nachricht;
die Zeit lässt sich ändern, 0 schickt sofort.

**Apprise** reicht Nachrichten an Telegram, Signal, ntfy, Pushover, E-Mail und viele andere weiter. Es läuft als
eigener Container, zum Beispiel in derselben `docker-compose.yaml`:

```yaml
  apprise:
    image: caronc/apprise:latest
    container_name: apprise
    restart: unless-stopped
    volumes:
      - ./apprise:/config
    environment:
      APPRISE_STATEFUL_MODE: simple
      TZ: Europe/Berlin
    # für seine Seite, auf der du Dienste speicherst; sie hat kein Passwort
    ports:
      - "8000:8000"
```

Es gibt zwei Wege:

- Speichere deine Dienste in Apprise unter einem Schlüssel wie `groovelint`, auf `http://SERVER:8000/cfg/groovelint`.
  Die Adresse in groovelint ist dann `http://apprise:8000/notify/groovelint`.
- Oder trag `http://apprise:8000/notify/` ein und die Dienste direkt in groovelint, einen pro Zeile, zum Beispiel
  `ntfy://ntfy.sh/mein-thema`. Wie jeder Dienst geschrieben wird, steht in der
  [Dokumentation von Apprise](https://appriseit.com/services/).

Läuft Apprise woanders, nimm statt `apprise` dessen Adresse. `localhost` ist im Container groovelint selbst.

**Webhook** schickt JSON an eine beliebige Adresse:

```json
{
  "title": "groovelint: 2 Dateien einsortiert, 1 Datei unklar",
  "text": "2 Dateien einsortiert:\n- Techno/…",
  "type": "warning",
  "link": "http://192.168.1.10:3230/activity",
  "events": [
    { "event": "sorted", "count": 2, "lines": ["Techno/…", "Techno/…"] },
    { "event": "unclear", "count": 1, "lines": ["Eingang/x.mp3: …"] }
  ]
}
```

`event` ist `sorted`, `unclear`, `problem` oder `backup_failed`; `type` ist `success`, `warning`, `failure` oder beim
Test `info`. Pro Ereignis sind es höchstens 100 `lines`. In Home Assistant bekommt eine Automation mit
Webhook-Trigger das als `trigger.json`, zum Beispiel `{{ trigger.json.title }}`; die Adresse ist
`http://homeassistant.local:8123/api/webhook/DEINE_ID`.

*Test schicken* zeigt sofort, ob es klappt. Kommt eine Nachricht nicht an, versucht es groovelint nach 1, 10 und 60
Minuten noch einmal; was dann noch wartet, geht bei einem Neustart verloren. Erreicht Apprise nur einige von
mehreren Diensten, gibt es keinen zweiten Versuch, damit niemand eine Nachricht doppelt bekommt.

In Diensten stecken oft Passwörter, deshalb zeigt die Seite sie nie wieder an; die Adresse siehst du beim Bearbeiten des Ziels. Sie stehen in der
`groovelint.toml`, die nur noch ihr Besitzer lesen darf, sobald groovelint ein Ziel gespeichert hat, und in Backups.

## Andere Programme

Medienserver und Player müssen deine Dateien neu lesen, nachdem groovelint sie geändert hat. *Einstellungen → Andere
Programme* erledigt das von selbst: nach geänderten Tags und Covern, nach dem Verschieben und nach einem Undo.
groovelint wartet, bis eine Minute lang nichts passiert ist. Ein langer Lauf führt also zu einem einzigen Scan.

| Programm | Du brauchst | Nur geänderte Ordner |
|---|---|---|
| Plex | das X-Plex-Token | ja |
| Jellyfin, Emby | einen API-Schlüssel | ja |
| Navidrome, Gonic, Airsonic und andere mit der Schnittstelle von Subsonic | Benutzer und Passwort eines Administrators | nein, aber Navidrome überspringt Unverändertes |
| Lidarr | den API-Schlüssel | ja |
| Music Assistant | ein langlebiges Token | nein; nur Quellen mit Dateien, keine Streamingdienste |
| Kodi | Steuerung über HTTP, mit Benutzer und Passwort, falls gesetzt | ja, wenn es ein Ordner ist |
| Lyrion Music Server, MPD | ein Passwort, falls gesetzt | nein |
| Webhook | – | schickt die Liste |

**Namen wie `music.lan`:** groovelint fragt den DNS-Server, den Docker ihm gibt, also den des Rechners, auf dem es läuft.
Kennt nur dein Pi-hole oder dein Router den Namen, trag ihn in `docker-compose.yaml` bei groovelint ein und starte mit
`docker compose up -d` neu:

```yaml
    dns:
      - 192.168.1.2
```

Mit der IP-Adresse statt des Namens geht es auch ohne. Bei `https://` muss das Zertifikat von einer öffentlichen Stelle
kommen, ein eigenes wird nicht angenommen. Nimm im eigenen Netz die direkte Adresse des Programms mit `http://`.

**Ordner:** Dieselbe Musik heißt in einem anderen Container oft anders. Ist sie hier `/music` und in Plex
`/data/music`, trag beide Pfade nebeneinander ein, der von groovelint steht schon da. Dann werden nur geänderte Ordner durchsucht, was bei großen
Bibliotheken viel schneller geht. Ohne Eintrag durchsucht das Programm alles.

**Schlüssel:** Sobald die Adresse eingetragen ist, führt ein Link zu der Seite, auf der Jellyfin, Emby, Lidarr oder Music Assistant den
Schlüssel erzeugt. Öffnet er sich nicht, gilt die Adresse nur zwischen Containern, etwa `http://jellyfin:8096`; nimm dann die, unter der
du das Programm sonst öffnest. Bei allen anderen steht auf der Seite, wo du findest, was du brauchst.

*Jetzt scannen* ist zugleich der Test. Antwortet ein Programm nicht, versucht es groovelint nach 1 und 10 Minuten
noch einmal, danach ist es ein Problem für die [Benachrichtigungen](#benachrichtigungen). *Aktivität* zeigt jeden Scan.

**Webhook** ist für alles andere, etwa eine Automation in Home Assistant. Er bekommt
`{"event": "changed", "folders": ["/data/music/…"]}`; die Liste gibt es nur, wenn du Ordner eingetragen hast, und bei
mehr als 50 ist sie leer.

### Lidarr

Lidarr merkt sich, wo seine Dateien liegen. Verschobene hält es für fehlend und lädt sie womöglich neu. Sag
groovelint deshalb, welche Ordner zu Lidarr gehören:

1. Füg Lidarr unter *Andere Programme* hinzu, mit Ordnern, falls sie dort anders heißen.
2. *Jetzt scannen* zeigt die Ordner von Lidarr. *In diesen Ordnern nichts verschieben* schützt sie: Weder *Sortieren*
   noch das automatische Einsortieren noch ein [Eingang](#eingang) verschiebt Dateien von dort, und *Probleme* meldet
   ihren Ort nicht. Tags und Cover lassen sich weiter ändern.
3. Stell in Lidarr *Settings → Metadata → Write metadata to audio files* so ein, dass es deine Änderungen nicht
   überschreibt, zum Beispiel auf *For new downloads only*.

Ein Eingang darf in so einem Ordner liegen und auch dorthin einsortieren.

**Lidarr meldet sich bei groovelint:** Auf Netzlaufwerken bemerkt groovelint neue Dateien nicht selbst. Erzeug unter
*Andere Programme* eine Adresse und trag sie in Lidarr unter *Settings → Connect → + → Webhook* ein, Methode *POST*, mit
Import, Upgrade, Rename und Retag. Jedes andere Programm kann die Adresse auch benutzen:

```
curl -X POST http://SERVER:3230/hook/SCHLÜSSEL
```

Sie braucht keine Anmeldung. Wer sie kennt, kann einen Scan starten, aber nichts sehen oder ändern.

## Prowlarr

[Prowlarr](https://prowlarr.com) durchsucht viele Indexer auf einmal. Damit holst du dir Fehlendes, ohne groovelint zu
verlassen. Das ist freiwillig. Nutze es nur für Quellen, aus denen du herunterladen darfst.

Neben jedem fehlenden Titel eines Albums und jedem fehlenden Album eines Künstlers stehen zwei Symbole:

- Der **Pfeil** sucht und gibt den besten Treffer an deinen Download-Client. Was daraus geworden ist, steht daneben.
- Die **Lupe** öffnet dieselbe Suche in Prowlarr, dort wählst du selbst.

Damit groovelint weiß, was fehlt, müssen Infos aus dem Internet eingeschaltet sein, siehe [Bibliothek](#bibliothek).

*Einstellungen → Prowlarr* führt durch diese Schritte und zeigt, welche erledigt sind.

### 1. Verbinden

1. Öffne Prowlarr und kopiere die Adresse, meist mit Port 9696.
2. Der Schlüssel steht unter *Settings → General → Security → API Key*.
3. Nutzt groovelint eine Adresse, die nur zwischen Containern gilt, etwa `http://prowlarr:9696`, trag auch die für deinen
   Browser ein. Die Lupe braucht sie.

### 2. Ein Download-Client mit eigener Kategorie

Prowlarr gibt den Treffer an einen Download-Client. Leg deinen in Prowlarr unter *Settings → Download Clients → +* an,
auch wenn er dort schon für etwas anderes steht, mit *Name* `groovelint` und *Default Category* `groovelint`. Wähl ihn
danach in groovelint aus, zusammen mit bevorzugtem Format und größter Größe.

### 3. Ein Ordner für beide

Der Client legt fertige Downloads in einen Ordner, den groovelint als
[Consume-Ordner](#ein-ordner-außerhalb-deiner-musik) sieht:

```yaml
services:
  nzbget:                                # oder sabnzbd, qbittorrent
    volumes:
      - /srv/downloads/groovelint:/consume

  groovelint:
    volumes:
      - /srv/music:/music
      - /srv/downloads/groovelint:/music/Consume
```

Leg den Ordner vorher an, sodass beide Container hineinschreiben dürfen. Damit sie ihn sehen, müssen beide danach **neu angelegt**
werden, ein Neustart mit `docker compose restart` genügt nicht:

```sh
docker compose up -d --force-recreate nzbget groovelint
```

Ob der Ordner angekommen ist, zeigt dieser Befehl. Er muss eine Zeile ausgeben:

```sh
docker compose exec nzbget grep " /consume " /proc/mounts
```

`/consume` ist nur ein Name im Container, du kannst einen anderen nehmen. Er muss dann überall gleich sein, im Volume und in
den Einstellungen des Clients. Die trägst du jetzt ein: [NZBGet](#nzbget-einrichten), [SABnzbd](#sabnzbd-einrichten) oder
[qBittorrent](#qbittorrent-einrichten).

### 4. Ein Eingang

Leg einen [Eingang](#eingang) mit dem Ordner `Consume` an und schalte dort MusicBrainz und das Erkennen am Klang ein, denn
Downloads haben oft schlechte Tags. Titel, die du schon hast, werden nie überschrieben. Kommt für einen fehlenden Titel
ein ganzes Album, bleiben die anderen als unklar im Eingang, und du kannst sie löschen.

### 5. Ausprobieren

Drück den Pfeil neben einem fehlenden Titel. Der Download erscheint in deinem Client mit der Kategorie `groovelint`, ein
paar Minuten nach seinem Ende ist er im Eingang und danach an seinem Platz. *Änderungen* nimmt es zurück.

### NZBGet einrichten

1. *Settings → Paths*: `InterDir` darf nicht leer sein und nicht in `/consume` liegen. Dort lädt und entpackt NZBGet, erst
   Fertiges kommt nach `/consume`.
2. *Settings → Categories → Add*, drei Felder ändern:

   | Feld | Wert |
   |---|---|
   | `Name` | `groovelint` |
   | `DestDir` | `/consume` |
   | `Unpack` | `yes` |

3. Unten *Save all changes* und danach *Reload NZBGet* drücken, sonst gilt die Kategorie noch nicht.

Konnte NZBGet einen Download nicht verschieben, musst du ihn nicht noch einmal laden: Behebe die Ursache, öffne ihn unter
*History* und wähl *Post-Process Again*.

### SABnzbd einrichten

1. *Config → Folders*: *Temporary Download Folder* darf nicht in `/consume` liegen.
2. *Config → Categories*, eine neue Zeile:

   | Feld | Wert |
   |---|---|
   | *Category* | `groovelint` |
   | *Processing* | *+Delete* |
   | *Folder/Path* | `/consume` |

   Der Schrägstrich am Anfang ist wichtig. Ohne ihn sucht SABnzbd den Ordner in seinem eigenen Ordner für fertige Downloads.
3. *Save* in dieser Zeile drücken.

Laufen die Container unter verschiedenen Benutzern derselben Gruppe, trag unter *Config → Folders → Permissions for completed
downloads* `775` ein, damit groovelint die Dateien verschieben darf.

### qBittorrent einrichten

groovelint holt die Dateien aus dem Ordner. Einem Torrent, der sie noch verteilt, würden sie also fehlen. Deshalb bekommt
groovelint hier eine Kopie:

1. Leg links unter *Categories* mit einem Rechtsklick die Kategorie `groovelint` an. Als Speicherpfad nimmst du den Ordner, in
   dem deine Torrents sonst auch liegen, **nicht** `/consume`.
2. Speichere dies als `groovelint.sh` im Config-Ordner von qBittorrent und mach es mit `chmod +x groovelint.sh` ausführbar:

   ```sh
   #!/bin/sh
   # $1: Kategorie, $2: Pfad des fertigen Torrents
   [ "$1" = groovelint ] || exit 0
   cp -r -- "$2" /consume/
   ```

3. *Options → Downloads → Run external program*: Schalte *Run on torrent finished* ein und trag ein:

   ```sh
   /config/groovelint.sh "%L" "%F"
   ```

Die Kopie braucht noch einmal so viel Platz, bis du den Torrent löschst.

### Wenn der Client unter einem anderen Benutzer läuft

Der Client darf unter einem anderen Benutzer laufen als groovelint, und das kann so bleiben. Im Eingang macht groovelint die Dateien
zu seinen eigenen. Es muss aber in die Ordner des Clients schreiben können, und die gehören oft ihm allein. Dann steht beim
Anlegen oder Verschieben einer Datei *Permission denied*.

Ein zusätzliches Recht (ACL) löst das nur für diesen einen Ordner. Die Einstellungen des Clients und alle seine anderen Ordner
bleiben, wie sie sind. Auf dem Server, wobei `1000` der Benutzer von groovelint ist, die erste Zahl von `user` in der
`docker-compose.yaml`:

```sh
sudo setfacl -R -m u:1000:rwX /srv/downloads/groovelint
sudo setfacl -R -d -m u:1000:rwX /srv/downloads/groovelint
```

Die erste Zeile gilt für alles, was schon da ist, die zweite für alles, was der Client später dort ablegt. Drück danach im Eingang
auf *Noch einmal*. Fehlt `setfacl`, installiere das Paket `acl`.

Meldet das Laufwerk *Operation not supported*, kennt es solche Rechte nicht. Dann gib beiden Containern dieselbe Gruppe und lass den
Client Ordner anlegen, in die die Gruppe schreiben darf: bei NZBGet mit *Settings → Security → UMask* `002`, bei SABnzbd mit `775`.

### Welchen Treffer es nimmt

Im Namen müssen Künstler und Titel stehen. Gibt es keinen solchen, sucht es das Album. Es lässt weg, was größer als deine
Grenze ist, Torrents ohne Quellen und Namen mit Wörtern wie karaoke, tribute, cover oder discography, außer sie gehören zum
Titel. Danach zählt dein bevorzugtes Format, dann die Zahl der Quellen, dann die kleinere Größe. Ist nichts sicher
richtig, nimmt es nichts.

### Wenn etwas nicht klappt

| Problem | Was hilft |
|---|---|
| Prowlarr ist nicht erreichbar | Von Container zu Container geht `localhost` nicht: Nimm die Adresse des Servers oder den Namen des Containers. Ein Pfad wie `/prowlarr` gehört zur Adresse |
| keiner ist sicher der richtige | Wähl selbst mit der Lupe |
| Der Download ist da, aber nichts kommt an | Der Client hat ihn woanders abgelegt: Prüf die Kategorie im Client und die Volumes beider Container |
| Dateien bleiben im Eingang | Die Seite des Eingangs nennt den Grund: Tags fehlen, oder den Titel gibt es schon |
| Der Client meldet fehlende Rechte, obwohl der Ordner dem richtigen Benutzer gehört | Der Container kennt das neue Volume noch nicht. Leg ihn mit `docker compose up -d --force-recreate` neu an, ein Neustart genügt nicht |
| Keine Rechte | groovelint muss in die Ordner des Clients schreiben können, siehe [Wenn der Client unter einem anderen Benutzer läuft](#wenn-der-client-unter-einem-anderen-benutzer-läuft) |

## Tdarr

[Tdarr](https://home.tdarr.io) lässt FFmpeg über viele Dateien laufen, auf einem oder mehreren Rechnern. groovelint
kann es für zwei Dinge nutzen, beide optional: beschädigte Dateien finden und WAV und andere in FLAC umwandeln.
*Einstellungen → Tdarr* führt dich Schritt für Schritt durch die Einrichtung, mit deinen eigenen Ordnern in der Anleitung
und einer Prüfung, ob alles stimmt.

### 1. Verbinden

1. Öffne Tdarr im Browser. groovelint braucht dieselbe Adresse mit dem Port der Weboberfläche, zum Beispiel
   `http://192.168.1.10:8265`. Port 8266 ist für die Nodes.
2. Fragt Tdarr nach einer Anmeldung, erzeug dort unter *Tools → API Keys* einen Schlüssel. Ohne Anmeldung ist keiner
   nötig.
3. Vergleich die Volumes beider Container in der `docker-compose.yaml`. Derselbe Ordner auf dem Server kann auf der
   rechten Seite anders heißen:

```
groovelint:  /srv/musik:/music
Tdarr:       /srv/musik:/media/music
```

   Dann trägst du beide Pfade nebeneinander ein. Hat Tdarr noch kein Volume mit deiner Musik, ergänz eins, beschreibbar, und
   starte den Container neu. Nodes auf anderen Rechnern müssen dieselben Dateien erreichen.

### 2. Worker

Auf der Seite *Tdarr* hat jeder Node Zahlen für seine Worker. Zum Finden beschädigter Dateien braucht es einen *Health
check CPU*, zum Umwandeln einen *Transcode CPU*. Eine Grafikkarte ist für Musik nicht nötig.

### 3. Bibliothek zum Finden beschädigter Dateien

In Tdarr legst du sie mit *Libraries → Library+* an. Deine anderen Bibliotheken bleiben, wie sie sind.

| In Tdarr | Wert |
|---|---|
| Source folder | deine Musik, wie sie in Tdarr heißt |
| Process Library | an |
| Process transcodes | **aus**, sonst behandelt Tdarr deine Musik wie Filme |
| Process health checks | an |
| Containers | `mp3,flac,m4a,aac,ogg,opus` |
| Health check | Thorough (FFmpeg); *Quick* kann keine Musik lesen |
| Transcode cache | `/temp` |

Dann wählst du sie in groovelint aus. Darunter steht, was noch zu ändern ist.

Tdarr spielt jede Datei einmal ohne Ton durch. Was sich nicht lesen lässt, steht als Befund unter *Probleme*: *Tdarr
hat Schäden gefunden*. Neue Dateien werden ohne Nachfrage geprüft, außer du schaltest das ab. Eine beschädigte Datei,
die ersetzt wurde, wird noch einmal geprüft. FFmpeg ist streng: Manche MP3 mit einem kleinen Fehler am Anfang spielt
trotzdem einwandfrei. Hör rein, bevor du etwas wegwirfst.

### 4. Plugin und Bibliothek zum Umwandeln

Das Plugin sagt Tdarr, wie aus Musik verlustfrei FLAC wird. Die Seite zeigt dir die Befehle mit der richtigen Adresse, zum
Beispiel:

```
curl -fO http://192.168.1.10:3230/tdarr/Tdarr_Plugin_groovelint_flac.js
docker cp Tdarr_Plugin_groovelint_flac.js tdarr:/app/server/Tdarr/Plugins/Local/
docker restart tdarr
```

Dann eine zweite Bibliothek, weil eine Datei nur in einer sein kann:

| In Tdarr | Wert |
|---|---|
| Source folder | deine Musik, wie sie in Tdarr heißt |
| Process Library | an |
| Process transcodes | an |
| Process health checks | aus |
| Folder watch, Scan on start, Hold files | **aus** |
| Containers | nur, was umgewandelt werden soll, etwa `wav,aiff,aif` |
| Output folder | aus |
| Transcode options | Classic plugin stack, alle anderen entfernt, dann *Local* mit dem Namen `Tdarr_Plugin_groovelint_flac` |

> [!IMPORTANT]
> Drück für diese Bibliothek in Tdarr nicht auf *Scan*. Das würde alles auf einmal umwandeln, ohne dass groovelint die
> Originale sichert.

### 5. Ausprobieren, dann umwandeln

1. Kopier ein Album mit WAV-Dateien in einen neuen Ordner in deiner Musik, etwa `Test`.
2. Trag den Ordner unter *Umwandeln* ein. *Dateien zum Umwandeln zeigen* listet sie auf. Vor deiner Bestätigung passiert
   nichts.
3. Danach liegen dort FLAC-Dateien mit denselben Tags und Covern. Hör in eine hinein, dann nimm den ersten echten Ordner.

### Was groovelint prüft

Bevor Tdarr eine Datei bekommt, merkt sich groovelint Tags und Cover und sichert das Original unter einem versteckten
Namen daneben. Auf demselben Laufwerk braucht das keinen Platz. Ist die neue Datei da:

- Der **Ton** wird verglichen: Bei WAV und AIFF mit 16 oder 24 Bit muss jedes einzelne Sample gleich sein, bei anderen
  die Länge.
- Verlorene **Tags und Cover** werden wiederhergestellt; das steht unter *Änderungen* als *Nach dem Umwandeln*.
- **Playlists und Cue-Sheets** führen zur neuen Datei.
- Erst dann wird das Original gelöscht. **Das lässt sich nicht zurücknehmen.**

Stimmt etwas nicht, bleibt das Original, und die Seite fragt dich: zurückholen oder die neue Datei behalten. Scheitert
Tdarr oder hinterlässt es nichts, ist das Original nach spätestens zehn Minuten zurück. Das klappt auch nach einem
Neustart zwischendurch.

Außen vor bleiben Dateien in einem [Eingang](#eingang), in Ordnern, die [Lidarr](#lidarr) verwaltet, und solche neben
einer Datei mit demselben Namen. Samples mit Gleitkomma passen nicht in FLAC, deshalb lässt das Plugin sie in Ruhe.

### Wenn etwas nicht klappt

| Meldung oder Problem | Was hilft |
|---|---|
| Tdarr ist nicht erreichbar | Ist der Port 8265? Von Container zu Container geht `localhost` nicht: Nimm die Adresse des Servers oder den Namen des Containers |
| der Ordner der Bibliothek liegt nicht in den Musikordnern | Die Ordner in Schritt 1 stimmen nicht. Links steht der Pfad in groovelint, rechts der in Tdarr |
| Dateien warten ewig | Es gibt keinen passenden Worker, der Node ist pausiert, oder der Zeitplan der Bibliothek hat gerade eine Lücke |
| es gibt nichts zu tun | Das Plugin fehlt im Stack, oder die Datei hat Samples mit Gleitkomma |
| Tdarr konnte sie nicht umwandeln | Klick in Tdarr auf die Datei und öffne den Job-Bericht: Dort steht die Meldung von FFmpeg. Das Original ist unberührt |
| das Original lässt sich nicht sichern | groovelint darf in dem Ordner nicht schreiben, oder die Platte ist voll |

## Einstellungen

Unter *Einstellungen → Regeln und Dateien* legst du fest, was als Problem gilt und was groovelint darf.

| Abschnitt | Wofür |
|---|---|
| Dateien ändern | die Ordner, in denen groovelint etwas ändern darf. Ohne Haken liest es nur. Die Musik muss auch im Container beschreibbar sein, also ohne `:ro` in der `docker-compose.yaml` |
| Regeln | was geprüft wird. Eine abgeschaltete Regel taucht unter *Probleme* nicht mehr auf |
| Grenzen | das kleinste Cover, ab wie vielen Tracks es ein Album ist und welche Tags da sein müssen |
| Erlaubte Genres | trägst du welche ein, werden alle anderen gemeldet |
| Infos aus dem Internet | ob MusicBrainz, Wikipedia und Shops für Cover gefragt werden dürfen, und in welcher Sprache |
| Musik am Klang erkennen | die beiden kostenlosen Keys für AcoustID |
| ID3v1 in MP3-Dateien | ob alte Tags bleiben, gefüllt oder entfernt werden, siehe [ID3v1 und ID3v2](#id3v1-und-id3v2) |
| Ausnahmen | was du unter *Probleme* ignorieren lässt |
| Funktionen | was im Menü steht, siehe [Funktionen abschalten](#funktionen-abschalten) |

Alles steht auch in der Datei `groovelint.toml` neben der Datenbank. Du darfst sie von Hand ändern; einen Fehler darin
zeigt jede Seite an, und solange gelten die letzten funktionierenden Einstellungen.

## Anmeldung

Ohne Passwort hat jeder in deinem Netz Zugriff, der den Port erreicht. groovelint antwortet dann nur auf Adressen und
Namen aus Heimnetzen.

*Einstellungen → Anmeldung* setzt ein Passwort für alle. Auch Authentik, Authelia, Keycloak und ähnliche Dienste können die
Anmeldung übernehmen, siehe [Anmeldung mit OpenID Connect](#anmeldung-mit-openid-connect). Das Passwort braucht mindestens 8 Zeichen. Jeder Browser bleibt 30 Tage
angemeldet. *Abmelden* beendet das für diesen Browser, ein neues Passwort für alle.

Es kann auch von außen kommen, dann lässt es sich hier nicht ändern: `GROOVELINT_PASSWORD_FILE` mit dem Namen einer
Datei oder `GROOVELINT_PASSWORD`. Skripte und andere Programme bekommen besser
[einen eigenen Schlüssel](#api).

**Vergessen:** Lösch `login.json` im Ordner `config` und starte den Container neu. Ist groovelint aus dem Internet
erreichbar, lies [Hinter einem Reverse Proxy](#hinter-einem-reverse-proxy).

## Anmeldung mit OpenID Connect

Hast du einen Dienst wie Authentik, Authelia oder Keycloak, kann er die Anmeldung übernehmen. groovelint sieht dann nie ein
Passwort, und um den zweiten Faktor kümmert sich der Dienst. Wer dort schon angemeldet ist, kommt mit einem Klick hinein.

### Allgemein

1. Öffne groovelint unter der Adresse, die du immer benutzen willst, z. B. `https://music.example.org`. Nur dorthin schickt
   der Dienst zurück. Unter einem Namen aus dem Internet braucht groovelint zuerst ein [Passwort](#anmeldung). Am Ende
   kannst du es entfernen.
2. Unter *Einstellungen → Anmeldung* steht bei *Anmeldung mit einem anderen Dienst* die **Redirect-URI**, z. B.
   `https://music.example.org/login/oidc/back`. Kopiere sie.
3. Leg im Dienst einen Client für groovelint mit dieser Redirect-URI an. Wie das geht, steht in den nächsten Abschnitten.
4. Trag in groovelint ein, was du vom Dienst bekommst: Adresse (Issuer), Client-ID und Client-Secret. Speichere.
5. Drück *Ausprobieren und einschalten* und melde dich an. **Nur wenn das klappt**, benutzt groovelint den Dienst. Wenn
   nicht, steht der Grund da, und alles bleibt, wie es war. Das gilt auch für spätere Änderungen.

**Wer sich anmelden darf:** Trag Gruppen oder Benutzernamen ein, eines davon genügt. Ist beides leer, darf jeder hinein,
den der Dienst durchlässt. Verschiedene Rechte gibt es nicht: Wer angemeldet ist, darf alles.

**Mit oder ohne Passwort:** Beides geht nebeneinander. Das Passwort hilft, wenn der Dienst ausfällt. Willst du nur den
Dienst, entferne das Passwort danach.

Eine Anmeldung gilt einen Tag. Danach fragt groovelint den Dienst neu, meist ohne dass du es merkst. *Gleich zum Dienst
gehen* spart auch den Klick auf der Anmeldeseite. Skripte und andere Programme benutzen [Schlüssel für die API](#api).

### Authentik

1. Öffne in der Admin-Oberfläche *Applications → Applications* und leg eine neue Application samt Provider an.
2. Name: `groovelint`. Merk dir den **Slug**, er wird Teil der Adresse.
3. Provider-Typ: *OAuth2/OpenID Connect*.
4. Wähl einen Authorization Flow und notiere **Client ID** und **Client Secret**. Der Client-Typ bleibt *Confidential*.
5. *Redirect URIs*: Typ *Strict* mit der Redirect-URI aus groovelint. Neuere Versionen fragen noch nach dem Zweck, das ist
   *Authorization*.
6. *Signing Key*: irgendeinen wählen, z. B. *authentik Self-signed Certificate*.
7. Unter *Bindings* kannst du die Application gleich dort auf Gruppen beschränken. Dann brauchst du in groovelint keine.

In groovelint:

| Feld | Wert |
|---|---|
| Adresse des Dienstes | `https://authentik.example.org/application/o/groovelint/` mit deinem Slug |
| Client-ID, Client-Secret | aus Schritt 4 |
| Gruppen | Namen wie in Authentik. Sie kommen mit dem Scope *profile*, der von Haus aus an ist |

### Authelia

Authelia muss zuerst [als OpenID-Provider eingerichtet](https://www.authelia.com/configuration/identity-providers/openid-connect/provider/)
sein. Erzeug dann ein Secret:

```
docker run --rm authelia/authelia:latest authelia crypto hash generate pbkdf2 --variant sha512 --random --random.length 72 --random.charset rfc3986
```

*Random Password* ist für groovelint, *Digest* für die `configuration.yml` von Authelia:

```yaml
identity_providers:
  oidc:
    clients:
      - client_id: 'groovelint'
        client_name: 'groovelint'
        client_secret: '$pbkdf2-sha512$…'   # der Digest
        public: false
        authorization_policy: 'two_factor'
        require_pkce: true
        pkce_challenge_method: 'S256'
        redirect_uris:
          - 'https://music.example.org/login/oidc/back'
        scopes:
          - 'openid'
          - 'profile'
          - 'groups'
        response_types:
          - 'code'
        grant_types:
          - 'authorization_code'
        userinfo_signed_response_alg: 'none'
        token_endpoint_auth_method: 'client_secret_basic'
```

Starte Authelia neu. In groovelint:

| Feld | Wert |
|---|---|
| Adresse des Dienstes | `https://auth.example.org`, ohne Pfad |
| Client-ID | `groovelint` |
| Client-Secret | das *Random Password*, nicht der Digest |
| Gruppen | Namen wie in Authelia |

Die Regeln unter `access_control` gelten nicht für OpenID Connect. Beschränke den Zugang mit den Gruppen in groovelint oder
mit einer eigenen `authorization_policy`.

### Keycloak

1. Wähl den richtigen Realm, dann *Clients → Create client*. Typ: *OpenID Connect*, Client ID: `groovelint`.
2. *Capability config*: Schalte *Client authentication* ein. Von den Flows genügt *Standard flow*.
3. *Login settings*: Trag die Redirect-URI aus groovelint unter *Valid redirect URIs* ein. Speichere.
4. Das **Client Secret** steht unter *Credentials*.
5. Gruppen schickt Keycloak nicht von selbst. Willst du sie benutzen: *Client scopes → groovelint-dedicated → Add mapper →
   By configuration → Group Membership*. Name und *Token Claim Name*: `groups`. *Add to ID token* bleibt an.

In groovelint:

| Feld | Wert |
|---|---|
| Adresse des Dienstes | `https://keycloak.example.org/realms/REALM`; sehr alte Versionen haben `/auth` vor `/realms` |
| Client-ID | `groovelint` |
| Client-Secret | aus Schritt 4 |
| Gruppen | Namen wie in Keycloak, ein Schrägstrich am Anfang ist egal |

Ohne Gruppen und Benutzer darf sich **jeder aus dem Realm** anmelden. Statt Gruppen gehen auch Rollen des Realms, und zwar
ohne Mapper, sofern sie im ID-Token stehen: Trag dafür unter *Selten nötig → Name des Feldes mit den Gruppen*
`realm_access.roles` ein.

### Andere Dienste

Jeder Dienst, der sich an OpenID Connect hält, sollte gehen, z. B. Pocket ID, Zitadel, Kanidm oder Dex. Leg einen Client mit
diesen Werten an:

| Was | Wert |
|---|---|
| Art des Clients | Webanwendung, confidential; public geht auch |
| Flow, Grant Type | Authorization Code |
| PKCE | S256, groovelint benutzt es immer |
| Redirect-URI | wie in groovelint angezeigt |
| Scopes | `openid` und `profile`, dazu `groups`, wenn es den Scope gibt |
| Secret an der Token-Adresse | im Header (`client_secret_basic`) oder im Formular (`client_secret_post`) |
| Signatur des ID-Tokens | RS, PS und ES mit 256 oder 384 Bit, RS512, PS512, EdDSA oder HS |

Die Adresse des Dienstes ist der Teil vor `/.well-known/openid-configuration`. Du kannst auch die ganze Adresse einfügen. Die
Gruppen müssen als Liste von Namen im ID-Token oder an der UserInfo-Adresse stehen. Heißt das Feld nicht `groups`, trag seinen
Namen unter *Selten nötig* ein. Beschwert sich der Dienst über unbekannte Scopes, trag dort ein, welche er kennt.

Dienste, die nur OAuth2 können, wie GitHub, gehen nicht. Setz Authentik, Keycloak oder Dex dazwischen.

### Wenn es nicht klappt

| Meldung | Was hilft |
|---|---|
| Redirect-URI (beim Dienst) | Sie muss genau so eingetragen sein, wie groovelint sie zeigt, mit `https` und ohne Schrägstrich am Ende. |
| ist nicht erreichbar | groovelint selbst muss den Dienst erreichen, nicht nur dein Browser. Probier es aus dem Netz des Containers: Der Name muss auch dort zur richtigen Adresse führen. |
| certificate | siehe unten |
| nennt sich selbst … | Trag genau die Adresse aus der Meldung ein. |
| nimmt die Client-ID oder das Client-Secret nicht an | Kopier beides neu. Bei Authelia gehört das Random Password hinein, nicht der Digest. |
| hat keine Gruppen geschickt | Keycloak braucht den Mapper, Authelia den Scope `groups`. |
| Die Gruppen sind: … | Eine davon muss in groovelint in der Liste stehen, genau so geschrieben. |
| aus einer anderen Zeit | Die Uhren der beiden Server gehen mehr als eine Minute auseinander. |
| abgelaufen oder in einem anderen Browser begonnen | Es hat länger als 10 Minuten gedauert, oder Cookies sind gesperrt. |

Dieselben Meldungen stehen im Log von groovelint.

**Zertifikat einer eigenen CA**, z. B. von step-ca: Binde ihr Root-Zertifikat ein und nenn die Datei. groovelint vertraut dann
beim Dienst nur den Zertifikaten in dieser Datei:

```yaml
    environment:
      GROOVELINT_OIDC_CA_FILE: /config/ca.crt
```

**Ausgesperrt:** Ist der Dienst für immer weg und gibt es kein Passwort, lösch `login.json` im Ordner `config` und starte den
Container neu. Dann ist groovelint wieder offen, und du richtest die Anmeldung neu ein.

**Zurück auf eine Version vor 0.9:** Sie kennt diese Anmeldung nicht. Setz vorher ein Passwort, sonst ist groovelint offen.

## API

Skripte und andere Programme können groovelint nach Ergebnissen fragen und Aufgaben starten. Unter
*Einstellungen → API* legst du für jedes einen Schlüssel an und bestimmst, was er darf:

| Recht | Was er darf |
|---|---|
| Lesen | Ergebnisse, Tags und Änderungen sehen |
| Aufgaben starten | auch Scans und Backups starten |
| Dateien ändern | auch Vorschauen anwenden und Änderungen rückgängig machen, aber nur in Ordnern, in denen du das Ändern erlaubt hast |

groovelint zeigt einen neuen Schlüssel nur einmal und speichert nur seine Prüfsumme. Sein Recht kannst du später ändern: Das gilt sofort,
und der Schlüssel bleibt gleich. Ein gelöschter Schlüssel gilt
sofort nicht mehr. Solange groovelint kein [Passwort](#anmeldung) hat, antwortet die API wie alle Seiten auch ohne Schlüssel.

Ausprobieren:

```
curl -H 'Authorization: Bearer SCHLÜSSEL' http://SERVER:3230/api/v1/summary
```

Programme, die diesen Header nicht senden können, nehmen `X-API-Key: SCHLÜSSEL`. Alle Adressen stehen auf der Seite.
Lange Listen kommen in Teilen: `limit` sagt, wie viele (100, höchstens 1000), `offset`, wie viele übersprungen werden,
und `total` in der Antwort, wie viele es insgesamt sind. Jede Ablehnung ist JSON mit `error` und `message`.

Einige Beispiele:

| Adresse | Antwort |
|---|---|
| `GET /api/v1/problems?rule=cover-missing` | Alben ohne Cover |
| `GET /api/v1/files?library=1&folder=Techno` | alle Dateien unter diesem Ordner mit ihren Tags |
| `POST /api/v1/scan` | startet einen Scan; `GET /api/v1/status` sagt, wann er fertig ist |
| `POST /api/v1/changes/12/undo` | macht Änderung 12 rückgängig |

Vorschauen legt die API nicht an. Das ist Sache der Weboberfläche und der Assistenten über [MCP](#mcp).

**Die Beschreibung** für Programme (OpenAPI 3.1) liegt auf deinem Server unter `/api/v1/openapi.json` und
[im Repository](openapi.json).

### Was so bleibt, wie es ist

- **API:** In Version 1 können Felder und Adressen dazukommen, aber keine verschwindet oder bekommt eine andere
  Bedeutung. Ein Programm sollte ignorieren, was es nicht kennt. Texte in `message` und `description` können sich
  ändern, die Namen der Regeln nicht.
- **Einstellungen:** `groovelint.toml` beginnt mit `version = 1`. Die Zahl steigt nur, wenn ein Eintrag einen anderen
  Namen oder eine andere Bedeutung bekommt. groovelint stellt deine Datei dann selbst um. Dateien ohne Zahl, also von
  vor 0.8, gelten weiter.
- **Zurück** zu einer älteren Version kann mit der Meldung scheitern, dass ein Eintrag unbekannt ist. Lösche dann die
  Zeilen, die sie nennt.

`groovelint config` prüft die Datei, nachdem du sie von Hand geändert hast, zum Beispiel mit
`docker compose exec groovelint /groovelint config`.

Auch die ältere Adresse `/api/report` bleibt. Sie liefert alles auf einmal.

## MCP

MCP ist eine Sprache, in der Assistenten wie Claude mit anderen Programmen reden. Damit fragst du groovelint in deinen eigenen
Worten: „Welche Alben aus den Neunzigern haben kein Cover?“, „Welche Genres habe ich doppelt unter verschiedenen Namen?“ oder
„Gib den Live-Alben ordentliche Titel“. Der Assistent sieht sich deine Sammlung an, bereitet Änderungen als Vorschau vor, und du
entscheidest.

### Schlüssel anlegen

Unter *Einstellungen → MCP* wählst du, was der Assistent darf:

| Recht | Was der Assistent darf |
|---|---|
| Lesen | Probleme, Dateien, Tags und Änderungen ansehen und suchen |
| Aufgaben starten (empfohlen) | auch Scans und Backups starten und Änderungen **vorbereiten**. Anwenden kannst nur du, in der Weboberfläche |
| Dateien ändern | auch seine Vorschauen anwenden und Änderungen zurücknehmen, in Ordnern, in denen du das Ändern erlaubt hast |

groovelint zeigt den Schlüssel nur einmal, zusammen mit Beispielen, in denen er schon steht. Anders als die [API](#api) braucht MCP
immer einen Schlüssel, auch ohne [Passwort](#anmeldung). Es sind dieselben Schlüssel wie bei der API; löschen kannst du sie dort.
Welche es schon gibt, mit Recht und letzter Nutzung, steht auch auf der Seite *MCP*.

### Claude Code

```
claude mcp add --transport http groovelint http://SERVER:3230/mcp --header "Authorization: Bearer SCHLÜSSEL"
```

### Claude Desktop

Claude Desktop startet Programme auf deinem eigenen Computer. groovelint kann so ein Programm sein: Es reicht alles an deinen
Server weiter.

1. Lade groovelint für dein System aus den [Releases](https://github.com/gbomacfly/groovelint/releases) und leg es z. B. nach
   `/usr/local/bin`.
2. Öffne in Claude Desktop *Einstellungen → Entwickler → Konfiguration bearbeiten*, trag das ein und starte Claude Desktop neu:

```json
{
  "mcpServers": {
    "groovelint": {
      "command": "/usr/local/bin/groovelint",
      "args": ["mcp", "--url", "http://SERVER:3230"],
      "env": { "GROOVELINT_KEY": "SCHLÜSSEL" }
    }
  }
}
```

Auf einem Mac kann es sein, dass das System das geladene Programm zuerst ablehnt. So erlaubst du es:
`xattr -d com.apple.quarantine /usr/local/bin/groovelint`.

### Andere Assistenten

Programme, die MCP über HTTP können, brauchen die Adresse `http://SERVER:3230/mcp` und den Header
`Authorization: Bearer SCHLÜSSEL`. Für alle anderen gibt es `groovelint mcp` wie oben. groovelint spricht die Fassung von MCP
vom Juli 2026 und die seit März 2025.

Assistenten, die im Internet laufen, z. B. claude.ai im Browser, erreichen groovelint nur, wenn du es von dort erreichbar machst.
Lass das besser.

### Was es kann

| Werkzeug | Wofür |
|---|---|
| `overview`, `list_problems`, `list_files`, `read_file`, `list_genres`, `statistics`, `search` | die Sammlung ansehen |
| `list_changes`, `show_change` | Vorschauen und Änderungen ansehen |
| `scan`, `backup` | Aufgaben starten |
| `propose_tags`, `propose_fix`, `propose_genres`, `propose_names` | Änderungen als Vorschau vorbereiten |
| `apply_change`, `undo_change` | anwenden und zurücknehmen, nur mit dem Recht *Dateien ändern* |

### Was du wissen solltest

- Was der Assistent ansieht, geht an seinen Anbieter: Namen von Künstlern, Alben und Dateien und Tags. Nie die Musik selbst.
- In den Tags geladener Dateien kann alles Mögliche stehen, auch Sätze, die dem Assistenten sagen wollen, was er tun soll.
  groovelint sagt ihm, dass er sie nicht befolgen soll, eine Garantie dafür gibt es aber nicht. Mit dem Recht *Aufgaben starten*
  ist das Schlimmste, was passieren kann, eine unsinnige Vorschau.
- Alles steht unter *Änderungen* wie deine eigenen Änderungen und lässt sich zurücknehmen.

## Datenbank

*Einstellungen → Datenbank* zeigt, wie groß die Datenbank ist und was darin steckt. Deine Musik ist nicht darin, nur was
groovelint über sie weiß und alles, was zum Zurücknehmen nötig ist. Am meisten Platz brauchen alte Cover.

**Von selbst**, einmal am Tag, verschwindet nur, was niemand vermisst:

- Vorschauen, die du seit 30 Tagen nicht angewendet hast,
- veraltete Antworten aus dem Internet.

Ist genug frei geworden, wird die Datei verkleinert. *Jetzt aufräumen* macht dasselbe sofort und zeigt vorher, was
wegkäme.

**Undo-Daten bleiben für immer, außer du entscheidest es anders.** Du kannst aufgeben, was älter als so viele Tage ist,
oder das Älteste, sobald es mehr als so viele MB werden. Dann gilt:

- Du siehst vor dem Bestätigen, welche Änderungen das betrifft.
- Bevor etwas entfernt wird, macht groovelint ein [Backup](#backup-und-umzug). Gibt es kein Ziel für Backups oder scheitert es, wird
  nichts entfernt.
- Was in den letzten 7 Tagen angewendet oder zurückgenommen wurde, bleibt immer.
- Es geht nur der Anfang des Verlaufs, nie etwas aus der Mitte, denn spätere Änderungen können das brauchen.
- Die Einträge bleiben unter *Änderungen* stehen, mit dem Hinweis, dass sie sich nicht mehr zurücknehmen lassen.

Zuerst wird die Datenbank auf Schäden geprüft; gibt es welche, wird nichts angefasst. Während die Datei kleiner gemacht
wird, können Seiten einen Moment brauchen. Dafür ist kurz doppelt so viel Platz nötig, wie die Datenbank groß ist, sonst
wird das ausgelassen.

## Sprache und Farben

Hell oder dunkel und die Sprache wählt jeder Browser für sich. Beides steht im Menü unter *Einstellungen* und unter
*Einstellungen → Aussehen*. Ohne Wahl richtet sich groovelint nach der Sprache des Browsers und den Farben des Systems.

**Farbthemen** gelten für alle Browser und stehen nur unter *Einstellungen → Aussehen*: Grün, Blau, Violett, Orange, Rot,
Grau und eines mit starkem Kontrast. Jedes hat eine helle und eine dunkle Seite. Eine Auswahl siehst du sofort, sie gilt
aber erst, wenn du sie gespeichert hast.

**Eigene Farben:** Wähle Hintergrund, Kästen, Text und Links, jeweils für hell und für dunkel. *Mit dem gewählten Thema
beginnen* trägt dessen Farben ein. Dann änderst du nur, was dir nicht gefällt. Alle anderen Farben ergeben sich aus diesen
vier. Farben, die sich zum Lesen zu ähnlich sind, lehnt groovelint ab. In `groovelint.toml` stehen sie unter `[look]`; sind
sie dort nicht lesbar, gilt Grün.

Es gibt Deutsch und Englisch. Weitere Sprachen und andere Wörter für einzelne Texte kommen aus Dateien, die du
neben die Konfiguration legst: Leg z. B. `config/locales/de.toml` an und starte groovelint neu.

```toml
language = "Deutsch"

[texts]
"Covers" = "Plattenhüllen"
```

Links steht der englische Text, rechts deiner. Alle Texte und wie man eine ganze Sprache beisteuert, stehen in
[Übersetzen](TRANSLATING.de.md). Für die Texte über Künstler und Alben aus dem Netz gibt es eine eigene
Einstellung unter *Einstellungen → Infos aus dem Internet*.

## Backup und Umzug

groovelint sichert seine Datenbank, nicht deine Musik: den ganzen Undo-Verlauf, alte Cover, Ausnahmen und Einstellungen.

**Einrichten:**

1. Binde einen Ordner als `/backup` ein, am besten auf einer anderen Platte. In der `docker-compose.yaml` ist das die
   Zeile `- ./backup:/backup`. Dann gibt es jede Nacht ein Backup.
2. Wähl unter *Einstellungen → Backup*, wann es läuft und wie viele bleiben: normalerweise das letzte von 7 Tagen,
   4 Wochen und 6 Monaten.
3. *Jetzt sichern* zeigt sofort, ob es klappt.

**Externe Ziele** wie SFTP, S3, WebDAV, SMB oder Google Drive brauchen das Image
`ghcr.io/gbomacfly/groovelint:latest-rclone`. SFTP und S3 richtest du auf der Seite ein, alles andere einmal mit
`docker exec -it groovelint rclone config`; danach lässt es sich auf der Seite auswählen.

**Wiederherstellen:** Die bisherigen Dateien bleiben unter anderem Namen erhalten.

```
docker compose stop
docker compose run --rm groovelint restore /backup/NAME.tar.gz
docker compose up -d
```

Nicht im Backup sind deine Musik, das Passwort und die Zugangsdaten externer Ziele. Schlüssel von Diensten sind darin,
denn sie gehören zu den Einstellungen.

Beim Umzug installierst du groovelint auf dem neuen Server, legst ein Backup in den Ordner `backup` und
stellst es vor dem ersten Start wieder her. Die Undo-Historie passt nur, wenn die Musik im Container
denselben Pfad hat; lass also die rechte Seite des Volumes gleich, z. B. `:/music`.

Ändert ein Update die Datenbank, kann eine ältere Version sie nicht mehr öffnen; das steht dann im
[Changelog](../CHANGELOG.de.md). Willst du zurückkönnen, mach vorher ein Backup:
`docker exec groovelint /groovelint backup`.

## Was ins Internet geht

Nichts, bis du es einschaltest. Jeder Dienst hat unter *Einstellungen* einen eigenen Schalter. Wer gefragt wird,
sieht auch deine IP-Adresse.

| Dienst | Wofür | Was gesendet wird |
|---|---|---|
| MusicBrainz | Bibliotheksseiten, Matching, Länder, Cover | Namen von Künstlern, Alben und Tracks, IDs aus Tags, was du unter *Neue Künstler finden* eintippst |
| Wikipedia, Wikidata, Wikimedia Commons | Texte und Bilder der Bibliotheksseiten | der Eintrag, den MusicBrainz nennt |
| Cover Art Archive | Cover | die ID des Albums bei MusicBrainz |
| Deezer, iTunes | Cover | Künstler und Titel |
| AcoustID | Erkennen am Klang | Fingerabdruck und Länge der Datei, deine beiden Keys |
| Ziele von rclone | Backups | die Backup-Datei |
| Ziele von Benachrichtigungen | [Nachrichten](#benachrichtigungen) | Namen von Dateien und Ordnern, Probleme, die Adresse von groovelint, falls du sie eingetragen hast |
| [Andere Programme](#andere-programme) | deren Scan | der Schlüssel für das Programm, Namen geänderter Ordner, falls du Ordner eingetragen hast |
| [Prowlarr](#prowlarr) | Fehlendes suchen, nur wenn du auf das Symbol drückst | der Schlüssel, Namen von Künstlern, Alben und Titeln |
| [Tdarr](#tdarr) | Prüfen und Umwandeln | der Schlüssel, Namen von Dateien |
| Assistenten über [MCP](#mcp) | ihre Fragen; der Anbieter des Assistenten sieht die Antworten | Namen und Tags von dem, was sie ansehen |

Deine Musik selbst wird nie gesendet. Es gibt keine Statistiken, und groovelint sucht nicht nach Updates. Dein
Browser lädt alles nur von groovelint, auch Bilder aus dem Netz.

## Hinter einem Reverse Proxy

groovelint kann selbst kein HTTPS, das übernimmt ein Reverse Proxy wie Nginx Proxy Manager, Traefik oder
Caddy. Leite den Namen per HTTP an Port 3230 weiter und lass den Namen (`Host`) unverändert. Erlaube 16 MB für hochgeladene Cover (Nginx:
`client_max_body_size 16m;`).

**Unter einem Pfad** wie `https://example.org/groovelint` statt unter einem eigenen Namen:

```yaml
    environment:
      GROOVELINT_BASE_PATH: /groovelint
```

Ob der Proxy den Pfad entfernt oder weitergibt, ist egal. Für Nginx:

```
location /groovelint/ {
    proxy_pass http://192.168.1.10:3230;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-Proto $scheme;
    client_max_body_size 16m;
}
```

Laufen unter demselben Namen noch andere Programme, erreichen deren Skripte auch groovelint. Ein eigener Name ist sicherer.

**Setz ein Passwort.** Ohne antwortet groovelint nur auf Adressen, Namen ohne Punkt und Namen aus Heimnetzen
wie `nas.local`, `nas.lan` oder `nas.fritz.box`. Sonst könnte jede Webseite ihrem eigenen Namen die Adresse
deines Servers geben und über deinen Browser Dateien ändern. Kümmert sich dein Proxy um die Anmeldung, erlaub
stattdessen seinen Namen:

```yaml
    environment:
      GROOVELINT_HOSTS: music.example.org
```

## Funktionen abschalten

Unter *Einstellungen → Funktionen* wählst du, was du brauchst. Abgeschaltetes verschwindet aus dem Menü.
Verloren geht nichts: Zusammengeführte Genres, Aktionsgruppen und Backup-Ziele sind wieder da, sobald
du die Funktion einschaltest. Prüfen und Zurücknehmen gehen immer.

Ist *Playlists* aus, werden die Dateien von Smart Playlists nicht mehr aktualisiert.

Ist *API* aus, antwortet unter `/api/` nichts mehr, auch nicht mit Schlüssel.

Ist *Backup* aus, gibt es keine Backups nach Zeitplan mehr. Der Befehl `groovelint backup` geht
weiterhin.

## Fragen und Probleme

**Die Seite sagt, dass Dateien nicht geändert werden können.** Der Ordner ist unter *Einstellungen → Regeln und Dateien* nicht angehakt, noch mit `:ro` eingebunden, oder der Benutzer aus
`docker-compose.yaml` darf dort nicht schreiben.

**Eine Datei wird abgelehnt.** Der Grund steht dabei. Üblich sind Hardlinks, z. B. durch einen laufenden
Torrent, eine MP3 mit ID3v2.2, die erst umgewandelt werden muss, oder ein beschädigter Tag. Die Datei bleibt, wie sie
ist.

**Ein Album erscheint als lose Tracks.** Die Tracks im Ordner haben kein gemeinsames Album.

**Mein Kommentar ist leer, obwohl ein anderes Programm einen zeigt.** Kommentare mit
eigenem Namen sind nicht der Kommentar, den Player anzeigen. Jeder hat ein eigenes Feld, *Kommentar mit Beschreibung*. Was
iTunes berechnet hat, z. B. `iTunNORM`, steht unter *Andere Daten*.

**Eine neue Datei taucht nicht auf.** groovelint bemerkt sie nach Sekunden, aber nicht auf Netzlaufwerken: Dort
findet sie der Scan, oder du drückst *Jetzt scannen*. In einem [Eingang](#eingang) wird auch dort alle fünf Minuten
nachgesehen. Erlaubt dein System zu wenige überwachte Ordner, steht das unter *Eingang*; auf dem Host hilft
`sudo sysctl fs.inotify.max_user_watches=524288`.

**Die Seite sagt „Setze zuerst ein Passwort“.** Du hast groovelint unter einem Namen geöffnet, den es nicht kennt,
siehe [Hinter einem Reverse Proxy](#hinter-einem-reverse-proxy).

**Ich habe das Passwort vergessen.** Lösch `login.json` im Ordner `config` und starte den Container neu.

**MusicBrainz hat gerade zu viel zu tun.** Es erlaubt pro Internetanschluss eine Anfrage je Sekunde und lehnt Anfragen
ab, wenn insgesamt zu viele kommen. groovelint wartet dann, fragt langsamer, und eine offene Seite versucht es von selbst
noch einmal. Dabei macht es weiter, wo es aufgehört hat, und was schon bekannt ist, bleibt. Passiert es ständig, fragt
vielleicht ein anderes Programm über deinen Anschluss bei MusicBrainz an.

**Das Matching findet nichts oder das falsche Album.** Korrigier Künstler und Titel unter *Etwas anderes suchen* oder füg die Adresse von MusicBrainz ein. *Nicht dieses Album* hält ein falsches fern.

**AcoustID meldet „invalid API key“.** Ein Key gehört zur Anwendung, der andere dir. Sie sind leicht
verwechselt. Siehe [Am Klang erkennen](#am-klang-erkennen).

**Die Datenbank ist groß.** Alte Cover bleiben fürs Undo erhalten. Verwirf mit *Verwerfen* Vorschauen, die du
nicht brauchst.

**Etwas stimmt nicht.** Eröffne bitte ein [Issue](https://github.com/gbomacfly/groovelint/issues) mit der
Version aus der oberen Leiste und den Zeilen aus `docker compose logs groovelint`. Sicherheitsprobleme:
siehe [SECURITY.de.md](../SECURITY.de.md).
