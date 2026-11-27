use ai::{ChatMessage, ChatRequest, ProviderConfig, ProviderPreset};
use gpui::{App, Context, Entity, EventEmitter, FontWeight, SharedString, Subscription, Window, div, prelude::*, px};
use settings::{AiSettings, AppSettings};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, Checkbox, Dropdown, DropdownEvent, TextInput, ToastKind, dropdown};

use super::API_KEY_ACCOUNT;

const LABEL_WIDTH: f32 = 130.;

pub enum AiSettingsEvent {
    Toast(ToastKind, SharedString),
}

enum Status {
    Idle,
    Working(SharedString),
    Succeeded(SharedString),
    Failed(SharedString),
}

pub struct AiSettingsView {
    preset: ProviderPreset,
    preset_dropdown: Entity<Dropdown>,
    base_url: Entity<TextInput>,
    model: Entity<TextInput>,
    models: Option<Entity<Dropdown>>,
    model_names: Vec<String>,
    api_key: Entity<TextInput>,
    temperature: Entity<TextInput>,
    azure_version: Entity<TextInput>,
    context_chars: Entity<TextInput>,
    has_saved_key: bool,
    agent_can_query: bool,
    max_agent_steps: u32,
    status: Status,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AiSettingsEvent> for AiSettingsView {}

fn input(cx: &mut Context<AiSettingsView>, placeholder: &str, value: &str) -> Entity<TextInput> {
    let placeholder = placeholder.to_string();
    let value = value.to_string();
    cx.new(move |cx| {
        let mut input = TextInput::new(placeholder, cx);
        if !value.is_empty() {
            input.set_text(value, cx);
        }
        input
    })
}

impl AiSettingsView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let current = cx.settings().ai.clone();
        let preset = ProviderPreset::parse(&current.provider);
        let preset_index = ProviderPreset::ALL.iter().position(|candidate| *candidate == preset).unwrap_or(0);
        let preset_dropdown = dropdown(cx, ProviderPreset::ALL.iter().map(|preset| SharedString::from(preset.label())).collect(), preset_index, 220.);
        let base_url = input(cx, "https://…/v1", &current.base_url);
        let model = input(cx, "model id, e.g. gpt-4o-mini or llama3.1", &current.model);
        let api_key = input(cx, "API key", "");
        api_key.update(cx, |input, cx| input.set_masked(true, cx));
        let temperature = input(cx, "0.2", &current.temperature.to_string());
        let azure_version = input(cx, "2024-10-21", &current.azure_api_version);
        let context_chars = input(cx, "12000", &current.max_context_chars.to_string());
        let subscriptions = vec![cx.subscribe(&preset_dropdown, |this, _, event: &DropdownEvent, cx| {
            let DropdownEvent::Changed(index) = event;
            let previous = this.preset;
            this.preset = ProviderPreset::ALL[*index];
            let typed = this.base_url.read(cx).text().to_string();
            if typed.is_empty() || typed == previous.default_base_url() {
                let url = this.preset.default_base_url();
                this.base_url.update(cx, |input, cx| input.set_text(url, cx));
            }
            this.models = None;
            cx.notify();
        })];
        let mut view = Self {
            preset,
            preset_dropdown,
            base_url,
            model,
            models: None,
            model_names: Vec::new(),
            api_key,
            temperature,
            azure_version,
            context_chars,
            has_saved_key: false,
            agent_can_query: current.agent_can_query,
            max_agent_steps: current.max_agent_steps,
            status: Status::Idle,
            _subscriptions: subscriptions,
        };
        view.check_saved_key(cx);
        view
    }

    pub fn title(&self) -> SharedString {
        "AI Settings · Ciel".into()
    }

    fn check_saved_key(&mut self, cx: &mut Context<Self>) {
        let task = db_runtime::spawn_blocking(cx, || Ok(secrets::get(API_KEY_ACCOUNT)?.is_some()));
        cx.spawn(async move |this, cx| {
            if let Ok(saved) = task.await {
                this.update(cx, |this, cx| {
                    this.has_saved_key = saved;
                    let placeholder = if saved { "Saved in Keychain (leave blank to keep)" } else { "API key" };
                    this.api_key.update(cx, |input, cx| input.set_placeholder(placeholder, cx));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn form_settings(&self, cx: &App) -> AiSettings {
        let text = |field: &Entity<TextInput>| field.read(cx).text().trim().to_string();
        let defaults = AiSettings::default();
        AiSettings {
            provider: self.preset.id().into(),
            base_url: text(&self.base_url),
            model: text(&self.model),
            temperature: text(&self.temperature).parse().unwrap_or(defaults.temperature),
            azure_api_version: Some(text(&self.azure_version)).filter(|value| !value.is_empty()).unwrap_or(defaults.azure_api_version),
            max_context_chars: text(&self.context_chars).parse().unwrap_or(defaults.max_context_chars),
            agent_can_query: self.agent_can_query,
            max_agent_steps: self.max_agent_steps,
        }
    }

    fn form_config(&self, cx: &App) -> ProviderConfig {
        let settings = self.form_settings(cx);
        ProviderConfig {
            base_url: settings.base_url,
            model: settings.model,
            temperature: settings.temperature,
            azure: self.preset.is_azure(),
            azure_api_version: settings.azure_api_version,
        }
    }

    fn typed_key(&self, cx: &App) -> Option<String> {
        Some(self.api_key.read(cx).text().trim().to_string()).filter(|key| !key.is_empty())
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let form = self.form_settings(cx);
        settings::update(cx, |settings| settings.ai = form);
        if let Some(key) = self.typed_key(cx) {
            let task = db_runtime::spawn_blocking(cx, move || secrets::set(API_KEY_ACCOUNT, &key));
            cx.spawn(async move |this, cx| {
                let result = task.await;
                this.update(cx, |this, cx| {
                    match result {
                        Ok(()) => {
                            this.has_saved_key = true;
                            this.api_key.update(cx, |input, cx| {
                                input.set_text("", cx);
                                input.set_placeholder("Saved in Keychain (leave blank to keep)", cx);
                            });
                        }
                        Err(error) => cx.emit(AiSettingsEvent::Toast(ToastKind::Error, format!("Could not save the key: {error:#}").into())),
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.emit(AiSettingsEvent::Toast(ToastKind::Success, "AI settings saved".into()));
        cx.notify();
    }

    fn remove_key(&mut self, cx: &mut Context<Self>) {
        let task = db_runtime::spawn_blocking(cx, || secrets::delete(API_KEY_ACCOUNT));
        cx.spawn(async move |this, cx| {
            task.await.ok();
            this.update(cx, |this, cx| {
                this.has_saved_key = false;
                this.api_key.update(cx, |input, cx| input.set_placeholder("API key", cx));
                cx.emit(AiSettingsEvent::Toast(ToastKind::Info, "API key removed from Keychain".into()));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn resolved_key(&self, cx: &App) -> Option<String> {
        self.typed_key(cx)
    }

    fn test(&mut self, cx: &mut Context<Self>) {
        let config = self.form_config(cx);
        let typed = self.resolved_key(cx);
        let needs_key = self.preset.needs_key();
        self.status = Status::Working("Asking the model…".into());
        let task = db_runtime::spawn_blocking(cx, move || {
            let key = match typed {
                Some(key) => Some(key),
                None => secrets::get(API_KEY_ACCOUNT)?,
            };
            if needs_key && key.is_none() {
                anyhow::bail!("Enter an API key first");
            }
            let request = ChatRequest {
                messages: vec![ChatMessage::User("Reply with exactly the word OK.".into())],
                tools: Vec::new(),
            };
            let started = std::time::Instant::now();
            let result = ai::stream_chat(&config, key.as_deref(), &request, |_| true)?;
            Ok((result.content, started.elapsed()))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.status = match result {
                    Ok((reply, elapsed)) => Status::Succeeded(
                        format!("Model replied “{}” in {:.1} s", reply.trim().chars().take(60).collect::<String>(), elapsed.as_secs_f32()).into(),
                    ),
                    Err(error) => Status::Failed(format!("{error:#}").into()),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn load_models(&mut self, cx: &mut Context<Self>) {
        let config = self.form_config(cx);
        let typed = self.resolved_key(cx);
        self.status = Status::Working("Loading models…".into());
        let task = db_runtime::spawn_blocking(cx, move || {
            let key = match typed {
                Some(key) => Some(key),
                None => secrets::get(API_KEY_ACCOUNT)?,
            };
            ai::list_models(&config, key.as_deref())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(models) if !models.is_empty() => {
                        let current = this.model.read(cx).text().to_string();
                        let selected = models.iter().position(|model| *model == current).unwrap_or(0);
                        let picker = dropdown(cx, models.iter().cloned().map(SharedString::from).collect(), selected, 320.);
                        this._subscriptions.push(cx.subscribe(&picker, |this, _, event: &DropdownEvent, cx| {
                            let DropdownEvent::Changed(index) = event;
                            if let Some(name) = this.model_names.get(*index).cloned() {
                                this.model.update(cx, |input, cx| input.set_text(name, cx));
                            }
                        }));
                        this.status = Status::Succeeded(format!("{} models available", models.len()).into());
                        this.model_names = models;
                        this.models = Some(picker);
                    }
                    Ok(_) => this.status = Status::Failed("The provider returned no models".into()),
                    Err(error) => this.status = Status::Failed(format!("{error:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn row(&self, label: &'static str, field: impl IntoElement, cx: &App) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(div().w(px(LABEL_WIDTH)).flex_none().text_sm().text_color(colors.text_muted).child(label))
            .child(div().flex_1().child(field))
    }
}

impl Render for AiSettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let working = matches!(self.status, Status::Working(_));
        let (status_text, status_color) = match &self.status {
            Status::Idle => (SharedString::default(), colors.text_faint),
            Status::Working(text) => (text.clone(), colors.text_muted),
            Status::Succeeded(text) => (text.clone(), colors.success),
            Status::Failed(text) => (text.clone(), colors.danger),
        };
        let privacy = if self.preset.is_local() {
            "Runs on your Mac: nothing leaves this computer."
        } else {
            if self.agent_can_query {
                "Strata sends the provider your question, the SQL in the editor, the relevant table and column names, and (because live data is on) up to 50 rows from each read-only query Ciel runs."
            } else {
                "Strata sends the provider your question, the SQL in the editor, and the names and types of the relevant tables and columns. Table rows are never sent."
            }
        };
        div().id("ai-settings").size_full().overflow_y_scroll().child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_6()
                .max_w(px(680.))
                .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child("AI Settings · Ciel"))
                .child(div().text_sm().text_color(colors.text_muted).child(
                    "Choose the model that powers Ciel, Strata's assistant. Any service that speaks the OpenAI chat-completions API works: pick a preset or choose Custom and paste its base URL.",
                ))
                .child(self.row("Provider", self.preset_dropdown.clone(), cx))
                .child(self.row("Base URL", self.base_url.clone(), cx))
                .child(self.row(
                    "Model",
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1().child(self.model.clone()))
                        .child(Button::new("ai-load-models", "Load models").disabled(working).on_click(cx.listener(|this, _, _, cx| this.load_models(cx)))),
                    cx,
                ))
                .children(self.models.clone().map(|picker| self.row("Available", picker, cx)))
                .when(self.preset.needs_key() || self.preset == ProviderPreset::Custom, |form| {
                    form.child(self.row(
                        "API key",
                        div()
                            .flex()
                            .gap_2()
                            .child(div().flex_1().child(self.api_key.clone()))
                            .when(self.has_saved_key, |row| {
                                row.child(Button::new("ai-remove-key", "Remove").variant(ButtonVariant::Ghost).on_click(cx.listener(|this, _, _, cx| this.remove_key(cx))))
                            }),
                        cx,
                    ))
                })
                .when(self.preset.is_azure(), |form| form.child(self.row("API version", self.azure_version.clone(), cx)))
                .child(self.row(
                    "Live data",
                    Checkbox::new("ai-agent-query", "Let Ciel run read-only queries to answer questions", self.agent_can_query).on_toggle(cx.listener(|this, _, _, cx| {
                        this.agent_can_query = !this.agent_can_query;
                        cx.notify();
                    })),
                    cx,
                ))
                .child(div().pl(px(LABEL_WIDTH + 12.)).text_xs().text_color(colors.text_faint).child(
                    "Queries run in a read-only transaction with a 15 s timeout, and anything that could change data is refused. Up to 50 rows of each result are sent to the AI provider.",
                ))
                .child(self.row("Temperature", self.temperature.clone(), cx))
                .child(self.row("Schema budget", self.context_chars.clone(), cx))
                .child(div().pl(px(LABEL_WIDTH + 12.)).text_xs().text_color(colors.text_faint).child(
                    "Schema budget is the most characters of table and column names sent with each request (about 4 characters per token).",
                ))
                .child(div().pl(px(LABEL_WIDTH + 12.)).min_h(px(20.)).text_sm().text_color(status_color).child(status_text))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .pl(px(LABEL_WIDTH + 12.))
                        .child(Button::new("ai-test", "Test").disabled(working).on_click(cx.listener(|this, _, _, cx| this.test(cx))))
                        .child(Button::new("ai-save", "Save").variant(ButtonVariant::Primary).on_click(cx.listener(|this, _, _, cx| this.save(cx)))),
                )
                .child(div().pl(px(LABEL_WIDTH + 12.)).text_xs().text_color(colors.text_faint).child(privacy))
                .child(div().pl(px(LABEL_WIDTH + 12.)).text_xs().text_color(colors.text_faint).child("API keys are stored in the macOS Keychain, never in settings.toml.")),
        )
    }
}
