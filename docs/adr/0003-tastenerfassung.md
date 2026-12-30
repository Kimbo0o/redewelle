# 0003: Tastenerfassung je Plattform

- Status: angenommen, unter Fedora 45 mit GNOME 51 und unter macOS erprobt; Windows ungetestet
- Datum: 2026-12-30

## Kontext

Redewelle hört zu, solange eine Taste gehalten wird. Es braucht also Drücken und Loslassen, auch ohne Fokus. Wayland erlaubt Programmen nicht, Tasten global mitzulesen.

## Entscheidung

- Standardtaste ist F6. F9 kollidiert mit dem Debugger in VS Code und JetBrains-IDEs.
- Linux: Portal `org.freedesktop.portal.GlobalShortcuts` mit den Signalen `Activated` und `Deactivated`. Das Programm meldet sich vorher über `org.freedesktop.host.portal.Registry` mit seiner App-ID an.
- macOS und Windows: `tauri-plugin-global-shortcut`.
- Linux: Shift+F6 ist eine zweite Taste für Terminals (siehe [0004](0004-einfuegen.md)).
- Linux: Endet das Portal, verbindet sich Redewelle neu und beendet dabei eine laufende Aufnahme. Nach fünf Fehlversuchen oder einer Ablehnung startet der Tastenknopf in den Einstellungen einen neuen Anlauf.

## Ergebnisse des Prototyps

- Außerhalb von Flatpak verlangt das Portal eine App-ID. Redewelle legt dafür beim Start `~/.local/share/applications/io.github.kimbo0o.redewelle.desktop` an.
- GNOME meldet eine gehaltene Taste etwa alle 30 ms erneut als `Activated`.
- `Deactivated` kommt bei F6 zuverlässig. Bei Shift+F6 fehlt es, wenn Shift vor F6 losgelassen wird, weil GNOME die Kombination dann nicht mehr erkennt. Bleiben die Wiederholungen 250 ms lang aus, gilt die Taste deshalb als losgelassen.

## Folgen

- Unter GNOME legt ein Systemdialog die Tasten fest. Das Einstellungsfenster öffnet dort diesen Dialog, statt die Taste selbst abzufragen.
- macOS belegt die F-Tasten mit Medienfunktionen, dort braucht F6 meist zusätzlich fn.
- Wird Shift+F6 nach dem Start nur kurz angetippt, bevor je eine Taste länger gehalten wurde, kann die Aufnahme bis zum nächsten Tastendruck weiterlaufen.

## Offen

- macOS: rechte Option-Taste statt F6. Das geht nur, wenn sie nicht für Umlaute gebraucht wird, und erfordert eine andere Tastenerfassung, weil das Plugin einzelne Umschalttasten nicht unterstützt.

## Verworfen

- Rechte Alt-Taste unter Linux und Windows: Sie ist AltGr. Im verwendeten Layout „German (US)“ entstehen damit ä, ö, ü und ß.
- Rechte Strg-Taste: auf der verwendeten Tastatur nicht vorhanden.
- Strg+Umschalt+Leertaste: für den Nutzer schlecht zu drücken.
- evdev direkt lesen: Der Benutzer bräuchte Leserechte auf alle Eingabegeräte, womit jedes seiner Programme alle Tastendrücke mitlesen könnte.
