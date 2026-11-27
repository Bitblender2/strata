---
type: phase
phase: 6
status: done
tags: [phase]
---
# Phase 6 — AI Assist

> OpenAI-compatible AI inside the app: NL→SQL, explain, fix errors.

**Previous:** [[Phase 5 - Power Tools]] · **Next:** [[Phase 7 - Agent]]

## Modules
- [[AI Provider]]
- [[AI Schema Context]]
- [[AI Assist]]
- [[AI Chat Panel]]

## Deliverables
- Provider settings: base URL, API key (Keychain), model — any OpenAI-compatible endpoint
- Presets: OpenAI, OpenRouter, Groq, Together, Azure OpenAI, Ollama, LM Studio
- Streaming chat completions (SSE) + tool-call support
- Schema context builder (relevant tables/columns only, token budget)
- Natural language → SQL inserted in editor (never auto-run)
- Explain query / fix error / optimize suggestions
- Chat side panel per connection

## Done when
- All deliverables checked in [[Progress Tracker#Phase 6 — AI Assist]]
- Demo recorded and notes added below

## Notes
- `crates/ai`: presets, streaming client (ureq + SSE), tool-call assembly, schema ranking/context, prompts, SQL block extraction. Tested with a local mock server and live against a custom endpoint.
- **AI Settings** tab: preset, base URL, model with Load models, API key (Keychain), temperature, Azure API version, schema budget, Test.
- **AI panel** in query tabs (⌘K or ✦ AI): Enter asks; Write SQL / Explain / Fix error / Optimize quick actions; replies stream in; SQL blocks have Insert / Replace editor / Copy. SQL is never run automatically.
- Error results have **Fix with AI**; plan results have **Ask AI to optimize** (the plan is sent along).
- Context: up to 10 ranked tables plus up to 4 foreign-key neighbours with columns, other table names listed, within the schema budget. No row data is ever sent.
- Verified in the app: a question on Local MySQL streamed back an answer with SQL.

Back to [[Roadmap]]
