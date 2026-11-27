use gpui::{
    App, ClickEvent, MouseButton, MouseDownEvent, Pixels, Point, SharedString, Window, anchored, deferred, div,
    prelude::*, px,
};
use theme::ActiveTheme;

use crate::ClickHandler;

type DismissHandler = Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App) + 'static>;

pub enum ContextMenuEntry {
    Item {
        label: SharedString,
        shortcut: Option<SharedString>,
        destructive: bool,
        on_click: ClickHandler,
    },
    Separator,
}

impl ContextMenuEntry {
    pub fn item(label: impl Into<SharedString>, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        Self::Item {
            label: label.into(),
            shortcut: None,
            destructive: false,
            on_click: Box::new(on_click),
        }
    }

    pub fn shortcut(mut self, text: impl Into<SharedString>) -> Self {
        if let Self::Item { shortcut, .. } = &mut self {
            *shortcut = Some(text.into());
        }
        self
    }

    pub fn destructive(mut self) -> Self {
        if let Self::Item { destructive, .. } = &mut self {
            *destructive = true;
        }
        self
    }
}

#[derive(IntoElement)]
pub struct ContextMenu {
    position: Point<Pixels>,
    entries: Vec<ContextMenuEntry>,
    on_dismiss: Option<DismissHandler>,
}

impl ContextMenu {
    pub fn new(position: Point<Pixels>) -> Self {
        Self {
            position,
            entries: Vec::new(),
            on_dismiss: None,
        }
    }

    pub fn entry(mut self, entry: ContextMenuEntry) -> Self {
        self.entries.push(entry);
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for ContextMenu {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let items = self.entries.into_iter().enumerate().map(move |(index, entry)| match entry {
            ContextMenuEntry::Separator => div().h(px(1.)).my_1().bg(colors.border_subtle).into_any_element(),
            ContextMenuEntry::Item {
                label,
                shortcut,
                destructive,
                on_click,
            } => div()
                .id(("context-menu-item", index))
                .flex()
                .items_center()
                .justify_between()
                .gap_6()
                .h(px(26.))
                .px_2()
                .rounded_sm()
                .cursor_pointer()
                .text_sm()
                .text_color(if destructive { colors.danger } else { colors.text })
                .hover(move |style| style.bg(colors.selection))
                .child(label)
                .when_some(shortcut, |item, shortcut| {
                    item.child(div().text_xs().text_color(colors.text_faint).child(shortcut))
                })
                .on_click(on_click)
                .into_any_element(),
        });

        deferred(
            anchored().position(self.position).snap_to_window_with_margin(px(8.)).child(
                div()
                    .id("context-menu")
                    .flex()
                    .flex_col()
                    .min_w(px(180.))
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.elevated)
                    .shadow_lg()
                    .occlude()
                    .when_some(self.on_dismiss, |menu, handler| menu.on_mouse_down_out(handler))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(items),
            ),
        )
        .with_priority(4)
    }
}
