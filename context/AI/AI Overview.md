---
type: hub
tags: [hub, ai]
---
# AI Overview

Strata's assistant is called **Ciel** (named after the evolved analysis skill in *That Time I Got Reincarnated as a Slime*; *ciel* is also French for "sky"). The name is the `ASSISTANT_NAME` constant in `crates/app/src/assistant/mod.rs` and is passed into the system prompt.

AI comes in two steps:

1. **[[Phase 6 - AI Assist]]:** the model helps, the user decides. NL→SQL, explain, fix error, optimize, chat. Generated SQL is inserted into the editor and **never auto-runs**.
2. **[[Phase 7 - Agent]]:** the model can call tools to explore and query, under [[AI Safety]] rules.

## Building blocks
- [[AI Provider]]: one client for every OpenAI-compatible endpoint ([[OpenAI-Compatible Providers]])
- [[AI Schema Context]]: sends only the relevant tables/columns
- [[AI Assist]] + [[AI Chat Panel]]: the UI surfaces
- [[Agent Runtime]] + [[Agent Tools]] + [[Safety Guard]]: the agent ([[Agent Design]])
- [[MCP Integration]]: share tools with other agents

## Privacy defaults
- Schema only; **no row data** sent unless the user enables sample rows per connection.
- API keys in Keychain.
- A local-model option (Ollama / LM Studio) so data never leaves the machine.

Decision: [[ADR-004 OpenAI-compatible AI layer]]

Back to [[Home]]
