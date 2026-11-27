use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};
use theme::ActiveTheme;

#[derive(IntoElement)]
pub struct SectionHeader {
    title: SharedString,
    end_slot: Option<AnyElement>,
}

impl SectionHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            end_slot: None,
        }
    }

    pub fn end_slot(mut self, element: impl IntoElement) -> Self {
        self.end_slot = Some(element.into_any_element());
        self
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(30.))
            .px_3()
            .text_xs()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(colors.text_faint)
            .child(self.title.to_uppercase())
            .children(self.end_slot)
    }
}
