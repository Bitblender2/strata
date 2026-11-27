# Strata

A fast, native database manager for PostgreSQL and MySQL, written in Rust with [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui), the GPU-accelerated UI framework behind the Zed editor.

> **Status: early development.** Strata works on macOS today. Linux and Windows builds are planned. Expect rough edges and breaking changes.

## Features

**Connections**
- PostgreSQL and MySQL, with SSL modes, read-only and production flags
- Passwords stored in the macOS Keychain, never in Strata's files
- Explorer tree: connections → databases → schemas → tables, views, functions → columns, loaded on demand

**Browsing data**
- Virtualized data grid that stays smooth on large tables
- Server-side paging, sorting, an all-column row search, and a filter builder (values are always bound parameters)
- Resize, hide and reorder columns; type-aware cells; a value panel with pretty-printed JSON
- Copy cells or rows as TSV, CSV, JSON or `INSERT` statements
- Table structure: columns, indexes and foreign keys

**SQL editor**
- Syntax highlighting, line numbers, undo/redo, comment toggling, formatting
- Run the statement under the cursor, the selection, or everything; one result tab per statement
- Schema-aware autocomplete that understands table aliases
- Server-side query cancellation, with error lines marked in the editor
- Confirmation before destructive statements
- Query history and saved queries
- Command palette (⇧⌘P)

## Roadmap

1. ~~Foundation~~ · ~~Connections & explorer~~ · ~~Data browser~~ · ~~SQL editor~~
2. Editing rows and table structure, transactions, foreign-key navigation
3. SSH tunnels, SQLite, ER diagrams, EXPLAIN visualizer, server monitor, import/export
4. AI assist using any OpenAI-compatible provider (OpenAI, OpenRouter, Groq, Ollama, LM Studio, …)
5. A database agent with strict guardrails: read-only by default, every write needs approval
6. Packaging for macOS, Linux and Windows

The full plan, architecture notes and decision records are in [`context/`](context/), an [Obsidian](https://obsidian.md) vault. Start at [`context/Home.md`](context/Home.md).

## Building from source

Requirements: macOS, [rustup](https://rustup.rs) and Xcode (or the Xcode command-line tools).

```sh
git clone https://github.com/Bitblender2/strata.git
cd strata
./scripts/fetch_vendor.sh
cargo run -p strata
```

- `scripts/fetch_vendor.sh` downloads one pinned commit of GPUI and its dependencies into `vendor/` (about 56 MB). Only the folders GPUI needs are fetched.
- The Rust toolchain is pinned in `rust-toolchain.toml`; rustup installs it automatically on the first build.
- Development builds compile GPUI's shaders at startup, so Xcode's separate Metal toolchain is not required.

### Tests

```sh
cargo test --workspace
```

Live database tests run only when these variables are set:

```sh
STRATA_TEST_PG_HOST=localhost STRATA_TEST_PG_PASSWORD=… \
STRATA_TEST_MYSQL_HOST=127.0.0.1 cargo test --workspace
```

## Project layout

| Crate | Purpose |
|---|---|
| `app` | The Strata application: workspace, explorer, table and query tabs |
| `ui`, `theme` | Component kit and dark/light themes |
| `editor`, `sql_lang` | SQL editor; tokenizer, statement splitting and formatter |
| `grid`, `transfer` | Data grid; copy formats |
| `db_core`, `db_runtime` | Driver interface and shared types; Tokio bridge for GPUI |
| `db_postgres`, `db_mysql` | Database drivers built on sqlx |
| `storage`, `settings`, `secrets`, `paths` | App database, settings file, Keychain access and file locations |

## Contributing

Issues and pull requests are welcome. Two project rules:

- No comments in code. Use clear names and small functions; explanations go in `context/`. `python3 scripts/check_no_comments.py .` checks this.
- `cargo test --workspace` must pass, with no compiler warnings.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
