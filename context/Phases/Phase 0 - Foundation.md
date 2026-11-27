---
type: phase
phase: 0
status: done
tags: [phase]
---
# Phase 0 — Foundation

> Workspace, pinned GPUI, app window, theme, UI kit, settings, logging, actions & keymap.

**Previous:** — · **Next:** [[Phase 1 - Connections & Explorer]]

## Modules
- [[App Shell]]
- [[UI Kit]]
- [[Theme]]
- [[Settings]]
- [[App Storage]]
- [[Actions & Keymap]]
- [[Logging & Diagnostics]]
- [[Async Runtime Bridge]]

## Deliverables
- Cargo workspace with crates layout from [[Architecture]]
- Pin GPUI to a Zed git revision ([[ADR-001 Pin GPUI to a git revision]])
- Decide on gpui-component vs own kit ([[ADR-002 UI component library]])
- Window opens with sidebar / tabs / status bar layout
- Dark + light theme tokens wired through every component
- Base components: button, input, list, tree, tabs, split pane, modal, toast, context menu
- Settings file (TOML) + local SQLite app store
- Tokio runtime bridge for sqlx ([[ADR-003 Async runtime bridge]])
- Global actions + default keymap, tracing logs to file

## Done when
- All deliverables checked in [[Progress Tracker#Phase 0 — Foundation]]
- Demo recorded and notes added below

## Notes
- Completed 2026-11-27. Try everything in **View → UI Gallery** (⇧⌘G).
- App data lives in `~/Library/Application Support/Strata/` (settings.toml, strata.db); logs in `~/Library/Logs/Strata/`.
- Settings reload live (polled every 2s). Sidebar width and visibility are saved in the `kv` table.
- No CI yet: the project isn't a git repo. `scripts/check_no_comments.py` and `cargo test --workspace` run locally.

Back to [[Roadmap]]
