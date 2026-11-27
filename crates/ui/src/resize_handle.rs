use gpui::{App, CursorStyle, ElementId, MouseButton, MouseDownEvent, Window, div, prelude::*, px};
use theme::ActiveTheme;

type MouseDownHandler = Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct ResizeHandle {
    id: ElementId,
    active: bool,
    on_drag_start: Option<MouseDownHandler>,
}

impl ResizeHandle {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            active: false,
            on_drag_start: None,
        }
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn on_drag_start(mut self, handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_drag_start = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for ResizeHandle {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .id(self.id)
            .flex_none()
            .w(px(5.))
            .h_full()
            .ml(px(-3.))
            .mr(px(-2.))
            .cursor(CursorStyle::ResizeLeftRight)
            .when(self.active, |handle| handle.bg(colors.accent))
            .when(!self.active, |handle| handle.hover(move |style| style.bg(colors.accent.opacity(0.5))))
            .when_some(self.on_drag_start, |handle, handler| {
                handle.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx);
                })
            })
    }
}
