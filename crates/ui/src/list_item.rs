use gpui::{App, ClickEvent, ElementId, SharedString, Window, div, prelude::*, px};
use theme::ActiveTheme;

use crate::ClickHandler;

#[derive(IntoElement)]
pub struct ListItem {
    id: ElementId,
    label: SharedString,
    detail: Option<SharedString>,
    selected: bool,
    indent: usize,
    on_click: Option<ClickHandler>,
}

impl ListItem {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: None,
            selected: false,
            indent: 0,
            on_click: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn indent(mut self, indent: usize) -> Self {
        self.indent = indent;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for ListItem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .h(px(26.))
            .pl(px(10. + self.indent as f32 * 14.))
            .pr_2()
            .mx_1()
            .rounded_sm()
            .text_sm()
            .cursor_pointer()
            .text_color(colors.text)
            .when(self.selected, |item| item.bg(colors.selection))
            .when(!self.selected, |item| item.hover(move |style| style.bg(colors.hover)))
            .child(div().truncate().child(self.label))
            .when_some(self.detail, |item, detail| {
                item.child(div().text_xs().text_color(colors.text_faint).child(detail))
            })
            .when_some(self.on_click, |item, handler| item.on_click(handler))
    }
}
