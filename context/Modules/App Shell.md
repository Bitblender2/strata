---
type: module
status: done
phase: 0
layer: UI
crate: app
tags: [module, phase-0, layer/ui]
---
# App Shell

> Binary entry point: creates the GPUI Application, root window and top-level layout (sidebar, tab area, status bar).

**Phase:** [[Phase 0 - Foundation]] · **Layer:** [[Architecture#UI|UI]] · **Crate:** `app`

## Scope
- Window creation and lifecycle
- Root view composing [[Explorer Sidebar]], [[Workspace Tabs]], status bar
- Menu bar (macOS) wiring to [[Actions & Keymap]]

## Depends on
- [[UI Kit]]
- [[Theme]]
- [[Settings]]
- [[Actions & Keymap]]
- [[Logging & Diagnostics]]

## Used by
- _(none yet)_

## Notes / open questions
- 

Back to [[Modules Index]] · [[Progress Tracker]]
