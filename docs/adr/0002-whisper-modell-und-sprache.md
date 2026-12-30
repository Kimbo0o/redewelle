# 0002: Mehrsprachiges Modell `base`, Sprache Deutsch

- Status: angenommen
- Datum: 2026-12-30

## Kontext

Gesprochen wird Deutsch mit englischen Programmierbegriffen. Die Umwandlung läuft lokal und soll nach dem Loslassen der Taste schnell fertig sein.

## Entscheidung

- Modell `ggml-base.bin` (mehrsprachig, 148 MB), nicht `base.en`.
- Download beim ersten Start von Hugging Face, Prüfung gegen eine im Code hinterlegte SHA-256-Summe, danach offline.
- Sprache fest auf Deutsch. Ein Start-Prompt mit typischen Begriffen („Pull Request“, „Commit“, „Branch“) lenkt die Schreibweise.
- Das Modell ist im Code als Datensatz (Name, Adresse, Größe, Prüfsumme) beschrieben und damit austauschbar.
- Vor Whisper prüft Silero VAD (0,9 MB, MIT-Lizenz, über whisper.cpp), ob gesprochen wird, und schneidet Stille vorn und hinten ab. Es wird wie das Whisper-Modell beim ersten Start geladen und geprüft.
- Audio bleibt im Arbeitsspeicher und wird nach der Umwandlung verworfen.

## Folgen

- Reicht die Genauigkeit nicht, ist `small` (488 MB) der nächste Schritt.
- Rein englische Sätze werden als Deutsch behandelt und können schlechter erkannt werden.

## Verworfen

- Stille nur über die Lautstärke erkennen: Raumrauschen lag über der Schwelle. Whisper erfand dann Text, teils wörtlich aus dem Start-Prompt.
