# 0007: Start at login

- Status: accepted, tested on Fedora 45 with GNOME 51; macOS and Windows untested
- Date: 2026-12-30

## Context

Redewelle should be available without any action as soon as the computer is in use.

## Decision

- Redewelle starts at login, which can be turned off in the settings.
- Implemented with `tauri-plugin-autostart`. Redewelle registers itself again at every start, so that the entry points to the program started last.
- Only one instance of Redewelle runs (`tauri-plugin-single-instance`). A second start opens the settings.
- Right after login the portal on Linux may not be ready yet. Redewelle therefore tries to capture the key up to five times, three seconds apart.

## Consequences

- After starting a self-built version, autostart points to that version until the installed program is started again.
