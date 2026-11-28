use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use db_core::{
    BoxFuture, ColumnInfo, ConnectionConfig, DatabaseSession, DbObject, DriverKind, ExecuteRequest, ExecutionHandle,
    Filter, ForeignKeyInfo, IndexInfo, MAX_CELL_CHARS, Mutation, ObjectKind, PageRequest, QueryError, RowPage,
    ServerActivity, ServerInfo, SqliteDialect, StatementOutcome, StatementResult, TableDetails, TransactionSession, TriggerInfo,
    order_columns, where_clause,
};
use sqlx::Row;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use tokio::sync::Mutex;

const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(10);

pub struct SqliteSession {
    pool: SqlitePool,
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub async fn connect(config: &ConnectionConfig, _password: Option<String>) -> Result<Arc<dyn DatabaseSession>> {
    let path = config.host.trim();
    if path.is_empty() {
        bail!("Choose a SQLite database file");
    }
    if !std::path::Path::new(path).exists() {
        bail!("SQLite file not found: {path}");
    }
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false)
        .read_only(config.read_only)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect_with(options)
        .await
        .with_context(|| format!("opening {path}"))?;
    Ok(Arc::new(SqliteSession { pool }))
}

fn cell(row: &sqlx::sqlite::SqliteRow, index: usize) -> Option<String> {
    match row.try_get_unchecked::<Option<String>, _>(index) {
        Ok(value) => value,
        Err(_) => row
            .try_get_unchecked::<Option<Vec<u8>>, _>(index)
            .ok()
            .flatten()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
    }
}

fn query_error(error: sqlx::Error) -> QueryError {
    match &error {
        sqlx::Error::Database(database_error) => QueryError::new(database_error.message()),
        _ => QueryError::new(format!("{error:#}")),
    }
}

async fn run_statement(
    connection: &mut sqlx::sqlite::SqliteConnection,
    statement: &str,
    row_limit: u32,
) -> Result<StatementOutcome, QueryError> {
    use futures_util::TryStreamExt;
    use sqlx::Column;
    let mut stream = sqlx::raw_sql(statement).fetch_many(&mut *connection);
    let mut columns: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    let mut affected = 0;
    let mut saw_rows = false;
    let mut truncated = false;
    while let Some(item) = stream.try_next().await.map_err(query_error)? {
        match item {
            sqlx::Either::Left(result) => affected += result.rows_affected(),
            sqlx::Either::Right(row) => {
                if !saw_rows {
                    saw_rows = true;
                    columns = row.columns().iter().map(|column| column.name().to_string()).collect();
                }
                if rows.len() >= row_limit as usize {
                    truncated = true;
                    break;
                }
                rows.push((0..columns.len()).map(|index| cell(&row, index)).collect());
            }
        }
    }
    Ok(if saw_rows {
        StatementOutcome::Rows { columns, rows, truncated }
    } else {
        StatementOutcome::Affected { rows: affected }
    })
}

async fn run_plain(connection: &mut sqlx::sqlite::SqliteConnection, statement: &str) -> Result<(), sqlx::Error> {
    sqlx::query(statement).persistent(false).execute(connection).await.map(|_| ())
}

async fn run_mutation(connection: &mut sqlx::sqlite::SqliteConnection, mutation: &Mutation) -> Result<()> {
    let mut query = sqlx::query(&mutation.sql);
    for parameter in &mutation.parameters {
        query = query.bind(parameter.clone());
    }
    let affected = query
        .execute(&mut *connection)
        .await
        .map_err(|error| anyhow::anyhow!("{}\n{}", query_error(error).message, mutation.preview))?
        .rows_affected();
    if mutation.expect_one_row && affected != 1 {
        bail!(
            "Expected to change 1 row but changed {affected}. The row may have been edited or deleted by someone else.\n{}",
            mutation.preview
        );
    }
    Ok(())
}

async fn run_statements(
    connection: &mut sqlx::sqlite::SqliteConnection,
    statements: &[String],
    row_limit: u32,
) -> Vec<StatementResult> {
    let mut results = Vec::new();
    for (index, statement) in statements.iter().enumerate() {
        let started = std::time::Instant::now();
        let outcome = run_statement(connection, statement, row_limit).await;
        let failed = outcome.is_err();
        results.push(StatementResult {
            index,
            sql: statement.clone(),
            outcome,
            elapsed: started.elapsed(),
        });
        if failed {
            break;
        }
    }
    results
}

pub struct SqliteTransaction {
    connection: Mutex<Option<sqlx::pool::PoolConnection<sqlx::Sqlite>>>,
}

impl SqliteTransaction {
    async fn finish(&self, statement: &str) -> Result<()> {
        let mut guard = self.connection.lock().await;
        let mut connection = guard.take().context("transaction already finished")?;
        run_plain(&mut connection, statement).await?;
        Ok(())
    }
}

impl Drop for SqliteTransaction {
    fn drop(&mut self) {
        if let Some(mut connection) = self.connection.get_mut().take() {
            connection.close_on_drop();
        }
    }
}

impl TransactionSession for SqliteTransaction {
    fn execute(&self, statements: Vec<String>, row_limit: u32, _handle: ExecutionHandle) -> BoxFuture<'_, Result<Vec<StatementResult>>> {
        Box::pin(async move {
            let mut guard = self.connection.lock().await;
            let connection = guard.as_mut().context("transaction already finished")?;
            Ok(run_statements(connection, &statements, row_limit).await)
        })
    }

    fn commit(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { self.finish("COMMIT").await })
    }

    fn rollback(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { self.finish("ROLLBACK").await })
    }
}

impl SqliteSession {
    async fn columns(&self, database: &str, table: &str) -> Result<Vec<ColumnInfo>> {
        let rows = sqlx::query("SELECT name, type, \"notnull\", dflt_value, pk FROM pragma_table_info(?1, ?2) ORDER BY cid")
            .bind(table)
            .bind(database)
            .fetch_all(&self.pool)
            .await?;
        let primary_keys = rows.iter().filter(|row| row.try_get::<i64, _>(4).unwrap_or(0) > 0).count();
        rows.iter()
            .map(|row| {
                let data_type: String = row.try_get(1)?;
                let not_null: i64 = row.try_get(2)?;
                let pk: i64 = row.try_get(4)?;
                let rowid_alias = pk > 0 && primary_keys == 1 && data_type.eq_ignore_ascii_case("INTEGER");
                Ok(ColumnInfo {
                    name: row.try_get(0)?,
                    data_type: if data_type.is_empty() { "ANY".into() } else { data_type },
                    nullable: not_null == 0 && pk == 0,
                    default: row.try_get(3)?,
                    is_primary_key: pk > 0,
                    extra: rowid_alias.then(|| "auto_increment".to_string()),
                })
            })
            .collect()
    }
}

impl DatabaseSession for SqliteSession {
    fn driver(&self) -> DriverKind {
        DriverKind::Sqlite
    }

    fn server_info(&self) -> BoxFuture<'_, Result<ServerInfo>> {
        Box::pin(async move {
            let version: String = sqlx::query_scalar("SELECT sqlite_version()").fetch_one(&self.pool).await?;
            Ok(ServerInfo {
                version: format!("SQLite {version}"),
            })
        })
    }

    fn list_databases(&self) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async move {
            let names: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_database_list WHERE name <> 'temp' ORDER BY seq")
                .fetch_all(&self.pool)
                .await?;
            Ok(names)
        })
    }

    fn list_schemas(&self, database: String) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async move { Ok(vec![database]) })
    }

    fn list_objects(&self, database: String, _schema: String) -> BoxFuture<'_, Result<Vec<DbObject>>> {
        Box::pin(async move {
            let sql = format!(
                "SELECT name, type FROM {}.sqlite_master WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name",
                quote(&database)
            );
            let rows = sqlx::query(&sql).fetch_all(&self.pool).await?;
            rows.iter()
                .map(|row| {
                    let kind: String = row.try_get(1)?;
                    Ok(DbObject {
                        name: row.try_get(0)?,
                        kind: if kind == "view" { ObjectKind::View } else { ObjectKind::Table },
                        signature: None,
                    })
                })
                .collect()
        })
    }

    fn list_columns(&self, database: String, _schema: String, table: String) -> BoxFuture<'_, Result<Vec<ColumnInfo>>> {
        Box::pin(async move { self.columns(&database, &table).await })
    }

    fn table_details(&self, database: String, _schema: String, table: String) -> BoxFuture<'_, Result<TableDetails>> {
        Box::pin(async move {
            let columns = self.columns(&database, &table).await?;
            let index_rows = sqlx::query("SELECT name, \"unique\", origin FROM pragma_index_list(?1, ?2) ORDER BY origin = 'pk' DESC, name")
                .bind(&table)
                .bind(&database)
                .fetch_all(&self.pool)
                .await?;
            let mut indexes = Vec::new();
            for row in &index_rows {
                let name: String = row.try_get(0)?;
                let unique: i64 = row.try_get(1)?;
                let origin: String = row.try_get(2)?;
                let index_columns: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_index_info(?1, ?2) ORDER BY seqno")
                    .bind(&name)
                    .bind(&database)
                    .fetch_all(&self.pool)
                    .await?;
                indexes.push(IndexInfo {
                    name,
                    columns: index_columns.join(", "),
                    is_unique: unique != 0,
                    is_primary: origin == "pk",
                });
            }
            let primary: Vec<String> = columns.iter().filter(|column| column.is_primary_key).map(|column| column.name.clone()).collect();
            if !primary.is_empty() && !indexes.iter().any(|index| index.is_primary) {
                indexes.insert(
                    0,
                    IndexInfo {
                        name: "PRIMARY KEY".into(),
                        columns: primary.join(", "),
                        is_unique: true,
                        is_primary: true,
                    },
                );
            }
            let key_rows = sqlx::query("SELECT id, \"table\", \"from\", \"to\" FROM pragma_foreign_key_list(?1, ?2) ORDER BY id, seq")
                .bind(&table)
                .bind(&database)
                .fetch_all(&self.pool)
                .await?;
            let mut grouped: BTreeMap<i64, (String, Vec<String>, Vec<String>)> = BTreeMap::new();
            for row in &key_rows {
                let id: i64 = row.try_get(0)?;
                let entry = grouped.entry(id).or_insert_with(|| (row.try_get(1).unwrap_or_default(), Vec::new(), Vec::new()));
                entry.1.push(row.try_get(2)?);
                entry.2.push(row.try_get::<Option<String>, _>(3)?.unwrap_or_default());
            }
            let foreign_keys = grouped
                .into_iter()
                .map(|(id, (referenced, local, remote))| ForeignKeyInfo {
                    name: format!("fk_{table}_{id}"),
                    columns: local.join(", "),
                    referenced_schema: Some(database.clone()),
                    referenced_table: referenced,
                    referenced_columns: remote.join(", "),
                })
                .collect();
            let trigger_sql = format!("SELECT name, sql FROM {}.sqlite_master WHERE type = 'trigger' AND tbl_name = ?1 ORDER BY name", quote(&database));
            let triggers = sqlx::query(&trigger_sql)
                .bind(&table)
                .fetch_all(&self.pool)
                .await?
                .iter()
                .map(|row| {
                    Ok(TriggerInfo {
                        name: row.try_get(0)?,
                        definition: row.try_get::<Option<String>, _>(1)?.unwrap_or_default(),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(TableDetails {
                columns,
                indexes,
                foreign_keys,
                triggers,
                estimated_rows: None,
            })
        })
    }

    fn fetch_rows(&self, database: String, _schema: String, table: String, request: PageRequest) -> BoxFuture<'_, Result<RowPage>> {
        Box::pin(async move {
            let columns = self.columns(&database, &table).await?;
            let select_list = columns
                .iter()
                .map(|column| format!("substr(CAST({} AS TEXT), 1, {MAX_CELL_CHARS})", quote(&column.name)))
                .collect::<Vec<_>>()
                .join(", ");
            let order = order_columns(&columns, request.sort.as_ref())
                .into_iter()
                .map(|(name, direction)| format!("{} {} NULLS LAST", quote(&name), direction.sql()))
                .collect::<Vec<_>>();
            let order_clause = if order.is_empty() { String::new() } else { format!(" ORDER BY {}", order.join(", ")) };
            let filter = where_clause(&columns, &request.filters, request.search.as_deref(), &SqliteDialect, 1);
            let limit_index = filter.parameters.len() + 1;
            let sql = format!(
                "SELECT {select_list} FROM {}.{}{}{order_clause} LIMIT ?{limit_index} OFFSET ?{}",
                quote(&database),
                quote(&table),
                filter.sql,
                limit_index + 1
            );
            let mut query = sqlx::query(&sql);
            for parameter in filter.parameters {
                query = query.bind(parameter);
            }
            let fetched = query
                .bind(i64::from(request.limit) + 1)
                .bind(i64::try_from(request.offset).unwrap_or(i64::MAX))
                .fetch_all(&self.pool)
                .await?;
            let has_more = fetched.len() > request.limit as usize;
            let rows = fetched
                .iter()
                .take(request.limit as usize)
                .map(|row| (0..columns.len()).map(|index| row.try_get::<Option<String>, _>(index)).collect::<Result<Vec<_>, _>>())
                .collect::<Result<Vec<_>, _>>()?;
            Ok(RowPage {
                columns: columns.into_iter().map(|column| column.name).collect(),
                rows,
                has_more,
            })
        })
    }

    fn count_rows(&self, database: String, _schema: String, table: String, filters: Vec<Filter>, search: Option<String>) -> BoxFuture<'_, Result<i64>> {
        Box::pin(async move {
            let columns = self.columns(&database, &table).await?;
            let filter = where_clause(&columns, &filters, search.as_deref(), &SqliteDialect, 1);
            let sql = format!("SELECT count(*) FROM {}.{}{}", quote(&database), quote(&table), filter.sql);
            let mut query = sqlx::query_scalar(&sql);
            for parameter in filter.parameters {
                query = query.bind(parameter);
            }
            Ok(query.fetch_one(&self.pool).await?)
        })
    }

    fn execute(&self, request: ExecuteRequest, _handle: ExecutionHandle) -> BoxFuture<'_, Result<Vec<StatementResult>>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await?;
            Ok(run_statements(&mut connection, &request.statements, request.row_limit).await)
        })
    }

    fn cancel(&self, _database: Option<String>, _backend_id: i64) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { bail!("SQLite queries can't be cancelled from Strata") })
    }

    fn apply_mutations(&self, _database: String, mutations: Vec<Mutation>) -> BoxFuture<'_, Result<u64>> {
        Box::pin(async move {
            let mut transaction = self.pool.begin().await?;
            for mutation in &mutations {
                run_mutation(&mut transaction, mutation).await?;
            }
            transaction.commit().await?;
            Ok(mutations.len() as u64)
        })
    }

    fn run_ddl(&self, _database: String, statements: Vec<String>) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let mut transaction = self.pool.begin().await?;
            for statement in &statements {
                run_plain(&mut transaction, statement)
                    .await
                    .map_err(|error| anyhow::anyhow!("{}\n{statement}", query_error(error).message))?;
            }
            transaction.commit().await?;
            Ok(())
        })
    }

    fn table_ddl(&self, database: String, _schema: String, table: String) -> BoxFuture<'_, Result<String>> {
        Box::pin(async move {
            let sql = format!(
                "SELECT sql FROM {}.sqlite_master WHERE tbl_name = ?1 AND sql IS NOT NULL \
                 ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'view' THEN 0 WHEN 'index' THEN 1 ELSE 2 END, name",
                quote(&database)
            );
            let statements: Vec<String> = sqlx::query_scalar(&sql).bind(&table).fetch_all(&self.pool).await?;
            if statements.is_empty() {
                bail!("no definition found for {table}");
            }
            Ok(statements.into_iter().map(|statement| format!("{statement};")).collect::<Vec<_>>().join("\n\n"))
        })
    }

    fn open_transaction(&self, _database: Option<String>) -> BoxFuture<'_, Result<Arc<dyn TransactionSession>>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await?;
            run_plain(&mut connection, "BEGIN").await?;
            Ok(Arc::new(SqliteTransaction {
                connection: Mutex::new(Some(connection)),
            }) as Arc<dyn TransactionSession>)
        })
    }

    fn query_read_only(&self, _database: Option<String>, sql: String, row_limit: u32) -> BoxFuture<'_, Result<StatementResult>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await?;
            run_plain(&mut connection, "PRAGMA query_only = ON").await?;
            let started = std::time::Instant::now();
            let outcome = run_statement(&mut connection, &sql, row_limit).await;
            let elapsed = started.elapsed();
            if run_plain(&mut connection, "PRAGMA query_only = OFF").await.is_err() {
                connection.close_on_drop();
            }
            Ok(StatementResult { index: 0, sql, outcome, elapsed })
        })
    }

    fn dry_run(&self, _database: Option<String>, sql: String) -> BoxFuture<'_, Result<u64>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await?;
            run_plain(&mut connection, "BEGIN").await?;
            let outcome = run_statement(&mut connection, &sql, 1).await;
            let count = match outcome {
                Ok(StatementOutcome::Affected { rows }) => Ok(rows),
                Ok(StatementOutcome::Rows { rows, .. }) => Ok(rows.len() as u64),
                Err(error) => Err(anyhow::anyhow!(error.message)),
            };
            if run_plain(&mut connection, "ROLLBACK").await.is_err() {
                connection.close_on_drop();
            }
            count
        })
    }

    fn server_activity(&self) -> BoxFuture<'_, Result<ServerActivity>> {
        Box::pin(async move { bail!("SQLite is a file, so it has no server sessions to monitor") })
    }

    fn terminate(&self, _session_id: i64, _query_only: bool) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { bail!("SQLite has no server sessions") })
    }

    fn list_roles(&self) -> BoxFuture<'_, Result<RowPage>> {
        Box::pin(async move { bail!("SQLite has no users or roles") })
    }

    fn role_grants(&self, _role: String) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async move { bail!("SQLite has no users or roles") })
    }

    fn close(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move { self.pool.close().await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use db_core::{CellValue, FilterOperator, RowChange, TableRef, build_mutation};

    #[tokio::test]
    async fn round_trips_a_sqlite_file() {
        let path = std::env::temp_dir().join(format!("strata-test-{}.db", std::process::id()));
        std::fs::remove_file(&path).ok();
        let create = SqliteConnectOptions::new().filename(&path).create_if_missing(true);
        let bootstrap = SqlitePool::connect_with(create).await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
             CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT, author_id INTEGER REFERENCES authors(id));
             CREATE INDEX books_title ON books(title);
             INSERT INTO authors (name) VALUES ('Ann'), ('Ben');
             INSERT INTO books (title, author_id) VALUES ('Rust', 1), ('SQL', 2);",
        )
        .execute(&bootstrap)
        .await
        .unwrap();
        bootstrap.close().await;

        let mut config = ConnectionConfig::new("t".into(), DriverKind::Sqlite);
        config.host = path.to_string_lossy().into_owned();
        let session = connect(&config, None).await.unwrap();
        assert!(session.server_info().await.unwrap().version.starts_with("SQLite"));
        assert_eq!(session.list_databases().await.unwrap(), vec!["main".to_string()]);
        let objects = session.list_objects("main".into(), "main".into()).await.unwrap();
        assert_eq!(objects.iter().map(|object| object.name.as_str()).collect::<Vec<_>>(), vec!["authors", "books"]);

        let details = session.table_details("main".into(), "main".into(), "books".into()).await.unwrap();
        assert!(details.columns[0].is_primary_key);
        assert_eq!(details.foreign_keys[0].referenced_table, "authors");
        assert!(details.indexes.iter().any(|index| index.name == "books_title"));

        let request = PageRequest {
            limit: 10,
            offset: 0,
            sort: None,
            filters: vec![Filter { column: "title".into(), operator: FilterOperator::StartsWith, value: "R".into() }],
            search: None,
        };
        let page = session.fetch_rows("main".into(), "main".into(), "books".into(), request).await.unwrap();
        assert_eq!(page.rows, vec![vec![Some("1".into()), Some("Rust".into()), Some("1".into())]]);

        let columns = session.list_columns("main".into(), "main".into(), "authors".into()).await.unwrap();
        let table = TableRef { qualifier: Some("main"), table: "authors" };
        let mutations = vec![
            build_mutation(
                &RowChange::Insert { values: vec![("id".into(), CellValue::Default), ("name".into(), CellValue::Text("Cy".into()))] },
                &table,
                &columns,
                &SqliteDialect,
            ),
            build_mutation(
                &RowChange::Update { key: vec![("id".into(), Some("2".into()))], values: vec![("name".into(), Some("Bea".into()))] },
                &table,
                &columns,
                &SqliteDialect,
            ),
        ];
        session.apply_mutations("main".into(), mutations).await.unwrap();
        assert_eq!(session.count_rows("main".into(), "main".into(), "authors".into(), vec![], Some("e".into())).await.unwrap(), 1);

        let results = session
            .execute(
                ExecuteRequest { database: None, statements: vec!["SELECT id, name FROM authors ORDER BY id".into(), "SELEC 1".into()], row_limit: 10 },
                ExecutionHandle::default(),
            )
            .await
            .unwrap();
        match &results[0].outcome {
            Ok(StatementOutcome::Rows { rows, .. }) => assert_eq!(rows.len(), 3),
            other => panic!("unexpected {other:?}"),
        }
        assert!(results[1].outcome.is_err());

        let ddl = session.table_ddl("main".into(), "main".into(), "books".into()).await.unwrap();
        assert!(ddl.contains("CREATE TABLE books") && ddl.contains("CREATE INDEX books_title"), "{ddl}");

        let transaction = session.open_transaction(None).await.unwrap();
        transaction.execute(vec!["DELETE FROM books".into()], 10, ExecutionHandle::default()).await.unwrap();
        transaction.rollback().await.unwrap();
        assert_eq!(session.count_rows("main".into(), "main".into(), "books".into(), vec![], None).await.unwrap(), 2);

        let blocked = session.query_read_only(None, "DELETE FROM books".into(), 10).await.unwrap();
        assert!(blocked.outcome.is_err());
        assert_eq!(session.count_rows("main".into(), "main".into(), "books".into(), vec![], None).await.unwrap(), 2);
        let read = session.query_read_only(None, "SELECT count(*) FROM books".into(), 10).await.unwrap();
        assert!(read.outcome.is_ok());
        assert_eq!(session.dry_run(None, "DELETE FROM books".into()).await.unwrap(), 2);
        assert_eq!(session.count_rows("main".into(), "main".into(), "books".into(), vec![], None).await.unwrap(), 2);

        session.close().await;
        std::fs::remove_file(&path).ok();
    }
}
