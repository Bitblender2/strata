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

## Provider config (stored in [[Settings]]; key in [[Secrets (Keychain)]])
```toml
[[ai.providers]]
id = "openrouter"
base_url = "https://openrouter.ai/api/v1"
model = "..."
extra_headers = { "HTTP-Referer" = "strata" }
supports_tools = true
```

## Capability flags
Not every compatible server supports tool calls or streaming. [[AI Provider]] probes and stores `supports_tools` / `supports_stream`; the [[Agent Runtime]] requires tools.

Back to [[AI Overview]]
