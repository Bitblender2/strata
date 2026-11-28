use std::path::PathBuf;

use gpui::{Context, SharedString, div, prelude::*};
use settings::AppSettings;
use theme::ActiveTheme;
use ui::{Button, ButtonVariant};

use super::Workspace;
use crate::{app_state, crashes, updates};

#[derive(Clone)]
pub(super) enum Notice {
    Crash(PathBuf),
    Update(updates::Release),
}

impl Workspace {
    pub(super) fn collect_startup_notices(&mut self, cx: &mut Context<Self>) {
        if let Some(report) = crashes::unseen_report(cx) {
            self.notices.push(Notice::Crash(report));
        }
        if !cx.settings().check_for_updates {
            return;
        }
        let dismissed = app_state::load_value(cx, updates::DISMISSED_KEY).unwrap_or_default();
        let task = cx.background_spawn(async move { updates::fetch_newer_release() });
        cx.spawn(async move |this, cx| {
            match task.await {
                Ok(Some(release)) if release.version != dismissed => {
                    this.update(cx, |this, cx| {
                        this.notices.push(Notice::Update(release));
                        cx.notify();
                    })
                    .ok();
                }
                Ok(_) => {}
                Err(error) => tracing::info!("update check skipped: {error:#}"),
            }
        })
        .detach();
    }

    fn dismiss_notice(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.notices.len() {
            return;
        }
        match self.notices.remove(index) {
            Notice::Crash(path) => crashes::mark_seen(&path, cx),
            Notice::Update(release) => app_state::save_value(cx, updates::DISMISSED_KEY, release.version),
        }
        cx.notify();
    }

    pub(super) fn render_notices(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let colors = cx.theme().colors;
        self.notices
            .iter()
            .enumerate()
            .map(|(index, notice)| {
                let (message, action): (SharedString, Button) = match notice {
                    Notice::Crash(path) => {
                        let path = path.clone();
                        (
                            "Strata quit unexpectedly last time. A crash report was saved on this computer; nothing was sent anywhere.".into(),
                            Button::new(("notice-action", index), "Show Report").on_click(cx.listener(move |this, _, _, cx| {
                                cx.reveal_path(&path);
                                this.dismiss_notice(index, cx);
                            })),
                        )
                    }
                    Notice::Update(release) => {
                        let url = release.url.clone();
                        (
                            format!("Strata {} is available. You have {}.", release.version, env!("CARGO_PKG_VERSION")).into(),
                            Button::new(("notice-action", index), "Download")
                                .variant(ButtonVariant::Primary)
                                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))),
                        )
                    }
                };
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .bg(colors.panel)
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .text_sm()
                    .child(div().flex_1().min_w_0().text_color(colors.text).child(message))
                    .child(action)
                    .child(
                        Button::new(("notice-dismiss", index), "Dismiss")
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(move |this, _, _, cx| this.dismiss_notice(index, cx))),
                    )
                    .into_any_element()
            })
            .collect()
    }
}
