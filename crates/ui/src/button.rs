use gpui::{App, ClickEvent, ElementId, SharedString, Window, div, prelude::*, px};
use theme::ActiveTheme;

use crate::ClickHandler;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    shortcut: Option<SharedString>,
    variant: ButtonVariant,
    full_width: bool,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shortcut: None,
            variant: ButtonVariant::Secondary,
            full_width: false,
            disabled: false,
            on_click: None,
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let (background, hover, text, border) = match self.variant {
            ButtonVariant::Primary => (colors.accent, colors.accent_hover, colors.on_accent, colors.accent),
            ButtonVariant::Secondary => (colors.elevated, colors.active, colors.text, colors.border),
            ButtonVariant::Ghost => (gpui::transparent_black(), colors.hover, colors.text_muted, gpui::transparent_black()),
        };

        div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .h(px(28.))
            .px_3()
            .rounded_md()
            .border_1()
            .border_color(border)
            .bg(background)
            .text_color(text)
            .text_sm()
            .when(self.full_width, |button| button.w_full())
            .when(self.disabled, |button| button.opacity(0.5))
            .when(!self.disabled, |button| button.cursor_pointer().hover(move |style| style.bg(hover)))
            .child(self.label)
            .when_some(self.shortcut, |button, shortcut| {
                button.child(div().text_xs().text_color(colors.text_faint).child(shortcut))
            })
            .when_some(self.on_click.filter(|_| !self.disabled), |button, handler| button.on_click(handler))
    }
}
