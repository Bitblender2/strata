use std::collections::HashMap;

use db_core::{DriverKind, ObjectKind};
use editor::{Completion, CompletionKind};
use sql_lang::{KEYWORDS, referenced_tables};

const MAX_COMPLETIONS: usize = 60;

#[derive(Clone, Debug)]
pub struct TableEntry {
    pub schema: String,
    pub name: String,
    pub kind: ObjectKind,
}

#[derive(Default)]
pub struct SchemaCache {
    pub tables: Vec<TableEntry>,
    pub schemas: Vec<String>,
    pub columns: HashMap<String, Vec<(String, String)>>,
}

pub fn column_key(schema: &str, table: &str) -> String {
    format!("{}.{}", schema.to_lowercase(), table.to_lowercase())
}

pub fn quote_identifier(name: &str, driver: DriverKind) -> String {
    let simple = !name.is_empty()
        && name.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_')
        && !name.starts_with(|character: char| character.is_ascii_digit())
        && !sql_lang::is_keyword(name);
    if simple {
        return name.to_string();
    }
    match driver {
        DriverKind::Postgres | DriverKind::Sqlite => format!("\"{}\"", name.replace('"', "\"\"")),
        DriverKind::MySql => format!("`{}`", name.replace('`', "``")),
    }
}

pub struct CompletionQuery<'a> {
    pub text: &'a str,
    pub prefix: &'a str,
    pub qualifier: Option<&'a str>,
    pub driver: DriverKind,
}

pub enum CompletionNeed {
    Columns { schema: String, table: String },
}

impl SchemaCache {
    pub fn find_table(&self, schema: Option<&str>, name: &str) -> Option<&TableEntry> {
        let matches_name = |entry: &&TableEntry| entry.name.eq_ignore_ascii_case(name);
        match schema {
            Some(schema) => self
                .tables
                .iter()
                .filter(matches_name)
                .find(|entry| entry.schema.eq_ignore_ascii_case(schema)),
            None => self
                .tables
                .iter()
                .filter(matches_name)
                .find(|entry| entry.schema == "public")
                .or_else(|| self.tables.iter().find(matches_name)),
        }
    }

    pub fn complete(&self, query: &CompletionQuery) -> (Vec<Completion>, Vec<CompletionNeed>) {
        let prefix = query.prefix.to_lowercase();
        let matches = |candidate: &str| candidate.to_lowercase().starts_with(&prefix);
        let mut items = Vec::new();
        let mut needs = Vec::new();
        let referenced = referenced_tables(query.text);

        let column_items = |entry: &TableEntry, items: &mut Vec<Completion>, needs: &mut Vec<CompletionNeed>| {
            match self.columns.get(&column_key(&entry.schema, &entry.name)) {
                Some(columns) => {
                    for (name, data_type) in columns.iter().filter(|(name, _)| matches(name)) {
                        items.push(Completion {
                            label: name.clone().into(),
                            kind: CompletionKind::Column,
                            detail: Some(format!("{} · {}", entry.name, data_type).into()),
                            insert: quote_identifier(name, query.driver),
                        });
                    }
                }
                None => needs.push(CompletionNeed::Columns {
                    schema: entry.schema.clone(),
                    table: entry.name.clone(),
                }),
            }
        };

        if let Some(qualifier) = query.qualifier {
            let aliased = referenced.iter().find(|(_, table, alias)| {
                alias.as_deref().is_some_and(|alias| alias.eq_ignore_ascii_case(qualifier)) || table.eq_ignore_ascii_case(qualifier)
            });
            if let Some((schema, table, _)) = aliased
                && let Some(entry) = self.find_table(schema.as_deref(), table)
            {
                column_items(entry, &mut items, &mut needs);
            } else if let Some(entry) = self.find_table(None, qualifier) {
                column_items(entry, &mut items, &mut needs);
            } else if self.schemas.iter().any(|schema| schema.eq_ignore_ascii_case(qualifier)) {
                for entry in self.tables.iter().filter(|entry| entry.schema.eq_ignore_ascii_case(qualifier) && matches(&entry.name)) {
                    items.push(table_completion(entry, query.driver, false));
                }
            }
            items.truncate(MAX_COMPLETIONS);
            return (items, needs);
        }

        for (schema, table, _) in &referenced {
            if let Some(entry) = self.find_table(schema.as_deref(), table) {
                column_items(entry, &mut items, &mut needs);
            }
        }
        for entry in self.tables.iter().filter(|entry| matches(&entry.name)) {
            items.push(table_completion(entry, query.driver, entry.schema != "public" && query.driver == DriverKind::Postgres));
        }
        for schema in self.schemas.iter().filter(|schema| matches(schema) && schema.as_str() != "public") {
            items.push(Completion {
                label: schema.clone().into(),
                kind: CompletionKind::Schema,
                detail: Some("schema".into()),
                insert: quote_identifier(schema, query.driver),
            });
        }
        if !prefix.is_empty() {
            for keyword in KEYWORDS.iter().filter(|keyword| matches(keyword)) {
                items.push(Completion {
                    label: (*keyword).into(),
                    kind: CompletionKind::Keyword,
                    detail: None,
                    insert: (*keyword).to_string(),
                });
            }
        }
        let mut seen = std::collections::HashSet::new();
        items.retain(|item| seen.insert((item.label.clone(), item.kind)));
        items.truncate(MAX_COMPLETIONS);
        (items, needs)
    }
}

fn table_completion(entry: &TableEntry, driver: DriverKind, qualify: bool) -> Completion {
    let name = quote_identifier(&entry.name, driver);
    Completion {
        label: entry.name.clone().into(),
        kind: if entry.kind.is_relation() && entry.kind != ObjectKind::Table { CompletionKind::View } else { CompletionKind::Table },
        detail: Some(entry.schema.clone().into()),
        insert: if qualify { format!("{}.{name}", quote_identifier(&entry.schema, driver)) } else { name },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache() -> SchemaCache {
        let mut cache = SchemaCache {
            tables: vec![
                TableEntry { schema: "public".into(), name: "users".into(), kind: ObjectKind::Table },
                TableEntry { schema: "public".into(), name: "Orders".into(), kind: ObjectKind::Table },
                TableEntry { schema: "audit".into(), name: "user_events".into(), kind: ObjectKind::View },
            ],
            schemas: vec!["public".into(), "audit".into()],
            columns: HashMap::new(),
        };
        cache
            .columns
            .insert(column_key("public", "users"), vec![("id".into(), "integer".into()), ("email".into(), "text".into())]);
        cache
    }

    #[test]
    fn completes_tables_keywords_and_columns_of_referenced_tables() {
        let cache = cache();
        let text = "SELECT e FROM users";
        let (items, needs) = cache.complete(&CompletionQuery { text, prefix: "e", qualifier: None, driver: DriverKind::Postgres });
        assert!(needs.is_empty());
        assert_eq!(items[0].label.as_ref(), "email");
        assert!(items.iter().any(|item| item.label.as_ref() == "END" && item.kind == CompletionKind::Keyword));

        let (items, _) = cache.complete(&CompletionQuery { text: "SELECT * FROM us", prefix: "us", qualifier: None, driver: DriverKind::Postgres });
        assert_eq!(items[0].label.as_ref(), "users");
        let audit = items.iter().find(|item| item.label.as_ref() == "user_events").unwrap();
        assert_eq!(audit.insert, "audit.user_events");
        assert_eq!(audit.kind, CompletionKind::View);
    }

    #[test]
    fn resolves_aliases_and_requests_missing_columns() {
        let cache = cache();
        let (items, _) = cache.complete(&CompletionQuery {
            text: "SELECT u. FROM users u",
            prefix: "",
            qualifier: Some("u"),
            driver: DriverKind::Postgres,
        });
        assert_eq!(items.iter().map(|item| item.label.to_string()).collect::<Vec<_>>(), vec!["id", "email"]);

        let (items, needs) = cache.complete(&CompletionQuery {
            text: "SELECT o. FROM \"Orders\" o",
            prefix: "",
            qualifier: Some("o"),
            driver: DriverKind::Postgres,
        });
        assert!(items.is_empty());
        assert!(matches!(&needs[0], CompletionNeed::Columns { table, .. } if table == "Orders"));
    }

    #[test]
    fn quotes_identifiers_that_need_it() {
        assert_eq!(quote_identifier("users", DriverKind::Postgres), "users");
        assert_eq!(quote_identifier("Orders", DriverKind::Postgres), "\"Orders\"");
        assert_eq!(quote_identifier("order", DriverKind::MySql), "`order`");
        assert_eq!(quote_identifier("2fa", DriverKind::MySql), "`2fa`");
    }
}
