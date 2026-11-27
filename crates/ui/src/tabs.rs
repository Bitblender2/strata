use gpui::{AnyElement, App, ClickEvent, ElementId, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px};
use theme::ActiveTheme;

use crate::ClickHandler;

type MouseDownHandler = Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Tab {
    id: ElementId,
    label: SharedString,
    selected: bool,
    on_click: Option<ClickHandler>,
    on_close: Option<ClickHandler>,
    on_context_menu: Option<MouseDownHandler>,
}

impl Tab {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            selected: false,
            on_click: None,
            on_close: None,
            on_context_menu: None,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    pub fn on_close(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Box::new(handler));
        self
    }

    pub fn on_context_menu(mut self, handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_context_menu = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Tab {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let close_id = ElementId::from(SharedString::from(format!("{}-close", self.id)));

        div()
            .id(self.id)
            .group("tab")
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h_full()
            .pl_3()
            .pr_1()
            .border_r_1()
            .border_color(colors.border_subtle)
            .text_sm()
            .cursor_pointer()
            .relative()
            .when(self.selected, |tab| {
                tab.bg(colors.background).text_color(colors.text).child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(2.))
                        .bg(colors.accent),
                )
            })
            .when(!self.selected, |tab| {
                tab.text_color(colors.text_muted)
                    .hover(move |style| style.bg(colors.hover))
            })
            .child(div().max_w(px(180.)).truncate().child(self.label))
            .child(
                div()
                    .id(close_id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(18.))
                    .rounded_sm()
                    .text_xs()
                    .text_color(colors.text_faint)
                    .invisible()
                    .when(self.selected, |close| close.visible())
                    .group_hover("tab", |style| style.visible())
                    .hover(move |style| style.bg(colors.active).text_color(colors.text))
                    .child("×")
                    .when_some(self.on_close, |close, handler| {
                        close.on_click(move |event, window, cx| {
                            cx.stop_propagation();
                            handler(event, window, cx);
                        })
                    }),
            )
            .when_some(self.on_click, |tab, handler| tab.on_click(handler))
            .when_some(self.on_context_menu, |tab, handler| tab.on_mouse_down(MouseButton::Right, handler))
    }
}

#[derive(IntoElement, Default)]
pub struct TabBar {
    tabs: Vec<AnyElement>,
    end_slot: Option<AnyElement>,
}

impl TabBar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tab(mut self, tab: impl IntoElement) -> Self {
        self.tabs.push(tab.into_any_element());
        self
    }

    pub fn end_slot(mut self, element: impl IntoElement) -> Self {
        self.end_slot = Some(element.into_any_element());
        self
    }
}

impl RenderOnce for TabBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(34.))
            .bg(colors.panel)
            .border_b_1()
            .border_color(colors.border_subtle)
            .child(div().flex().h_full().overflow_hidden().children(self.tabs))
            .children(self.end_slot.map(|slot| div().flex().items_center().px_2().child(slot)))
    }
}
