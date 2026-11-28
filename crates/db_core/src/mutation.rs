use crate::{ColumnInfo, SqlDialect};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellValue {
    Default,
    Null,
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowChange {
    Update {
        key: Vec<(String, Option<String>)>,
        values: Vec<(String, Option<String>)>,
    },
    Insert {
        values: Vec<(String, CellValue)>,
    },
    Delete {
        key: Vec<(String, Option<String>)>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mutation {
    pub sql: String,
    pub parameters: Vec<Option<String>>,
    pub preview: String,
    pub expect_one_row: bool,
}

pub struct TableRef<'a> {
    pub qualifier: Option<&'a str>,
    pub table: &'a str,
}

fn qualified(table: &TableRef, dialect: &dyn SqlDialect) -> String {
    match table.qualifier {
        Some(qualifier) => format!("{}.{}", dialect.quote_identifier(qualifier), dialect.quote_identifier(table.table)),
        None => dialect.quote_identifier(table.table),
    }
}

pub fn sql_literal(value: Option<&str>) -> String {
    match value {
        Some(value) => format!("'{}'", value.replace('\'', "''")),
        None => "NULL".into(),
    }
}

struct Builder<'a> {
    dialect: &'a dyn SqlDialect,
    columns: &'a [ColumnInfo],
    parameters: Vec<Option<String>>,
}

impl Builder<'_> {
    fn data_type(&self, column: &str) -> &str {
        self.columns
            .iter()
            .find(|candidate| candidate.name == column)
            .map(|candidate| candidate.data_type.as_str())
            .unwrap_or("text")
    }

    fn bind(&mut self, column: &str, value: Option<String>) -> (String, String) {
        let preview = sql_literal(value.as_deref());
        self.parameters.push(value);
        let placeholder = self.dialect.placeholder(self.parameters.len());
        (self.dialect.typed_parameter(&placeholder, self.data_type(column)), preview)
    }

    fn condition(&mut self, key: &[(String, Option<String>)]) -> (String, String) {
        let mut sql = Vec::new();
        let mut preview = Vec::new();
        for (column, value) in key {
            let quoted = self.dialect.quote_identifier(column);
            match value {
                Some(value) => {
                    let (parameter, literal) = self.bind(column, Some(value.clone()));
                    sql.push(format!("{quoted} = {parameter}"));
                    preview.push(format!("{quoted} = {literal}"));
                }
                None => {
                    sql.push(format!("{quoted} IS NULL"));
                    preview.push(format!("{quoted} IS NULL"));
                }
            }
        }
        (sql.join(" AND "), preview.join(" AND "))
    }
}

pub fn build_mutation(change: &RowChange, table: &TableRef, columns: &[ColumnInfo], dialect: &dyn SqlDialect) -> Mutation {
    let name = qualified(table, dialect);
    let mut builder = Builder {
        dialect,
        columns,
        parameters: Vec::new(),
    };
    match change {
        RowChange::Update { key, values } => {
            let mut sets = Vec::new();
            let mut set_previews = Vec::new();
            for (column, value) in values {
                let quoted = dialect.quote_identifier(column);
                let (parameter, literal) = builder.bind(column, value.clone());
                sets.push(format!("{quoted} = {parameter}"));
                set_previews.push(format!("{quoted} = {literal}"));
            }
            let (condition, condition_preview) = builder.condition(key);
            Mutation {
                sql: format!("UPDATE {name} SET {} WHERE {condition}", sets.join(", ")),
                preview: format!("UPDATE {name} SET {} WHERE {condition_preview};", set_previews.join(", ")),
                parameters: builder.parameters,
                expect_one_row: true,
            }
        }
        RowChange::Delete { key } => {
            let (condition, condition_preview) = builder.condition(key);
            Mutation {
                sql: format!("DELETE FROM {name} WHERE {condition}"),
                preview: format!("DELETE FROM {name} WHERE {condition_preview};"),
                parameters: builder.parameters,
                expect_one_row: true,
            }
        }
        RowChange::Insert { values } => {
            let provided: Vec<&(String, CellValue)> =
                values.iter().filter(|(_, value)| *value != CellValue::Default).collect();
            if provided.is_empty() {
                let sql = format!("INSERT INTO {name} DEFAULT VALUES");
                return Mutation {
                    preview: format!("{sql};"),
                    sql,
                    parameters: Vec::new(),
                    expect_one_row: true,
                };
            }
            let names: Vec<String> = provided.iter().map(|(column, _)| dialect.quote_identifier(column)).collect();
            let mut placeholders = Vec::new();
            let mut literals = Vec::new();
            for (column, value) in &provided {
                let value = match value {
                    CellValue::Text(text) => Some(text.clone()),
                    _ => None,
                };
                let (parameter, literal) = builder.bind(column, value);
                placeholders.push(parameter);
                literals.push(literal);
            }
            Mutation {
                sql: format!("INSERT INTO {name} ({}) VALUES ({})", names.join(", "), placeholders.join(", ")),
                preview: format!("INSERT INTO {name} ({}) VALUES ({});", names.join(", "), literals.join(", ")),
                parameters: builder.parameters,
                expect_one_row: true,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Postgres;

    impl SqlDialect for Postgres {
        fn quote_identifier(&self, name: &str) -> String {
            format!("\"{}\"", name.replace('"', "\"\""))
        }

        fn placeholder(&self, index: usize) -> String {
            format!("${index}")
        }

        fn typed_parameter(&self, placeholder: &str, data_type: &str) -> String {
            format!("CAST({placeholder} AS {data_type})")
        }

        fn text_expression(&self, quoted_column: &str) -> String {
            format!("{quoted_column}::text")
        }

        fn like_operator(&self) -> &'static str {
            "ILIKE"
        }
    }

    fn columns() -> Vec<ColumnInfo> {
        ["id:integer", "name:text", "note:text"]
            .iter()
            .map(|spec| {
                let (name, data_type) = spec.split_once(':').unwrap();
                ColumnInfo {
                    name: name.into(),
                    data_type: data_type.into(),
                    nullable: true,
                    default: None,
                    is_primary_key: name == "id",
                    extra: None,
                }
            })
            .collect()
    }

    fn table() -> TableRef<'static> {
        TableRef {
            qualifier: Some("public"),
            table: "people",
        }
    }

    #[test]
    fn updates_bind_values_and_keys() {
        let change = RowChange::Update {
            key: vec![("id".into(), Some("7".into()))],
            values: vec![("name".into(), Some("O'Brien".into())), ("note".into(), None)],
        };
        let mutation = build_mutation(&change, &table(), &columns(), &Postgres);
        assert_eq!(
            mutation.sql,
            "UPDATE \"public\".\"people\" SET \"name\" = CAST($1 AS text), \"note\" = CAST($2 AS text) WHERE \"id\" = CAST($3 AS integer)"
        );
        assert_eq!(mutation.parameters, vec![Some("O'Brien".into()), None, Some("7".into())]);
        assert_eq!(
            mutation.preview,
            "UPDATE \"public\".\"people\" SET \"name\" = 'O''Brien', \"note\" = NULL WHERE \"id\" = '7';"
        );
        assert!(mutation.expect_one_row);
    }

    #[test]
    fn inserts_skip_defaults() {
        let change = RowChange::Insert {
            values: vec![
                ("id".into(), CellValue::Default),
                ("name".into(), CellValue::Text("Ann".into())),
                ("note".into(), CellValue::Null),
            ],
        };
        let mutation = build_mutation(&change, &table(), &columns(), &Postgres);
        assert_eq!(
            mutation.sql,
            "INSERT INTO \"public\".\"people\" (\"name\", \"note\") VALUES (CAST($1 AS text), CAST($2 AS text))"
        );
        assert_eq!(mutation.parameters, vec![Some("Ann".into()), None]);
        let empty = RowChange::Insert {
            values: vec![("id".into(), CellValue::Default)],
        };
        assert_eq!(build_mutation(&empty, &table(), &columns(), &Postgres).sql, "INSERT INTO \"public\".\"people\" DEFAULT VALUES");
    }

    #[test]
    fn deletes_match_null_keys_with_is_null() {
        let change = RowChange::Delete {
            key: vec![("id".into(), Some("1".into())), ("note".into(), None)],
        };
        let mutation = build_mutation(&change, &table(), &columns(), &Postgres);
        assert_eq!(
            mutation.sql,
            "DELETE FROM \"public\".\"people\" WHERE \"id\" = CAST($1 AS integer) AND \"note\" IS NULL"
        );
        assert_eq!(mutation.parameters, vec![Some("1".into())]);
    }
}
