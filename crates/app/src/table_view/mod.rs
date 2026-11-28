mod editing;
mod structure;
mod transfer_ui;

use std::time::{Duration, Instant};

use db_core::{DriverKind, Filter, FilterOperator, PageRequest, SortDirection, SortOrder, TableDetails};
use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyBinding,
    SharedString, Subscription, Window, actions, div, prelude::*, px,
};
use grid::{ColumnKind, ColumnSpec, DataGrid, DataGridEvent, GridSort, InsertTargetSpec};
use settings::AppSettings;
use theme::ActiveTheme;
use transfer::IdentifierQuote;
use ui::{Button, ButtonVariant, Dropdown, TextInput, TextInputEvent, ToastKind, dropdown};

use crate::explorer::TableTarget;
use editing::{PendingChanges, Review};
use structure::SchemaFormState;
use transfer_ui::TransferDialog;

actions!(table_view, [ReviewChanges]);

const KEY_CONTEXT: &str = "TableView";
const VALUE_PANEL_WIDTH: f32 = 340.;
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(300);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("cmd-s", ReviewChanges, Some(KEY_CONTEXT))]);
}

pub enum TableViewEvent {
    Toast(ToastKind, SharedString),
    OpenReferenced {
        database: String,
        schema: String,
        table: String,
        filters: Vec<Filter>,
    },
}

struct FilterRow {
    column: Entity<Dropdown>,
    operator: Entity<Dropdown>,
    value: Entity<TextInput>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Data,
    Columns,
    Indexes,
    ForeignKeys,
    Triggers,
    Ddl,
}

enum Load<T> {
    Loading,
    Ready(T),
    Failed(SharedString),
}

struct PageInfo {
    rows: usize,
    has_more: bool,
    elapsed: Duration,
}

pub struct TableView {
    focus_handle: FocusHandle,
    target: TableTarget,
    section: Section,
    details: Load<TableDetails>,
    grid: Entity<DataGrid>,
    page: Load<PageInfo>,
    page_rows: Vec<Vec<Option<String>>>,
    column_names: Vec<String>,
    offset: u64,
    sort: Option<SortOrder>,
    filters: Vec<Filter>,
    search: Option<String>,
    search_input: Entity<TextInput>,
    search_generation: usize,
    filter_rows: Vec<FilterRow>,
    filter_bar_open: bool,
    value_panel_open: bool,
    exact_count: Option<Load<i64>>,
    page_generation: usize,
    page_abort: Option<db_runtime::AbortHandle>,
    pending: PendingChanges,
    review: Option<Review>,
    schema_form: Option<SchemaFormState>,
    ddl: Option<Load<String>>,
    transfer_dialog: Option<TransferDialog>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<TableViewEvent> for TableView {}

impl TableView {
    pub fn new(target: TableTarget, filters: Vec<Filter>, cx: &mut Context<Self>) -> Self {
        let grid = cx.new(DataGrid::new);
        let quote = match target.session.driver() {
            DriverKind::Postgres | DriverKind::Sqlite => IdentifierQuote::Double,
            DriverKind::MySql => IdentifierQuote::Backtick,
        };
        let qualifier = if target.show_schema { target.schema.clone() } else { target.database.clone() };
        let insert_target = InsertTargetSpec {
            qualifier: Some(qualifier),
            table: target.table.clone(),
            quote,
        };
        grid.update(cx, |grid, _| grid.set_insert_target(Some(insert_target)));
        let search_input = cx.new(|cx| TextInput::new("Search rows…", cx));
        let search_subscription = cx.subscribe(&search_input, |this, input, event: &TextInputEvent, cx| match event {
            TextInputEvent::Changed(text) => this.schedule_search(text.to_string(), cx),
            TextInputEvent::Submitted(text) => this.apply_search(text.to_string(), cx),
            TextInputEvent::Cancelled => input.update(cx, |input, cx| input.set_text("", cx)),
        });
        let grid_subscription = cx.subscribe(&grid, |this, _, event: &DataGridEvent, cx| match event {
            DataGridEvent::SortChanged(sort) => this.apply_sort(*sort, cx),
            DataGridEvent::SelectionChanged => cx.notify(),
            DataGridEvent::Copied { rows, format } => {
                let noun = if *rows == 1 { "row" } else { "rows" };
                cx.emit(TableViewEvent::Toast(ToastKind::Info, format!("Copied {rows} {noun} ({format})").into()));
            }
            DataGridEvent::CellEdited { row, column, value } => this.edit_cell(*row, *column, value.clone(), cx),
            DataGridEvent::CellSetToDefault { row, column } => this.set_default(*row, *column, cx),
            DataGridEvent::EditRefused { reason } => cx.emit(TableViewEvent::Toast(ToastKind::Info, reason.clone())),
            DataGridEvent::DuplicateRows(rows) => this.duplicate_rows(rows.clone(), cx),
            DataGridEvent::DeleteRows(rows) => this.delete_rows(rows.clone(), cx),
            DataGridEvent::LinkClicked { row, column } => this.follow_reference(*row, *column, cx),
        });
        let mut view = Self {
            focus_handle: cx.focus_handle(),
            target,
            section: Section::Data,
            details: Load::Loading,
            grid,
            page: Load::Loading,
            page_rows: Vec::new(),
            column_names: Vec::new(),
            offset: 0,
            sort: None,
            filters,
            search: None,
            search_input,
            search_generation: 0,
            filter_rows: Vec::new(),
            filter_bar_open: false,
            value_panel_open: false,
            exact_count: None,
            page_generation: 0,
            page_abort: None,
            pending: PendingChanges::default(),
            review: None,
            schema_form: None,
            ddl: None,
            transfer_dialog: None,
            _subscriptions: vec![grid_subscription, search_subscription],
        };
        view.load_details(cx);
        view.load_page(cx);
        view
    }

    pub fn title(&self) -> SharedString {
        let marker = if self.pending.is_empty() { "" } else { " •" };
        format!("{}{marker}", self.target.table).into()
    }

    pub fn target(&self) -> &TableTarget {
        &self.target
    }

    pub fn set_external_filters(&mut self, filters: Vec<Filter>, cx: &mut Context<Self>) {
        if !self.guard_pending(cx) {
            return;
        }
        self.section = Section::Data;
        self.filter_rows.clear();
        self.filter_bar_open = false;
        self.filters = filters;
        self.reload_from_start(cx);
    }

    fn guard_pending(&mut self, cx: &mut Context<Self>) -> bool {
        if self.pending.is_empty() {
            return true;
        }
        cx.emit(TableViewEvent::Toast(
            ToastKind::Info,
            "Apply (⌘S) or discard your pending changes first".into(),
        ));
        false
    }

    fn page_size(cx: &App) -> u32 {
        cx.settings().query_row_limit.clamp(10, 100_000)
    }

    fn load_details(&mut self, cx: &mut Context<Self>) {
        let target = self.target.clone();
        let task = db_runtime::spawn(cx, async move {
            target
                .session
                .table_details(target.database.clone(), target.schema.clone(), target.table.clone())
                .await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.details = match result {
                    Ok(details) => Load::Ready(details),
                    Err(error) => Load::Failed(format!("{error:#}").into()),
                };
                this.sync_editing(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn load_page(&mut self, cx: &mut Context<Self>) {
        if let Some(abort) = self.page_abort.take() {
            abort.abort();
        }
        self.page = Load::Loading;
        self.page_generation += 1;
        let generation = self.page_generation;
        let target = self.target.clone();
        let offset = self.offset;
        let request = PageRequest {
            limit: Self::page_size(cx),
            offset,
            sort: self.sort.clone(),
            filters: self.filters.clone(),
            search: self.search.clone(),
        };
        let started = Instant::now();
        let (task, abort) = db_runtime::spawn_abortable(cx, async move {
            target
                .session
                .fetch_rows(target.database.clone(), target.schema.clone(), target.table.clone(), request)
                .await
        });
        self.page_abort = Some(abort);
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.page_generation != generation {
                    return;
                }
                this.page_abort = None;
                match result {
                    Ok(page) => {
                        this.page = Load::Ready(PageInfo {
                            rows: page.rows.len(),
                            has_more: page.has_more,
                            elapsed: started.elapsed(),
                        });
                        this.column_names = page.columns.clone();
                        this.page_rows = page.rows.clone();
                        this.pending = PendingChanges::default();
                        let specs = this.column_specs(&page.columns);
                        let first_row = usize::try_from(offset).unwrap_or(usize::MAX).saturating_add(1);
                        this.grid.update(cx, |grid, cx| {
                            grid.set_data(specs, page.rows, first_row, cx);
                            grid.set_markers(grid::GridMarkers::default(), cx);
                        });
                        this.sync_editing(cx);
                    }
                    Err(error) => this.page = Load::Failed(format!("{error:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn cancel_page(&mut self, cx: &mut Context<Self>) {
        if let Some(abort) = self.page_abort.take() {
            abort.abort();
            self.page_generation += 1;
            self.page = Load::Failed("Cancelled. Press Refresh to load again.".into());
            cx.notify();
        }
    }

    fn column_specs(&self, names: &[String]) -> Vec<ColumnSpec> {
        let types: Vec<(String, String)> = match &self.details {
            Load::Ready(details) => details
                .columns
                .iter()
                .map(|column| (column.name.clone(), column.data_type.clone()))
                .collect(),
            _ => Vec::new(),
        };
        names
            .iter()
            .map(|name| ColumnSpec {
                name: name.clone(),
                data_type: types
                    .iter()
                    .find(|(column, _)| column == name)
                    .map(|(_, data_type)| data_type.clone())
                    .unwrap_or_default(),
            })
            .collect()
    }

    fn column_names_for_filters(&self) -> Vec<SharedString> {
        match &self.details {
            Load::Ready(details) => details.columns.iter().map(|column| column.name.clone().into()).collect(),
            _ => self.column_names.iter().cloned().map(Into::into).collect(),
        }
    }

    fn add_filter_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let columns = self.column_names_for_filters();
        if columns.is_empty() {
            return;
        }
        let column = dropdown(cx, columns, 0, 180.);
        let operator = dropdown(
            cx,
            FilterOperator::ALL.iter().map(|operator| SharedString::from(operator.label())).collect(),
            0,
            140.,
        );
        let value = cx.new(|cx| TextInput::new("value", cx));
        self._subscriptions.push(cx.subscribe(&value, |this, _, event: &TextInputEvent, cx| {
            if let TextInputEvent::Submitted(_) = event {
                this.apply_filters(cx);
            }
        }));
        self._subscriptions.push(cx.observe(&operator, |_, _, cx| cx.notify()));
        let focus = value.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.filter_rows.push(FilterRow { column, operator, value });
        self.filter_bar_open = true;
        cx.notify();
    }

    fn remove_filter_row(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.filter_rows.len() {
            self.filter_rows.remove(index);
            if self.filter_rows.is_empty() {
                self.filter_bar_open = false;
                if !self.filters.is_empty() && self.guard_pending(cx) {
                    self.filters.clear();
                    self.reload_from_start(cx);
                }
            }
            cx.notify();
        }
    }

    fn apply_filters(&mut self, cx: &mut Context<Self>) {
        if !self.guard_pending(cx) {
            return;
        }
        let columns = self.column_names_for_filters();
        self.filters = self
            .filter_rows
            .iter()
            .filter_map(|row| {
                let column = columns.get(row.column.read(cx).selected())?.to_string();
                let operator = FilterOperator::ALL[row.operator.read(cx).selected()];
                let value = row.value.read(cx).text().to_string();
                (!operator.needs_value() || !value.is_empty()).then_some(Filter { column, operator, value })
            })
            .collect();
        self.reload_from_start(cx);
    }

    fn clear_filters(&mut self, cx: &mut Context<Self>) {
        if !self.guard_pending(cx) {
            return;
        }
        self.filter_rows.clear();
        self.filter_bar_open = false;
        if !self.filters.is_empty() {
            self.filters.clear();
            self.reload_from_start(cx);
        }
        cx.notify();
    }

    fn schedule_search(&mut self, text: String, cx: &mut Context<Self>) {
        self.search_generation += 1;
        let generation = self.search_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            this.update(cx, |this, cx| {
                if this.search_generation == generation {
                    this.apply_search(text, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn apply_search(&mut self, text: String, cx: &mut Context<Self>) {
        self.search_generation += 1;
        let term = Some(text.trim().to_string()).filter(|term| !term.is_empty());
        if term == self.search || !self.guard_pending(cx) {
            return;
        }
        self.search = term.clone();
        self.grid.update(cx, |grid, cx| grid.set_highlight(term, cx));
        self.reload_from_start(cx);
    }

    fn reload_from_start(&mut self, cx: &mut Context<Self>) {
        self.offset = 0;
        self.exact_count = None;
        self.load_page(cx);
    }

    fn toggle_filter_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter_rows.is_empty() {
            self.add_filter_row(window, cx);
        } else {
            self.filter_bar_open = !self.filter_bar_open;
            cx.notify();
        }
    }

    fn count_rows(&mut self, cx: &mut Context<Self>) {
        self.exact_count = Some(Load::Loading);
        let target = self.target.clone();
        let filters = self.filters.clone();
        let search = self.search.clone();
        let task = db_runtime::spawn(cx, async move {
            target
                .session
                .count_rows(target.database.clone(), target.schema.clone(), target.table.clone(), filters, search)
                .await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.exact_count = Some(match result {
                    Ok(count) => Load::Ready(count),
                    Err(error) => Load::Failed(format!("{error:#}").into()),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn apply_sort(&mut self, sort: Option<GridSort>, cx: &mut Context<Self>) {
        if !self.guard_pending(cx) {
            return;
        }
        self.sort = sort.and_then(|sort| {
            Some(SortOrder {
                column: self.column_names.get(sort.column)?.clone(),
                direction: if sort.ascending { SortDirection::Ascending } else { SortDirection::Descending },
            })
        });
        self.offset = 0;
        self.load_page(cx);
    }

    fn change_page(&mut self, forward: bool, cx: &mut Context<Self>) {
        if !self.guard_pending(cx) {
            return;
        }
        let size = u64::from(Self::page_size(cx));
        self.offset = if forward { self.offset + size } else { self.offset.saturating_sub(size) };
        self.load_page(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.guard_pending(cx) {
            return;
        }
        self.exact_count = None;
        self.ddl = None;
        self.load_details(cx);
        self.load_page(cx);
        if self.section == Section::Ddl {
            self.load_ddl(cx);
        }
    }

    fn select_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        if section == Section::Ddl && self.ddl.is_none() {
            self.load_ddl(cx);
        }
        cx.notify();
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .flex()
            .items_start()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text)
                            .child(self.target.qualified_name()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.text_muted)
                            .child(format!("{} · {}", self.target.kind.label(), self.target.connection_name)),
                    ),
            )
            .child(Button::new("table-refresh", "Refresh").on_click(cx.listener(|this, _, _, cx| this.refresh(cx))))
    }

    fn render_sections(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let counts = match &self.details {
            Load::Ready(details) => Some((
                details.columns.len(),
                details.indexes.len(),
                details.foreign_keys.len(),
                details.triggers.len(),
            )),
            _ => None,
        };
        let label = |name: &str, count: Option<usize>| match count {
            Some(count) => format!("{name} ({count})"),
            None => name.to_string(),
        };
        let sections = [
            (Section::Data, "Data".to_string()),
            (Section::Columns, label("Columns", counts.map(|counts| counts.0))),
            (Section::Indexes, label("Indexes", counts.map(|counts| counts.1))),
            (Section::ForeignKeys, label("Foreign Keys", counts.map(|counts| counts.2))),
            (Section::Triggers, label("Triggers", counts.map(|counts| counts.3))),
            (Section::Ddl, "DDL".to_string()),
        ];
        div()
            .flex()
            .gap_1()
            .border_b_1()
            .border_color(colors.border_subtle)
            .children(sections.into_iter().enumerate().map(|(index, (section, text))| {
                let active = self.section == section;
                div()
                    .id(("table-section", index))
                    .px_3()
                    .py_2()
                    .text_sm()
                    .cursor_pointer()
                    .border_b_2()
                    .border_color(if active { colors.accent } else { gpui::transparent_black() })
                    .text_color(if active { colors.text } else { colors.text_muted })
                    .hover(move |style| style.text_color(colors.text))
                    .child(text)
                    .on_click(cx.listener(move |this, _, _, cx| this.select_section(section, cx)))
            }))
    }

    fn render_filter_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(colors.border_subtle)
            .bg(colors.panel)
            .children(self.filter_rows.iter().enumerate().map(|(index, row)| {
                let operator = FilterOperator::ALL[row.operator.read(cx).selected()];
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().w(px(36.)).text_xs().text_color(colors.text_faint).child(if index == 0 { "WHERE" } else { "AND" }))
                    .child(row.column.clone())
                    .child(row.operator.clone())
                    .child(
                        div()
                            .flex_1()
                            .when(operator.needs_value(), |cell| cell.child(row.value.clone()))
                            .when(!operator.needs_value(), |cell| cell.h(px(28.))),
                    )
                    .child(
                        Button::new(("filter-remove", index), "×")
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(move |this, _, _, cx| this.remove_filter_row(index, cx))),
                    )
            }))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .pl(px(44.))
                    .child(
                        Button::new("filter-add", "+ Add condition")
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, window, cx| this.add_filter_row(window, cx))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("filter-clear", "Clear")
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(cx.listener(|this, _, _, cx| this.clear_filters(cx))),
                            )
                            .child(
                                Button::new("filter-apply", "Apply")
                                    .variant(ButtonVariant::Primary)
                                    .shortcut("↵")
                                    .on_click(cx.listener(|this, _, _, cx| this.apply_filters(cx))),
                            ),
                    ),
            )
    }

    fn render_filter_chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let summary = self
            .filters
            .iter()
            .map(|filter| {
                if filter.operator.needs_value() {
                    format!("{} {} {}", filter.column, filter.operator.label(), filter.value)
                } else {
                    format!("{} {}", filter.column, filter.operator.label())
                }
            })
            .collect::<Vec<_>>()
            .join("  AND  ");
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(colors.selection.opacity(0.4))
            .text_xs()
            .text_color(colors.text)
            .child(format!("WHERE {summary}"))
            .child(
                Button::new("filter-chips-clear", "Clear")
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| this.clear_filters(cx))),
            )
    }

    fn render_value_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        let selected = self.grid.read(cx).selected_cell();
        let body = match &selected {
            None => div()
                .text_sm()
                .text_color(colors.text_faint)
                .child("Select a cell to see its full value.")
                .into_any_element(),
            Some(cell) => {
                let (text, is_null) = match &cell.value {
                    Some(value) => (display_value(value, cell.kind), false),
                    None => ("NULL".to_string(), true),
                };
                let characters = cell.value.as_ref().map(|value| value.chars().count()).unwrap_or(0);
                let copy_text = cell.value.as_ref().map(|value| value.to_string()).unwrap_or_default();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(cell.column.clone()))
                    .child(div().text_xs().text_color(colors.text_faint).child(format!("{} · {characters} characters", cell.data_type)))
                    .child(
                        div()
                            .p_2()
                            .rounded_md()
                            .border_1()
                            .border_color(colors.border_subtle)
                            .bg(colors.surface)
                            .font_family(mono)
                            .text_xs()
                            .text_color(if is_null { colors.text_faint } else { colors.text })
                            .child(text),
                    )
                    .child(
                        div().flex().gap_2().child(Button::new("value-copy", "Copy value").disabled(is_null).on_click(cx.listener(
                            move |_, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                                cx.emit(TableViewEvent::Toast(ToastKind::Info, "Copied value".into()));
                            },
                        ))),
                    )
                    .when(characters >= db_core::MAX_CELL_CHARS as usize, |panel| {
                        panel.child(
                            div()
                                .text_xs()
                                .text_color(colors.warning)
                                .child(format!("Showing the first {} characters.", db_core::MAX_CELL_CHARS)),
                        )
                    })
                    .into_any_element()
            }
        };
        div()
            .id("value-panel")
            .flex_none()
            .w(px(VALUE_PANEL_WIDTH))
            .h_full()
            .overflow_y_scroll()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(colors.border)
            .bg(colors.panel)
            .child(body)
    }

    fn render_edit_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let blocker = self.editing_blocker();
        let pending = self.pending.count();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("table-export", "Export…")
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| this.open_export(cx))),
                    )
                    .when(blocker.is_none(), |bar| {
                        bar.child(
                            Button::new("table-import", "Import…")
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.start_import(cx))),
                        )
                        .child(
                            Button::new("table-add-row", "+ Row")
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.add_row(cx))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.text_faint)
                                .child("Double-click a cell to edit · right-click for NULL, duplicate, delete"),
                        )
                    })
                    .when_some(blocker, |bar, reason| bar.child(div().text_xs().text_color(colors.text_faint).child(reason))),
            )
            .when(pending > 0, |bar| {
                bar.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .text_color(colors.warning)
                                .child(format!("{pending} pending change{}", if pending == 1 { "" } else { "s" })),
                        )
                        .child(
                            Button::new("table-discard", "Discard")
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.discard_changes(cx))),
                        )
                        .child(
                            Button::new("table-review", "Review & Apply")
                                .variant(ButtonVariant::Primary)
                                .shortcut("⌘S")
                                .on_click(cx.listener(|this, _, _, cx| this.open_review(cx))),
                        ),
                )
            })
    }

    fn render_data(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let has_pending = !self.pending.is_empty();
        let estimate = match &self.details {
            Load::Ready(details) if self.filters.is_empty() && self.search.is_none() => details.estimated_rows,
            _ => None,
        };
        let (range_label, timing_label, has_more, loading) = match &self.page {
            Load::Loading => ("Loading rows…".to_string(), String::new(), false, true),
            Load::Failed(_) => (String::new(), String::new(), false, false),
            Load::Ready(info) if info.rows == 0 => (
                if self.search.is_some() || !self.filters.is_empty() { "No matching rows" } else { "No rows" }.to_string(),
                format_elapsed(info.elapsed),
                false,
                false,
            ),
            Load::Ready(info) => (
                format!(
                    "Rows {}–{}",
                    format_count(self.offset as i64 + 1),
                    format_count(self.offset as i64 + info.rows as i64)
                ),
                format_elapsed(info.elapsed),
                info.has_more,
                false,
            ),
        };
        let total_label = match &self.exact_count {
            Some(Load::Ready(count)) => format!("of {}", format_count(*count)),
            Some(Load::Loading) => "counting…".to_string(),
            Some(Load::Failed(_)) => "count failed".to_string(),
            None => estimate.map(|rows| format!("of ~{}", format_count(rows))).unwrap_or_default(),
        };
        let sort_label = self
            .sort
            .as_ref()
            .map(|sort| {
                let arrow = if sort.direction == SortDirection::Ascending { "▲" } else { "▼" };
                format!("sorted by {} {arrow}", sort.column)
            })
            .unwrap_or_default();
        let filter_label = match self.filters.len() {
            0 => "Filter".to_string(),
            count => format!("Filter ({count})"),
        };
        let can_filter = !self.column_names_for_filters().is_empty();

        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .text_sm()
                    .text_color(colors.text_muted)
                    .child(div().w(px(220.)).child(self.search_input.clone()))
                    .child(
                        Button::new("table-filter", filter_label)
                            .variant(if self.filters.is_empty() { ButtonVariant::Secondary } else { ButtonVariant::Primary })
                            .disabled(!can_filter)
                            .on_click(cx.listener(|this, _, window, cx| this.toggle_filter_bar(window, cx))),
                    )
                    .child(range_label)
                    .child(div().text_color(colors.text_faint).child(total_label))
                    .child(div().text_xs().text_color(colors.text_faint).child(timing_label))
                    .child(div().text_xs().text_color(colors.accent).child(sort_label)),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .when(loading, |bar| {
                        bar.child(Button::new("table-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| this.cancel_page(cx))))
                    })
                    .child(
                        Button::new("table-count", "Count rows")
                            .variant(ButtonVariant::Ghost)
                            .disabled(matches!(self.exact_count, Some(Load::Loading)))
                            .on_click(cx.listener(|this, _, _, cx| this.count_rows(cx))),
                    )
                    .child(
                        Button::new("table-value-panel", "Value panel")
                            .variant(if self.value_panel_open { ButtonVariant::Primary } else { ButtonVariant::Ghost })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.value_panel_open = !this.value_panel_open;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("table-previous", "‹ Previous")
                            .disabled(loading || self.offset == 0 || has_pending)
                            .on_click(cx.listener(|this, _, _, cx| this.change_page(false, cx))),
                    )
                    .child(
                        Button::new("table-next", "Next ›")
                            .disabled(loading || !has_more || has_pending)
                            .on_click(cx.listener(|this, _, _, cx| this.change_page(true, cx))),
                    ),
            );

        let grid_area = match &self.page {
            Load::Failed(message) => div().text_sm().text_color(colors.danger).child(message.clone()).into_any_element(),
            _ => self.grid.clone().into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .gap_2()
            .flex_1()
            .min_h_0()
            .child(toolbar)
            .when(self.filter_bar_open && !self.filter_rows.is_empty(), |data| data.child(self.render_filter_bar(cx)))
            .when(self.filter_rows.is_empty() && !self.filters.is_empty(), |data| data.child(self.render_filter_chips(cx)))
            .child(self.render_edit_bar(cx))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .flex_1()
                    .min_h_0()
                    .child(div().flex_1().min_w_0().h_full().child(grid_area))
                    .when(self.value_panel_open, |row| row.child(self.render_value_panel(cx))),
            )
            .into_any_element()
    }
}

impl Focusable for TableView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn format_elapsed(elapsed: Duration) -> String {
    let millis = elapsed.as_secs_f64() * 1000.;
    if millis < 1000. {
        format!("{millis:.0} ms")
    } else {
        format!("{:.2} s", millis / 1000.)
    }
}

fn display_value(value: &str, kind: ColumnKind) -> String {
    let trimmed = value.trim_start();
    let looks_like_json = kind == ColumnKind::Json || trimmed.starts_with('{') || trimmed.starts_with('[');
    if looks_like_json
        && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(value)
        && let Ok(pretty) = serde_json::to_string_pretty(&parsed)
    {
        return pretty;
    }
    value.to_string()
}

fn format_count(value: i64) -> String {
    let digits = value.abs().to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if value < 0 { format!("-{grouped}") } else { grouped }
}


impl Render for TableView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.section {
            Section::Data => self.render_data(cx),
            _ => self.render_structure(cx),
        };
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &ReviewChanges, _, cx| this.open_review(cx)))
            .flex()
            .flex_col()
            .gap_3()
            .size_full()
            .px_6()
            .pt_5()
            .pb_3()
            .child(self.render_header(cx))
            .child(self.render_sections(cx))
            .child(content)
            .children(self.render_review(cx))
            .children(self.render_schema_form(cx))
            .children(self.render_transfer_dialog(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_prints_json_values() {
        assert_eq!(display_value("{\"a\":1}", ColumnKind::Text), "{\n  \"a\": 1\n}");
        assert_eq!(display_value("{not json", ColumnKind::Json), "{not json");
        assert_eq!(display_value("plain", ColumnKind::Text), "plain");
    }

    #[test]
    fn formats_elapsed_time() {
        assert_eq!(format_elapsed(Duration::from_millis(42)), "42 ms");
        assert_eq!(format_elapsed(Duration::from_millis(1500)), "1.50 s");
    }

    #[test]
    fn groups_thousands() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1234567), "1,234,567");
        assert_eq!(format_count(-4500), "-4,500");
    }
}
