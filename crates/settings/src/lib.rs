use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result};
use gpui::{App, Global};
use serde::{Deserialize, Serialize};

const WATCH_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeSetting {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub temperature: f32,
    pub azure_api_version: String,
    pub max_context_chars: usize,
    pub agent_can_query: bool,
    pub max_agent_steps: u32,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            provider: "openai".into(),
            base_url: "https://api.openai.com/v1".into(),
            model: String::new(),
            temperature: 0.2,
            azure_api_version: "2024-10-21".into(),
            max_context_chars: 12_000,
            agent_can_query: true,
            max_agent_steps: 8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeSetting,
    pub ui_font_family: String,
    pub ui_zoom: f32,
    pub mono_font_family: String,
    pub mono_font_size: f32,
    pub query_row_limit: u32,
    pub confirm_destructive_queries: bool,
    pub check_for_updates: bool,
    pub ai: AiSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeSetting::Dark,
            ui_font_family: ".SystemUIFont".into(),
            ui_zoom: 1.,
            mono_font_family: "Menlo".into(),
            mono_font_size: 13.,
            query_row_limit: 500,
            confirm_destructive_queries: true,
            check_for_updates: true,
            ai: AiSettings::default(),
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Result<Self> {
        toml::from_str(text).context("invalid settings.toml")
    }

    pub fn to_toml(&self) -> Result<String> {
        toml::to_string_pretty(self).context("could not serialize settings")
    }

    pub fn load_or_create(path: &Path) -> Result<Self> {
        if !path.exists() {
            let defaults = Self::default();
            defaults.save(path)?;
            return Ok(defaults);
        }
        let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&text)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.to_toml()?).with_context(|| format!("writing {}", path.display()))
    }
}

pub struct SettingsStore {
    path: PathBuf,
    current: Settings,
    last_modified: Option<SystemTime>,
}

impl Global for SettingsStore {}

fn modified_time(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

impl SettingsStore {
    fn load(path: PathBuf) -> Self {
        let current = Settings::load_or_create(&path).unwrap_or_else(|error| {
            tracing::warn!("using default settings: {error:#}");
            Settings::default()
        });
        let last_modified = modified_time(&path);
        Self {
            path,
            current,
            last_modified,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn reload_if_changed(&mut self) -> bool {
        let modified = modified_time(&self.path);
        if modified == self.last_modified {
            return false;
        }
        self.last_modified = modified;
        match fs::read_to_string(&self.path).map_err(anyhow::Error::from).and_then(|text| Settings::parse(&text)) {
            Ok(settings) if settings != self.current => {
                self.current = settings;
                true
            }
            Ok(_) => false,
            Err(error) => {
                tracing::warn!("ignoring settings change: {error:#}");
                false
            }
        }
    }
}

pub trait AppSettings {
    fn settings(&self) -> &Settings;
}

impl AppSettings for App {
    fn settings(&self) -> &Settings {
        &self.global::<SettingsStore>().current
    }
}

pub fn init(cx: &mut App, on_change: impl Fn(&mut App) + 'static) {
    cx.set_global(SettingsStore::load(paths::settings_file()));
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(WATCH_INTERVAL).await;
            let changed = cx.update(|cx| cx.global_mut::<SettingsStore>().reload_if_changed());
            if changed {
                tracing::info!("settings reloaded");
                cx.update(|cx| on_change(cx));
            }
        }
    })
    .detach();
}

pub fn update(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let store = cx.global_mut::<SettingsStore>();
    change(&mut store.current);
    match store.current.save(&store.path) {
        Ok(()) => store.last_modified = modified_time(&store.path),
        Err(error) => tracing::error!("could not save settings: {error:#}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let settings = Settings::parse("theme = \"light\"").unwrap();
        assert_eq!(settings.theme, ThemeSetting::Light);
        assert_eq!(settings.query_row_limit, Settings::default().query_row_limit);
    }

    #[test]
    fn round_trips_through_toml() {
        let mut settings = Settings {
            ui_zoom: 1.25,
            ..Settings::default()
        };
        settings.ai.model = "gpt-4o-mini".into();
        settings.ai.provider = "openrouter".into();
        let parsed = Settings::parse(&settings.to_toml().unwrap()).unwrap();
        assert_eq!(parsed, settings);
    }
}
