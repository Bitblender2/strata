---
type: hub
tags: [hub]
---
# Vision

## Problem
Electron-based DB clients feel heavy and slow on big results. Native ones are often closed-source or paid, and none treat AI as a first-class, *safe* collaborator.

## Product
A fast native desktop app to **connect, browse, query, edit and understand** databases:
- Postgres and MySQL first ([[Phase 1 - Connections & Explorer]]), then SQLite ([[Phase 5 - Power Tools]])
- A data grid that stays smooth at millions of rows ([[Data Grid]])
- A real SQL editor ([[SQL Editor]])
- AI that writes, explains and fixes SQL using **any OpenAI-compatible provider**, local models included ([[AI Overview]])
- An agent that can explore your data under strict guardrails ([[Agent Design]], [[AI Safety]])

## Principles
1. **Speed first:** 120fps scrolling, instant startup.
2. **Safe by default:** nothing writes to a database without the user seeing the SQL.
3. **Your keys, your models:** bring your own endpoint. No lock-in.
4. **Keyboard-driven:** every action is in the [[Command Palette]].
5. **Local-first:** secrets in the Keychain, app data in local SQLite ([[App Storage]]).

## Non-goals (for now)
- A cloud sync service
- NoSQL databases (maybe after [[Phase 8 - Polish & Distribution]])

Back to [[Home]]
