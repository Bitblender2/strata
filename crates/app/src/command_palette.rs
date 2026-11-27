use gpui::{
    Action, App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding, SharedString, Subscription, Window,
    actions, deferred, div, prelude::*, px,
};
use theme::ActiveTheme;
use ui::{TextInput, TextInputEvent};

actions!(command_palette, [SelectPrevious, SelectNext]);

const KEY_CONTEXT: &str = "CommandPalette";
const MAX_RESULTS: usize = 12;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, Some(KEY_CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(KEY_CONTEXT)),
    ]);
}

pub struct Command {
    pub label: &'static str,
    pub shortcut: &'static str,
    pub action: Box<dyn Action>,
}

pub enum PaletteEvent {
    Run(Box<dyn Action>),
    Dismissed,
}

pub struct CommandPalette {
    focus_handle: FocusHandle,
    input: Entity<TextInput>,
    commands: Vec<Command>,
    selected: usize,
    _subscription: Subscription,
}

impl EventEmitter<PaletteEvent> for CommandPalette {}

fn matches(label: &str, query: &str) -> bool {
    let label = label.to_lowercase();
    query.split_whitespace().all(|word| label.contains(&word.to_lowercase()))
}

impl CommandPalette {
    pub fn new(commands: Vec<Command>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new("Type a command…", cx));
        let subscription = cx.subscribe(&input, |this, _, event: &TextInputEvent, cx| match event {
            TextInputEvent::Changed(_) => {
                this.selected = 0;
                cx.notify();
            }
            TextInputEvent::Submitted(_) => this.run_selected(cx),
            TextInputEvent::Cancelled => cx.emit(PaletteEvent::Dismissed),
        });
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        Self {
            focus_handle: cx.focus_handle(),
            input,
            commands,
            selected: 0,
            _subscription: subscription,
        }
    }

    fn visible(&self, cx: &App) -> Vec<usize> {
        let query = self.input.read(cx).text().to_string();
        self.commands
            .iter()
            .enumerate()
            .filter(|(_, command)| matches(command.label, &query))
            .map(|(index, _)| index)
            .take(MAX_RESULTS)
            .collect()
    }

    fn run_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(index) = self.visible(cx).get(self.selected).copied() {
            cx.emit(PaletteEvent::Run(self.commands[index].action.boxed_clone()));
        }
    }

    fn select_previous(&mut self, _: &SelectPrevious, _: &mut Window, cx: &mut Context<Self>) {
        let count = self.visible(cx).len().max(1);
        self.selected = (self.selected + count - 1) % count;
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        let count = self.visible(cx).len().max(1);
        self.selected = (self.selected + 1) % count;
        cx.notify();
    }
}

impl Focusable for CommandPalette {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for CommandPalette {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let visible = self.visible(cx);
        let selected = self.selected.min(visible.len().saturating_sub(1));
        let rows: Vec<_> = visible
            .iter()
            .enumerate()
            .map(|(position, index)| {
                let command = &self.commands[*index];
                let shortcut: SharedString = command.shortcut.into();
                div()
                    .id(("palette-command", position))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .h(px(30.))
                    .rounded_sm()
                    .cursor_pointer()
                    .text_sm()
                    .text_color(colors.text)
                    .when(position == selected, |row| row.bg(colors.selection))
                    .hover(move |style| style.bg(colors.selection))
                    .child(command.label)
                    .child(div().text_xs().text_color(colors.text_faint).child(shortcut))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = position;
                        this.run_selected(cx);
                    }))
            })
            .collect();
        deferred(
            div()
                .id("palette-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .pt(px(80.))
                .occlude()
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PaletteEvent::Dismissed)))
                .child(
                    div()
                        .id("palette")
                        .key_context(KEY_CONTEXT)
                        .track_focus(&self.focus_handle)
                        .on_action(cx.listener(Self::select_previous))
                        .on_action(cx.listener(Self::select_next))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w(px(520.))
                        .h_auto()
                        .p_2()
                        .rounded_lg()
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.panel)
                        .shadow_lg()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(self.input.clone())
                        .when(rows.is_empty(), |palette| {
                            palette.child(div().px_3().py_2().text_sm().text_color(colors.text_faint).child("No matching commands"))
                        })
                        .children(rows),
                ),
        )
        .with_priority(7)
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn matches_every_word_in_any_order() {
        assert!(matches("Toggle Light/Dark", "dark tog"));
        assert!(!matches("New Query Tab", "connection"));
        assert!(matches("Anything", ""));
    }
}
