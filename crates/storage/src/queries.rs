use anyhow::Result;
use sqlx::Row;

use crate::Store;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: i64,
    pub connection_id: Option<String>,
    pub sql: String,
    pub started_at: String,
    pub duration_ms: Option<i64>,
    pub row_count: Option<i64>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHistoryEntry {
    pub connection_id: Option<String>,
    pub sql: String,
    pub duration_ms: i64,
    pub row_count: Option<i64>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedQuery {
    pub id: String,
    pub name: String,
    pub connection_id: Option<String>,
    pub sql: String,
    pub updated_at: String,
}

const HISTORY_LIMIT: i64 = 5000;

impl Store {
    pub async fn record_history(&self, entry: &NewHistoryEntry) -> Result<()> {
        sqlx::query(
            "INSERT INTO query_history (connection_id, sql, source, started_at, duration_ms, row_count, error) \
             VALUES (?, ?, 'user', strftime('%Y-%m-%d %H:%M:%f', 'now'), ?, ?, ?)",
        )
        .bind(&entry.connection_id)
        .bind(&entry.sql)
        .bind(entry.duration_ms)
        .bind(entry.row_count)
        .bind(&entry.error)
        .execute(self.pool())
        .await?;
        sqlx::query("DELETE FROM query_history WHERE id <= (SELECT MAX(id) FROM query_history) - ?")
            .bind(HISTORY_LIMIT)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    pub async fn search_history(&self, search: &str, limit: i64) -> Result<Vec<HistoryEntry>> {
        let pattern = format!("%{}%", search.trim());
        let rows = sqlx::query(
            "SELECT id, connection_id, sql, started_at, duration_ms, row_count, error FROM query_history \
             WHERE sql LIKE ? ORDER BY id DESC LIMIT ?",
        )
        .bind(pattern)
        .bind(limit)
        .fetch_all(self.pool())
        .await?;
        rows.iter()
            .map(|row| {
                Ok(HistoryEntry {
                    id: row.try_get("id")?,
                    connection_id: row.try_get("connection_id")?,
                    sql: row.try_get("sql")?,
                    started_at: row.try_get("started_at")?,
                    duration_ms: row.try_get("duration_ms")?,
                    row_count: row.try_get("row_count")?,
                    error: row.try_get("error")?,
                })
            })
            .collect()
    }

    pub async fn clear_history(&self) -> Result<()> {
        sqlx::query("DELETE FROM query_history").execute(self.pool()).await?;
        Ok(())
    }

    pub async fn save_query(&self, query: &SavedQuery) -> Result<()> {
        sqlx::query(
            "INSERT INTO saved_queries (id, name, connection_id, sql) VALUES (?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, connection_id = excluded.connection_id, \
             sql = excluded.sql, updated_at = CURRENT_TIMESTAMP",
        )
        .bind(&query.id)
        .bind(&query.name)
        .bind(&query.connection_id)
        .bind(&query.sql)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub async fn list_saved_queries(&self, search: &str) -> Result<Vec<SavedQuery>> {
        let pattern = format!("%{}%", search.trim());
        let rows = sqlx::query(
            "SELECT id, name, connection_id, sql, updated_at FROM saved_queries \
             WHERE name LIKE ? OR sql LIKE ? ORDER BY name COLLATE NOCASE",
        )
        .bind(&pattern)
        .bind(&pattern)
        .fetch_all(self.pool())
        .await?;
        rows.iter()
            .map(|row| {
                Ok(SavedQuery {
                    id: row.try_get("id")?,
                    name: row.try_get("name")?,
                    connection_id: row.try_get("connection_id")?,
                    sql: row.try_get("sql")?,
                    updated_at: row.try_get("updated_at")?,
                })
            })
            .collect()
    }

    pub async fn delete_saved_query(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM saved_queries WHERE id = ?").bind(id).execute(self.pool()).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn records_and_searches_history_newest_first() {
        let store = Store::open_in_memory().await.unwrap();
        for sql in ["SELECT 1", "SELECT * FROM users", "UPDATE users SET a = 1"] {
            store
                .record_history(&NewHistoryEntry {
                    connection_id: None,
                    sql: sql.into(),
                    duration_ms: 3,
                    row_count: Some(1),
                    error: None,
                })
                .await
                .unwrap();
        }
        let all = store.search_history("", 10).await.unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].sql, "UPDATE users SET a = 1");
        let users = store.search_history("users", 10).await.unwrap();
        assert_eq!(users.len(), 2);
        store.clear_history().await.unwrap();
        assert!(store.search_history("", 10).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn saves_updates_and_deletes_queries() {
        let store = Store::open_in_memory().await.unwrap();
        let mut query = SavedQuery {
            id: "q1".into(),
            name: "Active users".into(),
            connection_id: None,
            sql: "SELECT * FROM users WHERE active".into(),
            updated_at: String::new(),
        };
        store.save_query(&query).await.unwrap();
        query.name = "Active users v2".into();
        store.save_query(&query).await.unwrap();
        let listed = store.list_saved_queries("active").await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "Active users v2");
        store.delete_saved_query("q1").await.unwrap();
        assert!(store.list_saved_queries("").await.unwrap().is_empty());
    }
}
