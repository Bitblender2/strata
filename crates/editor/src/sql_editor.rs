use std::ops::Range;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClipboardItem, Context, EntityInputHandler, EventEmitter, FocusHandle, Focusable, KeyBinding,
    KeyContext, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollHandle, SharedString,
    UTF16Selection, Window, actions, anchored, deferred, div, point, prelude::*, px,
};
use sql_lang::{Token, tokenize};
use theme::ActiveTheme;

use crate::buffer;
use crate::element::{EditorElement, EditorLayout};

actions!(
    sql_editor,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteToLineStart,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        LineStart,
        LineEnd,
        SelectLineStart,
        SelectLineEnd,
        DocumentStart,
        DocumentEnd,
        SelectDocumentStart,
        SelectDocumentEnd,
        SelectAll,
        Newline,
        Indent,
        Outdent,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
        ToggleComment,
        TriggerCompletion,
        ConfirmCompletion,
        PreviousCompletion,
        NextCompletion,
        CancelCompletion,
        RunStatement,
        RunAll,
        ShowCharacterPalette,
    ]
);

const CONTEXT: &str = "SqlEditor";
const COMPLETING: &str = "showing_completions";
const INDENT: &str = "  ";
const COMMENT_PREFIX: &str = "-- ";
const TYPING_GROUP_WINDOW: Duration = Duration::from_millis(800);
const MAX_UNDO: usize = 500;
pub(crate) const FONT_SIZE: f32 = 13.;
pub(crate) const LINE_HEIGHT: f32 = 20.;
const MAX_VISIBLE_COMPLETIONS: usize = 10;

pub fn bind_keys(cx: &mut App) {
    let editor = Some(CONTEXT);
    let completing = Some("SqlEditor && showing_completions");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, editor),
        KeyBinding::new("delete", Delete, editor),
        KeyBinding::new("alt-backspace", DeleteWordLeft, editor),
        KeyBinding::new("cmd-backspace", DeleteToLineStart, editor),
        KeyBinding::new("left", Left, editor),
        KeyBinding::new("right", Right, editor),
        KeyBinding::new("up", Up, editor),
        KeyBinding::new("down", Down, editor),
        KeyBinding::new("shift-left", SelectLeft, editor),
        KeyBinding::new("shift-right", SelectRight, editor),
        KeyBinding::new("shift-up", SelectUp, editor),
        KeyBinding::new("shift-down", SelectDown, editor),
        KeyBinding::new("alt-left", WordLeft, editor),
        KeyBinding::new("alt-right", WordRight, editor),
        KeyBinding::new("alt-shift-left", SelectWordLeft, editor),
        KeyBinding::new("alt-shift-right", SelectWordRight, editor),
        KeyBinding::new("cmd-left", LineStart, editor),
        KeyBinding::new("cmd-right", LineEnd, editor),
        KeyBinding::new("home", LineStart, editor),
        KeyBinding::new("end", LineEnd, editor),
        KeyBinding::new("cmd-shift-left", SelectLineStart, editor),
        KeyBinding::new("cmd-shift-right", SelectLineEnd, editor),
        KeyBinding::new("cmd-up", DocumentStart, editor),
        KeyBinding::new("cmd-down", DocumentEnd, editor),
        KeyBinding::new("cmd-shift-up", SelectDocumentStart, editor),
        KeyBinding::new("cmd-shift-down", SelectDocumentEnd, editor),
        KeyBinding::new("cmd-a", SelectAll, editor),
        KeyBinding::new("enter", Newline, editor),
        KeyBinding::new("tab", Indent, editor),
        KeyBinding::new("shift-tab", Outdent, editor),
        KeyBinding::new("cmd-c", Copy, editor),
        KeyBinding::new("cmd-x", Cut, editor),
        KeyBinding::new("cmd-v", Paste, editor),
        KeyBinding::new("cmd-z", Undo, editor),
        KeyBinding::new("cmd-shift-z", Redo, editor),
        KeyBinding::new("cmd-/", ToggleComment, editor),
        KeyBinding::new("ctrl-space", TriggerCompletion, editor),
        KeyBinding::new("cmd-enter", RunStatement, editor),
        KeyBinding::new("cmd-shift-enter", RunAll, editor),
        KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, editor),
        KeyBinding::new("up", PreviousCompletion, completing),
        KeyBinding::new("down", NextCompletion, completing),
        KeyBinding::new("enter", ConfirmCompletion, completing),
        KeyBinding::new("tab", ConfirmCompletion, completing),
        KeyBinding::new("escape", CancelCompletion, completing),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompletionKind {
    Keyword,
    Schema,
    Table,
    View,
    Column,
    Function,
}

impl CompletionKind {
    fn glyph(self) -> &'static str {
        match self {
            CompletionKind::Keyword => "k",
            CompletionKind::Schema => "▤",
            CompletionKind::Table => "T",
            CompletionKind::View => "V",
            CompletionKind::Column => "c",
            CompletionKind::Function => "ƒ",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Completion {
    pub label: SharedString,
    pub kind: CompletionKind,
    pub detail: Option<SharedString>,
    pub insert: String,
}

pub enum EditorEvent {
    Changed,
    Run { all: bool },
    CompletionRequested { prefix: String, qualifier: Option<String> },
}

enum LineEdit {
    Insert { column: usize, text: &'static str },
    Remove { column: usize, count: usize },
}

struct Snapshot {
    text: String,
    selection: Range<usize>,
}

struct CompletionMenu {
    items: Vec<Completion>,
    selected: usize,
    range: Range<usize>,
}

pub struct SqlEditor {
    pub(crate) focus_handle: FocusHandle,
    pub(crate) text: String,
    pub(crate) selection: Range<usize>,
    pub(crate) reversed: bool,
    marked_range: Option<Range<usize>>,
    goal_column: Option<usize>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    last_typing: Option<Instant>,
    pub(crate) line_starts: Vec<usize>,
    pub(crate) tokens: Vec<Token>,
    pub(crate) error_line: Option<usize>,
    pub(crate) placeholder: SharedString,
    completions: Option<CompletionMenu>,
    pub(crate) layout: Option<EditorLayout>,
    pub(crate) scroll_handle: ScrollHandle,
    is_selecting: bool,
    pending_reveal: bool,
}

impl EventEmitter<EditorEvent> for SqlEditor {}

impl SqlEditor {
    pub fn new(text: impl Into<String>, cx: &mut Context<Self>) -> Self {
        let text = text.into();
        let mut editor = Self {
            focus_handle: cx.focus_handle(),
            selection: text.len()..text.len(),
            text,
            reversed: false,
            marked_range: None,
            goal_column: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_typing: None,
            line_starts: Vec::new(),
            tokens: Vec::new(),
            error_line: None,
            placeholder: "Write SQL here. ⌘↵ runs the statement under the cursor, ⇧⌘↵ runs everything.".into(),
            completions: None,
            layout: None,
            scroll_handle: ScrollHandle::new(),
            is_selecting: false,
            pending_reveal: false,
        };
        editor.reindex();
        editor
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn selected_range(&self) -> Range<usize> {
        self.selection.clone()
    }

    pub fn cursor(&self) -> usize {
        if self.reversed { self.selection.start } else { self.selection.end }
    }

    pub fn line_for_offset(&self, offset: usize) -> usize {
        buffer::line_of(&self.line_starts, offset.min(self.text.len()))
    }

    pub fn set_error_line(&mut self, line: Option<usize>, cx: &mut Context<Self>) {
        self.error_line = line;
        if let Some(line) = line {
            let start = self.line_starts.get(line).copied().unwrap_or(0);
            self.move_to(start, cx);
        }
        cx.notify();
    }

    pub fn replace_all(&mut self, text: String, cx: &mut Context<Self>) {
        self.push_undo(false);
        let end = text.len().min(self.cursor());
        self.text = text;
        self.selection = end..end;
        self.after_edit(cx);
    }

    pub fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        self.push_undo(false);
        self.replace_range(self.selection.clone(), text);
        self.after_edit(cx);
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus_handle, cx);
    }

    pub fn set_completions(&mut self, items: Vec<Completion>, cx: &mut Context<Self>) {
        let (range, _) = buffer::identifier_before(&self.text, self.cursor());
        self.completions = (!items.is_empty()).then_some(CompletionMenu { items, selected: 0, range });
        cx.notify();
    }

    fn reindex(&mut self) {
        self.line_starts = buffer::line_starts(&self.text);
        self.tokens = tokenize(&self.text);
    }

    fn push_undo(&mut self, typing: bool) {
        let now = Instant::now();
        let grouped = typing && self.last_typing.is_some_and(|last| now.duration_since(last) < TYPING_GROUP_WINDOW);
        self.last_typing = typing.then_some(now);
        if grouped {
            return;
        }
        self.undo_stack.push(Snapshot {
            text: self.text.clone(),
            selection: self.selection.clone(),
        });
        if self.undo_stack.len() > MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn replace_range(&mut self, range: Range<usize>, new_text: &str) {
        let range = range.start.min(self.text.len())..range.end.min(self.text.len());
        self.text.replace_range(range.clone(), new_text);
        let cursor = range.start + new_text.len();
        self.selection = cursor..cursor;
        self.reversed = false;
        self.marked_range = None;
    }

    fn after_edit(&mut self, cx: &mut Context<Self>) {
        self.reindex();
        self.goal_column = None;
        self.error_line = None;
        self.pending_reveal = true;
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let offset = offset.min(self.text.len());
        self.selection = offset..offset;
        self.reversed = false;
        self.pending_reveal = true;
        self.completions = None;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let offset = offset.min(self.text.len());
        if self.reversed {
            self.selection.start = offset;
        } else {
            self.selection.end = offset;
        }
        if self.selection.end < self.selection.start {
            self.reversed = !self.reversed;
            self.selection = self.selection.end..self.selection.start;
        }
        self.pending_reveal = true;
        self.completions = None;
        cx.notify();
    }

    fn vertical_target(&mut self, lines: isize) -> usize {
        let cursor = self.cursor();
        let line = buffer::line_of(&self.line_starts, cursor);
        let line_start = self.line_starts[line];
        let column = *self.goal_column.get_or_insert_with(|| buffer::column_chars(&self.text, line_start, cursor));
        let target = line as isize + lines;
        if target < 0 {
            return 0;
        }
        if target as usize >= self.line_starts.len() {
            return self.text.len();
        }
        let range = buffer::line_range(&self.text, &self.line_starts, target as usize);
        buffer::offset_for_column(&self.text, range, column)
    }

    fn current_line_range(&self) -> Range<usize> {
        buffer::line_range(&self.text, &self.line_starts, buffer::line_of(&self.line_starts, self.cursor()))
    }

    fn selected_line_numbers(&self) -> Range<usize> {
        let first = buffer::line_of(&self.line_starts, self.selection.start);
        let mut last = buffer::line_of(&self.line_starts, self.selection.end);
        if last > first && self.line_starts.get(last) == Some(&self.selection.end) {
            last -= 1;
        }
        first..last + 1
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        let target = if self.selection.is_empty() {
            buffer::previous_boundary(&self.text, self.cursor())
        } else {
            self.selection.start
        };
        self.goal_column = None;
        self.move_to(target, cx);
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        let target = if self.selection.is_empty() {
            buffer::next_boundary(&self.text, self.cursor())
        } else {
            self.selection.end
        };
        self.goal_column = None;
        self.move_to(target, cx);
    }

    fn up(&mut self, _: &Up, _: &mut Window, cx: &mut Context<Self>) {
        let target = self.vertical_target(-1);
        let goal = self.goal_column;
        self.move_to(target, cx);
        self.goal_column = goal;
    }

    fn down(&mut self, _: &Down, _: &mut Window, cx: &mut Context<Self>) {
        let target = self.vertical_target(1);
        let goal = self.goal_column;
        self.move_to(target, cx);
        self.goal_column = goal;
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_column = None;
        self.select_to(buffer::previous_boundary(&self.text, self.cursor()), cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_column = None;
        self.select_to(buffer::next_boundary(&self.text, self.cursor()), cx);
    }

    fn select_up(&mut self, _: &SelectUp, _: &mut Window, cx: &mut Context<Self>) {
        let target = self.vertical_target(-1);
        self.select_to(target, cx);
    }

    fn select_down(&mut self, _: &SelectDown, _: &mut Window, cx: &mut Context<Self>) {
        let target = self.vertical_target(1);
        self.select_to(target, cx);
    }

    fn word_left(&mut self, _: &WordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_column = None;
        self.move_to(buffer::previous_word(&self.text, self.cursor()), cx);
    }

    fn word_right(&mut self, _: &WordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.goal_column = None;
        self.move_to(buffer::next_word(&self.text, self.cursor()), cx);
    }

    fn select_word_left(&mut self, _: &SelectWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(buffer::previous_word(&self.text, self.cursor()), cx);
    }

    fn select_word_right(&mut self, _: &SelectWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(buffer::next_word(&self.text, self.cursor()), cx);
    }

    fn line_start_target(&self) -> usize {
        let range = self.current_line_range();
        let indent = buffer::leading_whitespace(&self.text[range.clone()]).len();
        let first_text = range.start + indent;
        if self.cursor() == first_text { range.start } else { first_text }
    }

    fn line_start(&mut self, _: &LineStart, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_start_target(), cx);
    }

    fn line_end(&mut self, _: &LineEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.current_line_range().end, cx);
    }

    fn select_line_start(&mut self, _: &SelectLineStart, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_start_target(), cx);
    }

    fn select_line_end(&mut self, _: &SelectLineEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.current_line_range().end, cx);
    }

    fn document_start(&mut self, _: &DocumentStart, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, cx);
    }

    fn document_end(&mut self, _: &DocumentEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.text.len(), cx);
    }

    fn select_document_start(&mut self, _: &SelectDocumentStart, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(0, cx);
    }

    fn select_document_end(&mut self, _: &SelectDocumentEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.text.len(), cx);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.selection = 0..self.text.len();
        self.reversed = false;
        self.completions = None;
        cx.notify();
    }

    fn backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selection.is_empty() {
            let cursor = self.cursor();
            let line_start = self.current_line_range().start;
            let before = &self.text[line_start..cursor];
            if !before.is_empty() && before.chars().all(|character| character == ' ') && before.len() % INDENT.len() == 0 {
                cursor - INDENT.len()..cursor
            } else {
                buffer::previous_boundary(&self.text, cursor)..cursor
            }
        } else {
            self.selection.clone()
        };
        if range.is_empty() {
            return;
        }
        self.push_undo(true);
        self.replace_range(range, "");
        self.after_edit(cx);
        self.request_completions(false, cx);
    }

    fn delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selection.is_empty() {
            self.cursor()..buffer::next_boundary(&self.text, self.cursor())
        } else {
            self.selection.clone()
        };
        if range.is_empty() {
            return;
        }
        self.push_undo(true);
        self.replace_range(range, "");
        self.after_edit(cx);
    }

    fn delete_word_left(&mut self, _: &DeleteWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selection.is_empty() {
            buffer::previous_word(&self.text, self.cursor())..self.cursor()
        } else {
            self.selection.clone()
        };
        self.push_undo(false);
        self.replace_range(range, "");
        self.after_edit(cx);
    }

    fn delete_to_line_start(&mut self, _: &DeleteToLineStart, _: &mut Window, cx: &mut Context<Self>) {
        let range = self.current_line_range().start..self.cursor();
        self.push_undo(false);
        self.replace_range(range, "");
        self.after_edit(cx);
    }

    fn newline(&mut self, _: &Newline, _: &mut Window, cx: &mut Context<Self>) {
        let line = &self.text[self.current_line_range()];
        let indent = buffer::leading_whitespace(line).to_string();
        self.push_undo(false);
        self.replace_range(self.selection.clone(), &format!("\n{indent}"));
        self.after_edit(cx);
    }

    fn indent(&mut self, _: &Indent, _: &mut Window, cx: &mut Context<Self>) {
        let lines = self.selected_line_numbers();
        if lines.len() <= 1 && !self.selection_spans_line() {
            self.push_undo(false);
            self.replace_range(self.selection.clone(), INDENT);
            self.after_edit(cx);
            return;
        }
        self.edit_line_prefixes(lines, |_| Some(LineEdit::Insert { column: 0, text: INDENT }), cx);
    }

    fn selection_spans_line(&self) -> bool {
        !self.selection.is_empty() && self.text[self.selection.clone()].contains('\n')
    }

    fn outdent(&mut self, _: &Outdent, _: &mut Window, cx: &mut Context<Self>) {
        let lines = self.selected_line_numbers();
        self.edit_line_prefixes(
            lines,
            |line| {
                let count = line.chars().take(INDENT.len()).take_while(|character| *character == ' ').count();
                (count > 0).then_some(LineEdit::Remove { column: 0, count })
            },
            cx,
        );
    }

    fn toggle_comment(&mut self, _: &ToggleComment, _: &mut Window, cx: &mut Context<Self>) {
        let lines = self.selected_line_numbers();
        let all_commented = lines.clone().all(|line| {
            let text = &self.text[buffer::line_range(&self.text, &self.line_starts, line)];
            text.trim().is_empty() || text.trim_start().starts_with("--")
        });
        self.edit_line_prefixes(
            lines,
            move |line| {
                if line.trim().is_empty() {
                    return None;
                }
                let column = buffer::leading_whitespace(line).len();
                if all_commented {
                    let count = if line[column..].starts_with(COMMENT_PREFIX) { COMMENT_PREFIX.len() } else { 2 };
                    Some(LineEdit::Remove { column, count })
                } else {
                    Some(LineEdit::Insert {
                        column,
                        text: COMMENT_PREFIX,
                    })
                }
            },
            cx,
        );
    }

    fn edit_line_prefixes(&mut self, lines: Range<usize>, edit: impl Fn(&str) -> Option<LineEdit>, cx: &mut Context<Self>) {
        self.push_undo(false);
        let original_start = self.selection.start;
        let original_end = self.selection.end;
        let mut start_shift: isize = 0;
        let mut end_shift: isize = 0;
        for line in lines.rev() {
            let range = buffer::line_range(&self.text, &self.line_starts, line);
            let Some(line_edit) = edit(&self.text[range.clone()]) else { continue };
            let (position, delta) = match line_edit {
                LineEdit::Insert { column, text } => {
                    let position = range.start + column;
                    self.text.insert_str(position, text);
                    (position, text.len() as isize)
                }
                LineEdit::Remove { column, count } => {
                    let position = range.start + column;
                    let count = count.min(range.end.saturating_sub(position));
                    self.text.replace_range(position..position + count, "");
                    (position, -(count as isize))
                }
            };
            if position < original_start {
                start_shift += delta;
            }
            if position < original_end {
                end_shift += delta;
            }
        }
        let start = (original_start as isize + start_shift).max(0) as usize;
        let end = (original_end as isize + end_shift).max(start as isize) as usize;
        self.selection = start.min(self.text.len())..end.min(self.text.len());
        self.after_edit(cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selection.is_empty() { self.current_line_range() } else { self.selection.clone() };
        cx.write_to_clipboard(ClipboardItem::new_string(self.text[range].to_string()));
    }

    fn cut(&mut self, _: &Cut, _: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.text[self.selection.clone()].to_string()));
        self.push_undo(false);
        self.replace_range(self.selection.clone(), "");
        self.after_edit(cx);
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.push_undo(false);
            self.replace_range(self.selection.clone(), &text.replace("\r\n", "\n"));
            self.after_edit(cx);
        }
    }

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(snapshot) = self.undo_stack.pop() {
            self.redo_stack.push(Snapshot {
                text: std::mem::replace(&mut self.text, snapshot.text),
                selection: std::mem::replace(&mut self.selection, snapshot.selection),
            });
            self.last_typing = None;
            self.after_edit(cx);
        }
    }

    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(snapshot) = self.redo_stack.pop() {
            self.undo_stack.push(Snapshot {
                text: std::mem::replace(&mut self.text, snapshot.text),
                selection: std::mem::replace(&mut self.selection, snapshot.selection),
            });
            self.last_typing = None;
            self.after_edit(cx);
        }
    }

    fn run_statement(&mut self, _: &RunStatement, _: &mut Window, cx: &mut Context<Self>) {
        self.completions = None;
        cx.emit(EditorEvent::Run { all: false });
    }

    fn run_all(&mut self, _: &RunAll, _: &mut Window, cx: &mut Context<Self>) {
        self.completions = None;
        cx.emit(EditorEvent::Run { all: true });
    }

    fn show_character_palette(&mut self, _: &ShowCharacterPalette, window: &mut Window, _: &mut Context<Self>) {
        window.show_character_palette();
    }

    fn request_completions(&mut self, forced: bool, cx: &mut Context<Self>) {
        let (range, qualifier) = buffer::identifier_before(&self.text, self.cursor());
        let prefix = self.text[range].to_string();
        if prefix.is_empty() && qualifier.is_none() && !forced {
            self.completions = None;
            cx.notify();
            return;
        }
        cx.emit(EditorEvent::CompletionRequested { prefix, qualifier });
    }

    fn trigger_completion(&mut self, _: &TriggerCompletion, _: &mut Window, cx: &mut Context<Self>) {
        self.request_completions(true, cx);
    }

    fn confirm_completion(&mut self, _: &ConfirmCompletion, _: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.completions.take() else { return };
        let Some(item) = menu.items.get(menu.selected) else { return };
        self.push_undo(false);
        self.replace_range(menu.range, &item.insert);
        self.after_edit(cx);
    }

    fn accept_completion_at(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = self.completions.as_mut() {
            menu.selected = index;
        }
        let Some(menu) = self.completions.take() else { return };
        let Some(item) = menu.items.get(menu.selected) else { return };
        self.push_undo(false);
        self.replace_range(menu.range, &item.insert);
        self.after_edit(cx);
    }

    fn previous_completion(&mut self, _: &PreviousCompletion, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.completions.as_mut() {
            menu.selected = menu.selected.checked_sub(1).unwrap_or(menu.items.len() - 1);
            cx.notify();
        }
    }

    fn next_completion(&mut self, _: &NextCompletion, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.completions.as_mut() {
            menu.selected = (menu.selected + 1) % menu.items.len();
            cx.notify();
        }
    }

    fn cancel_completion(&mut self, _: &CancelCompletion, _: &mut Window, cx: &mut Context<Self>) {
        self.completions = None;
        cx.notify();
    }

    pub(crate) fn offset_for_position(&self, position: Point<Pixels>) -> usize {
        let Some(layout) = &self.layout else { return self.text.len() };
        let relative_y = position.y - layout.text_origin.y;
        if relative_y < px(0.) {
            return 0;
        }
        let line = (f32::from(relative_y) / LINE_HEIGHT) as usize;
        if line >= self.line_starts.len() {
            return self.text.len();
        }
        let range = buffer::line_range(&self.text, &self.line_starts, line);
        match layout.shaped_line(line) {
            Some(shaped) => {
                let index = shaped.closest_index_for_x(position.x - layout.text_origin.x);
                (range.start + index).min(range.end)
            }
            None => range.start,
        }
    }

    pub(crate) fn position_for_offset(&self, offset: usize) -> Option<Point<Pixels>> {
        let layout = self.layout.as_ref()?;
        let line = buffer::line_of(&self.line_starts, offset);
        let range = buffer::line_range(&self.text, &self.line_starts, line);
        let x = layout
            .shaped_line(line)
            .map_or(px(0.), |shaped| shaped.x_for_index(offset.saturating_sub(range.start).min(range.len())));
        Some(point(layout.text_origin.x + x, layout.text_origin.y + px(line as f32 * LINE_HEIGHT)))
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        let offset = self.offset_for_position(event.position);
        self.completions = None;
        match event.click_count {
            2 => {
                let range = buffer::word_range_at(&self.text, offset);
                self.selection = range;
                self.reversed = false;
                cx.notify();
            }
            3 => {
                let line = buffer::line_of(&self.line_starts, offset);
                let range = buffer::line_range(&self.text, &self.line_starts, line);
                let end = self.line_starts.get(line + 1).copied().unwrap_or(range.end);
                self.selection = range.start..end;
                self.reversed = false;
                cx.notify();
            }
            _ => {
                self.is_selecting = true;
                self.goal_column = None;
                if event.modifiers.shift {
                    self.select_to(offset, cx);
                } else {
                    self.move_to(offset, cx);
                }
            }
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting && event.dragging() {
            let offset = self.offset_for_position(event.position);
            self.select_to(offset, cx);
        }
    }

    pub(crate) fn reveal_cursor_if_needed(&mut self) {
        if !self.pending_reveal {
            return;
        }
        self.pending_reveal = false;
        let bounds = self.scroll_handle.bounds();
        let height = f32::from(bounds.size.height);
        if height <= 0. {
            return;
        }
        let line = buffer::line_of(&self.line_starts, self.cursor()) as f32;
        let top = line * LINE_HEIGHT;
        let bottom = top + LINE_HEIGHT + 8.;
        let mut offset = self.scroll_handle.offset();
        let visible_top = -f32::from(offset.y);
        if top < visible_top {
            offset.y = px(-top);
            self.scroll_handle.set_offset(offset);
        } else if bottom > visible_top + height {
            offset.y = px(-(bottom - height));
            self.scroll_handle.set_offset(offset);
        }
    }

    fn render_completions(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let menu = self.completions.as_ref()?;
        let anchor = self.position_for_offset(menu.range.start)?;
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        let first = menu.selected.saturating_sub(MAX_VISIBLE_COMPLETIONS - 1);
        let visible = menu.items.iter().enumerate().skip(first).take(MAX_VISIBLE_COMPLETIONS);
        let rows: Vec<_> = visible
            .map(|(index, item)| {
                let selected = index == menu.selected;
                div()
                    .id(("completion", index))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(22.))
                    .rounded_sm()
                    .cursor_pointer()
                    .when(selected, |row| row.bg(colors.selection))
                    .hover(move |style| style.bg(colors.selection))
                    .child(div().w(px(14.)).text_xs().text_color(colors.accent).child(item.kind.glyph()))
                    .child(div().flex_1().text_color(colors.text).child(item.label.clone()))
                    .children(item.detail.clone().map(|detail| div().text_xs().text_color(colors.text_faint).child(detail)))
                    .on_click(cx.listener(move |this, _, _, cx| this.accept_completion_at(index, cx)))
            })
            .collect();
        Some(
            deferred(
                anchored().position(point(anchor.x, anchor.y + px(LINE_HEIGHT + 2.))).snap_to_window_with_margin(px(8.)).child(
                    div()
                        .id("completion-menu")
                        .min_w(px(260.))
                        .max_w(px(420.))
                        .p_1()
                        .rounded_md()
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.elevated)
                        .shadow_lg()
                        .font_family(mono)
                        .text_sm()
                        .occlude()
                        .children(rows)
                        .child(
                            div()
                                .px_2()
                                .pt_1()
                                .text_xs()
                                .text_color(colors.text_faint)
                                .child(format!("{} of {} · ↵ or Tab to insert", menu.selected + 1, menu.items.len())),
                        ),
                ),
            )
            .with_priority(6),
        )
    }

    fn utf16_to_offset(&self, utf16: usize) -> usize {
        let mut count = 0;
        for (index, character) in self.text.char_indices() {
            if count >= utf16 {
                return index;
            }
            count += character.len_utf16();
        }
        self.text.len()
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        self.text[..offset.min(self.text.len())].encode_utf16().count()
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.utf16_to_offset(range.start)..self.utf16_to_offset(range.end)
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }
}

impl EntityInputHandler for SqlEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selection),
            reversed: self.reversed,
        })
    }

    fn set_selected_text_range(&mut self, range_utf16: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        self.selection = self.range_from_utf16(&range_utf16);
        self.reversed = false;
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.offset_to_utf16(self.text.len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or(self.marked_range.clone())
            .unwrap_or(self.selection.clone());
        let typing = new_text.chars().count() == 1 && !new_text.contains('\n');
        self.push_undo(typing);
        self.replace_range(range, new_text);
        self.after_edit(cx);
        let identifier = new_text.chars().all(|character| character.is_alphanumeric() || character == '_' || character == '.');
        if typing && identifier {
            self.request_completions(false, cx);
        } else {
            self.completions = None;
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or(self.marked_range.clone())
            .unwrap_or(self.selection.clone());
        self.text.replace_range(range.clone(), new_text);
        self.marked_range = (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        let inserted = new_text.encode_utf16().count();
        let base = self.offset_to_utf16(range.start);
        self.selection = new_selected_range_utf16
            .map(|selected| self.range_from_utf16(&(base + selected.start.min(inserted)..base + selected.end.min(inserted))))
            .unwrap_or(range.start + new_text.len()..range.start + new_text.len());
        self.reindex();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let start = self.position_for_offset(range.start)?;
        let end = self.position_for_offset(range.end)?;
        Some(Bounds::from_corners(start, point(end.x.max(start.x + px(1.)), start.y + px(LINE_HEIGHT))))
    }

    fn character_index_for_point(&mut self, point: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.offset_to_utf16(self.offset_for_position(point)))
    }
}

impl Focusable for SqlEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SqlEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.reveal_cursor_if_needed();
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        let mut key_context = KeyContext::default();
        key_context.add(CONTEXT);
        if self.completions.is_some() {
            key_context.add(COMPLETING);
        }
        div()
            .key_context(key_context)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_to_line_start))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::line_start))
            .on_action(cx.listener(Self::line_end))
            .on_action(cx.listener(Self::select_line_start))
            .on_action(cx.listener(Self::select_line_end))
            .on_action(cx.listener(Self::document_start))
            .on_action(cx.listener(Self::document_end))
            .on_action(cx.listener(Self::select_document_start))
            .on_action(cx.listener(Self::select_document_end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::indent))
            .on_action(cx.listener(Self::outdent))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::toggle_comment))
            .on_action(cx.listener(Self::trigger_completion))
            .on_action(cx.listener(Self::confirm_completion))
            .on_action(cx.listener(Self::previous_completion))
            .on_action(cx.listener(Self::next_completion))
            .on_action(cx.listener(Self::cancel_completion))
            .on_action(cx.listener(Self::run_statement))
            .on_action(cx.listener(Self::run_all))
            .on_action(cx.listener(Self::show_character_palette))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .size_full()
            .bg(colors.surface)
            .font_family(mono)
            .text_size(px(FONT_SIZE))
            .line_height(px(LINE_HEIGHT))
            .cursor(gpui::CursorStyle::IBeam)
            .child(
                div()
                    .id("sql-editor-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
                    .child(EditorElement::new(cx.entity())),
            )
            .children(self.render_completions(cx))
    }
}
