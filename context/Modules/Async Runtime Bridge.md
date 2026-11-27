---
type: module
status: done
phase: 0
layer: Data
crate: db_runtime
tags: [module, phase-0, layer/data]
---
# Async Runtime Bridge

> Runs a Tokio runtime on background threads for sqlx and bridges results back to GPUI's executor.

**Phase:** [[Phase 0 - Foundation]] · **Layer:** [[Architecture#Data|Data]] · **Crate:** `db_runtime`

## Scope
- Spawn DB work on Tokio, await from GPUI tasks
- Cancellation propagation

## Depends on
- _(none)_

## Used by
- [[DB Core]]

## Notes / open questions
- 

Back to [[Modules Index]] · [[Progress Tracker]]
