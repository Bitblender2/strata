---
type: adr
status: accepted
tags: [adr, ai]
---
# ADR-004: OpenAI-compatible AI layer
**Context:** Users want to choose their provider, including local models.
**Decision:** Implement one client for the OpenAI Chat Completions format (streaming + tools) with configurable base URL, key, model and headers. No provider-specific SDKs in core. See [[OpenAI-Compatible Providers]], [[AI Provider]].
**Consequences:** It works with OpenAI, OpenRouter, Groq, Ollama, LM Studio, Azure and more; provider-specific features need adapters later.

Back to [[Decision Log]]
