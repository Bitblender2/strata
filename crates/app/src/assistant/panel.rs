use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ai::{AssistTask, ChatMessage, ChatRequest, StreamEvent};
use grid::{ColumnSpec, DataGrid};
use db_core::DatabaseSession;
use gpui::{
    App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, FontStyle, FontWeight, HighlightStyle, ScrollHandle,
    SharedString, StrikethroughStyle, StyledText, UnderlineStyle,
    Subscription, Task, Window, div, prelude::*, px,
};
use settings::AppSettings;
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, TextInput, TextInputEvent, ToastKind};

const HISTORY_MESSAGES: usize = 12;

pub enum AiPanelEvent {
    ChangeApplied,
    Insert(String),
    Replace(String),
    Toast(ToastKind, SharedString),
    OpenSettings,
    QuickAction(QuickAction),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum QuickAction {
    Ask,
    WriteSql,
    Explain,
    Fix,
    Optimize,
}

#[derive(Clone)]
pub struct AssistContext {
    pub session: Arc<dyn DatabaseSession>,
    pub database: Option<String>,
    pub dialect: &'static str,
    pub access: db_core::AiAccess,
    pub production: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    User,
    Assistant,
    Error,
}

struct Approval {
    reason: SharedString,
    estimate: SharedString,
    sender: Option<tokio::sync::oneshot::Sender<bool>>,
    decision: Option<bool>,
}

struct Step {
    title: SharedString,
    sql: Option<String>,
    error: Option<SharedString>,
    grid: Option<Entity<DataGrid>>,
    row_count: usize,
    running: bool,
    approval: Option<Approval>,
}

impl Step {
    fn running(label: &str) -> Self {
        Self {
            title: label.to_string().into(),
            sql: None,
            error: None,
            grid: None,
            row_count: 0,
            running: true,
            approval: None,
        }
    }
}

struct Message {
    role: Role,
    text: String,
    database: Option<String>,
    steps: Vec<Step>,
}

impl Message {
    fn new(role: Role, text: String) -> Self {
        Self {
            role,
            text,
            database: None,
            steps: Vec::new(),
        }
    }

    fn note(text: &str) -> Self {
        Self::new(Role::Error, text.to_string())
    }
}

pub struct AiPanel {
    focus_handle: FocusHandle,
    input: Entity<TextInput>,
    messages: Vec<Message>,
    history: Vec<ChatMessage>,
    status: Option<SharedString>,
    cancel: Option<Arc<AtomicBool>>,
    scroll: ScrollHandle,
    pending_question: Option<String>,
    tools_unsupported: bool,
    _stream: Option<Task<()>>,
    _subscription: Subscription,
}

impl EventEmitter<AiPanelEvent> for AiPanel {}

impl AiPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new(format!("Ask {} about your data, or describe a query…", super::ASSISTANT_NAME), cx));
        let subscription = cx.subscribe(&input, |this, input, event: &TextInputEvent, cx| {
            if let TextInputEvent::Submitted(text) = event {
                let text = text.trim().to_string();
                if !text.is_empty() {
                    input.update(cx, |input, cx| input.set_text("", cx));
                    this.pending_question = Some(text);
                    cx.emit(AiPanelEvent::QuickAction(QuickAction::Ask));
                }
            }
        });
        Self {
            focus_handle: cx.focus_handle(),
            input,
            messages: Vec::new(),
            history: Vec::new(),
            status: None,
            cancel: None,
            scroll: ScrollHandle::new(),
            _stream: None,
            _subscription: subscription,
            pending_question: None,
            tools_unsupported: false,
        }
    }

    pub fn input_focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }

    pub fn input_focused(&self, window: &Window, cx: &App) -> bool {
        self.input.read(cx).focus_handle(cx).is_focused(window)
    }

    pub fn take_question(&mut self, cx: &mut Context<Self>) -> Option<String> {
        self.pending_question.take().or_else(|| {
            let text = self.input.read(cx).text().trim().to_string();
            if text.is_empty() {
                None
            } else {
                self.input.update(cx, |input, cx| input.set_text("", cx));
                Some(text)
            }
        })
    }

    pub fn is_busy(&self) -> bool {
        self.cancel.is_some()
    }

    pub fn ask(&mut self, task: AssistTask, context: AssistContext, current_sql: String, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        if !super::is_configured(cx) {
            self.messages.push(Message::note("Choose an AI provider and model for Ciel first (AI Settings)."));
            cx.emit(AiPanelEvent::OpenSettings);
            cx.notify();
            return;
        }
        self.messages.push(Message::new(Role::User, task.label()));
        self.messages.push(Message::new(Role::Assistant, String::new()));
        self.status = Some("Reading your schema…".into());
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let question = match &task {
            AssistTask::Chat(text) | AssistTask::GenerateSql(text) => text.clone(),
            other => other.label(),
        };
        let ai_settings = cx.settings().ai.clone();
        let budget = ai_settings.max_context_chars.clamp(2_000, 60_000);
        let allow_queries = ai_settings.agent_can_query;
        let max_steps = ai_settings.max_agent_steps.clamp(1, 20) as usize;
        let access = context.access;
        let production = context.production;
        let use_tools = !self.tools_unsupported && !super::agent::tools_for(access, allow_queries).is_empty();
        let session = context.session.clone();
        let database = context.database.clone();
        let sql_for_context = current_sql.clone();
        let context_task = db_runtime::spawn(cx, async move { super::gather_context(session, database, question, sql_for_context, budget).await });
        let dialect = context.dialect;
        let session = context.session.clone();
        self._stream = Some(cx.spawn(async move |this, cx| {
            let gathered = context_task.await;
            let Ok(Some((mut messages, database))) = this.update(cx, |this, cx| match gathered {
                Ok((schema, database)) => {
                    tracing::info!("ai context from database {database}: {} characters", schema.len());
                    if let Some(message) = this.messages.last_mut() {
                        message.database = Some(database.clone());
                    }
                    let mut system = ai::system_prompt(super::ASSISTANT_NAME, dialect, &database, &schema);
                    if use_tools {
                        system.push_str(&super::agent::instructions(access, allow_queries));
                    }
                    let mut messages = vec![ChatMessage::System(system)];
                    let start = this.history.len().saturating_sub(HISTORY_MESSAGES);
                    messages.extend(this.history[start..].iter().cloned());
                    let prompt = ai::task_prompt(&task);
                    let prompt = if !current_sql.trim().is_empty() && matches!(task, AssistTask::Chat(_) | AssistTask::GenerateSql(_)) {
                        format!("{prompt}\n\nThe editor currently contains:\n```sql\n{current_sql}\n```")
                    } else {
                        prompt
                    };
                    this.history.push(ChatMessage::User(prompt.clone()));
                    messages.push(ChatMessage::User(prompt));
                    this.status = Some("Thinking…".into());
                    cx.notify();
                    Some((messages, database))
                }
                Err(error) => {
                    this.fail(format!("Couldn't read the schema: {error:#}"), cx);
                    None
                }
            }) else {
                return;
            };
            let mut tools_enabled = use_tools;
            for step in 0..max_steps {
                if cancel.load(Ordering::SeqCst) {
                    break;
                }
                let tools = if tools_enabled { super::agent::tools_for(access, allow_queries) } else { Vec::new() };
                let request = ChatRequest {
                    messages: messages.clone(),
                    tools,
                };
                let Ok((mut receiver, chat_task)) = this.update(cx, |_, cx| super::stream(cx, request, cancel.clone())) else {
                    return;
                };
                while let Some(event) = receiver.recv().await {
                    let update = this.update(cx, |this, cx| {
                        match event {
                            StreamEvent::Text(text) => {
                                this.status = None;
                                if let Some(message) = this.messages.last_mut() {
                                    message.text.push_str(&text);
                                }
                            }
                            StreamEvent::ToolCallProgress { name, .. } => {
                                this.status = Some(format!("Preparing {name}…").into());
                            }
                        }
                        this.scroll.scroll_to_bottom();
                        cx.notify();
                    });
                    if update.is_err() {
                        return;
                    }
                }
                let result = match chat_task.await {
                    Ok(result) => result,
                    Err(error) if tools_enabled && step == 0 && format!("{error:#}").to_lowercase().contains("tool") => {
                        tracing::warn!("provider rejected tools, retrying without them: {error:#}");
                        tools_enabled = false;
                        this.update(cx, |this, cx| {
                            this.tools_unsupported = true;
                            this.status = Some("This model can't run tools; answering without live data…".into());
                            cx.notify();
                        })
                        .ok();
                        continue;
                    }
                    Err(error) => {
                        tracing::warn!("ai request failed: {error:#}");
                        this.update(cx, |this, cx| this.fail(format!("{error:#}"), cx)).ok();
                        return;
                    }
                };
                let assistant = ChatMessage::Assistant {
                    content: result.content.clone(),
                    tool_calls: result.tool_calls.clone(),
                };
                messages.push(assistant.clone());
                this.update(cx, |this, _| this.history.push(assistant)).ok();
                if result.tool_calls.is_empty() {
                    tracing::info!(
                        "ai reply finished after {} steps: {} characters, {} sql blocks",
                        step + 1,
                        result.content.chars().count(),
                        ai::extract_sql_blocks(&result.content).len()
                    );
                    this.update(cx, |this, cx| {
                        if let Some(message) = this.messages.last_mut()
                            && message.text.is_empty()
                            && message.steps.is_empty()
                        {
                            message.text = "(no answer)".into();
                        }
                        cx.notify();
                    })
                    .ok();
                    break;
                }
                for call in result.tool_calls {
                    if call.name == "propose_change" {
                        let content = match super::agent::check_change(&call.arguments, access, production) {
                            super::agent::ChangeCheck::Refused(reason) => {
                                this.update(cx, |this, cx| {
                                    if let Some(message) = this.messages.last_mut() {
                                        let mut step = Step::running("Change refused");
                                        step.running = false;
                                        step.error = Some(reason.clone().into());
                                        message.steps.push(step);
                                    }
                                    cx.notify();
                                })
                                .ok();
                                format!("Refused: {reason}")
                            }
                            super::agent::ChangeCheck::Ready { sql, reason, structural } => {
                                this.update(cx, |this, cx| {
                                    this.status = Some("Checking how many rows would change…".into());
                                    cx.notify();
                                })
                                .ok();
                                let estimate: SharedString = if structural {
                                    "Changes the table structure (not dry-run)".into()
                                } else {
                                    let dry_session = session.clone();
                                    let dry_database = database.clone();
                                    let dry_sql = sql.clone();
                                    let dry = this
                                        .update(cx, |_, cx| db_runtime::spawn(cx, async move { dry_session.dry_run(Some(dry_database), dry_sql).await }))
                                        .ok();
                                    match dry {
                                        Some(task) => match task.await {
                                            Ok(rows) => format!("Dry run: would change {rows} row{}", if rows == 1 { "" } else { "s" }).into(),
                                            Err(error) => format!("Dry run failed: {error:#}").into(),
                                        },
                                        None => return,
                                    }
                                };
                                let (sender, receiver) = tokio::sync::oneshot::channel();
                                this.update(cx, |this, cx| {
                                    this.status = Some("Waiting for your approval…".into());
                                    if let Some(message) = this.messages.last_mut() {
                                        let mut step = Step::running("Proposed change");
                                        step.running = false;
                                        step.sql = Some(sql.clone());
                                        step.approval = Some(Approval {
                                            reason: reason.clone().into(),
                                            estimate: estimate.clone(),
                                            sender: Some(sender),
                                            decision: None,
                                        });
                                        message.steps.push(step);
                                    }
                                    this.scroll.scroll_to_bottom();
                                    cx.notify();
                                })
                                .ok();
                                let approved = receiver.await.unwrap_or(false);
                                if approved {
                                    let apply_session = session.clone();
                                    let apply_database = database.clone();
                                    let apply_sql = sql.clone();
                                    let Ok(task) = this.update(cx, |this, cx| {
                                        this.status = Some("Applying the change…".into());
                                        cx.notify();
                                        db_runtime::spawn(cx, async move {
                                            Ok(super::agent::apply_change(apply_session, apply_database, apply_sql, structural).await)
                                        })
                                    }) else {
                                        return;
                                    };
                                    let outcome = task.await.unwrap_or_else(|error| Err(format!("{error:#}")));
                                    tracing::info!("ai change approved: {}", if outcome.is_ok() { "applied" } else { "failed" });
                                    this.update(cx, |this, cx| {
                                        if let Some(step) = this.messages.last_mut().and_then(|message| message.steps.last_mut()) {
                                            match &outcome {
                                                Ok(text) => step.title = format!("Approved · {text}").into(),
                                                Err(error) => {
                                                    step.title = "Approved · failed".into();
                                                    step.error = Some(error.clone().into());
                                                }
                                            }
                                        }
                                        cx.emit(AiPanelEvent::ChangeApplied);
                                        cx.notify();
                                    })
                                    .ok();
                                    match outcome {
                                        Ok(text) => format!("The user approved it. {text}"),
                                        Err(error) => format!("The user approved it, but it failed: {error}"),
                                    }
                                } else {
                                    tracing::info!("ai change rejected");
                                    "The user rejected this change. Don't run it; ask what they would like instead.".to_string()
                                }
                            }
                        };
                        messages.push(ChatMessage::Tool {
                            call_id: call.id.clone(),
                            content: content.clone(),
                        });
                        this.update(cx, |this, cx| {
                            this.history.push(ChatMessage::Tool { call_id: call.id.clone(), content });
                            this.status = Some("Thinking…".into());
                            cx.notify();
                        })
                        .ok();
                        continue;
                    }
                    let label = match call.name.as_str() {
                        "run_query" => "Running a read-only query…",
                        "describe_table" => "Reading a table's structure…",
                        "list_tables" => "Listing tables…",
                        _ => "Working…",
                    };
                    let Ok(step_index) = this.update(cx, |this, cx| {
                        this.status = Some(label.into());
                        let index = this.messages.last().map_or(0, |message| message.steps.len());
                        if let Some(message) = this.messages.last_mut() {
                            message.steps.push(Step::running(label));
                        }
                        cx.notify();
                        index
                    }) else {
                        return;
                    };
                    let tool_session = session.clone();
                    let tool_database = database.clone();
                    let name = call.name.clone();
                    let arguments = call.arguments.clone();
                    let Ok(tool_task) = this.update(cx, |_, cx| {
                        db_runtime::spawn(cx, async move {
                            Ok(super::agent::execute_with_access(tool_session, tool_database, name, arguments, allow_queries, access).await)
                        })
                    }) else {
                        return;
                    };
                    let outcome = match tool_task.await {
                        Ok(outcome) => outcome,
                        Err(error) => super::agent::ToolOutcome {
                            for_model: format!("Error: {error:#}"),
                            display: super::agent::ToolDisplay {
                                title: "Tool failed".into(),
                                sql: None,
                                page: None,
                                error: Some(format!("{error:#}")),
                            },
                        },
                    };
                    messages.push(ChatMessage::Tool {
                        call_id: call.id.clone(),
                        content: outcome.for_model.clone(),
                    });
                    this.update(cx, |this, cx| {
                        this.history.push(ChatMessage::Tool {
                            call_id: call.id.clone(),
                            content: outcome.for_model.clone(),
                        });
                        let grid = outcome.display.page.as_ref().filter(|page| !page.columns.is_empty()).map(|page| {
                            let grid = cx.new(DataGrid::new);
                            let specs = page.columns.iter().map(|name| ColumnSpec { name: name.clone(), data_type: String::new() }).collect();
                            let rows = page.rows.clone();
                            grid.update(cx, |grid, cx| grid.set_data(specs, rows, 1, cx));
                            grid
                        });
                        if let Some(step) = this.messages.last_mut().and_then(|message| message.steps.get_mut(step_index)) {
                            step.title = outcome.display.title.clone().into();
                            step.sql = outcome.display.sql.clone();
                            step.error = outcome.display.error.clone().map(Into::into);
                            step.grid = grid;
                            step.row_count = outcome.display.page.as_ref().map_or(0, |page| page.rows.len());
                            step.running = false;
                        }
                        this.status = Some("Thinking…".into());
                        this.scroll.scroll_to_bottom();
                        cx.notify();
                    })
                    .ok();
                }
                this.update(cx, |this, cx| {
                    this.messages.push(Message::new(Role::Assistant, String::new()));
                    cx.notify();
                })
                .ok();
                if step + 1 == max_steps {
                    this.update(cx, |this, cx| {
                        this.messages.push(Message::note("Stopped after the step limit. Ask a follow-up to continue."));
                        cx.notify();
                    })
                    .ok();
                }
            }
            this.update(cx, |this, cx| {
                this.cancel = None;
                this.status = None;
                if this.messages.last().is_some_and(|message| message.role == Role::Assistant && message.text.is_empty() && message.steps.is_empty()) {
                    this.messages.pop();
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn show_notice(&mut self, message: String, cx: &mut Context<Self>) {
        self.messages.push(Message::new(Role::Error, message));
        cx.notify();
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.cancel = None;
        self.status = None;
        if self.messages.last().is_some_and(|last| last.role == Role::Assistant && last.text.is_empty()) {
            self.messages.pop();
        }
        self.messages.push(Message::new(Role::Error, message));
        cx.notify();
    }

    fn decide(&mut self, message: usize, step: usize, approved: bool, cx: &mut Context<Self>) {
        if let Some(approval) = self.messages.get_mut(message).and_then(|message| message.steps.get_mut(step)).and_then(|step| step.approval.as_mut())
            && let Some(sender) = approval.sender.take()
        {
            approval.decision = Some(approved);
            sender.send(approved).ok();
            cx.notify();
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        for message in &mut self.messages {
            for step in &mut message.steps {
                if let Some(approval) = step.approval.as_mut()
                    && let Some(sender) = approval.sender.take()
                {
                    approval.decision = Some(false);
                    sender.send(false).ok();
                }
            }
        }
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::SeqCst);
            self.status = Some("Stopped".into());
            cx.notify();
        }
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        self.messages.clear();
        self.history.clear();
        self.status = None;
        cx.notify();
    }

    fn styled_text(&self, inline: &super::markdown::Inline, cx: &App) -> StyledText {
        let colors = cx.theme().colors;
        let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = inline
            .spans
            .iter()
            .map(|(range, style)| {
                let mut highlight = HighlightStyle::default();
                if style.bold {
                    highlight.font_weight = Some(FontWeight::BOLD);
                }
                if style.italic {
                    highlight.font_style = Some(FontStyle::Italic);
                }
                if style.code {
                    highlight.background_color = Some(colors.elevated);
                    highlight.color = Some(colors.accent);
                }
                if style.strike {
                    highlight.strikethrough = Some(StrikethroughStyle { thickness: px(1.), color: None });
                }
                if style.link {
                    highlight.color = Some(colors.accent);
                    highlight.underline = Some(UnderlineStyle { thickness: px(1.), color: Some(colors.accent), wavy: false });
                }
                (range.clone(), highlight)
            })
            .collect();
        StyledText::new(inline.text.clone()).with_highlights(highlights)
    }

    fn render_block(&self, id: usize, block: super::markdown::Block, cx: &mut Context<Self>) -> gpui::AnyElement {
        use super::markdown::Block;
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        match block {
            Block::Heading { level, text } => div()
                .pt_1()
                .when(level <= 2, |heading| heading.text_base())
                .when(level > 2, |heading| heading.text_sm())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text)
                .child(self.styled_text(&text, cx))
                .into_any_element(),
            Block::Paragraph(text) => div().text_sm().text_color(colors.text).child(self.styled_text(&text, cx)).into_any_element(),
            Block::ListItem { depth, marker, text } => div()
                .flex()
                .gap_2()
                .pl(px(4. + depth as f32 * 16.))
                .text_sm()
                .text_color(colors.text)
                .child(div().flex_none().min_w(px(14.)).text_color(colors.text_muted).child(marker))
                .child(div().flex_1().min_w_0().child(self.styled_text(&text, cx)))
                .into_any_element(),
            Block::Quote(text) => div()
                .pl_2()
                .border_l_2()
                .border_color(colors.border)
                .text_sm()
                .italic()
                .text_color(colors.text_muted)
                .child(self.styled_text(&text, cx))
                .into_any_element(),
            Block::Rule => div().h(px(1.)).my_1().bg(colors.border_subtle).into_any_element(),
            Block::Table { header, rows } => {
                let columns = header.len().max(1);
                let cell = |content: StyledText| div().flex_1().min_w_0().px_2().py_1().child(content);
                div()
                    .flex()
                    .flex_col()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.border)
                    .overflow_hidden()
                    .text_xs()
                    .child(
                        div()
                            .flex()
                            .bg(colors.elevated)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_muted)
                            .children(header.iter().map(|inline| cell(self.styled_text(inline, cx)))),
                    )
                    .children(rows.iter().enumerate().map(|(row_index, row)| {
                        div()
                            .flex()
                            .border_t_1()
                            .border_color(colors.border_subtle)
                            .text_color(colors.text)
                            .when(row_index % 2 == 1, |line| line.bg(colors.surface))
                            .children((0..columns).map(|column| cell(self.styled_text(&row.get(column).cloned().unwrap_or_default(), cx))))
                    }))
                    .into_any_element()
            }
            Block::Code { language, code } => {
                let is_sql = language.is_empty() || matches!(language.as_str(), "sql" | "postgresql" | "postgres" | "mysql" | "sqlite" | "psql");
                let insert = code.clone();
                let replace = code.clone();
                let copy = code.clone();
                div()
                    .flex()
                    .flex_col()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.surface)
                    .when(!language.is_empty(), |card| {
                        card.child(div().px_2().pt_1().text_xs().text_color(colors.text_faint).child(language.clone()))
                    })
                    .child(div().p_2().font_family(mono).text_xs().text_color(colors.text).child(code))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .px_1()
                            .py_1()
                            .border_t_1()
                            .border_color(colors.border_subtle)
                            .when(is_sql, |actions| {
                                actions
                                    .child(
                                        Button::new(("ai-insert", id), "Insert")
                                            .variant(ButtonVariant::Primary)
                                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(AiPanelEvent::Insert(insert.clone())))),
                                    )
                                    .child(
                                        Button::new(("ai-replace", id), "Replace editor")
                                            .variant(ButtonVariant::Ghost)
                                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(AiPanelEvent::Replace(replace.clone())))),
                                    )
                            })
                            .child(Button::new(("ai-copy", id), "Copy").variant(ButtonVariant::Ghost).on_click(cx.listener(move |_, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                                cx.emit(AiPanelEvent::Toast(ToastKind::Info, "Copied".into()));
                            }))),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_message(&self, index: usize, message: &Message, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        let (label, tint) = match message.role {
            Role::User => ("You".to_string(), colors.text_muted),
            Role::Assistant => (
                match &message.database {
                    Some(database) => format!("{} · using {database}", super::ASSISTANT_NAME),
                    None => super::ASSISTANT_NAME.to_string(),
                },
                colors.accent,
            ),
            Role::Error => ("Note".to_string(), colors.danger),
        };
        let body: Vec<gpui::AnyElement> = if message.role == Role::Assistant {
            super::markdown::parse(&message.text)
                .into_iter()
                .enumerate()
                .map(|(position, block)| self.render_block(index * 100 + position, block, cx))
                .collect()
        } else {
            vec![div().text_sm().text_color(if message.role == Role::Error { colors.danger } else { colors.text }).child(message.text.clone()).into_any_element()]
        };
        let steps: Vec<gpui::AnyElement> = message
            .steps
            .iter()
            .enumerate()
            .map(|(position, step)| {
                let id = index * 100 + position;
                let open_sql = step.sql.clone();
                let grid_height = (30. + step.row_count.min(8) as f32 * 26.).max(60.);
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(if step.error.is_some() { colors.danger.opacity(0.6) } else { colors.border })
                    .bg(colors.background)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if step.error.is_some() { colors.danger } else if step.running { colors.text_muted } else { colors.success })
                                    .child(format!("{} {}", if step.running { "…" } else if step.error.is_some() { "✕" } else { "✓" }, step.title)),
                            )
                            .when_some(open_sql, |row, sql| {
                                row.child(
                                    Button::new(("ai-step-open", id), "Open in editor")
                                        .variant(ButtonVariant::Ghost)
                                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(AiPanelEvent::Insert(sql.clone())))),
                                )
                            }),
                    )
                    .when_some(step.sql.clone(), |card, sql| {
                        card.child(div().px_1().font_family(mono.clone()).text_xs().text_color(colors.text_muted).child(sql))
                    })
                    .when_some(step.approval.as_ref().map(|approval| (approval.reason.clone(), approval.estimate.clone(), approval.sender.is_some(), approval.decision)), |card, (reason, estimate, pending, decision)| {
                        card.child(div().text_xs().text_color(colors.text).child(reason))
                            .child(div().text_xs().text_color(colors.warning).child(estimate))
                            .when(pending, |card| {
                                card.child(
                                    div()
                                        .flex()
                                        .gap_2()
                                        .child(
                                            Button::new(("ai-approve", id), "Approve & run")
                                                .variant(ButtonVariant::Primary)
                                                .on_click(cx.listener(move |this, _, _, cx| this.decide(index, position, true, cx))),
                                        )
                                        .child(Button::new(("ai-reject", id), "Reject").on_click(cx.listener(move |this, _, _, cx| this.decide(index, position, false, cx)))),
                                )
                            })
                            .when(decision == Some(false), |card| card.child(div().text_xs().text_color(colors.text_faint).child("Rejected: nothing was changed.")))
                    })
                    .when_some(step.error.clone(), |card, error| card.child(div().text_xs().text_color(colors.danger).child(error)))
                    .when_some(step.grid.clone(), |card, grid| card.child(div().h(px(grid_height)).child(grid)))
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .when(message.role == Role::User, |bubble| bubble.bg(colors.elevated))
            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(tint).child(label))
            .children(body)
            .children(steps)
    }
}

impl Focusable for AiPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for AiPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let (config, preset) = super::provider(cx);
        let provider_label = if config.model.is_empty() { preset.label().to_string() } else { format!("{} · {}", preset.label(), config.model) };
        let busy = self.is_busy();
        let messages: Vec<_> = self.messages.iter().enumerate().map(|(index, message)| self.render_message(index, message, cx)).collect();
        let quick = |id: &'static str, label: &'static str, action: QuickAction, cx: &mut Context<Self>| {
            Button::new(id, label)
                .variant(ButtonVariant::Ghost)
                .disabled(busy)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(AiPanelEvent::QuickAction(action))))
        };
        div()
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.panel)
            .border_l_1()
            .border_color(colors.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(colors.accent).child(format!("✦ {}", super::ASSISTANT_NAME)))
                            .child(div().text_xs().text_color(colors.text_faint).child(provider_label)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .child(Button::new("ai-settings", "Settings").variant(ButtonVariant::Ghost).on_click(cx.listener(|_, _, _, cx| cx.emit(AiPanelEvent::OpenSettings))))
                            .child(Button::new("ai-clear", "Clear").variant(ButtonVariant::Ghost).on_click(cx.listener(|this, _, _, cx| this.clear(cx)))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .child(quick("ai-quick-write", "Write SQL", QuickAction::WriteSql, cx))
                    .child(quick("ai-quick-explain", "Explain", QuickAction::Explain, cx))
                    .child(quick("ai-quick-fix", "Fix error", QuickAction::Fix, cx))
                    .child(quick("ai-quick-optimize", "Optimize", QuickAction::Optimize, cx)),
            )
            .child(
                div()
                    .id("ai-messages")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(self.messages.is_empty(), |list| {
                        list.child(div().p_2().text_sm().text_color(colors.text_faint).child(
                            "Ask a question and press Enter, or type what you need and click Write SQL. Explain, Fix error and Optimize use the statement under the cursor. SQL is never run for you: use Insert, then run it yourself. Only table and column names are sent, never rows.",
                        ))
                    })
                    .children(messages)
                    .children(self.status.clone().map(|status| div().px_2().text_xs().text_color(colors.text_faint).child(status))),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .p_2()
                    .border_t_1()
                    .border_color(colors.border_subtle)
                    .child(div().flex_1().child(self.input.clone()))
                    .when(busy, |row| row.child(Button::new("ai-stop", "Stop").on_click(cx.listener(|this, _, _, cx| this.stop(cx))))),
            )
    }
}
