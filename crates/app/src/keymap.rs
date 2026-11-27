use std::rc::Rc;

use gpui::{App, KeyBinding, KeyBindingContextPredicate};
use serde::Deserialize;

use crate::actions::{
    CloseTab, Dismiss, NewConnection, NewQueryTab, NextTab, OpenCommandPalette, OpenGallery, OpenHistory,
    OpenSettingsFile, OpenShortcuts, PreviousTab, Quit, ToggleSidebar, ToggleTheme,
};

const WORKSPACE: Option<&str> = Some("Workspace");

#[derive(Deserialize, Default)]
struct UserKeymap {
    #[serde(default)]
    binding: Vec<UserBinding>,
}

#[derive(Deserialize)]
struct UserBinding {
    keys: String,
    action: String,
    context: Option<String>,
}

pub fn init(cx: &mut App) {
    bind_defaults(cx);
}

fn bind_defaults(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-,", OpenSettingsFile, None),
        KeyBinding::new("cmd-b", ToggleSidebar, WORKSPACE),
        KeyBinding::new("cmd-shift-l", ToggleTheme, WORKSPACE),
        KeyBinding::new("cmd-n", NewConnection, WORKSPACE),
        KeyBinding::new("cmd-t", NewQueryTab, WORKSPACE),
        KeyBinding::new("cmd-shift-g", OpenGallery, WORKSPACE),
        KeyBinding::new("cmd-w", CloseTab, WORKSPACE),
        KeyBinding::new("ctrl-tab", NextTab, WORKSPACE),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, WORKSPACE),
        KeyBinding::new("escape", Dismiss, WORKSPACE),
        KeyBinding::new("cmd-y", OpenHistory, WORKSPACE),
        KeyBinding::new("cmd-shift-p", OpenCommandPalette, WORKSPACE),
        KeyBinding::new("cmd-shift-/", OpenShortcuts, WORKSPACE),
    ]);
}

pub fn load_user_keymap(cx: &mut App) -> Vec<String> {
    let path = paths::keymap_file();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let keymap: UserKeymap = match toml::from_str(&text) {
        Ok(keymap) => keymap,
        Err(error) => return vec![format!("keymap.toml: {error}")],
    };
    let mut problems = Vec::new();
    let mut bindings = Vec::new();
    for entry in keymap.binding {
        let action = match cx.build_action(&entry.action, None) {
            Ok(action) => action,
            Err(_) => {
                problems.push(format!("Unknown action “{}”", entry.action));
                continue;
            }
        };
        let predicate = match entry.context.as_deref().filter(|context| !context.trim().is_empty()) {
            Some(context) => match KeyBindingContextPredicate::parse(context) {
                Ok(predicate) => Some(Rc::new(predicate)),
                Err(error) => {
                    problems.push(format!("Context “{context}”: {error}"));
                    continue;
                }
            },
            None => None,
        };
        match KeyBinding::load(&entry.keys, action, predicate, false, None, cx) {
            Ok(binding) => bindings.push(binding),
            Err(error) => problems.push(format!("Keys “{}”: {error}", entry.keys)),
        }
    }
    cx.bind_keys(bindings);
    problems
}

pub fn reload(cx: &mut App) -> Vec<String> {
    cx.clear_key_bindings();
    crate::rebind_all(cx);
    load_user_keymap(cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_user_keymap_files() {
        let keymap: UserKeymap = toml::from_str(
            "[[binding]]\nkeys = \"cmd-r\"\naction = \"strata::NewQueryTab\"\n\n[[binding]]\nkeys = \"cmd-enter\"\naction = \"sql_editor::RunAll\"\ncontext = \"SqlEditor\"\n",
        )
        .unwrap();
        assert_eq!(keymap.binding.len(), 2);
        assert_eq!(keymap.binding[1].context.as_deref(), Some("SqlEditor"));
        assert!(toml::from_str::<UserKeymap>("").unwrap().binding.is_empty());
    }
}
