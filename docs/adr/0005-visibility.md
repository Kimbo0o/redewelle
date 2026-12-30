# 0005: Tray icon and overlay

- Status: accepted, tested on Fedora 45 with GNOME 51
- Date: 2026-12-30

## Context

It should be visible that Redewelle is running and when it is listening.

## Decision

- A tray icon shows the state by color: white for ready, red for listening, blue for processing. On macOS the system colors the "ready" icon to match the menu bar. The states also differ in shape.
- A small overlay shows "Listening" or "Processing". It must never take the focus away from the target program, otherwise inserting fails.
- "Listening" stays visible while the microphone is recording. The progress of a download does not hide it, and an error from the previous dictation only appears after the recording.
- On Linux the windows run through XWayland. Only there can the overlay refuse focus and choose its position at the bottom center.
- The icon is a sound wave. The tray icon and the overlay were each chosen from four designs.
- The wave in the overlay moves evenly and does not follow the volume.
- On Linux the tray icon speaks the StatusNotifierItem protocol directly (`linux-ksni`), without libappindicator.

## Consequences

- GNOME only shows tray icons with the extension "AppIndicator and KStatusNotifierItem Support".
- With fractional display scaling, the windows can look slightly blurry through XWayland.
- On Windows the white wave is hard to see on a light taskbar.

## Rejected

- Overlay as a pure Wayland window: it appeared in the center of the screen and probably took the focus; the text then often did not reach the target program.
- A GNOME Shell extension for the overlay and the key: not necessary, portals and XWayland are enough.
