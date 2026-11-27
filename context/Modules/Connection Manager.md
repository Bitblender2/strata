---
type: module
status: done
phase: 1
layer: UI
crate: app
tags: [module, phase-1, layer/ui]
---
# Connection Manager

> Create, edit, test, group and open database connections.

**Phase:** [[Phase 1 - Connections & Explorer]] · **Layer:** [[Architecture#UI|UI]] · **Crate:** `app`

## Scope
- Connection form + Test
- Groups / colors / favorites
- Read-only flag per connection (also used by [[Safety Guard]])

## Depends on
- [[DB Core]]
- [[Secrets (Keychain)]]
- [[App Storage]]
- [[UI Kit]]

## Used by
- [[Explorer Sidebar]]
- [[SSH Tunnel]]
- [[Safety Guard]]

## Notes / open questions
- 

Back to [[Modules Index]] · [[Progress Tracker]]
