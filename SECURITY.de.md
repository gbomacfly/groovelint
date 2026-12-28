# Sicherheit

[English](SECURITY.md) · **Deutsch**

## Ein Problem melden

Melde Sicherheitsprobleme bitte vertraulich, nicht als öffentliches Issue:
[Schwachstelle melden](https://github.com/gbomacfly/groovelint/security/advisories/new). Deutsch ist völlig in Ordnung.

Hilfreich sind die Version (sie steht in der Web-UI neben dem Namen), wie groovelint installiert ist und die Schritte, mit
denen es sich nachstellen lässt. Löst eine bestimmte Musikdatei oder ein Bild das Problem aus, häng es nur an, wenn du es
weitergeben darfst.

groovelint ist ein Freizeitprojekt, eine feste Antwortzeit gibt es daher nicht. Behoben wird ein Problem mit einer neuen
Version, der [Changelog](CHANGELOG.de.md) weist darauf hin.

## Unterstützte Versionen

Nur die neueste Version bekommt Korrekturen.

## Worauf du beim Betrieb achten solltest

- **Setz ein Passwort** unter *Einstellungen → Anmeldung*. Ohne Passwort kann jeder, der den Port erreicht, deine Bibliothek
  lesen und Dateien ändern, wo du das erlaubt hast.
- Stell groovelint nicht direkt ins Internet. Das Passwort hat keinen zweiten Faktor (ein Dienst mit OpenID Connect kann das),
  und es gibt kein HTTPS. Nimm für den Zugriff von außen ein VPN oder einen Reverse Proxy mit HTTPS.
- Dateien ändern ist aus, bis du es für einen Musikordner erlaubst. Willst du nur prüfen, binde die Musik nur lesend ein
  (`:ro`).
- Der Container braucht keine Root-Rechte: Lass ihn mit deinem eigenen Benutzer und deiner Gruppe laufen, wie in der
  [docker-compose.yaml](docker-compose.yaml).
- Im Konfigurationsordner liegen der Hash des Passworts (`login.json`) und die Zugangsdaten externer Backup-Ziele
  (`rclone.conf`). Beides ist in keinem Backup enthalten. rclone verschleiert Passwörter nur, es verschlüsselt sie nicht.
- Trag bei einem SFTP-Ziel den Host-Key ein. Ohne ihn merkt groovelint nicht, wenn sich ein anderer Rechner als dein Server
  ausgibt.
- `groovelint.toml` kann deine Schlüssel für AcoustID, Adressen für Benachrichtigungen sowie Schlüssel und Passwörter anderer
  Programme enthalten. Sobald groovelint so etwas gespeichert hat, darf nur noch der Besitzer die Datei lesen. Backups
  enthalten sie. Die Web-UI zeigt sie nie wieder an.
- `/hook/SCHLÜSSEL` braucht keine Anmeldung, aber einen zufälligen Schlüssel, den du erst anlegen musst. Damit lässt sich nur
  ein Scan starten.
- Jedes Programm bekommt seinen eigenen Schlüssel für die API, mit so wenig Rechten wie möglich: lesen, Scans und Backups
  starten oder Dateien ändern. `api.json` neben der Datenbank enthält nur Hashes der Schlüssel und ist in keinem Backup. Ein
  neues Passwort beendet keine Schlüssel, lösch sie unter *Einstellungen → API*. Ohne Passwort braucht auch die API keinen
  Schlüssel.
- Assistenten, die sich über MCP verbinden, brauchen immer einen Schlüssel. *Aufgaben starten* genügt: Damit können sie
  Änderungen vorbereiten, anwenden kannst nur du. Tags können Text enthalten, der einem Assistenten Anweisungen geben will.
- Die Anmeldung mit OpenID Connect nutzt den Code Flow mit PKCE, State und Nonce, an den Browser gebunden. Signatur,
  Aussteller, Empfänger und Zeit des ID-Tokens werden geprüft. Das Client Secret steht in `login.json`, lesbar nur für den
  Benutzer des Containers, und wird nie angezeigt. So eine Anmeldung gilt einen Tag.
- Ohne Passwort antwortet groovelint nur auf Adressen und Namen von Heimnetzen, damit sich keine Webseite als dein Server
  ausgeben kann (DNS-Rebinding). `GROOVELINT_HOSTS` erlaubt weitere Namen. Nimm das nur, wenn etwas anderes davor nach einer
  Anmeldung fragt.
- Die Datenbank enthält Tags, Dateinamen und alte Cover zum Zurücknehmen. Behandle sie wie die Musik selbst.

## Was als Sicherheitsproblem zählt

- Dateien außerhalb der Musikordner und des Konfigurationsordners lesen oder schreiben
- Etwas von einer anderen Webseite aus ändern, die im selben Browser offen ist (CSRF), oder Skripte über Tags, Dateinamen
  oder Bilder ausführen (XSS)
- Code ausführen oder Dateien dauerhaft beschädigen, ausgelöst durch eine präparierte Musikdatei oder ein Bild
- Dateien in einem Ordner ändern, für den das nicht erlaubt ist
- Die Anmeldung umgehen

Kein Sicherheitsproblem ist der Zugriff ohne Passwort, solange keins gesetzt ist, oder ein Absturz des Scans an einer
beschädigten Datei, der richtig gemeldet wird. Dafür genügt ein normales Issue.
