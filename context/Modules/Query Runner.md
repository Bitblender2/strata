---
type: module
status: done
phase: 2
layer: Data
crate: query
tags: [module, phase-2, layer/data]
---
# Query Runner

> Executes queries, streams results, handles cancel, timing and errors.

**Phase:** [[Phase 2 - Data Browser]] · **Layer:** [[Architecture#Data|Data]] · **Crate:** `query`

## Scope
- Multiple statements → multiple results
- Row limits, timeouts

## Depends on
- [[DB Core]]
- [[Result Model]]

## Used by
- [[Export & Import]]
- [[SQL Editor]]
- [[Structure Editor]]
- [[Transactions]]
- [[Explain Visualizer]]
- [[Server Monitor]]
- [[Agent Tools]]

## Notes / open questions
- Phase 2: table paging runs through `fetch_rows` with abortable tasks (`db_runtime::spawn_abortable`) and a generation counter so stale pages are ignored.
- Phase 3: `DatabaseSession::execute` runs statements one by one on one connection (text protocol), stops at the first error, caps rows per result (`query_row_limit`), and reports error lines. `cancel` uses `pg_cancel_backend` / `KILL QUERY` via the backend id captured in `ExecutionHandle` (verified: a 10 s `pg_sleep` cancelled in ~0.5 s).

Back to [[Modules Index]] · [[Progress Tracker]]
