---
type: module
status: done
phase: 1
layer: Data
crate: introspect
tags: [module, phase-1, layer/data]
---
# Schema Introspection

> Builds a cached schema model (dbs, schemas, tables, columns, indexes, FKs).

**Phase:** [[Phase 1 - Connections & Explorer]] · **Layer:** [[Architecture#Data|Data]] · **Crate:** `introspect`

## Scope
- Lazy loading per node
- Cache + refresh
- Feeds autocomplete and [[AI Schema Context]]

## Depends on
- [[DB Core]]

## Used by
- [[Explorer Sidebar]]
- [[SQL Language]]
- [[Structure Editor]]
- [[FK Navigation]]
- [[ER Diagram]]
- [[Users & Roles]]
- [[AI Schema Context]]
- [[Agent Tools]]

## Notes / open questions
- Phase 1: catalog queries live in each driver; the explorer caches loaded children per tree node and drops them on Refresh. A shared cached schema model for autocomplete and AI comes with [[SQL Language]] and [[AI Schema Context]].

Back to [[Modules Index]] · [[Progress Tracker]]
