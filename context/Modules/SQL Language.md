---
type: module
status: done
phase: 3
layer: Core
crate: sql_lang
tags: [module, phase-3, layer/core]
---
# SQL Language

> Parsing, splitting, highlighting, formatting and completion for SQL.

**Phase:** [[Phase 3 - SQL Editor]] · **Layer:** [[Architecture#Core|Core]] · **Crate:** `sql_lang`

## Scope
- sqlparser-rs for statement splitting
- tree-sitter-sql highlighting
- Completion from [[Schema Introspection]]

## Depends on
- [[Schema Introspection]]

## Used by
- [[SQL Editor]]
- [[Safety Guard]]

## Notes / open questions
- 

Back to [[Modules Index]] · [[Progress Tracker]]
