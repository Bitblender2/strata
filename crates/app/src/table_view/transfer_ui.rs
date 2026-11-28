use std::path::PathBuf;

use db_core::{CellValue, PageRequest, RowChange, TableRef, build_mutation};
use gpui::{Context, PathPromptOptions, SharedString, div, prelude::*, px};
use theme::ActiveTheme;
use transfer::{ImportedTable, InsertTarget, Selection, format_for_path, match_columns, parse_csv, parse_json};
use ui::{Button, ButtonVariant, Checkbox, Modal, ToastKind};

use super::{Load, TableView, TableViewEvent};

const EXPORT_PAGE: u32 = 5000;
const MAX_IMPORT_ROWS: usize = 200_000;

pub(super) struct ImportPlan {
    pub path: PathBuf,
    pub table: ImportedTable,
    pub raw: String,
    pub empty_is_null: bool,
    pub error: Option<SharedString>,
    pub importing: bool,
}

pub(super) enum TransferDialog {
    Export,
    Import(ImportPlan),
}

impl TableView {
    fn qualifier(&self) -> String {
        if self.target.show_schema { self.target.schema.clone() } else { self.target.database.clone() }
    }

    fn quote(&self) -> transfer::IdentifierQuote {
        match self.target.session.driver() {
            db_core::DriverKind::MySql => transfer::IdentifierQuote::Backtick,
            _ => transfer::IdentifierQuote::Double,
        }
    }

    pub(super) fn open_export(&mut self, cx: &mut Context<Self>) {
        self.transfer_dialog = Some(TransferDialog::Export);
        cx.notify();
    }

    fn export(&mut self, entire_table: bool, cx: &mut Context<Self>) {
        self.transfer_dialog = None;
        let directory = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir);
        let receiver = cx.prompt_for_new_path(&directory, Some(&format!("{}.csv", self.target.table)));
        let target = self.target.clone();
        let loaded_columns = self.column_names.clone();
        let (loaded_rows, _) = self.display_rows();
        let filters = self.filters.clone();
        let search = self.search.clone();
        let sort = self.sort.clone();
        let qualifier = self.qualifier();
        let quote = self.quote();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else { return };
            let format = format_for_path(&path);
            let task = this.update(cx, |_, cx| {
                db_runtime::spawn(cx, async move {
                    let (columns, rows) = if entire_table {
                        let mut columns: Vec<String>;
                        let mut rows = Vec::new();
                        let mut offset = 0;
                        loop {
                            let request = PageRequest {
                                limit: EXPORT_PAGE,
                                offset,
                                sort: sort.clone(),
                                filters: filters.clone(),
                                search: search.clone(),
                            };
                            let page = target
                                .session
                                .fetch_rows(target.database.clone(), target.schema.clone(), target.table.clone(), request)
                                .await?;
                            columns = page.columns;
                            rows.extend(page.rows);
                            if !page.has_more {
                                break;
                            }
                            offset += u64::from(EXPORT_PAGE);
                        }
                        (columns, rows)
                    } else {
                        (loaded_columns, loaded_rows)
                    };
                    let insert_target = InsertTarget {
                        qualifier: Some(&qualifier),
                        table: &target.table,
                        quote,
                    };
                    let text = transfer::format(&Selection { columns: &columns, rows: &rows }, format, &insert_target);
                    std::fs::write(&path, text)?;
                    Ok((rows.len(), path))
                })
            });
            let Ok(task) = task else { return };
            let result = task.await;
            this.update(cx, |_, cx| match result {
                Ok((count, path)) => cx.emit(TableViewEvent::Toast(
                    ToastKind::Success,
                    format!("Exported {count} rows to {}", path.file_name().and_then(|name| name.to_str()).unwrap_or("file")).into(),
                )),
                Err(error) => cx.emit(TableViewEvent::Toast(ToastKind::Error, format!("Export failed: {error:#}").into())),
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn start_import(&mut self, cx: &mut Context<Self>) {
        if !self.guard_pending(cx) {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let read = std::fs::read_to_string(&path);
            this.update(cx, |this, cx| match read {
                Ok(raw) => this.prepare_import(path, raw, true, cx),
                Err(error) => cx.emit(TableViewEvent::Toast(ToastKind::Error, format!("Could not read the file: {error}").into())),
            })
            .ok();
        })
        .detach();
    }

    fn prepare_import(&mut self, path: PathBuf, raw: String, empty_is_null: bool, cx: &mut Context<Self>) {
        let is_json = path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
        let parsed = if is_json { parse_json(&raw) } else { parse_csv(&raw, empty_is_null) };
        match parsed {
            Ok(table) if table.rows.len() > MAX_IMPORT_ROWS => cx.emit(TableViewEvent::Toast(
                ToastKind::Error,
                format!("The file has {} rows; Strata imports up to {MAX_IMPORT_ROWS} at a time.", table.rows.len()).into(),
            )),
            Ok(table) => {
                self.transfer_dialog = Some(TransferDialog::Import(ImportPlan {
                    path,
                    table,
                    raw,
                    empty_is_null,
                    error: None,
                    importing: false,
                }));
            }
            Err(message) => cx.emit(TableViewEvent::Toast(ToastKind::Error, format!("Could not import: {message}").into())),
        }
        cx.notify();
    }

    fn table_columns(&self) -> Vec<String> {
        match &self.details {
            Load::Ready(details) => details.columns.iter().map(|column| column.name.clone()).collect(),
            _ => self.column_names.clone(),
        }
    }

    fn run_import(&mut self, cx: &mut Context<Self>) {
        let Load::Ready(details) = &self.details else { return };
        let Some(TransferDialog::Import(plan)) = self.transfer_dialog.as_mut() else { return };
        if plan.importing {
            return;
        }
        let columns: Vec<String> = details.columns.iter().map(|column| column.name.clone()).collect();
        let mapping = match_columns(&plan.table.headers, &columns);
        if mapping.iter().all(Option::is_none) {
            plan.error = Some("None of the file's columns match this table's columns.".into());
            cx.notify();
            return;
        }
        let qualifier = if self.target.show_schema { self.target.schema.clone() } else { self.target.database.clone() };
        let table = TableRef {
            qualifier: Some(&qualifier),
            table: &self.target.table,
        };
        let dialect = db_core::dialect(self.target.session.driver());
        let mutations: Vec<_> = plan
            .table
            .rows
            .iter()
            .map(|row| {
                let values = columns
                    .iter()
                    .zip(&mapping)
                    .map(|(column, source)| {
                        let value = match source {
                            Some(index) => match row.get(*index).cloned().flatten() {
                                Some(text) => CellValue::Text(text),
                                None => CellValue::Null,
                            },
                            None => CellValue::Default,
                        };
                        (column.clone(), value)
                    })
                    .collect();
                build_mutation(&RowChange::Insert { values }, &table, &details.columns, dialect)
            })
            .collect();
        plan.importing = true;
        plan.error = None;
        let count = mutations.len();
        let session = self.target.session.clone();
        let database = self.target.database.clone();
        let task = db_runtime::spawn(cx, async move { session.apply_mutations(database, mutations).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.transfer_dialog = None;
                        cx.emit(TableViewEvent::Toast(ToastKind::Success, format!("Imported {count} rows").into()));
                        this.exact_count = None;
                        this.load_page(cx);
                    }
                    Err(error) => {
                        if let Some(TransferDialog::Import(plan)) = this.transfer_dialog.as_mut() {
                            plan.importing = false;
                            plan.error = Some(format!("Nothing was imported: {error:#}").into());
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

    pub(super) fn render_transfer_dialog(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let dialog = self.transfer_dialog.as_ref()?;
        let colors = cx.theme().colors;
        let modal = match dialog {
            TransferDialog::Export => Modal::new(format!("Export {}", self.target.table))
                .child("Pick what to export, then choose a file. The format follows the file extension: .csv, .json, .sql (INSERT statements) or .tsv.")
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            Button::new("export-loaded", format!("Export the {} loaded rows…", self.page_rows.len()))
                                .full_width()
                                .on_click(cx.listener(|this, _, _, cx| this.export(false, cx))),
                        )
                        .child(
                            Button::new("export-all", "Export the entire table (with current filters and search)…")
                                .variant(ButtonVariant::Primary)
                                .full_width()
                                .on_click(cx.listener(|this, _, _, cx| this.export(true, cx))),
                        ),
                )
                .footer_item(Button::new("export-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| {
                    this.transfer_dialog = None;
                    cx.notify();
                }))),
            TransferDialog::Import(plan) => {
                let columns = self.table_columns();
                let mapping = match_columns(&plan.table.headers, &columns);
                let matched: Vec<String> = columns.iter().zip(&mapping).filter(|(_, source)| source.is_some()).map(|(column, _)| column.clone()).collect();
                let defaulted: Vec<String> = columns.iter().zip(&mapping).filter(|(_, source)| source.is_none()).map(|(column, _)| column.clone()).collect();
                let ignored: Vec<String> = plan
                    .table
                    .headers
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| !mapping.contains(&Some(*index)))
                    .map(|(_, header)| header.clone())
                    .collect();
                let preview = plan
                    .table
                    .rows
                    .iter()
                    .take(5)
                    .map(|row| row.iter().map(|cell| cell.clone().unwrap_or_else(|| "NULL".into())).collect::<Vec<_>>().join(" | "))
                    .collect::<Vec<_>>()
                    .join("\n");
                let is_csv = !plan.path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
                Modal::new(format!(
                    "Import {} rows into {}?",
                    plan.table.rows.len(),
                    self.target.table
                ))
                .width(640.)
                .child(format!("From {}", plan.path.display()))
                .child(div().text_color(colors.success).child(format!("Columns filled from the file: {}", if matched.is_empty() { "none".into() } else { matched.join(", ") })))
                .when(!defaulted.is_empty(), |modal| modal.child(format!("Columns left to their default: {}", defaulted.join(", "))))
                .when(!ignored.is_empty(), |modal| modal.child(div().text_color(colors.warning).child(format!("File columns with no match (ignored): {}", ignored.join(", ")))))
                .child(
                    div()
                        .id("import-preview")
                        .max_h(px(160.))
                        .overflow_y_scroll()
                        .p_2()
                        .rounded_md()
                        .bg(colors.surface)
                        .font_family(cx.theme().mono_font.clone())
                        .text_xs()
                        .child(format!("{}\n{preview}", plan.table.headers.join(" | "))),
                )
                .when(is_csv, |modal| {
                    modal.child(Checkbox::new("import-empty-null", "Treat empty fields as NULL", plan.empty_is_null).on_toggle(cx.listener(|this, _, _, cx| {
                        if let Some(TransferDialog::Import(plan)) = this.transfer_dialog.take() {
                            this.prepare_import(plan.path, plan.raw, !plan.empty_is_null, cx);
                        }
                    })))
                })
                .child("All rows are inserted in one transaction: if any row fails, nothing is imported.")
                .when_some(plan.error.clone(), |modal, error| modal.child(div().text_color(colors.danger).child(error)))
                .footer_item(Button::new("import-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| {
                    this.transfer_dialog = None;
                    cx.notify();
                })))
                .footer_item(
                    Button::new("import-run", if plan.importing { "Importing…" } else { "Import" })
                        .variant(ButtonVariant::Primary)
                        .disabled(plan.importing)
                        .on_click(cx.listener(|this, _, _, cx| this.run_import(cx))),
                )
            }
        };
        Some(modal.on_dismiss(cx.listener(|this, _, _, cx| {
            let busy = matches!(&this.transfer_dialog, Some(TransferDialog::Import(plan)) if plan.importing);
            if !busy {
                this.transfer_dialog = None;
                cx.notify();
            }
        })))
    }
}
