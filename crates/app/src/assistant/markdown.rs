use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub spans: Vec<(Range<usize>, InlineStyle)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading { level: usize, text: Inline },
    Paragraph(Inline),
    ListItem { depth: usize, marker: String, text: Inline },
    Quote(Inline),
    Code { language: String, code: String },
    Rule,
    Table { header: Vec<Inline>, rows: Vec<Vec<Inline>> },
}

fn find_closing(text: &str, from: usize, marker: &str, single_char: Option<char>) -> Option<usize> {
    let mut index = from;
    while let Some(offset) = text[index..].find(marker) {
        let mut position = index + offset;
        if marker.len() == 2 {
            let repeated = marker.chars().next().unwrap_or('*');
            while text[position + marker.len()..].starts_with(repeated) {
                position += repeated.len_utf8();
            }
        }
        if text[index..position].contains('`') {
            let tick = index + text[index..].find('`').unwrap_or(0);
            match text[tick + 1..].find('`') {
                Some(end) => {
                    index = tick + 1 + end + 1;
                    continue;
                }
                None => return None,
            }
        }
        let before = text[..position].chars().next_back();
        let after = text[position + marker.len()..].chars().next();
        let valid_close = before.is_some_and(|character| !character.is_whitespace());
        let word_boundary = match single_char {
            Some('_') => !after.is_some_and(char::is_alphanumeric),
            Some('*') => after != Some('*'),
            _ => true,
        };
        if valid_close && word_boundary && position > from {
            return Some(position);
        }
        index = position + marker.len();
    }
    None
}

fn parse_inline_into(raw: &str, style: InlineStyle, output: &mut Inline) {
    let mut index = 0;
    let mut plain_start = output.text.len();
    let flush = |output: &mut Inline, plain_start: &mut usize| {
        if style != InlineStyle::default() && output.text.len() > *plain_start {
            output.spans.push((*plain_start..output.text.len(), style));
        }
    };
    while index < raw.len() {
        let rest = &raw[index..];
        let previous = raw[..index].chars().next_back();
        let next_after = |width: usize| raw[index + width..].chars().next();

        if rest.starts_with('`')
            && let Some(end) = raw[index + 1..].find('`')
        {
            flush(output, &mut plain_start);
            let start = output.text.len();
            output.text.push_str(&raw[index + 1..index + 1 + end]);
            output.spans.push((start..output.text.len(), InlineStyle { code: true, ..style }));
            index += end + 2;
            plain_start = output.text.len();
            continue;
        }
        let pairs: [(&str, Option<char>, fn(&mut InlineStyle)); 5] = [
            ("**", None, |style| style.bold = true),
            ("__", None, |style| style.bold = true),
            ("~~", None, |style| style.strike = true),
            ("*", Some('*'), |style| style.italic = true),
            ("_", Some('_'), |style| style.italic = true),
        ];
        let mut matched = false;
        for (marker, single, apply) in pairs {
            if !rest.starts_with(marker) {
                continue;
            }
            let opens = next_after(marker.len()).is_some_and(|character| !character.is_whitespace());
            let boundary = match single {
                Some('_') | None if marker == "__" || marker == "_" => !previous.is_some_and(char::is_alphanumeric),
                _ => true,
            };
            if !(opens && boundary) {
                continue;
            }
            if let Some(close) = find_closing(raw, index + marker.len(), marker, single) {
                flush(output, &mut plain_start);
                let mut inner = style;
                apply(&mut inner);
                parse_inline_into(&raw[index + marker.len()..close], inner, output);
                index = close + marker.len();
                plain_start = output.text.len();
                matched = true;
                break;
            }
        }
        if matched {
            continue;
        }
        if rest.starts_with('[')
            && let Some(label_end) = rest.find("](")
            && let Some(url_end) = rest[label_end + 2..].find(')')
        {
            flush(output, &mut plain_start);
            let mut inner = style;
            inner.link = true;
            parse_inline_into(&rest[1..label_end], inner, output);
            index += label_end + 2 + url_end + 1;
            plain_start = output.text.len();
            continue;
        }
        let character = rest.chars().next().unwrap_or(' ');
        output.text.push(character);
        index += character.len_utf8();
    }
    flush(output, &mut plain_start);
}

pub fn parse_inline(raw: &str) -> Inline {
    let mut inline = Inline::default();
    parse_inline_into(raw.trim(), InlineStyle::default(), &mut inline);
    inline
}

fn list_marker(line: &str) -> Option<(usize, String, &str)> {
    let indent = line.len() - line.trim_start().len();
    let trimmed = line.trim_start();
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(bullet) {
            return Some((indent / 2, "•".into(), rest));
        }
    }
    let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() && digits.len() < 4 {
        let rest = &trimmed[digits.len()..];
        for separator in [". ", ") "] {
            if let Some(rest) = rest.strip_prefix(separator) {
                return Some((indent / 2, format!("{digits}."), rest));
            }
        }
    }
    None
}

fn table_cells(line: &str) -> Vec<String> {
    line.trim().trim_matches('|').split('|').map(|cell| cell.trim().to_string()).collect()
}

fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.contains('-') && trimmed.chars().all(|character| matches!(character, '|' | '-' | ':' | ' '))
}

pub fn parse(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let flush_paragraph = |paragraph: &mut Vec<String>, blocks: &mut Vec<Block>| {
        if !paragraph.is_empty() {
            blocks.push(Block::Paragraph(parse_inline(&paragraph.join(" "))));
            paragraph.clear();
        }
    };
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();
        if let Some(language) = trimmed.strip_prefix("```") {
            flush_paragraph(&mut paragraph, &mut blocks);
            let mut code = Vec::new();
            index += 1;
            while index < lines.len() && !lines[index].trim_start().starts_with("```") {
                code.push(lines[index]);
                index += 1;
            }
            blocks.push(Block::Code {
                language: language.trim().to_lowercase(),
                code: code.join("\n").trim_end().to_string(),
            });
            index += 1;
            continue;
        }
        if trimmed.is_empty() {
            flush_paragraph(&mut paragraph, &mut blocks);
            index += 1;
            continue;
        }
        if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|character| *character == '#').count();
            if level <= 6 && trimmed[level..].starts_with(' ') {
                flush_paragraph(&mut paragraph, &mut blocks);
                blocks.push(Block::Heading {
                    level,
                    text: parse_inline(&trimmed[level..]),
                });
                index += 1;
                continue;
            }
        }
        if matches!(trimmed, "---" | "***" | "___") {
            flush_paragraph(&mut paragraph, &mut blocks);
            blocks.push(Block::Rule);
            index += 1;
            continue;
        }
        if trimmed.starts_with('|') && lines.get(index + 1).is_some_and(|next| is_table_separator(next)) {
            flush_paragraph(&mut paragraph, &mut blocks);
            let header = table_cells(trimmed).iter().map(|cell| parse_inline(cell)).collect();
            index += 2;
            let mut rows = Vec::new();
            while index < lines.len() && lines[index].trim().starts_with('|') {
                rows.push(table_cells(lines[index]).iter().map(|cell| parse_inline(cell)).collect());
                index += 1;
            }
            blocks.push(Block::Table { header, rows });
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('>') {
            flush_paragraph(&mut paragraph, &mut blocks);
            blocks.push(Block::Quote(parse_inline(rest)));
            index += 1;
            continue;
        }
        if let Some((depth, marker, rest)) = list_marker(line) {
            flush_paragraph(&mut paragraph, &mut blocks);
            let mut item = rest.to_string();
            while let Some(next) = lines.get(index + 1) {
                let continuation = !next.trim().is_empty()
                    && next.starts_with("  ")
                    && list_marker(next).is_none()
                    && !next.trim_start().starts_with("```");
                if !continuation {
                    break;
                }
                item.push(' ');
                item.push_str(next.trim());
                index += 1;
            }
            blocks.push(Block::ListItem {
                depth,
                marker,
                text: parse_inline(&item),
            });
            index += 1;
            continue;
        }
        paragraph.push(trimmed.to_string());
        index += 1;
    }
    flush_paragraph(&mut paragraph, &mut blocks);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styled<'a>(inline: &'a Inline, style: fn(&InlineStyle) -> bool) -> Vec<&'a str> {
        inline.spans.iter().filter(|(_, candidate)| style(candidate)).map(|(range, _)| &inline.text[range.clone()]).collect()
    }

    #[test]
    fn removes_markers_and_records_styles() {
        let inline = parse_inline("My **capabilities** are *broad*, see `run_query` and ~~old~~ [docs](https://x.y).");
        assert_eq!(inline.text, "My capabilities are broad, see run_query and old docs.");
        assert_eq!(styled(&inline, |style| style.bold), vec!["capabilities"]);
        assert_eq!(styled(&inline, |style| style.italic), vec!["broad"]);
        assert_eq!(styled(&inline, |style| style.code), vec!["run_query"]);
        assert_eq!(styled(&inline, |style| style.strike), vec!["old"]);
        assert_eq!(styled(&inline, |style| style.link), vec!["docs"]);
    }

    #[test]
    fn leaves_snake_case_math_and_unclosed_markers_alone() {
        assert_eq!(parse_inline("use user_id and order_total_amount").text, "use user_id and order_total_amount");
        assert!(parse_inline("use user_id and order_total_amount").spans.is_empty());
        assert_eq!(parse_inline("2 * 3 * 4").text, "2 * 3 * 4");
        assert_eq!(parse_inline("a **dangling marker").text, "a **dangling marker");
        let nested = parse_inline("**bold and *both***");
        assert_eq!(nested.text, "bold and both");
        assert!(nested.spans.iter().any(|(range, style)| &nested.text[range.clone()] == "both" && style.bold && style.italic));
    }

    #[test]
    fn parses_blocks() {
        let text = "## My capabilities\n\nI can:\n- **List** tables\n- Run queries\n  that span lines\n  1. nested step\n\n1. First\n2) Second\n\n> careful\n\n---\n| Table | Rows |\n|---|---:|\n| users | 7 |\n\n```sql\nSELECT 1;\n```\nDone.";
        let blocks = parse(text);
        assert!(matches!(&blocks[0], Block::Heading { level: 2, text } if text.text == "My capabilities"));
        assert!(matches!(&blocks[1], Block::Paragraph(text) if text.text == "I can:"));
        assert!(matches!(&blocks[2], Block::ListItem { depth: 0, marker, text } if marker == "•" && text.text == "List tables"));
        assert!(matches!(&blocks[3], Block::ListItem { text, .. } if text.text == "Run queries that span lines"));
        assert!(matches!(&blocks[4], Block::ListItem { depth: 1, marker, .. } if marker == "1."));
        assert!(matches!(&blocks[6], Block::ListItem { marker, text, .. } if marker == "2." && text.text == "Second"));
        assert!(matches!(&blocks[7], Block::Quote(text) if text.text == "careful"));
        assert_eq!(blocks[8], Block::Rule);
        assert!(matches!(&blocks[9], Block::Table { header, rows } if header.len() == 2 && rows[0][1].text == "7"));
        assert!(matches!(&blocks[10], Block::Code { language, code } if language == "sql" && code == "SELECT 1;"));
        assert!(matches!(&blocks[11], Block::Paragraph(text) if text.text == "Done."));
    }

    #[test]
    fn joins_wrapped_paragraph_lines() {
        let blocks = parse("first line\nsecond line\n\nnext paragraph");
        assert_eq!(blocks.len(), 2);
        assert!(matches!(&blocks[0], Block::Paragraph(text) if text.text == "first line second line"));
    }
}
