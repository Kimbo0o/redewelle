# 0001: Rust, Tauri 2 und whisper.cpp

- Status: angenommen
- Datum: 2026-12-30

## Kontext

Redewelle läuft dauerhaft im Hintergrund, unter Linux, Windows und macOS. Sie braucht Tray-Symbol, ein kleines Einstellungsfenster, Mikrofonzugriff und lokale Spracherkennung. Eine Python-Installation soll nicht nötig sein.

## Entscheidung

- Rust für die gesamte Logik, Tauri 2 für Tray und Fenster.
- whisper.cpp über `whisper-rs`, statisch eingebunden.
- Aufnahme über `cpal`, unter Linux mit dessen PulseAudio-Anbindung, die auch mit PipeWire läuft. Die Blockgröße ist dort fest auf 50 ms gesetzt, sonst kommen die Daten nur alle zwei Sekunden und das Ende des Satzes geht verloren.
- Die Oberfläche ist schlichtes HTML/CSS/JS ohne Node-Projekt und ohne Bundler.
- Tastenerfassung und Einfügen liegen hinter eigenen Schnittstellen, weil sie sich je System stark unterscheiden.

## Folgen

- Ein einzelnes Programm ohne Laufzeitumgebung; WebKitGTK bzw. WebView2 kommt vom System.
- Zum Bauen sind CMake, ein C++-Compiler und libclang nötig.
- `GGML_NATIVE` ist abgeschaltet, damit ein auf GitHub gebautes Paket nicht vom Prozessor des Build-Rechners abhängt. Auf x86 wird dadurch AVX2 vorausgesetzt.
- GitHub Actions baut bei jedem Push Pakete für Fedora, macOS und Windows. Von Hand gestartet legt der Build zusätzlich einen Release-Entwurf an, veröffentlicht wird immer von Hand. Neue Versionen installiert man von Hand, Redewelle aktualisiert sich nicht selbst.
- Das macOS-Paket läuft nur auf Apple Silicon ab macOS 11. whisper.cpp braucht mindestens macOS 10.15, Tauri baut ohne Vorgabe für 10.13.

## Verworfen

- Python mit faster-whisper: braucht eine Python-Umgebung auf jedem Rechner.
- Electron: deutlich größer, ohne Vorteil für diesen Zweck.
