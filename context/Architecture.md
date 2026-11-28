---
type: hub
tags: [hub, architecture]
---
# Architecture

```
┌──────────────────────── UI (GPUI) ────────────────────────┐
│ App Shell · Explorer · Tabs · Data Grid · SQL Editor · AI │
└───────────────┬───────────────────────────┬───────────────┘
                │ entities / actions        │
┌───────────────▼──────────┐   ┌────────────▼──────────────┐
│ Core                     │   │ AI                        │
│ settings, storage,       │   │ provider, schema context, │
│ secrets, sql language    │   │ assist, agent, safety     │
└───────────────┬──────────┘   └────────────┬──────────────┘
                │                           │ tools
┌───────────────▼───────────────────────────▼───────────────┐
│ Data: db_core traits → postgres / mysql / sqlite drivers   │
│ query runner, result model, introspection (Tokio + sqlx)   │
└────────────────────────────────────────────────────────────┘
```

## UI
GPUI views and elements. State lives in GPUI entities; views render it. Modules: [[App Shell]], [[UI Kit]], [[Theme]], [[Explorer Sidebar]], [[Workspace Tabs]], [[Data Grid]], [[SQL Editor]], [[Command Palette]], [[AI Chat Panel]].

## Data
Driver-agnostic [[DB Core]] traits with [[Postgres Driver]], [[MySQL Driver]] and [[SQLite Driver]] implementations. sqlx runs on a Tokio runtime behind the [[Async Runtime Bridge]] ([[ADR-003 Async runtime bridge]]). The UI never touches a driver directly; it goes through [[Query Runner]] and [[Schema Introspection]].

## Core
[[Settings]], [[App Storage]], [[Secrets (Keychain)]], [[SQL Language]], [[Logging & Diagnostics]].

## AI
[[AI Provider]] talks the OpenAI chat-completions format to any compatible endpoint. [[Agent Runtime]] runs tool calls through [[Agent Tools]], and every SQL statement passes the [[Safety Guard]]. See [[AI Overview]].

## Cargo workspace layout (planned)
```
GPUI/
├─ Cargo.toml            # workspace, pinned gpui rev
├─ crates/
│  ├─ app/               # binary: shell, explorer, tabs, palette
│  ├─ ui/  theme/  paths/  settings/  storage/  secrets/
│  ├─ db_core/  db_runtime/  db_postgres/  db_mysql/  db_sqlite/  net/
│  ├─ introspect/  query/  grid/  editor/  sql_lang/
│  ├─ transfer/  net/  diagram/
│  ├─ ai/  (agent next)
└─ context/              # this vault
```

## Data flow: running a query
1. [[SQL Editor]] dispatches a `RunQuery` action ([[Actions & Keymap]]).
2. [[Query Runner]] sends it to the driver on Tokio and streams batches back.
3. [[Result Model]] is updated; [[Data Grid]] re-renders only the visible rows.
4. The query is recorded in [[Query History]].

Back to [[Home]]
