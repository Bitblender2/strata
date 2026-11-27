---
type: module
status: done
phase: 1
layer: Data
crate: db_core
tags: [module, phase-1, layer/data]
---
# DB Core

> Driver-agnostic types and the `Driver` / `Connection` traits.

**Phase:** [[Phase 1 - Connections & Explorer]] · **Layer:** [[Architecture#Data|Data]] · **Crate:** `db_core`

## Scope
- Value types, column metadata, result batches
- Driver trait: connect, query, stream, cancel, introspect
- Dialect info (quoting, LIMIT syntax)

## Depends on
- [[Async Runtime Bridge]]

## Used by
- [[Connection Manager]]
- [[Postgres Driver]]
- [[MySQL Driver]]
- [[SQLite Driver]]
- [[Schema Introspection]]
- [[Query Runner]]
- [[Result Model]]

## Notes / open questions
- 

Back to [[Modules Index]] · [[Progress Tracker]]
