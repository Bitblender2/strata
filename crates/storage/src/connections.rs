use anyhow::{Context as _, Result};
use db_core::{ConnectionConfig, DriverKind, SslMode};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use crate::Store;

const SELECT_CONNECTIONS: &str = "SELECT id, name, driver, host, port, username, database_name, ssl_mode, \
     read_only, is_production FROM connections";

fn from_row(row: &SqliteRow) -> Result<ConnectionConfig> {
    let driver: String = row.try_get("driver")?;
    let port: i64 = row.try_get::<Option<i64>, _>("port")?.unwrap_or_default();
    let driver = DriverKind::parse(&driver).with_context(|| format!("unknown driver {driver}"))?;
    Ok(ConnectionConfig {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        driver,
        host: row.try_get::<Option<String>, _>("host")?.unwrap_or_default(),
        port: u16::try_from(port).unwrap_or(driver.default_port()),
        username: row.try_get::<Option<String>, _>("username")?.unwrap_or_default(),
        database: row.try_get("database_name")?,
        ssl_mode: SslMode::parse(&row.try_get::<Option<String>, _>("ssl_mode")?.unwrap_or_default()),
        read_only: row.try_get("read_only")?,
        is_production: row.try_get("is_production")?,
    })
}

impl Store {
    pub async fn list_connections(&self) -> Result<Vec<ConnectionConfig>> {
        let rows = sqlx::query(&format!("{SELECT_CONNECTIONS} ORDER BY name COLLATE NOCASE, created_at"))
            .fetch_all(self.pool())
            .await?;
        rows.iter().map(from_row).collect()
    }

    pub async fn get_connection(&self, id: &str) -> Result<Option<ConnectionConfig>> {
        let row = sqlx::query(&format!("{SELECT_CONNECTIONS} WHERE id = ?"))
            .bind(id)
            .fetch_optional(self.pool())
            .await?;
        row.as_ref().map(from_row).transpose()
    }

    pub async fn save_connection(&self, config: &ConnectionConfig) -> Result<()> {
        sqlx::query(
            "INSERT INTO connections (id, name, driver, host, port, username, database_name, ssl_mode, \
                                      read_only, is_production) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, driver = excluded.driver, \
                host = excluded.host, port = excluded.port, username = excluded.username, \
                database_name = excluded.database_name, ssl_mode = excluded.ssl_mode, \
                read_only = excluded.read_only, is_production = excluded.is_production, \
                updated_at = CURRENT_TIMESTAMP",
        )
        .bind(&config.id)
        .bind(&config.name)
        .bind(config.driver.as_str())
        .bind(&config.host)
        .bind(i64::from(config.port))
        .bind(&config.username)
        .bind(&config.database)
        .bind(config.ssl_mode.as_str())
        .bind(config.read_only)
        .bind(config.is_production)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn delete_connection(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM connections WHERE id = ?")
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn saves_updates_and_deletes_connections() {
        let store = Store::open_in_memory().await.unwrap();
        let mut config = ConnectionConfig::new("abc".into(), DriverKind::MySql);
        config.name = "Local MySQL".into();
        config.database = Some("shop".into());
        store.save_connection(&config).await.unwrap();
        assert_eq!(store.list_connections().await.unwrap(), vec![config.clone()]);

        config.port = 3307;
        config.read_only = true;
        store.save_connection(&config).await.unwrap();
        assert_eq!(store.get_connection("abc").await.unwrap(), Some(config));

        store.delete_connection("abc").await.unwrap();
        assert!(store.list_connections().await.unwrap().is_empty());
    }
}
