use gpui::{AnyElement, App, Context, FontWeight, div, prelude::*, px};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, StatusBar, StatusDot};

use super::Workspace;
use super::tabs::TabKind;
use crate::actions::{NewConnection, NewQueryTab, OpenGallery, ToggleSidebar, ToggleTheme};

impl Workspace {
    pub(super) fn render_content(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.tabs.get(self.active_tab).map(|tab| tab.kind.clone()) {
            Some(TabKind::Welcome) => self.render_welcome(cx).into_any_element(),
            Some(TabKind::ConnectionForm { form, .. }) => form.into_any_element(),
            Some(TabKind::Table { view, .. }) => view.into_any_element(),
            Some(TabKind::Gallery) => self.render_gallery(cx).into_any_element(),
            Some(TabKind::Query { view, .. }) => view.into_any_element(),
            Some(TabKind::History { view }) => view.into_any_element(),
            Some(TabKind::Server { view, .. }) => view.into_any_element(),
            Some(TabKind::Diagram { view, .. }) => view.into_any_element(),
            Some(TabKind::AiSettings { view }) => view.into_any_element(),
            Some(TabKind::Shortcuts { view }) => view.into_any_element(),
            None => placeholder("No open tabs", "Press ⌘T for a query tab or ⌘N for a connection.", cx)
                .into_any_element(),
        }
    }

    fn render_welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let action_button = |id: &'static str, label: &'static str, shortcut: &'static str| {
            Button::new(id, label).shortcut(shortcut).full_width()
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .items_center()
            .justify_center()
            .gap_6()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(gpui::img(crate::brand::icon()).size(px(96.)))
                    .child(
                        div()
                            .text_size(px(34.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(colors.text)
                            .child("Strata"),
                    )
                    .child(div().text_sm().text_color(colors.text_muted).child("A fast, native database manager")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(300.))
                    .child(
                        action_button("welcome-new-connection", "New Connection", "⌘N")
                            .variant(ButtonVariant::Primary)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.new_connection(&NewConnection, window, cx)
                            })),
                    )
                    .child(
                        action_button("welcome-new-query", "New Query Tab", "⌘T").on_click(cx.listener(
                            |this, _, window, cx| this.new_query_tab(&NewQueryTab, window, cx),
                        )),
                    )
                    .child(
                        action_button("welcome-toggle-sidebar", "Toggle Sidebar", "⌘B").on_click(cx.listener(
                            |this, _, window, cx| this.toggle_sidebar(&ToggleSidebar, window, cx),
                        )),
                    )
                    .child(
                        action_button("welcome-toggle-theme", "Toggle Light / Dark", "⇧⌘L").on_click(cx.listener(
                            |this, _, window, cx| this.toggle_theme(&ToggleTheme, window, cx),
                        )),
                    )
                    .child(
                        action_button("welcome-gallery", "UI Gallery", "⇧⌘G").on_click(cx.listener(
                            |this, _, window, cx| this.open_gallery(&OpenGallery, window, cx),
                        )),
                    ),
            )
            .children(self.render_onboarding(cx))
    }

    pub(super) fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let connected = self.explorer.read(cx).connected_count();
        let theme = cx.theme();
        let colors = theme.colors;
        let (dot, label) = match connected {
            0 => (colors.text_faint, "Not connected".to_string()),
            1 => (colors.success, "1 connection open".to_string()),
            count => (colors.success, format!("{count} connections open")),
        };
        StatusBar::new()
            .start_item(div().flex().items_center().gap_2().child(StatusDot::new(dot)).child(label))
            .end_item(format!("{} tabs", self.tabs.len()))
            .end_item(theme.name.clone())
            .end_item(concat!("Strata ", env!("CARGO_PKG_VERSION")))
    }
}

fn placeholder(title: &'static str, body: &'static str, cx: &App) -> impl IntoElement {
    let colors = cx.theme().colors;
    div()
        .flex()
        .flex_col()
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(title))
        .child(div().text_sm().text_color(colors.text_muted).child(body))
}
