use anyhow::{Context as _, Result};
use db_core::{AiAccess, ConnectionConfig, DriverKind, SshConfig, SslMode, TlsFiles};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use crate::Store;

const SELECT_CONNECTIONS: &str = "SELECT id, name, driver, host, port, username, database_name, ssl_mode, \
     read_only, is_production, ssh_host, ssh_port, ssh_user, ssh_key_path, ssl_ca_path, ssl_cert_path, ssl_key_path, \
     ai_access FROM connections";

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
        ssh: row.try_get::<Option<String>, _>("ssh_host")?.filter(|host| !host.is_empty()).map(|host| SshConfig {
            host,
            port: row
                .try_get::<Option<i64>, _>("ssh_port")
                .ok()
                .flatten()
                .and_then(|port| u16::try_from(port).ok())
                .unwrap_or(22),
            user: row.try_get::<Option<String>, _>("ssh_user").ok().flatten().unwrap_or_default(),
            key_path: row.try_get::<Option<String>, _>("ssh_key_path").ok().flatten(),
        }),
        tls: TlsFiles {
            ca_path: row.try_get("ssl_ca_path")?,
            cert_path: row.try_get("ssl_cert_path")?,
            key_path: row.try_get("ssl_key_path")?,
        },
        ai_access: AiAccess::parse(&row.try_get::<Option<String>, _>("ai_access")?.unwrap_or_default()),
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
                                      read_only, is_production, ssh_host, ssh_port, ssh_user, ssh_key_path, \
                                      ssl_ca_path, ssl_cert_path, ssl_key_path, ai_access) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, driver = excluded.driver, \
                host = excluded.host, port = excluded.port, username = excluded.username, \
                database_name = excluded.database_name, ssl_mode = excluded.ssl_mode, \
                read_only = excluded.read_only, is_production = excluded.is_production, \
                ssh_host = excluded.ssh_host, ssh_port = excluded.ssh_port, ssh_user = excluded.ssh_user, \
                ssh_key_path = excluded.ssh_key_path, ssl_ca_path = excluded.ssl_ca_path, \
                ssl_cert_path = excluded.ssl_cert_path, ssl_key_path = excluded.ssl_key_path, \
                ai_access = excluded.ai_access, \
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
        .bind(config.ssh.as_ref().map(|ssh| ssh.host.clone()))
        .bind(config.ssh.as_ref().map(|ssh| i64::from(ssh.port)))
        .bind(config.ssh.as_ref().map(|ssh| ssh.user.clone()))
        .bind(config.ssh.as_ref().and_then(|ssh| ssh.key_path.clone()))
        .bind(&config.tls.ca_path)
        .bind(&config.tls.cert_path)
        .bind(&config.tls.key_path)
        .bind(config.ai_access.as_str())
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
        config.ssl_mode = SslMode::VerifyFull;
        config.ssh = Some(SshConfig {
            host: "bastion.example.com".into(),
            port: 2222,
            user: "deploy".into(),
            key_path: Some("/Users/me/.ssh/id_ed25519".into()),
        });
        config.tls.ca_path = Some("/certs/ca.pem".into());
        config.ai_access = AiAccess::ProposeChanges;
        store.save_connection(&config).await.unwrap();
        assert_eq!(store.get_connection("abc").await.unwrap(), Some(config));

        store.delete_connection("abc").await.unwrap();
        assert!(store.list_connections().await.unwrap().is_empty());
    }
}
