# 0009: English project, English and German user interface

- Status: accepted
- Date: 2026-12-30

## Context

The project was first written entirely in German. The repository is meant to be public, and the app is used in German.

## Decision

- Everything in the repository is in English: documentation, comments, file names, log messages, commit messages and pipelines.
- The user interface is available in English and German. At startup, Redewelle goes through the preferred languages of the system (`sys-locale`) and takes the first one it offers. If there is none, it uses English.
- In the Rust code both texts stand next to each other (`tr!`). The texts of the settings window are in `ui/settings.js`.

## Consequences

- The language of the user interface cannot be set in the app, it follows the system.
- The language of the dictation does not depend on the interface, it is chosen in the settings (see [0002](0002-whisper-model-and-language.md)).
- Error details from libraries and the system always appear in their own language, usually English.
- Commit messages before this decision are in German.
