---
type: adr
status: accepted
tags: [adr]
---
# ADR-002: UI component library

**Context:** GPUI ships primitives (div, list, text), not a widget set. The community `gpui-component` (0.11 on crates.io) is built against `gpui-pre` forks, not the Zed revision we pin in [[ADR-005 Vendored GPUI and toolchain]], so adopting it would mean two GPUI versions.

**Decision:** Build our own [[UI Kit]] in `crates/ui`, borrowing patterns from Zed's examples. Revisit only if `gpui-component` tracks upstream GPUI.

**Built in Phase 0:** Button, TextInput (IME, selection, clipboard), ListItem, TreeItem, Tab/TabBar (with context menu hook), SectionHeader, StatusBar, ResizeHandle, Modal, Toast/ToastStack, ContextMenu.

**Consequences:** We control the look and behaviour fully, and own the maintenance. The [[Data Grid]] and [[SQL Editor]] are custom regardless.

Back to [[Decision Log]]
