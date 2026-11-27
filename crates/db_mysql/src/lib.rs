mod queries;

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use db_core::{
    BoxFuture, ColumnInfo, ConnectionConfig, DatabaseSession, DbObject, DriverKind, ForeignKeyInfo, IndexInfo,
    ExecuteRequest, ExecutionHandle, Filter, MAX_CELL_CHARS, ObjectKind, PageRequest, QueryError, RowPage, ServerInfo,
    SqlDialect, SslMode, StatementOutcome, StatementResult, TableDetails, line_from_mysql_message, order_columns,
    where_clause,
};
use sqlx::Executor;
use sqlx::Row;
use sqlx::mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions, MySqlSslMode};

const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_CONNECTIONS: u32 = 4;

pub struct MySqlSession {
    pool: MySqlPool,
}

pub async fn connect(config: &ConnectionConfig, password: Option<String>) -> Result<Arc<dyn DatabaseSession>> {
    let ssl_mode = match config.ssl_mode {
        SslMode::Disable => MySqlSslMode::Disabled,
        SslMode::Prefer => MySqlSslMode::Preferred,
        SslMode::Require => MySqlSslMode::Required,
    };
    let mut options = MySqlConnectOptions::new()
        .host(&config.host)
        .port(config.port)
        .username(&config.username)
        .ssl_mode(ssl_mode);
    if let Some(password) = password.filter(|password| !password.is_empty()) {
        options = options.password(&password);
    }
    if let Some(database) = config.database.as_deref().filter(|database| !database.trim().is_empty()) {
        options = options.database(database);
    }

    let read_only = config.read_only;
    let pool = MySqlPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .after_connect(move |connection, _| {
            Box::pin(async move {
                if read_only {
                    connection.execute("SET SESSION TRANSACTION READ ONLY").await?;
                }
                Ok(())
            })
        })
        .connect_with(options)
        .await
        .with_context(|| format!("connecting to {}", config.address()))?;
    Ok(Arc::new(MySqlSession { pool }))
}

fn quote_identifier(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

fn mysql_error(error: sqlx::Error) -> QueryError {
    match &error {
        sqlx::Error::Database(database_error) => {
            let message = database_error.message().to_string();
            QueryError {
                line: line_from_mysql_message(&message),
                message,
            }
        }
        _ => QueryError::new(format!("{error:#}")),
    }
}

fn mysql_cell(row: &sqlx::mysql::MySqlRow, index: usize) -> Option<String> {
    match row.try_get_unchecked::<Option<String>, _>(index) {
        Ok(value) => value,
        Err(_) => row
            .try_get_unchecked::<Option<Vec<u8>>, _>(index)
            .ok()
            .flatten()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
    }
}

async fn run_mysql_statement(
    connection: &mut sqlx::mysql::MySqlConnection,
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
    while let Some(item) = stream.try_next().await.map_err(|error| mysql_error(error))? {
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
                rows.push((0..columns.len()).map(|index| mysql_cell(&row, index)).collect());
            }
        }
    }
    Ok(if saw_rows {
        StatementOutcome::Rows { columns, rows, truncated }
    } else {
        StatementOutcome::Affected { rows: affected }
    })
}

struct MySqlDialect;

impl SqlDialect for MySqlDialect {
    fn quote_identifier(&self, name: &str) -> String {
        quote_identifier(name)
    }

    fn placeholder(&self, _index: usize) -> String {
        "?".into()
    }

    fn typed_parameter(&self, placeholder: &str, _data_type: &str) -> String {
        placeholder.to_string()
    }

    fn text_expression(&self, quoted_column: &str) -> String {
        format!("CAST({quoted_column} AS CHAR)")
    }

    fn like_operator(&self) -> &'static str {
        "LIKE"
    }
}

fn cell_text(row: &sqlx::mysql::MySqlRow, index: usize) -> Result<Option<String>> {
    match row.try_get::<Option<String>, _>(index) {
        Ok(value) => Ok(value),
        Err(_) => Ok(row
            .try_get::<Option<Vec<u8>>, _>(index)?
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())),
    }
}

fn object_kind(table_type: &str) -> Option<ObjectKind> {
    match table_type {
        "BASE TABLE" | "SYSTEM VERSIONED" => Some(ObjectKind::Table),
        "VIEW" | "SYSTEM VIEW" => Some(ObjectKind::View),
        "FUNCTION" => Some(ObjectKind::Function),
        "PROCEDURE" => Some(ObjectKind::Procedure),
        _ => None,
    }
}

impl MySqlSession {
    async fn columns(&self, schema: &str, table: &str) -> Result<Vec<ColumnInfo>> {
        let rows = sqlx::query(queries::COLUMNS)
            .bind(schema)
            .bind(table)
            .fetch_all(&self.pool)
            .await?;
        rows.iter()
            .map(|row| {
                let nullable: String = row.try_get(2)?;
                let key: String = row.try_get(4)?;
                let extra: String = row.try_get(5)?;
                Ok(ColumnInfo {
                    name: row.try_get(0)?,
                    data_type: row.try_get(1)?,
                    nullable: nullable == "YES",
                    default: row.try_get(3)?,
                    is_primary_key: key == "PRI",
                    extra: (!extra.is_empty()).then_some(extra),
                })
            })
            .collect()
    }
}

impl DatabaseSession for MySqlSession {
    fn driver(&self) -> DriverKind {
        DriverKind::MySql
    }

    fn server_info(&self) -> BoxFuture<'_, Result<ServerInfo>> {
        Box::pin(async move {
            let version: String = sqlx::query_scalar(queries::SERVER_VERSION).fetch_one(&self.pool).await?;
            Ok(ServerInfo {
                version: format!("MySQL {version}"),
            })
        })
    }

    fn list_databases(&self) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async move { Ok(sqlx::query_scalar(queries::DATABASES).fetch_all(&self.pool).await?) })
    }

    fn list_schemas(&self, database: String) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async move { Ok(vec![database]) })
    }

    fn list_objects(&self, database: String, _schema: String) -> BoxFuture<'_, Result<Vec<DbObject>>> {
        Box::pin(async move {
            let rows = sqlx::query(queries::OBJECTS)
                .bind(&database)
                .bind(&database)
                .fetch_all(&self.pool)
                .await?;
            let mut objects = Vec::with_capacity(rows.len());
            for row in &rows {
                let table_type: String = row.try_get(1)?;
                if let Some(kind) = object_kind(&table_type) {
                    objects.push(DbObject {
                        name: row.try_get(0)?,
                        kind,
                        signature: None,
                    });
                }
            }
            Ok(objects)
        })
    }

    fn list_columns(&self, database: String, _schema: String, table: String) -> BoxFuture<'_, Result<Vec<ColumnInfo>>> {
        Box::pin(async move { self.columns(&database, &table).await })
    }

    fn table_details(&self, database: String, _schema: String, table: String) -> BoxFuture<'_, Result<TableDetails>> {
        Box::pin(async move {
            let columns = self.columns(&database, &table).await?;
            let index_rows = sqlx::query(queries::INDEXES)
                .bind(&database)
                .bind(&table)
                .fetch_all(&self.pool)
                .await?;
            let foreign_key_rows = sqlx::query(queries::FOREIGN_KEYS)
                .bind(&database)
                .bind(&table)
                .fetch_all(&self.pool)
                .await?;
            let estimated_rows: Option<i64> = sqlx::query_scalar(queries::ESTIMATED_ROWS)
                .bind(&database)
                .bind(&table)
                .fetch_optional(&self.pool)
                .await?
                .flatten();

            let indexes = index_rows
                .iter()
                .map(|row| {
                    let name: String = row.try_get(0)?;
                    let non_unique: i64 = row.try_get(1)?;
                    Ok(IndexInfo {
                        is_primary: name == "PRIMARY",
                        name,
                        columns: row.try_get(2)?,
                        is_unique: non_unique == 0,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let foreign_keys = foreign_key_rows
                .iter()
                .map(|row| {
                    let referenced_schema: String = row.try_get(2)?;
                    let referenced_table: String = row.try_get(3)?;
                    Ok(ForeignKeyInfo {
                        name: row.try_get(0)?,
                        columns: row.try_get(1)?,
                        referenced_table: if referenced_schema == database {
                            referenced_table
                        } else {
                            format!("{referenced_schema}.{referenced_table}")
                        },
                        referenced_columns: row.try_get(4)?,
                    })
                })
                .collect::<Result<Vec<_>>>()?;

            Ok(TableDetails {
                columns,
                indexes,
                foreign_keys,
                estimated_rows,
            })
        })
    }

    fn fetch_rows(
        &self,
        database: String,
        _schema: String,
        table: String,
        request: PageRequest,
    ) -> BoxFuture<'_, Result<RowPage>> {
        Box::pin(async move {
            let columns = self.columns(&database, &table).await?;
            let select_list = columns
                .iter()
                .map(|column| format!("LEFT(CAST({} AS CHAR), {MAX_CELL_CHARS})", quote_identifier(&column.name)))
                .collect::<Vec<_>>()
                .join(", ");
            let order = order_columns(&columns, request.sort.as_ref())
                .into_iter()
                .map(|(name, direction)| format!("{} {}", quote_identifier(&name), direction.sql()))
                .collect::<Vec<_>>();
            let order_clause = if order.is_empty() { String::new() } else { format!(" ORDER BY {}", order.join(", ")) };
            let filter = where_clause(&columns, &request.filters, request.search.as_deref(), &MySqlDialect, 1);
            let sql = format!(
                "SELECT {select_list} FROM {}.{}{}{order_clause} LIMIT ? OFFSET ?",
                quote_identifier(&database),
                quote_identifier(&table),
                filter.sql
            );
            let mut query = sqlx::query(&sql);
            for parameter in filter.parameters {
                query = query.bind(parameter);
            }
            let fetched = query
                .bind(u64::from(request.limit) + 1)
                .bind(request.offset)
                .fetch_all(&self.pool)
                .await?;
            let has_more = fetched.len() > request.limit as usize;
            let rows = fetched
                .iter()
                .take(request.limit as usize)
                .map(|row| (0..columns.len()).map(|index| cell_text(row, index)).collect::<Result<Vec<_>>>())
                .collect::<Result<Vec<_>>>()?;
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
        _schema: String,
        table: String,
        filters: Vec<Filter>,
        search: Option<String>,
    ) -> BoxFuture<'_, Result<i64>> {
        Box::pin(async move {
            let columns = self.columns(&database, &table).await?;
            let filter = where_clause(&columns, &filters, search.as_deref(), &MySqlDialect, 1);
            let sql = format!(
                "SELECT COUNT(*) FROM {}.{}{}",
                quote_identifier(&database),
                quote_identifier(&table),
                filter.sql
            );
            let mut query = sqlx::query_scalar(&sql);
            for parameter in filter.parameters {
                query = query.bind(parameter);
            }
            Ok(query.fetch_one(&self.pool).await?)
        })
    }

    fn execute(&self, request: ExecuteRequest, handle: ExecutionHandle) -> BoxFuture<'_, Result<Vec<StatementResult>>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await?;
            let id: u64 = sqlx::query_scalar("SELECT CONNECTION_ID()").fetch_one(&mut *connection).await?;
            handle.set_backend_id(i64::try_from(id).unwrap_or(-1));
            if let Some(database) = request.database.as_deref().filter(|database| !database.is_empty()) {
                connection.execute(format!("USE {}", quote_identifier(database)).as_str()).await?;
            }
            let mut results = Vec::new();
            for (index, statement) in request.statements.iter().enumerate() {
                let started = std::time::Instant::now();
                let outcome = run_mysql_statement(&mut connection, statement, request.row_limit).await;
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

    fn cancel(&self, _database: Option<String>, backend_id: i64) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let id = u64::try_from(backend_id)?;
            self.pool.execute(format!("KILL QUERY {id}").as_str()).await?;
            Ok(())
        })
    }

    fn close(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move { self.pool.close().await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local_config() -> Option<ConnectionConfig> {
        let host = std::env::var("STRATA_TEST_MYSQL_HOST").ok()?;
        let mut config = ConnectionConfig::new("test".into(), DriverKind::MySql);
        config.host = host;
        config.ssl_mode = SslMode::Disable;
        Some(config)
    }

    #[tokio::test]
    async fn introspects_a_live_server() {
        let Some(config) = local_config() else {
            return;
        };
        let password = std::env::var("STRATA_TEST_MYSQL_PASSWORD").ok();
        let session = connect(&config, password).await.unwrap();
        let info = session.server_info().await.unwrap();
        assert!(info.version.starts_with("MySQL"));
        let databases = session.list_databases().await.unwrap();
        assert!(databases.iter().any(|name| name == "mysql"));
        let objects = session.list_objects("mysql".into(), "mysql".into()).await.unwrap();
        let user_table = objects.iter().find(|object| object.name == "user").unwrap();
        assert_eq!(user_table.kind, ObjectKind::Table);
        let details = session
            .table_details("mysql".into(), "mysql".into(), "user".into())
            .await
            .unwrap();
        assert!(details.columns.iter().any(|column| column.name == "User" && column.is_primary_key));
        assert!(details.indexes.iter().any(|index| index.is_primary));
        let request = PageRequest {
            limit: 2,
            offset: 0,
            sort: None,
            filters: vec![Filter {
                column: "User".into(),
                operator: db_core::FilterOperator::StartsWith,
                value: "root".into(),
            }],
            search: Some("localhost".into()),
        };
        let page = session
            .fetch_rows("mysql".into(), "mysql".into(), "user".into(), request)
            .await
            .unwrap();
        assert_eq!(page.columns.len(), details.columns.len());
        assert!(!page.rows.is_empty());
        assert!(page.rows.iter().all(|row| row[1].as_deref().is_some_and(|user| user.starts_with("root"))));
        let filters = vec![Filter {
            column: "User".into(),
            operator: db_core::FilterOperator::Equals,
            value: "root".into(),
        }];
        let count = session
            .count_rows("mysql".into(), "mysql".into(), "user".into(), filters, Some("root".into()))
            .await
            .unwrap();
        assert!(count >= 1);

        let request = ExecuteRequest {
            database: Some("mysql".into()),
            statements: vec![
                "SELECT User, Host FROM user ORDER BY User".into(),
                "SELECT 1 AS one, NULL AS nothing".into(),
                "SELECT * FORM user".into(),
            ],
            row_limit: 100,
        };
        let results = session.execute(request, ExecutionHandle::default()).await.unwrap();
        assert_eq!(results.len(), 3);
        match &results[1].outcome {
            Ok(StatementOutcome::Rows { columns, rows, .. }) => {
                assert_eq!(columns, &vec!["one".to_string(), "nothing".into()]);
                assert_eq!(rows[0][0].as_deref(), Some("1"));
                assert_eq!(rows[0][1], None);
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(results[2].outcome.as_ref().unwrap_err().line, Some(1));
        session.close().await;
    }
}
