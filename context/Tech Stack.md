---
type: hub
tags: [hub]
---
# Tech Stack

| Concern | Choice | Notes |
|---|---|---|
| Language | Rust (stable, 1.98 on this machine) | |
| UI | `gpui` (git, pinned rev) | [[ADR-001 Pin GPUI to a git revision]] |
| Components | own kit, borrowing from `gpui-component` | [[ADR-002 UI component library]] |
| DB access | `sqlx` (postgres, mysql, sqlite) | [[ADR-003 Async runtime bridge]] |
| Async for DB | `tokio` on background threads | |
| SQL parsing | `sqlparser` | splitting, classification for [[Safety Guard]] |
| Highlighting | `tree-sitter` + `tree-sitter-sql` | |
| App data | SQLite via `sqlx` | [[App Storage]] |
| Secrets | `keyring` | macOS Keychain |
| Settings | `serde` + `toml` | |
| SSH | `russh` | [[SSH Tunnel]] |
| AI HTTP | `reqwest` + SSE, OpenAI wire format | [[ADR-004 OpenAI-compatible AI layer]] |
| Logging | `tracing` | |
| Tests | `#[gpui::test]`, Docker DB fixtures | [[Testing & CI]] |

Back to [[Home]]
