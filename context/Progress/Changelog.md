---
type: log
tags: [log]
---
# Changelog

## 2026-11-28 (Phase 8: polish)
- CI passes on macOS (tests), Linux and Windows (builds).
- Custom shortcuts in `keymap.toml` and a Keyboard Shortcuts tab (⇧⌘/) with search and Reload. See [[Actions & Keymap]].
- Query tabs are restored on launch.
- Local crash reports with a notice on next launch; update notice from GitHub Releases (`check_for_updates`).
- Getting started checklist on the welcome screen; user guide in `docs/USER_GUIDE.md`. See [[Onboarding & Docs]].
- Release workflow (universal DMG, Linux tarball, Windows zip) and a Windows fix for `fetch_vendor.sh`. See [[ADR-009 CI, releases and update notices]].
- Logs go to the settings folder on Linux and Windows instead of `~/Library/Logs`.

## 2026-11-28 (logo and app icon)
- Strata logo (flowing layers) and app icon; `Strata.icns`, PNGs and a transparent mark generated from SVG by `scripts/build_icons.sh`. See [[Brand]].
- Logo on the welcome screen and in the title bar; `scripts/bundle_macos.sh` builds `Strata.app` with the icon.

## 2026-11-28 (Ciel formats replies)
- Ciel's replies are rendered as Markdown: headings, paragraphs, **bold** / *italic* / `code` / strikethrough / links, bullet and numbered lists (nested), quotes, rules and tables; SQL code blocks keep Insert / Replace / Copy. Parser in `assistant/markdown.rs` (tested; leaves `snake_case` and `2 * 3` alone).
- System prompt asks for short paragraphs and lists.

## 2026-11-28 (assistant named Ciel)
- The AI assistant is now **Ciel**: panel title, reply labels ("Ciel · using <database>"), ✦ Ciel button, Fix with Ciel / Ask Ciel to optimize, connection-form texts, AI Settings · Ciel, system prompt and README.

## 2026-11-28 (Phase 7 complete)
- Per-connection AI access (migration 3) and access-aware tools; production/read-only connections never allow AI changes.
- `propose_change`: dry-run row count (transaction rolled back) and Approve & run / Reject cards.
- `strata mcp`: MCP server over stdio with read-only tools; verified with the real binary.
- Resizable AI panel (drag, collapse, double-click to reset).
- 90 tests pass; no warnings.

## 2026-11-28 (agent: read-only queries)
- AI panel runs read-only queries itself and shows results as tables; step cards with SQL and Open in editor.
- Two-layer read-only safety (`sql_lang::read_only_violation` + driver `query_read_only`), live-tested to refuse writes on all three databases.
- *Asking about* database picker in the AI panel, synced with the query tab; database inferred from the question; no silent guessing on MySQL; ⌘T uses the database selected in the sidebar.
- AI Settings: *Live data* switch.
- 87 tests pass, plus live agent test (correct answer from real data).

## 2026-11-28 (Phase 6 complete)
- New `ai` crate (OpenAI-compatible streaming client, presets, schema context, prompts).
- AI Settings tab; AI panel in query tabs with chat, Write SQL, Explain, Fix error, Optimize; Fix with AI on errors; Ask AI to optimize on plans.
- API key in the Keychain; settings in `[ai]`; only schema names are sent.
- 81 tests pass (includes a live provider test); no warnings.

## 2026-11-28 (Phase 5 complete)
- SSH tunnels (system ssh) and SSL certificate verification; SQLite driver; server monitor with cancel/terminate; users, roles and grants; EXPLAIN / EXPLAIN ANALYZE plan view; ER diagrams with SVG export; CSV/JSON import, CSV/JSON/SQL/TSV export; backup and restore via the database client tools. See [[ADR-008 System ssh and client tools]].
- 69 tests pass (live Postgres/MySQL, real SQLite file, real pg_dump); no warnings.

## 2026-11-28 (Phase 4 complete)
- [[Inline Editing]]: pending-changes buffer, review dialog with generated SQL, all-or-nothing apply, insert / duplicate / delete rows, NULL and DEFAULT.
- [[Structure Editor]]: add / edit / drop columns, add / drop indexes with live DDL preview; Triggers and DDL tabs.
- [[FK Navigation]]: ⌘-click foreign-key values to open the referenced row.
- [[Transactions]]: manual-commit mode in query tabs.
- `db_core`: `build_mutation`, `schema_change_sql`, public SQL dialects; drivers gained `apply_mutations`, `run_ddl`, `table_ddl`, `open_transaction`.
- 51 tests pass (live editing round-trips on Postgres and MySQL); no warnings.

## 2026-11-27 (Phase 3 complete)
- New crates: `sql_lang` (tokenizer, statement splitting, statement under cursor, referenced tables, formatter), `editor` (GPUI SQL editor). See [[ADR-007 Own SQL lexer and editor]].
- [[SQL Editor]]: line numbers, highlighting, selection (mouse, shift, double/triple click), word and line moves, auto-indent, Tab/⇧Tab, ⌘/ comments, undo/redo with typing groups, clipboard, IME, error-line marker, autocomplete popup (ctrl-space or typing).
- [[Query Runner]]: `execute` + server-side `cancel` in both drivers (live-tested).
- Query tab with result tabs, destructive-statement confirmation, history recording, Save / Save As.
- [[Query History]] + [[Saved Queries]] tab (⌘Y), [[Command Palette]] (⇧⌘P), explorer "New Query" and "Select Top 100 in Query".
- 44 tests pass; no warnings.

## 2026-11-27 (row search)
- **Search rows** box in the Data tab: searches every column of the table on the server (case-insensitive on Postgres), not just the loaded page. Waits 300 ms after typing (Enter searches at once, Esc clears). Combines with filters, sorting and paging; Count rows counts the matches.
- Matching cells are highlighted in the [[Data Grid]].
- `db_core::where_clause` gained a `search` term (one bound parameter per column, wildcards escaped); tested, plus live tests on Postgres and MySQL. 22 tests pass.

## 2026-11-27 (Phase 2 complete)
- **Filter builder**: WHERE / AND rows (column, operator, value). Operators: = ≠ < ≤ > ≥, contains, doesn't contain, starts with, ends with, is NULL, is not NULL. Values are always bound parameters; column names must match the table; LIKE wildcards are escaped. Postgres casts values to the column type (`CAST($n AS type)`) and uses ILIKE. Counting respects filters. Built in `db_core::where_clause`, tested (including a hostile column name).
- **Grid**: drag header edges to resize; right-click a header to sort, move left/right, hide, or show all; widths survive paging; type-aware cells (numbers right-aligned, booleans green/grey, JSON accent, binary faint, NULL italic).
- **Selection**: click, shift-click, click row numbers for whole rows, ⇧↑↓←→ to extend, arrow keys to move, ⌘A all rows.
- **Copy**: ⌘C copies selected cells; right-click → copy rows as TSV / CSV / JSON / INSERT (new `transfer` crate, tested); a toast confirms.
- **Value panel**: full cell value, type, character count, pretty-printed JSON, Copy value.
- **Timing and cancel**: elapsed time per page; Cancel while loading (client-side abort, stale results ignored).
- Tests: 21 passing (including live Postgres and MySQL).

## 2026-11-27 (Phase 1 complete, Phase 2 started)
- Postgres verified live (18.3): connection added by typing into the form; password saved to the Keychain by Strata; catalog, paging and count tests pass across 4 databases.
- Table tabs are now sub-tabbed: **Data** (first), Columns, Indexes, Foreign Keys (with counts).
- New `grid` crate: virtualized [[Data Grid]] with sticky header, row numbers, auto column widths, horizontal scroll, NULL styling, click-to-sort headers (▲/▼/off), cell selection, ⌘C copy cell, ⇧⌘C copy row as TSV.
- Data tab: paging (page size = `query_row_limit`, default 500), Previous/Next, rows-range label, estimated or exact count ("Count rows").
- Drivers: `fetch_rows`, `count_rows`; `db_core::order_columns` (tested).

## 2026-11-27 (Phase 1: 6 of 7)
- New crates: `db_core` (types and the `DatabaseSession` trait), `db_runtime` (Tokio bridge, moved out of db_core), `db_postgres`, `db_mysql`, `secrets` (macOS Keychain). See [[ADR-006 Driver interface]].
- [[Connection Manager]]: form with PostgreSQL/MySQL switch (default ports and users follow), host, port, user, masked password, database, SSL mode, read-only and production flags; Test Connection, Save, Save & Connect; Tab/Shift-Tab between fields; Enter saves and connects.
- [[Secrets (Keychain)]]: passwords saved under service "Strata"; editing keeps the saved password unless a new one is typed.
- [[App Storage]]: connections CRUD (tested).
- [[Explorer Sidebar]]: connections → databases → schemas (Postgres) → Tables/Views/Functions → columns, loaded lazily; status dots; error messages inline; right-click menus; filter across loaded nodes; delete with a confirmation modal.
- Table tab: columns (type, null, default, PK/identity/auto_increment), indexes, foreign keys, estimated row count, Refresh.
- UI Kit: Checkbox, SegmentedControl, masked TextInput, disabled Button, richer TreeItem.
- Verified: MySQL driver test against local MySQL 9.6 passes; connected through the real UI. Postgres not yet verified live.

## 2026-11-27 (Phase 0 complete)
- [[UI Kit]]: TextInput (IME, selection, clipboard, Enter/Escape events), TreeItem, ResizeHandle, Modal, Toast/ToastStack, ContextMenu. Tabs gained a right-click hook.
- UI Gallery tab (⇧⌘G) to try every component.
- Resizable sidebar (180–520 px) with a connection filter input; width and visibility are saved.
- Tab context menu: Close, Close Others, Close All (with a confirmation modal and a toast).
- About modal; Strata menu gains Settings… (⌘,) and Reveal Logs.
- [[Settings]]: `settings.toml` with theme, fonts, UI zoom, query row limit and destructive-query confirmation; live reload; the theme toggle writes back.
- [[App Storage]]: SQLite `strata.db` with migrations (kv, connections, query_history, saved_queries).
- [[Async Runtime Bridge]]: Tokio runtime in `db_core` with `spawn` / `block_on` for GPUI.
- [[Logging & Diagnostics]]: tracing to stderr and a daily file in `~/Library/Logs/Strata`; panics are logged.
- Decided [[ADR-002 UI component library]]: own kit.
- Tests: storage (2) and settings (2) pass; no warnings.

## 2026-11-27 (Phase 0 starts)
- Vendored GPUI at Zed `72bad71c` (22 crates and 7 git deps, ~56 MB) via `scripts/fetch_vendor.sh`. See [[ADR-005 Vendored GPUI and toolchain]].
- Pinned Rust 1.100 (minimal profile); dev builds use `runtime_shaders`.
- First window runs: custom title bar, connections sidebar (empty state), tab bar (Welcome / New Connection / Query tabs), welcome screen, status bar.
- [[Theme]]: dark and light themes, toggled with ⇧⌘L.
- [[UI Kit]]: Button, ListItem, SectionHeader, Tab, TabBar, StatusBar, StatusDot.
- [[Actions & Keymap]]: ⌘B sidebar, ⌘N connection, ⌘T query tab, ⌘W close, ⌃Tab / ⌃⇧Tab switch tabs, ⌘Q quit; macOS menus.
- `scripts/check_no_comments.py` enforces the no-comments rule ([[Conventions]]).

## 2026-11-27
- Created the context vault: [[Vision]], [[Architecture]], [[Roadmap]], 9 phases, 48 modules, [[Progress Tracker]], AI design notes, 4 ADRs.
- Checked the local environment: Postgres 18.3 and MySQL 9.6 are running ([[Local Environment]]).

Back to [[Home]]
