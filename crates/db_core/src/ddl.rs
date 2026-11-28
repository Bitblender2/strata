use crate::{ColumnInfo, DriverKind, TableRef};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnDefinition {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub default: Option<String>,
}

impl ColumnDefinition {
    pub fn from_column(column: &ColumnInfo) -> Self {
        Self {
            name: column.name.clone(),
            data_type: column.data_type.clone(),
            nullable: column.nullable,
            default: column.default.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SchemaChange {
    AddColumn { column: ColumnDefinition },
    AlterColumn { original: ColumnInfo, updated: ColumnDefinition },
    DropColumn { name: String },
    AddIndex { name: String, columns: Vec<String>, unique: bool },
    DropIndex { name: String },
}

fn quote(name: &str, driver: DriverKind) -> String {
    match driver {
        DriverKind::Postgres | DriverKind::Sqlite => format!("\"{}\"", name.replace('"', "\"\"")),
        DriverKind::MySql => format!("`{}`", name.replace('`', "``")),
    }
}

fn table_name(table: &TableRef, driver: DriverKind) -> String {
    match table.qualifier {
        Some(qualifier) => format!("{}.{}", quote(qualifier, driver), quote(table.table, driver)),
        None => quote(table.table, driver),
    }
}

fn column_definition(column: &ColumnDefinition, driver: DriverKind, extra: Option<&str>) -> String {
    let mut parts = vec![quote(&column.name, driver), column.data_type.trim().to_string()];
    parts.push(if column.nullable { "NULL".into() } else { "NOT NULL".into() });
    if let Some(default) = column.default.as_deref().map(str::trim).filter(|default| !default.is_empty()) {
        parts.push(format!("DEFAULT {default}"));
    }
    if let Some(extra) = extra.filter(|extra| extra.to_ascii_lowercase().contains("auto_increment")) {
        parts.push(extra.to_ascii_uppercase());
    }
    parts.join(" ")
}

fn normalized_default(default: Option<&str>) -> Option<String> {
    default.map(str::trim).filter(|default| !default.is_empty()).map(str::to_string)
}

pub fn schema_change_sql(change: &SchemaChange, table: &TableRef, driver: DriverKind) -> Vec<String> {
    let name = table_name(table, driver);
    match change {
        SchemaChange::AddColumn { column } => {
            vec![format!("ALTER TABLE {name} ADD COLUMN {}", column_definition(column, driver, None))]
        }
        SchemaChange::DropColumn { name: column } => {
            vec![format!("ALTER TABLE {name} DROP COLUMN {}", quote(column, driver))]
        }
        SchemaChange::AddIndex { name: index, columns, unique } => {
            let unique = if *unique { "UNIQUE " } else { "" };
            let columns = columns.iter().map(|column| quote(column, driver)).collect::<Vec<_>>().join(", ");
            vec![format!("CREATE {unique}INDEX {} ON {name} ({columns})", quote(index, driver))]
        }
        SchemaChange::DropIndex { name: index } => match driver {
            DriverKind::Postgres | DriverKind::Sqlite => {
                let qualified = match table.qualifier {
                    Some(qualifier) => format!("{}.{}", quote(qualifier, driver), quote(index, driver)),
                    None => quote(index, driver),
                };
                vec![format!("DROP INDEX {qualified}")]
            }
            DriverKind::MySql => vec![format!("DROP INDEX {} ON {name}", quote(index, driver))],
        },
        SchemaChange::AlterColumn { original, updated } => alter_column(original, updated, &name, driver),
    }
}

fn alter_column(original: &ColumnInfo, updated: &ColumnDefinition, name: &str, driver: DriverKind) -> Vec<String> {
    let renamed = original.name != updated.name;
    let retyped = original.data_type.trim() != updated.data_type.trim();
    let nullability_changed = original.nullable != updated.nullable;
    let old_default = normalized_default(original.default.as_deref());
    let new_default = normalized_default(updated.default.as_deref());
    let default_changed = old_default != new_default;
    let mut statements = Vec::new();
    match driver {
        DriverKind::Sqlite => {
            if renamed {
                statements.push(format!(
                    "ALTER TABLE {name} RENAME COLUMN {} TO {}",
                    quote(&original.name, driver),
                    quote(&updated.name, driver)
                ));
            }
        }
        DriverKind::Postgres => {
            let column = quote(&updated.name, driver);
            if renamed {
                statements.push(format!(
                    "ALTER TABLE {name} RENAME COLUMN {} TO {column}",
                    quote(&original.name, driver)
                ));
            }
            if retyped {
                let data_type = updated.data_type.trim();
                statements.push(format!("ALTER TABLE {name} ALTER COLUMN {column} TYPE {data_type} USING {column}::{data_type}"));
            }
            if nullability_changed {
                let action = if updated.nullable { "DROP NOT NULL" } else { "SET NOT NULL" };
                statements.push(format!("ALTER TABLE {name} ALTER COLUMN {column} {action}"));
            }
            if default_changed {
                statements.push(match new_default {
                    Some(default) => format!("ALTER TABLE {name} ALTER COLUMN {column} SET DEFAULT {default}"),
                    None => format!("ALTER TABLE {name} ALTER COLUMN {column} DROP DEFAULT"),
                });
            }
        }
        DriverKind::MySql => {
            if renamed || retyped || nullability_changed {
                statements.push(format!(
                    "ALTER TABLE {name} CHANGE COLUMN {} {}",
                    quote(&original.name, driver),
                    column_definition(updated, driver, original.extra.as_deref())
                ));
            } else if default_changed {
                let column = quote(&updated.name, driver);
                statements.push(match new_default {
                    Some(default) => format!("ALTER TABLE {name} ALTER COLUMN {column} SET DEFAULT {default}"),
                    None => format!("ALTER TABLE {name} ALTER COLUMN {column} DROP DEFAULT"),
                });
            }
        }
    }
    statements
}

#[cfg(test)]
mod tests {
    use super::*;

    fn original() -> ColumnInfo {
        ColumnInfo {
            name: "qty".into(),
            data_type: "integer".into(),
            nullable: true,
            default: None,
            is_primary_key: false,
            extra: None,
        }
    }

    fn table() -> TableRef<'static> {
        TableRef {
            qualifier: Some("shop"),
            table: "items",
        }
    }

    #[test]
    fn postgres_alter_column_emits_one_statement_per_change() {
        let updated = ColumnDefinition {
            name: "quantity".into(),
            data_type: "bigint".into(),
            nullable: false,
            default: Some("0".into()),
        };
        let statements = schema_change_sql(&SchemaChange::AlterColumn { original: original(), updated }, &table(), DriverKind::Postgres);
        assert_eq!(
            statements,
            vec![
                "ALTER TABLE \"shop\".\"items\" RENAME COLUMN \"qty\" TO \"quantity\"",
                "ALTER TABLE \"shop\".\"items\" ALTER COLUMN \"quantity\" TYPE bigint USING \"quantity\"::bigint",
                "ALTER TABLE \"shop\".\"items\" ALTER COLUMN \"quantity\" SET NOT NULL",
                "ALTER TABLE \"shop\".\"items\" ALTER COLUMN \"quantity\" SET DEFAULT 0",
            ]
        );
    }

    #[test]
    fn mysql_uses_change_column_and_keeps_auto_increment() {
        let mut column = original();
        column.extra = Some("auto_increment".into());
        let updated = ColumnDefinition {
            name: "qty".into(),
            data_type: "bigint".into(),
            nullable: false,
            default: None,
        };
        let statements = schema_change_sql(&SchemaChange::AlterColumn { original: column, updated }, &table(), DriverKind::MySql);
        assert_eq!(statements, vec!["ALTER TABLE `shop`.`items` CHANGE COLUMN `qty` `qty` bigint NOT NULL AUTO_INCREMENT"]);
    }

    #[test]
    fn unchanged_column_produces_nothing_and_default_only_change_is_small() {
        let unchanged = ColumnDefinition::from_column(&original());
        assert!(schema_change_sql(&SchemaChange::AlterColumn { original: original(), updated: unchanged.clone() }, &table(), DriverKind::MySql).is_empty());
        let with_default = ColumnDefinition {
            default: Some("5".into()),
            ..unchanged
        };
        assert_eq!(
            schema_change_sql(&SchemaChange::AlterColumn { original: original(), updated: with_default }, &table(), DriverKind::MySql),
            vec!["ALTER TABLE `shop`.`items` ALTER COLUMN `qty` SET DEFAULT 5"]
        );
    }

    #[test]
    fn indexes_and_columns() {
        let add = SchemaChange::AddIndex {
            name: "items_name_idx".into(),
            columns: vec!["name".into(), "qty".into()],
            unique: true,
        };
        assert_eq!(
            schema_change_sql(&add, &table(), DriverKind::Postgres),
            vec!["CREATE UNIQUE INDEX \"items_name_idx\" ON \"shop\".\"items\" (\"name\", \"qty\")"]
        );
        assert_eq!(
            schema_change_sql(&SchemaChange::DropIndex { name: "i".into() }, &table(), DriverKind::MySql),
            vec!["DROP INDEX `i` ON `shop`.`items`"]
        );
        assert_eq!(
            schema_change_sql(&SchemaChange::DropIndex { name: "i".into() }, &table(), DriverKind::Postgres),
            vec!["DROP INDEX \"shop\".\"i\""]
        );
        let column = ColumnDefinition {
            name: "note".into(),
            data_type: "varchar(40)".into(),
            nullable: true,
            default: Some("'n/a'".into()),
        };
        assert_eq!(
            schema_change_sql(&SchemaChange::AddColumn { column }, &table(), DriverKind::MySql),
            vec!["ALTER TABLE `shop`.`items` ADD COLUMN `note` varchar(40) NULL DEFAULT 'n/a'"]
        );
    }
}
