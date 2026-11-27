use gpui::{App, Menu, MenuItem};

use crate::actions::{
    About, CloseTab, OpenAiSettings, NewConnection, NewQueryTab, NextTab, OpenCommandPalette, OpenGallery, OpenHistory, OpenShortcuts,
    OpenSettingsFile, PreviousTab, Quit, RevealLogs, ToggleSidebar, ToggleTheme,
};

pub fn init(cx: &mut App) {
    cx.set_menus([
        Menu::new("Strata").items([
            MenuItem::action("About Strata", About),
            MenuItem::separator(),
            MenuItem::action("Settings…", OpenSettingsFile),
            MenuItem::action("AI Settings…", OpenAiSettings),
            MenuItem::action("Keyboard Shortcuts", OpenShortcuts),
            MenuItem::action("Reveal Logs in Finder", RevealLogs),
            MenuItem::separator(),
            MenuItem::action("Quit Strata", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Connection", NewConnection),
            MenuItem::action("New Query Tab", NewQueryTab),
            MenuItem::action("Query History", OpenHistory),
            MenuItem::separator(),
            MenuItem::action("Close Tab", CloseTab),
        ]),
        Menu::new("View").items([
            MenuItem::action("Command Palette", OpenCommandPalette),
            MenuItem::separator(),
            MenuItem::action("Toggle Sidebar", ToggleSidebar),
            MenuItem::action("Toggle Light/Dark", ToggleTheme),
            MenuItem::separator(),
            MenuItem::action("Next Tab", NextTab),
            MenuItem::action("Previous Tab", PreviousTab),
            MenuItem::separator(),
            MenuItem::action("UI Gallery", OpenGallery),
        ]),
    ]);
}
