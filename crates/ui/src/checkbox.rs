use gpui::{App, ClickEvent, ElementId, SharedString, Window, div, prelude::*, px};
use theme::ActiveTheme;

use crate::ClickHandler;

#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: SharedString,
    checked: bool,
    on_toggle: Option<ClickHandler>,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, checked: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            checked,
            on_toggle: None,
        }
    }

    pub fn on_toggle(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .id(self.id)
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .text_sm()
            .text_color(colors.text)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(16.))
                    .rounded_sm()
                    .border_1()
                    .border_color(if self.checked { colors.accent } else { colors.border })
                    .bg(if self.checked { colors.accent } else { colors.surface })
                    .text_xs()
                    .text_color(colors.on_accent)
                    .when(self.checked, |mark| mark.child("✓")),
            )
            .child(self.label)
            .when_some(self.on_toggle, |checkbox, handler| checkbox.on_click(handler))
    }
}
