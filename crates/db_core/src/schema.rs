#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerInfo {
    pub version: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjectKind {
    Table,
    View,
    MaterializedView,
    ForeignTable,
    Function,
    Procedure,
}

impl ObjectKind {
    pub fn is_relation(self) -> bool {
        matches!(
            self,
            ObjectKind::Table | ObjectKind::View | ObjectKind::MaterializedView | ObjectKind::ForeignTable
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            ObjectKind::Table => "table",
            ObjectKind::View => "view",
            ObjectKind::MaterializedView => "materialized view",
            ObjectKind::ForeignTable => "foreign table",
            ObjectKind::Function => "function",
            ObjectKind::Procedure => "procedure",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbObject {
    pub name: String,
    pub kind: ObjectKind,
    pub signature: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnInfo {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub default: Option<String>,
    pub is_primary_key: bool,
    pub extra: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexInfo {
    pub name: String,
    pub columns: String,
    pub is_unique: bool,
    pub is_primary: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignKeyInfo {
    pub name: String,
    pub columns: String,
    pub referenced_schema: Option<String>,
    pub referenced_table: String,
    pub referenced_columns: String,
}

impl ForeignKeyInfo {
    pub fn column_list(&self) -> Vec<String> {
        split_list(&self.columns)
    }

    pub fn referenced_column_list(&self) -> Vec<String> {
        split_list(&self.referenced_columns)
    }

    pub fn referenced_display(&self) -> String {
        match &self.referenced_schema {
            Some(schema) => format!("{schema}.{}", self.referenced_table),
            None => self.referenced_table.clone(),
        }
    }
}

fn split_list(text: &str) -> Vec<String> {
    text.split(", ").map(str::to_string).filter(|part| !part.is_empty()).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerInfo {
    pub name: String,
    pub definition: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableDetails {
    pub columns: Vec<ColumnInfo>,
    pub indexes: Vec<IndexInfo>,
    pub foreign_keys: Vec<ForeignKeyInfo>,
    pub triggers: Vec<TriggerInfo>,
    pub estimated_rows: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

impl SortDirection {
    pub fn sql(self) -> &'static str {
        match self {
            SortDirection::Ascending => "ASC",
            SortDirection::Descending => "DESC",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortOrder {
    pub column: String,
    pub direction: SortDirection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRequest {
    pub limit: u32,
    pub offset: u64,
    pub sort: Option<SortOrder>,
    pub filters: Vec<crate::Filter>,
    pub search: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowPage {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub has_more: bool,
}

pub const MAX_CELL_CHARS: u32 = 2000;

pub fn order_columns(columns: &[ColumnInfo], sort: Option<&SortOrder>) -> Vec<(String, SortDirection)> {
    if let Some(sort) = sort.filter(|sort| columns.iter().any(|column| column.name == sort.column)) {
        return vec![(sort.column.clone(), sort.direction)];
    }
    columns
        .iter()
        .filter(|column| column.is_primary_key)
        .map(|column| (column.name.clone(), SortDirection::Ascending))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, is_primary_key: bool) -> ColumnInfo {
        ColumnInfo {
            name: name.into(),
            data_type: "int".into(),
            nullable: false,
            default: None,
            is_primary_key,
            extra: None,
        }
    }

    #[test]
    fn orders_by_primary_key_unless_sorted() {
        let columns = vec![column("id", true), column("name", false)];
        assert_eq!(order_columns(&columns, None), vec![("id".into(), SortDirection::Ascending)]);
        let sort = SortOrder {
            column: "name".into(),
            direction: SortDirection::Descending,
        };
        assert_eq!(order_columns(&columns, Some(&sort)), vec![("name".into(), SortDirection::Descending)]);
        let unknown = SortOrder {
            column: "missing".into(),
            direction: SortDirection::Descending,
        };
        assert_eq!(order_columns(&columns, Some(&unknown)), vec![("id".into(), SortDirection::Ascending)]);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerActivity {
    pub sessions: RowPage,
    pub locks: Option<RowPage>,
}
