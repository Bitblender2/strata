use gpui::{AnyElement, App, Hsla, Window, div, prelude::*, px};
use theme::ActiveTheme;

#[derive(IntoElement, Default)]
pub struct StatusBar {
    start: Vec<AnyElement>,
    end: Vec<AnyElement>,
}

impl StatusBar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start_item(mut self, element: impl IntoElement) -> Self {
        self.start.push(element.into_any_element());
        self
    }

    pub fn end_item(mut self, element: impl IntoElement) -> Self {
        self.end.push(element.into_any_element());
        self
    }
}

impl RenderOnce for StatusBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(24.))
            .px_3()
            .border_t_1()
            .border_color(colors.border_subtle)
            .bg(colors.panel)
            .text_xs()
            .text_color(colors.text_muted)
            .child(div().flex().items_center().gap_4().children(self.start))
            .child(div().flex().items_center().gap_4().children(self.end))
    }
}

#[derive(IntoElement)]
pub struct StatusDot {
    color: Hsla,
}

impl StatusDot {
    pub fn new(color: Hsla) -> Self {
        Self { color }
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div().size(px(7.)).rounded_full().bg(self.color)
    }
}
