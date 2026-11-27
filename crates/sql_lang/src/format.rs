use crate::lexer::{TokenKind, tokenize};

const CLAUSE_STARTS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "GROUP", "ORDER", "HAVING", "LIMIT", "OFFSET", "UNION", "INTERSECT", "EXCEPT", "VALUES",
    "SET", "RETURNING", "WINDOW", "UPDATE", "DELETE", "INSERT",
];
const JOIN_WORDS: &[&str] = &["JOIN", "LEFT", "RIGHT", "INNER", "OUTER", "FULL", "CROSS", "NATURAL"];
const CONDITION_WORDS: &[&str] = &["AND", "OR"];

pub fn format_sql(text: &str) -> String {
    let mut output = String::new();
    let mut depth: usize = 0;
    let mut previous_word = String::new();
    let mut pending_space = false;
    let push_newline = |output: &mut String, depth: usize| {
        while output.ends_with(' ') {
            output.pop();
        }
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(&"  ".repeat(depth));
    };

    for token in tokenize(text) {
        let raw = &text[token.range.clone()];
        match token.kind {
            TokenKind::Whitespace => {
                pending_space = true;
                continue;
            }
            TokenKind::Semicolon => {
                output.push(';');
                output.push_str("\n\n");
                depth = 0;
                previous_word.clear();
                pending_space = false;
                continue;
            }
            TokenKind::Keyword => {
                let upper = raw.to_ascii_uppercase();
                let after_join_word = JOIN_WORDS.contains(&previous_word.as_str());
                let after_group_word = matches!(previous_word.as_str(), "GROUP" | "ORDER" | "UNION" | "DELETE" | "INSERT");
                let starts_line = (CLAUSE_STARTS.contains(&upper.as_str()) && !after_group_word && !(upper == "SET" && previous_word == "UPDATE"))
                    || (JOIN_WORDS.contains(&upper.as_str()) && !after_join_word);
                if starts_line {
                    push_newline(&mut output, depth);
                } else if CONDITION_WORDS.contains(&upper.as_str()) && depth == 0 {
                    push_newline(&mut output, depth + 1);
                } else if pending_space && !output.is_empty() && !output.ends_with(['(', '\n', ' ']) {
                    output.push(' ');
                }
                output.push_str(&upper);
                previous_word = upper;
            }
            TokenKind::Punctuation if raw == "(" => {
                if pending_space && !output.ends_with(['(', '\n', ' ']) && !output.is_empty() {
                    output.push(' ');
                }
                output.push('(');
                depth += 1;
                previous_word.clear();
            }
            TokenKind::Punctuation if raw == ")" => {
                output.push(')');
                depth = depth.saturating_sub(1);
                previous_word.clear();
            }
            TokenKind::Punctuation if raw == "," => {
                output.push(',');
                if depth == 0 && matches!(previous_word.as_str(), "SELECT" | "BY" | "SET" | "," | "") {
                    push_newline(&mut output, 1);
                    previous_word = ",".into();
                    pending_space = false;
                    continue;
                }
                output.push(' ');
                pending_space = false;
                continue;
            }
            TokenKind::Punctuation if raw == "." => {
                output.push('.');
                pending_space = false;
                continue;
            }
            _ => {
                if pending_space && !output.is_empty() && !output.ends_with(['(', '\n', ' ', '.']) {
                    output.push(' ');
                }
                if previous_word == "SELECT" && output.ends_with("SELECT ") {
                    output.truncate(output.len() - 1);
                    push_newline(&mut output, 1);
                }
                output.push_str(raw);
                if token.kind == TokenKind::Comment && raw.starts_with("--") {
                    output.push('\n');
                    output.push_str(&"  ".repeat(depth));
                }
            }
        }
        pending_space = false;
    }
    output.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_clauses_and_uppercases_keywords() {
        let formatted = format_sql("select id, name from users u left join orders o on o.uid = u.id where u.active = true and o.total > 5 order by name limit 10");
        assert_eq!(
            formatted,
            "SELECT\n  id,\n  name\nFROM users u\nLEFT JOIN orders o ON o.uid = u.id\nWHERE u.active = TRUE\n  AND o.total > 5\nORDER BY name\nLIMIT 10"
        );
    }

    #[test]
    fn keeps_strings_and_separates_statements() {
        let formatted = format_sql("select 'from where' as s; update t set a = 1");
        assert_eq!(formatted, "SELECT\n  'from where' AS s;\n\nUPDATE t SET a = 1");
    }
}
