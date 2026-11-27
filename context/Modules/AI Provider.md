---
type: module
status: not-started
phase: 6
layer: AI
crate: ai
tags: [module, phase-6, layer/ai]
---
# AI Provider

> One client for any OpenAI-compatible API (chat completions + tools + streaming).

**Phase:** [[Phase 6 - AI Assist]] · **Layer:** [[Architecture#AI|AI]] · **Crate:** `ai`

## Scope
- Base URL / key / model / headers config
- SSE streaming
- Tool-call parsing

## Depends on
- [[Secrets (Keychain)]]
- [[Settings]]

## Used by
- [[AI Assist]]
- [[AI Chat Panel]]
- [[Agent Runtime]]

## Notes / open questions
- 

Back to [[Modules Index]] · [[Progress Tracker]]
