---
type: module
status: done
phase: 7
layer: AI
crate: agent
tags: [module, phase-7, layer/ai]
---
# MCP Integration

> Expose app tools as an MCP server; connect to external MCP servers.

**Phase:** [[Phase 7 - Agent]] · **Layer:** [[Architecture#AI|AI]] · **Crate:** `agent`

## Scope
- _To be detailed when the phase starts._

## Depends on
- [[Agent Tools]]

## Used by
- _(none yet)_

## Notes / open questions
- `strata mcp --connection <name> [--database <db>]`: stdio JSON-RPC (initialize, ping, tools/list, tools/call) with list_tables, describe_table, run_query. Read-only always (AI access capped at Read data), honours the connection's AI access and the Live data setting. Verified with the real binary against local MySQL.
- Not done: consuming external MCP servers inside Strata.

Back to [[Modules Index]] · [[Progress Tracker]]
