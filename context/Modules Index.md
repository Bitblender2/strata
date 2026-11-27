---
type: hub
tags: [hub]
---
# Modules Index

Status lives in each module's frontmatter (`not-started` → `in-progress` → `done`).

## UI
| Module | Crate | Phase |
|---|---|---|
| [[App Shell]] | `app` | [[Phase 0 - Foundation\|0]] |
| [[UI Kit]] | `ui` | [[Phase 0 - Foundation\|0]] |
| [[Theme]] | `theme` | [[Phase 0 - Foundation\|0]] |
| [[Actions & Keymap]] | `app` | [[Phase 0 - Foundation\|0]] |
| [[Connection Manager]] | `app` | [[Phase 1 - Connections & Explorer\|1]] |
| [[Explorer Sidebar]] | `app` | [[Phase 1 - Connections & Explorer\|1]] |
| [[Workspace Tabs]] | `app` | [[Phase 1 - Connections & Explorer\|1]] |
| [[Data Grid]] | `grid` | [[Phase 2 - Data Browser\|2]] |
| [[Cell Viewer]] | `grid` | [[Phase 2 - Data Browser\|2]] |
| [[SQL Editor]] | `editor` | [[Phase 3 - SQL Editor\|3]] |
| [[Command Palette]] | `app` | [[Phase 3 - SQL Editor\|3]] |
| [[Inline Editing]] | `grid` | [[Phase 4 - Editing & Structure\|4]] |
| [[Structure Editor]] | `app` | [[Phase 4 - Editing & Structure\|4]] |
| [[FK Navigation]] | `grid` | [[Phase 4 - Editing & Structure\|4]] |
| [[ER Diagram]] | `diagram` | [[Phase 5 - Power Tools\|5]] |
| [[Explain Visualizer]] | `app` | [[Phase 5 - Power Tools\|5]] |
| [[Server Monitor]] | `app` | [[Phase 5 - Power Tools\|5]] |
| [[Users & Roles]] | `app` | [[Phase 5 - Power Tools\|5]] |
| [[AI Chat Panel]] | `ai` | [[Phase 6 - AI Assist\|6]] |

## Data
| Module | Crate | Phase |
|---|---|---|
| [[Async Runtime Bridge]] | `db_core` | [[Phase 0 - Foundation\|0]] |
| [[DB Core]] | `db_core` | [[Phase 1 - Connections & Explorer\|1]] |
| [[Postgres Driver]] | `db_postgres` | [[Phase 1 - Connections & Explorer\|1]] |
| [[MySQL Driver]] | `db_mysql` | [[Phase 1 - Connections & Explorer\|1]] |
| [[SQLite Driver]] | `db_sqlite` | [[Phase 5 - Power Tools\|5]] |
| [[Schema Introspection]] | `introspect` | [[Phase 1 - Connections & Explorer\|1]] |
| [[Query Runner]] | `query` | [[Phase 2 - Data Browser\|2]] |
| [[Result Model]] | `query` | [[Phase 2 - Data Browser\|2]] |
| [[Export & Import]] | `transfer` | [[Phase 2 - Data Browser\|2]] |
| [[Transactions]] | `query` | [[Phase 4 - Editing & Structure\|4]] |
| [[SSH Tunnel]] | `net` | [[Phase 5 - Power Tools\|5]] |
| [[Backup & Restore]] | `transfer` | [[Phase 5 - Power Tools\|5]] |

## Core
| Module | Crate | Phase |
|---|---|---|
| [[Settings]] | `settings` | [[Phase 0 - Foundation\|0]] |
| [[App Storage]] | `storage` | [[Phase 0 - Foundation\|0]] |
| [[Logging & Diagnostics]] | `app` | [[Phase 0 - Foundation\|0]] |
| [[Secrets (Keychain)]] | `secrets` | [[Phase 1 - Connections & Explorer\|1]] |
| [[SQL Language]] | `sql_lang` | [[Phase 3 - SQL Editor\|3]] |
| [[Query History]] | `app` | [[Phase 3 - SQL Editor\|3]] |
| [[Saved Queries]] | `app` | [[Phase 3 - SQL Editor\|3]] |
| [[Updater & Distribution]] | `app` | [[Phase 8 - Polish & Distribution\|8]] |
| [[Onboarding & Docs]] | `docs` | [[Phase 8 - Polish & Distribution\|8]] |
| [[Testing & CI]] | `-` | [[Phase 8 - Polish & Distribution\|8]] |

## AI
| Module | Crate | Phase |
|---|---|---|
| [[AI Provider]] | `ai` | [[Phase 6 - AI Assist\|6]] |
| [[AI Schema Context]] | `ai` | [[Phase 6 - AI Assist\|6]] |
| [[AI Assist]] | `ai` | [[Phase 6 - AI Assist\|6]] |
| [[Agent Runtime]] | `agent` | [[Phase 7 - Agent\|7]] |
| [[Agent Tools]] | `agent` | [[Phase 7 - Agent\|7]] |
| [[Safety Guard]] | `agent` | [[Phase 7 - Agent\|7]] |
| [[MCP Integration]] | `agent` | [[Phase 7 - Agent\|7]] |

## Live view (needs the Dataview plugin)
```dataview
TABLE phase, layer, status, crate FROM "Modules" SORT phase ASC
```

Back to [[Home]]
