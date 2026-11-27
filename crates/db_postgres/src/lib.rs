mod queries;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use db_core::{
    BoxFuture, ColumnInfo, ConnectionConfig, DatabaseSession, DbObject, DriverKind, ForeignKeyInfo, IndexInfo,
    ExecuteRequest, ExecutionHandle, Filter, MAX_CELL_CHARS, ObjectKind, PageRequest, QueryError, RowPage, ServerInfo,
    SqlDialect, SslMode, StatementOutcome, StatementResult, TableDetails, line_for_offset, order_columns, where_clause,
};
use sqlx::Row;
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions, PgSslMode};
use tokio::sync::Mutex;

const DEFAULT_DATABASE: &str = "postgres";
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_CONNECTIONS_PER_DATABASE: u32 = 4;

pub struct PostgresSession {
    options: PgConnectOptions,
    default_database: String,
    pools: Mutex<HashMap<String, PgPool>>,
}

pub async fn connect(config: &ConnectionConfig, password: Option<String>) -> Result<Arc<dyn DatabaseSession>> {
    let session = PostgresSession::new(config, password);
    session.pool(&session.default_database).await?;
    Ok(Arc::new(session))
}

impl PostgresSession {
    fn new(config: &ConnectionConfig, password: Option<String>) -> Self {
        let ssl_mode = match config.ssl_mode {
            SslMode::Disable => PgSslMode::Disable,
            SslMode::Prefer => PgSslMode::Prefer,
            SslMode::Require => PgSslMode::Require,
        };
        let mut options = PgConnectOptions::new()
            .host(&config.host)
            .port(config.port)
            .username(&config.username)
            .ssl_mode(ssl_mode)
            .application_name("Strata");
        if let Some(password) = password.filter(|password| !password.is_empty()) {
            options = options.password(&password);
        }
        if config.read_only {
            options = options.options([("default_transaction_read_only", "on")]);
        }
        let default_database = config
            .database
            .clone()
            .filter(|database| !database.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_DATABASE.into());
        Self {
            options,
            default_database,
            pools: Mutex::new(HashMap::new()),
        }
    }

    async fn pool(&self, database: &str) -> Result<PgPool> {
        let mut pools = self.pools.lock().await;
        if let Some(pool) = pools.get(database) {
            return Ok(pool.clone());
        }
        let pool = PgPoolOptions::new()
            .max_connections(MAX_CONNECTIONS_PER_DATABASE)
            .acquire_timeout(ACQUIRE_TIMEOUT)
            .connect_with(self.options.clone().database(database))
            .await
            .with_context(|| format!("connecting to database \"{database}\""))?;
        tracing::debug!("opened postgres pool for {database}");
        pools.insert(database.to_string(), pool.clone());
        Ok(pool)
    }

    async fn relation_oid(pool: &PgPool, schema: &str, table: &str) -> Result<u32> {
        let oid: sqlx::postgres::types::Oid = sqlx::query_scalar(queries::RELATION_OID)
            .bind(schema)
            .bind(table)
            .fetch_optional(pool)
            .await?
            .with_context(|| format!("table {schema}.{table} not found"))?;
        Ok(oid.0)
    }

    async fn columns(pool: &PgPool, oid: u32) -> Result<Vec<ColumnInfo>> {
        let rows = sqlx::query(queries::COLUMNS)
            .bind(sqlx::postgres::types::Oid(oid))
            .fetch_all(pool)
            .await?;
        rows.iter()
            .map(|row| {
                Ok(ColumnInfo {
                    name: row.try_get(0)?,
                    data_type: row.try_get(1)?,
                    nullable: row.try_get(2)?,
                    default: row.try_get(3)?,
                    is_primary_key: row.try_get(4)?,
                    extra: row.try_get(5)?,
                })
            })
            .collect()
    }
}

fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn pg_error(error: sqlx::Error, statement: &str) -> QueryError {
    match &error {
        sqlx::Error::Database(database_error) => {
            let mut message = database_error.message().to_string();
            let mut line = None;
            if let Some(pg) = database_error.try_downcast_ref::<sqlx::postgres::PgDatabaseError>() {
                if let Some(detail) = pg.detail() {
                    message.push_str(&format!("\nDetail: {detail}"));
                }
                if let Some(hint) = pg.hint() {
                    message.push_str(&format!("\nHint: {hint}"));
                }
                if let Some(sqlx::postgres::PgErrorPosition::Original(position)) = pg.position() {
                    line = Some(line_for_offset(statement, position));
                }
            }
            QueryError { message, line }
        }
        _ => QueryError::new(format!("{error:#}")),
    }
}

fn pg_cell(row: &sqlx::postgres::PgRow, index: usize) -> Option<String> {
    match row.try_get_unchecked::<Option<String>, _>(index) {
        Ok(value) => value,
        Err(_) => row
            .try_get_unchecked::<Option<Vec<u8>>, _>(index)
            .ok()
            .flatten()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
    }
}

async fn run_pg_statement(
    connection: &mut sqlx::postgres::PgConnection,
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
    while let Some(item) = stream.try_next().await.map_err(|error| pg_error(error, statement))? {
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
                rows.push((0..columns.len()).map(|index| pg_cell(&row, index)).collect());
            }
        }
    }
    Ok(if saw_rows {
        StatementOutcome::Rows { columns, rows, truncated }
    } else {
        StatementOutcome::Affected { rows: affected }
    })
}

struct PostgresDialect;

impl SqlDialect for PostgresDialect {
    fn quote_identifier(&self, name: &str) -> String {
        quote_identifier(name)
    }

    fn placeholder(&self, index: usize) -> String {
        format!("${index}")
    }

    fn typed_parameter(&self, placeholder: &str, data_type: &str) -> String {
        format!("CAST({placeholder} AS {data_type})")
    }

    fn text_expression(&self, quoted_column: &str) -> String {
        format!("{quoted_column}::text")
    }

    fn like_operator(&self) -> &'static str {
        "ILIKE"
    }
}

fn object_kind(code: &str) -> Option<ObjectKind> {
    match code {
        "r" | "p" => Some(ObjectKind::Table),
        "v" => Some(ObjectKind::View),
        "m" => Some(ObjectKind::MaterializedView),
        "f" => Some(ObjectKind::ForeignTable),
        "fn" => Some(ObjectKind::Function),
        "pr" => Some(ObjectKind::Procedure),
        _ => None,
    }
}

impl DatabaseSession for PostgresSession {
    fn driver(&self) -> DriverKind {
        DriverKind::Postgres
    }

    fn server_info(&self) -> BoxFuture<'_, Result<ServerInfo>> {
        Box::pin(async move {
            let pool = self.pool(&self.default_database).await?;
            let version: String = sqlx::query_scalar(queries::SERVER_VERSION).fetch_one(&pool).await?;
            Ok(ServerInfo { version })
        })
    }

    fn list_databases(&self) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async move {
            let pool = self.pool(&self.default_database).await?;
            Ok(sqlx::query_scalar(queries::DATABASES).fetch_all(&pool).await?)
        })
    }

    fn list_schemas(&self, database: String) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async move {
            let pool = self.pool(&database).await?;
            Ok(sqlx::query_scalar(queries::SCHEMAS).fetch_all(&pool).await?)
        })
    }

    fn list_objects(&self, database: String, schema: String) -> BoxFuture<'_, Result<Vec<DbObject>>> {
        Box::pin(async move {
            let pool = self.pool(&database).await?;
            let rows = sqlx::query(queries::OBJECTS).bind(&schema).fetch_all(&pool).await?;
            let mut objects = Vec::with_capacity(rows.len());
            for row in &rows {
                let code: String = row.try_get(1)?;
                if let Some(kind) = object_kind(&code) {
                    objects.push(DbObject {
                        name: row.try_get(0)?,
                        kind,
                        signature: row.try_get::<Option<String>, _>(2)?.filter(|signature| !signature.is_empty()),
                    });
                }
            }
            Ok(objects)
        })
    }

    fn list_columns(&self, database: String, schema: String, table: String) -> BoxFuture<'_, Result<Vec<ColumnInfo>>> {
        Box::pin(async move {
            let pool = self.pool(&database).await?;
            let oid = Self::relation_oid(&pool, &schema, &table).await?;
            Self::columns(&pool, oid).await
        })
    }

    fn table_details(&self, database: String, schema: String, table: String) -> BoxFuture<'_, Result<TableDetails>> {
        Box::pin(async move {
            let pool = self.pool(&database).await?;
            let oid = Self::relation_oid(&pool, &schema, &table).await?;
            let columns = Self::columns(&pool, oid).await?;
            let index_rows = sqlx::query(queries::INDEXES)
                .bind(sqlx::postgres::types::Oid(oid))
                .fetch_all(&pool)
                .await?;
            let foreign_key_rows = sqlx::query(queries::FOREIGN_KEYS)
                .bind(sqlx::postgres::types::Oid(oid))
                .fetch_all(&pool)
                .await?;
            let estimated_rows: Option<i64> = sqlx::query_scalar(queries::ESTIMATED_ROWS)
                .bind(sqlx::postgres::types::Oid(oid))
                .fetch_optional(&pool)
                .await?
                .flatten();
            let indexes = index_rows
                .iter()
                .map(|row| {
                    Ok(IndexInfo {
                        name: row.try_get(0)?,
                        columns: row.try_get(1)?,
                        is_unique: row.try_get(2)?,
                        is_primary: row.try_get(3)?,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let foreign_keys = foreign_key_rows
                .iter()
                .map(|row| {
                    Ok(ForeignKeyInfo {
                        name: row.try_get(0)?,
                        columns: row.try_get(1)?,
                        referenced_table: row.try_get(2)?,
                        referenced_columns: row.try_get(3)?,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(TableDetails {
                columns,
                indexes,
                foreign_keys,
                estimated_rows: estimated_rows.filter(|rows| *rows >= 0),
            })
        })
    }

    fn fetch_rows(
        &self,
        database: String,
        schema: String,
        table: String,
        request: PageRequest,
    ) -> BoxFuture<'_, Result<RowPage>> {
        Box::pin(async move {
            let pool = self.pool(&database).await?;
            let oid = Self::relation_oid(&pool, &schema, &table).await?;
            let columns = Self::columns(&pool, oid).await?;
            let select_list = columns
                .iter()
                .map(|column| format!("left({}::text, {MAX_CELL_CHARS})", quote_identifier(&column.name)))
                .collect::<Vec<_>>()
                .join(", ");
            let order = order_columns(&columns, request.sort.as_ref())
                .into_iter()
                .map(|(name, direction)| format!("{} {} NULLS LAST", quote_identifier(&name), direction.sql()))
                .collect::<Vec<_>>();
            let order_clause = if order.is_empty() { String::new() } else { format!(" ORDER BY {}", order.join(", ")) };
            let filter = where_clause(&columns, &request.filters, request.search.as_deref(), &PostgresDialect, 1);
            let limit_placeholder = filter.parameters.len() + 1;
            let sql = format!(
                "SELECT {select_list} FROM {}.{}{}{order_clause} LIMIT ${limit_placeholder} OFFSET ${}",
                quote_identifier(&schema),
                quote_identifier(&table),
                filter.sql,
                limit_placeholder + 1
            );
            let mut query = sqlx::query(&sql);
            for parameter in filter.parameters {
                query = query.bind(parameter);
            }
            let fetched = query
                .bind(i64::from(request.limit) + 1)
                .bind(i64::try_from(request.offset).unwrap_or(i64::MAX))
                .fetch_all(&pool)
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

    fn count_rows(
        &self,
        database: String,
        schema: String,
        table: String,
        filters: Vec<Filter>,
        search: Option<String>,
    ) -> BoxFuture<'_, Result<i64>> {
        Box::pin(async move {
            let pool = self.pool(&database).await?;
            let oid = Self::relation_oid(&pool, &schema, &table).await?;
            let columns = Self::columns(&pool, oid).await?;
            let filter = where_clause(&columns, &filters, search.as_deref(), &PostgresDialect, 1);
            let sql = format!(
                "SELECT count(*) FROM {}.{}{}",
                quote_identifier(&schema),
                quote_identifier(&table),
                filter.sql
            );
            let mut query = sqlx::query_scalar(&sql);
            for parameter in filter.parameters {
                query = query.bind(parameter);
            }
            Ok(query.fetch_one(&pool).await?)
        })
    }

    fn execute(&self, request: ExecuteRequest, handle: ExecutionHandle) -> BoxFuture<'_, Result<Vec<StatementResult>>> {
        Box::pin(async move {
            let database = request.database.clone().unwrap_or_else(|| self.default_database.clone());
            let pool = self.pool(&database).await?;
            let mut connection = pool.acquire().await?;
            let backend: i32 = sqlx::query_scalar("SELECT pg_backend_pid()").fetch_one(&mut *connection).await?;
            handle.set_backend_id(i64::from(backend));
            let mut results = Vec::new();
            for (index, statement) in request.statements.iter().enumerate() {
                let started = std::time::Instant::now();
                let outcome = run_pg_statement(&mut connection, statement, request.row_limit).await;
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
            Ok(results)
        })
    }

    fn cancel(&self, database: Option<String>, backend_id: i64) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let database = database.unwrap_or_else(|| self.default_database.clone());
            let pool = self.pool(&database).await?;
            let pid = i32::try_from(backend_id)?;
            sqlx::query("SELECT pg_cancel_backend($1)").bind(pid).execute(&pool).await?;
            Ok(())
        })
    }

    fn close(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let pools: Vec<PgPool> = self.pools.lock().await.drain().map(|(_, pool)| pool).collect();
            for pool in pools {
                pool.close().await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local_config() -> Option<(ConnectionConfig, Option<String>)> {
        let host = std::env::var("STRATA_TEST_PG_HOST").ok()?;
        let mut config = ConnectionConfig::new("test".into(), DriverKind::Postgres);
        config.host = host;
        config.ssl_mode = SslMode::Disable;
        Some((config, std::env::var("STRATA_TEST_PG_PASSWORD").ok()))
    }

    #[tokio::test]
    async fn introspects_a_live_server() {
        let Some((config, password)) = local_config() else {
            return;
        };
        let session = connect(&config, password).await.unwrap();
        let info = session.server_info().await.unwrap();
        assert!(info.version.starts_with("PostgreSQL"));
        let databases = session.list_databases().await.unwrap();
        assert!(databases.iter().any(|name| name == "postgres"));

        let mut inspected = 0;
        for database in &databases {
            let schemas = session.list_schemas(database.clone()).await.unwrap();
            for schema in schemas {
                let objects = session.list_objects(database.clone(), schema.clone()).await.unwrap();
                for object in objects.iter().filter(|object| object.kind.is_relation()).take(3) {
                    let details = session
                        .table_details(database.clone(), schema.clone(), object.name.clone())
                        .await
                        .unwrap();
                    assert!(!details.columns.is_empty(), "{database}.{schema}.{} has no columns", object.name);
                    let request = PageRequest {
                        limit: 5,
                        offset: 0,
                        sort: None,
                        filters: vec![Filter {
                            column: details.columns[0].name.clone(),
                            operator: db_core::FilterOperator::IsNotNull,
                            value: String::new(),
                        }],
                        search: Some("a".into()),
                    };
                    let page = session
                        .fetch_rows(database.clone(), schema.clone(), object.name.clone(), request)
                        .await
                        .unwrap();
                    assert_eq!(page.columns.len(), details.columns.len());
                    let first_column = &details.columns[0];
                    let filters = vec![Filter {
                        column: first_column.name.clone(),
                        operator: if first_column.data_type.contains("char") || first_column.data_type == "text" {
                            db_core::FilterOperator::Contains
                        } else {
                            db_core::FilterOperator::IsNotNull
                        },
                        value: "a".into(),
                    }];
                    session
                        .count_rows(database.clone(), schema.clone(), object.name.clone(), filters, Some("e".into()))
                        .await
                        .unwrap();
                    inspected += 1;
                }
            }
        }
        println!("inspected {inspected} relations across {} databases", databases.len());

        let request = ExecuteRequest {
            database: None,
            statements: vec![
                "SELECT 1 AS one, 'x'::text AS letter, NULL::int AS nothing, now() AS stamp".into(),
                "SELECT generate_series(1, 10) AS n".into(),
                "SELECT *\nFROM missing_table_for_strata_test".into(),
                "SELECT 2".into(),
            ],
            row_limit: 5,
        };
        let results = session.execute(request, ExecutionHandle::default()).await.unwrap();
        assert_eq!(results.len(), 3);
        match &results[0].outcome {
            Ok(StatementOutcome::Rows { columns, rows, truncated }) => {
                assert_eq!(columns, &vec!["one".to_string(), "letter".into(), "nothing".into(), "stamp".into()]);
                assert_eq!(rows[0][0].as_deref(), Some("1"));
                assert_eq!(rows[0][1].as_deref(), Some("x"));
                assert_eq!(rows[0][2], None);
                assert!(!truncated);
            }
            other => panic!("unexpected {other:?}"),
        }
        match &results[1].outcome {
            Ok(StatementOutcome::Rows { rows, truncated, .. }) => {
                assert_eq!(rows.len(), 5);
                assert!(truncated);
            }
            other => panic!("unexpected {other:?}"),
        }
        let error = results[2].outcome.as_ref().unwrap_err();
        assert!(error.message.contains("missing_table_for_strata_test"));
        assert_eq!(error.line, Some(2));

        let handle = ExecutionHandle::default();
        let slow = ExecuteRequest {
            database: None,
            statements: vec!["SELECT pg_sleep(10)".into()],
            row_limit: 1,
        };
        let session_for_cancel = session.clone();
        let watcher = handle.clone();
        let canceller = tokio::spawn(async move {
            for _ in 0..50 {
                if let Some(id) = watcher.backend_id() {
                    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                    session_for_cancel.cancel(None, id).await.unwrap();
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        });
        let started = std::time::Instant::now();
        let results = session.execute(slow, handle).await.unwrap();
        canceller.await.unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert!(results[0].outcome.as_ref().unwrap_err().message.contains("cancel"));
        session.close().await;
    }
}
