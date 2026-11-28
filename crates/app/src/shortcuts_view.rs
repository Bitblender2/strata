use gpui::{App, Context, Entity, EventEmitter, OperatingSystem, SharedString, Subscription, Window, div, prelude::*, px};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, TextInput, TextInputEvent, ToastKind};

use crate::keymap;

const SAMPLE_KEYMAP: &str = "[[binding]]\nkeys = \"cmd-r\"\naction = \"strata::NewQueryTab\"\n\n[[binding]]\nkeys = \"cmd-enter\"\naction = \"sql_editor::RunAll\"\ncontext = \"SqlEditor\"\n";

pub enum ShortcutsEvent {
    Toast(ToastKind, SharedString),
}

#[derive(Clone)]
struct ShortcutRow {
    keys: String,
    action: String,
    context: String,
}

pub struct ShortcutsView {
    search: Entity<TextInput>,
    rows: Vec<ShortcutRow>,
    problems: Vec<String>,
    _subscription: Subscription,
}

impl EventEmitter<ShortcutsEvent> for ShortcutsView {}

impl ShortcutsView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new("Search shortcuts", cx));
        let subscription = cx.subscribe(&search, |_, _, event: &TextInputEvent, cx| {
            if matches!(event, TextInputEvent::Changed(_)) {
                cx.notify();
            }
        });
        Self {
            search,
            rows: collect_rows(cx),
            problems: Vec::new(),
            _subscription: subscription,
        }
    }

    pub fn title(&self) -> SharedString {
        "Keyboard Shortcuts".into()
    }

    fn edit_keymap(&mut self, cx: &mut Context<Self>) {
        let path = paths::keymap_file();
        if !path.exists() {
            let written = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|_| std::fs::write(&path, SAMPLE_KEYMAP));
            if let Err(error) = written {
                cx.emit(ShortcutsEvent::Toast(ToastKind::Error, format!("Could not create keymap.toml: {error}").into()));
                return;
            }
        }
        cx.open_with_system(&path);
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.problems = keymap::reload(cx);
        self.rows = collect_rows(cx);
        let toast = if self.problems.is_empty() {
            (ToastKind::Success, "Keymap reloaded".into())
        } else {
            (ToastKind::Error, format!("Keymap reloaded with {} problem(s)", self.problems.len()).into())
        };
        cx.emit(ShortcutsEvent::Toast(toast.0, toast.1));
        cx.notify();
    }
}

fn host_os() -> OperatingSystem {
    if cfg!(target_os = "macos") {
        OperatingSystem::Mac
    } else if cfg!(target_os = "windows") {
        OperatingSystem::Windows
    } else {
        OperatingSystem::Linux
    }
}

fn collect_rows(cx: &App) -> Vec<ShortcutRow> {
    let os = host_os();
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let mut rows: Vec<ShortcutRow> = keymap
        .bindings()
        .filter(|binding| !binding.action().name().starts_with("zed::"))
        .map(|binding| ShortcutRow {
            keys: binding.keystrokes().iter().map(|keystroke| keystroke.unparse(os)).collect::<Vec<_>>().join(" "),
            action: binding.action().name().to_string(),
            context: binding.predicate().map(|predicate| predicate.to_string()).unwrap_or_default(),
        })
        .collect();
    rows.sort_by(|left, right| left.action.cmp(&right.action).then(left.keys.cmp(&right.keys)));
    rows.dedup_by(|left, right| left.action == right.action && left.keys == right.keys && left.context == right.context);
    rows
}

fn matches_search(row: &ShortcutRow, term: &str) -> bool {
    term.is_empty()
        || [&row.keys, &row.action, &row.context].iter().any(|field| field.to_lowercase().contains(term))
}

impl Render for ShortcutsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        let term = self.search.read(cx).text().trim().to_lowercase();
        let rows: Vec<_> = self
            .rows
            .iter()
            .filter(|row| matches_search(row, &term))
            .enumerate()
            .map(|(index, row)| {
                div()
                    .id(("shortcut", index))
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_3()
                    .py_1()
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .text_sm()
                    .child(div().w(px(180.)).flex_none().font_family(mono.clone()).text_color(colors.accent).child(row.keys.clone()))
                    .child(div().flex_1().min_w_0().truncate().text_color(colors.text).child(row.action.clone()))
                    .child(div().w(px(220.)).flex_none().truncate().text_xs().text_color(colors.text_faint).child(row.context.clone()))
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .child(div().w(px(280.)).child(self.search.clone()))
                    .child(
                        Button::new("shortcuts-edit", "Edit keymap.toml")
                            .on_click(cx.listener(|this, _, _, cx| this.edit_keymap(cx))),
                    )
                    .child(
                        Button::new("shortcuts-reload", "Reload")
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
                    ),
            )
            .children((!self.problems.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .text_xs()
                    .text_color(colors.danger)
                    .children(self.problems.iter().map(|problem| div().child(problem.clone())))
            }))
            .child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(colors.text_faint)
                    .child("Your bindings in keymap.toml are added on top of these defaults and win when both match. Press Reload after saving the file."),
            )
            .child(div().id("shortcut-rows").flex_1().min_h_0().overflow_y_scroll().children(rows))
    }
}
