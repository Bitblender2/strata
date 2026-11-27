---
type: phase
phase: 7
status: planned
tags: [phase]
---
# Phase 7 — Agent

> Tool-calling agent that can explore and query the database under strict guardrails.

**Previous:** [[Phase 6 - AI Assist]] · **Next:** [[Phase 8 - Polish & Distribution]]

## Modules
- [[Agent Runtime]]
- [[Agent Tools]]
- [[Safety Guard]]
- [[MCP Integration]]

## Deliverables
- Agent loop over OpenAI tool-calling format (see [[OpenAI-Compatible Providers]])
- Tools: list_schemas, describe_table, sample_rows, run_read_query, explain, propose_write
- Read-only by default; writes require explicit user approval with diff preview
- Row / time / cost limits, per-connection permissions
- Visible step-by-step transcript, stop button
- Expose app tools as an MCP server; optionally consume external MCP servers

## Done when
- All deliverables checked in [[Progress Tracker#Phase 7 — Agent]]
- Demo recorded and notes added below

## Notes
- 

Back to [[Roadmap]]
