use std::collections::{BTreeMap, BTreeSet, HashSet};

use db_core::{CellValue, Filter, FilterOperator, Mutation, RowChange, TableRef, build_mutation};
use gpui::{Context, SharedString, div, prelude::*, px};
use grid::GridMarkers;
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, Modal, ToastKind};

use super::{Load, TableView, TableViewEvent};

#[derive(Default)]
pub(super) struct PendingChanges {
    pub edits: BTreeMap<usize, BTreeMap<usize, Option<String>>>,
    pub deleted: BTreeSet<usize>,
    pub inserted: Vec<Vec<CellValue>>,
}

impl PendingChanges {
    pub fn count(&self) -> usize {
        self.edits.len() + self.deleted.len() + self.inserted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }
}

pub(super) struct Review {
    pub mutations: Vec<Mutation>,
    pub error: Option<SharedString>,
    pub applying: bool,
}

impl TableView {
    pub(super) fn primary_key_indexes(&self) -> Vec<usize> {
        let Load::Ready(details) = &self.details else { return Vec::new() };
        self.column_names
            .iter()
            .enumerate()
            .filter(|(_, name)| details.columns.iter().any(|column| &column.name == *name && column.is_primary_key))
            .map(|(index, _)| index)
            .collect()
    }

    pub(super) fn editing_blocker(&self) -> Option<&'static str> {
        if self.target.read_only {
            return Some("Read-only connection");
        }
        if self.target.kind != db_core::ObjectKind::Table {
            return Some("Views can't be edited");
        }
        match &self.details {
            Load::Ready(_) if self.primary_key_indexes().is_empty() => Some("No primary key: editing is off"),
            Load::Ready(_) => None,
            _ => Some("Loading structure…"),
        }
    }

    pub(super) fn sync_editing(&mut self, cx: &mut Context<Self>) {
        let editable = self.editing_blocker().is_none();
        let links: HashSet<usize> = match &self.details {
            Load::Ready(details) => self
                .column_names
                .iter()
                .enumerate()
                .filter(|(_, name)| details.foreign_keys.iter().any(|key| key.column_list().contains(name)))
                .map(|(index, _)| index)
                .collect(),
            _ => HashSet::new(),
        };
        self.grid.update(cx, |grid, cx| {
            grid.set_editable(editable, Some(db_core::MAX_CELL_CHARS as usize), cx);
            grid.set_link_columns(links, cx);
        });
    }

    pub(super) fn display_rows(&self) -> (Vec<Vec<Option<String>>>, GridMarkers) {
        let mut markers = GridMarkers::default();
        let mut rows = self.page_rows.clone();
        for (row, edits) in &self.pending.edits {
            for (column, value) in edits {
                if let Some(cell) = rows.get_mut(*row).and_then(|cells| cells.get_mut(*column)) {
                    *cell = value.clone();
                    markers.edited.insert((*row, *column));
                }
            }
        }
        markers.deleted.extend(self.pending.deleted.iter().copied());
        for (offset, values) in self.pending.inserted.iter().enumerate() {
            let row = self.page_rows.len() + offset;
            markers.inserted.insert(row);
            rows.push(
                values
                    .iter()
                    .enumerate()
                    .map(|(column, value)| match value {
                        CellValue::Text(text) => Some(text.clone()),
                        CellValue::Null => None,
                        CellValue::Default => {
                            markers.defaults.insert((row, column));
                            None
                        }
                    })
                    .collect(),
            );
        }
        (rows, markers)
    }

    pub(super) fn refresh_grid(&mut self, cx: &mut Context<Self>) {
        let (rows, markers) = self.display_rows();
        self.grid.update(cx, |grid, cx| {
            grid.replace_rows(rows, cx);
            grid.set_markers(markers, cx);
        });
        cx.notify();
    }

    pub(super) fn edit_cell(&mut self, row: usize, column: usize, value: Option<String>, cx: &mut Context<Self>) {
        if row < self.page_rows.len() {
            let original = self.page_rows[row].get(column).cloned().flatten();
            let edits = self.pending.edits.entry(row).or_default();
            if original == value {
                edits.remove(&column);
            } else {
                edits.insert(column, value);
            }
            if edits.is_empty() {
                self.pending.edits.remove(&row);
            }
        } else if let Some(values) = self.pending.inserted.get_mut(row - self.page_rows.len())
            && let Some(cell) = values.get_mut(column)
        {
            *cell = value.map(CellValue::Text).unwrap_or(CellValue::Null);
        }
        self.refresh_grid(cx);
    }

    pub(super) fn set_default(&mut self, row: usize, column: usize, cx: &mut Context<Self>) {
        if let Some(cell) = row
            .checked_sub(self.page_rows.len())
            .and_then(|index| self.pending.inserted.get_mut(index))
            .and_then(|values| values.get_mut(column))
        {
            *cell = CellValue::Default;
            self.refresh_grid(cx);
        }
    }

    fn defaults_for_new_row(&self) -> Vec<bool> {
        let Load::Ready(details) = &self.details else { return vec![true; self.column_names.len()] };
        self.column_names
            .iter()
            .map(|name| {
                details.columns.iter().find(|column| &column.name == name).is_some_and(|column| {
                    column.is_primary_key && (column.default.is_some() || column.extra.is_some())
                        || column.default.as_deref().is_some_and(|default| default.contains("nextval("))
                        || column.extra.as_deref().is_some_and(|extra| extra.contains("auto_increment") || extra.contains("identity"))
                })
            })
            .collect()
    }

    pub(super) fn add_row(&mut self, cx: &mut Context<Self>) {
        self.pending.inserted.push(vec![CellValue::Default; self.column_names.len()]);
        self.refresh_grid(cx);
    }

    pub(super) fn duplicate_rows(&mut self, rows: Vec<usize>, cx: &mut Context<Self>) {
        let (display, markers) = self.display_rows();
        let generated = self.defaults_for_new_row();
        for row in rows {
            let Some(cells) = display.get(row) else { continue };
            let values = cells
                .iter()
                .enumerate()
                .map(|(column, cell)| {
                    if generated.get(column).copied().unwrap_or(false) || markers.defaults.contains(&(row, column)) {
                        CellValue::Default
                    } else {
                        cell.clone().map(CellValue::Text).unwrap_or(CellValue::Null)
                    }
                })
                .collect();
            self.pending.inserted.push(values);
        }
        self.refresh_grid(cx);
    }

    pub(super) fn delete_rows(&mut self, rows: Vec<usize>, cx: &mut Context<Self>) {
        let page_len = self.page_rows.len();
        let mut inserted: Vec<usize> = rows.iter().filter_map(|row| row.checked_sub(page_len)).collect();
        inserted.sort_unstable_by(|a, b| b.cmp(a));
        for index in inserted {
            if index < self.pending.inserted.len() {
                self.pending.inserted.remove(index);
            }
        }
        for row in rows.into_iter().filter(|row| *row < page_len) {
            if !self.pending.deleted.remove(&row) {
                self.pending.deleted.insert(row);
                self.pending.edits.remove(&row);
            }
        }
        self.refresh_grid(cx);
    }

    pub(super) fn discard_changes(&mut self, cx: &mut Context<Self>) {
        self.pending = PendingChanges::default();
        self.review = None;
        self.refresh_grid(cx);
    }

    fn build_mutations(&self) -> Vec<Mutation> {
        let Load::Ready(details) = &self.details else { return Vec::new() };
        let driver = self.target.session.driver();
        let dialect = db_core::dialect(driver);
        let qualifier = if self.target.show_schema { &self.target.schema } else { &self.target.database };
        let table = TableRef {
            qualifier: Some(qualifier),
            table: &self.target.table,
        };
        let keys = self.primary_key_indexes();
        let key_for = |row: usize| -> Vec<(String, Option<String>)> {
            keys.iter()
                .map(|index| (self.column_names[*index].clone(), self.page_rows[row].get(*index).cloned().flatten()))
                .collect()
        };
        let mut changes = Vec::new();
        for row in &self.pending.deleted {
            changes.push(RowChange::Delete { key: key_for(*row) });
        }
        for (row, edits) in self.pending.edits.iter().filter(|(row, _)| !self.pending.deleted.contains(row)) {
            changes.push(RowChange::Update {
                key: key_for(*row),
                values: edits
                    .iter()
                    .map(|(column, value)| (self.column_names[*column].clone(), value.clone()))
                    .collect(),
            });
        }
        for values in &self.pending.inserted {
            changes.push(RowChange::Insert {
                values: self.column_names.iter().cloned().zip(values.iter().cloned()).collect(),
            });
        }
        changes
            .iter()
            .map(|change| build_mutation(change, &table, &details.columns, dialect))
            .collect()
    }

    pub(super) fn open_review(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_empty() {
            return;
        }
        self.review = Some(Review {
            mutations: self.build_mutations(),
            error: None,
            applying: false,
        });
        cx.notify();
    }

    fn apply_changes(&mut self, cx: &mut Context<Self>) {
        let Some(review) = self.review.as_mut() else { return };
        if review.applying {
            return;
        }
        review.applying = true;
        review.error = None;
        let mutations = review.mutations.clone();
        let count = mutations.len();
        let session = self.target.session.clone();
        let database = self.target.database.clone();
        let task = db_runtime::spawn(cx, async move { session.apply_mutations(database, mutations).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.review = None;
                        this.pending = PendingChanges::default();
                        let noun = if count == 1 { "change" } else { "changes" };
                        cx.emit(TableViewEvent::Toast(ToastKind::Success, format!("Applied {count} {noun}").into()));
                        this.load_page(cx);
                    }
                    Err(error) => {
                        if let Some(review) = this.review.as_mut() {
                            review.applying = false;
                            review.error = Some(format!("Nothing was changed: {error:#}").into());
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_review(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let review = self.review.as_ref()?;
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        let count = review.mutations.len();
        let statements = review.mutations.iter().map(|mutation| mutation.preview.clone()).collect::<Vec<_>>().join("\n");
        Some(
            Modal::new(format!("Apply {count} change{}?", if count == 1 { "" } else { "s" }))
                .width(680.)
                .child("These statements run in one transaction. If any of them fails, none are applied.")
                .child(
                    div()
                        .id("review-sql")
                        .max_h(px(320.))
                        .overflow_y_scroll()
                        .p_2()
                        .rounded_md()
                        .bg(colors.surface)
                        .border_1()
                        .border_color(colors.border_subtle)
                        .font_family(mono)
                        .text_xs()
                        .text_color(colors.text)
                        .child(statements),
                )
                .when_some(review.error.clone(), |modal, error| modal.child(div().text_sm().text_color(colors.danger).child(error)))
                .footer_item(
                    Button::new("review-cancel", "Keep editing").on_click(cx.listener(|this, _, _, cx| {
                        this.review = None;
                        cx.notify();
                    })),
                )
                .footer_item(
                    Button::new("review-apply", if review.applying { "Applying…" } else { "Apply" })
                        .variant(ButtonVariant::Primary)
                        .disabled(review.applying)
                        .on_click(cx.listener(|this, _, _, cx| this.apply_changes(cx))),
                )
                .on_dismiss(cx.listener(|this, _, _, cx| {
                    if this.review.as_ref().is_some_and(|review| !review.applying) {
                        this.review = None;
                        cx.notify();
                    }
                })),
        )
    }

    pub(super) fn follow_reference(&mut self, row: usize, column: usize, cx: &mut Context<Self>) {
        let Load::Ready(details) = &self.details else { return };
        let Some(name) = self.column_names.get(column) else { return };
        let Some(key) = details.foreign_keys.iter().find(|key| key.column_list().contains(name)) else { return };
        let (display, _) = self.display_rows();
        let Some(cells) = display.get(row) else { return };
        let mut filters = Vec::new();
        for (local, remote) in key.column_list().iter().zip(key.referenced_column_list()) {
            let index = self.column_names.iter().position(|candidate| candidate == local);
            match index.and_then(|index| cells.get(index).cloned().flatten()) {
                Some(value) => filters.push(Filter {
                    column: remote,
                    operator: FilterOperator::Equals,
                    value,
                }),
                None => {
                    cx.emit(TableViewEvent::Toast(ToastKind::Info, format!("{local} is NULL, so there is no referenced row").into()));
                    return;
                }
            }
        }
        let referenced_schema = key.referenced_schema.clone().unwrap_or_else(|| self.target.schema.clone());
        let database = if self.target.show_schema { self.target.database.clone() } else { referenced_schema.clone() };
        cx.emit(TableViewEvent::OpenReferenced {
            database,
            schema: referenced_schema,
            table: key.referenced_table.clone(),
            filters,
        });
    }
}
