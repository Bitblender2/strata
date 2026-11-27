use std::rc::Rc;

use gpui::{App, ElementId, SharedString, Window, div, prelude::*, px};
use theme::ActiveTheme;

type SelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct SegmentedControl {
    id: ElementId,
    options: Vec<SharedString>,
    selected: usize,
    on_select: Option<SelectHandler>,
}

impl SegmentedControl {
    pub fn new(id: impl Into<ElementId>, options: impl IntoIterator<Item = impl Into<SharedString>>, selected: usize) -> Self {
        Self {
            id: id.into(),
            options: options.into_iter().map(Into::into).collect(),
            selected,
            on_select: None,
        }
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SegmentedControl {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let id = self.id;
        let selected = self.selected;
        let on_select = self.on_select;
        div()
            .id(id.clone())
            .flex()
            .p(px(2.))
            .gap(px(2.))
            .rounded_md()
            .border_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .children(self.options.into_iter().enumerate().map(move |(index, label)| {
                let is_selected = index == selected;
                let handler = on_select.clone();
                div()
                    .id(SharedString::from(format!("{id}-{index}")))
                    .flex()
                    .items_center()
                    .h(px(24.))
                    .px_3()
                    .rounded_sm()
                    .cursor_pointer()
                    .text_sm()
                    .when(is_selected, |segment| segment.bg(colors.accent).text_color(colors.on_accent))
                    .when(!is_selected, |segment| {
                        segment.text_color(colors.text_muted).hover(move |style| style.bg(colors.hover))
                    })
                    .child(label)
                    .when_some(handler, |segment, handler| {
                        segment.on_click(move |_, window, cx| handler(index, window, cx))
                    })
            }))
    }
}
