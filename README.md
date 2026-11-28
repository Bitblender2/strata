<p align="center">
  <img src="assets/brand/strata-icon-256.png" width="128" height="128" alt="Strata logo">
</p>

<h1 align="center">Strata</h1>

A fast, native database manager for PostgreSQL, MySQL and SQLite, written in Rust with [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui), the GPU-accelerated UI framework behind the Zed editor.

> **Status: early development.** Strata is developed on macOS. CI also builds it for Linux and Windows, but those builds are less tested. Expect rough edges and breaking changes.

New to Strata? Read the [user guide](docs/USER_GUIDE.md).

## Features

**Connections**
- PostgreSQL, MySQL and SQLite, with SSL modes (including CA and client certificates), SSH tunnels, and read-only and production flags
- Passwords stored in the system keychain, never in Strata's files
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
- Command palette (⇧⌘P), and custom shortcuts in `keymap.toml` (⇧⌘/ lists all bindings)

**Tools**
- EXPLAIN / ANALYZE plan trees, a server monitor with query cancellation, users and roles
- ER diagrams, CSV/JSON import, and backup and restore
- Restores your query tabs on launch; local-only crash reports; a notice when a new release is out

**Ciel, the AI assistant** (works with any OpenAI-compatible provider: OpenAI, OpenRouter, Groq, Together, Azure OpenAI, Ollama, LM Studio, or a custom URL)
- Ask Ciel questions in plain language (⌘K in a query tab); Ciel can run read-only queries and shows the results as tables
- Write SQL, explain queries, fix errors and suggest optimizations; generated SQL is inserted, never run for you
- Proposed changes run only after you approve them, with a dry-run row count first
- Per-connection AI access (off, schema only, read data, propose changes); production connections never allow AI changes
- API keys stay in the system keychain

### Use Strata's database tools from other AI apps (MCP)

`strata mcp` runs a [Model Context Protocol](https://modelcontextprotocol.io) server over stdio with read-only tools (`list_tables`, `describe_table`, `run_query`) for one of your saved connections. Passwords come from the Keychain, and the connection's AI access setting applies.

```json
{
  "mcpServers": {
    "strata-shop": {
      "command": "/path/to/strata",
      "args": ["mcp", "--connection", "Local PostgreSQL", "--database", "shop"]
    }
  }
}
```

## Roadmap

1. ~~Foundation~~ · ~~Connections & explorer~~ · ~~Data browser~~ · ~~SQL editor~~
2. ~~Editing rows and structure, transactions, foreign-key navigation~~
3. ~~SSH tunnels, SQLite, ER diagrams, EXPLAIN, server monitor, import/export, backups~~
4. ~~AI assist with any OpenAI-compatible provider~~ · ~~Database agent with guardrails and MCP server~~
5. Packaging for macOS, Linux and Windows, CI and releases (in progress)

The full plan, architecture notes and decision records are in [`context/`](context/), an [Obsidian](https://obsidian.md) vault. Start at [`context/Home.md`](context/Home.md).

## Building from source

Requirements: [rustup](https://rustup.rs) and git. On macOS, Xcode or the Xcode command-line tools. On Linux, the development packages listed in [`.github/workflows/ci.yml`](.github/workflows/ci.yml). On Windows, Visual Studio Build Tools and Git for Windows (the vendor script runs in Git Bash).

```sh
git clone https://github.com/Bitblender2/strata.git
cd strata
./scripts/fetch_vendor.sh
cargo run -p strata
```

To get a `Strata.app` with its icon (in `target/bundle/`), run `./scripts/bundle_macos.sh` (add `--debug` for a faster, unoptimized build). The icons are generated from `assets/brand/*.svg` by `./scripts/build_icons.sh`.

- `scripts/fetch_vendor.sh` downloads one pinned commit of GPUI and its dependencies into `vendor/` (about 56 MB). Only the folders GPUI needs are fetched.
- The Rust toolchain is pinned in `rust-toolchain.toml`; rustup installs it automatically on the first build.
- Development builds compile GPUI's shaders at startup, so Xcode's separate Metal toolchain is not required.

### Releases

Pushing a tag such as `v0.1.0` runs [`.github/workflows/release.yml`](.github/workflows/release.yml). It builds a universal macOS DMG, a Linux tarball and a Windows zip, and publishes them as a GitHub release. The tag must match the version in `Cargo.toml`. macOS signing and notarization run only when the Apple secrets are set in the repository; without them the app is ad-hoc signed.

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
| `db_postgres`, `db_mysql`, `db_sqlite` | Database drivers built on sqlx |
| `net` | SSH tunnels |
| `ai` | OpenAI-compatible client and agent tools |
| `storage`, `settings`, `secrets`, `paths` | App database, settings file, keychain access and file locations |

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
