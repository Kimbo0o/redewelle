# 0003: Key capture per platform

- Status: accepted, tested on Fedora 45 with GNOME 51 and on macOS; Windows untested
- Date: 2026-12-30

## Context

Redewelle listens while a key is held. It therefore needs both the press and the release, even without focus. Wayland does not let programs read keys globally.

## Decision

- The default key is F6. F9 conflicts with the debugger in VS Code and JetBrains IDEs.
- Linux: the portal `org.freedesktop.portal.GlobalShortcuts` with the signals `Activated` and `Deactivated`. The program first registers its app ID through `org.freedesktop.host.portal.Registry`.
- macOS and Windows: `tauri-plugin-global-shortcut`.
- Linux: Shift+F6 is a second key for terminals (see [0004](0004-inserting-text.md)).
- Linux: if the portal exits, Redewelle reconnects and ends any running recording. After five failed attempts or a refusal, the key button in the settings starts another attempt.

## Results of the prototype

- Outside Flatpak the portal requires an app ID. At startup, Redewelle creates `~/.local/share/applications/io.github.kimbo0o.redewelle.desktop` for this.
- GNOME reports a held key again as `Activated` about every 30 ms.
- `Deactivated` arrives reliably for F6. For Shift+F6 it is missing if Shift is released before F6, because GNOME then no longer recognizes the combination. If the repeats stay away for 250 ms, the key therefore counts as released.

## Consequences

- On GNOME a system dialog sets the keys. The settings window opens this dialog there instead of asking for the key itself.
- macOS assigns media functions to the F keys, so F6 usually also needs fn there.
- If Shift+F6 is only tapped briefly after startup, before any key has been held for longer, the recording can continue until the next key press.

## Open

- macOS: the right Option key instead of F6. This only works if it is not needed for umlauts, and it requires a different way of capturing keys, because the plugin does not support single modifier keys.

## Rejected

- Right Alt key on Linux and Windows: it is AltGr. In the keyboard layout used, "German (US)", it produces ä, ö, ü and ß.
- Right Ctrl key: missing on the keyboard used.
- Ctrl+Shift+Space: hard for the user to press.
- Reading evdev directly: the user would need read access to all input devices, which would let any of their programs read every key press.
