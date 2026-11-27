---
type: phase
phase: 1
status: done
tags: [phase]
---
# Phase 1 — Connections & Explorer

> Save and open Postgres/MySQL connections; browse schemas in a sidebar tree.

**Previous:** [[Phase 0 - Foundation]] · **Next:** [[Phase 2 - Data Browser]]

## Modules
- [[Connection Manager]]
- [[Secrets (Keychain)]]
- [[DB Core]]
- [[Postgres Driver]]
- [[MySQL Driver]]
- [[Schema Introspection]]
- [[Explorer Sidebar]]
- [[Workspace Tabs]]

## Deliverables
- Connection form (host, port, user, db, SSL mode) with Test button
- Passwords in macOS Keychain, never in plain files
- `Driver` trait in db-core; Postgres + MySQL implementations
- Introspect databases → schemas → tables/views/functions → columns/indexes/FKs
- Sidebar tree with lazy loading, search filter, refresh
- Connect to local MySQL (3306) and Postgres 18 (5432) end-to-end
- Open table in a new tab

## Done when
- All deliverables checked in [[Progress Tracker#Phase 1 — Connections & Explorer]]
- Demo recorded and notes added below

## Notes
- Explorer: click a connection to connect; click ▸ to expand; click a table to open its structure; right-click for Connect/Disconnect, Refresh, Edit, Delete, Copy Name.
- Filter searches connection names and every **loaded** node.
- See [[ADR-006 Driver interface]].

Back to [[Roadmap]]
