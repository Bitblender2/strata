pub mod agent;
mod markdown;
mod panel;
mod settings_view;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ai::{ChatRequest, ChatResult, ProviderConfig, ProviderPreset, SchemaTable, StreamEvent};
use anyhow::Result;
use db_core::{DatabaseSession, DriverKind};
use gpui::{App, Task};
use settings::AppSettings;
use tokio::sync::mpsc;

pub use panel::{AiPanel, AiPanelEvent, AssistContext};

pub mod panel_action {
    pub use super::panel::QuickAction;
}
pub use settings_view::{AiSettingsEvent, AiSettingsView};

pub const API_KEY_ACCOUNT: &str = "ai:api-key";
pub const ASSISTANT_NAME: &str = "Ciel";
const RANKED_TABLES: usize = 10;
const NEIGHBOUR_TABLES: usize = 4;
const MAX_SCHEMAS: usize = 20;

pub fn dialect_label(driver: DriverKind) -> &'static str {
    match driver {
        DriverKind::Postgres => "PostgreSQL",
        DriverKind::MySql => "MySQL",
        DriverKind::Sqlite => "SQLite",
    }
}

pub fn provider(cx: &App) -> (ProviderConfig, ProviderPreset) {
    let settings = &cx.settings().ai;
    let preset = ProviderPreset::parse(&settings.provider);
    (
        ProviderConfig {
            base_url: settings.base_url.clone(),
            model: settings.model.clone(),
            temperature: settings.temperature.clamp(0., 2.),
            azure: preset.is_azure(),
            azure_api_version: settings.azure_api_version.clone(),
        },
        preset,
    )
}

pub fn is_configured(cx: &App) -> bool {
    let (config, preset) = provider(cx);
    !config.base_url.trim().is_empty() && (preset.is_azure() || !config.model.trim().is_empty())
}

pub fn stream(cx: &App, request: ChatRequest, cancel: Arc<AtomicBool>) -> (mpsc::UnboundedReceiver<StreamEvent>, Task<Result<ChatResult>>) {
    let (config, preset) = provider(cx);
    let (sender, receiver) = mpsc::unbounded_channel();
    let task = db_runtime::spawn_blocking(cx, move || {
        let key = if preset.needs_key() { secrets::get(API_KEY_ACCOUNT)? } else { None };
        if preset.needs_key() && key.is_none() {
            anyhow::bail!("Add your {} API key in AI Settings", preset.label());
        }
        ai::stream_chat(&config, key.as_deref(), &request, |event| {
            sender.send(event).ok();
            !cancel.load(Ordering::SeqCst)
        })
    });
    (receiver, task)
}

pub async fn gather_context(
    session: Arc<dyn DatabaseSession>,
    database: Option<String>,
    question: String,
    sql: String,
    budget: usize,
) -> Result<(String, String)> {
    let database = match database {
        Some(database) => database,
        None => match session.driver() {
            DriverKind::Postgres => "postgres".to_string(),
            DriverKind::Sqlite => "main".to_string(),
            DriverKind::MySql => anyhow::bail!("Choose which database to ask about"),
        },
    };
    let mut names: Vec<(String, String, bool)> = Vec::new();
    for schema in session.list_schemas(database.clone()).await?.into_iter().take(MAX_SCHEMAS) {
        for object in session.list_objects(database.clone(), schema.clone()).await? {
            if object.kind.is_relation() {
                let is_view = object.kind != db_core::ObjectKind::Table;
                names.push((schema.clone(), object.name, is_view));
            }
        }
    }
    let pairs: Vec<(String, String)> = names.iter().map(|(schema, name, _)| (schema.clone(), name.clone())).collect();
    let ranked = ai::rank_tables(&pairs, &question, &sql, RANKED_TABLES);
    let mut chosen: Vec<usize> = ranked.clone();
    let mut tables: Vec<SchemaTable> = Vec::new();
    let mut index = 0;
    while index < chosen.len() {
        let (schema, name, is_view) = names[chosen[index]].clone();
        let details = session.table_details(database.clone(), schema.clone(), name.clone()).await?;
        if index < ranked.len() {
            for key in &details.foreign_keys {
                let target_schema = key.referenced_schema.clone().unwrap_or_else(|| schema.clone());
                if chosen.len() < ranked.len() + NEIGHBOUR_TABLES
                    && let Some(position) = names.iter().position(|(candidate_schema, candidate, _)| *candidate == key.referenced_table && *candidate_schema == target_schema)
                    && !chosen.contains(&position)
                {
                    chosen.push(position);
                }
            }
        }
        tables.push(SchemaTable {
            schema: schema.clone(),
            name,
            is_view,
            columns: details.columns.iter().map(|column| (column.name.clone(), column.data_type.clone(), column.is_primary_key)).collect(),
            foreign_keys: details
                .foreign_keys
                .iter()
                .map(|key| (key.columns.clone(), key.referenced_display(), key.referenced_columns.clone()))
                .collect(),
        });
        index += 1;
    }
    let others: Vec<String> = names
        .iter()
        .enumerate()
        .filter(|(position, _)| !chosen.contains(position))
        .map(|(_, (schema, name, _))| format!("{schema}.{name}"))
        .collect();
    Ok((ai::build_schema_context(&tables, &others, budget), database))
}
