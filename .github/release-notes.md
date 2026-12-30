First release of Redewelle: hold a key, speak, release, and the text appears at the cursor position. Speech recognition runs on your own computer with Whisper.

## Which file?

| System | File | Status |
|---|---|---|
| Fedora with GNOME | `.rpm` | tested |
| macOS 11 or later, Apple Silicon | `.dmg` | tested |
| Windows, 64-bit | `.exe` | tested, transcribes on the CPU only |

## Good to know

- Redewelle recognizes German (default) and English. The language is chosen in the settings. The user interface is available in English and German.
- At the first start, Redewelle downloads the speech model: 574 MB on Fedora and macOS, 488 MB on Windows. After that it works offline.
- The packages are not signed. macOS therefore first claims that the app is damaged, and Windows may show a warning during installation. The fix for macOS is in the [README](https://github.com/Kimbo0o/redewelle#macos).
- GNOME only shows the tray icon with an extension, see the [README](https://github.com/Kimbo0o/redewelle#fedora-with-gnome).
