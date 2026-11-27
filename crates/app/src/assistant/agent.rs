use std::sync::Arc;

use ai::ToolDefinition;
use db_core::{AiAccess, DatabaseSession, Mutation, RowPage, StatementOutcome};
use serde_json::{Value, json};

pub const UI_ROW_LIMIT: u32 = 500;
const MODEL_ROW_LIMIT: usize = 50;
const MODEL_CELL_CHARS: usize = 120;

pub fn tools_for(access: AiAccess, allow_queries: bool) -> Vec<ToolDefinition> {
    let mut tools = tools();
    tools.retain(|tool| match tool.name.as_str() {
        "run_query" => access >= AiAccess::ReadData && allow_queries,
        "propose_change" => access >= AiAccess::ProposeChanges,
        _ => access >= AiAccess::SchemaOnly,
    });
    tools
}

pub fn tools() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "list_tables".into(),
            description: "List the tables and views in the current database, optionally only one schema.".into(),
            parameters: json!({"type": "object", "properties": {"schema": {"type": "string", "description": "Optional schema name"}}}),
        },
        ToolDefinition {
            name: "describe_table".into(),
            description: "Show a table's columns, primary key, foreign keys and indexes. Accepts table or schema.table.".into(),
            parameters: json!({"type": "object", "properties": {"table": {"type": "string"}}, "required": ["table"]}),
        },
        ToolDefinition {
            name: "run_query".into(),
            description: "Run ONE read-only SQL query (SELECT / WITH / SHOW / EXPLAIN) and get the rows back. Writes are refused. Always add a LIMIT (100 or less) unless aggregating.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "sql": {"type": "string", "description": "A single read-only SQL statement"},
                    "purpose": {"type": "string", "description": "One short sentence on why you run it"}
                },
                "required": ["sql"]
            }),
        },
        ToolDefinition {
            name: "propose_change".into(),
            description: "Propose ONE statement that changes data or structure (INSERT, UPDATE, DELETE, CREATE, ALTER…). Strata shows it to the user with a dry-run row count; it runs only if they approve, and you get the result back.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "sql": {"type": "string", "description": "A single statement"},
                    "reason": {"type": "string", "description": "One sentence explaining what it changes and why"}
                },
                "required": ["sql", "reason"]
            }),
        },
    ]
}

pub fn instructions(access: AiAccess, allow_queries: bool) -> String {
    let mut text = String::from("\n\nTools you can use on the live database:");
    if access >= AiAccess::SchemaOnly {
        text.push_str(" list_tables and describe_table;");
    }
    if access >= AiAccess::ReadData && allow_queries {
        text.push_str(AGENT_INSTRUCTIONS);
    } else {
        text.push_str(" you cannot run queries on this connection, so write SQL in ```sql blocks for the user to run.");
    }
    if access >= AiAccess::ProposeChanges {
        text.push_str(" When the user asks you to change data or structure, call propose_change with exactly one statement and a short reason; the user approves or rejects it. Never claim a change happened until propose_change reports success.");
    } else {
        text.push_str(" You cannot make changes: show write statements in ```sql blocks for the user to run themselves.");
    }
    text
}

pub enum ChangeCheck {
    Refused(String),
    Ready { sql: String, reason: String, structural: bool },
}

pub fn check_change(raw_arguments: &str, access: AiAccess, production: bool) -> ChangeCheck {
    let arguments: Value = serde_json::from_str(raw_arguments).unwrap_or(Value::Null);
    let Some(sql) = argument(&arguments, "sql") else {
        return ChangeCheck::Refused("Missing the sql argument.".into());
    };
    if production {
        return ChangeCheck::Refused("This is a production connection: AI changes are blocked. Show the SQL to the user instead.".into());
    }
    if access < AiAccess::ProposeChanges {
        return ChangeCheck::Refused("This connection doesn't allow AI changes. Show the SQL to the user instead.".into());
    }
    let statements = sql_lang::split_statements(&sql);
    let [statement] = statements.as_slice() else {
        return ChangeCheck::Refused("Propose exactly one statement at a time.".into());
    };
    match statement.kind {
        sql_lang::StatementKind::Read => ChangeCheck::Refused("That statement only reads data: use run_query for it.".into()),
        kind => ChangeCheck::Ready {
            reason: argument(&arguments, "reason").unwrap_or_else(|| "No reason given".into()),
            structural: kind == sql_lang::StatementKind::Schema,
            sql: sql[statement.range.clone()].to_string(),
        },
    }
}

pub async fn apply_change(session: Arc<dyn DatabaseSession>, database: String, sql: String, structural: bool) -> Result<String, String> {
    let result = if structural {
        session.run_ddl(database, vec![sql.clone()]).await.map(|_| "Structure change applied.".to_string())
    } else {
        let mutation = Mutation {
            sql: sql.clone(),
            parameters: Vec::new(),
            preview: sql.clone(),
            expect_one_row: false,
        };
        session.apply_mutations(database, vec![mutation]).await.map(|_| "Change applied and committed.".to_string())
    };
    result.map_err(|error| format!("{error:#}"))
}

pub const AGENT_INSTRUCTIONS: &str = "\n\nYou can use tools to look at the live database: list_tables, describe_table and run_query. \
When the user asks about their data, run read-only queries to get real answers instead of guessing, then answer in plain language with the key numbers. \
Keep queries small (LIMIT 100 or less) and prefer aggregates. run_query refuses anything that changes data: for changes, show the SQL in a ```sql block for the user to run themselves. \
Don't repeat the full result table in your answer; the user already sees it.";

pub struct ToolDisplay {
    pub title: String,
    pub sql: Option<String>,
    pub page: Option<RowPage>,
    pub error: Option<String>,
}

pub struct ToolOutcome {
    pub for_model: String,
    pub display: ToolDisplay,
}

fn truncate(text: &str) -> String {
    let flat = text.replace(['\n', '\r', '\t'], " ");
    if flat.chars().count() > MODEL_CELL_CHARS {
        format!("{}…", flat.chars().take(MODEL_CELL_CHARS).collect::<String>())
    } else {
        flat
    }
}

pub fn page_for_model(columns: &[String], rows: &[Vec<Option<String>>], truncated: bool) -> String {
    let mut lines = vec![columns.join("\t")];
    for row in rows.iter().take(MODEL_ROW_LIMIT) {
        lines.push(row.iter().map(|cell| cell.as_deref().map(truncate).unwrap_or_else(|| "NULL".into())).collect::<Vec<_>>().join("\t"));
    }
    let shown = rows.len().min(MODEL_ROW_LIMIT);
    let more = if truncated { "+" } else { "" };
    lines.push(format!("({}{more} rows; {shown} shown)", rows.len()));
    lines.join("\n")
}

fn argument(arguments: &Value, key: &str) -> Option<String> {
    arguments.get(key).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()).map(str::to_string)
}

pub async fn execute_with_access(
    session: Arc<dyn DatabaseSession>,
    database: String,
    name: String,
    raw_arguments: String,
    allow_queries: bool,
    access: AiAccess,
) -> ToolOutcome {
    let allow_queries = allow_queries && access >= AiAccess::ReadData;
    let arguments: Value = serde_json::from_str(&raw_arguments).unwrap_or(Value::Null);
    match name.as_str() {
        "list_tables" => list_tables(session, database, argument(&arguments, "schema")).await,
        "describe_table" => match argument(&arguments, "table") {
            Some(table) => describe_table(session, database, table).await,
            None => failure("Describe table", None, "Missing the table argument."),
        },
        "run_query" => match argument(&arguments, "sql") {
            Some(sql) if !allow_queries => failure(
                "Query not run",
                Some(sql),
                "Running queries is turned off in AI Settings. Show the SQL to the user instead.",
            ),
            Some(sql) => run_query(session, database, sql).await,
            None => failure("Run query", None, "Missing the sql argument."),
        },
        other => failure("Unknown tool", None, &format!("There is no tool called {other}.")),
    }
}

fn failure(title: &str, sql: Option<String>, message: &str) -> ToolOutcome {
    ToolOutcome {
        for_model: format!("Error: {message}"),
        display: ToolDisplay {
            title: title.to_string(),
            sql,
            page: None,
            error: Some(message.to_string()),
        },
    }
}

async fn list_tables(session: Arc<dyn DatabaseSession>, database: String, only_schema: Option<String>) -> ToolOutcome {
    let schemas = match session.list_schemas(database.clone()).await {
        Ok(schemas) => schemas,
        Err(error) => return failure("List tables", None, &format!("{error:#}")),
    };
    let mut lines = Vec::new();
    for schema in schemas.into_iter().filter(|schema| only_schema.as_ref().is_none_or(|only| only.eq_ignore_ascii_case(schema))) {
        match session.list_objects(database.clone(), schema.clone()).await {
            Ok(objects) => lines.extend(
                objects
                    .into_iter()
                    .filter(|object| object.kind.is_relation())
                    .map(|object| format!("{schema}.{} ({})", object.name, object.kind.label())),
            ),
            Err(error) => return failure("List tables", None, &format!("{error:#}")),
        }
    }
    ToolOutcome {
        display: ToolDisplay {
            title: format!("Listed {} tables in {database}", lines.len()),
            sql: None,
            page: None,
            error: None,
        },
        for_model: if lines.is_empty() { "No tables found.".into() } else { lines.join("\n") },
    }
}

async fn describe_table(session: Arc<dyn DatabaseSession>, database: String, table: String) -> ToolOutcome {
    let (schema, name) = match table.split_once('.') {
        Some((schema, name)) => (Some(schema.trim_matches(['"', '`']).to_string()), name.trim_matches(['"', '`']).to_string()),
        None => (None, table.trim_matches(['"', '`']).to_string()),
    };
    let schema = match schema {
        Some(schema) => schema,
        None => {
            let mut found = None;
            if let Ok(schemas) = session.list_schemas(database.clone()).await {
                for candidate in schemas {
                    if let Ok(objects) = session.list_objects(database.clone(), candidate.clone()).await
                        && objects.iter().any(|object| object.name.eq_ignore_ascii_case(&name))
                    {
                        found = Some(candidate);
                        break;
                    }
                }
            }
            match found {
                Some(schema) => schema,
                None => return failure("Describe table", None, &format!("No table named {name} in {database}.")),
            }
        }
    };
    match session.table_details(database.clone(), schema.clone(), name.clone()).await {
        Ok(details) => {
            let mut lines: Vec<String> = details
                .columns
                .iter()
                .map(|column| {
                    let mut line = format!("{} {}", column.name, column.data_type);
                    if column.is_primary_key {
                        line.push_str(" PK");
                    }
                    if !column.nullable {
                        line.push_str(" NOT NULL");
                    }
                    if let Some(default) = &column.default {
                        line.push_str(&format!(" DEFAULT {default}"));
                    }
                    line
                })
                .collect();
            for key in &details.foreign_keys {
                lines.push(format!("FK ({}) -> {} ({})", key.columns, key.referenced_display(), key.referenced_columns));
            }
            for index in &details.indexes {
                lines.push(format!("INDEX {} ({}){}", index.name, index.columns, if index.is_unique { " UNIQUE" } else { "" }));
            }
            if let Some(rows) = details.estimated_rows {
                lines.push(format!("about {rows} rows"));
            }
            ToolOutcome {
                display: ToolDisplay {
                    title: format!("Read the structure of {schema}.{name} ({} columns)", details.columns.len()),
                    sql: None,
                    page: None,
                    error: None,
                },
                for_model: lines.join("\n"),
            }
        }
        Err(error) => failure("Describe table", None, &format!("{error:#}")),
    }
}

async fn run_query(session: Arc<dyn DatabaseSession>, database: String, sql: String) -> ToolOutcome {
    if let Some(reason) = sql_lang::read_only_violation(&sql) {
        return failure("Query refused", Some(sql), &format!("{reason} Show write statements to the user instead of running them."));
    }
    match session.query_read_only(Some(database), sql.clone(), UI_ROW_LIMIT).await {
        Ok(result) => match result.outcome {
            Ok(StatementOutcome::Rows { columns, rows, truncated }) => {
                let millis = result.elapsed.as_millis();
                let more = if truncated { "+" } else { "" };
                ToolOutcome {
                    for_model: page_for_model(&columns, &rows, truncated),
                    display: ToolDisplay {
                        title: format!("Ran a query · {}{more} rows · {millis} ms", rows.len()),
                        sql: Some(sql),
                        page: Some(RowPage { columns, rows, has_more: truncated }),
                        error: None,
                    },
                }
            }
            Ok(StatementOutcome::Affected { .. }) => ToolOutcome {
                for_model: "The statement returned no rows.".into(),
                display: ToolDisplay {
                    title: "Ran a query · no rows returned".into(),
                    sql: Some(sql),
                    page: None,
                    error: None,
                },
            },
            Err(error) => failure("Query failed", Some(sql), &error.message),
        },
        Err(error) => failure("Query failed", Some(sql), &format!("{error:#}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_sees_a_compact_truncated_page() {
        let columns = vec!["id".to_string(), "note".to_string()];
        let long = "x".repeat(300);
        let rows: Vec<Vec<Option<String>>> = (0..60).map(|index| vec![Some(index.to_string()), if index == 0 { Some(long.clone()) } else { None }]).collect();
        let text = page_for_model(&columns, &rows, true);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "id\tnote");
        assert_eq!(lines.len(), 1 + 50 + 1);
        assert!(lines[1].ends_with('…') && lines[1].len() < 140);
        assert_eq!(lines[2], "1\tNULL");
        assert_eq!(lines.last().copied(), Some("(60+ rows; 50 shown)"));
    }

    #[test]
    fn live_agent_answers_from_real_data() {
        let (Ok(base_url), Ok(model), Ok(key), Ok(mysql_host)) = (
            std::env::var("STRATA_TEST_AI_BASE_URL"),
            std::env::var("STRATA_TEST_AI_MODEL"),
            std::env::var("STRATA_TEST_AI_KEY"),
            std::env::var("STRATA_TEST_MYSQL_HOST"),
        ) else {
            return;
        };
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let mut config = db_core::ConnectionConfig::new("t".into(), db_core::DriverKind::MySql);
        config.host = mysql_host;
        config.ssl_mode = db_core::SslMode::Disable;
        let session = runtime.block_on(db_mysql::connect(&config, None)).unwrap();
        let provider = ai::ProviderConfig {
            base_url,
            model,
            temperature: 0.0,
            azure: false,
            azure_api_version: String::new(),
        };
        let mut messages = vec![
            ai::ChatMessage::System(format!("You are a SQL assistant for a MySQL database named \"mysql\".{AGENT_INSTRUCTIONS}")),
            ai::ChatMessage::User("How many rows are in the user table? Use run_query to count them and tell me the number.".into()),
        ];
        let mut ran_query = false;
        let mut answer = String::new();
        for _ in 0..6 {
            let request = ai::ChatRequest { messages: messages.clone(), tools: tools() };
            let result = ai::stream_chat(&provider, Some(&key), &request, |_| true).unwrap();
            messages.push(ai::ChatMessage::Assistant { content: result.content.clone(), tool_calls: result.tool_calls.clone() });
            if result.tool_calls.is_empty() {
                answer = result.content;
                break;
            }
            for call in result.tool_calls {
                ran_query |= call.name == "run_query";
                let outcome = runtime.block_on(execute_with_access(session.clone(), "mysql".into(), call.name.clone(), call.arguments.clone(), true, AiAccess::ReadData));
                eprintln!("tool {} -> {}", call.name, outcome.display.title);
                messages.push(ai::ChatMessage::Tool { call_id: call.id, content: outcome.for_model });
            }
        }
        let actual = runtime
            .block_on(session.count_rows("mysql".into(), "mysql".into(), "user".into(), vec![], None))
            .unwrap();
        eprintln!("answer: {answer}");
        assert!(ran_query, "the model never ran a query");
        assert!(answer.contains(&actual.to_string()), "expected {actual} in: {answer}");
    }

    #[test]
    fn tools_and_changes_follow_access_levels() {
        let names = |access, queries| tools_for(access, queries).into_iter().map(|tool| tool.name).collect::<Vec<_>>();
        assert!(names(AiAccess::Off, true).is_empty());
        assert_eq!(names(AiAccess::SchemaOnly, true), vec!["list_tables", "describe_table"]);
        assert!(names(AiAccess::ReadData, true).contains(&"run_query".to_string()));
        assert!(!names(AiAccess::ReadData, false).contains(&"run_query".to_string()));
        assert!(names(AiAccess::ProposeChanges, true).contains(&"propose_change".to_string()));

        let update = r#"{"sql": "UPDATE users SET active = false WHERE id = 3", "reason": "deactivate"}"#;
        assert!(matches!(check_change(update, AiAccess::ProposeChanges, false), ChangeCheck::Ready { structural: false, .. }));
        assert!(matches!(check_change(update, AiAccess::ProposeChanges, true), ChangeCheck::Refused(_)));
        assert!(matches!(check_change(update, AiAccess::ReadData, false), ChangeCheck::Refused(_)));
        let ddl = r#"{"sql": "ALTER TABLE users ADD COLUMN nickname text", "reason": "x"}"#;
        assert!(matches!(check_change(ddl, AiAccess::ProposeChanges, false), ChangeCheck::Ready { structural: true, .. }));
        let two = r#"{"sql": "DELETE FROM a; DELETE FROM b", "reason": "x"}"#;
        assert!(matches!(check_change(two, AiAccess::ProposeChanges, false), ChangeCheck::Refused(_)));
        let read = r#"{"sql": "SELECT 1", "reason": "x"}"#;
        assert!(matches!(check_change(read, AiAccess::ProposeChanges, false), ChangeCheck::Refused(_)));
    }

    #[test]
    fn tool_definitions_are_valid_json_schema_objects() {
        for tool in tools() {
            assert_eq!(tool.parameters["type"], "object", "{}", tool.name);
        }
        assert!(tools().iter().any(|tool| tool.name == "run_query"));
    }
}
