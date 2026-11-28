mod queries;

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use db_core::{
    BoxFuture, ColumnInfo, ConnectionConfig, DatabaseSession, DbObject, DriverKind, ForeignKeyInfo, IndexInfo,
    ExecuteRequest, ExecutionHandle, Filter, MAX_CELL_CHARS, Mutation, ObjectKind, PageRequest, QueryError, RowPage,
    ServerActivity, ServerInfo, SqlDialect, SslMode, StatementOutcome, StatementResult, TableDetails, TransactionSession, TriggerInfo,
    line_from_mysql_message, order_columns, where_clause,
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
        SslMode::VerifyCa => MySqlSslMode::VerifyCa,
        SslMode::VerifyFull => MySqlSslMode::VerifyIdentity,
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
    if let Some(path) = config.tls.ca_path.as_deref().filter(|path| !path.is_empty()) {
        options = options.ssl_ca(path);
    }
    if let Some(path) = config.tls.cert_path.as_deref().filter(|path| !path.is_empty()) {
        options = options.ssl_client_cert(path);
    }
    if let Some(path) = config.tls.key_path.as_deref().filter(|path| !path.is_empty()) {
        options = options.ssl_client_key(path);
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

async fn run_text(connection: &mut sqlx::mysql::MySqlConnection, statement: &str) -> Result<(), sqlx::Error> {
    Executor::execute(connection, statement).await.map(|_| ())
}

async fn run_mutation(connection: &mut sqlx::mysql::MySqlConnection, mutation: &Mutation) -> Result<()> {
    let mut query = sqlx::query(&mutation.sql);
    for parameter in &mutation.parameters {
        query = query.bind(parameter.clone());
    }
    let affected = query
        .execute(&mut *connection)
        .await
        .map_err(|error| anyhow::anyhow!("{}\n{}", mysql_error(error).message, mutation.preview))?
        .rows_affected();
    if mutation.expect_one_row && affected != 1 {
        anyhow::bail!(
            "Expected to change 1 row but changed {affected}. The row may have been edited or deleted by someone else, or the new value equals the old one.\n{}",
            mutation.preview
        );
    }
    Ok(())
}

pub struct MySqlTransaction {
    connection: tokio::sync::Mutex<Option<sqlx::pool::PoolConnection<sqlx::MySql>>>,
}

impl MySqlTransaction {
    async fn finish(&self, statement: &str) -> Result<()> {
        let mut guard = self.connection.lock().await;
        let mut connection = guard.take().context("transaction already finished")?;
        run_text(&mut connection, statement).await?;
        Ok(())
    }
}

impl Drop for MySqlTransaction {
    fn drop(&mut self) {
        if let Some(mut connection) = self.connection.get_mut().take() {
            connection.close_on_drop();
        }
    }
}

impl TransactionSession for MySqlTransaction {
    fn execute(&self, statements: Vec<String>, row_limit: u32, handle: ExecutionHandle) -> BoxFuture<'_, Result<Vec<StatementResult>>> {
        Box::pin(async move {
            let mut guard = self.connection.lock().await;
            let connection = guard.as_mut().context("transaction already finished")?;
            let id: u64 = sqlx::query_scalar("SELECT CONNECTION_ID()").fetch_one(&mut **connection).await?;
            handle.set_backend_id(i64::try_from(id).unwrap_or(-1));
            let mut results = Vec::new();
            for (index, statement) in statements.iter().enumerate() {
                let started = std::time::Instant::now();
                let outcome = run_mysql_statement(connection, statement, row_limit).await;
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

    fn commit(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { self.finish("COMMIT").await })
    }

    fn rollback(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { self.finish("ROLLBACK").await })
    }
}

fn text_page(rows: &[sqlx::mysql::MySqlRow]) -> Result<RowPage> {
    use sqlx::Column;
    let columns: Vec<String> = rows
        .first()
        .map(|row| row.columns().iter().map(|column| column.name().to_string()).collect())
        .unwrap_or_default();
    let rows = rows
        .iter()
        .map(|row| (0..columns.len()).map(|index| row.try_get::<Option<String>, _>(index)).collect::<Result<Vec<_>, _>>())
        .collect::<Result<Vec<_>, _>>()?;
    Ok(RowPage { columns, rows, has_more: false })
}

fn mysql_account(role: &str) -> String {
    let (user, host) = role.rsplit_once('@').unwrap_or((role, "%"));
    format!("'{}'@'{}'", user.replace('\'', "''"), host.replace('\'', "''"))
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
                        referenced_schema: Some(referenced_schema),
                        referenced_table,
                        referenced_columns: row.try_get(4)?,
                    })
                })
                .collect::<Result<Vec<_>>>()?;

            let triggers = sqlx::query(queries::TRIGGERS)
                .bind(&database)
                .bind(&table)
                .fetch_all(&self.pool)
                .await?
                .iter()
                .map(|row| {
                    Ok(TriggerInfo {
                        name: row.try_get(0)?,
                        definition: row.try_get(1)?,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(TableDetails {
                columns,
                indexes,
                foreign_keys,
                triggers,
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

    fn apply_mutations(&self, database: String, mutations: Vec<Mutation>) -> BoxFuture<'_, Result<u64>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await?;
            run_text(&mut connection, &format!("USE {}", quote_identifier(&database))).await?;
            run_text(&mut connection, "START TRANSACTION").await?;
            for mutation in &mutations {
                if let Err(error) = run_mutation(&mut connection, mutation).await {
                    run_text(&mut connection, "ROLLBACK").await.ok();
                    return Err(error);
                }
            }
            run_text(&mut connection, "COMMIT").await?;
            Ok(mutations.len() as u64)
        })
    }

    fn run_ddl(&self, database: String, statements: Vec<String>) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await?;
            if !database.is_empty() {
                run_text(&mut connection, &format!("USE {}", quote_identifier(&database))).await?;
            }
            for statement in &statements {
                run_text(&mut connection, statement)
                    .await
                    .map_err(|error| anyhow::anyhow!("{}\n{statement}", mysql_error(error).message))?;
            }
            Ok(())
        })
    }

    fn table_ddl(&self, database: String, _schema: String, table: String) -> BoxFuture<'_, Result<String>> {
        Box::pin(async move {
            let sql = format!("SHOW CREATE TABLE {}.{}", quote_identifier(&database), quote_identifier(&table));
            let row = Executor::fetch_one(&self.pool, sql.as_str()).await?;
            Ok(format!("{};", cell_text(&row, 1)?.unwrap_or_default()))
        })
    }

    fn open_transaction(&self, database: Option<String>) -> BoxFuture<'_, Result<Arc<dyn TransactionSession>>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await?;
            if let Some(database) = database.filter(|database| !database.is_empty()) {
                run_text(&mut connection, &format!("USE {}", quote_identifier(&database))).await?;
            }
            run_text(&mut connection, "START TRANSACTION").await?;
            Ok(Arc::new(MySqlTransaction {
                connection: tokio::sync::Mutex::new(Some(connection)),
            }) as Arc<dyn TransactionSession>)
        })
    }

    fn query_read_only(&self, database: Option<String>, sql: String, row_limit: u32) -> BoxFuture<'_, Result<StatementResult>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await?;
            run_text(&mut connection, "SET SESSION MAX_EXECUTION_TIME = 15000").await?;
            if let Some(database) = database.filter(|database| !database.is_empty()) {
                run_text(&mut connection, &format!("USE {}", quote_identifier(&database))).await?;
            }
            run_text(&mut connection, "START TRANSACTION READ ONLY").await?;
            let started = std::time::Instant::now();
            let outcome = run_mysql_statement(&mut connection, &sql, row_limit).await;
            let elapsed = started.elapsed();
            let cleaned = run_text(&mut connection, "ROLLBACK").await.is_ok()
                && run_text(&mut connection, "SET SESSION MAX_EXECUTION_TIME = 0").await.is_ok();
            if !cleaned {
                connection.close_on_drop();
            }
            Ok(StatementResult { index: 0, sql, outcome, elapsed })
        })
    }

    fn dry_run(&self, database: Option<String>, sql: String) -> BoxFuture<'_, Result<u64>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await?;
            if let Some(database) = database.filter(|database| !database.is_empty()) {
                run_text(&mut connection, &format!("USE {}", quote_identifier(&database))).await?;
            }
            run_text(&mut connection, "START TRANSACTION").await?;
            let outcome = run_mysql_statement(&mut connection, &sql, 1).await;
            let count = match outcome {
                Ok(StatementOutcome::Affected { rows }) => Ok(rows),
                Ok(StatementOutcome::Rows { rows, .. }) => Ok(rows.len() as u64),
                Err(error) => Err(anyhow::anyhow!(error.message)),
            };
            if run_text(&mut connection, "ROLLBACK").await.is_err() {
                connection.close_on_drop();
            }
            count
        })
    }

    fn server_activity(&self) -> BoxFuture<'_, Result<ServerActivity>> {
        Box::pin(async move {
            let sessions = text_page(&sqlx::query(queries::ACTIVITY).fetch_all(&self.pool).await?)?;
            let locks = match sqlx::query(queries::LOCK_WAITS).fetch_all(&self.pool).await {
                Ok(rows) => text_page(&rows).ok(),
                Err(_) => None,
            };
            Ok(ServerActivity { sessions, locks })
        })
    }

    fn terminate(&self, session_id: i64, query_only: bool) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let id = u64::try_from(session_id)?;
            let statement = if query_only { format!("KILL QUERY {id}") } else { format!("KILL {id}") };
            self.pool.execute(statement.as_str()).await?;
            Ok(())
        })
    }

    fn list_roles(&self) -> BoxFuture<'_, Result<RowPage>> {
        Box::pin(async move { text_page(&sqlx::query(queries::USERS).fetch_all(&self.pool).await?) })
    }

    fn role_grants(&self, role: String) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async move {
            let statement = format!("SHOW GRANTS FOR {}", mysql_account(&role));
            let rows = Executor::fetch_all(&self.pool, statement.as_str()).await?;
            rows.iter().map(|row| Ok(cell_text(row, 0)?.unwrap_or_default())).collect()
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

    async fn editing_round_trip(session: &dyn DatabaseSession) {
        use db_core::{CellValue, ColumnDefinition, RowChange, SchemaChange, TableRef, build_mutation, schema_change_sql};
        let setup = vec![
            "DROP DATABASE IF EXISTS strata_test".to_string(),
            "CREATE DATABASE strata_test".into(),
            "CREATE TABLE strata_test.items (id int AUTO_INCREMENT PRIMARY KEY, name varchar(40) NOT NULL, qty int DEFAULT 0)".into(),
            "CREATE TABLE strata_test.tags (id int PRIMARY KEY, item_id int, FOREIGN KEY (item_id) REFERENCES strata_test.items(id))".into(),
        ];
        session.run_ddl(String::new(), setup).await.unwrap();
        let database = "strata_test".to_string();
        let columns = session.list_columns(database.clone(), database.clone(), "items".into()).await.unwrap();
        let table = TableRef { qualifier: Some("strata_test"), table: "items" };
        let dialect = MySqlDialect;
        let insert = |name: &str| RowChange::Insert {
            values: vec![
                ("id".into(), CellValue::Default),
                ("name".into(), CellValue::Text(name.into())),
                ("qty".into(), CellValue::Text("3".into())),
            ],
        };
        let batch = vec![
            build_mutation(&insert("apple"), &table, &columns, &dialect),
            build_mutation(&insert("pear"), &table, &columns, &dialect),
            build_mutation(
                &RowChange::Update { key: vec![("id".into(), Some("1".into()))], values: vec![("qty".into(), Some("9".into()))] },
                &table,
                &columns,
                &dialect,
            ),
            build_mutation(&RowChange::Delete { key: vec![("id".into(), Some("2".into()))] }, &table, &columns, &dialect),
        ];
        assert_eq!(session.apply_mutations(database.clone(), batch).await.unwrap(), 4);
        let failing = vec![
            build_mutation(&insert("plum"), &table, &columns, &dialect),
            build_mutation(&RowChange::Delete { key: vec![("id".into(), Some("999".into()))] }, &table, &columns, &dialect),
        ];
        assert!(session.apply_mutations(database.clone(), failing).await.is_err());
        assert_eq!(session.count_rows(database.clone(), database.clone(), "items".into(), vec![], None).await.unwrap(), 1);

        let add = SchemaChange::AddColumn {
            column: ColumnDefinition { name: "note".into(), data_type: "varchar(20)".into(), nullable: true, default: None },
        };
        session.run_ddl(database.clone(), schema_change_sql(&add, &table, DriverKind::MySql)).await.unwrap();
        let ddl = session.table_ddl(database.clone(), database.clone(), "items".into()).await.unwrap();
        assert!(ddl.starts_with("CREATE TABLE `items`"), "{ddl}");
        assert!(ddl.contains("`note` varchar(20)"), "{ddl}");
        let details = session.table_details(database.clone(), database.clone(), "tags".into()).await.unwrap();
        assert_eq!(details.foreign_keys[0].referenced_table, "items");
        assert_eq!(details.foreign_keys[0].column_list(), vec!["item_id".to_string()]);

        let transaction = session.open_transaction(Some(database.clone())).await.unwrap();
        transaction.execute(vec!["INSERT INTO items (name) VALUES ('ghost')".into()], 10, ExecutionHandle::default()).await.unwrap();
        transaction.rollback().await.unwrap();
        assert_eq!(session.count_rows(database.clone(), database.clone(), "items".into(), vec![], None).await.unwrap(), 1);
        let read = session.query_read_only(Some(database.clone()), "SELECT name FROM items".into(), 10).await.unwrap();
        assert!(matches!(read.outcome, Ok(StatementOutcome::Rows { .. })));
        let write = session
            .query_read_only(Some(database.clone()), "INSERT INTO items (name) VALUES ('nope')".into(), 10)
            .await
            .unwrap();
        assert!(write.outcome.unwrap_err().message.to_lowercase().contains("read only"));
        assert_eq!(session.count_rows(database.clone(), database.clone(), "items".into(), vec![], None).await.unwrap(), 1);
        let would = session.dry_run(Some(database.clone()), "DELETE FROM items".into()).await.unwrap();
        assert_eq!(would, 1);
        assert_eq!(session.count_rows(database.clone(), database.clone(), "items".into(), vec![], None).await.unwrap(), 1);
        session.run_ddl(String::new(), vec!["DROP DATABASE strata_test".into()]).await.unwrap();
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
        editing_round_trip(session.as_ref()).await;
        let activity = session.server_activity().await.unwrap();
        assert!(activity.sessions.columns.contains(&"id".to_string()));
        let roles = session.list_roles().await.unwrap();
        assert!(roles.rows.iter().any(|row| row[0].as_deref() == Some("root")));
        let grants = session.role_grants("root@localhost".into()).await.unwrap();
        assert!(grants.iter().any(|grant| grant.starts_with("GRANT")), "{grants:?}");
        assert_eq!(mysql_account("o'neil@%"), "'o''neil'@'%'");
        session.close().await;
    }
}
