# Barrierefreiheit

[English](ACCESSIBILITY.md) · **Deutsch**

groovelint soll für alle benutzbar sein, egal womit sie sehen oder tippen. Das Ziel ist
[WCAG 2.2](https://www.w3.org/TR/WCAG22/), Stufe AA. Zertifiziert hat das niemand.

## Was geht

- **Tastatur:** Alles lässt sich ohne Maus erreichen und bedienen. Der Dateibrowser hat
  [eigene Tasten](docs/GUIDE.de.md#dateibrowser), `/` führt zur Suche. Esc schließt Erklärungen und Menüs.
- **Screenreader:** Überschriften, Bereiche, Beschriftungen von Feldern und Knöpfen sowie Meldungen sind als solche
  ausgezeichnet. Im Dateibrowser gehen die Pfeiltasten durch die Dateien, und die Seite sagt, welche es ist und ob sie
  ausgewählt ist.
- **Sehen:** Hell und Dunkel, ein Farbthema mit starkem Kontrast und eigene Farben gibt es unter *Einstellungen → Aussehen*.
  Beim Vergrößern bis 400 % rückt der Inhalt untereinander.
- **Ohne JavaScript** funktionieren alle Seiten, bis auf Annehmlichkeiten wie den Player.
- **Sprachen:** Die Seite gibt ihre Sprache an, damit Screenreader sie richtig aussprechen.

## Wie das geprüft wird

Vor größeren Versionen prüft ein Programm (axe-core) alle Seiten in mehreren Breiten, beim letzten Mal ohne offene Funde. Das
findet fehlende Beschriftungen und schwache Kontraste, aber nicht alles. **Noch hat es niemand getestet, der auf einen
Screenreader angewiesen ist.** Bist du es, ist deine Erfahrung viel wert.

## Bekannte Grenzen

- Lange Tabellen, etwa im Dateibrowser, lassen sich auf schmalen Bildschirmen seitlich scrollen.
- Bilder aus dem Internet und eingebettete Cover haben keine Beschreibung dessen, was sie zeigen.
- Die Bilder der Web-UI in der Anleitung sind nur kurz beschrieben.

## Sag uns Bescheid

Hindert dich etwas daran, groovelint zu benutzen, [eröffne bitte ein Issue](https://github.com/gbomacfly/groovelint/issues/new/choose),
gern auf Deutsch. Schreib dazu, um welche Seite es geht und was du benutzt, zum Beispiel „NVDA mit Firefox“. Solche Probleme
kommen vor neuen Funktionen.
