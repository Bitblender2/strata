---
type: module
status: done
phase: 0
layer: Core
crate: storage
tags: [module, phase-0, layer/core]
---
# App Storage

> Local SQLite file for app data: connections (minus secrets), history, saved queries, workspaces.

**Phase:** [[Phase 0 - Foundation]] · **Layer:** [[Architecture#Core|Core]] · **Crate:** `storage`

## Scope
- Migrations
- Repositories for each data type

## Depends on
- _(none)_

## Used by
- [[Settings]]
- [[Connection Manager]]
- [[Workspace Tabs]]
- [[Query History]]
- [[Saved Queries]]

## Notes / open questions
- 

Back to [[Modules Index]] · [[Progress Tracker]]
