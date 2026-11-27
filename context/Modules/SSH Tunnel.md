---
type: module
status: done
phase: 5
layer: Data
crate: net
tags: [module, phase-5, layer/data]
---
# SSH Tunnel

> SSH port forwarding (russh) and SSL cert config per connection.

**Phase:** [[Phase 5 - Power Tools]] · **Layer:** [[Architecture#Data|Data]] · **Crate:** `net`

## Scope
- _To be detailed when the phase starts._

## Depends on
- [[Connection Manager]]
- [[Secrets (Keychain)]]

## Used by
- _(none yet)_

## Notes / open questions
- Implemented with the system ssh, see [[ADR-008 System ssh and client tools]]. SSL: Verify CA / Verify full with CA, client cert and key files (Postgres and MySQL).

Back to [[Modules Index]] · [[Progress Tracker]]
