use crate::ColumnInfo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterOperator {
    Equals,
    NotEquals,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Contains,
    NotContains,
    StartsWith,
    EndsWith,
    IsNull,
    IsNotNull,
}

impl FilterOperator {
    pub const ALL: [FilterOperator; 12] = [
        FilterOperator::Equals,
        FilterOperator::NotEquals,
        FilterOperator::Less,
        FilterOperator::LessOrEqual,
        FilterOperator::Greater,
        FilterOperator::GreaterOrEqual,
        FilterOperator::Contains,
        FilterOperator::NotContains,
        FilterOperator::StartsWith,
        FilterOperator::EndsWith,
        FilterOperator::IsNull,
        FilterOperator::IsNotNull,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FilterOperator::Equals => "=",
            FilterOperator::NotEquals => "≠",
            FilterOperator::Less => "<",
            FilterOperator::LessOrEqual => "≤",
            FilterOperator::Greater => ">",
            FilterOperator::GreaterOrEqual => "≥",
            FilterOperator::Contains => "contains",
            FilterOperator::NotContains => "doesn't contain",
            FilterOperator::StartsWith => "starts with",
            FilterOperator::EndsWith => "ends with",
            FilterOperator::IsNull => "is NULL",
            FilterOperator::IsNotNull => "is not NULL",
        }
    }

    pub fn needs_value(self) -> bool {
        !matches!(self, FilterOperator::IsNull | FilterOperator::IsNotNull)
    }

    fn comparison(self) -> Option<&'static str> {
        match self {
            FilterOperator::Equals => Some("="),
            FilterOperator::NotEquals => Some("<>"),
            FilterOperator::Less => Some("<"),
            FilterOperator::LessOrEqual => Some("<="),
            FilterOperator::Greater => Some(">"),
            FilterOperator::GreaterOrEqual => Some(">="),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    pub column: String,
    pub operator: FilterOperator,
    pub value: String,
}

pub trait SqlDialect {
    fn quote_identifier(&self, name: &str) -> String;

    fn placeholder(&self, index: usize) -> String;

    fn typed_parameter(&self, placeholder: &str, data_type: &str) -> String;

    fn text_expression(&self, quoted_column: &str) -> String;

    fn like_operator(&self) -> &'static str;
}

pub struct PostgresDialect;

impl SqlDialect for PostgresDialect {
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

pub struct MySqlDialect;

impl SqlDialect for MySqlDialect {
    fn quote_identifier(&self, name: &str) -> String {
        format!("`{}`", name.replace('`', "``"))
    }

    fn placeholder(&self, _index: usize) -> String {
        "?".into()
    }

    fn typed_parameter(&self, placeholder: &str, _data_type: &str) -> String {
        placeholder.to_string()
    }

    fn text_expression(&self, quoted_column: &str) -> String {
        format!("CAST({quoted_column} AS CHAR)")
    }

    fn like_operator(&self) -> &'static str {
        "LIKE"
    }
}

pub struct SqliteDialect;

impl SqlDialect for SqliteDialect {
    fn quote_identifier(&self, name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }

    fn placeholder(&self, index: usize) -> String {
        format!("?{index}")
    }

    fn typed_parameter(&self, placeholder: &str, _data_type: &str) -> String {
        placeholder.to_string()
    }

    fn text_expression(&self, quoted_column: &str) -> String {
        format!("CAST({quoted_column} AS TEXT)")
    }

    fn like_operator(&self) -> &'static str {
        "LIKE"
    }
}

pub fn dialect(driver: crate::DriverKind) -> &'static dyn SqlDialect {
    match driver {
        crate::DriverKind::Postgres => &PostgresDialect,
        crate::DriverKind::MySql => &MySqlDialect,
        crate::DriverKind::Sqlite => &SqliteDialect,
    }
}

fn escape_like(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if matches!(character, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

pub struct WhereClause {
    pub sql: String,
    pub parameters: Vec<String>,
}

pub fn where_clause(
    columns: &[ColumnInfo],
    filters: &[Filter],
    search: Option<&str>,
    dialect: &dyn SqlDialect,
    first_placeholder: usize,
) -> WhereClause {
    let mut conditions = Vec::new();
    let mut parameters = Vec::new();
    if let Some(term) = search.map(str::trim).filter(|term| !term.is_empty()) {
        let pattern = format!("%{}%", escape_like(term));
        let matches: Vec<String> = columns
            .iter()
            .map(|column| {
                parameters.push(pattern.clone());
                format!(
                    "{} {} {}",
                    dialect.text_expression(&dialect.quote_identifier(&column.name)),
                    dialect.like_operator(),
                    dialect.placeholder(first_placeholder + parameters.len() - 1)
                )
            })
            .collect();
        if !matches.is_empty() {
            conditions.push(format!("({})", matches.join(" OR ")));
        }
    }
    for filter in filters {
        let Some(column) = columns.iter().find(|column| column.name == filter.column) else {
            continue;
        };
        if filter.operator.needs_value() && filter.value.is_empty() && filter.operator.comparison().is_none() {
            continue;
        }
        let quoted = dialect.quote_identifier(&column.name);
        let next_placeholder = |value: String, parameters: &mut Vec<String>| {
            parameters.push(value);
            dialect.placeholder(first_placeholder + parameters.len() - 1)
        };
        let condition = match filter.operator {
            FilterOperator::IsNull => format!("{quoted} IS NULL"),
            FilterOperator::IsNotNull => format!("{quoted} IS NOT NULL"),
            FilterOperator::Contains | FilterOperator::NotContains | FilterOperator::StartsWith | FilterOperator::EndsWith => {
                let escaped = escape_like(&filter.value);
                let pattern = match filter.operator {
                    FilterOperator::Contains | FilterOperator::NotContains => format!("%{escaped}%"),
                    FilterOperator::StartsWith => format!("{escaped}%"),
                    _ => format!("%{escaped}"),
                };
                let placeholder = next_placeholder(pattern, &mut parameters);
                let negation = if filter.operator == FilterOperator::NotContains { "NOT " } else { "" };
                format!(
                    "{} {negation}{} {placeholder}",
                    dialect.text_expression(&quoted),
                    dialect.like_operator()
                )
            }
            operator => {
                let placeholder = next_placeholder(filter.value.clone(), &mut parameters);
                let comparison = operator.comparison().unwrap_or("=");
                format!(
                    "{quoted} {comparison} {}",
                    dialect.typed_parameter(&placeholder, &column.data_type)
                )
            }
        };
        conditions.push(condition);
    }
    let sql = if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    };
    WhereClause { sql, parameters }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDialect;

    impl SqlDialect for TestDialect {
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

    fn column(name: &str, data_type: &str) -> ColumnInfo {
        ColumnInfo {
            name: name.into(),
            data_type: data_type.into(),
            nullable: true,
            default: None,
            is_primary_key: false,
            extra: None,
        }
    }

    fn filter(column: &str, operator: FilterOperator, value: &str) -> Filter {
        Filter {
            column: column.into(),
            operator,
            value: value.into(),
        }
    }

    #[test]
    fn builds_bound_conditions() {
        let columns = vec![column("id", "integer"), column("email", "text")];
        let clause = where_clause(
            &columns,
            &[
                filter("id", FilterOperator::GreaterOrEqual, "10"),
                filter("email", FilterOperator::Contains, "50%_off"),
                filter("email", FilterOperator::IsNotNull, ""),
            ],
            None,
            &TestDialect,
            1,
        );
        assert_eq!(
            clause.sql,
            " WHERE \"id\" >= CAST($1 AS integer) AND \"email\"::text ILIKE $2 AND \"email\" IS NOT NULL"
        );
        assert_eq!(clause.parameters, vec!["10".to_string(), "%50\\%\\_off%".to_string()]);
    }

    #[test]
    fn ignores_unknown_columns_and_hostile_names() {
        let columns = vec![column("id", "integer")];
        let clause = where_clause(
            &columns,
            &[filter("id; DROP TABLE users", FilterOperator::Equals, "1")],
            None,
            &TestDialect,
            1,
        );
        assert!(clause.sql.is_empty());
        assert!(clause.parameters.is_empty());
    }

    #[test]
    fn numbers_placeholders_from_the_given_start() {
        let columns = vec![column("name", "text")];
        let clause = where_clause(&columns, &[filter("name", FilterOperator::StartsWith, "a")], None, &TestDialect, 3);
        assert_eq!(clause.sql, " WHERE \"name\"::text ILIKE $3");
        assert_eq!(clause.parameters, vec!["a%".to_string()]);
    }

    #[test]
    fn search_matches_any_column_and_combines_with_filters() {
        let columns = vec![column("id", "integer"), column("email", "text")];
        let clause = where_clause(
            &columns,
            &[filter("id", FilterOperator::Greater, "5")],
            Some(" ann_50% "),
            &TestDialect,
            1,
        );
        assert_eq!(
            clause.sql,
            " WHERE (\"id\"::text ILIKE $1 OR \"email\"::text ILIKE $2) AND \"id\" > CAST($3 AS integer)"
        );
        assert_eq!(
            clause.parameters,
            vec!["%ann\\_50\\%%".to_string(), "%ann\\_50\\%%".to_string(), "5".to_string()]
        );
        let blank = where_clause(&columns, &[], Some("   "), &TestDialect, 1);
        assert!(blank.sql.is_empty());
    }

    #[test]
    fn skips_empty_pattern_filters() {
        let columns = vec![column("name", "text")];
        let clause = where_clause(&columns, &[filter("name", FilterOperator::Contains, "")], None, &TestDialect, 1);
        assert!(clause.sql.is_empty());
    }
}
