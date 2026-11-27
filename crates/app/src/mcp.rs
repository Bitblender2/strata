use std::io::{BufRead, Write};
use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use db_core::{AiAccess, DatabaseSession, DriverKind};
use serde_json::{Value, json};

use crate::assistant::agent;

const DEFAULT_PROTOCOL: &str = "2025-06-18";

pub struct McpServer {
    session: Arc<dyn DatabaseSession>,
    database: String,
    access: AiAccess,
    allow_queries: bool,
    connection_name: String,
}

fn usage() -> String {
    "Usage: strata mcp --connection <name or id> [--database <name>]".into()
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|arg| arg == name).and_then(|index| args.get(index + 1)).cloned()
}

pub fn run(args: &[String]) -> Result<()> {
    let wanted = flag(args, "--connection").with_context(usage)?;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let server = runtime.block_on(async {
        let store = storage::Store::open(&paths::database_file()).await?;
        let connections = store.list_connections().await?;
        let Some(config) = connections
            .iter()
            .find(|config| config.id == wanted || config.display_name().eq_ignore_ascii_case(&wanted))
            .cloned()
        else {
            let names = connections.iter().map(|config| config.display_name()).collect::<Vec<_>>().join(", ");
            bail!("No saved connection called “{wanted}”. Saved connections: {names}");
        };
        let access = config.effective_ai_access().min(AiAccess::ReadData);
        if access == AiAccess::Off {
            bail!("AI access is off for {}. Change it in Strata: Edit Connection → AI access.", config.display_name());
        }
        let settings = settings::Settings::load_or_create(&paths::settings_file()).unwrap_or_default();
        let database = match flag(args, "--database").or_else(|| config.database.clone()) {
            Some(database) => database,
            None => match config.driver {
                DriverKind::Postgres => "postgres".into(),
                DriverKind::Sqlite => "main".into(),
                DriverKind::MySql => bail!("Pass --database for MySQL connections (for example --database shop)"),
            },
        };
        let connected = crate::connections::connect(config.clone()).await?;
        std::mem::forget(connected.tunnel);
        Ok::<_, anyhow::Error>(McpServer::new(connected.session, database, access, settings.ai.agent_can_query, config.display_name()))
    })?;
    tracing::info!("mcp server ready for {} ({})", server.connection_name, server.database);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => runtime.block_on(server.handle(message)),
            Err(error) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {error}")}})),
        };
        if let Some(reply) = reply {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

impl McpServer {
    pub fn new(session: Arc<dyn DatabaseSession>, database: String, access: AiAccess, allow_queries: bool, connection_name: String) -> Self {
        Self {
            session,
            database,
            access: access.min(AiAccess::ReadData),
            allow_queries,
            connection_name,
        }
    }

    fn tools(&self) -> Vec<Value> {
        agent::tools_for(self.access, self.allow_queries)
            .into_iter()
            .map(|tool| json!({"name": tool.name, "description": tool.description, "inputSchema": tool.parameters}))
            .collect()
    }

    pub async fn handle(&self, message: Value) -> Option<Value> {
        let id = message.get("id").cloned()?;
        let method = message.get("method").and_then(Value::as_str).unwrap_or_default();
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or(DEFAULT_PROTOCOL),
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "strata", "version": env!("CARGO_PKG_VERSION")},
                "instructions": format!(
                    "Read-only access to the {} database “{}” through Strata. Queries run in read-only transactions; changes are refused.",
                    self.connection_name, self.database
                ),
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": self.tools()})),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
                if !self.tools().iter().any(|tool| tool["name"] == name.as_str()) {
                    Ok(json!({"content": [{"type": "text", "text": format!("The tool {name} isn't available on this connection.")}], "isError": true}))
                } else {
                    let arguments = params.get("arguments").cloned().unwrap_or(json!({})).to_string();
                    let outcome = agent::execute_with_access(self.session.clone(), self.database.clone(), name, arguments, self.allow_queries, self.access).await;
                    Ok(json!({
                        "content": [{"type": "text", "text": outcome.for_model}],
                        "isError": outcome.display.error.is_some(),
                    }))
                }
            }
            other => Err(json!({"code": -32601, "message": format!("Method not found: {other}")})),
        };
        Some(match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(error) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_tools_over_json_rpc() {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let path = std::env::temp_dir().join(format!("strata-mcp-{}.db", std::process::id()));
        std::fs::remove_file(&path).ok();
        runtime.block_on(async {
            let options = sqlx::sqlite::SqliteConnectOptions::new().filename(&path).create_if_missing(true);
            let pool = sqlx::SqlitePool::connect_with(options).await.unwrap();
            sqlx::raw_sql("CREATE TABLE pets (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO pets (name) VALUES ('Rex'), ('Tom');")
                .execute(&pool)
                .await
                .unwrap();
            pool.close().await;
        });
        let mut config = db_core::ConnectionConfig::new("m".into(), DriverKind::Sqlite);
        config.host = path.to_string_lossy().into_owned();
        let session = runtime.block_on(db_sqlite::connect(&config, None)).unwrap();
        let server = McpServer::new(session, "main".into(), AiAccess::ProposeChanges, true, "pets.db".into());

        let init = runtime.block_on(server.handle(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}))).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(init["result"]["serverInfo"]["name"], "strata");
        assert!(runtime.block_on(server.handle(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))).is_none());

        let list = runtime.block_on(server.handle(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}))).unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["list_tables", "describe_table", "run_query"]);

        let call = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "run_query", "arguments": {"sql": "SELECT name FROM pets ORDER BY id"}}});
        let reply = runtime.block_on(server.handle(call)).unwrap();
        assert_eq!(reply["result"]["isError"], false);
        assert!(reply["result"]["content"][0]["text"].as_str().unwrap().contains("Rex"));

        let write = json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "run_query", "arguments": {"sql": "DELETE FROM pets"}}});
        let refused = runtime.block_on(server.handle(write)).unwrap();
        assert_eq!(refused["result"]["isError"], true);
        let propose = json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "propose_change", "arguments": {"sql": "DELETE FROM pets", "reason": "x"}}});
        assert_eq!(runtime.block_on(server.handle(propose)).unwrap()["result"]["isError"], true);
        let unknown = runtime.block_on(server.handle(json!({"jsonrpc": "2.0", "id": 6, "method": "resources/list"}))).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        std::fs::remove_file(&path).ok();
    }
}
