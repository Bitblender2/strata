---
type: design
tags: [ai, agent]
---
# Agent Design

## Loop ([[Agent Runtime]])
1. Build messages: system prompt + [[AI Schema Context]] + user goal.
2. Call the model with tool definitions from [[Agent Tools]].
3. For each tool call: validate args → [[Safety Guard]] → execute → append the result.
4. Repeat until a final answer, the step limit (default 12), or the user presses Stop.
5. Stream every step into the transcript UI.

## Implementation (Phase 7)
Tools in the app: `list_tables`, `describe_table`, `run_query`, `propose_change`. Which ones the model gets depends on the connection's **AI access** (Off / Schema only / Read data / Read + propose changes) and the *Live data* setting; production and read-only connections are capped at Read data. `propose_change` dry-runs DML in a rolled-back transaction, shows an approval card (SQL, reason, row count) and waits for Approve/Reject; DDL is shown without a dry run.

## Original plan: tools (JSON-schema, OpenAI `tools` format)
| Tool | Effect | Approval |
|---|---|---|
| `list_schemas` | read | auto |
| `list_tables(schema)` | read | auto |
| `describe_table(table)` | read | auto |
| `sample_rows(table, n≤20)` | read data | only if sample rows are enabled for the connection |
| `run_read_query(sql)` | read data, row-capped | auto (read-only checked) |
| `explain(sql)` | read | auto |
| `propose_write(sql, reason)` | write | **always asks the user**, with SQL diff and affected-row estimate |

## Example tool definition
```json
{"type":"function","function":{
  "name":"describe_table",
  "description":"Columns, types, keys and indexes of a table",
  "parameters":{"type":"object","properties":{"table":{"type":"string"}},"required":["table"]}}}
```

Rules: [[AI Safety]] · Back to [[AI Overview]]
