use std::fmt;

use serde::{Deserialize, Serialize};

pub type ConnectionId = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DriverKind {
    Postgres,
    MySql,
    Sqlite,
}

impl DriverKind {
    pub const ALL: [DriverKind; 3] = [DriverKind::Postgres, DriverKind::MySql, DriverKind::Sqlite];

    pub fn label(self) -> &'static str {
        match self {
            DriverKind::Postgres => "PostgreSQL",
            DriverKind::MySql => "MySQL",
            DriverKind::Sqlite => "SQLite",
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            DriverKind::Postgres => 5432,
            DriverKind::MySql => 3306,
            DriverKind::Sqlite => 0,
        }
    }

    pub fn default_user(self) -> &'static str {
        match self {
            DriverKind::Postgres => "postgres",
            DriverKind::MySql => "root",
            DriverKind::Sqlite => "",
        }
    }

    pub fn is_file_based(self) -> bool {
        matches!(self, DriverKind::Sqlite)
    }

    pub fn has_schemas(self) -> bool {
        matches!(self, DriverKind::Postgres)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            DriverKind::Postgres => "postgres",
            DriverKind::MySql => "mysql",
            DriverKind::Sqlite => "sqlite",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "postgres" => Some(DriverKind::Postgres),
            "mysql" => Some(DriverKind::MySql),
            "sqlite" => Some(DriverKind::Sqlite),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SslMode {
    Disable,
    #[default]
    Prefer,
    Require,
    VerifyCa,
    VerifyFull,
}

impl SslMode {
    pub const ALL: [SslMode; 5] = [SslMode::Disable, SslMode::Prefer, SslMode::Require, SslMode::VerifyCa, SslMode::VerifyFull];

    pub fn label(self) -> &'static str {
        match self {
            SslMode::Disable => "Disable",
            SslMode::Prefer => "Prefer",
            SslMode::Require => "Require",
            SslMode::VerifyCa => "Verify CA",
            SslMode::VerifyFull => "Verify full",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SslMode::Disable => "disable",
            SslMode::Prefer => "prefer",
            SslMode::Require => "require",
            SslMode::VerifyCa => "verify-ca",
            SslMode::VerifyFull => "verify-full",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "disable" => SslMode::Disable,
            "require" => SslMode::Require,
            "verify-ca" => SslMode::VerifyCa,
            "verify-full" => SslMode::VerifyFull,
            _ => SslMode::Prefer,
        }
    }

    pub fn verifies(self) -> bool {
        matches!(self, SslMode::VerifyCa | SslMode::VerifyFull)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum AiAccess {
    Off,
    SchemaOnly,
    #[default]
    ReadData,
    ProposeChanges,
}

impl AiAccess {
    pub const ALL: [AiAccess; 4] = [AiAccess::Off, AiAccess::SchemaOnly, AiAccess::ReadData, AiAccess::ProposeChanges];

    pub fn label(self) -> &'static str {
        match self {
            AiAccess::Off => "Off",
            AiAccess::SchemaOnly => "Schema only",
            AiAccess::ReadData => "Read data",
            AiAccess::ProposeChanges => "Read + propose changes",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            AiAccess::Off => "off",
            AiAccess::SchemaOnly => "schema",
            AiAccess::ReadData => "read",
            AiAccess::ProposeChanges => "propose",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "off" => AiAccess::Off,
            "schema" => AiAccess::SchemaOnly,
            "propose" => AiAccess::ProposeChanges,
            _ => AiAccess::ReadData,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub key_path: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TlsFiles {
    pub ca_path: Option<String>,
    pub cert_path: Option<String>,
    pub key_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionConfig {
    pub id: ConnectionId,
    pub name: String,
    pub driver: DriverKind,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub database: Option<String>,
    pub ssl_mode: SslMode,
    pub read_only: bool,
    pub is_production: bool,
    pub ssh: Option<SshConfig>,
    pub tls: TlsFiles,
    pub ai_access: AiAccess,
}

impl ConnectionConfig {
    pub fn new(id: ConnectionId, driver: DriverKind) -> Self {
        Self {
            id,
            name: String::new(),
            driver,
            host: "localhost".into(),
            port: driver.default_port(),
            username: driver.default_user().into(),
            database: None,
            ssl_mode: SslMode::Prefer,
            read_only: false,
            is_production: false,
            ssh: None,
            tls: TlsFiles::default(),
            ai_access: AiAccess::ReadData,
        }
    }

    pub fn display_name(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }
        if self.driver.is_file_based() {
            return std::path::Path::new(&self.host)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.host.clone());
        }
        format!("{}@{}", self.username, self.host)
    }

    pub fn effective_ai_access(&self) -> AiAccess {
        if self.is_production || self.read_only {
            self.ai_access.min(AiAccess::ReadData)
        } else {
            self.ai_access
        }
    }

    pub fn address(&self) -> String {
        if self.driver.is_file_based() {
            return self.host.clone();
        }
        match &self.ssh {
            Some(ssh) => format!("{}:{} via {}", self.host, self.port, ssh.host),
            None => format!("{}:{}", self.host, self.port),
        }
    }
}

impl fmt::Display for ConnectionConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} ({} {})", self.display_name(), self.driver.label(), self.address())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_and_read_only_cap_ai_access() {
        let mut config = ConnectionConfig::new("x".into(), DriverKind::Postgres);
        config.ai_access = AiAccess::ProposeChanges;
        assert_eq!(config.effective_ai_access(), AiAccess::ProposeChanges);
        config.is_production = true;
        assert_eq!(config.effective_ai_access(), AiAccess::ReadData);
        config.ai_access = AiAccess::SchemaOnly;
        assert_eq!(config.effective_ai_access(), AiAccess::SchemaOnly);
        config.is_production = false;
        config.read_only = true;
        config.ai_access = AiAccess::ProposeChanges;
        assert_eq!(config.effective_ai_access(), AiAccess::ReadData);
        for access in AiAccess::ALL {
            assert_eq!(AiAccess::parse(access.as_str()), access);
        }
    }
}
