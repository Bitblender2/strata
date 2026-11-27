---
type: phase
phase: 3
status: done
tags: [phase]
---
# Phase 3 — SQL Editor

> Write and run SQL with highlighting, autocomplete, history and saved queries.

**Previous:** [[Phase 2 - Data Browser]] · **Next:** [[Phase 4 - Editing & Structure]]

## Modules
- [[SQL Editor]]
- [[SQL Language]]
- [[Query History]]
- [[Saved Queries]]
- [[Command Palette]]

## Deliverables
- Multi-line editor with selection, undo/redo, line numbers
- Run all / run selection / run statement under cursor
- Multiple result sets as result tabs; errors with line markers
- Syntax highlighting (tree-sitter-sql)
- Schema-aware autocomplete (tables, columns, keywords)
- Format SQL
- Query history (searchable) and saved queries / snippets
- Command palette (cmd-shift-p) for every action

## Done when
- All deliverables checked in [[Progress Tracker#Phase 3 — SQL Editor]]
- Demo recorded and notes added below

## Notes
- Query tab: connection + database pickers, ▶ Run (⌘↵ statement under cursor or selection), Run All (⇧⌘↵), Cancel (⌘.), Format (⇧⌘F), Save (⌘S).
- Results: one tab per statement (rows, affected count, or error); errors highlight the editor line.
- Destructive statements (DROP/ALTER/TRUNCATE, UPDATE/DELETE without WHERE) ask first when `confirm_destructive_queries` is on or the connection is production.
- Autocomplete: keywords, schemas, tables/views, and columns of tables in FROM/JOIN (aliases and `table.` resolved); columns load on demand.
- History (⌘Y): every statement is recorded (time, duration, rows, error); searchable; Saved tab lists named queries.
- Command palette: ⇧⌘P.
- Explorer: right-click a connection → New Query; a table → Select Top 100 in Query.
- Verified through the UI: typed queries ran on Local MySQL, the error was recorded, and Save stored a named query.

Back to [[Roadmap]]
