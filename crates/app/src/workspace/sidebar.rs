use gpui::{Context, div, prelude::*, px};
use theme::ActiveTheme;
use ui::ResizeHandle;

use super::Workspace;

impl Workspace {
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .flex()
            .flex_none()
            .h_full()
            .child(
                div()
                    .w(px(self.sidebar_width))
                    .h_full()
                    .bg(colors.panel)
                    .border_r_1()
                    .border_color(colors.border_subtle)
                    .child(self.explorer.clone()),
            )
            .child(
                ResizeHandle::new("sidebar-resize")
                    .active(self.resizing_sidebar)
                    .on_drag_start(cx.listener(|this, _, _, cx| this.start_sidebar_resize(cx))),
            )
    }
}
