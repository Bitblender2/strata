---
type: adr
status: accepted
tags: [adr, data]
---
# ADR-006: Driver interface

**Context:** The explorer, table views and later the query runner and agent need one way to talk to Postgres and MySQL.

**Decision:**
- `db_core::DatabaseSession` is an object-safe trait (boxed futures) shared as `Arc<dyn DatabaseSession>`, so the UI never knows which driver it is using.
- `db_core` holds only types and the trait (no GPUI, no Tokio). The Tokio bridge moved to its own crate, `db_runtime` ([[Async Runtime Bridge]]).
- [[Postgres Driver]] keeps **one pool per database**, opened lazily, because a Postgres connection is bound to one database. Read-only sets `default_transaction_read_only=on`.
- [[MySQL Driver]] uses one pool; MySQL "databases" are shown as databases with no schema level (`DriverKind::has_schemas() == false`). Read-only runs `SET SESSION TRANSACTION READ ONLY` on each new connection.
- Catalog queries live in each driver's `queries.rs`. MySQL casts catalog text to `CHAR` so it always decodes as UTF-8. Rows are read with `try_get`, never `get`, so bad data becomes an error, not a crash.
- Passwords are read from the Keychain inside the DB task ([[Secrets (Keychain)]]); they are never stored in `strata.db`.

**Consequences:** Adding SQLite ([[SQLite Driver]]) means implementing the same trait. Query execution ([[Query Runner]]) will extend the trait in Phase 2.

Back to [[Decision Log]]
