#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Number,
    Boolean,
    Json,
    Temporal,
    Binary,
    Text,
}

impl ColumnKind {
    pub fn from_type(data_type: &str) -> Self {
        let lowered = data_type.to_ascii_lowercase();
        let base = lowered.split(['(', ' ']).next().unwrap_or_default();
        if lowered.starts_with("tinyint(1)") || matches!(base, "boolean" | "bool") {
            return ColumnKind::Boolean;
        }
        if lowered.ends_with("[]") {
            return ColumnKind::Text;
        }
        match base {
            "smallint" | "integer" | "int" | "bigint" | "tinyint" | "mediumint" | "numeric" | "decimal" | "real"
            | "double" | "float" | "money" | "serial" | "bigserial" | "smallserial" | "int2" | "int4" | "int8"
            | "float4" | "float8" | "year" | "bit" | "oid" => ColumnKind::Number,
            "json" | "jsonb" => ColumnKind::Json,
            "date" | "time" | "timestamp" | "timestamptz" | "datetime" | "interval" | "timetz" => ColumnKind::Temporal,
            "bytea" | "blob" | "tinyblob" | "mediumblob" | "longblob" | "binary" | "varbinary" => ColumnKind::Binary,
            _ => ColumnKind::Text,
        }
    }

    pub fn right_aligned(self) -> bool {
        matches!(self, ColumnKind::Number)
    }
}

#[derive(Clone, Debug)]
pub struct ColumnSpec {
    pub name: String,
    pub data_type: String,
}

#[cfg(test)]
mod tests {
    use super::ColumnKind;

    #[test]
    fn classifies_postgres_and_mysql_types() {
        assert_eq!(ColumnKind::from_type("integer"), ColumnKind::Number);
        assert_eq!(ColumnKind::from_type("bigint unsigned"), ColumnKind::Number);
        assert_eq!(ColumnKind::from_type("numeric(10,2)"), ColumnKind::Number);
        assert_eq!(ColumnKind::from_type("double precision"), ColumnKind::Number);
        assert_eq!(ColumnKind::from_type("tinyint(1)"), ColumnKind::Boolean);
        assert_eq!(ColumnKind::from_type("boolean"), ColumnKind::Boolean);
        assert_eq!(ColumnKind::from_type("jsonb"), ColumnKind::Json);
        assert_eq!(ColumnKind::from_type("timestamp with time zone"), ColumnKind::Temporal);
        assert_eq!(ColumnKind::from_type("datetime(6)"), ColumnKind::Temporal);
        assert_eq!(ColumnKind::from_type("bytea"), ColumnKind::Binary);
        assert_eq!(ColumnKind::from_type("character varying(255)"), ColumnKind::Text);
        assert_eq!(ColumnKind::from_type("integer[]"), ColumnKind::Text);
    }
}
