Erste Veröffentlichung von Redewelle: Taste halten, sprechen, loslassen, und der Text steht an der Cursorposition. Die Spracherkennung läuft mit Whisper auf dem eigenen Rechner.

## Welche Datei?

| System | Datei | Stand |
|---|---|---|
| Fedora mit GNOME | `.rpm` | erprobt |
| macOS ab 11, Apple Silicon | `.dmg` | erprobt |
| Windows, 64 Bit | `.exe` | noch nicht erprobt |

## Gut zu wissen

- Beim ersten Start lädt Redewelle das Sprachmodell: 574 MB unter Fedora und macOS, 488 MB unter Windows. Danach arbeitet sie offline.
- Die Pakete sind nicht signiert. macOS hält die App deshalb zuerst für beschädigt, und Windows kann beim Installieren warnen. Die Abhilfe für macOS steht im [README](https://github.com/Kimbo0o/redewelle#macos).
- GNOME zeigt das Tray-Symbol nur mit einer Erweiterung an, siehe [README](https://github.com/Kimbo0o/redewelle#fedora-mit-gnome).
- Erkannt wird Deutsch, auch mit englischen Fachbegriffen.
