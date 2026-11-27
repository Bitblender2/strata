mod import;

pub use import::{ImportedTable, match_columns, parse_csv, parse_json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyFormat {
    Tsv,
    Csv,
    Json,
    Insert,
}

impl CopyFormat {
    pub const ALL: [CopyFormat; 4] = [CopyFormat::Tsv, CopyFormat::Csv, CopyFormat::Json, CopyFormat::Insert];

    pub fn label(self) -> &'static str {
        match self {
            CopyFormat::Tsv => "TSV",
            CopyFormat::Csv => "CSV",
            CopyFormat::Json => "JSON",
            CopyFormat::Insert => "INSERT statements",
        }
    }
}

pub fn format_for_path(path: &std::path::Path) -> CopyFormat {
    match path.extension().and_then(|extension| extension.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("json") => CopyFormat::Json,
        Some("sql") => CopyFormat::Insert,
        Some("tsv" | "txt") => CopyFormat::Tsv,
        _ => CopyFormat::Csv,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentifierQuote {
    Double,
    Backtick,
}

impl IdentifierQuote {
    pub fn quote(self, name: &str) -> String {
        match self {
            IdentifierQuote::Double => format!("\"{}\"", name.replace('"', "\"\"")),
            IdentifierQuote::Backtick => format!("`{}`", name.replace('`', "``")),
        }
    }
}

pub struct Selection<'a> {
    pub columns: &'a [String],
    pub rows: &'a [Vec<Option<String>>],
}

pub struct InsertTarget<'a> {
    pub qualifier: Option<&'a str>,
    pub table: &'a str,
    pub quote: IdentifierQuote,
}

pub fn format(selection: &Selection, format: CopyFormat, target: &InsertTarget) -> String {
    match format {
        CopyFormat::Tsv => to_tsv(selection),
        CopyFormat::Csv => to_csv(selection),
        CopyFormat::Json => to_json(selection),
        CopyFormat::Insert => to_insert(selection, target),
    }
}

fn tsv_field(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
}

pub fn to_tsv(selection: &Selection) -> String {
    let mut lines = vec![selection.columns.iter().map(|column| tsv_field(column)).collect::<Vec<_>>().join("\t")];
    for row in selection.rows {
        lines.push(
            row.iter()
                .map(|cell| cell.as_deref().map(tsv_field).unwrap_or_default())
                .collect::<Vec<_>>()
                .join("\t"),
        );
    }
    lines.join("\n")
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

pub fn to_csv(selection: &Selection) -> String {
    let mut lines = vec![selection.columns.iter().map(|column| csv_field(column)).collect::<Vec<_>>().join(",")];
    for row in selection.rows {
        lines.push(
            row.iter()
                .map(|cell| cell.as_deref().map(csv_field).unwrap_or_default())
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    lines.join("\r\n")
}

fn json_string(value: &str) -> String {
    serde_json::Value::String(value.to_string()).to_string()
}

pub fn to_json(selection: &Selection) -> String {
    let objects: Vec<String> = selection
        .rows
        .iter()
        .map(|row| {
            let fields: Vec<String> = selection
                .columns
                .iter()
                .zip(row)
                .map(|(column, cell)| {
                    let value = cell.as_deref().map(json_string).unwrap_or_else(|| "null".into());
                    format!("    {}: {value}", json_string(column))
                })
                .collect();
            format!("  {{\n{}\n  }}", fields.join(",\n"))
        })
        .collect();
    if objects.is_empty() {
        "[]".into()
    } else {
        format!("[\n{}\n]", objects.join(",\n"))
    }
}

fn sql_literal(value: Option<&str>) -> String {
    match value {
        Some(value) => format!("'{}'", value.replace('\'', "''")),
        None => "NULL".into(),
    }
}

pub fn to_insert(selection: &Selection, target: &InsertTarget) -> String {
    let table = match target.qualifier {
        Some(qualifier) => format!("{}.{}", target.quote.quote(qualifier), target.quote.quote(target.table)),
        None => target.quote.quote(target.table),
    };
    let columns = selection
        .columns
        .iter()
        .map(|column| target.quote.quote(column))
        .collect::<Vec<_>>()
        .join(", ");
    selection
        .rows
        .iter()
        .map(|row| {
            let values = row.iter().map(|cell| sql_literal(cell.as_deref())).collect::<Vec<_>>().join(", ");
            format!("INSERT INTO {table} ({columns}) VALUES ({values});")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Vec<String>, Vec<Vec<Option<String>>>) {
        (
            vec!["id".into(), "note".into()],
            vec![
                vec![Some("1".into()), Some("say \"hi\", ok".into())],
                vec![Some("2".into()), None],
            ],
        )
    }

    #[test]
    fn csv_quotes_special_values() {
        let (columns, rows) = sample();
        let selection = Selection { columns: &columns, rows: &rows };
        assert_eq!(to_csv(&selection), "id,note\r\n1,\"say \"\"hi\"\", ok\"\r\n2,");
    }

    #[test]
    fn tsv_flattens_tabs_and_newlines() {
        let columns = vec!["a".to_string()];
        let rows = vec![vec![Some("x\ty\nz".to_string())]];
        assert_eq!(to_tsv(&Selection { columns: &columns, rows: &rows }), "a\nx y z");
    }

    #[test]
    fn json_keeps_column_order_and_nulls() {
        let (columns, rows) = sample();
        let json = to_json(&Selection { columns: &columns, rows: &rows });
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed[0]["note"], "say \"hi\", ok");
        assert!(parsed[1]["note"].is_null());
        assert!(json.find("\"id\"").unwrap() < json.find("\"note\"").unwrap());
    }

    #[test]
    fn insert_escapes_literals_and_identifiers() {
        let columns = vec!["it's".to_string()];
        let rows = vec![vec![Some("O'Brien".to_string())], vec![None]];
        let target = InsertTarget {
            qualifier: Some("public"),
            table: "people",
            quote: IdentifierQuote::Double,
        };
        assert_eq!(
            to_insert(&Selection { columns: &columns, rows: &rows }, &target),
            "INSERT INTO \"public\".\"people\" (\"it's\") VALUES ('O''Brien');\nINSERT INTO \"public\".\"people\" (\"it's\") VALUES (NULL);"
        );
        let backtick = InsertTarget {
            qualifier: None,
            table: "we`ird",
            quote: IdentifierQuote::Backtick,
        };
        assert!(to_insert(&Selection { columns: &columns, rows: &rows[..1] }, &backtick).starts_with("INSERT INTO `we``ird`"));
    }
}
