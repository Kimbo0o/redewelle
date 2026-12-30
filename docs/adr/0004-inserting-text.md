# 0004: Inserting text per platform

- Status: accepted, tested on Fedora 45 with GNOME 51 and on macOS; Windows untested
- Date: 2026-12-30

## Context

The recognized text should appear at the cursor position of the active program without losing the contents of the clipboard.

## Decision

- Everywhere: save the clipboard, put the text in, simulate the paste key press, restore the old contents.
- Linux: a RemoteDesktop portal session (keyboard only) with the clipboard portal offers the text and sends Ctrl+V. It is only open while inserting, because GNOME otherwise shows it permanently in the top bar.
- Linux: `arboard` saves the old contents through XWayland and puts them back the same way. This works without focus and survives the end of the session. The session only closes once GNOME has reported the change of ownership.
- Linux: the permission is requested permanently. The `restore_token` is valid only once, so the most recent one is always saved, readable only by the user.
- Linux: in terminals, Shift+F6 pastes with Ctrl+Shift+V, because GNOME does not reveal which program is active.
- macOS and Windows: `arboard` for the clipboard, `enigo` for Cmd+V or Ctrl+V.

## Consequences

- On GNOME a remote desktop dialog appears at the first start. After that the session opens without asking in about 20 ms, even after a restart of the computer.
- Text, formatted text, images and file lists are saved. Application-specific formats are lost when dictating. If the clipboard was empty or its contents could not be saved, it is empty afterwards.
- XWayland must be available. Without it, the dictated text stays in the clipboard.

## Rejected

- Keeping the session open permanently: the indicator in the top bar is distracting. Ending the session through it loses the saved contents.
- Accessing the clipboard through a Wayland protocol (`ext-data-control`): GNOME 51 does not offer it.
