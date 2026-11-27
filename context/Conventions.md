---
type: hub
tags: [hub]
---
# Conventions

## Code
- **No comments in code.** No `//`, `/* */`, `///` or `//!`, and no commented-out code. Explain with clear names and small functions; explanations belong in this vault.
- One crate per module group (see [[Architecture]]). UI crates may depend on data crates, never the reverse.
- No `unwrap()` outside tests; errors use `anyhow` in the app and `thiserror` in libraries.
- Every user-facing command is a GPUI action, so it shows up in the [[Command Palette]].
- Every SQL statement the app or AI generates is shown to the user before it runs, if it writes.

## Notes (this vault)
- One note per module in `Modules/`, created from [[Module Template]].
- Update the module's `status` frontmatter: `not-started` → `in-progress` → `done`.
- Tick the matching box in [[Progress Tracker]] and add a line to [[Changelog]].
- Record important choices as an ADR in `Decisions/` and link it from [[Decision Log]].
- Link generously with `[[wikilinks]]`; the graph view is the map.

## Git
- Branch per phase deliverable: `phase-1/connection-form`.
- Conventional commits: `feat(grid): ...`, `fix(mysql): ...`.

Back to [[Home]]
