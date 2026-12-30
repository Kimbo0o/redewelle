# 0003: Tastenerfassung je Plattform

- Status: Linux vorgeschlagen, Prototyp steht aus; macOS und Windows angenommen
- Datum: 2026-12-30

## Kontext

whispr hört zu, solange eine Taste gehalten wird. Es braucht also Drücken und Loslassen, auch ohne Fokus. Wayland erlaubt Programmen nicht, Tasten global mitzulesen.

## Entscheidung

- Standardtaste ist F6. F9 kollidiert mit dem Debugger in VS Code und JetBrains-IDEs.
- Linux: Portal `org.freedesktop.portal.GlobalShortcuts` mit den Signalen `Activated` und `Deactivated`. Das Programm meldet sich vorher über `org.freedesktop.host.portal.Registry` mit seiner App-ID an.
- macOS und Windows: `tauri-plugin-global-shortcut`.

## Folgen

- Unter GNOME legt ein Systemdialog die Taste fest. Das Einstellungsfenster öffnet dort diesen Dialog, statt die Taste selbst abzufragen.

## Verworfen

- evdev direkt lesen: Der Benutzer bräuchte Leserechte auf alle Eingabegeräte, womit jedes seiner Programme alle Tastendrücke mitlesen könnte.
