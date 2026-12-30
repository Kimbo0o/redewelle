# 0006: MIT-Lizenz, keine Signierung

- Status: angenommen
- Datum: 2026-12-30

## Kontext

Redewelle ist für den Eigengebrauch gedacht, das Repo liegt auf GitHub.

## Entscheidung

- MIT-Lizenz, `Copyright (c) 2026 Kimbo0o`.
- `cargo deny` prüft im GitHub-Build, dass alle Abhängigkeiten dazu passende Lizenzen haben.
- Keine Signierung und keine Veröffentlichung in Stores.

## Folgen

- Eine Abhängigkeit mit neuer Lizenz lässt den Build scheitern, bis sie in `deny.toml` bewusst erlaubt wird.
- macOS meldet ein heruntergeladenes Paket als beschädigt, bis man die Sperre von Hand aufhebt (siehe [README](../../README.md#macos)). Das ist bewusst so hingenommen.
