---
type: phase
phase: 4
status: done
tags: [phase]
---
# Phase 4 — Editing & Structure

> Edit rows safely and view/alter table structure.

**Previous:** [[Phase 3 - SQL Editor]] · **Next:** [[Phase 5 - Power Tools]]

## Modules
- [[Inline Editing]]
- [[Structure Editor]]
- [[FK Navigation]]
- [[Transactions]]

## Deliverables
- Inline cell edit with pending-changes buffer (review → apply / discard)
- Insert / duplicate / delete rows; generated SQL preview
- Transaction mode: manual commit / rollback indicator
- Structure tab: columns, indexes, FKs, triggers, DDL view
- Alter table via forms with DDL preview before apply
- Click FK value → jump to referenced row

## Done when
- All deliverables checked in [[Progress Tracker#Phase 4 — Editing & Structure]]
- Demo recorded and notes added below

## Notes
- **Row editing** (Data tab): double-click or ↵ edits a cell; right-click → Set NULL / Set DEFAULT / Duplicate / Delete (⌘⌫); "+ Row" adds a row. Edits are pending (amber cells, green new rows, red deleted rows) until **Review & Apply** (⌘S) shows the generated SQL and runs it in one transaction. Every UPDATE/DELETE must affect exactly one row or the whole batch rolls back.
- Editing needs a primary key and a non-read-only connection; views are not editable. Cells truncated at 2000 characters can't be edited in the grid.
- Paging, sorting, search, filters and refresh are blocked while changes are pending.
- **Structure**: Columns (+ Add / Edit / Drop), Indexes (+ Add / Drop), Foreign Keys, Triggers, DDL (Postgres DDL is rebuilt from the catalog; MySQL uses SHOW CREATE TABLE). Every change shows its SQL before running; Postgres DDL runs in a transaction.
- **FK navigation**: foreign-key cells are links; ⌘-click or right-click → Open Referenced Row opens (or refilters) the referenced table.
- **Transactions**: query tabs have Auto-commit / Manual commit. Manual keeps one connection in an open transaction with Commit / Rollback; switching connection/database or closing the tab rolls back.
- SQL generation lives in `db_core::mutation` and `db_core::ddl` (tested); drivers implement `apply_mutations`, `run_ddl`, `table_ddl`, `open_transaction` (live-tested in throwaway `strata_test` schema/database).

Back to [[Roadmap]]
