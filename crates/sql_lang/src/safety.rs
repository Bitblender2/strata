use crate::lexer::{TokenKind, tokenize};
use crate::statements::{StatementKind, split_statements};

const WRITE_WORDS: &[&str] = &[
    "INSERT", "UPDATE", "DELETE", "MERGE", "UPSERT", "REPLACE", "CREATE", "DROP", "ALTER", "TRUNCATE", "RENAME", "GRANT",
    "REVOKE", "COPY", "CALL", "DO", "EXECUTE", "PREPARE", "LOCK", "UNLOCK", "VACUUM", "ANALYZE", "REINDEX", "CLUSTER",
    "REFRESH", "COMMENT", "SET", "RESET", "LOAD", "HANDLER", "KILL", "SHUTDOWN", "ATTACH", "DETACH", "PRAGMA", "BEGIN",
    "COMMIT", "ROLLBACK", "SAVEPOINT", "RELEASE", "INTO", "OUTFILE", "DUMPFILE", "NOTIFY", "LISTEN",
];

const DANGEROUS_FUNCTIONS: &[&str] = &[
    "pg_terminate_backend",
    "pg_cancel_backend",
    "pg_reload_conf",
    "pg_rotate_logfile",
    "pg_promote",
    "pg_read_file",
    "pg_read_binary_file",
    "pg_ls_dir",
    "pg_stat_file",
    "pg_sleep",
    "set_config",
    "dblink",
    "dblink_exec",
    "lo_import",
    "lo_export",
    "lo_unlink",
    "nextval",
    "setval",
    "txid_current",
    "pg_advisory_lock",
    "pg_advisory_xact_lock",
    "pg_create_restore_point",
    "pg_switch_wal",
    "load_file",
    "sleep",
    "benchmark",
    "get_lock",
    "release_lock",
    "sys_exec",
    "sys_eval",
    "load_extension",
    "writefile",
];

pub fn read_only_violation(sql: &str) -> Option<String> {
    let statements = split_statements(sql);
    match statements.as_slice() {
        [] => return Some("The query is empty.".into()),
        [single] if single.kind != StatementKind::Read => {
            return Some("Only read-only queries (SELECT, WITH, SHOW, EXPLAIN, DESCRIBE) can run automatically.".into());
        }
        [_] => {}
        _ => return Some("Run one statement at a time.".into()),
    }
    let tokens = tokenize(sql);
    for (index, token) in tokens.iter().enumerate() {
        if !matches!(token.kind, TokenKind::Keyword | TokenKind::Identifier) {
            continue;
        }
        let word = &sql[token.range.clone()];
        let upper = word.to_ascii_uppercase();
        if WRITE_WORDS.contains(&upper.as_str()) {
            let is_explain_analyze = upper == "ANALYZE"
                && tokens[..index]
                    .iter()
                    .rev()
                    .find(|previous| previous.kind != TokenKind::Whitespace && previous.kind != TokenKind::Punctuation)
                    .is_some_and(|previous| sql[previous.range.clone()].eq_ignore_ascii_case("EXPLAIN"));
            if !is_explain_analyze {
                return Some(format!("“{word}” isn't allowed in automatic read-only queries."));
            }
            return Some("EXPLAIN ANALYZE runs the query; use plain EXPLAIN instead.".into());
        }
        let lower = word.to_ascii_lowercase();
        let called = tokens[index + 1..]
            .iter()
            .find(|next| next.kind != TokenKind::Whitespace)
            .is_some_and(|next| &sql[next.range.clone()] == "(");
        if called && DANGEROUS_FUNCTIONS.contains(&lower.as_str()) {
            return Some(format!("The function {word}() isn't allowed in automatic queries."));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_plain_reads() {
        for sql in [
            "SELECT id, email FROM users WHERE active ORDER BY id LIMIT 10",
            "WITH recent AS (SELECT * FROM orders WHERE created_at > now() - interval '7 days') SELECT count(*) FROM recent",
            "SHOW TABLES",
            "EXPLAIN SELECT * FROM users",
            "select 'insert into x' as note;",
            "SELECT \"update\" FROM t",
        ] {
            assert_eq!(read_only_violation(sql), None, "{sql}");
        }
    }

    #[test]
    fn rejects_writes_hidden_in_reads() {
        for sql in [
            "DELETE FROM users",
            "WITH gone AS (DELETE FROM users RETURNING *) SELECT * FROM gone",
            "SELECT * INTO backup FROM users",
            "SELECT * FROM users; DROP TABLE users",
            "SELECT pg_terminate_backend(123)",
            "SELECT * FROM users INTO OUTFILE '/tmp/x'",
            "SELECT sleep (5)",
            "EXPLAIN ANALYZE DELETE FROM users",
            "SET search_path = x",
            "",
        ] {
            assert!(read_only_violation(sql).is_some(), "{sql}");
        }
    }
}
