---
type: module
status: in-progress
phase: 8
layer: Core
crate: -
tags: [module, phase-8, layer/core]
---
# Testing & CI

> Unit tests, gpui::test UI tests, Docker DB fixtures, CI.

**Phase:** [[Phase 8 - Polish & Distribution]] · **Layer:** [[Architecture#Core|Core]] · **Crate:** `-`

## Scope
- Started in Phase 0, hardened in Phase 8
- `.github/workflows/ci.yml`: comment check, `cargo test --workspace` and a build on macOS; builds on Linux (apt libraries listed in the workflow) and Windows (Git Bash runs `fetch_vendor.sh`, with MSYS path conversion off).
- Live database and AI tests are gated by environment variables and skipped in CI.

## Depends on
- _(none)_

## Used by
- _(none yet)_

## Notes / open questions
- 

Back to [[Modules Index]] · [[Progress Tracker]]
