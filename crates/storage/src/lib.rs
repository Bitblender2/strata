mod connections;
mod migrations;
mod queries;

pub use queries::{HistoryEntry, NewHistoryEntry, SavedQuery};

use std::path::Path;
use std::str::FromStr;

use anyhow::{Context as _, Result};
use sqlx::Row;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};

#[derive(Clone)]
pub struct Store {
    pool: SqlitePool,
}

impl Store {
    pub async fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.display()))?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true);
        Self::connect(options).await
    }

    pub async fn open_in_memory() -> Result<Self> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        let pool = SqlitePoolOptions::new().max_connections(1).connect_with(options).await?;
        let store = Self { pool };
        migrations::run(&store.pool).await?;
        Ok(store)
    }

    async fn connect(options: SqliteConnectOptions) -> Result<Self> {
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .context("opening app database")?;
        migrations::run(&pool).await?;
        Ok(Self { pool })
    }

    pub async fn get_value(&self, key: &str) -> Result<Option<String>> {
        let row = sqlx::query("SELECT value FROM kv WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|row| row.get::<String, _>("value")))
    }

    pub async fn set_value(&self, key: &str, value: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO kv (key, value, updated_at) VALUES (?, ?, CURRENT_TIMESTAMP)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub(crate) fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub async fn schema_version(&self) -> Result<i64> {
        let version: Option<i64> = sqlx::query_scalar("SELECT MAX(version) FROM schema_migrations")
            .fetch_one(&self.pool)
            .await?;
        Ok(version.unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stores_and_overwrites_values() {
        let store = Store::open_in_memory().await.unwrap();
        assert_eq!(store.get_value("sidebar_width").await.unwrap(), None);
        store.set_value("sidebar_width", "260").await.unwrap();
        store.set_value("sidebar_width", "300").await.unwrap();
        assert_eq!(store.get_value("sidebar_width").await.unwrap().as_deref(), Some("300"));
    }

    #[tokio::test]
    async fn migrations_are_applied_once() {
        let store = Store::open_in_memory().await.unwrap();
        let version = store.schema_version().await.unwrap();
        migrations::run(&store.pool).await.unwrap();
        assert_eq!(store.schema_version().await.unwrap(), version);
        assert_eq!(version, migrations::latest_version());
    }
}
