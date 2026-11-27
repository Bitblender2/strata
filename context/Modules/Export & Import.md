---
type: module
status: in-progress
phase: 2
layer: Data
crate: transfer
tags: [module, phase-2, layer/data]
---
# Export & Import

> Copy/export results and import files into tables.

**Phase:** [[Phase 2 - Data Browser]] · **Layer:** [[Architecture#Data|Data]] · **Crate:** `transfer`

## Scope
- CSV, JSON, SQL INSERT, Markdown
- CSV/JSON import wizard (Phase 5)

## Depends on
- [[Result Model]]
- [[Query Runner]]

## Used by
- [[Backup & Restore]]

## Notes / open questions
- `crates/transfer`: TSV, CSV (RFC 4180), JSON (keeps column order), INSERT statements (dialect quoting), all tested. File export/import is still to do.

Back to [[Modules Index]] · [[Progress Tracker]]
