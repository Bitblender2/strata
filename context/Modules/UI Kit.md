---
type: module
status: done
phase: 0
layer: UI
crate: ui
tags: [module, phase-0, layer/ui]
---
# UI Kit

> Reusable GPUI components every screen is built from.

**Phase:** [[Phase 0 - Foundation]] · **Layer:** [[Architecture#UI|UI]] · **Crate:** `ui`

## Scope
- Button, IconButton, TextInput, Checkbox, Select
- List, Tree, Tabs, SplitPane, Modal, Toast, ContextMenu, Tooltip
- Focus handling and keyboard navigation

## Depends on
- [[Theme]]

## Used by
- [[App Shell]]
- [[Connection Manager]]
- [[Explorer Sidebar]]
- [[Workspace Tabs]]
- [[Data Grid]]
- [[SQL Editor]]
- [[Command Palette]]
- [[AI Chat Panel]]

## Notes / open questions
- Added in Phases 1–2: Checkbox, SegmentedControl, Dropdown (entity), masked TextInput, disabled Button, TreeItem with detail, toggle and right-click.

Back to [[Modules Index]] · [[Progress Tracker]]
