---
type: phase
phase: 5
status: done
tags: [phase]
---
# Phase 5 — Power Tools

> Everything a pro DB client needs beyond browsing.

**Previous:** [[Phase 4 - Editing & Structure]] · **Next:** [[Phase 6 - AI Assist]]

## Modules
- [[SSH Tunnel]]
- [[SQLite Driver]]
- [[ER Diagram]]
- [[Explain Visualizer]]
- [[Server Monitor]]
- [[Users & Roles]]
- [[Backup & Restore]]

## Deliverables
- SSH tunnel + SSL certs per connection
- SQLite driver
- ER diagram of a schema (auto layout, export PNG/SVG)
- EXPLAIN / EXPLAIN ANALYZE visualizer
- Server monitor: sessions, running queries, locks, kill query
- Users & roles / grants viewer
- Import CSV/JSON into table; export table/query; dump & restore (pg_dump / mysqldump)

## Done when
- All deliverables checked in [[Progress Tracker#Phase 5 — Power Tools]]
- Demo recorded and notes added below

## Notes
- **SSH / SSL**: connection form has an SSH tunnel section (host, port, user, key; uses ssh-agent and ~/.ssh/config) and SSL Verify CA / Verify full with certificate files. Migration 2 added the columns.
- **SQLite**: third driver (`crates/db_sqlite`) with browsing, editing, queries, DDL, transactions, EXPLAIN QUERY PLAN; file picker in the form.
- **Server monitor** (right-click a connection): Sessions (auto-refresh 2 s, cancel query / end session with confirmation), Locks (Postgres `pg_blocking_pids`, MySQL `sys.innodb_lock_waits`), Users & Roles with privileges.
- **EXPLAIN**: Explain (⌘E) and Explain Analyze (⇧⌘E, read queries only) render a plan tree with cost bars, estimates vs actual rows (amber when off 10×), timing. Parsers for Postgres JSON, MySQL JSON v1 and v2 (MySQL 9 default), MySQL text, SQLite.
- **ER diagram** (right-click a schema, or a MySQL/SQLite database): related tables placed together, draggable cards, foreign-key curves, Export SVG.
- **Import / export**: table Data tab Import… (CSV/JSON preview + column matching, one transaction) and Export… (loaded rows or entire table with filters); query results Export…; format follows the extension.
- **Backup / restore** (right-click a database): pg_dump/pg_restore/psql, mysqldump/mysql, SQLite `VACUUM INTO`; restore asks first.

Back to [[Roadmap]]
