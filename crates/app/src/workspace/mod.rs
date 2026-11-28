mod content;
mod gallery;
mod notices;
mod onboarding;
mod overlays;
mod session;
mod sidebar;
mod tabs;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, MouseButton, MouseMoveEvent, MouseUpEvent, Subscription, Window,
    div, prelude::*, px,
};
use theme::ActiveTheme;
use ui::{TextInputEvent, ToastKind};

use crate::actions::{
    About, CloseTab, Dismiss, OpenAiSettings, NewConnection, NewQueryTab, NextTab, OpenCommandPalette, OpenGallery, OpenHistory, OpenShortcuts,
    OpenSettingsFile, PreviousTab, Quit, RevealLogs, ToggleSidebar, ToggleTheme,
};
use crate::command_palette::{Command, CommandPalette, PaletteEvent};
use crate::history_view::{HistoryEvent, HistoryView};
use crate::query::{QueryTab, QueryTabEvent, QueryTabOptions};
use crate::diagram::{DiagramEvent, DiagramView};
use crate::server_view::{ServerSection, ServerView, ServerViewEvent};
use crate::connection_form::{ConnectionForm, ConnectionFormEvent};
use crate::explorer::{Explorer, ExplorerEvent, NewQueryRequest, TableTarget};
use crate::table_view::{TableView, TableViewEvent};
use crate::{app_state, appearance, explorer};

use gallery::GalleryState;
use notices::Notice;
use overlays::{ModalKind, ToastItem};
use tabs::{TabContextMenu, TabItem, TabKind};

const SIDEBAR_WIDTH_KEY: &str = "workspace.sidebar_width";
const SIDEBAR_VISIBLE_KEY: &str = "workspace.sidebar_visible";
const DEFAULT_SIDEBAR_WIDTH: f32 = 260.;
const MIN_SIDEBAR_WIDTH: f32 = 180.;
const MAX_SIDEBAR_WIDTH: f32 = 520.;
const TITLE_BAR_HEIGHT: f32 = 38.;
const TRAFFIC_LIGHT_INSET: f32 = 80.;

pub struct Workspace {
    focus_handle: FocusHandle,
    sidebar_visible: bool,
    sidebar_width: f32,
    resizing_sidebar: bool,
    explorer: Entity<Explorer>,
    tabs: Vec<TabItem>,
    active_tab: usize,
    next_query_number: usize,
    tab_context_menu: Option<TabContextMenu>,
    modal: Option<ModalKind>,
    toasts: Vec<ToastItem>,
    next_toast_id: usize,
    gallery: GalleryState,
    history: Option<Entity<HistoryView>>,
    palette: Option<Entity<CommandPalette>>,
    notices: Vec<Notice>,
    ran_query: bool,
    onboarding_dismissed: bool,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let sidebar_width = app_state::load_value(cx, SIDEBAR_WIDTH_KEY)
            .and_then(|value| value.parse::<f32>().ok())
            .map(|width| width.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH))
            .unwrap_or(DEFAULT_SIDEBAR_WIDTH);
        let sidebar_visible = app_state::load_value(cx, SIDEBAR_VISIBLE_KEY).is_none_or(|value| value != "false");

        let explorer = explorer::new(cx);
        let gallery = GalleryState::new(cx);

        let subscriptions = vec![
            cx.subscribe_in(&explorer, window, Self::handle_explorer_event),
            cx.observe(&explorer, |_, _, cx| cx.notify()),
            cx.subscribe(&gallery.input, |this, _, event: &TextInputEvent, cx| match event {
                TextInputEvent::Changed(text) => {
                    this.gallery.echo = text.clone();
                    cx.notify();
                }
                TextInputEvent::Submitted(text) if !text.is_empty() => {
                    this.show_toast(ui::ToastKind::Success, format!("Submitted “{text}”"), cx);
                }
                _ => {}
            }),
        ];

        let mut workspace = Self {
            focus_handle,
            sidebar_visible,
            sidebar_width,
            resizing_sidebar: false,
            explorer,
            tabs: vec![TabItem { kind: TabKind::Welcome }],
            active_tab: 0,
            next_query_number: 1,
            tab_context_menu: None,
            modal: None,
            toasts: Vec::new(),
            next_toast_id: 0,
            gallery,
            history: None,
            palette: None,
            notices: Vec::new(),
            ran_query: app_state::load_value(cx, onboarding::RAN_QUERY_KEY).is_some(),
            onboarding_dismissed: app_state::load_value(cx, onboarding::DISMISSED_KEY).is_some(),
            _subscriptions: subscriptions,
        };
        workspace.collect_startup_notices(cx);
        workspace.restore_session(window, cx);
        workspace._subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.save_session(cx);
            }
        }));
        workspace._subscriptions.push(cx.on_app_quit(|this, cx| {
            this.save_session(cx);
            async {}
        }));
        workspace
    }

    fn toggle_sidebar(&mut self, _: &ToggleSidebar, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_visible = !self.sidebar_visible;
        app_state::save_value(cx, SIDEBAR_VISIBLE_KEY, self.sidebar_visible.to_string());
        cx.notify();
    }

    fn toggle_theme(&mut self, _: &ToggleTheme, _: &mut Window, cx: &mut Context<Self>) {
        appearance::toggle(cx);
    }

    fn new_connection(&mut self, _: &NewConnection, window: &mut Window, cx: &mut Context<Self>) {
        self.open_connection_form(None, window, cx);
    }

    fn open_connection_form(&mut self, existing: Option<db_core::ConnectionConfig>, window: &mut Window, cx: &mut Context<Self>) {
        let key: gpui::SharedString = match &existing {
            Some(config) => format!("connection-form:{}", config.id).into(),
            None => "connection-form:new".into(),
        };
        if self.focus_tab_with_key(&key, cx) {
            return;
        }
        let title: gpui::SharedString = match &existing {
            Some(config) => format!("Edit {}", config.display_name()).into(),
            None => "New Connection".into(),
        };
        let form = cx.new(|cx| ConnectionForm::new(existing, window, cx));
        let tab_key = key.clone();
        self._subscriptions.push(cx.subscribe(&form, move |this, _, event: &ConnectionFormEvent, cx| {
            this.handle_form_event(&tab_key, event, cx);
        }));
        self.open_tab(TabKind::ConnectionForm { key, title, form }, cx);
    }

    fn handle_form_event(&mut self, tab_key: &str, event: &ConnectionFormEvent, cx: &mut Context<Self>) {
        match event {
            ConnectionFormEvent::Saved { config, connect } => {
                let id = config.id.clone();
                let connect = *connect;
                self.explorer.update(cx, |explorer, cx| {
                    explorer.reload_connections(cx);
                    if connect {
                        explorer.connect_and_expand(&id, cx);
                    }
                });
                self.close_tab_with_key(tab_key, cx);
                self.show_toast(ToastKind::Success, format!("Saved {}", config.display_name()), cx);
            }
            ConnectionFormEvent::Cancelled => self.close_tab_with_key(tab_key, cx),
        }
    }

    fn handle_explorer_event(
        &mut self,
        _: &Entity<Explorer>,
        event: &ExplorerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ExplorerEvent::NewConnection => self.open_connection_form(None, window, cx),
            ExplorerEvent::OpenServer { connection_id, roles } => self.open_server(connection_id.clone(), *roles, cx),
            ExplorerEvent::Backup { connection_id, database, restore } => self.choose_backup_file(connection_id.clone(), database.clone(), *restore, cx),
            ExplorerEvent::OpenDiagram { connection_id, database, schema } => {
                self.open_diagram(connection_id.clone(), database.clone(), schema.clone(), cx)
            }
            ExplorerEvent::NewQuery(NewQueryRequest { connection_id, database, sql, run }) => {
                let title = sql.as_ref().map(|_| gpui::SharedString::from("Select"));
                self.open_query(title, Some(connection_id.clone()), sql.clone().unwrap_or_default(), database.clone(), None, *run, window, cx);
            }
            ExplorerEvent::EditConnection(config) => self.open_connection_form(Some(config.clone()), window, cx),
            ExplorerEvent::DeleteConnection(config) => {
                self.open_modal(ModalKind::ConfirmDeleteConnection(config.clone()), cx)
            }
            ExplorerEvent::OpenTable(target) => self.open_table(target.clone(), cx),
            ExplorerEvent::Toast(kind, message) => self.show_toast(*kind, message.clone(), cx),
        }
    }

    fn choose_backup_file(&mut self, connection_id: String, database: String, restore: bool, cx: &mut Context<Self>) {
        if restore {
            let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Restore".into()),
            });
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(Some(paths))) = receiver.await
                    && let Some(path) = paths.into_iter().next()
                {
                    this.update(cx, |this, cx| this.open_modal(ModalKind::ConfirmRestore { connection_id, database, path }, cx)).ok();
                }
            })
            .detach();
            return;
        }
        let file_based = self
            .explorer
            .read(cx)
            .connections()
            .iter()
            .find(|config| config.id == connection_id)
            .is_some_and(|config| config.driver.is_file_based());
        let extension = if file_based { "sqlite" } else { "sql" };
        let directory = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir);
        let receiver = cx.prompt_for_new_path(&directory, Some(&format!("{database}-backup.{extension}")));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = receiver.await {
                this.update(cx, |this, cx| this.run_backup(connection_id, database, path, false, cx)).ok();
            }
        })
        .detach();
    }

    pub(super) fn run_backup(&mut self, connection_id: String, database: String, path: std::path::PathBuf, restore: bool, cx: &mut Context<Self>) {
        let explorer = self.explorer.read(cx);
        let Some(config) = explorer.connections().iter().find(|config| config.id == connection_id).cloned() else { return };
        let session = explorer.session(&connection_id);
        let endpoint = match explorer.tunnel_port(&connection_id) {
            Some(port) => crate::backup::Endpoint { host: "127.0.0.1".into(), port },
            None => crate::backup::Endpoint { host: config.host.clone(), port: config.port },
        };
        let verb = if restore { "Restoring" } else { "Backing up" };
        self.show_toast(ToastKind::Info, format!("{verb} {database}…"), cx);
        let label = path.file_name().and_then(|name| name.to_str()).unwrap_or("file").to_string();
        let task = db_runtime::spawn(cx, async move {
            if config.driver.is_file_based() {
                let session = session.ok_or_else(|| anyhow::anyhow!("Connect to the SQLite file first"))?;
                std::fs::remove_file(&path).ok();
                let request = db_core::ExecuteRequest {
                    database: None,
                    statements: vec![crate::backup::sqlite_backup_sql(&path)],
                    row_limit: 1,
                };
                let results = session.execute(request, db_core::ExecutionHandle::default()).await?;
                if let Some(error) = results.into_iter().find_map(|result| result.outcome.err()) {
                    anyhow::bail!(error.message);
                }
                return Ok(());
            }
            let password = crate::connections::load_password(&config.id).await?;
            let command = if restore {
                crate::backup::restore_command(&config, &endpoint, &database, password.as_deref(), &path)?
            } else {
                crate::backup::backup_command(&config, &endpoint, &database, password.as_deref(), &path)?
            };
            tokio::task::spawn_blocking(move || crate::backup::run(&command)).await?
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok(()) => {
                    let message = if restore { format!("Restored {label}") } else { format!("Backed up to {label}") };
                    this.show_toast(ToastKind::Success, message, cx);
                }
                Err(error) => this.show_toast(ToastKind::Error, format!("{error:#}"), cx),
            })
            .ok();
        })
        .detach();
    }

    fn open_diagram(&mut self, connection_id: String, database: String, schema: String, cx: &mut Context<Self>) {
        let key: gpui::SharedString = format!("diagram:{connection_id}/{database}/{schema}").into();
        if self.focus_tab_with_key(&key, cx) {
            return;
        }
        let Some(session) = self.explorer.read(cx).session(&connection_id) else {
            self.show_toast(ToastKind::Info, "Connect first, then open the diagram", cx);
            return;
        };
        let view = cx.new(|cx| DiagramView::new(session, database, schema, cx));
        self._subscriptions.push(cx.subscribe(&view, |this, _, event: &DiagramEvent, cx| match event {
            DiagramEvent::Toast(kind, message) => this.show_toast(*kind, message.clone(), cx),
        }));
        self.open_tab(TabKind::Diagram { key, view }, cx);
    }

    fn open_server(&mut self, connection_id: String, roles: bool, cx: &mut Context<Self>) {
        let section = if roles { ServerSection::Roles } else { ServerSection::Sessions };
        let key: gpui::SharedString = format!("server:{connection_id}").into();
        if let Some(TabKind::Server { view, .. }) = self.tabs.iter().find(|tab| tab.key().as_deref() == Some(key.as_ref())).map(|tab| tab.kind.clone()) {
            view.update(cx, |view, cx| view.show_section(section, cx));
            self.focus_tab_with_key(&key, cx);
            return;
        }
        let explorer = self.explorer.read(cx);
        let Some(session) = explorer.session(&connection_id) else {
            self.show_toast(ToastKind::Info, "Connect first, then open the server monitor", cx);
            return;
        };
        let name: gpui::SharedString = explorer
            .connections()
            .iter()
            .find(|config| config.id == connection_id)
            .map(|config| config.display_name())
            .unwrap_or_default()
            .into();
        let view = cx.new(|cx| ServerView::new(session, name, section, cx));
        self._subscriptions.push(cx.subscribe(&view, |this, _, event: &ServerViewEvent, cx| match event {
            ServerViewEvent::Toast(kind, message) => this.show_toast(*kind, message.clone(), cx),
        }));
        self.open_tab(TabKind::Server { key, view }, cx);
    }

    fn open_table(&mut self, target: TableTarget, cx: &mut Context<Self>) {
        let key = target.key();
        if self.focus_tab_with_key(&key, cx) {
            return;
        }
        self.open_table_view(target, Vec::new(), cx);
    }

    fn open_table_view(&mut self, target: TableTarget, filters: Vec<db_core::Filter>, cx: &mut Context<Self>) {
        let key = target.key();
        let view = cx.new(|cx| TableView::new(target, filters, cx));
        self._subscriptions.push(cx.subscribe(&view, |this, view, event: &TableViewEvent, cx| match event {
            TableViewEvent::Toast(kind, message) => this.show_toast(*kind, message.clone(), cx),
            TableViewEvent::OpenReferenced { database, schema, table, filters } => {
                let source = view.read(cx).target().clone();
                let target = TableTarget {
                    database: database.clone(),
                    schema: schema.clone(),
                    table: table.clone(),
                    kind: db_core::ObjectKind::Table,
                    ..source
                };
                let key = target.key();
                if let Some(TabKind::Table { view: existing, .. }) = this
                    .tabs
                    .iter()
                    .find(|tab| tab.key().as_deref() == Some(key.as_ref()))
                    .map(|tab| tab.kind.clone())
                {
                    existing.update(cx, |existing, cx| existing.set_external_filters(filters.clone(), cx));
                    this.focus_tab_with_key(&key, cx);
                } else {
                    this.open_table_view(target, filters.clone(), cx);
                }
            }
        }));
        self._subscriptions.push(cx.observe(&view, |_, _, cx| cx.notify()));
        self.open_tab(TabKind::Table { key, view }, cx);
    }

    fn delete_connection(&mut self, config: db_core::ConnectionConfig, cx: &mut Context<Self>) {
        let store = app_state::store(cx);
        let id = config.id.clone();
        let name = config.display_name();
        let task = db_runtime::spawn(cx, async move {
            store.delete_connection(&id).await?;
            crate::connections::store_password(&id, None).await
        });
        let form_key = format!("connection-form:{}", config.id);
        self.close_tab_with_key(&form_key, cx);
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.explorer.update(cx, |explorer, cx| explorer.reload_connections(cx));
                match result {
                    Ok(()) => this.show_toast(ToastKind::Info, format!("Deleted {name}"), cx),
                    Err(error) => this.show_toast(ToastKind::Error, format!("Could not delete {name}: {error:#}"), cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn new_query_tab(&mut self, _: &NewQueryTab, window: &mut Window, cx: &mut Context<Self>) {
        self.open_query(None, None, String::new(), None, None, false, window, cx);
    }

    #[allow(clippy::too_many_arguments)]
    fn open_query(
        &mut self,
        title: Option<gpui::SharedString>,
        connection_id: Option<String>,
        sql: String,
        database: Option<String>,
        saved_query_id: Option<String>,
        run: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(saved) = &saved_query_id
            && self.focus_tab_with_key(&format!("query:saved:{saved}"), cx)
        {
            return;
        }
        let number = self.next_query_number;
        self.next_query_number += 1;
        let key: gpui::SharedString = match &saved_query_id {
            Some(saved) => format!("query:saved:{saved}").into(),
            None => format!("query:{number}").into(),
        };
        let options = QueryTabOptions {
            title: title.unwrap_or_else(|| format!("Query {number}").into()),
            connection_id,
            database,
            sql,
            saved_query_id,
            run,
        };
        let explorer = self.explorer.clone();
        let view = cx.new(|cx| QueryTab::new(explorer, options, window, cx));
        self._subscriptions.push(cx.subscribe_in(&view, window, Self::handle_query_event));
        self.open_tab(TabKind::Query { key, view }, cx);
    }

    fn handle_query_event(&mut self, tab: &Entity<QueryTab>, event: &QueryTabEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            QueryTabEvent::Toast(kind, message) => self.show_toast(*kind, message.clone(), cx),
            QueryTabEvent::TitleChanged => cx.notify(),
            QueryTabEvent::OpenAiSettings => self.open_ai_settings(&OpenAiSettings, window, cx),
            QueryTabEvent::HistoryRecorded => {
                self.note_query_ran(cx);
                if let Some(history) = &self.history {
                    history.update(cx, |history, cx| history.refresh(cx));
                }
            }
            QueryTabEvent::SaveAsRequested => {
                let input = cx.new(|cx| {
                    let mut input = ui::TextInput::new("Query name", cx);
                    input.set_text(tab.read(cx).title(), cx);
                    input
                });
                let focus = input.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
                let save_tab = tab.clone();
                let save_input = input.clone();
                self._subscriptions.push(cx.subscribe(&input, move |this, _, event: &TextInputEvent, cx| match event {
                    TextInputEvent::Submitted(_) => this.finish_save_as(&save_tab, &save_input, cx),
                    TextInputEvent::Cancelled => this.close_modal(cx),
                    TextInputEvent::Changed(_) => {}
                }));
                self.open_modal(ModalKind::SaveQueryAs { tab: tab.clone(), input }, cx);
            }
            QueryTabEvent::ConfirmRun { summary, all } => {
                let production = tab.read(cx).is_production(cx);
                let summary = if production { format!("{summary}\n-- PRODUCTION connection").into() } else { summary.clone() };
                self.open_modal(ModalKind::ConfirmRun { tab: tab.clone(), summary, all: *all }, cx);
            }
        }
    }

    fn finish_save_as(&mut self, tab: &Entity<QueryTab>, input: &Entity<ui::TextInput>, cx: &mut Context<Self>) {
        let name = input.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.close_modal(cx);
        tab.update(cx, |tab, cx| tab.save_as(name, cx));
    }

    fn open_ai_settings(&mut self, _: &OpenAiSettings, _: &mut Window, cx: &mut Context<Self>) {
        if self.focus_tab_with_key("ai-settings", cx) {
            return;
        }
        let view = cx.new(crate::assistant::AiSettingsView::new);
        self._subscriptions.push(cx.subscribe(&view, |this, _, event: &crate::assistant::AiSettingsEvent, cx| match event {
            crate::assistant::AiSettingsEvent::Toast(kind, message) => this.show_toast(*kind, message.clone(), cx),
        }));
        self.open_tab(TabKind::AiSettings { view }, cx);
    }

    fn open_shortcuts(&mut self, _: &OpenShortcuts, _: &mut Window, cx: &mut Context<Self>) {
        if self.focus_tab_with_key("shortcuts", cx) {
            return;
        }
        let view = cx.new(crate::shortcuts_view::ShortcutsView::new);
        self._subscriptions.push(cx.subscribe(&view, |this, _, event: &crate::shortcuts_view::ShortcutsEvent, cx| match event {
            crate::shortcuts_view::ShortcutsEvent::Toast(kind, message) => this.show_toast(*kind, message.clone(), cx),
        }));
        self.open_tab(TabKind::Shortcuts { view }, cx);
    }

    fn open_history(&mut self, _: &OpenHistory, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus_tab_with_key("history", cx) {
            if let Some(history) = &self.history {
                history.update(cx, |history, cx| history.refresh(cx));
            }
            return;
        }
        let view = match &self.history {
            Some(view) => {
                view.update(cx, |history, cx| history.refresh(cx));
                view.clone()
            }
            None => {
                let view = crate::history_view::new(cx);
                self._subscriptions.push(cx.subscribe_in(&view, window, |this, _, event: &HistoryEvent, window, cx| {
                    let HistoryEvent::Open { title, sql, connection_id, saved_query_id } = event;
                    this.open_query(Some(title.clone()), connection_id.clone(), sql.clone(), None, saved_query_id.clone(), false, window, cx);
                }));
                self.history = Some(view.clone());
                view
            }
        };
        self.open_tab(TabKind::History { view }, cx);
    }

    fn open_command_palette(&mut self, _: &OpenCommandPalette, window: &mut Window, cx: &mut Context<Self>) {
        let commands = vec![
            Command { label: "New Query Tab", shortcut: "⌘T", action: Box::new(NewQueryTab) },
            Command { label: "New Connection", shortcut: "⌘N", action: Box::new(NewConnection) },
            Command { label: "Query History", shortcut: "⌘Y", action: Box::new(OpenHistory) },
            Command { label: "AI Settings (Ciel)", shortcut: "", action: Box::new(OpenAiSettings) },
            Command { label: "Keyboard Shortcuts", shortcut: "⇧⌘/", action: Box::new(OpenShortcuts) },
            Command { label: "Toggle Sidebar", shortcut: "⌘B", action: Box::new(ToggleSidebar) },
            Command { label: "Toggle Light/Dark Theme", shortcut: "⇧⌘L", action: Box::new(ToggleTheme) },
            Command { label: "Close Tab", shortcut: "⌘W", action: Box::new(CloseTab) },
            Command { label: "Next Tab", shortcut: "⌃⇥", action: Box::new(NextTab) },
            Command { label: "Previous Tab", shortcut: "⌃⇧⇥", action: Box::new(PreviousTab) },
            Command { label: "Open Settings File", shortcut: "⌘,", action: Box::new(OpenSettingsFile) },
            Command { label: "Show Logs Folder", shortcut: "", action: Box::new(RevealLogs) },
            Command { label: "UI Gallery", shortcut: "⇧⌘G", action: Box::new(OpenGallery) },
            Command { label: "About Strata", shortcut: "", action: Box::new(About) },
            Command { label: "Quit Strata", shortcut: "⌘Q", action: Box::new(Quit) },
        ];
        let palette = cx.new(|cx| CommandPalette::new(commands, window, cx));
        self._subscriptions.push(cx.subscribe_in(&palette, window, |this, _, event: &PaletteEvent, window, cx| {
            this.palette = None;
            window.focus(&this.focus_handle, cx);
            if let PaletteEvent::Run(action) = event {
                window.dispatch_action(action.boxed_clone(), cx);
            }
            cx.notify();
        }));
        self.palette = Some(palette);
        cx.notify();
    }

    fn open_gallery(&mut self, _: &OpenGallery, _: &mut Window, cx: &mut Context<Self>) {
        self.open_tab(TabKind::Gallery, cx);
    }

    fn about(&mut self, _: &About, _: &mut Window, cx: &mut Context<Self>) {
        self.open_modal(ModalKind::About, cx);
    }

    fn close_active_tab(&mut self, _: &CloseTab, _: &mut Window, cx: &mut Context<Self>) {
        self.close_tab(self.active_tab, cx);
    }

    fn next_tab(&mut self, _: &NextTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(1, cx);
    }

    fn previous_tab(&mut self, _: &PreviousTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(-1, cx);
    }

    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        let palette_closed = self.palette.take().is_some();
        let explorer_menu_closed = self.explorer.update(cx, |explorer, cx| explorer.dismiss_menu(cx));
        if palette_closed || explorer_menu_closed || self.tab_context_menu.take().is_some() || self.modal.take().is_some() {
            cx.notify();
        }
    }

    fn start_sidebar_resize(&mut self, cx: &mut Context<Self>) {
        self.resizing_sidebar = true;
        cx.notify();
    }

    fn resize_sidebar(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.resizing_sidebar {
            return;
        }
        if !event.dragging() {
            self.finish_sidebar_resize(cx);
            return;
        }
        self.sidebar_width = f32::from(event.position.x).clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
        cx.notify();
    }

    fn end_sidebar_resize(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.resizing_sidebar {
            self.finish_sidebar_resize(cx);
        }
    }

    fn finish_sidebar_resize(&mut self, cx: &mut Context<Self>) {
        self.resizing_sidebar = false;
        app_state::save_value(cx, SIDEBAR_WIDTH_KEY, format!("{:.0}", self.sidebar_width));
        cx.notify();
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(TITLE_BAR_HEIGHT))
            .pl(px(TRAFFIC_LIGHT_INSET))
            .pr_3()
            .bg(colors.panel)
            .border_b_1()
            .border_color(colors.border_subtle)
            .gap_2()
            .text_sm()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(colors.text_muted)
            .child(gpui::img(crate::brand::mark()).w(px(18.)).h(px(16.)))
            .child("Strata")
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(px(appearance::rem_size(cx)));
        let theme = cx.theme();
        let colors = theme.colors;
        let ui_font = theme.ui_font.clone();

        div()
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::toggle_theme))
            .on_action(cx.listener(Self::new_connection))
            .on_action(cx.listener(Self::new_query_tab))
            .on_action(cx.listener(Self::open_gallery))
            .on_action(cx.listener(Self::open_history))
            .on_action(cx.listener(Self::open_ai_settings))
            .on_action(cx.listener(Self::open_shortcuts))
            .on_action(cx.listener(Self::open_command_palette))
            .on_action(cx.listener(Self::about))
            .on_action(cx.listener(Self::close_active_tab))
            .on_action(cx.listener(Self::next_tab))
            .on_action(cx.listener(Self::previous_tab))
            .on_action(cx.listener(Self::dismiss))
            .on_mouse_move(cx.listener(Self::resize_sidebar))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::end_sidebar_resize))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.background)
            .text_color(colors.text)
            .font_family(ui_font)
            .when(self.resizing_sidebar, |root| root.cursor(gpui::CursorStyle::ResizeLeftRight))
            .child(self.render_title_bar(cx))
            .children(self.render_notices(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.sidebar_visible, |row| row.child(self.render_sidebar(cx)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(self.render_tab_bar(cx))
                            .child(div().flex_1().min_h_0().child(self.render_content(cx))),
                    ),
            )
            .child(self.render_status_bar(cx))
            .children(self.render_tab_context_menu(cx))
            .children(self.render_modal(cx))
            .children(self.render_toasts(cx))
            .children(self.palette.clone())
    }
}
