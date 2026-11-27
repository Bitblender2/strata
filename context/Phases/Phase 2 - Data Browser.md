---
type: phase
phase: 2
status: done
tags: [phase]
---
# Phase 2 — Data Browser

> Fast, virtualized grid to view table data with paging, sorting and filtering.

**Previous:** [[Phase 1 - Connections & Explorer]] · **Next:** [[Phase 3 - SQL Editor]]

## Modules
- [[Data Grid]]
- [[Query Runner]]
- [[Result Model]]
- [[Cell Viewer]]
- [[Export & Import]]

## Deliverables
- Virtualized grid (uniform_list) handling 1M+ rows smoothly
- Server-side paging, sort by column, filter builder (WHERE)
- Column resize / reorder / hide, sticky header, row numbers
- Type-aware rendering: NULL, JSON, dates, binary, long text
- Cell / row viewer panel (JSON pretty view)
- Copy selection as TSV / CSV / JSON / INSERT statements
- Query cancellation + elapsed time + row count in status bar

## Done when
- All deliverables checked in [[Progress Tracker#Phase 2 — Data Browser]]
- Demo recorded and notes added below

## Notes
- Added after completion: all-column row search with highlighting.
- Started early at the user's request: table tabs open on **Data** (grid) first, with Columns / Indexes / Foreign Keys as sub-tabs.
- Drivers: `fetch_rows` (LIMIT n+1 to detect more, order by PK or clicked column, cells capped at 2000 chars, Postgres `::text`, MySQL `CAST AS CHAR` with lossy byte fallback) and `count_rows`.

Back to [[Roadmap]]
