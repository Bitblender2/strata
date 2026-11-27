---
type: design
tags: [ai, safety]
---
# AI Safety

Enforced in code by the [[Safety Guard]], not by prompts.

1. **Classify every statement** with `sqlparser`: read / write / DDL / unknown. Unknown counts as write.
2. **Read-only by default**: agent queries run in a read-only transaction (`SET TRANSACTION READ ONLY` / `START TRANSACTION READ ONLY`).
3. **Writes need a human**: `propose_write` shows the SQL and an estimated row count; the user approves each one.
4. **Production flag**: connections marked prod ([[Connection Manager]]) block agent writes entirely.
5. **Limits**: row cap (default 500), statement timeout (default 15s), step cap, token budget.
6. **Data minimization**: no row data to the model unless enabled per connection.
7. **Audit**: every tool call and SQL statement is logged to [[Query History]] with an `agent` tag.

Back to [[AI Overview]]
