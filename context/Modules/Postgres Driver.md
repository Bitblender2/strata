---
type: module
status: done
phase: 1
layer: Data
crate: db_postgres
tags: [module, phase-1, layer/data]
---
# Postgres Driver

> Postgres implementation of [[DB Core]] via sqlx.

**Phase:** [[Phase 1 - Connections & Explorer]] · **Layer:** [[Architecture#Data|Data]] · **Crate:** `db_postgres`

## Scope
- pg_catalog / information_schema introspection
- Cancel via pg_cancel_backend

## Depends on
- [[DB Core]]

## Used by
- _(none yet)_

## Notes / open questions
- Verified live on local Postgres 18.3: catalog, paging and count queries across 4 databases (`STRATA_TEST_PG_HOST`/`STRATA_TEST_PG_PASSWORD` gate the test).

Back to [[Modules Index]] · [[Progress Tracker]]
