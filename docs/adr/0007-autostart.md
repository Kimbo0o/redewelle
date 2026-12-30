# 0007: Start beim Anmelden

- Status: angenommen, unter Fedora 45 mit GNOME 51 erprobt; macOS und Windows ungetestet
- Datum: 2026-12-30

## Kontext

Redewelle soll ohne eigenes Zutun bereitstehen, sobald man den Rechner benutzt.

## Entscheidung

- Redewelle startet beim Anmelden, abschaltbar in den Einstellungen.
- Umgesetzt mit `tauri-plugin-autostart`. Redewelle trägt sich bei jedem Start neu ein, damit der Eintrag auf das zuletzt gestartete Programm zeigt.
- Redewelle läuft nur einmal (`tauri-plugin-single-instance`). Ein zweiter Start öffnet die Einstellungen.
- Direkt nach dem Anmelden ist das Portal unter Linux womöglich noch nicht bereit. Redewelle versucht die Tastenerfassung deshalb bis zu fünfmal im Abstand von drei Sekunden.

## Folgen

- Startet man eine selbst gebaute Fassung, zeigt der Autostart danach auf diese, bis das installierte Programm wieder einmal gestartet wird.
