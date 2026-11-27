use gpui::{App, Context, EventEmitter, SharedString, Window, deferred, div, prelude::*, px};
use theme::ActiveTheme;

const MENU_MAX_HEIGHT: f32 = 280.;

pub enum DropdownEvent {
    Changed(usize),
}

pub struct Dropdown {
    options: Vec<SharedString>,
    selected: usize,
    open: bool,
    width: f32,
}

impl EventEmitter<DropdownEvent> for Dropdown {}

impl Dropdown {
    pub fn new(options: Vec<SharedString>, selected: usize, width: f32) -> Self {
        Self {
            selected: selected.min(options.len().saturating_sub(1)),
            options,
            open: false,
            width,
        }
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.options.len() {
            self.selected = index;
            self.open = false;
            cx.emit(DropdownEvent::Changed(index));
            cx.notify();
        }
    }

    pub fn set_selected(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.options.len() && index != self.selected {
            self.selected = index;
            cx.notify();
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            cx.notify();
        }
    }
}

impl Render for Dropdown {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let label = self.options.get(self.selected).cloned().unwrap_or_default();
        let selected = self.selected;
        div()
            .relative()
            .w(px(self.width))
            .child(
                div()
                    .id("dropdown-button")
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .h(px(28.))
                    .px_2()
                    .rounded_md()
                    .border_1()
                    .border_color(if self.open { colors.accent } else { colors.border })
                    .bg(colors.surface)
                    .text_sm()
                    .text_color(colors.text)
                    .cursor_pointer()
                    .hover(move |style| style.bg(colors.hover))
                    .child(div().truncate().child(label))
                    .child(div().text_xs().text_color(colors.text_faint).child("▾"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open = !this.open;
                        cx.notify();
                    })),
            )
            .when(self.open, |dropdown| {
                dropdown.child(
                    deferred(
                        div()
                            .id("dropdown-menu")
                            .absolute()
                            .top(px(30.))
                            .left_0()
                            .min_w(px(self.width))
                            .max_h(px(MENU_MAX_HEIGHT))
                            .overflow_y_scroll()
                            .p_1()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.border)
                            .bg(colors.elevated)
                            .shadow_lg()
                            .occlude()
                            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close(cx)))
                            .children(self.options.iter().enumerate().map(|(index, option)| {
                                div()
                                    .id(("dropdown-option", index))
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .text_sm()
                                    .cursor_pointer()
                                    .text_color(colors.text)
                                    .when(index == selected, |item| item.bg(colors.selection))
                                    .hover(move |style| style.bg(colors.selection))
                                    .child(option.clone())
                                    .on_click(cx.listener(move |this, _, _, cx| this.select(index, cx)))
                            })),
                    )
                    .with_priority(5),
                )
            })
    }
}

pub fn dropdown(cx: &mut App, options: Vec<SharedString>, selected: usize, width: f32) -> gpui::Entity<Dropdown> {
    cx.new(|_| Dropdown::new(options, selected, width))
}
