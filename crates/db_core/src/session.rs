use std::future::Future;
use std::pin::Pin;

use anyhow::Result;

use std::sync::Arc;

use crate::{
    ColumnInfo, DbObject, DriverKind, ExecuteRequest, ExecutionHandle, Mutation, PageRequest, RowPage, ServerActivity,
    ServerInfo, StatementResult, TableDetails,
};

pub trait TransactionSession: Send + Sync {
    fn execute(&self, statements: Vec<String>, row_limit: u32, handle: ExecutionHandle) -> BoxFuture<'_, Result<Vec<StatementResult>>>;

    fn commit(&self) -> BoxFuture<'_, Result<()>>;

    fn rollback(&self) -> BoxFuture<'_, Result<()>>;
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait DatabaseSession: Send + Sync {
    fn driver(&self) -> DriverKind;

    fn server_info(&self) -> BoxFuture<'_, Result<ServerInfo>>;

    fn list_databases(&self) -> BoxFuture<'_, Result<Vec<String>>>;

    fn list_schemas(&self, database: String) -> BoxFuture<'_, Result<Vec<String>>>;

    fn list_objects(&self, database: String, schema: String) -> BoxFuture<'_, Result<Vec<DbObject>>>;

    fn list_columns(&self, database: String, schema: String, table: String) -> BoxFuture<'_, Result<Vec<ColumnInfo>>>;

    fn table_details(&self, database: String, schema: String, table: String) -> BoxFuture<'_, Result<TableDetails>>;

    fn fetch_rows(
        &self,
        database: String,
        schema: String,
        table: String,
        request: PageRequest,
    ) -> BoxFuture<'_, Result<RowPage>>;

    fn count_rows(
        &self,
        database: String,
        schema: String,
        table: String,
        filters: Vec<crate::Filter>,
        search: Option<String>,
    ) -> BoxFuture<'_, Result<i64>>;

    fn execute(&self, request: ExecuteRequest, handle: ExecutionHandle) -> BoxFuture<'_, Result<Vec<StatementResult>>>;

    fn cancel(&self, database: Option<String>, backend_id: i64) -> BoxFuture<'_, Result<()>>;

    fn apply_mutations(&self, database: String, mutations: Vec<Mutation>) -> BoxFuture<'_, Result<u64>>;

    fn run_ddl(&self, database: String, statements: Vec<String>) -> BoxFuture<'_, Result<()>>;

    fn table_ddl(&self, database: String, schema: String, table: String) -> BoxFuture<'_, Result<String>>;

    fn open_transaction(&self, database: Option<String>) -> BoxFuture<'_, Result<Arc<dyn TransactionSession>>>;

    fn query_read_only(&self, database: Option<String>, sql: String, row_limit: u32) -> BoxFuture<'_, Result<StatementResult>>;

    fn dry_run(&self, database: Option<String>, sql: String) -> BoxFuture<'_, Result<u64>>;

    fn server_activity(&self) -> BoxFuture<'_, Result<ServerActivity>>;

    fn terminate(&self, session_id: i64, query_only: bool) -> BoxFuture<'_, Result<()>>;

    fn list_roles(&self) -> BoxFuture<'_, Result<RowPage>>;

    fn role_grants(&self, role: String) -> BoxFuture<'_, Result<Vec<String>>>;

    fn close(&self) -> BoxFuture<'_, ()>;
}
