# 0004: Einfügen je Plattform

- Status: angenommen, unter Fedora 45 mit GNOME 51 und unter macOS erprobt; Windows ungetestet
- Datum: 2026-12-30

## Kontext

Der erkannte Text soll an der Cursorposition des aktiven Programms erscheinen, ohne den Inhalt der Zwischenablage zu verlieren.

## Entscheidung

- Überall: Zwischenablage sichern, Text hineinlegen, Einfügen-Tastendruck simulieren, alten Inhalt wiederherstellen.
- Linux: eine RemoteDesktop-Portalsitzung (nur Tastatur) mit Clipboard-Portal bietet den Text an und sendet Strg+V. Sie ist nur während des Einfügens offen, weil GNOME sie sonst dauerhaft in der Kopfleiste anzeigt.
- Linux: Den alten Inhalt sichert `arboard` über XWayland und legt ihn darüber zurück. Das geht ohne Fokus und überlebt das Sitzungsende. Die Sitzung schließt erst, wenn GNOME die Übernahme gemeldet hat.
- Linux: Die Erlaubnis wird dauerhaft angefragt. Der `restore_token` gilt nur einmal, daher wird immer der zuletzt erhaltene gespeichert, nur für den Benutzer lesbar.
- Linux: In Terminals fügt Shift+F6 mit Strg+Umschalt+V ein, denn GNOME verrät nicht, welches Programm aktiv ist.
- macOS und Windows: `arboard` für die Zwischenablage, `enigo` für Cmd+V bzw. Ctrl+V.

## Folgen

- Unter GNOME erscheint beim ersten Start ein Dialog zur Fernsteuerung. Danach öffnet sich die Sitzung ohne Rückfrage in rund 20 ms, auch nach einem Neustart des Rechners.
- Gesichert werden Text, formatierter Text, Bilder und Dateilisten. Programmeigene Formate gehen beim Diktieren verloren. War die Zwischenablage leer oder ihr Inhalt nicht sicherbar, ist sie danach leer.
- XWayland muss vorhanden sein. Fehlt es, bleibt der diktierte Text in der Zwischenablage.

## Verworfen

- Sitzung dauerhaft offen halten: Die Anzeige in der Kopfleiste stört. Beendet man die Sitzung darüber, geht der gesicherte Inhalt verloren.
- Zwischenablage über ein Wayland-Protokoll (`ext-data-control`): bietet GNOME 51 nicht an.
