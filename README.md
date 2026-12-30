# whispr

Taste halten, sprechen, loslassen: whispr wandelt Sprache lokal mit Whisper in Text um und fügt ihn an der Cursorposition des aktiven Programms ein.

- Standardtaste ist F6. Unter Linux fügt Shift+F6 in Terminals ein. Taste, Mikrofon und Sprachmodell lassen sich über das Tray-Symbol ändern.
- Beim ersten Start werden die Sprachmodelle geladen (575 MB, kleinere sind wählbar), danach arbeitet whispr offline.
- whispr startet beim Anmelden. Das lässt sich in den Einstellungen abschalten.
- Aufnahmen bleiben im Arbeitsspeicher und werden nach der Umwandlung verworfen.

Stand: in Entwicklung. Unter Fedora mit GNOME erprobt, für macOS und Windows bisher ungetestet.

## Fedora mit GNOME

GNOME zeigt Tray-Symbole nur mit der Erweiterung „AppIndicator and KStatusNotifierItem Support“:

```sh
sudo dnf install gnome-shell-extension-appindicator
gnome-extensions enable appindicatorsupport@rgcjonas.gmail.com
```

Beim ersten Start fragt GNOME nach der Taste und nach der Erlaubnis zur Fernsteuerung. Letztere braucht whispr, um Text einzufügen.

## macOS

Bekannte Einschränkung: Das Paket ist nicht signiert. macOS meldet deshalb beim ersten Öffnen, whispr sei beschädigt. Abhilfe, auch nach jedem neu heruntergeladenen Paket:

1. whispr aus dem Image in den Ordner „Programme“ ziehen, nicht direkt aus dem Image starten.
2. Die Sperre im Terminal aufheben:

   ```sh
   xattr -dr com.apple.quarantine /Applications/whispr.app
   ```

## Bauen

Fertige Pakete für Fedora, macOS und Windows entstehen bei jedem Push in GitHub Actions. Das macOS-Paket ist für Apple Silicon ab macOS 11. Lokal unter Fedora, zum Beispiel in einer Toolbox:

```sh
sudo dnf install rust cargo cmake gcc-c++ clang-devel alsa-lib-devel webkit2gtk4.1-devel \
  libappindicator-gtk3-devel librsvg2-devel openssl-devel dbus-devel \
  vulkan-headers vulkan-loader-devel spirv-headers-devel glslc nodejs-npm rpm-build
cargo test
cd app && npx @tauri-apps/cli@2 build --bundles rpm
```

Entscheidungen stehen in [docs/adr](docs/adr/README.md).
