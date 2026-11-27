---
type: adr
status: accepted
tags: [adr, editor]
---
# ADR-007: Own SQL lexer and editor

**Context:** The plan named tree-sitter-sql for highlighting and sqlparser for splitting. Both add C builds or large downloads on a slow connection, and a SQL client needs only tokens, statement boundaries and a light formatter, not a full parse tree.

**Decision:**
- `crates/sql_lang`: a hand-written tokenizer (keywords, identifiers, quoted identifiers, strings incl. `''` and `$tag$` bodies, numbers, `--` / `#` / `/* */` comments, parameters), statement splitting that ignores `;` inside strings and comments, statement-under-cursor, statement classification (read / write / schema), referenced tables with aliases, and a clause-per-line formatter. All tested.
- `crates/editor`: our own GPUI editor (`SqlEditor`) with a custom element that shapes only the visible lines; IME support via `EntityInputHandler`.
- Statement classification is the base for the [[Safety Guard]] in Phase 7.

**Consequences:** No new native dependencies. Highlighting is token-based (no semantic highlighting). Long lines are clipped, not soft-wrapped (to revisit). If we ever need full parsing (e.g. for the agent), add `sqlparser` behind `sql_lang`.

Back to [[Decision Log]]
