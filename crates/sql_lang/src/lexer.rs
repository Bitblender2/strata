use std::ops::Range;

use crate::keywords::is_keyword;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Keyword,
    Identifier,
    QuotedIdentifier,
    String,
    Number,
    Comment,
    Operator,
    Punctuation,
    Semicolon,
    Parameter,
    Whitespace,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub range: Range<usize>,
}

fn is_identifier_start(character: char) -> bool {
    character.is_alphabetic() || character == '_'
}

fn is_identifier_part(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

fn scan_quoted(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == quote {
            if bytes.get(index + 1) == Some(&quote) {
                index += 2;
                continue;
            }
            return index + 1;
        }
        if bytes[index] == b'\\' && quote == b'\'' {
            index += 2;
            continue;
        }
        index += 1;
    }
    bytes.len()
}

fn dollar_tag(text: &str, start: usize) -> Option<&str> {
    let rest = &text[start + 1..];
    let end = rest.find('$')?;
    let tag = &rest[..end];
    tag.chars().all(|character| character.is_alphanumeric() || character == '_').then(|| &text[start..start + end + 2])
}

pub fn tokenize(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < text.len() {
        let start = index;
        let character = text[index..].chars().next().unwrap_or(' ');
        let kind = if character.is_whitespace() {
            while index < text.len() && text[index..].chars().next().is_some_and(char::is_whitespace) {
                index += text[index..].chars().next().map_or(1, char::len_utf8);
            }
            TokenKind::Whitespace
        } else if text[index..].starts_with("--") || character == '#' {
            index = text[index..].find('\n').map_or(text.len(), |offset| index + offset);
            TokenKind::Comment
        } else if text[index..].starts_with("/*") {
            index = text[index + 2..].find("*/").map_or(text.len(), |offset| index + 2 + offset + 2);
            TokenKind::Comment
        } else if character == '\'' {
            index = scan_quoted(bytes, index, b'\'');
            TokenKind::String
        } else if character == '"' || character == '`' {
            index = scan_quoted(bytes, index, character as u8);
            TokenKind::QuotedIdentifier
        } else if character == '$' && let Some(tag) = dollar_tag(text, index) {
            let body_start = index + tag.len();
            index = text[body_start..].find(tag).map_or(text.len(), |offset| body_start + offset + tag.len());
            TokenKind::String
        } else if character == '$' || character == '?' || (character == ':' && text[index + 1..].starts_with(is_identifier_start)) {
            index += 1;
            while index < text.len() && text[index..].chars().next().is_some_and(is_identifier_part) {
                index += text[index..].chars().next().map_or(1, char::len_utf8);
            }
            TokenKind::Parameter
        } else if character.is_ascii_digit() || (character == '.' && bytes.get(index + 1).is_some_and(u8::is_ascii_digit)) {
            while index < text.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'.') {
                index += 1;
            }
            TokenKind::Number
        } else if is_identifier_start(character) {
            while index < text.len() && text[index..].chars().next().is_some_and(is_identifier_part) {
                index += text[index..].chars().next().map_or(1, char::len_utf8);
            }
            if is_keyword(&text[start..index]) { TokenKind::Keyword } else { TokenKind::Identifier }
        } else if character == ';' {
            index += 1;
            TokenKind::Semicolon
        } else if matches!(character, '(' | ')' | ',' | '.' | '[' | ']') {
            index += 1;
            TokenKind::Punctuation
        } else {
            index += character.len_utf8();
            while index < text.len() && matches!(bytes[index], b'=' | b'<' | b'>' | b'!' | b'|' | b':' | b'&') {
                index += 1;
            }
            TokenKind::Operator
        };
        tokens.push(Token {
            kind,
            range: start..index.max(start + 1).min(text.len()),
        });
        index = index.max(start + 1).min(text.len());
        while !text.is_char_boundary(index) {
            index += 1;
        }
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(TokenKind, &str)> {
        tokenize(text)
            .into_iter()
            .filter(|token| token.kind != TokenKind::Whitespace)
            .map(|token| (token.kind, &text[token.range]))
            .collect()
    }

    #[test]
    fn tokenizes_a_query() {
        assert_eq!(
            kinds("SELECT \"Id\", name FROM users WHERE x >= 1.5 AND y = 'it''s'; -- done"),
            vec![
                (TokenKind::Keyword, "SELECT"),
                (TokenKind::QuotedIdentifier, "\"Id\""),
                (TokenKind::Punctuation, ","),
                (TokenKind::Identifier, "name"),
                (TokenKind::Keyword, "FROM"),
                (TokenKind::Identifier, "users"),
                (TokenKind::Keyword, "WHERE"),
                (TokenKind::Identifier, "x"),
                (TokenKind::Operator, ">="),
                (TokenKind::Number, "1.5"),
                (TokenKind::Keyword, "AND"),
                (TokenKind::Identifier, "y"),
                (TokenKind::Operator, "="),
                (TokenKind::String, "'it''s'"),
                (TokenKind::Semicolon, ";"),
                (TokenKind::Comment, "-- done"),
            ]
        );
    }

    #[test]
    fn handles_dollar_quotes_block_comments_and_parameters() {
        assert_eq!(
            kinds("/* a; b */ SELECT $fn$ x; y $fn$, $1, `t`"),
            vec![
                (TokenKind::Comment, "/* a; b */"),
                (TokenKind::Keyword, "SELECT"),
                (TokenKind::String, "$fn$ x; y $fn$"),
                (TokenKind::Punctuation, ","),
                (TokenKind::Parameter, "$1"),
                (TokenKind::Punctuation, ","),
                (TokenKind::QuotedIdentifier, "`t`"),
            ]
        );
    }

    #[test]
    fn covers_every_byte_even_when_unterminated() {
        for text in ["SELECT 'open", "/* never closed", "naïve café ✓;", "\"x"] {
            let tokens = tokenize(text);
            let covered: usize = tokens.iter().map(|token| token.range.len()).sum();
            assert_eq!(covered, text.len(), "{text}");
        }
    }
}
