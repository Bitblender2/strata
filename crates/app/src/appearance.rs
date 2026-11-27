use gpui::App;
use settings::{AppSettings, ThemeSetting};
use theme::{Appearance, Theme};

pub fn apply(cx: &mut App) {
    let settings = cx.settings().clone();
    let appearance = match settings.theme {
        ThemeSetting::Dark => Appearance::Dark,
        ThemeSetting::Light => Appearance::Light,
    };
    let mut theme = Theme::for_appearance(appearance);
    theme.ui_font = settings.ui_font_family.into();
    theme.mono_font = settings.mono_font_family.into();
    theme::install(cx, theme);
}

pub fn toggle(cx: &mut App) {
    settings::update(cx, |settings| {
        settings.theme = match settings.theme {
            ThemeSetting::Dark => ThemeSetting::Light,
            ThemeSetting::Light => ThemeSetting::Dark,
        };
    });
    apply(cx);
}

pub fn rem_size(cx: &App) -> f32 {
    16. * cx.settings().ui_zoom.clamp(0.75, 1.5)
}
