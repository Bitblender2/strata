use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedTable {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
}

fn detect_delimiter(text: &str) -> char {
    let first_line = text.lines().next().unwrap_or_default();
    [',', ';', '\t', '|']
        .into_iter()
        .max_by_key(|delimiter| first_line.matches(*delimiter).count())
        .unwrap_or(',')
}

pub fn parse_csv(text: &str, empty_is_null: bool) -> Result<ImportedTable, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let delimiter = detect_delimiter(text);
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut field_started = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if in_quotes {
            if character == '"' {
                if characters.peek() == Some(&'"') {
                    field.push('"');
                    characters.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(character);
            }
            continue;
        }
        match character {
            '"' if !field_started => {
                in_quotes = true;
                field_started = true;
            }
            character if character == delimiter => {
                record.push(std::mem::take(&mut field));
                field_started = false;
            }
            '\r' => {}
            '\n' => {
                record.push(std::mem::take(&mut field));
                field_started = false;
                if !(record.len() == 1 && record[0].is_empty()) {
                    records.push(std::mem::take(&mut record));
                } else {
                    record.clear();
                }
            }
            character => {
                field.push(character);
                field_started = true;
            }
        }
    }
    if in_quotes {
        return Err("The file ends inside a quoted field.".into());
    }
    if field_started || !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    let mut records = records.into_iter();
    let headers: Vec<String> = records.next().ok_or("The file is empty.")?.into_iter().map(|header| header.trim().to_string()).collect();
    let rows = records
        .enumerate()
        .map(|(index, record)| {
            if record.len() != headers.len() {
                return Err(format!("Row {} has {} fields but the header has {}.", index + 2, record.len(), headers.len()));
            }
            Ok(record
                .into_iter()
                .map(|value| if empty_is_null && value.is_empty() { None } else { Some(value) })
                .collect())
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(ImportedTable { headers, rows })
}

pub fn parse_json(text: &str) -> Result<ImportedTable, String> {
    let value: Value = serde_json::from_str(text).map_err(|error| format!("Invalid JSON: {error}"))?;
    let items = match value {
        Value::Array(items) => items,
        Value::Object(map) => match map.into_iter().find(|(_, inner)| inner.is_array()) {
            Some((_, Value::Array(items))) => items,
            _ => return Err("Expected an array of objects.".into()),
        },
        _ => return Err("Expected an array of objects.".into()),
    };
    let mut headers: Vec<String> = Vec::new();
    for item in &items {
        let object = item.as_object().ok_or("Every item in the array must be an object.")?;
        for key in object.keys() {
            if !headers.contains(key) {
                headers.push(key.clone());
            }
        }
    }
    let rows = items
        .iter()
        .map(|item| {
            headers
                .iter()
                .map(|header| match item.get(header) {
                    None | Some(Value::Null) => None,
                    Some(Value::String(text)) => Some(text.clone()),
                    Some(other) => Some(other.to_string()),
                })
                .collect()
        })
        .collect();
    Ok(ImportedTable { headers, rows })
}

pub fn match_columns(headers: &[String], columns: &[String]) -> Vec<Option<usize>> {
    let normalize = |name: &str| name.trim().to_lowercase().replace([' ', '-'], "_");
    columns
        .iter()
        .map(|column| headers.iter().position(|header| normalize(header) == normalize(column)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_csv_with_crlf_and_empty_values() {
        let text = "\u{feff}id,name,note\r\n1,\"Smith, Ann\",\"said \"\"hi\"\"\"\r\n2,Ben,\r\n3,\"multi\nline\",x\r\n";
        let table = parse_csv(text, true).unwrap();
        assert_eq!(table.headers, vec!["id", "name", "note"]);
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[0][1].as_deref(), Some("Smith, Ann"));
        assert_eq!(table.rows[0][2].as_deref(), Some("said \"hi\""));
        assert_eq!(table.rows[1][2], None);
        assert_eq!(table.rows[2][1].as_deref(), Some("multi\nline"));
    }

    #[test]
    fn detects_semicolons_and_reports_ragged_rows() {
        let table = parse_csv("a;b\n1;2", false).unwrap();
        assert_eq!(table.rows, vec![vec![Some("1".into()), Some("2".into())]]);
        let error = parse_csv("a,b\n1,2,3\n", false).unwrap_err();
        assert!(error.contains("Row 2 has 3 fields"));
        assert!(parse_csv("a,\"b\n", false).is_err());
    }

    #[test]
    fn parses_json_arrays_of_objects() {
        let table = parse_json(r#"[{"id": 1, "name": "Ann", "tags": ["a"]}, {"id": 2, "active": true, "name": null}]"#).unwrap();
        assert_eq!(table.headers, vec!["id", "name", "tags", "active"]);
        assert_eq!(table.rows[0], vec![Some("1".into()), Some("Ann".into()), Some("[\"a\"]".into()), None]);
        assert_eq!(table.rows[1], vec![Some("2".into()), None, None, Some("true".into())]);
        assert!(parse_json(r#"{"data": [{"x": 1}]}"#).is_ok());
        assert!(parse_json("[1, 2]").is_err());
    }

    #[test]
    fn matches_columns_ignoring_case_and_spacing() {
        let headers = vec!["User ID".to_string(), "EMAIL".into()];
        let columns = vec!["user_id".to_string(), "email".into(), "created_at".into()];
        assert_eq!(match_columns(&headers, &columns), vec![Some(0), Some(1), None]);
    }
}
