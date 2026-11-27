---
type: adr
status: accepted
tags: [adr]
---
# ADR-003: Async runtime bridge
**Context:** sqlx needs Tokio; GPUI has its own executor tied to the platform event loop.
**Decision:** Run a multi-threaded Tokio runtime on background threads; DB futures are spawned there and their results are awaited from GPUI tasks through channels. See [[Async Runtime Bridge]].
**Consequences:** The UI thread never blocks; cancellation must be passed through explicitly ([[Query Runner]]).

Back to [[Decision Log]]
