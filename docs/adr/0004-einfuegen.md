# 0004: Einfügen je Plattform

- Status: Linux vorgeschlagen, Prototyp steht aus; macOS und Windows angenommen
- Datum: 2026-12-30

## Kontext

Der erkannte Text soll an der Cursorposition des aktiven Programms erscheinen, ohne den Inhalt der Zwischenablage zu verlieren.

## Entscheidung

- Überall: Zwischenablage sichern, Text hineinlegen, Einfügen-Tastendruck simulieren, alten Inhalt wiederherstellen.
- Linux: eine RemoteDesktop-Portalsitzung (nur Tastatur) mit Clipboard-Portal. Die Erlaubnis wird dauerhaft angefragt; der `restore_token` gilt nur einmal, daher wird immer der zuletzt erhaltene gespeichert.
- macOS und Windows: `arboard` für die Zwischenablage, `enigo` für Cmd+V bzw. Ctrl+V.

## Folgen

- Unter GNOME erscheint beim ersten Start ein Dialog zur Fernsteuerung.
- Terminals erwarten teils Ctrl+Shift+V. Unter Wayland lässt sich das aktive Programm nicht abfragen, die Behandlung ist deshalb noch offen.
