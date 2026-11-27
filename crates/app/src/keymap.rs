use gpui::{App, KeyBinding};

use crate::actions::{
    CloseTab, Dismiss, NewConnection, NewQueryTab, NextTab, OpenCommandPalette, OpenGallery, OpenHistory,
    OpenSettingsFile, PreviousTab, Quit, ToggleSidebar, ToggleTheme,
};

const WORKSPACE: Option<&str> = Some("Workspace");

pub fn init(cx: &mut App) {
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
    ]);
}
