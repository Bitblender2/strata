mod column;
mod selection;

use std::collections::HashSet;

use gpui::Entity;
use ui::{TextInput, TextInputEvent};
use std::ops::Range;

use gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, CursorStyle, EventEmitter, FocusHandle, Focusable, FontWeight,
    KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollStrategy, SharedString,
    UniformListScrollHandle, Window, actions, div, prelude::*, px, uniform_list,
};
use theme::ActiveTheme;
use transfer::{CopyFormat, IdentifierQuote, InsertTarget, Selection};
use ui::{ContextMenu, ContextMenuEntry};

pub use column::{ColumnKind, ColumnSpec};
pub use selection::{CellPosition, GridSelection};

const ROW_HEIGHT: f32 = 26.;
const HEADER_HEIGHT: f32 = 30.;
const ROW_NUMBER_WIDTH: f32 = 56.;
const MIN_COLUMN_WIDTH: f32 = 48.;
const MAX_AUTO_WIDTH: f32 = 360.;
const MAX_COLUMN_WIDTH: f32 = 1200.;
const CHAR_WIDTH: f32 = 7.4;
const WIDTH_SAMPLE_ROWS: usize = 200;
const RESIZE_HANDLE_WIDTH: f32 = 6.;
const NULL_LABEL: &str = "NULL";
const KEY_CONTEXT: &str = "DataGrid";

actions!(
    data_grid,
    [
        CopySelection,
        CopyRowsAsTsv,
        SelectAllRows,
        MoveUp,
        MoveDown,
        MoveLeft,
        MoveRight,
        ExtendUp,
        ExtendDown,
        ExtendLeft,
        ExtendRight,
        EditCell,
        DeleteRows,
    ]
);

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-c", CopySelection, context),
        KeyBinding::new("cmd-shift-c", CopyRowsAsTsv, context),
        KeyBinding::new("cmd-a", SelectAllRows, context),
        KeyBinding::new("up", MoveUp, context),
        KeyBinding::new("down", MoveDown, context),
        KeyBinding::new("left", MoveLeft, context),
        KeyBinding::new("right", MoveRight, context),
        KeyBinding::new("shift-up", ExtendUp, context),
        KeyBinding::new("shift-down", ExtendDown, context),
        KeyBinding::new("shift-left", ExtendLeft, context),
        KeyBinding::new("shift-right", ExtendRight, context),
        KeyBinding::new("enter", EditCell, context),
        KeyBinding::new("cmd-backspace", DeleteRows, context),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSort {
    pub column: usize,
    pub ascending: bool,
}

pub enum DataGridEvent {
    SortChanged(Option<GridSort>),
    SelectionChanged,
    Copied { rows: usize, format: &'static str },
    CellEdited { row: usize, column: usize, value: Option<String> },
    CellSetToDefault { row: usize, column: usize },
    EditRefused { reason: SharedString },
    DuplicateRows(Vec<usize>),
    DeleteRows(Vec<usize>),
    LinkClicked { row: usize, column: usize },
}

#[derive(Default, Clone)]
pub struct GridMarkers {
    pub edited: HashSet<(usize, usize)>,
    pub defaults: HashSet<(usize, usize)>,
    pub inserted: HashSet<usize>,
    pub deleted: HashSet<usize>,
}

struct CellEditor {
    row: usize,
    column: usize,
    input: Entity<TextInput>,
    _subscription: gpui::Subscription,
}

pub struct SelectedCell {
    pub column: SharedString,
    pub data_type: SharedString,
    pub kind: ColumnKind,
    pub value: Option<SharedString>,
}

pub struct InsertTargetSpec {
    pub qualifier: Option<String>,
    pub table: String,
    pub quote: IdentifierQuote,
}

struct GridColumn {
    name: SharedString,
    data_type: SharedString,
    kind: ColumnKind,
    width: f32,
}

struct Resize {
    column: usize,
    start_x: Pixels,
    start_width: f32,
}

enum MenuTarget {
    Header(usize),
    Cells,
}

struct GridMenu {
    position: Point<Pixels>,
    target: MenuTarget,
}

pub struct DataGrid {
    focus_handle: FocusHandle,
    columns: Vec<GridColumn>,
    order: Vec<usize>,
    hidden: HashSet<usize>,
    rows: Vec<Vec<Option<SharedString>>>,
    first_row_number: usize,
    sort: Option<GridSort>,
    selection: Option<GridSelection>,
    scroll_handle: UniformListScrollHandle,
    visible_rows: Range<usize>,
    resizing: Option<Resize>,
    menu: Option<GridMenu>,
    insert_target: Option<InsertTargetSpec>,
    highlight: Option<String>,
    editable: bool,
    markers: GridMarkers,
    link_columns: HashSet<usize>,
    editor: Option<CellEditor>,
    max_editable_chars: Option<usize>,
}

impl EventEmitter<DataGridEvent> for DataGrid {}

fn text_width(text: &str) -> f32 {
    text.chars().count().min(64) as f32 * CHAR_WIDTH + 24.
}

fn single_line(text: &SharedString) -> SharedString {
    if text.contains(['\n', '\r', '\t']) {
        text.replace(['\n', '\r', '\t'], " ").into()
    } else {
        text.clone()
    }
}

impl DataGrid {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            columns: Vec::new(),
            order: Vec::new(),
            hidden: HashSet::new(),
            rows: Vec::new(),
            first_row_number: 1,
            sort: None,
            selection: None,
            scroll_handle: UniformListScrollHandle::new(),
            visible_rows: 0..0,
            resizing: None,
            menu: None,
            insert_target: None,
            highlight: None,
            editable: false,
            markers: GridMarkers::default(),
            link_columns: HashSet::new(),
            editor: None,
            max_editable_chars: None,
        }
    }

    pub fn set_editable(&mut self, editable: bool, max_editable_chars: Option<usize>, cx: &mut Context<Self>) {
        self.editable = editable;
        self.max_editable_chars = max_editable_chars;
        cx.notify();
    }

    pub fn set_markers(&mut self, markers: GridMarkers, cx: &mut Context<Self>) {
        self.markers = markers;
        cx.notify();
    }

    pub fn set_link_columns(&mut self, columns: HashSet<usize>, cx: &mut Context<Self>) {
        self.link_columns = columns;
        cx.notify();
    }

    pub fn replace_rows(&mut self, rows: Vec<Vec<Option<String>>>, cx: &mut Context<Self>) {
        self.rows = rows
            .into_iter()
            .map(|row| row.into_iter().map(|cell| cell.map(SharedString::from)).collect())
            .collect();
        if let Some(selection) = self.selection
            && selection.head.row >= self.rows.len()
        {
            self.selection = None;
            cx.emit(DataGridEvent::SelectionChanged);
        }
        cx.notify();
    }

    fn start_edit(&mut self, row: usize, column: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editable || self.markers.deleted.contains(&row) {
            return;
        }
        let current = self.rows.get(row).and_then(|cells| cells.get(column)).cloned().flatten();
        if let (Some(limit), Some(text)) = (self.max_editable_chars, &current)
            && text.chars().count() >= limit
            && !self.markers.inserted.contains(&row)
        {
            cx.emit(DataGridEvent::EditRefused {
                reason: "This value is too long to edit in the grid; use an UPDATE in a query tab.".into(),
            });
            return;
        }
        let shows_default = self.markers.defaults.contains(&(row, column));
        let input = cx.new(|cx| {
            let mut input = TextInput::new(if shows_default { "DEFAULT" } else { "NULL" }, cx);
            if let Some(text) = current.filter(|_| !shows_default) {
                input.set_text(text, cx);
            }
            input
        });
        let subscription = cx.subscribe(&input, move |this, input, event: &TextInputEvent, cx| match event {
            TextInputEvent::Submitted(_) => {
                let value = input.read(cx).text().to_string();
                this.finish_edit(Some(value), cx);
            }
            TextInputEvent::Cancelled => this.finish_edit(None, cx),
            TextInputEvent::Changed(_) => {}
        });
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.selection = Some(GridSelection::cell(CellPosition { row, column }));
        self.editor = Some(CellEditor {
            row,
            column,
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn finish_edit(&mut self, value: Option<String>, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.take() else { return };
        if let Some(value) = value {
            let original = self.rows.get(editor.row).and_then(|cells| cells.get(editor.column)).cloned().flatten();
            let unchanged = original.as_deref() == Some(value.as_str()) && !self.markers.defaults.contains(&(editor.row, editor.column));
            if !unchanged {
                cx.emit(DataGridEvent::CellEdited {
                    row: editor.row,
                    column: editor.column,
                    value: Some(value),
                });
            }
        }
        cx.notify();
    }

    fn edit_cell(&mut self, _: &EditCell, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(selection) = self.selection {
            self.start_edit(selection.head.row, selection.head.column, window, cx);
        }
    }

    fn selected_rows(&self) -> Vec<usize> {
        self.selection
            .map(|selection| selection.rows().filter(|row| *row < self.rows.len()).collect())
            .unwrap_or_default()
    }

    fn delete_rows(&mut self, _: &DeleteRows, _: &mut Window, cx: &mut Context<Self>) {
        let rows = self.selected_rows();
        if self.editable && !rows.is_empty() {
            self.menu = None;
            cx.emit(DataGridEvent::DeleteRows(rows));
        }
    }

    pub fn set_highlight(&mut self, term: Option<String>, cx: &mut Context<Self>) {
        self.highlight = term.map(|term| term.trim().to_lowercase()).filter(|term| !term.is_empty());
        cx.notify();
    }

    pub fn set_insert_target(&mut self, target: Option<InsertTargetSpec>) {
        self.insert_target = target;
    }

    pub fn set_data(
        &mut self,
        specs: Vec<ColumnSpec>,
        rows: Vec<Vec<Option<String>>>,
        first_row_number: usize,
        cx: &mut Context<Self>,
    ) {
        let same_columns = specs.len() == self.columns.len()
            && specs.iter().zip(&self.columns).all(|(spec, column)| spec.name == column.name.as_ref());
        if !same_columns {
            self.columns = specs
                .into_iter()
                .enumerate()
                .map(|(index, spec)| {
                    let widest_value = rows
                        .iter()
                        .take(WIDTH_SAMPLE_ROWS)
                        .map(|row| row.get(index).and_then(Option::as_deref).map_or(text_width(NULL_LABEL), text_width))
                        .fold(0., f32::max);
                    GridColumn {
                        width: text_width(&spec.name).max(widest_value).clamp(MIN_COLUMN_WIDTH + 24., MAX_AUTO_WIDTH),
                        kind: ColumnKind::from_type(&spec.data_type),
                        name: spec.name.into(),
                        data_type: spec.data_type.into(),
                    }
                })
                .collect();
            self.order = (0..self.columns.len()).collect();
            self.hidden.clear();
        }
        self.rows = rows
            .into_iter()
            .map(|row| row.into_iter().map(|cell| cell.map(SharedString::from)).collect())
            .collect();
        self.first_row_number = first_row_number;
        self.selection = None;
        self.menu = None;
        self.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
        cx.emit(DataGridEvent::SelectionChanged);
        cx.notify();
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn selection(&self) -> Option<GridSelection> {
        self.selection
    }

    pub fn selected_cell(&self) -> Option<SelectedCell> {
        let selection = self.selection?;
        let position = selection.head;
        let column = self.columns.get(position.column)?;
        let value = self.rows.get(position.row)?.get(position.column)?.clone();
        Some(SelectedCell {
            column: column.name.clone(),
            data_type: column.data_type.clone(),
            kind: column.kind,
            value,
        })
    }

    fn visible_columns(&self) -> Vec<usize> {
        self.order.iter().copied().filter(|column| !self.hidden.contains(column)).collect()
    }

    fn display_index(&self, column: usize) -> Option<usize> {
        self.visible_columns().iter().position(|candidate| *candidate == column)
    }

    fn total_width(&self) -> f32 {
        ROW_NUMBER_WIDTH + self.visible_columns().iter().map(|index| self.columns[*index].width).sum::<f32>()
    }

    fn set_selection(&mut self, selection: Option<GridSelection>, cx: &mut Context<Self>) {
        self.selection = selection;
        cx.emit(DataGridEvent::SelectionChanged);
        cx.notify();
    }

    fn set_sort(&mut self, sort: Option<GridSort>, cx: &mut Context<Self>) {
        self.sort = sort;
        self.menu = None;
        cx.emit(DataGridEvent::SortChanged(sort));
        cx.notify();
    }

    fn toggle_sort(&mut self, column: usize, cx: &mut Context<Self>) {
        let next = match self.sort {
            Some(GridSort { column: current, ascending: true }) if current == column => Some(GridSort {
                column,
                ascending: false,
            }),
            Some(GridSort { column: current, ascending: false }) if current == column => None,
            _ => Some(GridSort { column, ascending: true }),
        };
        self.set_sort(next, cx);
    }

    fn click_cell(&mut self, row: usize, column: usize, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.as_ref().is_some_and(|editor| editor.row == row && editor.column == column) {
            return;
        }
        if self.editor.is_some() {
            let value = self.editor.as_ref().map(|editor| editor.input.read(cx).text().to_string());
            self.finish_edit(value, cx);
        }
        if event.modifiers().platform && self.link_columns.contains(&column) {
            cx.emit(DataGridEvent::LinkClicked { row, column });
            return;
        }
        if event.click_count() >= 2 {
            self.start_edit(row, column, window, cx);
            return;
        }
        window.focus(&self.focus_handle, cx);
        let position = CellPosition { row, column };
        let selection = match self.selection {
            Some(mut current) if event.modifiers().shift => {
                current.head = position;
                current
            }
            _ => GridSelection::cell(position),
        };
        self.set_selection(Some(selection), cx);
    }

    fn click_row_number(&mut self, row: usize, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        let column = self.visible_columns().first().copied().unwrap_or(0);
        let position = CellPosition { row, column };
        let selection = match self.selection {
            Some(current) if event.modifiers().shift => GridSelection {
                anchor: current.anchor,
                head: position,
                whole_rows: true,
            },
            _ => GridSelection {
                anchor: position,
                head: position,
                whole_rows: true,
            },
        };
        self.set_selection(Some(selection), cx);
    }

    fn select_all_rows(&mut self, _: &SelectAllRows, _: &mut Window, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let column = self.visible_columns().first().copied().unwrap_or(0);
        self.set_selection(
            Some(GridSelection {
                anchor: CellPosition { row: 0, column },
                head: CellPosition {
                    row: self.rows.len() - 1,
                    column,
                },
                whole_rows: true,
            }),
            cx,
        );
    }

    fn step(&mut self, rows: isize, columns: isize, extend: bool, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let visible = self.visible_columns();
        if visible.is_empty() {
            return;
        }
        let current = self.selection.unwrap_or(GridSelection::cell(CellPosition {
            row: 0,
            column: visible[0],
        }));
        let display = visible.iter().position(|column| *column == current.head.column).unwrap_or(0);
        let next_row = (current.head.row as isize + rows).clamp(0, self.rows.len() as isize - 1) as usize;
        let next_display = (display as isize + columns).clamp(0, visible.len() as isize - 1) as usize;
        let head = CellPosition {
            row: next_row,
            column: visible[next_display],
        };
        let selection = if extend {
            GridSelection { head, ..current }
        } else {
            GridSelection::cell(head)
        };
        self.reveal_row(next_row);
        self.set_selection(Some(selection), cx);
    }

    fn reveal_row(&self, row: usize) {
        if row < self.visible_rows.start {
            self.scroll_handle.scroll_to_item(row, ScrollStrategy::Top);
        } else if row + 1 >= self.visible_rows.end {
            self.scroll_handle.scroll_to_item(row, ScrollStrategy::Bottom);
        }
    }

    fn selected_row_indices(&self) -> Vec<usize> {
        match self.selection {
            Some(selection) => selection.rows().filter(|row| *row < self.rows.len()).collect(),
            None => (0..self.rows.len()).collect(),
        }
    }

    fn copy_selection(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.selection else {
            return;
        };
        let visible = self.visible_columns();
        let columns: Vec<usize> = if selection.whole_rows {
            visible
        } else {
            match selection.display_columns(|column| self.display_index(column)) {
                Some(range) => visible[range].to_vec(),
                None => return,
            }
        };
        let text = selection
            .rows()
            .filter_map(|row| self.rows.get(row))
            .map(|cells| {
                columns
                    .iter()
                    .map(|column| match cells.get(*column).cloned().flatten() {
                        Some(value) => value.replace(['\t', '\n', '\r'], " "),
                        None => if selection.is_single_cell() { NULL_LABEL.to_string() } else { String::new() },
                    })
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.emit(DataGridEvent::Copied {
            rows: selection.row_count(),
            format: "cells",
        });
        self.menu = None;
        cx.notify();
    }

    pub fn export_all(&self, format: CopyFormat) -> String {
        let visible = self.visible_columns();
        let names: Vec<String> = visible.iter().map(|column| self.columns[*column].name.to_string()).collect();
        let rows: Vec<Vec<Option<String>>> = self
            .rows
            .iter()
            .map(|row| visible.iter().map(|column| row.get(*column).cloned().flatten().map(|value| value.to_string())).collect())
            .collect();
        let fallback = InsertTargetSpec {
            qualifier: None,
            table: "query_result".into(),
            quote: IdentifierQuote::Double,
        };
        let spec = self.insert_target.as_ref().unwrap_or(&fallback);
        let target = InsertTarget {
            qualifier: spec.qualifier.as_deref(),
            table: &spec.table,
            quote: spec.quote,
        };
        transfer::format(&Selection { columns: &names, rows: &rows }, format, &target)
    }

    pub fn copy_rows(&mut self, format: CopyFormat, cx: &mut Context<Self>) {
        let visible = self.visible_columns();
        let names: Vec<String> = visible.iter().map(|column| self.columns[*column].name.to_string()).collect();
        let rows: Vec<Vec<Option<String>>> = self
            .selected_row_indices()
            .into_iter()
            .map(|row| {
                visible
                    .iter()
                    .map(|column| self.rows[row].get(*column).cloned().flatten().map(|value| value.to_string()))
                    .collect()
            })
            .collect();
        let fallback = InsertTargetSpec {
            qualifier: None,
            table: "query_result".into(),
            quote: IdentifierQuote::Double,
        };
        let spec = self.insert_target.as_ref().unwrap_or(&fallback);
        let target = InsertTarget {
            qualifier: spec.qualifier.as_deref(),
            table: &spec.table,
            quote: spec.quote,
        };
        let text = transfer::format(&Selection { columns: &names, rows: &rows }, format, &target);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.emit(DataGridEvent::Copied {
            rows: rows.len(),
            format: format.label(),
        });
        self.menu = None;
        cx.notify();
    }

    fn start_resize(&mut self, column: usize, event: &MouseDownEvent, cx: &mut Context<Self>) {
        self.resizing = Some(Resize {
            column,
            start_x: event.position.x,
            start_width: self.columns[column].width,
        });
        cx.notify();
    }

    fn drag(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(resize) = &self.resizing else {
            return;
        };
        if !event.dragging() {
            self.resizing = None;
            cx.notify();
            return;
        }
        let delta = f32::from(event.position.x - resize.start_x);
        let width = (resize.start_width + delta).clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH);
        self.columns[resize.column].width = width;
        cx.notify();
    }

    fn move_column(&mut self, column: usize, step: isize, cx: &mut Context<Self>) {
        let visible = self.visible_columns();
        let Some(display) = visible.iter().position(|candidate| *candidate == column) else {
            return;
        };
        let target_display = display as isize + step;
        if target_display < 0 || target_display as usize >= visible.len() {
            return;
        }
        let other = visible[target_display as usize];
        let from = self.order.iter().position(|candidate| *candidate == column);
        let to = self.order.iter().position(|candidate| *candidate == other);
        if let (Some(from), Some(to)) = (from, to) {
            self.order.swap(from, to);
        }
        self.menu = None;
        cx.notify();
    }

    fn hide_column(&mut self, column: usize, cx: &mut Context<Self>) {
        if self.visible_columns().len() > 1 {
            self.hidden.insert(column);
            if self.selection.is_some_and(|selection| selection.head.column == column) {
                self.selection = None;
                cx.emit(DataGridEvent::SelectionChanged);
            }
        }
        self.menu = None;
        cx.notify();
    }

    fn show_all_columns(&mut self, cx: &mut Context<Self>) {
        self.hidden.clear();
        self.menu = None;
        cx.notify();
    }

    fn open_menu(&mut self, target: MenuTarget, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.menu = Some(GridMenu { position, target });
        cx.notify();
    }

    fn render_menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let menu = self.menu.as_ref()?;
        let mut context_menu = ContextMenu::new(menu.position).on_dismiss(cx.listener(|this, _, _, cx| {
            this.menu = None;
            cx.notify();
        }));
        match menu.target {
            MenuTarget::Header(column) => {
                let sorted_here = self.sort.is_some_and(|sort| sort.column == column);
                context_menu = context_menu
                    .entry(ContextMenuEntry::item(
                        "Sort Ascending",
                        cx.listener(move |this, _, _, cx| this.set_sort(Some(GridSort { column, ascending: true }), cx)),
                    ))
                    .entry(ContextMenuEntry::item(
                        "Sort Descending",
                        cx.listener(move |this, _, _, cx| this.set_sort(Some(GridSort { column, ascending: false }), cx)),
                    ));
                if sorted_here {
                    context_menu =
                        context_menu.entry(ContextMenuEntry::item("Clear Sort", cx.listener(|this, _, _, cx| this.set_sort(None, cx))));
                }
                context_menu = context_menu
                    .entry(ContextMenuEntry::Separator)
                    .entry(ContextMenuEntry::item(
                        "Move Left",
                        cx.listener(move |this, _, _, cx| this.move_column(column, -1, cx)),
                    ))
                    .entry(ContextMenuEntry::item(
                        "Move Right",
                        cx.listener(move |this, _, _, cx| this.move_column(column, 1, cx)),
                    ))
                    .entry(ContextMenuEntry::item(
                        "Hide Column",
                        cx.listener(move |this, _, _, cx| this.hide_column(column, cx)),
                    ));
                if !self.hidden.is_empty() {
                    context_menu = context_menu.entry(ContextMenuEntry::item(
                        format!("Show All Columns ({} hidden)", self.hidden.len()),
                        cx.listener(|this, _, _, cx| this.show_all_columns(cx)),
                    ));
                }
            }
            MenuTarget::Cells => {
                let rows = self.selection.map_or(self.rows.len(), |selection| selection.row_count());
                let noun = if rows == 1 { "Row" } else { "Rows" };
                if let Some(head) = self.selection.map(|selection| selection.head) {
                    if self.link_columns.contains(&head.column) {
                        context_menu = context_menu
                            .entry(
                                ContextMenuEntry::item(
                                    "Open Referenced Row",
                                    cx.listener(move |this, _, _, cx| {
                                        this.menu = None;
                                        cx.emit(DataGridEvent::LinkClicked { row: head.row, column: head.column });
                                    }),
                                )
                                .shortcut("⌘click"),
                            )
                            .entry(ContextMenuEntry::Separator);
                    }
                    if self.editable && !self.markers.deleted.contains(&head.row) {
                        context_menu = context_menu
                            .entry(
                                ContextMenuEntry::item(
                                    "Edit Cell",
                                    cx.listener(move |this, _, window, cx| {
                                        this.menu = None;
                                        this.start_edit(head.row, head.column, window, cx);
                                    }),
                                )
                                .shortcut("↵"),
                            )
                            .entry(ContextMenuEntry::item(
                                "Set NULL",
                                cx.listener(move |this, _, _, cx| {
                                    this.menu = None;
                                    cx.emit(DataGridEvent::CellEdited { row: head.row, column: head.column, value: None });
                                }),
                            ));
                        if self.markers.inserted.contains(&head.row) {
                            context_menu = context_menu.entry(ContextMenuEntry::item(
                                "Set DEFAULT",
                                cx.listener(move |this, _, _, cx| {
                                    this.menu = None;
                                    cx.emit(DataGridEvent::CellSetToDefault { row: head.row, column: head.column });
                                }),
                            ));
                        }
                        let selected = self.selected_rows();
                        let duplicate_rows = selected.clone();
                        context_menu = context_menu
                            .entry(ContextMenuEntry::item(
                                format!("Duplicate {noun}"),
                                cx.listener(move |this, _, _, cx| {
                                    this.menu = None;
                                    cx.emit(DataGridEvent::DuplicateRows(duplicate_rows.clone()));
                                }),
                            ))
                            .entry(
                                ContextMenuEntry::item(
                                    format!("Delete {noun}"),
                                    cx.listener(move |this, _, _, cx| {
                                        this.menu = None;
                                        cx.emit(DataGridEvent::DeleteRows(selected.clone()));
                                    }),
                                )
                                .shortcut("⌘⌫")
                                .destructive(),
                            )
                            .entry(ContextMenuEntry::Separator);
                    }
                }
                context_menu = context_menu
                    .entry(
                        ContextMenuEntry::item(
                            "Copy",
                            cx.listener(|this, _, window, cx| this.copy_selection(&CopySelection, window, cx)),
                        )
                        .shortcut("⌘C"),
                    )
                    .entry(ContextMenuEntry::Separator);
                for format in CopyFormat::ALL {
                    let mut entry = ContextMenuEntry::item(
                        format!("Copy {rows} {noun} as {}", format.label()),
                        cx.listener(move |this, _, _, cx| this.copy_rows(format, cx)),
                    );
                    if format == CopyFormat::Tsv {
                        entry = entry.shortcut("⇧⌘C");
                    }
                    context_menu = context_menu.entry(entry);
                }
                context_menu = context_menu.entry(ContextMenuEntry::Separator).entry(
                    ContextMenuEntry::item(
                        "Select All Rows",
                        cx.listener(|this, _, window, cx| this.select_all_rows(&SelectAllRows, window, cx)),
                    )
                    .shortcut("⌘A"),
                );
            }
        }
        Some(context_menu)
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let sort = self.sort;
        let resizing_column = self.resizing.as_ref().map(|resize| resize.column);
        div()
            .flex()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .bg(colors.elevated)
            .border_b_1()
            .border_color(colors.border)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text_muted)
            .child(div().w(px(ROW_NUMBER_WIDTH)).flex_none().border_r_1().border_color(colors.border_subtle))
            .children(self.visible_columns().into_iter().map(|index| {
                let column = &self.columns[index];
                let arrow = match sort {
                    Some(GridSort { column, ascending: true }) if column == index => " ▲",
                    Some(GridSort { column, ascending: false }) if column == index => " ▼",
                    _ => "",
                };
                let right_aligned = column.kind.right_aligned();
                div()
                    .id(("grid-header", index))
                    .relative()
                    .flex()
                    .items_center()
                    .when(right_aligned, |header| header.justify_end())
                    .flex_none()
                    .w(px(column.width))
                    .h_full()
                    .px_2()
                    .border_r_1()
                    .border_color(colors.border_subtle)
                    .cursor_pointer()
                    .hover(move |style| style.bg(colors.hover))
                    .child(div().truncate().child(format!("{}{arrow}", column.name)))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_sort(index, cx)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.open_menu(MenuTarget::Header(index), event.position, cx)
                        }),
                    )
                    .child(
                        div()
                            .id(("grid-resize", index))
                            .absolute()
                            .top_0()
                            .right(px(-RESIZE_HANDLE_WIDTH / 2.))
                            .w(px(RESIZE_HANDLE_WIDTH))
                            .h_full()
                            .cursor(CursorStyle::ResizeLeftRight)
                            .when(resizing_column == Some(index), |handle| handle.bg(colors.accent))
                            .hover(move |style| style.bg(colors.accent.opacity(0.6)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.start_resize(index, event, cx);
                                }),
                            )
                            .on_click(|_, _, cx| cx.stop_propagation()),
                    )
            }))
    }

    fn render_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.visible_rows = range.clone();
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        let visible = self.visible_columns();
        let highlight = self.highlight.clone();
        let selected_display = self
            .selection
            .and_then(|selection| selection.display_columns(|column| visible.iter().position(|candidate| *candidate == column)));
        range
            .filter_map(|row_index| {
                let cells = self.rows.get(row_index)?;
                let row_selected = self.selection.is_some_and(|selection| selection.contains_row(row_index));
                let row_deleted = self.markers.deleted.contains(&row_index);
                let row_inserted = self.markers.inserted.contains(&row_index);
                let whole_row = row_selected && self.selection.is_some_and(|selection| selection.whole_rows);
                let row = div()
                    .id(("grid-row", row_index))
                    .flex()
                    .h(px(ROW_HEIGHT))
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .when(row_index % 2 == 1, |row| row.bg(colors.surface))
                    .when(row_inserted, |row| row.bg(colors.success.opacity(0.12)))
                    .when(row_deleted, |row| row.bg(colors.danger.opacity(0.14)).line_through())
                    .when(whole_row, |row| row.bg(colors.selection.opacity(0.55)))
                    .child(
                        div()
                            .id(("grid-row-number", row_index))
                            .flex()
                            .items_center()
                            .justify_end()
                            .flex_none()
                            .w(px(ROW_NUMBER_WIDTH))
                            .px_2()
                            .text_xs()
                            .cursor_pointer()
                            .text_color(if row_selected { colors.text } else { colors.text_faint })
                            .when(row_selected, |cell| cell.bg(colors.selection.opacity(0.7)))
                            .border_r_1()
                            .border_color(colors.border_subtle)
                            .child(if row_inserted {
                                "+".to_string()
                            } else if row_deleted {
                                "−".to_string()
                            } else {
                                (self.first_row_number + row_index).to_string()
                            })
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                this.click_row_number(row_index, event, window, cx)
                            })),
                    )
                    .children(visible.iter().enumerate().map(|(display_index, &column_index)| {
                        let column = &self.columns[column_index];
                        let cell = cells.get(column_index).cloned().flatten();
                        let in_selection = row_selected
                            && !whole_row
                            && selected_display.as_ref().is_some_and(|range| range.contains(&display_index));
                        let is_match = highlight
                            .as_ref()
                            .zip(cell.as_ref())
                            .is_some_and(|(term, text)| text.to_lowercase().contains(term.as_str()));
                        let is_head = self
                            .selection
                            .is_some_and(|selection| selection.head == CellPosition { row: row_index, column: column_index });
                        let edited = self.markers.edited.contains(&(row_index, column_index));
                        let shows_default = self.markers.defaults.contains(&(row_index, column_index));
                        let is_link = self.link_columns.contains(&column_index);
                        let editing = self
                            .editor
                            .as_ref()
                            .filter(|editor| editor.row == row_index && editor.column == column_index)
                            .map(|editor| editor.input.clone());
                        let content = match cell {
                            _ if shows_default => div().italic().text_color(colors.text_faint).child("DEFAULT"),
                            Some(text) => {
                                let color = match column.kind {
                                    ColumnKind::Boolean if matches!(text.as_ref(), "t" | "true" | "1") => colors.success,
                                    ColumnKind::Boolean => colors.text_muted,
                                    ColumnKind::Json => colors.accent,
                                    ColumnKind::Binary => colors.text_faint,
                                    ColumnKind::Number => colors.warning,
                                    _ => colors.text,
                                };
                                let color = if is_link { colors.accent } else { color };
                                div().truncate().text_color(color).when(is_link, |cell| cell.underline()).child(single_line(&text))
                            }
                            None => div().italic().text_color(colors.text_faint).child(NULL_LABEL),
                        };
                        div()
                            .id(("grid-cell", row_index * 10_000 + column_index))
                            .flex()
                            .items_center()
                            .when(column.kind.right_aligned(), |cell| cell.justify_end())
                            .flex_none()
                            .w(px(column.width))
                            .h_full()
                            .px_2()
                            .border_r_1()
                            .border_color(colors.border_subtle)
                            .font_family(mono.clone())
                            .text_xs()
                            .when(is_match, |cell| cell.bg(colors.warning.opacity(0.22)))
                            .when(edited, |cell| cell.bg(colors.warning.opacity(0.30)))
                            .when(in_selection, |cell| cell.bg(colors.selection.opacity(0.55)))
                            .when(is_head, |cell| cell.border_1().border_color(colors.accent))
                            .when_some(editing.clone(), |cell, input| cell.px_0().child(input))
                            .when(editing.is_none(), |cell| cell.child(content))
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                this.click_cell(row_index, column_index, event, window, cx)
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                    let inside = this.selection.is_some_and(|selection| selection.contains_row(row_index));
                                    if !inside {
                                        window.focus(&this.focus_handle, cx);
                                        this.set_selection(
                                            Some(GridSelection::cell(CellPosition {
                                                row: row_index,
                                                column: column_index,
                                            })),
                                            cx,
                                        );
                                    }
                                    this.open_menu(MenuTarget::Cells, event.position, cx);
                                }),
                            )
                    }));
                Some(row.into_any_element())
            })
            .collect()
    }
}

impl Focusable for DataGrid {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for DataGrid {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let row_count = self.rows.len();
        div()
            .id("data-grid")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::copy_selection))
            .on_action(cx.listener(|this, _: &CopyRowsAsTsv, _, cx| this.copy_rows(CopyFormat::Tsv, cx)))
            .on_action(cx.listener(Self::select_all_rows))
            .on_action(cx.listener(Self::edit_cell))
            .on_action(cx.listener(Self::delete_rows))
            .on_action(cx.listener(|this, _: &MoveUp, _, cx| this.step(-1, 0, false, cx)))
            .on_action(cx.listener(|this, _: &MoveDown, _, cx| this.step(1, 0, false, cx)))
            .on_action(cx.listener(|this, _: &MoveLeft, _, cx| this.step(0, -1, false, cx)))
            .on_action(cx.listener(|this, _: &MoveRight, _, cx| this.step(0, 1, false, cx)))
            .on_action(cx.listener(|this, _: &ExtendUp, _, cx| this.step(-1, 0, true, cx)))
            .on_action(cx.listener(|this, _: &ExtendDown, _, cx| this.step(1, 0, true, cx)))
            .on_action(cx.listener(|this, _: &ExtendLeft, _, cx| this.step(0, -1, true, cx)))
            .on_action(cx.listener(|this, _: &ExtendRight, _, cx| this.step(0, 1, true, cx)))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.resizing.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .when(self.resizing.is_some(), |grid| grid.cursor(CursorStyle::ResizeLeftRight))
            .size_full()
            .overflow_x_scroll()
            .border_1()
            .border_color(colors.border)
            .rounded_md()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h_full()
                    .w(px(self.total_width()))
                    .child(self.render_header(cx))
                    .child(
                        div().flex_1().min_h_0().child(
                            uniform_list(
                                "data-grid-rows",
                                row_count,
                                cx.processor(|this, range: Range<usize>, _, cx| this.render_rows(range, cx)),
                            )
                            .size_full()
                            .track_scroll(&self.scroll_handle),
                        ),
                    ),
            )
            .children(self.render_menu(cx))
    }
}
