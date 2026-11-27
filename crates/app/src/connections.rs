use std::sync::Arc;

use anyhow::{Context as _, Result};
use db_core::{ConnectionConfig, DatabaseSession, DriverKind, ServerInfo};

pub async fn load_password(connection_id: &str) -> Result<Option<String>> {
    let account = secrets::connection_account(connection_id);
    tokio::task::spawn_blocking(move || secrets::get(&account))
        .await
        .context("keychain task failed")?
}

pub async fn store_password(connection_id: &str, password: Option<String>) -> Result<()> {
    let account = secrets::connection_account(connection_id);
    tokio::task::spawn_blocking(move || match password {
        Some(password) => secrets::set(&account, &password),
        None => secrets::delete(&account),
    })
    .await
    .context("keychain task failed")?
}

pub async fn open_session(config: &ConnectionConfig, password: Option<String>) -> Result<Arc<dyn DatabaseSession>> {
    match config.driver {
        DriverKind::Postgres => db_postgres::connect(config, password).await,
        DriverKind::MySql => db_mysql::connect(config, password).await,
    }
}

pub async fn connect(config: ConnectionConfig) -> Result<(Arc<dyn DatabaseSession>, ServerInfo)> {
    let password = load_password(&config.id).await?;
    let session = open_session(&config, password).await?;
    let info = session.server_info().await?;
    tracing::info!("connected to {config}: {}", info.version);
    Ok((session, info))
}

pub async fn test(config: ConnectionConfig, password: Option<String>) -> Result<ServerInfo> {
    let session = open_session(&config, password).await?;
    let info = session.server_info().await;
    session.close().await;
    info
}

pub fn short_version(version: &str) -> String {
    let words: Vec<&str> = version.split_whitespace().take(2).collect();
    words.join(" ")
}
