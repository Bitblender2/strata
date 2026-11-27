use std::ops::Range;

use crate::lexer::{TokenKind, tokenize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatementKind {
    Read,
    Write,
    Schema,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    pub range: Range<usize>,
    pub kind: StatementKind,
}

fn classify(first_word: &str) -> StatementKind {
    match first_word.to_ascii_uppercase().as_str() {
        "SELECT" | "WITH" | "SHOW" | "EXPLAIN" | "DESCRIBE" | "DESC" | "VALUES" | "TABLE" => StatementKind::Read,
        "INSERT" | "UPDATE" | "DELETE" | "MERGE" | "REPLACE" | "COPY" | "TRUNCATE" | "CALL" => StatementKind::Write,
        "CREATE" | "ALTER" | "DROP" | "RENAME" | "GRANT" | "REVOKE" | "COMMENT" => StatementKind::Schema,
        _ => StatementKind::Other,
    }
}

pub fn split_statements(text: &str) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut start: Option<usize> = None;
    let mut end = 0;
    let mut first_word: Option<&str> = None;
    let mut flush = |start: &mut Option<usize>, end: usize, first_word: &mut Option<&str>| {
        if let Some(begin) = start.take() {
            statements.push(Statement {
                range: begin..end,
                kind: first_word.map(classify).unwrap_or(StatementKind::Other),
            });
        }
        *first_word = None;
    };
    for token in tokenize(text) {
        match token.kind {
            TokenKind::Whitespace | TokenKind::Comment => {}
            TokenKind::Semicolon => {
                flush(&mut start, end, &mut first_word);
            }
            _ => {
                if start.is_none() {
                    start = Some(token.range.start);
                    first_word = Some(&text[token.range.clone()]);
                }
                end = token.range.end;
            }
        }
    }
    flush(&mut start, end, &mut first_word);
    statements
}

pub fn statement_at(text: &str, offset: usize) -> Option<Statement> {
    let statements = split_statements(text);
    statements
        .iter()
        .find(|statement| statement.range.start <= offset && offset <= statement.range.end)
        .or_else(|| statements.iter().rev().find(|statement| statement.range.end <= offset))
        .or_else(|| statements.first())
        .cloned()
}

fn unquote(identifier: &str) -> String {
    let trimmed = identifier.trim_matches(|character| character == '"' || character == '`');
    if trimmed.len() + 2 == identifier.len() { trimmed.to_string() } else { identifier.to_string() }
}

pub fn referenced_tables(text: &str) -> Vec<(Option<String>, String, Option<String>)> {
    let tokens: Vec<_> = tokenize(text)
        .into_iter()
        .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Comment))
        .collect();
    let word = |index: usize| tokens.get(index).map(|token| &text[token.range.clone()]);
    let is_name = |index: usize| {
        tokens
            .get(index)
            .is_some_and(|token| matches!(token.kind, TokenKind::Identifier | TokenKind::QuotedIdentifier))
    };
    let mut tables = Vec::new();
    for index in 0..tokens.len() {
        let Some(keyword) = word(index) else { continue };
        if !matches!(keyword.to_ascii_uppercase().as_str(), "FROM" | "JOIN" | "UPDATE" | "INTO") || !is_name(index + 1) {
            continue;
        }
        let (schema, table, next) = if word(index + 2) == Some(".") && is_name(index + 3) {
            (word(index + 1).map(unquote), unquote(word(index + 3).unwrap_or_default()), index + 4)
        } else {
            (None, unquote(word(index + 1).unwrap_or_default()), index + 2)
        };
        let alias_index = if word(next).is_some_and(|word| word.eq_ignore_ascii_case("AS")) { next + 1 } else { next };
        let alias = is_name(alias_index).then(|| unquote(word(alias_index).unwrap_or_default()));
        tables.push((schema, table, alias));
    }
    tables
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_on_semicolons_outside_strings_and_comments() {
        let text = "SELECT ';' AS a; -- x;\nUPDATE t SET b = 1;\n\n  DROP TABLE x";
        let statements = split_statements(text);
        let parts: Vec<(&str, StatementKind)> =
            statements.iter().map(|statement| (&text[statement.range.clone()], statement.kind)).collect();
        assert_eq!(
            parts,
            vec![
                ("SELECT ';' AS a", StatementKind::Read),
                ("UPDATE t SET b = 1", StatementKind::Write),
                ("DROP TABLE x", StatementKind::Schema),
            ]
        );
    }

    #[test]
    fn finds_the_statement_under_the_cursor() {
        let text = "SELECT 1;\nSELECT 2;\n\nSELECT 3";
        assert_eq!(&text[statement_at(text, 3).unwrap().range], "SELECT 1");
        assert_eq!(&text[statement_at(text, 9).unwrap().range], "SELECT 1");
        assert_eq!(&text[statement_at(text, 14).unwrap().range], "SELECT 2");
        assert_eq!(&text[statement_at(text, 19).unwrap().range], "SELECT 2");
        assert_eq!(&text[statement_at(text, 21).unwrap().range], "SELECT 3");
        assert_eq!(&text[statement_at(text, text.len()).unwrap().range], "SELECT 3");
        assert!(statement_at("  -- nothing", 2).is_none());
    }

    #[test]
    fn extracts_tables_with_schemas_and_aliases() {
        let tables = referenced_tables("SELECT * FROM public.\"Users\" u JOIN orders AS o ON o.uid = u.id");
        assert_eq!(
            tables,
            vec![
                (Some("public".into()), "Users".into(), Some("u".into())),
                (None, "orders".into(), Some("o".into())),
            ]
        );
    }
}
