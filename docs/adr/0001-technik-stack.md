# 0001: Rust, Tauri 2 und whisper.cpp

- Status: angenommen
- Datum: 2026-12-30

## Kontext

whispr läuft dauerhaft im Hintergrund, unter Linux, Windows und macOS. Es braucht Tray-Symbol, ein kleines Einstellungsfenster, Mikrofonzugriff und lokale Spracherkennung. Eine Python-Installation soll nicht nötig sein.

## Entscheidung

- Rust für die gesamte Logik, Tauri 2 für Tray und Fenster.
- whisper.cpp über `whisper-rs`, statisch eingebunden.
- Die Oberfläche ist schlichtes HTML/CSS/JS ohne Node-Projekt und ohne Bundler.
- Tastenerfassung und Einfügen liegen hinter eigenen Schnittstellen, weil sie sich je System stark unterscheiden.

## Folgen

- Ein einzelnes Programm ohne Laufzeitumgebung; WebKitGTK bzw. WebView2 kommt vom System.
- Zum Bauen sind CMake, ein C++-Compiler und libclang nötig.
- `GGML_NATIVE` ist abgeschaltet, damit ein auf GitHub gebautes Paket nicht vom Prozessor des Build-Rechners abhängt. Auf x86 wird dadurch AVX2 vorausgesetzt.
- Die Pakete werden nicht signiert, whispr ist nur für den Eigengebrauch. macOS meldet ein heruntergeladenes Paket deshalb als beschädigt, bis man die Sperre von Hand aufhebt (siehe [README](../../README.md#macos)). Das ist bewusst so hingenommen.

## Verworfen

- Python mit faster-whisper: braucht eine Python-Umgebung auf jedem Rechner.
- Electron: deutlich größer, ohne Vorteil für diesen Zweck.
