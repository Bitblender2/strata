---
type: tracker
tags: [hub, tracker]
---
# Progress Tracker

Tick a box when a deliverable is merged and demoed. Update the module's `status` and the [[Changelog]] at the same time.

| Phase | Done | Total |
|---|---|---|
| [[Phase 0 - Foundation\|0 · Foundation]] | 9 | 9 |
| [[Phase 1 - Connections & Explorer\|1 · Connections & Explorer]] | 7 | 7 |
| [[Phase 2 - Data Browser\|2 · Data Browser]] | 7 | 7 |
| [[Phase 3 - SQL Editor\|3 · SQL Editor]] | 8 | 8 |
| [[Phase 4 - Editing & Structure\|4 · Editing & Structure]] | 6 | 6 |
| [[Phase 5 - Power Tools\|5 · Power Tools]] | 7 | 7 |
| [[Phase 6 - AI Assist\|6 · AI Assist]] | 7 | 7 |
| [[Phase 7 - Agent\|7 · Agent]] | 6 | 6 |
| [[Phase 8 - Polish & Distribution\|8 · Polish & Distribution]] | 4 | 5 |

## Phase 0 — Foundation
Modules: [[App Shell]], [[UI Kit]], [[Theme]], [[Settings]], [[App Storage]], [[Actions & Keymap]], [[Logging & Diagnostics]], [[Async Runtime Bridge]]

- [x] Cargo workspace with crates layout from [[Architecture]]
- [x] Pin GPUI to a Zed git revision ([[ADR-001 Pin GPUI to a git revision]])
- [x] Decide on gpui-component vs own kit ([[ADR-002 UI component library]])
- [x] Window opens with sidebar / tabs / status bar layout
- [x] Dark + light theme tokens wired through every component
- [x] Base components: button, input, list, tree, tabs, split pane, modal, toast, context menu
- [x] Settings file (TOML) + local SQLite app store
- [x] Tokio runtime bridge for sqlx ([[ADR-003 Async runtime bridge]])
- [x] Global actions + default keymap, tracing logs to file

## Phase 1 — Connections & Explorer
Modules: [[Connection Manager]], [[Secrets (Keychain)]], [[DB Core]], [[Postgres Driver]], [[MySQL Driver]], [[Schema Introspection]], [[Explorer Sidebar]], [[Workspace Tabs]]

- [x] Connection form (host, port, user, db, SSL mode) with Test button
- [x] Passwords in macOS Keychain, never in plain files
- [x] `Driver` trait in db-core; Postgres + MySQL implementations
- [x] Introspect databases → schemas → tables/views/functions → columns/indexes/FKs
- [x] Sidebar tree with lazy loading, search filter, refresh
- [x] Connect to local MySQL (3306) and Postgres 18 (5432) end-to-end
- [x] Open table in a new tab

## Phase 2 — Data Browser
Modules: [[Data Grid]], [[Query Runner]], [[Result Model]], [[Cell Viewer]], [[Export & Import]]

- [x] Virtualized grid (uniform_list) handling 1M+ rows smoothly
- [x] Server-side paging, sort by column, filter builder (WHERE)
- [x] Column resize / reorder / hide, sticky header, row numbers
- [x] Type-aware rendering: NULL, JSON, dates, binary, long text
- [x] Cell / row viewer panel (JSON pretty view)
- [x] Copy selection as TSV / CSV / JSON / INSERT statements
- [x] Query cancellation + elapsed time + row count in status bar

## Phase 3 — SQL Editor
Modules: [[SQL Editor]], [[SQL Language]], [[Query History]], [[Saved Queries]], [[Command Palette]]

- [x] Multi-line editor with selection, undo/redo, line numbers
- [x] Run all / run selection / run statement under cursor
- [x] Multiple result sets as result tabs; errors with line markers
- [x] Syntax highlighting (own tokenizer, see [[ADR-007 Own SQL lexer and editor]])
- [x] Schema-aware autocomplete (tables, columns, keywords)
- [x] Format SQL
- [x] Query history (searchable) and saved queries / snippets
- [x] Command palette (cmd-shift-p) for every action

## Phase 4 — Editing & Structure
Modules: [[Inline Editing]], [[Structure Editor]], [[FK Navigation]], [[Transactions]]

- [x] Inline cell edit with pending-changes buffer (review → apply / discard)
- [x] Insert / duplicate / delete rows; generated SQL preview
- [x] Transaction mode: manual commit / rollback indicator
- [x] Structure tab: columns, indexes, FKs, triggers, DDL view
- [x] Alter table via forms with DDL preview before apply
- [x] Click FK value → jump to referenced row

## Phase 5 — Power Tools
Modules: [[SSH Tunnel]], [[SQLite Driver]], [[ER Diagram]], [[Explain Visualizer]], [[Server Monitor]], [[Users & Roles]], [[Backup & Restore]]

- [x] SSH tunnel + SSL certs per connection
- [x] SQLite driver
- [x] ER diagram of a schema (auto layout, export SVG; PNG later)
- [x] EXPLAIN / EXPLAIN ANALYZE visualizer
- [x] Server monitor: sessions, running queries, locks, kill query
- [x] Users & roles / grants viewer
- [x] Import CSV/JSON into table; export table/query; dump & restore (pg_dump / mysqldump)

## Phase 6 — AI Assist
Modules: [[AI Provider]], [[AI Schema Context]], [[AI Assist]], [[AI Chat Panel]]

- [x] Provider settings: base URL, API key (Keychain), model — any OpenAI-compatible endpoint
- [x] Presets: OpenAI, OpenRouter, Groq, Together, Azure OpenAI, Ollama, LM Studio
- [x] Streaming chat completions (SSE) + tool-call support
- [x] Schema context builder (relevant tables/columns only, token budget)
- [x] Natural language → SQL inserted in editor (never auto-run)
- [x] Explain query / fix error / optimize suggestions
- [x] Chat side panel per connection

## Phase 7 — Agent
Modules: [[Agent Runtime]], [[Agent Tools]], [[Safety Guard]], [[MCP Integration]]

- [x] Agent loop over OpenAI tool-calling format (see [[OpenAI-Compatible Providers]])
- [x] Tools: list_tables, describe_table, run_query (covers samples and EXPLAIN), propose_change
- [x] Read-only by default; writes require explicit user approval with diff preview
- [x] Row / time / cost limits, per-connection permissions
- [x] Visible step-by-step transcript, stop button
- [x] Expose app tools as an MCP server (`strata mcp`); consuming external MCP servers left for later

## Phase 8 — Polish & Distribution
Modules: [[Updater & Distribution]], [[Onboarding & Docs]], [[Testing & CI]]

- [x] Themes + font settings, keymap editor (`keymap.toml` + Keyboard Shortcuts tab)
- [x] Workspaces / restore open tabs on launch (query tabs)
- [ ] Code signing + notarization, DMG, auto-update (release workflow and update notice written; waiting on the first tagged release and Apple secrets)
- [x] Windows + Linux builds (CI green on macOS, Linux and Windows, 2026-11-28)
- [x] Crash reports (local only), user guide, onboarding checklist

## Context setup
- [x] Context vault, phases, modules and tracker created (2026-11-27)

Back to [[Home]]
