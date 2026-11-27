use std::future::Future;
use std::pin::Pin;

use anyhow::Result;

use crate::{
    ColumnInfo, DbObject, DriverKind, ExecuteRequest, ExecutionHandle, PageRequest, RowPage, ServerInfo, StatementResult,
    TableDetails,
};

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

    fn close(&self) -> BoxFuture<'_, ()>;
}
