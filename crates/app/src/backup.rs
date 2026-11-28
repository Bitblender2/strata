use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail};
use db_core::{ConnectionConfig, DriverKind, SslMode};

#[derive(Debug, PartialEq, Eq)]
pub struct ToolCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub stdin_file: Option<PathBuf>,
}

pub struct Endpoint {
    pub host: String,
    pub port: u16,
}

fn candidate_directories() -> Vec<PathBuf> {
    let mut directories: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    for fixed in ["/opt/homebrew/bin", "/usr/local/bin", "/opt/homebrew/opt/mysql-client/bin", "/usr/local/opt/mysql-client/bin"] {
        directories.push(PathBuf::from(fixed));
    }
    for pattern_root in ["/Library/PostgreSQL", "/Applications/Postgres.app/Contents/Versions", "/opt/homebrew/opt"] {
        if let Ok(entries) = std::fs::read_dir(pattern_root) {
            let mut versions: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| pattern_root != "/opt/homebrew/opt" || name.starts_with("postgresql") || name.starts_with("libpq"))
                })
                .collect();
            versions.sort();
            versions.reverse();
            directories.extend(versions.into_iter().map(|version| version.join("bin")));
        }
    }
    directories
}

pub fn find_tool(name: &str) -> Option<PathBuf> {
    candidate_directories().into_iter().map(|directory| directory.join(name)).find(|path| path.is_file())
}

fn require_tool(name: &str) -> Result<PathBuf> {
    find_tool(name).with_context(|| format!("{name} was not found. Install the database client tools (for example `brew install libpq` or `brew install mysql-client`)."))
}

fn postgres_env(config: &ConnectionConfig, password: Option<&str>) -> Vec<(String, String)> {
    let mut env = vec![("PGSSLMODE".to_string(), config.ssl_mode.as_str().to_string()), ("PGAPPNAME".into(), "Strata".into())];
    if let Some(password) = password.filter(|password| !password.is_empty()) {
        env.push(("PGPASSWORD".into(), password.to_string()));
    }
    for (variable, value) in [("PGSSLROOTCERT", &config.tls.ca_path), ("PGSSLCERT", &config.tls.cert_path), ("PGSSLKEY", &config.tls.key_path)] {
        if let Some(value) = value.as_ref().filter(|value| !value.is_empty()) {
            env.push((variable.into(), value.clone()));
        }
    }
    env
}

fn mysql_args(config: &ConnectionConfig, endpoint: &Endpoint) -> Vec<String> {
    let ssl_mode = match config.ssl_mode {
        SslMode::Disable => "DISABLED",
        SslMode::Prefer => "PREFERRED",
        SslMode::Require => "REQUIRED",
        SslMode::VerifyCa => "VERIFY_CA",
        SslMode::VerifyFull => "VERIFY_IDENTITY",
    };
    let mut args = vec![
        format!("--host={}", endpoint.host),
        format!("--port={}", endpoint.port),
        format!("--user={}", config.username),
        "--protocol=TCP".into(),
        format!("--ssl-mode={ssl_mode}"),
    ];
    if let Some(ca) = config.tls.ca_path.as_ref().filter(|path| !path.is_empty()) {
        args.push(format!("--ssl-ca={ca}"));
    }
    args
}

fn mysql_env(password: Option<&str>) -> Vec<(String, String)> {
    password
        .filter(|password| !password.is_empty())
        .map(|password| vec![("MYSQL_PWD".to_string(), password.to_string())])
        .unwrap_or_default()
}

fn is_custom_format(path: &Path) -> bool {
    matches!(path.extension().and_then(|extension| extension.to_str()), Some("dump" | "backup" | "pgdump"))
}

pub fn backup_command(config: &ConnectionConfig, endpoint: &Endpoint, database: &str, password: Option<&str>, path: &Path) -> Result<ToolCommand> {
    match config.driver {
        DriverKind::Postgres => {
            let format = if is_custom_format(path) { "--format=custom" } else { "--format=plain" };
            Ok(ToolCommand {
                program: require_tool("pg_dump")?,
                args: vec![
                    format.into(),
                    "--no-password".into(),
                    format!("--host={}", endpoint.host),
                    format!("--port={}", endpoint.port),
                    format!("--username={}", config.username),
                    format!("--file={}", path.display()),
                    format!("--dbname={database}"),
                ],
                env: postgres_env(config, password),
                stdin_file: None,
            })
        }
        DriverKind::MySql => {
            let mut args = mysql_args(config, endpoint);
            args.extend([
                "--single-transaction".to_string(),
                "--routines".into(),
                "--triggers".into(),
                "--events".into(),
                format!("--result-file={}", path.display()),
                "--databases".into(),
                database.to_string(),
            ]);
            Ok(ToolCommand {
                program: require_tool("mysqldump")?,
                args,
                env: mysql_env(password),
                stdin_file: None,
            })
        }
        DriverKind::Sqlite => bail!("SQLite backups copy the file directly"),
    }
}

pub fn restore_command(config: &ConnectionConfig, endpoint: &Endpoint, database: &str, password: Option<&str>, path: &Path) -> Result<ToolCommand> {
    match config.driver {
        DriverKind::Postgres if is_custom_format(path) => Ok(ToolCommand {
            program: require_tool("pg_restore")?,
            args: vec![
                "--no-password".into(),
                "--no-owner".into(),
                "--exit-on-error".into(),
                format!("--host={}", endpoint.host),
                format!("--port={}", endpoint.port),
                format!("--username={}", config.username),
                format!("--dbname={database}"),
                path.display().to_string(),
            ],
            env: postgres_env(config, password),
            stdin_file: None,
        }),
        DriverKind::Postgres => Ok(ToolCommand {
            program: require_tool("psql")?,
            args: vec![
                "--no-password".into(),
                "--quiet".into(),
                "--set=ON_ERROR_STOP=1".into(),
                format!("--host={}", endpoint.host),
                format!("--port={}", endpoint.port),
                format!("--username={}", config.username),
                format!("--dbname={database}"),
                format!("--file={}", path.display()),
            ],
            env: postgres_env(config, password),
            stdin_file: None,
        }),
        DriverKind::MySql => {
            let mut args = mysql_args(config, endpoint);
            args.push(database.to_string());
            Ok(ToolCommand {
                program: require_tool("mysql")?,
                args,
                env: mysql_env(password),
                stdin_file: Some(path.to_path_buf()),
            })
        }
        DriverKind::Sqlite => bail!("Restore a SQLite database by opening the backup file as a connection"),
    }
}

pub fn run(command: &ToolCommand) -> Result<()> {
    let mut process = Command::new(&command.program);
    process.args(&command.args).stdout(Stdio::null()).stderr(Stdio::piped());
    for (key, value) in &command.env {
        process.env(key, value);
    }
    match &command.stdin_file {
        Some(path) => {
            let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
            process.stdin(file);
        }
        None => {
            process.stdin(Stdio::null());
        }
    }
    let output = process.output().with_context(|| format!("running {}", command.program.display()))?;
    if output.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&output.stderr);
    let message = message.lines().filter(|line| !line.trim().is_empty()).take(6).collect::<Vec<_>>().join("\n");
    bail!(
        "{} failed ({}): {}",
        command.program.file_name().and_then(|name| name.to_str()).unwrap_or("tool"),
        output.status,
        if message.is_empty() { "no details" } else { &message }
    )
}

pub fn sqlite_backup_sql(path: &Path) -> String {
    format!("VACUUM INTO '{}'", path.display().to_string().replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(driver: DriverKind) -> ConnectionConfig {
        let mut config = ConnectionConfig::new("x".into(), driver);
        config.username = "admin".into();
        config
    }

    #[test]
    fn postgres_backup_uses_password_env_and_picks_format() {
        if find_tool("pg_dump").is_none() {
            return;
        }
        let endpoint = Endpoint { host: "127.0.0.1".into(), port: 6543 };
        let command = backup_command(&config(DriverKind::Postgres), &endpoint, "shop", Some("s3cret"), Path::new("/tmp/shop.dump")).unwrap();
        assert!(command.args.contains(&"--format=custom".to_string()));
        assert!(command.args.contains(&"--port=6543".to_string()));
        assert!(command.args.contains(&"--dbname=shop".to_string()));
        assert!(command.env.contains(&("PGPASSWORD".to_string(), "s3cret".to_string())));
        assert!(!command.args.iter().any(|argument| argument.contains("s3cret")));
        let plain = restore_command(&config(DriverKind::Postgres), &endpoint, "shop", None, Path::new("/tmp/shop.sql")).unwrap();
        assert!(plain.program.ends_with("psql"));
        assert!(plain.args.contains(&"--set=ON_ERROR_STOP=1".to_string()));
    }

    #[test]
    fn mysql_restore_streams_the_file_on_stdin() {
        if find_tool("mysql").is_none() {
            return;
        }
        let endpoint = Endpoint { host: "localhost".into(), port: 3306 };
        let command = restore_command(&config(DriverKind::MySql), &endpoint, "shop", Some("pw"), Path::new("/tmp/shop.sql")).unwrap();
        assert_eq!(command.stdin_file.as_deref(), Some(Path::new("/tmp/shop.sql")));
        assert_eq!(command.args.last().unwrap(), "shop");
        assert!(command.env.contains(&("MYSQL_PWD".to_string(), "pw".to_string())));
    }

    #[test]
    fn sqlite_backup_quotes_the_path() {
        assert_eq!(sqlite_backup_sql(Path::new("/tmp/it's.db")), "VACUUM INTO '/tmp/it''s.db'");
    }

    #[test]
    fn real_postgres_round_trip() {
        let Ok(password) = std::env::var("STRATA_TEST_PG_PASSWORD") else { return };
        if find_tool("pg_dump").is_none() {
            return;
        }
        let mut config = config(DriverKind::Postgres);
        config.username = "postgres".into();
        config.ssl_mode = SslMode::Disable;
        let endpoint = Endpoint { host: "localhost".into(), port: 5432 };
        let path = std::env::temp_dir().join(format!("strata-backup-{}.sql", std::process::id()));
        let command = backup_command(&config, &endpoint, "postgres", Some(&password), &path).unwrap();
        run(&command).unwrap();
        let dump = std::fs::read_to_string(&path).unwrap();
        assert!(dump.contains("PostgreSQL database dump"));
        std::fs::remove_file(&path).ok();
    }
}
