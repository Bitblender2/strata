---
type: module
status: in-progress
phase: 7
layer: AI
crate: agent
tags: [module, phase-7, layer/ai]
---
# Safety Guard

> Classifies SQL (read/write/DDL), enforces read-only, approvals, limits.

**Phase:** [[Phase 7 - Agent]] · **Layer:** [[Architecture#AI|AI]] · **Crate:** `agent`

## Scope
- _To be detailed when the phase starts._

## Depends on
- [[SQL Language]]
- [[Connection Manager]]

## Used by
- [[Agent Runtime]]

## Notes / open questions
- Layer 1: `sql_lang::read_only_violation` (one statement, read kinds only, no write keywords anywhere, no dangerous functions). Layer 2: drivers' `query_read_only` (Postgres `BEGIN READ ONLY` + 15 s `statement_timeout`; MySQL `START TRANSACTION READ ONLY` + `MAX_EXECUTION_TIME`; SQLite `PRAGMA query_only`), always rolled back. MySQL DDL would implicitly commit, so layer 1 is what stops it.

Back to [[Modules Index]] · [[Progress Tracker]]
