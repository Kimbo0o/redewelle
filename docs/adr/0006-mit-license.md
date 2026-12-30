# 0006: MIT license, no code signing

- Status: accepted
- Date: 2026-12-30

## Context

Redewelle is a personal project, and its repository is on GitHub.

## Decision

- MIT license, `Copyright (c) 2026 Kimbo0o`.
- `cargo deny` checks in the GitHub build that all dependencies have compatible licenses.
- The packages contain the license texts of all libraries (`THIRD-PARTY-LICENSES.txt`, generated with `cargo-about`). The GitHub build checks that the file is up to date.
- No code signing and no publication in app stores.

## Consequences

- A dependency with a new license makes the build fail until it is deliberately allowed in `deny.toml`.
- macOS reports a downloaded package as damaged until the quarantine is removed by hand (see the [README](../../README.md#macos)). This is accepted deliberately.
