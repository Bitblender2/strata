use std::sync::Arc;
use std::time::Duration;

use db_core::{DatabaseSession, RowPage};
use gpui::{App, Context, Entity, EventEmitter, FontWeight, SharedString, Subscription, Task, Window, div, prelude::*, px};
use grid::{ColumnSpec, DataGrid, DataGridEvent};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, Modal, SegmentedControl, ToastKind};

const REFRESH_INTERVAL: Duration = Duration::from_secs(2);

pub enum ServerViewEvent {
    Toast(ToastKind, SharedString),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ServerSection {
    Sessions,
    Locks,
    Roles,
}

enum Status {
    Loading,
    Ready,
    Failed(SharedString),
}

struct PendingKill {
    id: i64,
    query_only: bool,
    summary: SharedString,
}

pub struct ServerView {
    session: Arc<dyn DatabaseSession>,
    connection_name: SharedString,
    section: ServerSection,
    sessions_grid: Entity<DataGrid>,
    locks_grid: Entity<DataGrid>,
    roles_grid: Entity<DataGrid>,
    sessions: RowPage,
    roles: RowPage,
    locks_available: bool,
    activity_status: Status,
    roles_status: Status,
    grants: Option<Result<Vec<String>, SharedString>>,
    auto_refresh: bool,
    pending_kill: Option<PendingKill>,
    _refresh_loop: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ServerViewEvent> for ServerView {}

fn specs(page: &RowPage) -> Vec<ColumnSpec> {
    page.columns
        .iter()
        .map(|name| ColumnSpec {
            name: name.clone(),
            data_type: String::new(),
        })
        .collect()
}

impl ServerView {
    pub fn new(session: Arc<dyn DatabaseSession>, connection_name: SharedString, section: ServerSection, cx: &mut Context<Self>) -> Self {
        let sessions_grid = cx.new(DataGrid::new);
        let locks_grid = cx.new(DataGrid::new);
        let roles_grid = cx.new(DataGrid::new);
        let subscriptions = vec![
            cx.subscribe(&sessions_grid, |_, _, event: &DataGridEvent, cx| {
                if matches!(event, DataGridEvent::SelectionChanged) {
                    cx.notify();
                }
            }),
            cx.subscribe(&roles_grid, |this, _, event: &DataGridEvent, cx| {
                if matches!(event, DataGridEvent::SelectionChanged) {
                    this.load_grants(cx);
                }
            }),
        ];
        let mut view = Self {
            session,
            connection_name,
            section,
            sessions_grid,
            locks_grid,
            roles_grid,
            sessions: RowPage::default(),
            roles: RowPage::default(),
            locks_available: true,
            activity_status: Status::Loading,
            roles_status: Status::Loading,
            grants: None,
            auto_refresh: true,
            pending_kill: None,
            _refresh_loop: None,
            _subscriptions: subscriptions,
        };
        view.refresh_activity(cx);
        view.load_roles(cx);
        view.start_refresh_loop(cx);
        view
    }

    pub fn title(&self) -> SharedString {
        format!("Server · {}", self.connection_name).into()
    }

    pub fn show_section(&mut self, section: ServerSection, cx: &mut Context<Self>) {
        self.section = section;
        cx.notify();
    }

    fn start_refresh_loop(&mut self, cx: &mut Context<Self>) {
        self._refresh_loop = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH_INTERVAL).await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        if this.auto_refresh && this.section != ServerSection::Roles && this.pending_kill.is_none() {
                            this.refresh_activity(cx);
                        }
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        }));
    }

    fn refresh_activity(&mut self, cx: &mut Context<Self>) {
        let session = self.session.clone();
        let task = db_runtime::spawn(cx, async move { session.server_activity().await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(activity) => {
                        this.activity_status = Status::Ready;
                        let same_shape = this.sessions.columns == activity.sessions.columns;
                        if same_shape {
                            this.sessions_grid.update(cx, |grid, cx| grid.replace_rows(activity.sessions.rows.clone(), cx));
                        } else {
                            let columns = specs(&activity.sessions);
                            this.sessions_grid.update(cx, |grid, cx| grid.set_data(columns, activity.sessions.rows.clone(), 1, cx));
                        }
                        this.sessions = activity.sessions;
                        this.locks_available = activity.locks.is_some();
                        if let Some(locks) = activity.locks {
                            let columns = specs(&locks);
                            this.locks_grid.update(cx, |grid, cx| grid.set_data(columns, locks.rows, 1, cx));
                        }
                    }
                    Err(error) => this.activity_status = Status::Failed(format!("{error:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_roles(&mut self, cx: &mut Context<Self>) {
        self.roles_status = Status::Loading;
        let session = self.session.clone();
        let task = db_runtime::spawn(cx, async move { session.list_roles().await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(page) => {
                        this.roles_status = Status::Ready;
                        let columns = specs(&page);
                        this.roles_grid.update(cx, |grid, cx| grid.set_data(columns, page.rows.clone(), 1, cx));
                        this.roles = page;
                    }
                    Err(error) => this.roles_status = Status::Failed(format!("{error:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn selected_role(&self, cx: &App) -> Option<String> {
        let row = self.roles_grid.read(cx).selection()?.head.row;
        let cells = self.roles.rows.get(row)?;
        let name = cells.first().cloned().flatten()?;
        let host_column = self.roles.columns.iter().position(|column| column == "host");
        Some(match host_column.and_then(|index| cells.get(index).cloned().flatten()) {
            Some(host) => format!("{name}@{host}"),
            None => name,
        })
    }

    fn load_grants(&mut self, cx: &mut Context<Self>) {
        let Some(role) = self.selected_role(cx) else {
            self.grants = None;
            cx.notify();
            return;
        };
        let session = self.session.clone();
        let task = db_runtime::spawn(cx, async move { session.role_grants(role).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.grants = Some(result.map_err(|error| format!("{error:#}").into()));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn selected_session(&self, cx: &App) -> Option<(i64, SharedString)> {
        let row = self.sessions_grid.read(cx).selection()?.head.row;
        let cells = self.sessions.rows.get(row)?;
        let id = cells.first().cloned().flatten()?.parse::<i64>().ok()?;
        let query_column = self.sessions.columns.iter().position(|column| column == "query");
        let query = query_column.and_then(|index| cells.get(index).cloned().flatten()).unwrap_or_default();
        Some((id, query.chars().take(160).collect::<String>().into()))
    }

    fn ask_kill(&mut self, query_only: bool, cx: &mut Context<Self>) {
        if let Some((id, summary)) = self.selected_session(cx) {
            self.pending_kill = Some(PendingKill { id, query_only, summary });
            cx.notify();
        }
    }

    fn kill(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_kill.take() else { return };
        let session = self.session.clone();
        let task = db_runtime::spawn(cx, async move { session.terminate(pending.id, pending.query_only).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        let verb = if pending.query_only { "Cancelled the query in" } else { "Ended" };
                        cx.emit(ServerViewEvent::Toast(ToastKind::Success, format!("{verb} session {}", pending.id).into()));
                    }
                    Err(error) => cx.emit(ServerViewEvent::Toast(ToastKind::Error, format!("{error:#}").into())),
                }
                this.refresh_activity(cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn render_kill_dialog(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let pending = self.pending_kill.as_ref()?;
        let colors = cx.theme().colors;
        let (title, action) = if pending.query_only {
            (format!("Cancel the running query in session {}?", pending.id), "Cancel query")
        } else {
            (format!("End session {}?", pending.id), "End session")
        };
        Some(
            Modal::new(title)
                .child(if pending.query_only {
                    "The statement is stopped; the session stays connected."
                } else {
                    "The client is disconnected and any open transaction is rolled back."
                })
                .when(!pending.summary.is_empty(), |modal| {
                    modal.child(
                        div()
                            .p_2()
                            .rounded_md()
                            .bg(colors.surface)
                            .font_family(cx.theme().mono_font.clone())
                            .text_xs()
                            .child(pending.summary.clone()),
                    )
                })
                .footer_item(Button::new("kill-back", "Back").on_click(cx.listener(|this, _, _, cx| {
                    this.pending_kill = None;
                    cx.notify();
                })))
                .footer_item(
                    Button::new("kill-confirm", action)
                        .variant(ButtonVariant::Primary)
                        .on_click(cx.listener(|this, _, _, cx| this.kill(cx))),
                )
                .on_dismiss(cx.listener(|this, _, _, cx| {
                    this.pending_kill = None;
                    cx.notify();
                })),
        )
    }

    fn status_line(status: &Status, cx: &App) -> Option<impl IntoElement> {
        let colors = cx.theme().colors;
        match status {
            Status::Loading => Some(div().text_sm().text_color(colors.text_muted).child("Loading…")),
            Status::Failed(message) => Some(div().text_sm().text_color(colors.danger).child(message.clone())),
            Status::Ready => None,
        }
    }
}

impl Render for ServerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let index = match self.section {
            ServerSection::Sessions => 0,
            ServerSection::Locks => 1,
            ServerSection::Roles => 2,
        };
        let has_selection = self.selected_session(cx).is_some();
        let body = match self.section {
            ServerSection::Sessions => div()
                .flex()
                .flex_col()
                .gap_2()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_sm().text_color(colors.text_muted).child(format!("{} sessions", self.sessions.rows.len())))
                        .child(div().flex_1())
                        .child(
                            Button::new("server-cancel-query", "Cancel query")
                                .disabled(!has_selection)
                                .on_click(cx.listener(|this, _, _, cx| this.ask_kill(true, cx))),
                        )
                        .child(
                            Button::new("server-end-session", "End session")
                                .disabled(!has_selection)
                                .on_click(cx.listener(|this, _, _, cx| this.ask_kill(false, cx))),
                        ),
                )
                .children(Self::status_line(&self.activity_status, cx))
                .child(div().flex_1().min_h_0().child(self.sessions_grid.clone()))
                .into_any_element(),
            ServerSection::Locks => div()
                .flex()
                .flex_col()
                .gap_2()
                .flex_1()
                .min_h_0()
                .child(div().text_sm().text_color(colors.text_muted).child(if self.locks_available {
                    "Sessions waiting on locks held by other sessions. End the blocking session in Sessions to free them."
                } else {
                    "Lock information isn't available on this server (MySQL needs the sys schema)."
                }))
                .child(div().flex_1().min_h_0().child(self.locks_grid.clone()))
                .into_any_element(),
            ServerSection::Roles => {
                let grants: gpui::AnyElement = match &self.grants {
                    None => div().text_sm().text_color(colors.text_faint).child("Select a role to see its privileges.").into_any_element(),
                    Some(Err(message)) => div().text_sm().text_color(colors.danger).child(message.clone()).into_any_element(),
                    Some(Ok(grants)) if grants.is_empty() => div().text_sm().text_color(colors.text_faint).child("No privileges found.").into_any_element(),
                    Some(Ok(grants)) => div()
                        .font_family(cx.theme().mono_font.clone())
                        .text_xs()
                        .text_color(colors.text)
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(grants.iter().map(|grant| div().child(grant.clone())))
                        .into_any_element(),
                };
                div()
                    .flex()
                    .gap_3()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .flex_1()
                            .min_w_0()
                            .children(Self::status_line(&self.roles_status, cx))
                            .child(div().flex_1().min_h_0().child(self.roles_grid.clone())),
                    )
                    .child(
                        div()
                            .id("role-grants")
                            .w(px(380.))
                            .flex_none()
                            .p_3()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.border)
                            .bg(colors.panel)
                            .overflow_y_scroll()
                            .child(div().pb_2().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(colors.text_faint).child("PRIVILEGES"))
                            .child(grants),
                    )
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .size_full()
            .px_6()
            .pt_5()
            .pb_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(self.title()))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("server-auto-refresh", if self.auto_refresh { "Auto-refresh on" } else { "Auto-refresh off" })
                                    .variant(if self.auto_refresh { ButtonVariant::Primary } else { ButtonVariant::Ghost })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.auto_refresh = !this.auto_refresh;
                                        cx.notify();
                                    })),
                            )
                            .child(Button::new("server-refresh", "Refresh").on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_activity(cx);
                                this.load_roles(cx);
                            }))),
                    ),
            )
            .child(
                div().child(
                    SegmentedControl::new("server-section", ["Sessions", "Locks", "Users & Roles"], index).on_select({
                        let this = cx.entity();
                        move |index, _, cx| {
                            this.update(cx, |view, cx| {
                                view.section = match index {
                                    0 => ServerSection::Sessions,
                                    1 => ServerSection::Locks,
                                    _ => ServerSection::Roles,
                                };
                                cx.notify();
                            });
                        }
                    }),
                ),
            )
            .child(body)
            .children(self.render_kill_dialog(cx))
    }
}
