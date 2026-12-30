# Redewelle

**Push-to-talk dictation.** Hold a key, speak, release: Redewelle turns your speech into text with Whisper and inserts it at the cursor position of the active program. Everything runs on your own computer.

![The overlay at the bottom of the screen: "Listening" while the key is held, then "Processing", and an error message if something goes wrong. Below it the three tray icons: a white wave for "Ready", red for "Listening", blue for "Processing".](docs/images/states.png)

- **Usage:** The default key is F6. On Linux, Shift+F6 inserts into terminals.
- **Dictation language:** German (default) or English, chosen in the settings. English technical terms in German sentences work too.
- **User interface:** English or German, depending on the system language.
- **Privacy:** Recordings stay in memory and are discarded after transcription. Redewelle only needs the internet to download the speech models.
- **Autostart:** Redewelle starts at login. You can turn this off.

## Status

| System | Status |
|---|---|
| Fedora 45 with GNOME | tested |
| macOS 11 or later, Apple Silicon | tested |
| Windows, 64-bit | tested, transcribes on the CPU only |

Packages are available under [Releases](https://github.com/Kimbo0o/redewelle/releases). Every push also builds packages in [GitHub Actions](https://github.com/Kimbo0o/redewelle/actions), attached to the respective run. Downloading those requires a GitHub login.

## Settings

The key, microphone, dictation language and speech model can be changed through the tray icon. Starting the program a second time also opens the settings.

<img src="docs/images/settings.png" width="522" alt="Settings window with push-to-talk key, microphone, dictation language, speech recognition and autostart">

| Model | Size | Suitable for |
|---|---|---|
| `large-v3-turbo` | 574 MB | most accurate, needs a graphics card; default on Linux and macOS |
| `small` | 488 MB | computers without a suitable graphics card; default on Windows |
| `base` | 148 MB | slow computers, less accurate |

The chosen model is downloaded at the first start.

## Fedora with GNOME

GNOME only shows tray icons with the extension "AppIndicator and KStatusNotifierItem Support":

```sh
sudo dnf install gnome-shell-extension-appindicator
gnome-extensions enable appindicatorsupport@rgcjonas.gmail.com
```

At the first start, GNOME asks for the key and for permission to control the computer remotely. Redewelle needs the latter to insert text.

## macOS

Known limitation: the package is not signed. macOS therefore claims that Redewelle is damaged when you first open it. To fix this, also after every newly downloaded package:

1. Drag Redewelle from the disk image into the Applications folder, do not start it from the image.
2. Remove the quarantine in the terminal:

   ```sh
   xattr -dr com.apple.quarantine /Applications/Redewelle.app
   ```

To insert text, Redewelle must be enabled in the System Settings under "Privacy & Security" > "Accessibility".

## Building

On Fedora, for example in a toolbox:

```sh
sudo dnf install rust cargo cmake gcc-c++ clang-devel alsa-lib-devel webkit2gtk4.1-devel \
  libappindicator-gtk3-devel librsvg2-devel openssl-devel dbus-devel \
  vulkan-headers vulkan-loader-devel spirv-headers-devel glslc nodejs-npm rpm-build
cargo test
cd app && npx @tauri-apps/cli@2 build --bundles rpm
```

If linking fails with `undefined reference to matmul_…`, there is not enough memory. Run `cargo clean`, then `ulimit -S -s 2048`, and build again.

After changing dependencies, regenerate the license notices, otherwise the check on GitHub fails:

```sh
cargo install --locked cargo-about@0.9.3 --features cli
cargo about generate --locked --fail -m app/Cargo.toml -c about.toml about.hbs -o THIRD-PARTY-LICENSES.txt
```

To prepare a release, adjust the version in `app/Cargo.toml` and the text in `.github/release-notes.md`, run `cargo check` and push. Then start the build on `main` by hand in GitHub Actions ("Run workflow"). It creates a draft with all packages, ready to be checked and published.

Architecture decisions are documented in [docs/adr](docs/adr/README.md).

## License

[MIT](LICENSE). Speech recognition uses [whisper.cpp](https://github.com/ggml-org/whisper.cpp) and models by OpenAI. The licenses of all included libraries are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt), which is also part of the packages.
