use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant};

use super::Workspace;
use crate::actions::{NewConnection, NewQueryTab, OpenAiSettings};
use crate::app_state;

pub(super) const RAN_QUERY_KEY: &str = "onboarding.ran_query";
pub(super) const DISMISSED_KEY: &str = "onboarding.dismissed";

#[derive(Clone, Copy)]
enum Step {
    AddConnection,
    Connect,
    RunQuery,
    SetUpCiel,
}

impl Step {
    fn label(self) -> &'static str {
        match self {
            Step::AddConnection => "Add a connection",
            Step::Connect => "Connect and browse a table",
            Step::RunQuery => "Run your first query",
            Step::SetUpCiel => "Set up Ciel, the AI assistant (optional)",
        }
    }
}

impl Workspace {
    pub(super) fn note_query_ran(&mut self, cx: &mut Context<Self>) {
        if !self.ran_query {
            self.ran_query = true;
            app_state::save_value(cx, RAN_QUERY_KEY, "true".into());
            cx.notify();
        }
    }

    fn step_done(&self, step: Step, cx: &mut Context<Self>) -> bool {
        let explorer = self.explorer.read(cx);
        match step {
            Step::AddConnection => !explorer.connections().is_empty(),
            Step::Connect => explorer.connected_count() > 0 || self.ran_query,
            Step::RunQuery => self.ran_query,
            Step::SetUpCiel => crate::assistant::is_configured(cx),
        }
    }

    fn run_step(&mut self, step: Step, window: &mut gpui::Window, cx: &mut Context<Self>) {
        match step {
            Step::AddConnection | Step::Connect => self.new_connection(&NewConnection, window, cx),
            Step::RunQuery => self.new_query_tab(&NewQueryTab, window, cx),
            Step::SetUpCiel => self.open_ai_settings(&OpenAiSettings, window, cx),
        }
    }

    pub(super) fn render_onboarding(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.onboarding_dismissed {
            return None;
        }
        let steps = [Step::AddConnection, Step::Connect, Step::RunQuery, Step::SetUpCiel];
        let done: Vec<bool> = steps.iter().map(|step| self.step_done(*step, cx)).collect();
        if done.iter().all(|finished| *finished) {
            return None;
        }
        let colors = cx.theme().colors;
        let rows = steps.iter().zip(&done).enumerate().map(|(index, (step, finished))| {
            let step = *step;
            let finished = *finished;
            let mark: SharedString = if finished { "✓".into() } else { format!("{}", index + 1).into() };
            div()
                .id(("onboarding-step", index))
                .flex()
                .items_center()
                .gap_3()
                .px_2()
                .py_1()
                .rounded_md()
                .text_sm()
                .when(!finished, |row| {
                    row.cursor_pointer()
                        .hover(move |style| style.bg(colors.hover))
                        .on_click(cx.listener(move |this, _, window, cx| this.run_step(step, window, cx)))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(20.))
                        .rounded_full()
                        .text_xs()
                        .when(finished, |mark| mark.bg(colors.success).text_color(colors.background))
                        .when(!finished, |mark| mark.border_1().border_color(colors.border).text_color(colors.text_muted))
                        .child(mark),
                )
                .child(
                    div()
                        .text_color(if finished { colors.text_faint } else { colors.text })
                        .when(finished, |label| label.line_through())
                        .child(step.label()),
                )
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .w(px(300.))
                .p_3()
                .rounded_lg()
                .border_1()
                .border_color(colors.border_subtle)
                .bg(colors.panel)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pb_1()
                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child("Getting started"))
                        .child(
                            Button::new("onboarding-dismiss", "Hide")
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.onboarding_dismissed = true;
                                    app_state::save_value(cx, DISMISSED_KEY, "true".into());
                                    cx.notify();
                                })),
                        ),
                )
                .children(rows)
                .into_any_element(),
        )
    }
}
