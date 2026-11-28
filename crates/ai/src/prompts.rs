#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistTask {
    Chat(String),
    GenerateSql(String),
    Explain(String),
    Fix { sql: String, error: String },
    Optimize { sql: String, plan: Option<String> },
}

impl AssistTask {
    pub fn label(&self) -> String {
        match self {
            AssistTask::Chat(text) | AssistTask::GenerateSql(text) => text.clone(),
            AssistTask::Explain(_) => "Explain this query".into(),
            AssistTask::Fix { .. } => "Fix this error".into(),
            AssistTask::Optimize { .. } => "How can this query be faster?".into(),
        }
    }
}

pub fn system_prompt(assistant: &str, dialect: &str, database: &str, schema_context: &str) -> String {
    format!(
        "You are {assistant}, the SQL assistant inside Strata, a database client. The user is connected to a {dialect} database named \"{database}\".\n\
Rules:\n\
- Use only the tables and columns listed in the schema below. If something the user asks for isn't there, say so instead of guessing.\n\
- Write SQL for {dialect}. Put every SQL query in its own ```sql fenced block.\n\
- You cannot run queries. Never claim to have run one or invent results.\n\
- Prefer explicit column lists. Add a LIMIT to exploratory SELECTs.\n\
- Warn clearly before any statement that changes or deletes data.\n\
- Be concise. Format with Markdown: short paragraphs, bullet lists when there are several items, `backticks` around table and column names, and bold only for key numbers or warnings.\n\n\
Schema:\n{schema_context}"
    )
}

pub fn task_prompt(task: &AssistTask) -> String {
    match task {
        AssistTask::Chat(text) => text.clone(),
        AssistTask::GenerateSql(request) => format!(
            "Write a SQL query for this request. Reply with the query in a ```sql block, then one or two sentences about any assumptions.\n\nRequest: {request}"
        ),
        AssistTask::Explain(sql) => format!(
            "Explain what this query does in plain language: what it returns, how the tables are joined, and anything surprising.\n\n```sql\n{sql}\n```"
        ),
        AssistTask::Fix { sql, error } => format!(
            "This query failed. Explain the cause in one or two sentences, then give the corrected query in a ```sql block.\n\n```sql\n{sql}\n```\n\nError:\n{error}"
        ),
        AssistTask::Optimize { sql, plan } => {
            let plan = plan.as_deref().map(|plan| format!("\n\nQuery plan:\n{plan}")).unwrap_or_default();
            format!(
                "Suggest how to make this query faster: rewrites, missing indexes (as CREATE INDEX statements), or schema changes. Give improved SQL in ```sql blocks and keep explanations short.\n\n```sql\n{sql}\n```{plan}"
            )
        }
    }
}

pub fn extract_sql_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let Some(newline) = after.find('\n') else { break };
        let language = after[..newline].trim().to_lowercase();
        let body = &after[newline + 1..];
        let Some(end) = body.find("```") else { break };
        if language.is_empty() || matches!(language.as_str(), "sql" | "postgresql" | "postgres" | "mysql" | "sqlite" | "psql") {
            let code = body[..end].trim();
            if !code.is_empty() {
                blocks.push(code.to_string());
            }
        }
        rest = &body[end + 3..];
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_sql_blocks_only() {
        let text = "Here you go:\n```sql\nSELECT id\nFROM users\nLIMIT 10;\n```\nAnd an index:\n```\nCREATE INDEX i ON users (email);\n```\n```python\nprint(1)\n```";
        assert_eq!(extract_sql_blocks(text), vec!["SELECT id\nFROM users\nLIMIT 10;", "CREATE INDEX i ON users (email);"]);
        assert!(extract_sql_blocks("no code").is_empty());
        assert!(extract_sql_blocks("```sql\nunterminated").is_empty());
    }

    #[test]
    fn prompts_carry_dialect_schema_and_task() {
        let system = system_prompt("Ciel", "PostgreSQL", "shop", "table public.users (id integer PK)");
        assert!(system.starts_with("You are Ciel, the SQL assistant"));
        assert!(system.contains("PostgreSQL database named \"shop\""));
        assert!(system.contains("table public.users"));
        let fix = task_prompt(&AssistTask::Fix { sql: "SELEC 1".into(), error: "syntax error".into() });
        assert!(fix.contains("SELEC 1") && fix.contains("syntax error"));
    }
}
