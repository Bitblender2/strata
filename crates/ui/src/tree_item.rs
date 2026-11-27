use gpui::{App, ClickEvent, ElementId, Hsla, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px};
use theme::ActiveTheme;

use crate::ClickHandler;

const INDENT_STEP: f32 = 14.;

type MouseDownHandler = Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct TreeItem {
    id: ElementId,
    label: SharedString,
    kind: Option<SharedString>,
    kind_color: Option<Hsla>,
    detail: Option<SharedString>,
    depth: usize,
    expanded: Option<bool>,
    selected: bool,
    muted: bool,
    on_click: Option<ClickHandler>,
    on_toggle: Option<ClickHandler>,
    on_context_menu: Option<MouseDownHandler>,
}

impl TreeItem {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: None,
            kind_color: None,
            detail: None,
            depth: 0,
            expanded: None,
            selected: false,
            muted: false,
            on_click: None,
            on_toggle: None,
            on_context_menu: None,
        }
    }

    pub fn kind(mut self, kind: impl Into<SharedString>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    pub fn kind_color(mut self, color: Hsla) -> Self {
        self.kind_color = Some(color);
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn depth(mut self, depth: usize) -> Self {
        self.depth = depth;
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }

    pub fn on_context_menu(mut self, handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_context_menu = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for TreeItem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let disclosure = match self.expanded {
            Some(true) => "▾",
            Some(false) => "▸",
            None => "",
        };
        let toggle_id = ElementId::from(SharedString::from(format!("{}-toggle", self.id)));
        div()
            .id(self.id)
            .flex()
            .items_center()
            .gap_1()
            .h(px(24.))
            .pl(px(6. + self.depth as f32 * INDENT_STEP))
            .pr_2()
            .mx_1()
            .rounded_sm()
            .text_sm()
            .cursor_pointer()
            .text_color(if self.muted { colors.text_faint } else { colors.text })
            .when(self.selected, |item| item.bg(colors.selection))
            .when(!self.selected, |item| item.hover(move |style| style.bg(colors.hover)))
            .child(
                div()
                    .id(toggle_id)
                    .flex()
                    .flex_none()
                    .justify_center()
                    .w(px(14.))
                    .text_xs()
                    .text_color(colors.text_faint)
                    .child(disclosure)
                    .when_some(self.on_toggle, |toggle, handler| {
                        toggle.on_click(move |event, window, cx| {
                            cx.stop_propagation();
                            handler(event, window, cx);
                        })
                    }),
            )
            .when_some(self.kind, |item, kind| {
                item.child(
                    div()
                        .flex_none()
                        .w(px(16.))
                        .text_xs()
                        .text_color(self.kind_color.unwrap_or(colors.accent))
                        .child(kind),
                )
            })
            .child(div().flex_1().min_w_0().truncate().child(self.label))
            .when_some(self.detail, |item, detail| {
                item.child(div().flex_none().max_w(px(140.)).truncate().text_xs().text_color(colors.text_faint).child(detail))
            })
            .when_some(self.on_click, |item, handler| item.on_click(handler))
            .when_some(self.on_context_menu, |item, handler| item.on_mouse_down(MouseButton::Right, handler))
    }
}
