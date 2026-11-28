mod actions;
mod app_state;
mod appearance;
mod assistant;
mod backup;
mod brand;
mod command_palette;
mod connection_form;
mod connections;
mod crashes;
mod diagram;
mod explorer;
mod history_view;
mod keymap;
mod logging;
mod mcp;
mod menus;
mod query;
mod server_view;
mod shortcuts_view;
mod table_view;
mod updates;
mod workspace;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px, size};

use crate::actions::{OpenSettingsFile, Quit, RevealLogs};
use crate::workspace::Workspace;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("mcp") {
        let _log_guard = logging::init();
        if let Err(error) = mcp::run(&args) {
            eprintln!("strata mcp: {error:#}");
            std::process::exit(1);
        }
        return;
    }
    let _log_guard = logging::init();
    tracing::info!("starting Strata {}", env!("CARGO_PKG_VERSION"));

    gpui_platform::application().run(|cx: &mut App| {
        if let Err(error) = app_state::init(cx) {
            tracing::error!("startup failed: {error:#}");
            cx.quit();
            return;
        }
        settings::init(cx, appearance::apply);
        appearance::apply(cx);
        rebind_all(cx);
        for problem in keymap::load_user_keymap(cx) {
            tracing::warn!("{problem}");
        }
        menus::init(cx);
        register_global_actions(cx);
        open_main_window(cx);
        cx.activate(true);
    });
}

pub fn rebind_all(cx: &mut App) {
    ui::init(cx);
    connection_form::bind_keys(cx);
    grid::bind_keys(cx);
    editor::bind_keys(cx);
    query::bind_keys(cx);
    table_view::bind_keys(cx);
    command_palette::bind_keys(cx);
    keymap::init(cx);
}

fn register_global_actions(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &OpenSettingsFile, cx| cx.open_with_system(&paths::settings_file()));
    cx.on_action(|_: &RevealLogs, cx| cx.reveal_path(paths::logs_dir()));
}

fn open_main_window(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Strata".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(12.), px(12.))),
        }),
        ..Default::default()
    };

    if let Err(error) = cx.open_window(options, |window, cx| cx.new(|cx| Workspace::new(window, cx))) {
        tracing::error!("could not open the main window: {error:#}");
        cx.quit();
        return;
    }

    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}
