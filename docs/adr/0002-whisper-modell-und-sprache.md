# 0002: Mehrsprachiges Modell `large-v3-turbo`, Sprache Deutsch

- Status: angenommen
- Datum: 2026-12-30

## Kontext

Gesprochen wird Deutsch mit englischen Programmierbegriffen. Die Umwandlung läuft lokal und soll nach dem Loslassen der Taste schnell fertig sein.

## Entscheidung

- Standard ist `ggml-large-v3-turbo-q5_0.bin` (mehrsprachig, 574 MB). In den Einstellungen sind `small` (488 MB) und `base` (148 MB) wählbar, denn die Rechner sind verschieden stark.
- Gerechnet wird auf der Grafikkarte: unter Linux über Vulkan, unter macOS über Metal. Fehlt eine, rechnet der Prozessor.
- Unter Windows rechnet vorerst nur der Prozessor, dort ist `small` der Standard.
- Download beim ersten Start von Hugging Face, Prüfung gegen eine im Code hinterlegte SHA-256-Summe, danach offline.
- Kommt beim Download 30 Sekunden lang nichts an, bricht er ab. Der nächste Tastendruck versucht es erneut.
- Sprache fest auf Deutsch. Ein Start-Prompt mit typischen Begriffen („Pull Request“, „Commit“, „Branch“) lenkt die Schreibweise.
- Die Modelle sind im Code als Datensätze (Name, Adresse, Größe, Prüfsumme) beschrieben und damit austauschbar.
- Vor Whisper prüft Silero VAD (0,9 MB, MIT-Lizenz, über whisper.cpp), ob gesprochen wird, und schneidet Stille vorn und hinten ab. Es wird wie das Whisper-Modell beim ersten Start geladen und geprüft.
- Der Text entsteht erst nach dem Loslassen der Taste, es gibt keine Live-Ausgabe.
- Audio bleibt im Arbeitsspeicher und wird nach der Umwandlung verworfen. Der erkannte Text kommt nicht ins Protokoll.
- Aufgenommen werden höchstens 5 Minuten, falls das Loslassen der Taste nie gemeldet wird.

## Folgen

- Das RPM braucht `vulkan-loader`, der Bau zusätzlich die Vulkan-Header und `glslc`.
- Auf Rechnern mit wenig Arbeitsspeicher (etwa 8 GB) scheitert der Bau für Vulkan erst beim Linken mit `undefined reference to matmul_…`. Abhilfe ist `ulimit -S -s 2048` vor dem Bauen, GitHub Actions macht das so.
- Ohne Grafikkarte ist das Standardmodell zu langsam, dann muss man ein kleineres wählen.
- Die Geschwindigkeit auf dem schwächsten Rechner (MacBook M1, 16 GB) ist noch nicht gemessen.
- Rein englische Sätze werden als Deutsch behandelt und können schlechter erkannt werden.

## Messung

Ein Satz von 7 s mit Computerstimme, Ryzen 7 7800X3D und eine Radeon der Reihe RX 7700/7800 XT:

| Modell | Prozessor | Grafikkarte | Fehler |
| --- | --- | --- | --- |
| `base` | 0,56 s | 0,15 s | „Nach“ statt „Danach“ |
| `small` | 1,9 s | 0,32 s | „Morgend“ statt „Morgen“ |
| `large-v3-turbo` | 8,5 s | 0,31 s | keine |

## Verworfen

- `base` als Standard (erste Fassung dieser Entscheidung): Im Alltag war der erkannte Text oft falsch.
- Stille nur über die Lautstärke erkennen: Raumrauschen lag über der Schwelle. Whisper erfand dann Text, teils wörtlich aus dem Start-Prompt.
