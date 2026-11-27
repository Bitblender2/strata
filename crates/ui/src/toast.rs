use gpui::{App, ClickEvent, ElementId, SharedString, Window, deferred, div, prelude::*, px};
use theme::ActiveTheme;

use crate::ClickHandler;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(IntoElement)]
pub struct Toast {
    id: ElementId,
    kind: ToastKind,
    message: SharedString,
    on_dismiss: Option<ClickHandler>,
}

impl Toast {
    pub fn new(id: impl Into<ElementId>, kind: ToastKind, message: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            kind,
            message: message.into(),
            on_dismiss: None,
        }
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Toast {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let accent = match self.kind {
            ToastKind::Info => colors.accent,
            ToastKind::Success => colors.success,
            ToastKind::Error => colors.danger,
        };
        div()
            .id(self.id)
            .flex()
            .items_center()
            .gap_3()
            .w(px(320.))
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(colors.border)
            .border_l_4()
            .bg(colors.elevated)
            .shadow_md()
            .text_sm()
            .text_color(colors.text)
            .child(div().size(px(8.)).flex_none().rounded_full().bg(accent))
            .child(div().flex_1().child(self.message))
            .when_some(self.on_dismiss, |toast, handler| {
                toast.child(
                    div()
                        .id("toast-dismiss")
                        .flex_none()
                        .px_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .text_color(colors.text_faint)
                        .hover(move |style| style.bg(colors.hover).text_color(colors.text))
                        .child("×")
                        .on_click(handler),
                )
            })
    }
}

#[derive(IntoElement, Default)]
pub struct ToastStack {
    toasts: Vec<Toast>,
}

impl ToastStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn toast(mut self, toast: Toast) -> Self {
        self.toasts.push(toast);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.toasts.is_empty()
    }
}

impl RenderOnce for ToastStack {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        deferred(
            div()
                .absolute()
                .bottom(px(36.))
                .right(px(16.))
                .flex()
                .flex_col()
                .gap_2()
                .children(self.toasts),
        )
        .with_priority(3)
    }
}
