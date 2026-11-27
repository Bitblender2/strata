---
type: reference
tags: [ai, reference]
---
# OpenAI-Compatible Providers

We speak one wire format: **OpenAI Chat Completions** (`POST {base_url}/chat/completions`) with `stream: true`, `tools`, and `tool_choice`. Anything that accepts it works.

| Preset | Base URL | Notes |
|---|---|---|
| OpenAI | `https://api.openai.com/v1` | |
| OpenRouter | `https://openrouter.ai/api/v1` | many models, one key |
| Groq | `https://api.groq.com/openai/v1` | fast |
| Together | `https://api.together.xyz/v1` | |
| Azure OpenAI | per-deployment URL | `api-key` header, `api-version` query |
| Ollama | `http://localhost:11434/v1` | local, no key |
| LM Studio | `http://localhost:1234/v1` | local, no key |
| Custom | anything | user-entered |

Check base URLs against each provider's docs before shipping; they change.

## Provider config (stored in [[Settings]] under `[ai]`; key in the Keychain as `Strata / ai:api-key`)
```toml
[ai]
provider = "openrouter"
base_url = "https://openrouter.ai/api/v1"
model = "..."
temperature = 0.2
azure_api_version = "2024-10-21"
max_context_chars = 12000
```
Set it from **AI Settings** (Strata menu or command palette): preset, base URL, model (Load models), API key, Test.

## Capability flags
Not every compatible server supports tool calls or streaming. [[AI Provider]] probes and stores `supports_tools` / `supports_stream`; the [[Agent Runtime]] requires tools.

Back to [[AI Overview]]
