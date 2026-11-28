use std::time::Duration;

use gpui::{Context, SharedString, div, prelude::*};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, Modal, Toast, ToastKind, ToastStack};

use super::Workspace;

const TOAST_LIFETIME: Duration = Duration::from_secs(4);
const MAX_TOASTS: usize = 4;

#[derive(Clone)]
pub(super) enum ModalKind {
    About,
    ConfirmCloseAll,
    ConfirmDeleteConnection(db_core::ConnectionConfig),
    SaveQueryAs {
        tab: gpui::Entity<crate::query::QueryTab>,
        input: gpui::Entity<ui::TextInput>,
    },
    ConfirmRun {
        tab: gpui::Entity<crate::query::QueryTab>,
        summary: SharedString,
        all: bool,
    },
    ConfirmRestore {
        connection_id: String,
        database: String,
        path: std::path::PathBuf,
    },
}

pub(super) struct ToastItem {
    id: usize,
    kind: ToastKind,
    message: SharedString,
}

impl Workspace {
    pub(super) fn open_modal(&mut self, kind: ModalKind, cx: &mut Context<Self>) {
        self.modal = Some(kind);
        cx.notify();
    }

    pub(super) fn close_modal(&mut self, cx: &mut Context<Self>) {
        self.modal = None;
        cx.notify();
    }

    pub(super) fn show_toast(&mut self, kind: ToastKind, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(ToastItem {
            id,
            kind,
            message: message.into(),
        });
        if self.toasts.len() > MAX_TOASTS {
            self.toasts.remove(0);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_LIFETIME).await;
            this.update(cx, |this, cx| this.dismiss_toast(id, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    fn dismiss_toast(&mut self, id: usize, cx: &mut Context<Self>) {
        let before = self.toasts.len();
        self.toasts.retain(|toast| toast.id != id);
        if self.toasts.len() != before {
            cx.notify();
        }
    }

    pub(super) fn render_toasts(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.toasts.is_empty() {
            return None;
        }
        let mut stack = ToastStack::new();
        for toast in &self.toasts {
            let id = toast.id;
            stack = stack.toast(
                Toast::new(("toast", id), toast.kind, toast.message.clone())
                    .on_dismiss(cx.listener(move |this, _, _, cx| this.dismiss_toast(id, cx))),
            );
        }
        Some(stack)
    }

    pub(super) fn render_modal(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let kind = self.modal.clone()?;
        let colors = cx.theme().colors;
        let dismiss = cx.listener(|this, _, _, cx| this.close_modal(cx));
        let modal = match kind {
            ModalKind::About => Modal::new("About Strata")
                .child(div().text_color(colors.text).child(concat!("Version ", env!("CARGO_PKG_VERSION"))))
                .child("A fast, native database manager built with GPUI.")
                .child(format!("Settings: {}", paths::settings_file().display()))
                .child(format!("Logs: {}", paths::logs_dir().display()))
                .footer_item(
                    Button::new("about-close", "Close")
                        .variant(ButtonVariant::Primary)
                        .on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))),
                ),
            ModalKind::ConfirmCloseAll => Modal::new("Close all tabs?")
                .child(format!("{} open tabs will be closed.", self.tabs.len()))
                .footer_item(Button::new("confirm-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))))
                .footer_item(
                    Button::new("confirm-close-all", "Close All")
                        .variant(ButtonVariant::Primary)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let count = this.tabs.len();
                            this.close_modal(cx);
                            this.close_all_tabs(cx);
                            this.show_toast(ToastKind::Info, format!("Closed {count} tabs"), cx);
                        })),
                ),
            ModalKind::ConfirmDeleteConnection(config) => {
                let name = config.display_name();
                Modal::new("Delete connection?")
                    .child(format!("“{name}” and its saved password will be removed from Strata. The database itself is not touched."))
                    .footer_item(Button::new("delete-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))))
                    .footer_item(
                        Button::new("delete-confirm", "Delete")
                            .variant(ButtonVariant::Primary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_modal(cx);
                                this.delete_connection(config.clone(), cx);
                            })),
                    )
            }
            ModalKind::SaveQueryAs { tab, input } => {
                let save_tab = tab.clone();
                let save_input = input.clone();
                Modal::new("Save query")
                    .child("Give this query a name. Saved queries are in Query History (⌘Y) → Saved.")
                    .child(input.clone())
                    .footer_item(Button::new("save-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))))
                    .footer_item(
                        Button::new("save-confirm", "Save")
                            .variant(ButtonVariant::Primary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.finish_save_as(&save_tab, &save_input, cx);
                            })),
                    )
            }
            ModalKind::ConfirmRun { tab, summary, all } => {
                let run_tab = tab.clone();
                let production = summary.contains("PRODUCTION");
                Modal::new("Run destructive SQL?")
                    .width(520.)
                    .child("These statements can drop data or change many rows:")
                    .child(
                        div()
                            .p_2()
                            .rounded_md()
                            .bg(colors.surface)
                            .font_family(cx.theme().mono_font.clone())
                            .text_xs()
                            .text_color(colors.danger)
                            .child(summary.clone()),
                    )
                    .when(production, |modal| modal.child("This is a production connection."))
                    .footer_item(Button::new("run-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))))
                    .footer_item(
                        Button::new("run-confirm", "Run anyway")
                            .variant(ButtonVariant::Primary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_modal(cx);
                                run_tab.update(cx, |tab, cx| tab.run_confirmed(all, cx));
                            })),
                    )
            }
            ModalKind::ConfirmRestore { connection_id, database, path } => {
                let restore_path = path.clone();
                Modal::new(format!("Restore into “{database}”?"))
                    .width(520.)
                    .child(format!("Strata will run every statement in {} against {database}.", path.display()))
                    .child(div().text_color(colors.danger).child("A restore can overwrite or duplicate existing data. Back up first if you're not sure."))
                    .footer_item(Button::new("restore-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))))
                    .footer_item(
                        Button::new("restore-confirm", "Restore")
                            .variant(ButtonVariant::Primary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_modal(cx);
                                this.run_backup(connection_id.clone(), database.clone(), restore_path.clone(), true, cx);
                            })),
                    )
            }
        };
        Some(modal.on_dismiss(dismiss))
    }
}
