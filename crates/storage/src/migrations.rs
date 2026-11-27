use anyhow::{Context as _, Result};
use sqlx::SqlitePool;

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (
    1,
    "initial schema",
    "CREATE TABLE kv (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    CREATE TABLE connections (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        driver TEXT NOT NULL,
        host TEXT,
        port INTEGER,
        username TEXT,
        database_name TEXT,
        ssl_mode TEXT,
        color TEXT,
        group_name TEXT,
        read_only INTEGER NOT NULL DEFAULT 0,
        is_production INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
        updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    );
    CREATE TABLE query_history (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        connection_id TEXT REFERENCES connections(id) ON DELETE SET NULL,
        sql TEXT NOT NULL,
        source TEXT NOT NULL DEFAULT 'user',
        started_at TEXT NOT NULL,
        duration_ms INTEGER,
        row_count INTEGER,
        error TEXT
    );
    CREATE INDEX query_history_connection ON query_history(connection_id, started_at);
    CREATE TABLE saved_queries (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        connection_id TEXT REFERENCES connections(id) ON DELETE SET NULL,
        sql TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
        updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    );",
    ),
    (2, "ssh and tls settings", MIGRATION_2),
    (3, "ai access per connection", "ALTER TABLE connections ADD COLUMN ai_access TEXT NOT NULL DEFAULT 'read'"),
];

const MIGRATION_2: &str = "ALTER TABLE connections ADD COLUMN ssh_host TEXT;
    ALTER TABLE connections ADD COLUMN ssh_port INTEGER;
    ALTER TABLE connections ADD COLUMN ssh_user TEXT;
    ALTER TABLE connections ADD COLUMN ssh_key_path TEXT;
    ALTER TABLE connections ADD COLUMN ssl_ca_path TEXT;
    ALTER TABLE connections ADD COLUMN ssl_cert_path TEXT;
    ALTER TABLE connections ADD COLUMN ssl_key_path TEXT;";

#[cfg(test)]
pub fn latest_version() -> i64 {
    MIGRATIONS.last().map(|(version, _, _)| *version).unwrap_or(0)
}

pub async fn run(pool: &SqlitePool) -> Result<()> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
    )
    .execute(pool)
    .await?;

    let applied: Option<i64> = sqlx::query_scalar("SELECT MAX(version) FROM schema_migrations")
        .fetch_one(pool)
        .await?;
    let applied = applied.unwrap_or(0);

    for (version, name, sql) in MIGRATIONS.iter().filter(|(version, _, _)| *version > applied) {
        let mut transaction = pool.begin().await?;
        sqlx::raw_sql(sql)
            .execute(&mut *transaction)
            .await
            .with_context(|| format!("migration {version} ({name})"))?;
        sqlx::query("INSERT INTO schema_migrations (version, name) VALUES (?, ?)")
            .bind(version)
            .bind(name)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        tracing::info!("applied migration {version}: {name}");
    }
    Ok(())
}
