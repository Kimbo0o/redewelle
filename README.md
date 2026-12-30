# Redewelle

**Diktieren per Tastendruck.** Taste halten, sprechen, loslassen: Redewelle wandelt Sprache mit Whisper in Text um und fügt ihn an der Cursorposition des aktiven Programms ein. Alles läuft auf dem eigenen Rechner.

![Anzeige am Bildschirmrand: „Hört zu“, solange die Taste gehalten wird, danach „Verarbeitet“, bei Problemen eine Fehlermeldung. Darunter die drei Tray-Symbole: weiße Welle für „Bereit“, rot für „Hört zu“, blau für „Verarbeitet“.](docs/bilder/zustaende.png)

- **Bedienung:** Standardtaste ist F6. Unter Linux fügt Shift+F6 in Terminals ein.
- **Sprache:** Deutsch, auch mit englischen Fachbegriffen.
- **Datenschutz:** Aufnahmen bleiben im Arbeitsspeicher und werden nach der Umwandlung verworfen. Das Internet braucht Redewelle nur, um die Sprachmodelle zu laden.
- **Autostart:** Redewelle startet beim Anmelden. Das lässt sich abschalten.

## Stand

| System | Stand |
|---|---|
| Fedora 45 mit GNOME | erprobt |
| macOS ab 11, Apple Silicon | erprobt |
| Windows | Paket wird gebaut, noch nicht erprobt |

Fertige Pakete stehen unter [Releases](https://github.com/Kimbo0o/redewelle/releases). Zwischenstände entstehen bei jedem Push in [GitHub Actions](https://github.com/Kimbo0o/redewelle/actions) und hängen dort am jeweiligen Lauf. Dafür muss man bei GitHub angemeldet sein.

## Einstellungen

Taste, Mikrofon und Sprachmodell lassen sich über das Tray-Symbol ändern. Ein zweiter Start des Programms öffnet die Einstellungen ebenfalls.

<img src="docs/bilder/einstellungen.png" width="522" alt="Einstellungsfenster mit Taste zum Sprechen, Mikrofon, Spracherkennung und Autostart">

| Modell | Größe | Geeignet für |
|---|---|---|
| `large-v3-turbo` | 574 MB | genaueste Erkennung, braucht eine Grafikkarte; Standard unter Linux und macOS |
| `small` | 488 MB | Rechner ohne passende Grafikkarte; Standard unter Windows |
| `base` | 148 MB | schwache Rechner, ungenauer |

Das gewählte Modell wird beim ersten Start geladen.

## Fedora mit GNOME

GNOME zeigt Tray-Symbole nur mit der Erweiterung „AppIndicator and KStatusNotifierItem Support“:

```sh
sudo dnf install gnome-shell-extension-appindicator
gnome-extensions enable appindicatorsupport@rgcjonas.gmail.com
```

Beim ersten Start fragt GNOME nach der Taste und nach der Erlaubnis zur Fernsteuerung. Letztere braucht Redewelle, um Text einzufügen.

## macOS

Bekannte Einschränkung: Das Paket ist nicht signiert. macOS meldet deshalb beim ersten Öffnen, Redewelle sei beschädigt. Abhilfe, auch nach jedem neu heruntergeladenen Paket:

1. Redewelle aus dem Image in den Ordner „Programme“ ziehen, nicht direkt aus dem Image starten.
2. Die Sperre im Terminal aufheben:

   ```sh
   xattr -dr com.apple.quarantine /Applications/Redewelle.app
   ```

Damit Redewelle Text einfügen kann, muss sie in den Systemeinstellungen unter „Datenschutz & Sicherheit“ > „Bedienungshilfen“ eingeschaltet sein.

## Bauen

Unter Fedora, zum Beispiel in einer Toolbox:

```sh
sudo dnf install rust cargo cmake gcc-c++ clang-devel alsa-lib-devel webkit2gtk4.1-devel \
  libappindicator-gtk3-devel librsvg2-devel openssl-devel dbus-devel \
  vulkan-headers vulkan-loader-devel spirv-headers-devel glslc nodejs-npm rpm-build
cargo test
cd app && npx @tauri-apps/cli@2 build --bundles rpm
```

Bricht der Bau beim Linken mit `undefined reference to matmul_…` ab, reicht der Arbeitsspeicher nicht. Dann hilft `cargo clean` und danach `ulimit -S -s 2048` vor dem Bauen.

Nach geänderten Abhängigkeiten die Lizenzhinweise neu erzeugen, sonst schlägt die Prüfung auf GitHub fehl:

```sh
cargo install --locked cargo-about@0.9.3 --features cli
cargo about generate --locked --fail -m app/Cargo.toml -c about.toml about.hbs -o THIRD-PARTY-LICENSES.txt
```

Ein neuer Release: Version in `app/Cargo.toml` und Text in `.github/release-notes.md` anpassen, `cargo check` ausführen und pushen. Danach in GitHub Actions den Build auf `main` von Hand starten („Run workflow“). Er legt einen Entwurf mit allen Paketen an, den man prüft und veröffentlicht.

Architekturentscheidungen stehen in [docs/adr](docs/adr/README.md).

## Lizenz

[MIT](LICENSE). Die Spracherkennung nutzt [whisper.cpp](https://github.com/ggml-org/whisper.cpp) und Modelle von OpenAI. Die Lizenzen aller enthaltenen Bibliotheken stehen in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) und liegen den fertigen Paketen bei.
