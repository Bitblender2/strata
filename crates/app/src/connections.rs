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

pub struct Connected {
    pub session: Arc<dyn DatabaseSession>,
    pub server: ServerInfo,
    pub tunnel: Option<net::Tunnel>,
}

async fn open_tunnel(config: &ConnectionConfig) -> Result<(ConnectionConfig, Option<net::Tunnel>)> {
    let Some(ssh) = config.ssh.clone().filter(|_| !config.driver.is_file_based()) else {
        return Ok((config.clone(), None));
    };
    let target_host = config.host.clone();
    let target_port = config.port;
    let tunnel = tokio::task::spawn_blocking(move || net::Tunnel::open(&ssh, &target_host, target_port))
        .await
        .context("ssh task failed")??;
    let mut effective = config.clone();
    effective.host = "127.0.0.1".into();
    effective.port = tunnel.local_port();
    Ok((effective, Some(tunnel)))
}

pub async fn open_session(config: &ConnectionConfig, password: Option<String>) -> Result<Arc<dyn DatabaseSession>> {
    match config.driver {
        DriverKind::Postgres => db_postgres::connect(config, password).await,
        DriverKind::MySql => db_mysql::connect(config, password).await,
        DriverKind::Sqlite => db_sqlite::connect(config, password).await,
    }
}

pub async fn connect(config: ConnectionConfig) -> Result<Connected> {
    let password = load_password(&config.id).await?;
    let (effective, tunnel) = open_tunnel(&config).await?;
    let session = open_session(&effective, password).await?;
    let server = session.server_info().await?;
    tracing::info!("connected to {config}: {}", server.version);
    Ok(Connected { session, server, tunnel })
}

pub async fn test(config: ConnectionConfig, password: Option<String>) -> Result<ServerInfo> {
    let (effective, tunnel) = open_tunnel(&config).await?;
    let session = open_session(&effective, password).await?;
    let info = session.server_info().await;
    session.close().await;
    drop(tunnel);
    info
}

pub fn short_version(version: &str) -> String {
    let words: Vec<&str> = version.split_whitespace().take(2).collect();
    words.join(" ")
}
