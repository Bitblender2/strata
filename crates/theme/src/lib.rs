use gpui::{App, Global, Hsla, SharedString, rgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug)]
pub struct ThemeColors {
    pub background: Hsla,
    pub panel: Hsla,
    pub surface: Hsla,
    pub elevated: Hsla,
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub text_faint: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub on_accent: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    pub selection: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub name: SharedString,
    pub appearance: Appearance,
    pub colors: ThemeColors,
    pub ui_font: SharedString,
    pub mono_font: SharedString,
}

impl Global for Theme {}

fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            name: "Strata Dark".into(),
            appearance: Appearance::Dark,
            colors: ThemeColors {
                background: hex(0x14161b),
                panel: hex(0x1a1d23),
                surface: hex(0x1f232a),
                elevated: hex(0x262b33),
                border: hex(0x2c313a),
                border_subtle: hex(0x22262d),
                text: hex(0xe6e8eb),
                text_muted: hex(0x9aa1ad),
                text_faint: hex(0x646b78),
                accent: hex(0x4f8cff),
                accent_hover: hex(0x6b9fff),
                on_accent: hex(0xffffff),
                hover: hex(0x272c34),
                active: hex(0x303641),
                selection: hex(0x23406f),
                success: hex(0x3fb27f),
                warning: hex(0xd9a441),
                danger: hex(0xe5534b),
            },
            ui_font: ".SystemUIFont".into(),
            mono_font: "Menlo".into(),
        }
    }

    pub fn light() -> Self {
        Self {
            name: "Strata Light".into(),
            appearance: Appearance::Light,
            colors: ThemeColors {
                background: hex(0xffffff),
                panel: hex(0xf5f6f8),
                surface: hex(0xffffff),
                elevated: hex(0xeef0f3),
                border: hex(0xdcdfe5),
                border_subtle: hex(0xebedf0),
                text: hex(0x1c2028),
                text_muted: hex(0x5b6270),
                text_faint: hex(0x9aa0aa),
                accent: hex(0x2f6fed),
                accent_hover: hex(0x4a82f0),
                on_accent: hex(0xffffff),
                hover: hex(0xeceef2),
                active: hex(0xe2e5ea),
                selection: hex(0xd3e1fd),
                success: hex(0x1f9d63),
                warning: hex(0xb7801a),
                danger: hex(0xd23b33),
            },
            ui_font: ".SystemUIFont".into(),
            mono_font: "Menlo".into(),
        }
    }

    pub fn for_appearance(appearance: Appearance) -> Self {
        match appearance {
            Appearance::Dark => Self::dark(),
            Appearance::Light => Self::light(),
        }
    }
}

pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}

pub fn install(cx: &mut App, theme: Theme) {
    cx.set_global(theme);
    cx.refresh_windows();
}
