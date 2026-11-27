use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

pub fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(index, _)| index + 1));
    starts
}

pub fn line_of(starts: &[usize], offset: usize) -> usize {
    match starts.binary_search(&offset) {
        Ok(line) => line,
        Err(insert) => insert.saturating_sub(1),
    }
}

pub fn line_range(text: &str, starts: &[usize], line: usize) -> Range<usize> {
    let start = starts.get(line).copied().unwrap_or(text.len());
    let end = starts.get(line + 1).map_or(text.len(), |next| next - 1);
    start..end.max(start)
}

pub fn previous_boundary(text: &str, offset: usize) -> usize {
    text[..offset].grapheme_indices(true).next_back().map_or(0, |(index, _)| index)
}

pub fn next_boundary(text: &str, offset: usize) -> usize {
    text[offset..]
        .grapheme_indices(true)
        .nth(1)
        .map_or(text.len(), |(index, _)| offset + index)
}

fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

pub fn previous_word(text: &str, offset: usize) -> usize {
    let mut index = offset;
    let before: Vec<(usize, char)> = text[..offset].char_indices().collect();
    let mut iter = before.into_iter().rev().peekable();
    while let Some((position, character)) = iter.peek().copied() {
        if is_word_char(character) {
            break;
        }
        index = position;
        iter.next();
    }
    while let Some((position, character)) = iter.peek().copied() {
        if !is_word_char(character) {
            break;
        }
        index = position;
        iter.next();
    }
    index
}

pub fn next_word(text: &str, offset: usize) -> usize {
    let mut index = offset;
    let mut chars = text[offset..].char_indices().peekable();
    while let Some((position, character)) = chars.peek().copied() {
        if is_word_char(character) {
            break;
        }
        index = offset + position + character.len_utf8();
        chars.next();
    }
    while let Some((position, character)) = chars.peek().copied() {
        if !is_word_char(character) {
            break;
        }
        index = offset + position + character.len_utf8();
        chars.next();
    }
    index
}

pub fn word_range_at(text: &str, offset: usize) -> Range<usize> {
    let start = text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, character)| is_word_char(*character))
        .last()
        .map_or(offset, |(index, _)| index);
    let end = text[offset..]
        .char_indices()
        .take_while(|(_, character)| is_word_char(*character))
        .last()
        .map_or(offset, |(index, character)| offset + index + character.len_utf8());
    start..end
}

pub fn identifier_before(text: &str, offset: usize) -> (Range<usize>, Option<String>) {
    let start = text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, character)| is_word_char(*character))
        .last()
        .map_or(offset, |(index, _)| index);
    let qualifier = text[..start].strip_suffix('.').map(|before| {
        let qualifier_start = before
            .char_indices()
            .rev()
            .take_while(|(_, character)| is_word_char(*character) || *character == '"' || *character == '`')
            .last()
            .map_or(before.len(), |(index, _)| index);
        before[qualifier_start..].trim_matches(|character| character == '"' || character == '`').to_string()
    });
    (start..offset, qualifier.filter(|qualifier| !qualifier.is_empty()))
}

pub fn leading_whitespace(line: &str) -> &str {
    let trimmed = line.trim_start_matches([' ', '\t']);
    &line[..line.len() - trimmed.len()]
}

pub fn column_chars(text: &str, line_start: usize, offset: usize) -> usize {
    text[line_start..offset].chars().count()
}

pub fn offset_for_column(text: &str, range: Range<usize>, column: usize) -> usize {
    text[range.clone()]
        .char_indices()
        .nth(column)
        .map_or(range.end, |(index, _)| range.start + index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_offsets_to_lines() {
        let text = "ab\ncd\n\nef";
        let starts = line_starts(text);
        assert_eq!(starts, vec![0, 3, 6, 7]);
        assert_eq!(line_of(&starts, 0), 0);
        assert_eq!(line_of(&starts, 2), 0);
        assert_eq!(line_of(&starts, 3), 1);
        assert_eq!(line_of(&starts, 6), 2);
        assert_eq!(line_of(&starts, 9), 3);
        assert_eq!(&text[line_range(text, &starts, 1)], "cd");
        assert_eq!(&text[line_range(text, &starts, 2)], "");
        assert_eq!(&text[line_range(text, &starts, 3)], "ef");
    }

    #[test]
    fn moves_by_words() {
        let text = "select  user_id, name";
        assert_eq!(next_word(text, 0), 6);
        assert_eq!(next_word(text, 6), 15);
        assert_eq!(previous_word(text, 15), 8);
        assert_eq!(previous_word(text, 8), 0);
        assert_eq!(word_range_at(text, 10), 8..15);
    }

    #[test]
    fn finds_identifier_and_qualifier_before_cursor() {
        let text = "SELECT u.na";
        assert_eq!(identifier_before(text, text.len()), (9..11, Some("u".to_string())));
        let text = "SELECT \"Users\".";
        assert_eq!(identifier_before(text, text.len()), (15..15, Some("Users".to_string())));
        let text = "SELECT us";
        assert_eq!(identifier_before(text, text.len()), (7..9, None));
    }

    #[test]
    fn columns_round_trip() {
        let text = "héllo\nwörld";
        let starts = line_starts(text);
        let second = line_range(text, &starts, 1);
        let offset = offset_for_column(text, second.clone(), 2);
        assert_eq!(column_chars(text, second.start, offset), 2);
        assert_eq!(offset_for_column(text, second.clone(), 99), second.end);
    }
}
