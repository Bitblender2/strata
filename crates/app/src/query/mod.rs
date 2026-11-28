mod completion;
mod plan;

use std::sync::Arc;
use std::time::{Duration, Instant};

use db_core::{
    ConnectionConfig, ConnectionId, DatabaseSession, DriverKind, ExecuteRequest, ExecutionHandle, StatementOutcome,
    StatementResult, TransactionSession,
};
use editor::{EditorEvent, SqlEditor};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla, KeyBinding, SharedString,
    Subscription, Window, actions, div, prelude::*, px,
};
use grid::{ColumnSpec, DataGrid, DataGridEvent};
use settings::AppSettings;
use sql_lang::{Statement, StatementKind};
use storage::{NewHistoryEntry, SavedQuery};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, Dropdown, DropdownEvent, ResizeHandle, ToastKind, dropdown};

use crate::app_state;
use crate::assistant::{AiPanel, AiPanelEvent, AssistContext};
use crate::explorer::Explorer;
use completion::{CompletionNeed, CompletionQuery, SchemaCache, TableEntry, column_key};

actions!(query_tab, [SaveQuery, FormatQuery, CancelQuery, ExplainQuery, ExplainAnalyze, ToggleAssistant]);

const KEY_CONTEXT: &str = "QueryTab";
const EDITOR_FRACTION: f32 = 0.42;
const DEFAULT_DATABASE_LABEL: &str = "(default database)";
const AI_PANEL_WIDTH_KEY: &str = "ai.panel_width";
const AI_PANEL_DEFAULT_WIDTH: f32 = 400.;
const AI_PANEL_MIN_WIDTH: f32 = 300.;
const AI_PANEL_COLLAPSE_WIDTH: f32 = 200.;
const AI_PANEL_MAX_SHARE: f32 = 0.75;

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-s", SaveQuery, context),
        KeyBinding::new("cmd-shift-f", FormatQuery, context),
        KeyBinding::new("cmd-.", CancelQuery, context),
        KeyBinding::new("cmd-e", ExplainQuery, context),
        KeyBinding::new("cmd-shift-e", ExplainAnalyze, context),
        KeyBinding::new("cmd-k", ToggleAssistant, context),
    ]);
}

pub enum QueryTabEvent {
    Toast(ToastKind, SharedString),
    TitleChanged,
    HistoryRecorded,
    SaveAsRequested,
    OpenAiSettings,
    ConfirmRun { summary: SharedString, all: bool },
}

enum ResultBody {
    Grid { grid: Entity<DataGrid>, truncated: bool },
    Message { text: SharedString, color: MessageTone },
    Plan { root: plan::PlanNode, analyzed: bool },
}

#[derive(Clone, Copy)]
enum MessageTone {
    Neutral,
    Success,
    Error,
}

struct ResultTab {
    title: SharedString,
    sql: SharedString,
    body: ResultBody,
}

struct Running {
    handle: ExecutionHandle,
    abort: db_runtime::AbortHandle,
    started: Instant,
    database: Option<String>,
}

#[derive(Clone, Copy)]
struct PendingRun {
    all: bool,
    confirmed: bool,
}

pub struct QueryTab {
    focus_handle: FocusHandle,
    title: SharedString,
    saved_query_id: Option<String>,
    explorer: Entity<Explorer>,
    connection_id: Option<ConnectionId>,
    connection_options: Vec<ConnectionId>,
    connection_dropdown: Entity<Dropdown>,
    databases: Vec<String>,
    database: Option<String>,
    database_dropdown: Option<Entity<Dropdown>>,
    ai_database_dropdown: Option<Entity<Dropdown>>,
    database_offset: usize,
    editor: Entity<SqlEditor>,
    results: Vec<ResultTab>,
    active_result: usize,
    running: Option<Running>,
    run_generation: usize,
    pending_run: Option<PendingRun>,
    schema: SchemaCache,
    schema_loaded_for: Option<(ConnectionId, Option<String>)>,
    last_completion: Option<(String, Option<String>)>,
    loading_columns: std::collections::HashSet<String>,
    manual_commit: bool,
    transaction: Option<Arc<dyn TransactionSession>>,
    transaction_statements: usize,
    finishing_transaction: bool,
    ai_panel: Entity<AiPanel>,
    ai_open: bool,
    ai_width: f32,
    resizing_ai: bool,
    last_error: Option<(String, String)>,
    last_plan: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<QueryTabEvent> for QueryTab {}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct QueryTabState {
    pub title: String,
    pub sql: String,
    pub connection_id: Option<ConnectionId>,
    pub database: Option<String>,
    pub saved_query_id: Option<String>,
}

pub struct QueryTabOptions {
    pub title: SharedString,
    pub connection_id: Option<ConnectionId>,
    pub database: Option<String>,
    pub sql: String,
    pub saved_query_id: Option<String>,
    pub run: bool,
}

impl QueryTab {
    pub fn new(explorer: Entity<Explorer>, options: QueryTabOptions, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| SqlEditor::new(options.sql.clone(), cx));
        let connections: Vec<ConnectionConfig> = explorer.read(cx).connections().to_vec();
        let explicit_connection = options.connection_id.is_some();
        let connection_id = options
            .connection_id
            .clone()
            .filter(|id| connections.iter().any(|config| &config.id == id))
            .or_else(|| explorer.read(cx).selected_connection())
            .or_else(|| connections.first().map(|config| config.id.clone()));
        let sidebar_database = (!explicit_connection && connection_id == explorer.read(cx).selected_connection())
            .then(|| explorer.read(cx).selected_database())
            .flatten();
        let options = QueryTabOptions {
            database: options.database.or(sidebar_database),
            ..options
        };
        let connection_options: Vec<ConnectionId> = connections.iter().map(|config| config.id.clone()).collect();
        let selected = connection_id
            .as_ref()
            .and_then(|id| connection_options.iter().position(|candidate| candidate == id))
            .unwrap_or(0);
        let labels: Vec<SharedString> = if connections.is_empty() {
            vec!["No connections".into()]
        } else {
            connections.iter().map(|config| config.display_name().into()).collect()
        };
        let connection_dropdown = dropdown(cx, labels, selected, 200.);

        let ai_panel = cx.new(AiPanel::new);
        let subscriptions = vec![
            cx.subscribe_in(&ai_panel, window, Self::handle_ai_event),
            cx.subscribe_in(&editor, window, Self::handle_editor_event),
            cx.subscribe(&connection_dropdown, |this, _, event: &DropdownEvent, cx| {
                let DropdownEvent::Changed(index) = event;
                if let Some(id) = this.connection_options.get(*index).cloned() {
                    this.select_connection(id, None, cx);
                }
            }),
            cx.observe(&explorer, |this, _, cx| this.explorer_changed(cx)),
        ];

        let mut tab = Self {
            focus_handle: cx.focus_handle(),
            title: options.title,
            saved_query_id: options.saved_query_id,
            explorer,
            connection_id: None,
            connection_options,
            connection_dropdown,
            databases: Vec::new(),
            database: None,
            database_dropdown: None,
            ai_database_dropdown: None,
            database_offset: 0,
            editor,
            results: Vec::new(),
            active_result: 0,
            running: None,
            run_generation: 0,
            pending_run: None,
            schema: SchemaCache::default(),
            schema_loaded_for: None,
            last_completion: None,
            loading_columns: Default::default(),
            manual_commit: false,
            transaction: None,
            transaction_statements: 0,
            finishing_transaction: false,
            ai_panel,
            ai_open: false,
            ai_width: app_state::load_value(cx, AI_PANEL_WIDTH_KEY)
                .and_then(|value| value.parse::<f32>().ok())
                .filter(|width| *width >= AI_PANEL_MIN_WIDTH)
                .unwrap_or(AI_PANEL_DEFAULT_WIDTH),
            resizing_ai: false,
            last_error: None,
            last_plan: None,
            _subscriptions: subscriptions,
        };
        if let Some(id) = connection_id {
            tab.select_connection(id, options.database, cx);
        }
        if options.run {
            tab.request_run(true, cx);
        }
        let editor = tab.editor.clone();
        editor.update(cx, |editor, cx| editor.focus(window, cx));
        tab
    }

    pub fn title(&self) -> SharedString {
        self.title.clone()
    }

    pub fn session_state(&self, cx: &App) -> QueryTabState {
        QueryTabState {
            title: self.title.to_string(),
            sql: self.editor.read(cx).text().to_string(),
            connection_id: self.connection_id.clone(),
            database: self.database.clone(),
            saved_query_id: self.saved_query_id.clone(),
        }
    }

    pub fn is_production(&self, cx: &App) -> bool {
        self.config(cx).is_some_and(|config| config.is_production)
    }

    fn config(&self, cx: &App) -> Option<ConnectionConfig> {
        let id = self.connection_id.as_ref()?;
        self.explorer.read(cx).connections().iter().find(|config| &config.id == id).cloned()
    }

    fn session(&self, cx: &App) -> Option<Arc<dyn DatabaseSession>> {
        self.explorer.read(cx).session(self.connection_id.as_ref()?)
    }

    fn handle_ai_event(&mut self, _: &Entity<AiPanel>, event: &AiPanelEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            AiPanelEvent::Insert(sql) => {
                let text = format!("{}\n", sql.trim_end());
                self.editor.update(cx, |editor, cx| editor.insert(&text, cx));
                Self::focus_handle_of(&self.editor, window, cx);
            }
            AiPanelEvent::Replace(sql) => {
                let text = sql.trim_end().to_string();
                self.editor.update(cx, |editor, cx| editor.replace_all(text, cx));
                Self::focus_handle_of(&self.editor, window, cx);
            }
            AiPanelEvent::Toast(kind, message) => cx.emit(QueryTabEvent::Toast(*kind, message.clone())),
            AiPanelEvent::ChangeApplied => {
                self.schema = SchemaCache::default();
                self.schema_loaded_for = None;
                cx.emit(QueryTabEvent::Toast(ToastKind::Success, "The approved change was applied".into()));
            }
            AiPanelEvent::OpenSettings => cx.emit(QueryTabEvent::OpenAiSettings),
            AiPanelEvent::QuickAction(action) => self.run_ai(*action, window, cx),
        }
    }

    fn focus_handle_of<V: Focusable>(entity: &Entity<V>, window: &mut Window, cx: &mut App) {
        let focus = entity.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    }

    fn focus_ai_input(&self, window: &mut Window, cx: &mut App) {
        let focus = self.ai_panel.read(cx).input_focus_handle(cx);
        window.focus(&focus, cx);
    }

    fn assist_context(&self, cx: &App) -> Option<AssistContext> {
        let session = self.session(cx)?;
        let database = self.database.clone().or_else(|| self.config(cx).and_then(|config| config.database));
        let config = self.config(cx);
        Some(AssistContext {
            dialect: crate::assistant::dialect_label(session.driver()),
            session,
            database,
            access: config.as_ref().map_or(db_core::AiAccess::ReadData, db_core::ConnectionConfig::effective_ai_access),
            production: config.is_some_and(|config| config.is_production),
        })
    }

    fn current_statement(&self, cx: &App) -> String {
        self.statements_to_run(false, cx).into_iter().next().map(|(_, sql)| sql).unwrap_or_default()
    }

    fn run_ai(&mut self, action: crate::assistant::panel_action::QuickAction, window: &mut Window, cx: &mut Context<Self>) {
        use crate::assistant::panel_action::QuickAction;
        self.ai_open = true;
        if self.assist_context(cx).is_none() {
            cx.emit(QueryTabEvent::Toast(ToastKind::Info, "Connect to a database first so Ciel can see its schema".into()));
            cx.notify();
            return;
        }
        let statement = self.current_statement(cx);
        let editor_text = self.editor.read(cx).text().to_string();
        let task = match action {
            QuickAction::Ask | QuickAction::WriteSql => {
                let Some(question) = self.ai_panel.update(cx, |panel, cx| panel.take_question(cx)) else {
                    self.focus_ai_input(window, cx);
                    cx.emit(QueryTabEvent::Toast(ToastKind::Info, "Type what you need in Ciel's box first".into()));
                    cx.notify();
                    return;
                };
                if let Some(named) = self.database_named_in(&question).filter(|named| Some(named) != self.database.as_ref()) {
                    self.choose_database(&named, cx);
                }
                if action == QuickAction::Ask { ai::AssistTask::Chat(question) } else { ai::AssistTask::GenerateSql(question) }
            }
            QuickAction::Explain if statement.trim().is_empty() => {
                cx.emit(QueryTabEvent::Toast(ToastKind::Info, "Put the cursor in a statement to explain".into()));
                return;
            }
            QuickAction::Explain => ai::AssistTask::Explain(statement.clone()),
            QuickAction::Fix => match self.last_error.clone() {
                Some((sql, error)) => ai::AssistTask::Fix { sql, error },
                None => {
                    cx.emit(QueryTabEvent::Toast(ToastKind::Info, "Run a query first: Fix uses the last error".into()));
                    return;
                }
            },
            QuickAction::Optimize if statement.trim().is_empty() => {
                cx.emit(QueryTabEvent::Toast(ToastKind::Info, "Put the cursor in a statement to optimize".into()));
                return;
            }
            QuickAction::Optimize => ai::AssistTask::Optimize {
                sql: statement.clone(),
                plan: self.last_plan.clone(),
            },
        };
        let Some(context) = self.assist_context(cx) else { return };
        if context.access == db_core::AiAccess::Off {
            self.ai_panel.update(cx, |panel, cx| {
                panel.show_notice("Ciel is turned off for this connection. Change it in Edit Connection → AI access.".into(), cx)
            });
            cx.notify();
            return;
        }
        if context.database.is_none() && context.session.driver() == DriverKind::MySql {
            self.ai_panel.update(cx, |panel, cx| {
                panel.show_notice(
                    "Choose which database to ask about in “Asking about” above, or name it in your question (for example “in nyasa_hms_dev”).".into(),
                    cx,
                )
            });
            cx.notify();
            return;
        }
        self.ai_panel.update(cx, |panel, cx| panel.ask(task, context, editor_text, cx));
        cx.notify();
    }

    fn start_ai_resize(&mut self, event: &gpui::MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count >= 2 {
            self.ai_width = AI_PANEL_DEFAULT_WIDTH;
            self.resizing_ai = false;
            app_state::save_value(cx, AI_PANEL_WIDTH_KEY, format!("{AI_PANEL_DEFAULT_WIDTH:.0}"));
        } else {
            self.resizing_ai = true;
        }
        cx.notify();
    }

    fn resize_ai(&mut self, event: &gpui::MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.resizing_ai {
            return;
        }
        if !event.dragging() {
            self.finish_ai_resize(cx);
            return;
        }
        let viewport = f32::from(window.viewport_size().width);
        let width = viewport - f32::from(event.position.x);
        self.ai_width = width.clamp(AI_PANEL_COLLAPSE_WIDTH - 40., viewport * AI_PANEL_MAX_SHARE);
        cx.notify();
    }

    fn finish_ai_resize(&mut self, cx: &mut Context<Self>) {
        self.resizing_ai = false;
        if self.ai_width < AI_PANEL_COLLAPSE_WIDTH {
            self.ai_open = false;
            self.ai_width = AI_PANEL_MIN_WIDTH.max(self.ai_width);
        } else {
            self.ai_width = self.ai_width.max(AI_PANEL_MIN_WIDTH);
            app_state::save_value(cx, AI_PANEL_WIDTH_KEY, format!("{:.0}", self.ai_width));
        }
        cx.notify();
    }

    fn toggle_assistant(&mut self, _: &ToggleAssistant, window: &mut Window, cx: &mut Context<Self>) {
        let input_focused = self.ai_panel.read(cx).input_focused(window, cx);
        if self.ai_open && input_focused {
            self.ai_open = false;
            Self::focus_handle_of(&self.editor, window, cx);
        } else {
            self.ai_open = true;
            self.focus_ai_input(window, cx);
        }
        cx.notify();
    }

    fn abandon_transaction(&mut self, cx: &mut Context<Self>) {
        if self.transaction.take().is_some() {
            self.transaction_statements = 0;
            cx.emit(QueryTabEvent::Toast(ToastKind::Info, "Open transaction rolled back".into()));
        }
    }

    fn finish_transaction(&mut self, commit: bool, cx: &mut Context<Self>) {
        let Some(transaction) = self.transaction.clone() else { return };
        if self.finishing_transaction || self.running.is_some() {
            return;
        }
        self.finishing_transaction = true;
        let task = db_runtime::spawn(cx, async move {
            if commit { transaction.commit().await } else { transaction.rollback().await }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.finishing_transaction = false;
                match result {
                    Ok(()) => {
                        this.transaction = None;
                        let statements = std::mem::take(&mut this.transaction_statements);
                        let verb = if commit { "Committed" } else { "Rolled back" };
                        cx.emit(QueryTabEvent::Toast(
                            if commit { ToastKind::Success } else { ToastKind::Info },
                            format!("{verb} {statements} statement{}", if statements == 1 { "" } else { "s" }).into(),
                        ));
                    }
                    Err(error) => {
                        this.transaction = None;
                        this.transaction_statements = 0;
                        cx.emit(QueryTabEvent::Toast(ToastKind::Error, format!("Transaction ended with an error: {error:#}").into()));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn toggle_manual_commit(&mut self, cx: &mut Context<Self>) {
        if self.transaction.is_some() {
            cx.emit(QueryTabEvent::Toast(ToastKind::Info, "Commit or roll back the open transaction first".into()));
            return;
        }
        self.manual_commit = !self.manual_commit;
        cx.notify();
    }

    fn select_connection(&mut self, id: ConnectionId, database: Option<String>, cx: &mut Context<Self>) {
        self.abandon_transaction(cx);
        self.connection_id = Some(id.clone());
        self.databases.clear();
        self.database_dropdown = None;
        self.ai_database_dropdown = None;
        self.database = database.or_else(|| self.config(cx).and_then(|config| config.database));
        self.schema = SchemaCache::default();
        self.schema_loaded_for = None;
        if self.session(cx).is_some() {
            self.load_databases(cx);
        } else if !self.explorer.read(cx).is_connecting(&id) {
            self.explorer.update(cx, |explorer, cx| explorer.connect_and_expand(&id, cx));
        }
        cx.notify();
    }

    fn explorer_changed(&mut self, cx: &mut Context<Self>) {
        let connections: Vec<ConnectionConfig> = self.explorer.read(cx).connections().to_vec();
        let ids: Vec<ConnectionId> = connections.iter().map(|config| config.id.clone()).collect();
        if ids != self.connection_options {
            self.connection_options = ids;
            let labels: Vec<SharedString> = connections.iter().map(|config| config.display_name().into()).collect();
            let selected = self
                .connection_id
                .as_ref()
                .and_then(|id| self.connection_options.iter().position(|candidate| candidate == id))
                .unwrap_or(0);
            let labels = if labels.is_empty() { vec!["No connections".into()] } else { labels };
            self.connection_dropdown = dropdown(cx, labels, selected, 200.);
            self._subscriptions.push(cx.subscribe(&self.connection_dropdown, |this, _, event: &DropdownEvent, cx| {
                let DropdownEvent::Changed(index) = event;
                if let Some(id) = this.connection_options.get(*index).cloned() {
                    this.select_connection(id, None, cx);
                }
            }));
            if self.connection_id.is_none()
                && let Some(first) = self.connection_options.first().cloned()
            {
                self.select_connection(first, None, cx);
            }
        }
        if self.session(cx).is_some() && self.databases.is_empty() && self.database_dropdown.is_none() {
            self.load_databases(cx);
        }
        if let Some(pending) = self.pending_run
            && self.session(cx).is_some()
        {
            self.pending_run = None;
            self.run(pending.all, pending.confirmed, cx);
        }
        cx.notify();
    }

    fn load_databases(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session(cx) else { return };
        let task = db_runtime::spawn(cx, async move { session.list_databases().await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Ok(databases) = result {
                    this.set_databases(databases, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn set_databases(&mut self, databases: Vec<String>, cx: &mut Context<Self>) {
        let driver = self.session(cx).map(|session| session.driver());
        let mut options: Vec<SharedString> = Vec::new();
        if driver == Some(DriverKind::MySql) || self.database.is_none() {
            options.push(DEFAULT_DATABASE_LABEL.into());
        }
        let offset = options.len();
        options.extend(databases.iter().cloned().map(SharedString::from));
        let selected = self
            .database
            .as_ref()
            .and_then(|database| databases.iter().position(|candidate| candidate == database))
            .map_or(0, |index| index + offset);
        let picker = dropdown(cx, options.clone(), selected, 180.);
        let ai_picker = dropdown(cx, options, selected, 220.);
        for entity in [&picker, &ai_picker] {
            self._subscriptions.push(cx.subscribe(entity, move |this, _, event: &DropdownEvent, cx| {
                let DropdownEvent::Changed(index) = event;
                this.choose_database_index(*index, cx);
            }));
        }
        self.databases = databases;
        self.database_offset = offset;
        self.database_dropdown = Some(picker);
        self.ai_database_dropdown = Some(ai_picker);
        cx.notify();
    }

    fn choose_database_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let chosen = index.checked_sub(self.database_offset).and_then(|index| self.databases.get(index).cloned());
        if chosen == self.database {
            return;
        }
        self.abandon_transaction(cx);
        self.database = chosen;
        self.schema = SchemaCache::default();
        self.schema_loaded_for = None;
        for picker in [&self.database_dropdown, &self.ai_database_dropdown].into_iter().flatten() {
            picker.update(cx, |picker, cx| picker.set_selected(index, cx));
        }
        cx.notify();
    }

    fn choose_database(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(position) = self.databases.iter().position(|candidate| candidate == name) {
            self.choose_database_index(position + self.database_offset, cx);
        }
    }

    fn database_named_in(&self, question: &str) -> Option<String> {
        database_named_in(&self.databases, question)
    }

    fn handle_editor_event(&mut self, _: &Entity<SqlEditor>, event: &EditorEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event {
            EditorEvent::Changed => {}
            EditorEvent::Run { all } => self.request_run(*all, cx),
            EditorEvent::CompletionRequested { prefix, qualifier } => {
                self.last_completion = Some((prefix.clone(), qualifier.clone()));
                self.ensure_schema(cx);
                self.complete(cx);
            }
        }
    }

    fn ensure_schema(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.connection_id.clone() else { return };
        let key = (id, self.database.clone());
        if self.schema_loaded_for.as_ref() == Some(&key) {
            return;
        }
        let Some(session) = self.session(cx) else { return };
        self.schema_loaded_for = Some(key);
        let database = self.database.clone();
        let task = db_runtime::spawn(cx, async move {
            let database = match database {
                Some(database) => database,
                None => session.list_databases().await?.into_iter().next().unwrap_or_default(),
            };
            let schemas = session.list_schemas(database.clone()).await?;
            let mut tables = Vec::new();
            for schema in schemas.iter().take(24) {
                for object in session.list_objects(database.clone(), schema.clone()).await? {
                    if object.kind.is_relation() {
                        tables.push(TableEntry {
                            schema: schema.clone(),
                            name: object.name,
                            kind: object.kind,
                        });
                    }
                }
            }
            Ok((schemas, tables))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Ok((schemas, tables)) = result {
                    this.schema.schemas = schemas;
                    this.schema.tables = tables;
                    this.complete(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn complete(&mut self, cx: &mut Context<Self>) {
        let Some((prefix, qualifier)) = self.last_completion.clone() else { return };
        let driver = self.session(cx).map_or(DriverKind::Postgres, |session| session.driver());
        let text = self.editor.read(cx).text().to_string();
        let (items, needs) = self.schema.complete(&CompletionQuery {
            text: &text,
            prefix: &prefix,
            qualifier: qualifier.as_deref(),
            driver,
        });
        self.editor.update(cx, |editor, cx| editor.set_completions(items, cx));
        for need in needs {
            let CompletionNeed::Columns { schema, table } = need;
            self.load_columns(schema, table, cx);
        }
    }

    fn load_columns(&mut self, schema: String, table: String, cx: &mut Context<Self>) {
        let key = column_key(&schema, &table);
        if !self.loading_columns.insert(key.clone()) {
            return;
        }
        let Some(session) = self.session(cx) else { return };
        let database = self.database.clone();
        let task = db_runtime::spawn(cx, async move {
            let database = match database {
                Some(database) => database,
                None => session.list_databases().await?.into_iter().next().unwrap_or_default(),
            };
            let database = if session.driver().has_schemas() { database } else { schema.clone() };
            session.list_columns(database, schema, table).await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Ok(columns) = result {
                    this.schema.columns.insert(
                        key,
                        columns.into_iter().map(|column| (column.name, column.data_type)).collect(),
                    );
                    this.complete(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn statements_to_run(&self, all: bool, cx: &App) -> Vec<(Statement, String)> {
        let editor = self.editor.read(cx);
        let text = editor.text();
        let selection = editor.selected_range();
        let pieces: Vec<Statement> = if all {
            sql_lang::split_statements(text)
        } else if !selection.is_empty() {
            sql_lang::split_statements(&text[selection.clone()])
                .into_iter()
                .map(|statement| Statement {
                    range: statement.range.start + selection.start..statement.range.end + selection.start,
                    kind: statement.kind,
                })
                .collect()
        } else {
            sql_lang::statement_at(text, editor.cursor()).into_iter().collect()
        };
        pieces
            .into_iter()
            .map(|statement| {
                let sql = text[statement.range.clone()].to_string();
                (statement, sql)
            })
            .collect()
    }

    fn destructive_summary(statements: &[(Statement, String)]) -> Option<String> {
        let risky: Vec<String> = statements
            .iter()
            .filter(|(statement, sql)| {
                let upper = sql.to_ascii_uppercase();
                let words: Vec<&str> = upper.split_whitespace().collect();
                let first = words.first().copied().unwrap_or_default();
                let unbounded_write = matches!(first, "UPDATE" | "DELETE") && !words.contains(&"WHERE");
                statement.kind == StatementKind::Schema && matches!(first, "DROP" | "ALTER")
                    || first == "TRUNCATE"
                    || unbounded_write
            })
            .map(|(_, sql)| sql.lines().next().unwrap_or_default().chars().take(80).collect())
            .collect();
        (!risky.is_empty()).then(|| risky.join("\n"))
    }

    fn request_run(&mut self, all: bool, cx: &mut Context<Self>) {
        self.run(all, false, cx);
    }

    pub fn run_confirmed(&mut self, all: bool, cx: &mut Context<Self>) {
        self.run(all, true, cx);
    }

    fn run(&mut self, all: bool, confirmed: bool, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let statements = self.statements_to_run(all, cx);
        if statements.is_empty() {
            cx.emit(QueryTabEvent::Toast(ToastKind::Info, "Nothing to run".into()));
            return;
        }
        let Some(config) = self.config(cx) else {
            cx.emit(QueryTabEvent::Toast(ToastKind::Error, "Choose a connection first".into()));
            return;
        };
        let Some(session) = self.session(cx) else {
            self.pending_run = Some(PendingRun { all, confirmed });
            let id = config.id.clone();
            if !self.explorer.read(cx).is_connecting(&id) {
                self.explorer.update(cx, |explorer, cx| explorer.connect_and_expand(&id, cx));
            }
            cx.notify();
            return;
        };
        if !confirmed
            && (cx.settings().confirm_destructive_queries || config.is_production)
            && let Some(summary) = Self::destructive_summary(&statements)
        {
            cx.emit(QueryTabEvent::ConfirmRun { summary: summary.into(), all });
            return;
        }

        self.editor.update(cx, |editor, cx| editor.set_error_line(None, cx));
        let handle = ExecutionHandle::default();
        let request = ExecuteRequest {
            database: self.database.clone(),
            statements: statements.iter().map(|(_, sql)| sql.clone()).collect(),
            row_limit: cx.settings().query_row_limit.clamp(1, 1_000_000),
        };
        let starts: Vec<usize> = statements.iter().map(|(statement, _)| statement.range.start).collect();
        let worker_handle = handle.clone();
        let manual = self.manual_commit;
        let existing = self.transaction.clone();
        let (task, abort) = db_runtime::spawn_abortable(cx, async move {
            if manual {
                let transaction = match existing {
                    Some(transaction) => transaction,
                    None => session.open_transaction(request.database.clone()).await?,
                };
                let results = transaction.execute(request.statements, request.row_limit, worker_handle).await?;
                Ok((results, Some(transaction)))
            } else {
                Ok((session.execute(request, worker_handle).await?, None))
            }
        });
        self.run_generation += 1;
        let generation = self.run_generation;
        self.running = Some(Running {
            handle,
            abort,
            started: Instant::now(),
            database: self.database.clone(),
        });
        let connection_id = config.id.clone();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.run_generation != generation {
                    return;
                }
                this.running = None;
                match result {
                    Ok((results, transaction)) => {
                        if transaction.is_some() {
                            this.transaction_statements += results.len();
                            this.transaction = transaction;
                        }
                        this.show_results(results, &starts, Some(connection_id), cx);
                    }
                    Err(error) => this.show_failure(format!("{error:#}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn explain(&mut self, analyze: bool, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let Some(session) = self.session(cx) else {
            cx.emit(QueryTabEvent::Toast(ToastKind::Info, "Connect first, then explain".into()));
            return;
        };
        let Some((statement, sql)) = self.statements_to_run(false, cx).into_iter().next() else {
            cx.emit(QueryTabEvent::Toast(ToastKind::Info, "Put the cursor in a statement to explain".into()));
            return;
        };
        if analyze && statement.kind != StatementKind::Read {
            cx.emit(QueryTabEvent::Toast(
                ToastKind::Info,
                "Explain Analyze runs the statement, so it's only offered for read queries. Use Explain instead.".into(),
            ));
            return;
        }
        let driver = session.driver();
        let explain_sql = match (driver, analyze) {
            (DriverKind::Postgres, false) => format!("EXPLAIN (FORMAT JSON) {sql}"),
            (DriverKind::Postgres, true) => format!("EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {sql}"),
            (DriverKind::MySql, false) => format!("EXPLAIN FORMAT=JSON {sql}"),
            (DriverKind::MySql, true) => format!("EXPLAIN ANALYZE {sql}"),
            (DriverKind::Sqlite, _) => format!("EXPLAIN QUERY PLAN {sql}"),
        };
        let request = ExecuteRequest {
            database: self.database.clone(),
            statements: vec![explain_sql],
            row_limit: 10_000,
        };
        let handle = ExecutionHandle::default();
        let worker = handle.clone();
        let (task, abort) = db_runtime::spawn_abortable(cx, async move { session.execute(request, worker).await });
        self.run_generation += 1;
        let generation = self.run_generation;
        self.running = Some(Running {
            handle,
            abort,
            started: Instant::now(),
            database: self.database.clone(),
        });
        let start = statement.range.start;
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.run_generation != generation {
                    return;
                }
                this.running = None;
                let outcome = match result {
                    Ok(mut results) if !results.is_empty() => results.remove(0).outcome,
                    Ok(_) => Err(db_core::QueryError::new("The server returned no plan")),
                    Err(error) => Err(db_core::QueryError::new(format!("{error:#}"))),
                };
                match outcome {
                    Ok(StatementOutcome::Rows { rows, .. }) => {
                        let text = rows.iter().filter_map(|row| row.first().cloned().flatten()).collect::<Vec<_>>().join("\n");
                        let parsed = match driver {
                            DriverKind::Postgres => plan::parse_postgres(&text),
                            DriverKind::MySql if text.trim_start().starts_with('{') => plan::parse_mysql(&text),
                            DriverKind::MySql => Some(plan::parse_text(&text)),
                            DriverKind::Sqlite => plan::parse_sqlite(&rows),
                        };
                        let title = if analyze { "Plan (analyzed)" } else { "Plan" };
                        this.last_plan = parsed.as_ref().map(|root| {
                            root.flatten()
                                .iter()
                                .map(|(depth, node)| {
                                    let details = node.details.iter().map(|(key, value)| format!("{key}: {value}")).collect::<Vec<_>>().join("; ");
                                    format!("{}{} cost={:?} rows={:?} {details}", "  ".repeat(*depth), node.label, node.cost, node.rows)
                                })
                                .collect::<Vec<_>>()
                                .join("\n")
                        });
                        this.results = vec![match parsed {
                            Some(root) => ResultTab {
                                title: title.into(),
                                sql: sql.clone().into(),
                                body: ResultBody::Plan { root, analyzed: analyze },
                            },
                            None => ResultTab {
                                title: title.into(),
                                sql: sql.clone().into(),
                                body: ResultBody::Message {
                                    text: text.into(),
                                    color: MessageTone::Neutral,
                                },
                            },
                        }];
                        this.active_result = 0;
                    }
                    Ok(StatementOutcome::Affected { .. }) => this.show_failure("The server returned no plan".into(), cx),
                    Err(error) => {
                        if let Some(line) = error.line {
                            let first_line = this.editor.read(cx).line_for_offset(start);
                            this.editor.update(cx, |editor, cx| editor.set_error_line(Some(first_line + line.saturating_sub(1)), cx));
                        }
                        this.show_failure(error.message, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        let Some(running) = self.running.take() else { return };
        self.run_generation += 1;
        match (running.handle.backend_id(), self.session(cx)) {
            (Some(id), Some(session)) => {
                let database = running.database.clone();
                db_runtime::spawn(cx, async move { session.cancel(database, id).await }).detach();
            }
            _ => running.abort.abort(),
        }
        self.results = vec![ResultTab {
            title: "Cancelled".into(),
            sql: SharedString::default(),
            body: ResultBody::Message {
                text: format!("Cancelled after {}.", format_elapsed(running.started.elapsed())).into(),
                color: MessageTone::Neutral,
            },
        }];
        self.active_result = 0;
        cx.notify();
    }

    fn show_failure(&mut self, message: String, cx: &mut Context<Self>) {
        self.results = vec![ResultTab {
            title: "Error".into(),
            sql: SharedString::default(),
            body: ResultBody::Message {
                text: message.into(),
                color: MessageTone::Error,
            },
        }];
        self.active_result = 0;
        cx.notify();
    }

    fn show_results(&mut self, results: Vec<StatementResult>, starts: &[usize], connection_id: Option<String>, cx: &mut Context<Self>) {
        let mut tabs = Vec::new();
        let mut history = Vec::new();
        let mut error_tab = None;
        for result in results {
            let elapsed = format_elapsed(result.elapsed);
            let duration_ms = i64::try_from(result.elapsed.as_millis()).unwrap_or(i64::MAX);
            let sql: SharedString = result.sql.clone().into();
            match result.outcome {
                Ok(StatementOutcome::Rows { columns, rows, truncated }) => {
                    let count = rows.len();
                    history.push((result.sql.clone(), duration_ms, Some(count as i64), None));
                    let grid = cx.new(DataGrid::new);
                    let specs = columns
                        .into_iter()
                        .map(|name| ColumnSpec { name, data_type: String::new() })
                        .collect();
                    grid.update(cx, |grid, cx| grid.set_data(specs, rows, 1, cx));
                    self._subscriptions.push(cx.subscribe(&grid, |_, _, event: &DataGridEvent, cx| {
                        if let DataGridEvent::Copied { rows, format } = event {
                            let noun = if *rows == 1 { "row" } else { "rows" };
                            cx.emit(QueryTabEvent::Toast(ToastKind::Info, format!("Copied {rows} {noun} ({format})").into()));
                        }
                    }));
                    let more = if truncated { "+" } else { "" };
                    tabs.push(ResultTab {
                        title: format!("Result {} · {count}{more} rows · {elapsed}", result.index + 1).into(),
                        sql,
                        body: ResultBody::Grid { grid, truncated },
                    });
                }
                Ok(StatementOutcome::Affected { rows }) => {
                    history.push((result.sql.clone(), duration_ms, Some(rows as i64), None));
                    let verb = result.sql.split_whitespace().next().unwrap_or("Statement").to_ascii_uppercase();
                    tabs.push(ResultTab {
                        title: format!("Result {} · {verb} · {elapsed}", result.index + 1).into(),
                        sql,
                        body: ResultBody::Message {
                            text: format!("{verb} completed: {rows} rows affected in {elapsed}.").into(),
                            color: MessageTone::Success,
                        },
                    });
                }
                Err(error) => {
                    self.last_error = Some((result.sql.clone(), error.message.clone()));
                    history.push((result.sql.clone(), duration_ms, None, Some(error.message.clone())));
                    let editor_line = starts.get(result.index).map(|start| {
                        let first_line = self.editor.read(cx).line_for_offset(*start);
                        first_line + error.line.unwrap_or(1) - 1
                    });
                    if let Some(line) = editor_line {
                        self.editor.update(cx, |editor, cx| editor.set_error_line(Some(line), cx));
                    }
                    let location = editor_line.map(|line| format!(" (line {})", line + 1)).unwrap_or_default();
                    error_tab = Some(tabs.len());
                    tabs.push(ResultTab {
                        title: format!("Error{location}").into(),
                        sql,
                        body: ResultBody::Message {
                            text: error.message.into(),
                            color: MessageTone::Error,
                        },
                    });
                }
            }
        }
        self.active_result = error_tab.unwrap_or(tabs.len().saturating_sub(1).min(tabs.iter().position(|tab| matches!(tab.body, ResultBody::Grid { .. })).unwrap_or(0)));
        self.results = tabs;
        self.record_history(history, connection_id, cx);
    }

    fn record_history(&mut self, entries: Vec<(String, i64, Option<i64>, Option<String>)>, connection_id: Option<String>, cx: &mut Context<Self>) {
        let store = app_state::store(cx);
        let task = db_runtime::spawn(cx, async move {
            for (sql, duration_ms, row_count, error) in entries {
                store
                    .record_history(&NewHistoryEntry {
                        connection_id: connection_id.clone(),
                        sql,
                        duration_ms,
                        row_count,
                        error,
                    })
                    .await?;
            }
            Ok(())
        });
        cx.spawn(async move |this, cx| {
            if task.await.is_ok() {
                this.update(cx, |_, cx| cx.emit(QueryTabEvent::HistoryRecorded)).ok();
            }
        })
        .detach();
    }

    fn format(&mut self, _: &FormatQuery, _: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            let formatted = sql_lang::format_sql(editor.text());
            if !formatted.is_empty() {
                editor.replace_all(formatted, cx);
            }
        });
    }

    fn save(&mut self, _: &SaveQuery, _: &mut Window, cx: &mut Context<Self>) {
        match self.saved_query_id.clone() {
            Some(id) => self.persist(id, self.title.to_string(), cx),
            None => cx.emit(QueryTabEvent::SaveAsRequested),
        }
    }

    pub fn save_as(&mut self, name: String, cx: &mut Context<Self>) {
        let id = uuid::Uuid::new_v4().to_string();
        self.saved_query_id = Some(id.clone());
        self.title = name.clone().into();
        cx.emit(QueryTabEvent::TitleChanged);
        self.persist(id, name, cx);
    }

    fn persist(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let store = app_state::store(cx);
        let query = SavedQuery {
            id,
            name: name.clone(),
            connection_id: self.connection_id.clone(),
            sql: self.editor.read(cx).text().to_string(),
            updated_at: String::new(),
        };
        let task = db_runtime::spawn(cx, async move { store.save_query(&query).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |_, cx| match result {
                Ok(()) => {
                    cx.emit(QueryTabEvent::Toast(ToastKind::Success, format!("Saved “{name}”").into()));
                    cx.emit(QueryTabEvent::HistoryRecorded);
                }
                Err(error) => cx.emit(QueryTabEvent::Toast(ToastKind::Error, format!("Could not save: {error:#}").into())),
            })
            .ok();
        })
        .detach();
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let running = self.running.is_some();
        let waiting = self.pending_run.is_some();
        let status: SharedString = if let Some(running) = &self.running {
            format!("Running… {}", format_elapsed(running.started.elapsed())).into()
        } else if waiting {
            "Connecting…".into()
        } else {
            match self.config(cx) {
                Some(config) if config.is_production => "PRODUCTION".into(),
                Some(config) if config.read_only => "read-only".into(),
                _ => SharedString::default(),
            }
        };
        let status_color = match self.config(cx) {
            Some(config) if config.is_production && !running => colors.danger,
            _ => colors.text_faint,
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(colors.border_subtle)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.connection_dropdown.clone())
                    .children(self.database_dropdown.clone())
                    .child(
                        Button::new("query-commit-mode", if self.manual_commit { "Manual commit" } else { "Auto-commit" })
                            .variant(if self.manual_commit { ButtonVariant::Primary } else { ButtonVariant::Ghost })
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_manual_commit(cx))),
                    )
                    .when(self.transaction.is_some(), |bar| {
                        bar.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .text_xs()
                                .text_color(colors.warning)
                                .child("● Transaction open")
                                .child(format!("({} statement{})", self.transaction_statements, if self.transaction_statements == 1 { "" } else { "s" })),
                        )
                        .child(
                            Button::new("query-rollback", "Rollback")
                                .disabled(running || self.finishing_transaction)
                                .on_click(cx.listener(|this, _, _, cx| this.finish_transaction(false, cx))),
                        )
                        .child(
                            Button::new("query-commit", "Commit")
                                .variant(ButtonVariant::Primary)
                                .disabled(running || self.finishing_transaction)
                                .on_click(cx.listener(|this, _, _, cx| this.finish_transaction(true, cx))),
                        )
                    })
                    .child(div().text_xs().text_color(status_color).child(status)),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("query-ai", "✦ Ciel")
                            .variant(if self.ai_open { ButtonVariant::Primary } else { ButtonVariant::Ghost })
                            .shortcut("⌘K")
                            .on_click(cx.listener(|this, _, window, cx| this.toggle_assistant(&ToggleAssistant, window, cx))),
                    )
                    .child(
                        Button::new("query-explain", "Explain")
                            .variant(ButtonVariant::Ghost)
                            .shortcut("⌘E")
                            .disabled(running)
                            .on_click(cx.listener(|this, _, _, cx| this.explain(false, cx))),
                    )
                    .child(
                        Button::new("query-explain-analyze", "Analyze")
                            .variant(ButtonVariant::Ghost)
                            .shortcut("⇧⌘E")
                            .disabled(running)
                            .on_click(cx.listener(|this, _, _, cx| this.explain(true, cx))),
                    )
                    .child(
                        Button::new("query-format", "Format")
                            .variant(ButtonVariant::Ghost)
                            .shortcut("⇧⌘F")
                            .on_click(cx.listener(|this, _, window, cx| this.format(&FormatQuery, window, cx))),
                    )
                    .child(
                        Button::new("query-save", "Save")
                            .variant(ButtonVariant::Ghost)
                            .shortcut("⌘S")
                            .on_click(cx.listener(|this, _, window, cx| this.save(&SaveQuery, window, cx))),
                    )
                    .when(running, |bar| {
                        bar.child(
                            Button::new("query-cancel", "Cancel")
                                .shortcut("⌘.")
                                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                        )
                    })
                    .child(
                        Button::new("query-run-all", "Run All")
                            .shortcut("⇧⌘↵")
                            .disabled(running)
                            .on_click(cx.listener(|this, _, _, cx| this.request_run(true, cx))),
                    )
                    .child(
                        Button::new("query-run", "▶ Run")
                            .variant(ButtonVariant::Primary)
                            .shortcut("⌘↵")
                            .disabled(running)
                            .on_click(cx.listener(|this, _, _, cx| this.request_run(false, cx))),
                    ),
            )
    }

    fn export_result(&mut self, cx: &mut Context<Self>) {
        let Some(ResultTab { body: ResultBody::Grid { grid, .. }, .. }) = self.results.get(self.active_result) else { return };
        let grid = grid.clone();
        let directory = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir);
        let receiver = cx.prompt_for_new_path(&directory, Some("results.csv"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else { return };
            let format = transfer::format_for_path(&path);
            let text = grid.update(cx, |grid, _| grid.export_all(format));
            let result = std::fs::write(&path, text);
            this.update(cx, |_, cx| match result {
                Ok(()) => cx.emit(QueryTabEvent::Toast(ToastKind::Success, format!("Saved {}", path.display()).into())),
                Err(error) => cx.emit(QueryTabEvent::Toast(ToastKind::Error, format!("Could not save: {error}").into())),
            })
            .ok();
        })
        .detach();
    }

    fn render_results(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        if self.results.is_empty() {
            return div()
                .flex()
                .flex_col()
                .size_full()
                .items_center()
                .justify_center()
                .gap_1()
                .text_sm()
                .text_color(colors.text_faint)
                .child("Results appear here.")
                .child(div().text_xs().child("⌘↵ runs the statement under the cursor or the selection · ⇧⌘↵ runs everything · ctrl-space completes"))
                .into_any_element();
        }
        let active = self.active_result.min(self.results.len() - 1);
        let exportable = matches!(self.results.get(active), Some(ResultTab { body: ResultBody::Grid { .. }, .. }));
        let tab_strip = div()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .border_b_1()
            .border_color(colors.border_subtle)
            .children(self.results.iter().enumerate().map(|(index, tab)| {
                let selected = index == active;
                let is_error = matches!(tab.body, ResultBody::Message { color: MessageTone::Error, .. });
                div()
                    .id(("result-tab", index))
                    .px_3()
                    .py_1()
                    .text_xs()
                    .cursor_pointer()
                    .border_b_2()
                    .border_color(if selected { if is_error { colors.danger } else { colors.accent } } else { gpui::transparent_black() })
                    .text_color(if is_error { colors.danger } else if selected { colors.text } else { colors.text_muted })
                    .child(tab.title.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_result = index;
                        cx.notify();
                    }))
            }))
            .child(div().flex_1())
            .when(exportable, |strip| {
                strip.child(
                    Button::new("result-export", "Export…")
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| this.export_result(cx))),
                )
            });
        let current = &self.results[active];
        let body = match &current.body {
            ResultBody::Grid { grid, truncated } => div()
                .flex()
                .flex_col()
                .gap_1()
                .size_full()
                .child(div().flex_1().min_h_0().child(grid.clone()))
                .when(*truncated, |body| {
                    body.child(div().text_xs().text_color(colors.warning).child(format!(
                        "Showing the first {} rows. Raise query_row_limit in settings (⌘,) or add LIMIT/OFFSET.",
                        cx.settings().query_row_limit
                    )))
                })
                .into_any_element(),
            ResultBody::Plan { root, analyzed } => div()
                .flex()
                .flex_col()
                .size_full()
                .child(div().flex().px_3().pt_2().child(
                    Button::new("plan-ask-ai", "Ask Ciel to optimize").on_click(cx.listener(|this, _, window, cx| {
                        this.run_ai(crate::assistant::panel_action::QuickAction::Optimize, window, cx)
                    })),
                ))
                .child(div().flex_1().min_h_0().child(render_plan(root, *analyzed, cx)))
                .into_any_element(),
            ResultBody::Message { text, color } => {
                let tone: Hsla = match color {
                    MessageTone::Neutral => colors.text_muted,
                    MessageTone::Success => colors.success,
                    MessageTone::Error => colors.danger,
                };
                div()
                    .id("result-message")
                    .size_full()
                    .overflow_y_scroll()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_sm().text_color(tone).child(text.clone()))
                    .when(matches!(color, MessageTone::Error) && self.last_error.is_some(), |message| {
                        message.child(div().child(Button::new("error-fix-ai", "Fix with Ciel").variant(ButtonVariant::Primary).on_click(cx.listener(
                            |this, _, window, cx| this.run_ai(crate::assistant::panel_action::QuickAction::Fix, window, cx),
                        ))))
                    })
                    .when(!current.sql.is_empty(), |message| {
                        message.child(
                            div()
                                .p_2()
                                .rounded_md()
                                .bg(colors.surface)
                                .border_1()
                                .border_color(colors.border_subtle)
                                .font_family(cx.theme().mono_font.clone())
                                .text_xs()
                                .text_color(colors.text_muted)
                                .child(current.sql.clone()),
                        )
                    })
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(tab_strip)
            .child(div().flex_1().min_h_0().p_2().child(body))
            .into_any_element()
    }
}

fn database_named_in(databases: &[String], question: &str) -> Option<String> {
    let words: Vec<String> = question
        .split(|character: char| !character.is_alphanumeric() && character != '_' && character != '-')
        .map(str::to_lowercase)
        .collect();
    let mut candidates: Vec<&String> = databases.iter().filter(|name| words.contains(&name.to_lowercase())).collect();
    candidates.sort_by_key(|name| std::cmp::Reverse(name.len()));
    candidates.first().map(|name| name.to_string())
}

fn render_plan(root: &plan::PlanNode, analyzed: bool, cx: &App) -> gpui::AnyElement {
    let colors = cx.theme().colors;
    let mono = cx.theme().mono_font.clone();
    let max_cost = root.max_cost().max(f64::EPSILON);
    let rows = root.flatten().into_iter().enumerate().map(|(index, (depth, node))| {
        let share = node.cost.map(|cost| (cost / max_cost).clamp(0., 1.) as f32);
        let mut numbers = Vec::new();
        if let Some(cost) = node.cost {
            numbers.push(format!("cost {cost:.1}"));
        }
        if let Some(rows) = node.rows {
            numbers.push(format!("est. {rows:.0} rows"));
        }
        if let Some(actual) = node.actual_rows {
            numbers.push(format!("actual {actual:.0} rows"));
        }
        if let Some(ms) = node.actual_ms {
            numbers.push(format!("{ms:.2} ms"));
        }
        let misestimated = matches!((node.rows, node.actual_rows), (Some(estimate), Some(actual)) if estimate > 0. && (actual / estimate > 10. || estimate / actual.max(1.) > 10.));
        div()
            .id(("plan-node", index))
            .flex()
            .flex_col()
            .gap_1()
            .pl(px(12. + depth as f32 * 22.))
            .pr_3()
            .py_1()
            .border_b_1()
            .border_color(colors.border_subtle)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(format!("{}{}", if depth > 0 { "↳ " } else { "" }, node.label)))
                    .child(div().text_xs().text_color(if misestimated { colors.warning } else { colors.text_faint }).child(numbers.join(" · ")))
                    .children(share.map(|share| {
                        div()
                            .w(px(120.))
                            .h(px(6.))
                            .rounded_full()
                            .bg(colors.elevated)
                            .child(div().h_full().rounded_full().w(px(120. * share)).bg(if share > 0.6 { colors.danger } else if share > 0.25 { colors.warning } else { colors.accent }))
                    })),
            )
            .when(!node.details.is_empty(), |row| {
                row.child(
                    div()
                        .font_family(mono.clone())
                        .text_xs()
                        .text_color(colors.text_muted)
                        .child(node.details.iter().map(|(key, value)| format!("{key}: {value}")).collect::<Vec<_>>().join("   ")),
                )
            })
    });
    div()
        .id("plan-view")
        .size_full()
        .overflow_y_scroll()
        .child(
            div()
                .px_3()
                .py_2()
                .text_xs()
                .text_color(colors.text_faint)
                .child(if analyzed {
                    "Executed and measured. Amber row counts mean the planner's estimate was off by 10× or more."
                } else {
                    "Estimated plan; the query was not run. Bars show each step's share of the total cost."
                }),
        )
        .children(rows)
        .into_any_element()
}

fn format_elapsed(elapsed: Duration) -> String {
    let millis = elapsed.as_secs_f64() * 1000.;
    if millis < 1000. { format!("{millis:.0} ms") } else { format!("{:.2} s", millis / 1000.) }
}

impl Focusable for QueryTab {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for QueryTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let height = f32::from(window.viewport_size().height);
        let editor_height = (height * EDITOR_FRACTION).max(140.);
        if self.running.is_some() {
            window.request_animation_frame();
        }
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::format))
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(|this, _: &CancelQuery, _, cx| this.cancel(cx)))
            .on_action(cx.listener(|this, _: &ExplainQuery, _, cx| this.explain(false, cx)))
            .on_action(cx.listener(|this, _: &ExplainAnalyze, _, cx| this.explain(true, cx)))
            .on_action(cx.listener(Self::toggle_assistant))
            .on_mouse_move(cx.listener(Self::resize_ai))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.resizing_ai {
                        this.finish_ai_resize(cx);
                    }
                }),
            )
            .when(self.resizing_ai, |root| root.cursor(gpui::CursorStyle::ResizeLeftRight))
            .flex()
            .flex_col()
            .size_full()
            .child(self.render_toolbar(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .h(px(editor_height))
                                    .flex_none()
                                    .border_b_1()
                                    .border_color(colors.border)
                                    .child(self.editor.clone()),
                            )
                            .child(div().flex_1().min_h_0().child(self.render_results(cx))),
                    )
                    .when(self.ai_open, |row| {
                        row.child(
                            ResizeHandle::new("ai-panel-resize")
                                .active(self.resizing_ai)
                                .on_drag_start(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| this.start_ai_resize(event, cx))),
                        )
                        .child(
                            div()
                                .w(px(self.ai_width))
                                .flex_none()
                                .h_full()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .px_3()
                                        .py_2()
                                        .bg(colors.panel)
                                        .border_l_1()
                                        .border_b_1()
                                        .border_color(colors.border)
                                        .child(div().text_xs().text_color(colors.text_muted).child("Asking about"))
                                        .children(self.ai_database_dropdown.clone())
                                        .when(self.ai_database_dropdown.is_none(), |header| {
                                            header.child(div().text_xs().text_color(colors.text_faint).child("connecting…"))
                                        }),
                                )
                                .child(div().flex_1().min_h_0().child(self.ai_panel.clone())),
                        )
                    }),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .font_weight(FontWeight::NORMAL)
                    .text_color(colors.text_faint)
                    .child(match self.saved_query_id {
                        Some(_) => format!("Saved query “{}”", self.title),
                        None => "Unsaved query · ⌘S to save".to_string(),
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn statements(text: &str) -> Vec<(Statement, String)> {
        sql_lang::split_statements(text)
            .into_iter()
            .map(|statement| {
                let sql = text[statement.range.clone()].to_string();
                (statement, sql)
            })
            .collect()
    }

    #[test]
    fn finds_a_database_named_in_a_question() {
        let databases: Vec<String> = ["nyasa_hms_dev", "nyasa_msms_dev", "evently", "mysql"].iter().map(|name| name.to_string()).collect();
        assert_eq!(database_named_in(&databases, "How many patients are in nyasa_hms_dev?").as_deref(), Some("nyasa_hms_dev"));
        assert_eq!(database_named_in(&databases, "list events in EVENTLY please").as_deref(), Some("evently"));
        assert_eq!(database_named_in(&databases, "how many users are there"), None);
        assert_eq!(database_named_in(&databases, "the nyasa project"), None);
    }

    #[test]
    fn flags_destructive_statements_only() {
        assert!(QueryTab::destructive_summary(&statements("SELECT 1; UPDATE t SET a = 1 WHERE id = 2")).is_none());
        let summary = QueryTab::destructive_summary(&statements("DELETE FROM t; DROP TABLE x; TRUNCATE y")).unwrap();
        assert_eq!(summary, "DELETE FROM t\nDROP TABLE x\nTRUNCATE y");
        assert!(QueryTab::destructive_summary(&statements("update t set a = 1")).is_some());
    }
}
