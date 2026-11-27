use gpui::{AnyElement, App, ClickEvent, SharedString, Window, deferred, div, prelude::*, px};
use theme::ActiveTheme;

use crate::ClickHandler;

#[derive(IntoElement)]
pub struct Modal {
    title: SharedString,
    body: Vec<AnyElement>,
    footer: Vec<AnyElement>,
    width: f32,
    on_dismiss: Option<ClickHandler>,
}

impl Modal {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            body: Vec::new(),
            footer: Vec::new(),
            width: 440.,
            on_dismiss: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn child(mut self, element: impl IntoElement) -> Self {
        self.body.push(element.into_any_element());
        self
    }

    pub fn footer_item(mut self, element: impl IntoElement) -> Self {
        self.footer.push(element.into_any_element());
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Modal {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let has_footer = !self.footer.is_empty();
        deferred(
            div()
                .id("modal-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::black().opacity(0.45))
                .occlude()
                .when_some(self.on_dismiss, |backdrop, handler| backdrop.on_click(handler))
                .child(
                    div()
                        .id("modal-card")
                        .flex()
                        .flex_col()
                        .w(px(self.width))
                        .max_h(gpui::relative(0.85))
                        .rounded_lg()
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.panel)
                        .shadow_lg()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .px_4()
                                .pt_4()
                                .pb_2()
                                .text_base()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(colors.text)
                                .child(self.title),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .px_4()
                                .pb_4()
                                .text_sm()
                                .text_color(colors.text_muted)
                                .children(self.body),
                        )
                        .when(has_footer, |card| {
                            card.child(
                                div()
                                    .flex()
                                    .justify_end()
                                    .gap_2()
                                    .px_4()
                                    .py_3()
                                    .border_t_1()
                                    .border_color(colors.border_subtle)
                                    .children(self.footer),
                            )
                        }),
                ),
        )
        .with_priority(2)
    }
}
