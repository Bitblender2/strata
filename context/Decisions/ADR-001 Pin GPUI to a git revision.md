---
type: adr
status: accepted
tags: [adr]
---
# ADR-001: Pin GPUI to a git revision
**Context:** GPUI is pre-1.0 with frequent breaking changes.
**Decision:** Depend on `gpui` from the Zed repo at a fixed `rev`, and upgrade deliberately, one bump per PR.
**Consequences:** Builds are reproducible; upgrades are planned work. Affects [[App Shell]] and [[UI Kit]].

Back to [[Decision Log]]
