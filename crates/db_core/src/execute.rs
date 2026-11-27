use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct ExecuteRequest {
    pub database: Option<String>,
    pub statements: Vec<String>,
    pub row_limit: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatementOutcome {
    Rows {
        columns: Vec<String>,
        rows: Vec<Vec<Option<String>>>,
        truncated: bool,
    },
    Affected {
        rows: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryError {
    pub message: String,
    pub line: Option<usize>,
}

impl QueryError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct StatementResult {
    pub index: usize,
    pub sql: String,
    pub outcome: Result<StatementOutcome, QueryError>,
    pub elapsed: Duration,
}

#[derive(Clone, Debug)]
pub struct ExecutionHandle {
    backend_id: Arc<AtomicI64>,
}

impl Default for ExecutionHandle {
    fn default() -> Self {
        Self {
            backend_id: Arc::new(AtomicI64::new(-1)),
        }
    }
}

impl ExecutionHandle {
    pub fn set_backend_id(&self, id: i64) {
        self.backend_id.store(id, Ordering::SeqCst);
    }

    pub fn backend_id(&self) -> Option<i64> {
        let id = self.backend_id.load(Ordering::SeqCst);
        (id >= 0).then_some(id)
    }
}

pub fn line_for_offset(statement: &str, char_offset: usize) -> usize {
    statement.chars().take(char_offset.saturating_sub(1)).filter(|character| *character == '\n').count() + 1
}

pub fn line_from_mysql_message(message: &str) -> Option<usize> {
    let index = message.rfind("at line ")?;
    message[index + "at line ".len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_positions_and_messages_to_lines() {
        assert_eq!(line_for_offset("SELECT\n  bad\nFROM t", 10), 2);
        assert_eq!(line_for_offset("SELECT 1", 1), 1);
        assert_eq!(
            line_from_mysql_message("You have an error in your SQL syntax; check the manual near 'FORM t' at line 3"),
            Some(3)
        );
        assert_eq!(line_from_mysql_message("Unknown column"), None);
    }

    #[test]
    fn handle_reports_backend_once_set() {
        let handle = ExecutionHandle::default();
        assert_eq!(handle.backend_id(), None);
        handle.clone().set_backend_id(42);
        assert_eq!(handle.backend_id(), Some(42));
    }
}
