use db_core::{AiAccess, ConnectionConfig, DriverKind, SshConfig, SslMode, TlsFiles};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding, PathPromptOptions, SharedString, Window,
    actions, div, prelude::*, px,
};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, Checkbox, SegmentedControl, TextInput, TextInputEvent};

use crate::{app_state, connections};

actions!(connection_form, [FocusNextField, FocusPreviousField]);

const KEY_CONTEXT: &str = "ConnectionForm";
const LABEL_WIDTH: f32 = 110.;
const DEFAULT_SSH_PORT: u16 = 22;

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

#[derive(Clone, Copy)]
enum PathField {
    SqliteFile,
    CaFile,
    CertFile,
    KeyFile,
    SshKey,
}

pub struct ConnectionForm {
    focus_handle: FocusHandle,
    id: String,
    is_new: bool,
    driver: DriverKind,
    ssl_mode: SslMode,
    read_only: bool,
    is_production: bool,
    ai_access: AiAccess,
    use_ssh: bool,
    name: Entity<TextInput>,
    host: Entity<TextInput>,
    port: Entity<TextInput>,
    username: Entity<TextInput>,
    password: Entity<TextInput>,
    database: Entity<TextInput>,
    sqlite_file: Entity<TextInput>,
    ca_file: Entity<TextInput>,
    cert_file: Entity<TextInput>,
    key_file: Entity<TextInput>,
    ssh_host: Entity<TextInput>,
    ssh_port: Entity<TextInput>,
    ssh_user: Entity<TextInput>,
    ssh_key: Entity<TextInput>,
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

fn optional(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or_default()
}

impl ConnectionForm {
    pub fn new(existing: Option<ConnectionConfig>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let is_new = existing.is_none();
        let config = existing.unwrap_or_else(|| ConnectionConfig::new(uuid::Uuid::new_v4().to_string(), DriverKind::Postgres));
        let file_based = config.driver.is_file_based();
        let name = input(cx, "Local PostgreSQL", &config.name);
        let host = input(cx, "localhost", if file_based { "localhost" } else { &config.host });
        let port_text = if file_based { DriverKind::Postgres.default_port().to_string() } else { config.port.to_string() };
        let port = input(cx, &config.driver.default_port().to_string(), &port_text);
        let username = input(cx, config.driver.default_user(), &config.username);
        let password_placeholder = if is_new { "Password" } else { "Saved in Keychain (leave blank to keep)" };
        let password = input(cx, password_placeholder, "");
        password.update(cx, |input, cx| input.set_masked(true, cx));
        let database = input(cx, "", config.database.as_deref().unwrap_or_default());
        let sqlite_file = input(cx, "/path/to/database.sqlite", if file_based { &config.host } else { "" });
        let ca_file = input(cx, "CA certificate (.pem / .crt)", optional(&config.tls.ca_path));
        let cert_file = input(cx, "Client certificate (optional)", optional(&config.tls.cert_path));
        let key_file = input(cx, "Client key (optional)", optional(&config.tls.key_path));
        let ssh = config.ssh.clone();
        let ssh_host = input(cx, "bastion.example.com or a ~/.ssh/config alias", ssh.as_ref().map_or("", |ssh| ssh.host.as_str()));
        let ssh_port = input(cx, "22", &ssh.as_ref().map_or(DEFAULT_SSH_PORT, |ssh| ssh.port).to_string());
        let ssh_user = input(cx, "deploy", ssh.as_ref().map_or("", |ssh| ssh.user.as_str()));
        let ssh_key = input(cx, "~/.ssh/id_ed25519 (optional; agent and ~/.ssh/config are used)", ssh.as_ref().map_or("", |ssh| optional(&ssh.key_path)));

        let mut subscriptions = Vec::new();
        for field in [
            &name, &host, &port, &username, &password, &database, &sqlite_file, &ca_file, &cert_file, &key_file, &ssh_host, &ssh_port, &ssh_user,
            &ssh_key,
        ] {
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
            ai_access: config.ai_access,
            use_ssh: ssh.is_some(),
            name,
            host,
            port,
            username,
            password,
            database,
            sqlite_file,
            ca_file,
            cert_file,
            key_file,
            ssh_host,
            ssh_port,
            ssh_user,
            ssh_key,
            status: Status::Idle,
            _subscriptions: subscriptions,
        };
        form.update_database_placeholder(cx);
        let first = form.name.focus_handle(cx);
        window.focus(&first, cx);
        form
    }

    fn show_certificates(&self) -> bool {
        !self.driver.is_file_based() && self.ssl_mode != SslMode::Disable
    }

    fn visible_fields(&self) -> Vec<Entity<TextInput>> {
        let mut fields = vec![self.name.clone()];
        if self.driver.is_file_based() {
            fields.push(self.sqlite_file.clone());
            return fields;
        }
        fields.extend([self.host.clone(), self.port.clone(), self.username.clone(), self.password.clone(), self.database.clone()]);
        if self.show_certificates() {
            fields.extend([self.ca_file.clone(), self.cert_file.clone(), self.key_file.clone()]);
        }
        if self.use_ssh {
            fields.extend([self.ssh_host.clone(), self.ssh_port.clone(), self.ssh_user.clone(), self.ssh_key.clone()]);
        }
        fields
    }

    fn move_focus(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let handles: Vec<FocusHandle> = self.visible_fields().iter().map(|field| field.focus_handle(cx)).collect();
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
            DriverKind::Sqlite => "",
        };
        self.database.update(cx, |input, cx| input.set_placeholder(placeholder, cx));
    }

    fn set_driver(&mut self, driver: DriverKind, cx: &mut Context<Self>) {
        if driver == self.driver {
            return;
        }
        let previous = self.driver;
        self.driver = driver;
        if !driver.is_file_based() {
            let port_text = self.port.read(cx).text().to_string();
            if port_text.is_empty() || port_text == previous.default_port().to_string() {
                self.port.update(cx, |input, cx| input.set_text(driver.default_port().to_string(), cx));
            }
            let user_text = self.username.read(cx).text().to_string();
            if user_text.is_empty() || user_text == previous.default_user() {
                self.username.update(cx, |input, cx| input.set_text(driver.default_user(), cx));
            }
        }
        self.update_database_placeholder(cx);
        self.status = Status::Idle;
        cx.notify();
    }

    fn browse(&mut self, field: PathField, cx: &mut Context<Self>) {
        let target = match field {
            PathField::SqliteFile => self.sqlite_file.clone(),
            PathField::CaFile => self.ca_file.clone(),
            PathField::CertFile => self.cert_file.clone(),
            PathField::KeyFile => self.key_file.clone(),
            PathField::SshKey => self.ssh_key.clone(),
        };
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |_, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(path) = paths.into_iter().next()
            {
                let text = path.to_string_lossy().into_owned();
                target.update(cx, |input, cx| input.set_text(text, cx));
            }
        })
        .detach();
    }

    fn build_config(&self, cx: &App) -> Result<ConnectionConfig, String> {
        let text = |field: &Entity<TextInput>| field.read(cx).text().trim().to_string();
        let maybe = |field: &Entity<TextInput>| Some(text(field)).filter(|value| !value.is_empty());
        if self.driver.is_file_based() {
            let file = text(&self.sqlite_file);
            if file.is_empty() {
                return Err("Choose a SQLite database file.".into());
            }
            let mut config = ConnectionConfig::new(self.id.clone(), self.driver);
            config.name = text(&self.name);
            config.host = file;
            config.username = String::new();
            config.read_only = self.read_only;
            config.is_production = self.is_production;
            config.ai_access = self.ai_access;
            return Ok(config);
        }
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
        let ssh = if self.use_ssh {
            let ssh_host = text(&self.ssh_host);
            if ssh_host.is_empty() {
                return Err("Enter the SSH host, or turn the SSH tunnel off.".into());
            }
            let ssh_port_text = text(&self.ssh_port);
            let ssh_port = if ssh_port_text.is_empty() {
                DEFAULT_SSH_PORT
            } else {
                ssh_port_text.parse::<u16>().map_err(|_| format!("“{ssh_port_text}” is not a valid SSH port."))?
            };
            Some(SshConfig {
                host: ssh_host,
                port: ssh_port,
                user: text(&self.ssh_user),
                key_path: maybe(&self.ssh_key),
            })
        } else {
            None
        };
        let tls = if self.show_certificates() {
            TlsFiles {
                ca_path: maybe(&self.ca_file),
                cert_path: maybe(&self.cert_file),
                key_path: maybe(&self.key_file),
            }
        } else {
            TlsFiles::default()
        };
        if self.ssl_mode.verifies() && tls.ca_path.is_none() {
            return Err("Verify modes need a CA certificate file.".into());
        }
        Ok(ConnectionConfig {
            id: self.id.clone(),
            name: text(&self.name),
            driver: self.driver,
            host,
            port,
            username: text(&self.username),
            database: maybe(&self.database),
            ssl_mode: self.ssl_mode,
            read_only: self.read_only,
            is_production: self.is_production,
            ssh,
            tls,
            ai_access: self.ai_access,
        })
    }

    fn typed_password(&self, cx: &App) -> Option<String> {
        let password = self.password.read(cx).text().to_string();
        (!password.is_empty() && !self.driver.is_file_based()).then_some(password)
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
        let via = if config.ssh.is_some() { "Opening SSH tunnel and testing…" } else { "Testing connection…" };
        self.status = Status::Working(via.into());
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
            if typed.is_some() || (is_new && !saved.driver.is_file_based()) {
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

    fn file_row(&self, label: &'static str, input: &Entity<TextInput>, field: PathField, id: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        self.field_row(
            label,
            div()
                .flex()
                .gap_2()
                .child(div().flex_1().child(input.clone()))
                .child(Button::new(id, "Browse…").on_click(cx.listener(move |this, _, _, cx| this.browse(field, cx)))),
            cx,
        )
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

    fn section_title(title: &'static str, cx: &App) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .pt_2()
            .text_xs()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(colors.text_faint)
            .child(title.to_uppercase())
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
        let file_based = self.driver.is_file_based();

        let mut form = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_6()
            .max_w(px(660.))
            .child(div().text_lg().font_weight(gpui::FontWeight::SEMIBOLD).text_color(colors.text).child(title))
            .child(self.field_row(
                "Type",
                SegmentedControl::new("form-driver", DriverKind::ALL.map(DriverKind::label), driver_index).on_select({
                    let this = cx.entity();
                    move |index, _, cx| {
                        this.update(cx, |form, cx| form.set_driver(DriverKind::ALL[index], cx));
                    }
                }),
                cx,
            ))
            .child(self.field_row("Name", self.name.clone(), cx));

        if file_based {
            form = form.child(self.file_row("File", &self.sqlite_file.clone(), PathField::SqliteFile, "form-browse-sqlite", cx));
        } else {
            form = form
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
                .child(Self::section_title("Encryption", cx))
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
                ));
            if self.show_certificates() {
                form = form
                    .child(self.file_row("CA certificate", &self.ca_file.clone(), PathField::CaFile, "form-browse-ca", cx))
                    .child(self.file_row("Client cert", &self.cert_file.clone(), PathField::CertFile, "form-browse-cert", cx))
                    .child(self.file_row("Client key", &self.key_file.clone(), PathField::KeyFile, "form-browse-key", cx))
                    .child(div().pl(px(LABEL_WIDTH + 12.)).text_xs().text_color(colors.text_faint).child(
                        "Verify CA checks the server's certificate against this CA; Verify full also checks the host name. Client files are only needed if the server asks for them.",
                    ));
            }
            form = form
                .child(Self::section_title("SSH tunnel", cx))
                .child(self.field_row(
                    "",
                    Checkbox::new("form-ssh", "Connect through an SSH tunnel", self.use_ssh).on_toggle(cx.listener(|this, _, _, cx| {
                        this.use_ssh = !this.use_ssh;
                        cx.notify();
                    })),
                    cx,
                ));
            if self.use_ssh {
                form = form
                    .child(self.field_row(
                        "SSH host / port",
                        div()
                            .flex()
                            .gap_2()
                            .child(div().flex_1().child(self.ssh_host.clone()))
                            .child(div().w(px(90.)).child(self.ssh_port.clone())),
                        cx,
                    ))
                    .child(self.field_row("SSH user", self.ssh_user.clone(), cx))
                    .child(self.file_row("SSH key", &self.ssh_key.clone(), PathField::SshKey, "form-browse-ssh-key", cx))
                    .child(div().pl(px(LABEL_WIDTH + 12.)).text_xs().text_color(colors.text_faint).child(
                        "Uses your Mac's ssh with your keys, ssh-agent and ~/.ssh/config. Host and Port above are as seen from the SSH server (often localhost). Password-only SSH logins aren't supported.",
                    ));
            }
        }

        form = form
            .child(Self::section_title("Safety", cx))
            .child(self.field_row(
                "",
                div()
                    .flex()
                    .gap_5()
                    .child(Checkbox::new("form-read-only", "Read-only", self.read_only).on_toggle(cx.listener(|this, _, _, cx| {
                        this.read_only = !this.read_only;
                        cx.notify();
                    })))
                    .child(Checkbox::new("form-production", "Production", self.is_production).on_toggle(cx.listener(|this, _, _, cx| {
                        this.is_production = !this.is_production;
                        cx.notify();
                    }))),
                cx,
            ))
            .child(self.field_row(
                "AI access",
                SegmentedControl::new(
                    "form-ai-access",
                    AiAccess::ALL.map(AiAccess::label),
                    AiAccess::ALL.iter().position(|access| *access == self.ai_access).unwrap_or(2),
                )
                .on_select({
                    let this = cx.entity();
                    move |index, _, cx| {
                        this.update(cx, |form, cx| {
                            form.ai_access = AiAccess::ALL[index];
                            cx.notify();
                        });
                    }
                }),
                cx,
            ))
            .child(div().pl(px(LABEL_WIDTH + 12.)).text_xs().text_color(colors.text_faint).child(match self.ai_access {
                AiAccess::Off => "Ciel, the AI assistant, can't use this connection.",
                AiAccess::SchemaOnly => "Ciel sees table and column names but can't run queries.",
                AiAccess::ReadData => "Ciel can run read-only queries; results go to your AI provider.",
                AiAccess::ProposeChanges if self.is_production || self.read_only => {
                    "Production and read-only connections are limited to Read data: Ciel can't propose changes here."
                }
                AiAccess::ProposeChanges => "Ciel can also propose changes; each one runs only after you approve it.",
            }))
            .child(div().pl(px(LABEL_WIDTH + 12.)).child(self.render_status(cx)))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .pl(px(LABEL_WIDTH + 12.))
                    .child(Button::new("form-test", "Test Connection").disabled(working).on_click(cx.listener(|this, _, _, cx| this.test(cx))))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("form-cancel", "Cancel")
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ConnectionFormEvent::Cancelled))),
                            )
                            .child(Button::new("form-save", "Save").disabled(working).on_click(cx.listener(|this, _, _, cx| this.save(false, cx))))
                            .child(
                                Button::new("form-save-connect", "Save & Connect")
                                    .variant(ButtonVariant::Primary)
                                    .disabled(working)
                                    .on_click(cx.listener(|this, _, _, cx| this.save(true, cx))),
                            ),
                    ),
            )
            .child(div().pl(px(LABEL_WIDTH + 12.)).text_xs().text_color(colors.text_faint).child(
                "Passwords are stored in the macOS Keychain, never in Strata's files. Production connections ask before destructive SQL and will block changes from Ciel.",
            ));

        div()
            .id("connection-form")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_previous))
            .size_full()
            .overflow_y_scroll()
            .child(form)
    }
}
