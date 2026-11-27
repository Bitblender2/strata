use db_core::{ConnectionConfig, DriverKind, SslMode};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding, SharedString, Window, actions, div,
    prelude::*, px,
};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, Checkbox, SegmentedControl, TextInput, TextInputEvent};

use crate::{app_state, connections};

actions!(connection_form, [FocusNextField, FocusPreviousField]);

const KEY_CONTEXT: &str = "ConnectionForm";
const LABEL_WIDTH: f32 = 110.;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", FocusNextField, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-tab", FocusPreviousField, Some(KEY_CONTEXT)),
    ]);
}

pub enum ConnectionFormEvent {
    Saved { config: ConnectionConfig, connect: bool },
    Cancelled,
}

enum Status {
    Idle,
    Working(SharedString),
    Succeeded(SharedString),
    Failed(SharedString),
}

pub struct ConnectionForm {
    focus_handle: FocusHandle,
    id: String,
    is_new: bool,
    driver: DriverKind,
    ssl_mode: SslMode,
    read_only: bool,
    is_production: bool,
    name: Entity<TextInput>,
    host: Entity<TextInput>,
    port: Entity<TextInput>,
    username: Entity<TextInput>,
    password: Entity<TextInput>,
    database: Entity<TextInput>,
    status: Status,
    _subscriptions: Vec<gpui::Subscription>,
}

impl EventEmitter<ConnectionFormEvent> for ConnectionForm {}

fn input(cx: &mut Context<ConnectionForm>, placeholder: &str, value: &str) -> Entity<TextInput> {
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

impl ConnectionForm {
    pub fn new(existing: Option<ConnectionConfig>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let is_new = existing.is_none();
        let config = existing.unwrap_or_else(|| ConnectionConfig::new(uuid::Uuid::new_v4().to_string(), DriverKind::Postgres));
        let name = input(cx, "Local PostgreSQL", &config.name);
        let host = input(cx, "localhost", &config.host);
        let port = input(cx, &config.driver.default_port().to_string(), &config.port.to_string());
        let username = input(cx, config.driver.default_user(), &config.username);
        let password_placeholder = if is_new { "Password" } else { "Saved in Keychain (leave blank to keep)" };
        let password = input(cx, password_placeholder, "");
        password.update(cx, |input, cx| input.set_masked(true, cx));
        let database = input(cx, "", config.database.as_deref().unwrap_or_default());

        let mut subscriptions = Vec::new();
        for field in [&name, &host, &port, &username, &password, &database] {
            subscriptions.push(cx.subscribe(field, |this, _, event: &TextInputEvent, cx| {
                if let TextInputEvent::Submitted(_) = event {
                    this.save(true, cx);
                }
            }));
        }

        let form = Self {
            focus_handle: cx.focus_handle(),
            id: config.id,
            is_new,
            driver: config.driver,
            ssl_mode: config.ssl_mode,
            read_only: config.read_only,
            is_production: config.is_production,
            name,
            host,
            port,
            username,
            password,
            database,
            status: Status::Idle,
            _subscriptions: subscriptions,
        };
        form.update_database_placeholder(cx);
        let first = form.name.focus_handle(cx);
        window.focus(&first, cx);
        form
    }

    fn fields(&self) -> [&Entity<TextInput>; 6] {
        [&self.name, &self.host, &self.port, &self.username, &self.password, &self.database]
    }

    fn move_focus(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let handles: Vec<FocusHandle> = self.fields().iter().map(|field| field.focus_handle(cx)).collect();
        let current = handles.iter().position(|handle| handle.is_focused(window)).unwrap_or(0);
        let next = (current as isize + step).rem_euclid(handles.len() as isize) as usize;
        window.focus(&handles[next], cx);
    }

    fn focus_next(&mut self, _: &FocusNextField, window: &mut Window, cx: &mut Context<Self>) {
        self.move_focus(1, window, cx);
    }

    fn focus_previous(&mut self, _: &FocusPreviousField, window: &mut Window, cx: &mut Context<Self>) {
        self.move_focus(-1, window, cx);
    }

    fn update_database_placeholder(&self, cx: &mut Context<Self>) {
        let placeholder = match self.driver {
            DriverKind::Postgres => "postgres (default)",
            DriverKind::MySql => "All databases",
        };
        self.database.update(cx, |input, cx| input.set_placeholder(placeholder, cx));
    }

    fn set_driver(&mut self, driver: DriverKind, cx: &mut Context<Self>) {
        if driver == self.driver {
            return;
        }
        let previous = self.driver;
        self.driver = driver;
        let port_text = self.port.read(cx).text().to_string();
        if port_text.is_empty() || port_text == previous.default_port().to_string() {
            self.port.update(cx, |input, cx| input.set_text(driver.default_port().to_string(), cx));
        }
        let user_text = self.username.read(cx).text().to_string();
        if user_text.is_empty() || user_text == previous.default_user() {
            self.username.update(cx, |input, cx| input.set_text(driver.default_user(), cx));
        }
        self.update_database_placeholder(cx);
        self.status = Status::Idle;
        cx.notify();
    }

    fn build_config(&self, cx: &App) -> Result<ConnectionConfig, String> {
        let text = |field: &Entity<TextInput>| field.read(cx).text().trim().to_string();
        let host = text(&self.host);
        if host.is_empty() {
            return Err("Host is required.".into());
        }
        let port_text = text(&self.port);
        let port = if port_text.is_empty() {
            self.driver.default_port()
        } else {
            port_text.parse::<u16>().map_err(|_| format!("“{port_text}” is not a valid port."))?
        };
        let database = text(&self.database);
        Ok(ConnectionConfig {
            id: self.id.clone(),
            name: text(&self.name),
            driver: self.driver,
            host,
            port,
            username: text(&self.username),
            database: (!database.is_empty()).then_some(database),
            ssl_mode: self.ssl_mode,
            read_only: self.read_only,
            is_production: self.is_production,
        })
    }

    fn typed_password(&self, cx: &App) -> Option<String> {
        let password = self.password.read(cx).text().to_string();
        (!password.is_empty()).then_some(password)
    }

    fn test(&mut self, cx: &mut Context<Self>) {
        let config = match self.build_config(cx) {
            Ok(config) => config,
            Err(message) => {
                self.status = Status::Failed(message.into());
                cx.notify();
                return;
            }
        };
        let typed = self.typed_password(cx);
        let is_new = self.is_new;
        self.status = Status::Working("Testing connection…".into());
        let task = db_runtime::spawn(cx, async move {
            let password = match typed {
                Some(password) => Some(password),
                None if !is_new => connections::load_password(&config.id).await?,
                None => None,
            };
            connections::test(config, password).await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.status = match result {
                    Ok(info) => Status::Succeeded(format!("Connected: {}", info.version).into()),
                    Err(error) => Status::Failed(format!("{error:#}").into()),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn save(&mut self, connect: bool, cx: &mut Context<Self>) {
        if matches!(self.status, Status::Working(_)) {
            return;
        }
        let config = match self.build_config(cx) {
            Ok(config) => config,
            Err(message) => {
                self.status = Status::Failed(message.into());
                cx.notify();
                return;
            }
        };
        let typed = self.typed_password(cx);
        let is_new = self.is_new;
        let store = app_state::store(cx);
        let saved = config.clone();
        self.status = Status::Working("Saving…".into());
        let task = db_runtime::spawn(cx, async move {
            store.save_connection(&saved).await?;
            if typed.is_some() || is_new {
                connections::store_password(&saved.id, typed).await?;
            }
            Ok(())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.status = Status::Idle;
                        cx.emit(ConnectionFormEvent::Saved { config, connect });
                    }
                    Err(error) => this.status = Status::Failed(format!("Could not save: {error:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn field_row(&self, label: &'static str, field: impl IntoElement, cx: &App) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(div().w(px(LABEL_WIDTH)).flex_none().text_sm().text_color(colors.text_muted).child(label))
            .child(div().flex_1().child(field))
    }

    fn render_status(&self, cx: &App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let (text, color) = match &self.status {
            Status::Idle => (SharedString::default(), colors.text_faint),
            Status::Working(text) => (text.clone(), colors.text_muted),
            Status::Succeeded(text) => (text.clone(), colors.success),
            Status::Failed(text) => (text.clone(), colors.danger),
        };
        div().min_h(px(20.)).text_sm().text_color(color).child(text)
    }
}

impl Focusable for ConnectionForm {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ConnectionForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let working = matches!(self.status, Status::Working(_));
        let driver_index = DriverKind::ALL.iter().position(|driver| *driver == self.driver).unwrap_or(0);
        let ssl_index = SslMode::ALL.iter().position(|mode| *mode == self.ssl_mode).unwrap_or(1);
        let title = if self.is_new { "New Connection" } else { "Edit Connection" };

        div()
            .id("connection-form")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_previous))
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_6()
                    .max_w(px(620.))
                    .child(div().text_lg().font_weight(gpui::FontWeight::SEMIBOLD).text_color(colors.text).child(title))
                    .child(self.field_row(
                        "Type",
                        SegmentedControl::new("form-driver", DriverKind::ALL.map(DriverKind::label), driver_index)
                            .on_select({
                                let this = cx.entity();
                                move |index, _, cx| {
                                    this.update(cx, |form, cx| form.set_driver(DriverKind::ALL[index], cx));
                                }
                            }),
                        cx,
                    ))
                    .child(self.field_row("Name", self.name.clone(), cx))
                    .child(self.field_row(
                        "Host / Port",
                        div()
                            .flex()
                            .gap_2()
                            .child(div().flex_1().child(self.host.clone()))
                            .child(div().w(px(90.)).child(self.port.clone())),
                        cx,
                    ))
                    .child(self.field_row("User", self.username.clone(), cx))
                    .child(self.field_row("Password", self.password.clone(), cx))
                    .child(self.field_row("Database", self.database.clone(), cx))
                    .child(self.field_row(
                        "SSL",
                        SegmentedControl::new("form-ssl", SslMode::ALL.map(SslMode::label), ssl_index).on_select({
                            let this = cx.entity();
                            move |index, _, cx| {
                                this.update(cx, |form, cx| {
                                    form.ssl_mode = SslMode::ALL[index];
                                    cx.notify();
                                });
                            }
                        }),
                        cx,
                    ))
                    .child(self.field_row(
                        "Safety",
                        div()
                            .flex()
                            .gap_5()
                            .child(Checkbox::new("form-read-only", "Read-only", self.read_only).on_toggle(cx.listener(
                                |this, _, _, cx| {
                                    this.read_only = !this.read_only;
                                    cx.notify();
                                },
                            )))
                            .child(
                                Checkbox::new("form-production", "Production", self.is_production).on_toggle(cx.listener(
                                    |this, _, _, cx| {
                                        this.is_production = !this.is_production;
                                        cx.notify();
                                    },
                                )),
                            ),
                        cx,
                    ))
                    .child(div().pl(px(LABEL_WIDTH + 12.)).child(self.render_status(cx)))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .pl(px(LABEL_WIDTH + 12.))
                            .child(
                                Button::new("form-test", "Test Connection")
                                    .disabled(working)
                                    .on_click(cx.listener(|this, _, _, cx| this.test(cx))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        Button::new("form-cancel", "Cancel")
                                            .variant(ButtonVariant::Ghost)
                                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ConnectionFormEvent::Cancelled))),
                                    )
                                    .child(
                                        Button::new("form-save", "Save")
                                            .disabled(working)
                                            .on_click(cx.listener(|this, _, _, cx| this.save(false, cx))),
                                    )
                                    .child(
                                        Button::new("form-save-connect", "Save & Connect")
                                            .variant(ButtonVariant::Primary)
                                            .disabled(working)
                                            .on_click(cx.listener(|this, _, _, cx| this.save(true, cx))),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .pl(px(LABEL_WIDTH + 12.))
                            .text_xs()
                            .text_color(colors.text_faint)
                            .child("Passwords are stored in the macOS Keychain, never in Strata's files. Production connections will block AI writes."),
                    ),
            )
    }
}
