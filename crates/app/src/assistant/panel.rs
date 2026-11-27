use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ai::{AssistTask, ChatMessage, ChatRequest, StreamEvent};
use db_core::DatabaseSession;
use gpui::{
    App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, ScrollHandle, SharedString,
    Subscription, Task, Window, div, prelude::*,
};
use settings::AppSettings;
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, TextInput, TextInputEvent, ToastKind};

const HISTORY_MESSAGES: usize = 12;

pub enum AiPanelEvent {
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    User,
    Assistant,
    Error,
}

struct Message {
    role: Role,
    text: String,
}

enum Segment {
    Text(String),
    Code(String),
}

fn segments(text: &str) -> Vec<Segment> {
    let mut output = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("```") {
        let before = rest[..start].trim();
        if !before.is_empty() {
            output.push(Segment::Text(before.to_string()));
        }
        let after = &rest[start + 3..];
        let body_start = after.find('\n').map_or(after.len(), |newline| newline + 1);
        let body = &after[body_start..];
        match body.find("```") {
            Some(end) => {
                output.push(Segment::Code(body[..end].trim_end().to_string()));
                rest = &body[end + 3..];
            }
            None => {
                output.push(Segment::Code(body.trim_end().to_string()));
                rest = "";
            }
        }
    }
    let tail = rest.trim();
    if !tail.is_empty() {
        output.push(Segment::Text(tail.to_string()));
    }
    output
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
    _stream: Option<Task<()>>,
    _subscription: Subscription,
}

impl EventEmitter<AiPanelEvent> for AiPanel {}

impl AiPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new("Ask about your data, or describe a query…", cx));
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
            self.messages.push(Message {
                role: Role::Error,
                text: "Choose an AI provider and model first (AI Settings).".into(),
            });
            cx.emit(AiPanelEvent::OpenSettings);
            cx.notify();
            return;
        }
        self.messages.push(Message {
            role: Role::User,
            text: task.label(),
        });
        self.messages.push(Message {
            role: Role::Assistant,
            text: String::new(),
        });
        self.status = Some("Reading your schema…".into());
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let question = match &task {
            AssistTask::Chat(text) | AssistTask::GenerateSql(text) => text.clone(),
            other => other.label(),
        };
        let budget = cx.settings().ai.max_context_chars.clamp(2_000, 60_000);
        let session = context.session.clone();
        let database = context.database.clone();
        let sql_for_context = current_sql.clone();
        let context_task = db_runtime::spawn(cx, async move { super::gather_context(session, database, question, sql_for_context, budget).await });
        let dialect = context.dialect;
        self._stream = Some(cx.spawn(async move |this, cx| {
            let gathered = context_task.await;
            let Ok(Some((mut receiver, chat_task))) = this.update(cx, |this, cx| match gathered {
                Ok((schema, database)) => {
                    let mut messages = vec![ChatMessage::System(ai::system_prompt(dialect, &database, &schema))];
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
                    let request = ChatRequest { messages, tools: Vec::new() };
                    Some(super::stream(cx, request, cancel.clone()))
                }
                Err(error) => {
                    this.fail(format!("Couldn't read the schema: {error:#}"), cx);
                    None
                }
            }) else {
                return;
            };
            while let Some(event) = receiver.recv().await {
                if let StreamEvent::Text(text) = event {
                    let updated = this.update(cx, |this, cx| {
                        this.status = None;
                        if let Some(message) = this.messages.last_mut() {
                            message.text.push_str(&text);
                        }
                        this.scroll.scroll_to_bottom();
                        cx.notify();
                    });
                    if updated.is_err() {
                        return;
                    }
                }
            }
            let result = chat_task.await;
            this.update(cx, |this, cx| {
                this.cancel = None;
                this.status = None;
                match result {
                    Ok(result) => {
                        tracing::info!(
                            "ai reply finished: {} characters, {} sql blocks",
                            result.content.chars().count(),
                            ai::extract_sql_blocks(&result.content).len()
                        );
                        if let Some(message) = this.messages.last_mut()
                            && message.text.is_empty()
                        {
                            message.text = if result.content.is_empty() { "(no answer)".into() } else { result.content.clone() };
                        }
                        this.history.push(ChatMessage::Assistant {
                            content: result.content,
                            tool_calls: Vec::new(),
                        });
                    }
                    Err(error) => {
                        tracing::warn!("ai request failed: {error:#}");
                        this.fail(format!("{error:#}"), cx);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.cancel = None;
        self.status = None;
        if self.messages.last().is_some_and(|last| last.role == Role::Assistant && last.text.is_empty()) {
            self.messages.pop();
        }
        self.messages.push(Message { role: Role::Error, text: message });
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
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

    fn render_message(&self, index: usize, message: &Message, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        let (label, tint) = match message.role {
            Role::User => ("You", colors.text_muted),
            Role::Assistant => ("AI", colors.accent),
            Role::Error => ("Error", colors.danger),
        };
        let body: Vec<gpui::AnyElement> = if message.role == Role::Assistant {
            segments(&message.text)
                .into_iter()
                .enumerate()
                .map(|(position, segment)| match segment {
                    Segment::Text(text) => div().text_sm().text_color(colors.text).child(text).into_any_element(),
                    Segment::Code(code) => {
                        let id = index * 100 + position;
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
                            .child(div().p_2().font_family(mono.clone()).text_xs().text_color(colors.text).child(code))
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .px_1()
                                    .py_1()
                                    .border_t_1()
                                    .border_color(colors.border_subtle)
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
                                    .child(Button::new(("ai-copy", id), "Copy").variant(ButtonVariant::Ghost).on_click(cx.listener(move |_, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                                        cx.emit(AiPanelEvent::Toast(ToastKind::Info, "Copied SQL".into()));
                                    }))),
                            )
                            .into_any_element()
                    }
                })
                .collect()
        } else {
            vec![div().text_sm().text_color(if message.role == Role::Error { colors.danger } else { colors.text }).child(message.text.clone()).into_any_element()]
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .when(message.role == Role::User, |bubble| bubble.bg(colors.elevated))
            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(tint).child(label))
            .children(body)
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
                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child("AI Assistant"))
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
