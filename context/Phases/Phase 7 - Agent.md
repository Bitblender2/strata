---
type: phase
phase: 7
status: done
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
- Started at the user's request: the AI panel now runs an agent loop. Tools: `list_tables`, `describe_table`, `run_query` (read-only). Each step shows as a card; queries show their SQL, a results grid (up to 500 rows) and *Open in editor*.
- Up to 8 steps per question; Stop works between steps; providers that reject tools fall back to plain answers.
- AI Settings → *Live data* switch (on by default) controls whether queries may run; when on, up to 50 rows per query go to the provider.
- The panel has its own *Asking about* database picker synced with the query tab; a database named in the question is picked automatically; MySQL never guesses a database.
- Verified live: the model ran `SELECT COUNT(*)` on local MySQL and answered with the correct count.
- Per-connection **AI access** in the connection form; production/read-only capped at Read data.
- `propose_change` with dry-run row count and Approve & run / Reject cards; the result goes back to the model. Stop rejects any pending approval.
- `strata mcp` MCP server mode (read-only tools) documented in the README.

Back to [[Roadmap]]
