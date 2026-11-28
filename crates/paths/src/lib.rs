use std::path::PathBuf;
use std::sync::OnceLock;

const APP_DIR_NAME: &str = "Strata";
const HOME_OVERRIDE_VAR: &str = "STRATA_HOME";

fn home_override() -> Option<PathBuf> {
    std::env::var_os(HOME_OVERRIDE_VAR).map(PathBuf::from)
}

pub fn config_dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        home_override().unwrap_or_else(|| {
            dirs::config_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join(APP_DIR_NAME)
        })
    })
}

pub fn logs_dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| match home_override() {
        Some(home) => home.join("logs"),
        None if cfg!(target_os = "macos") => dirs::home_dir()
            .map(|home| home.join("Library").join("Logs").join(APP_DIR_NAME))
            .unwrap_or_else(|| config_dir().join("logs")),
        None => config_dir().join("logs"),
    })
}

pub fn settings_file() -> PathBuf {
    config_dir().join("settings.toml")
}

pub fn crashes_dir() -> PathBuf {
    config_dir().join("crashes")
}

pub fn keymap_file() -> PathBuf {
    config_dir().join("keymap.toml")
}

pub fn database_file() -> PathBuf {
    config_dir().join("strata.db")
}
