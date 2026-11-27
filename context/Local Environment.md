---
type: reference
tags: [reference, environment]
---
# Local Environment

Checked 2026-11-27 on the dev Mac.

| | PostgreSQL | MySQL |
|---|---|---|
| Version | 18.3 | 9.6.0 |
| Install | EDB installer, `/Library/PostgreSQL/18` | Homebrew, `/opt/homebrew/opt/mysql` |
| Port | 5432 | 3306 |
| Auto-start | system service | `brew services` |
| CLI | `/Library/PostgreSQL/18/bin/psql` (not on PATH) | `mysql` |

Toolchain: Rust 1.98, Xcode with Metal compiler, Docker installed.

Use these as the first real targets in [[Phase 1 - Connections & Explorer]]. Integration tests should use throwaway Docker databases, not these ([[Testing & CI]]).

> Never store passwords in this vault. They belong in the Keychain ([[Secrets (Keychain)]]).

Back to [[Home]]
