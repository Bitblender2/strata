use db_core::{ColumnDefinition, ColumnInfo, SchemaChange, TableDetails, TableRef, schema_change_sql};
use gpui::{AnyElement, App, ClipboardItem, Context, Entity, Focusable, FontWeight, SharedString, div, prelude::*, px};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, Checkbox, Modal, TextInput, TextInputEvent, ToastKind};

use super::{Load, Section, TableView, TableViewEvent};

pub(super) enum SchemaForm {
    Column {
        original: Option<ColumnInfo>,
        name: Entity<TextInput>,
        data_type: Entity<TextInput>,
        default: Entity<TextInput>,
        nullable: bool,
    },
    Index {
        name: Entity<TextInput>,
        columns: Entity<TextInput>,
        unique: bool,
    },
    Drop {
        title: SharedString,
        change: SchemaChange,
    },
}

pub(super) struct SchemaFormState {
    pub form: SchemaForm,
    pub error: Option<SharedString>,
    pub applying: bool,
}

struct Column {
    title: &'static str,
    width: Option<f32>,
}

fn cell(content: AnyElement, width: Option<f32>) -> gpui::Div {
    let base = div().px_2().py_1().truncate().child(content);
    match width {
        Some(width) => base.w(px(width)).flex_none(),
        None => base.flex_1().min_w_0(),
    }
}

fn table(columns: &[Column], rows: Vec<Vec<AnyElement>>, empty: &'static str, cx: &App) -> AnyElement {
    let colors = cx.theme().colors;
    if rows.is_empty() {
        return div().text_sm().text_color(colors.text_faint).child(empty).into_any_element();
    }
    let header = div()
        .flex()
        .bg(colors.elevated)
        .border_b_1()
        .border_color(colors.border)
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.text_muted)
        .children(columns.iter().map(|column| cell(column.title.into_any_element(), column.width)));
    let body = rows.into_iter().enumerate().map(|(index, row)| {
        div()
            .flex()
            .items_center()
            .text_sm()
            .text_color(colors.text)
            .when(index % 2 == 1, |line| line.bg(colors.surface))
            .border_b_1()
            .border_color(colors.border_subtle)
            .children(row.into_iter().zip(columns).map(|(content, column)| cell(content, column.width)))
    });
    div()
        .rounded_md()
        .border_1()
        .border_color(colors.border)
        .overflow_hidden()
        .child(header)
        .children(body)
        .into_any_element()
}

fn text(value: impl Into<SharedString>) -> AnyElement {
    value.into().into_any_element()
}

impl TableView {
    fn can_alter(&self) -> bool {
        !self.target.read_only && self.target.kind == db_core::ObjectKind::Table
    }

    fn text_input(&mut self, placeholder: &str, value: &str, cx: &mut Context<Self>) -> Entity<TextInput> {
        let placeholder = placeholder.to_string();
        let value = value.to_string();
        let input = cx.new(move |cx| {
            let mut input = TextInput::new(placeholder, cx);
            if !value.is_empty() {
                input.set_text(value, cx);
            }
            input
        });
        self._subscriptions.push(cx.subscribe(&input, |this, _, event: &TextInputEvent, cx| match event {
            TextInputEvent::Submitted(_) => this.apply_schema_form(cx),
            TextInputEvent::Cancelled => {
                this.schema_form = None;
                cx.notify();
            }
            TextInputEvent::Changed(_) => cx.notify(),
        }));
        input
    }

    fn open_column_form(&mut self, original: Option<ColumnInfo>, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let source = original.clone().unwrap_or(ColumnInfo {
            name: String::new(),
            data_type: String::new(),
            nullable: true,
            default: None,
            is_primary_key: false,
            extra: None,
        });
        let name = self.text_input("column_name", &source.name, cx);
        let data_type = self.text_input("e.g. text, integer, varchar(255)", &source.data_type, cx);
        let default = self.text_input("none (an SQL expression, e.g. 0, 'n/a', now())", source.default.as_deref().unwrap_or_default(), cx);
        let focus = name.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.schema_form = Some(SchemaFormState {
            form: SchemaForm::Column {
                original,
                name,
                data_type,
                default,
                nullable: source.nullable,
            },
            error: None,
            applying: false,
        });
        cx.notify();
    }

    fn open_index_form(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let suggested = format!("{}_idx", self.target.table);
        let name = self.text_input("index_name", &suggested, cx);
        let columns = self.text_input("column_a, column_b", "", cx);
        let focus = columns.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.schema_form = Some(SchemaFormState {
            form: SchemaForm::Index { name, columns, unique: false },
            error: None,
            applying: false,
        });
        cx.notify();
    }

    fn open_drop(&mut self, title: String, change: SchemaChange, cx: &mut Context<Self>) {
        self.schema_form = Some(SchemaFormState {
            form: SchemaForm::Drop {
                title: title.into(),
                change,
            },
            error: None,
            applying: false,
        });
        cx.notify();
    }

    fn schema_statements(&self, cx: &App) -> Result<Vec<String>, String> {
        let Some(state) = &self.schema_form else { return Ok(Vec::new()) };
        let driver = self.target.session.driver();
        let qualifier = if self.target.show_schema { &self.target.schema } else { &self.target.database };
        let table = TableRef {
            qualifier: Some(qualifier),
            table: &self.target.table,
        };
        let read = |input: &Entity<TextInput>| input.read(cx).text().trim().to_string();
        let change = match &state.form {
            SchemaForm::Column {
                original,
                name,
                data_type,
                default,
                nullable,
            } => {
                let definition = ColumnDefinition {
                    name: read(name),
                    data_type: read(data_type),
                    nullable: *nullable,
                    default: Some(read(default)).filter(|value| !value.is_empty()),
                };
                if definition.name.is_empty() {
                    return Err("Enter a column name.".into());
                }
                if definition.data_type.is_empty() {
                    return Err("Enter a data type.".into());
                }
                match original {
                    Some(original) => SchemaChange::AlterColumn {
                        original: original.clone(),
                        updated: definition,
                    },
                    None => SchemaChange::AddColumn { column: definition },
                }
            }
            SchemaForm::Index { name, columns, unique } => {
                let columns: Vec<String> = read(columns)
                    .split(',')
                    .map(|column| column.trim().to_string())
                    .filter(|column| !column.is_empty())
                    .collect();
                if read(name).is_empty() || columns.is_empty() {
                    return Err("Enter an index name and at least one column.".into());
                }
                SchemaChange::AddIndex {
                    name: read(name),
                    columns,
                    unique: *unique,
                }
            }
            SchemaForm::Drop { change, .. } => change.clone(),
        };
        let statements = schema_change_sql(&change, &table, driver);
        if statements.is_empty() {
            return Err("Nothing changed.".into());
        }
        Ok(statements)
    }

    fn apply_schema_form(&mut self, cx: &mut Context<Self>) {
        let statements = match self.schema_statements(cx) {
            Ok(statements) => statements,
            Err(message) => {
                if let Some(state) = self.schema_form.as_mut() {
                    state.error = Some(message.into());
                }
                cx.notify();
                return;
            }
        };
        let Some(state) = self.schema_form.as_mut() else { return };
        if state.applying {
            return;
        }
        state.applying = true;
        state.error = None;
        let session = self.target.session.clone();
        let database = self.target.database.clone();
        let task = db_runtime::spawn(cx, async move { session.run_ddl(database, statements).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.schema_form = None;
                        this.ddl = None;
                        cx.emit(TableViewEvent::Toast(ToastKind::Success, "Table structure updated".into()));
                        this.load_details(cx);
                        if this.pending.is_empty() {
                            this.load_page(cx);
                        }
                    }
                    Err(error) => {
                        if let Some(state) = this.schema_form.as_mut() {
                            state.applying = false;
                            state.error = Some(format!("{error:#}").into());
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

    pub(super) fn load_ddl(&mut self, cx: &mut Context<Self>) {
        self.ddl = Some(Load::Loading);
        let target = self.target.clone();
        let task = db_runtime::spawn(cx, async move {
            target
                .session
                .table_ddl(target.database.clone(), target.schema.clone(), target.table.clone())
                .await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.ddl = Some(match result {
                    Ok(ddl) => Load::Ready(ddl),
                    Err(error) => Load::Failed(format!("{error:#}").into()),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn columns_section(&self, details: &TableDetails, cx: &mut Context<Self>) -> AnyElement {
        let can_alter = self.can_alter();
        let rows = details
            .columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let mut flags = Vec::new();
                if column.is_primary_key {
                    flags.push("PK".to_string());
                }
                if let Some(extra) = &column.extra {
                    flags.push(extra.clone());
                }
                let edit_column = column.clone();
                let drop_name = column.name.clone();
                let actions = div()
                    .flex()
                    .gap_1()
                    .when(can_alter, |actions| {
                        actions
                            .child(
                                Button::new(("column-edit", index), "Edit")
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(cx.listener(move |this, _, window, cx| this.open_column_form(Some(edit_column.clone()), window, cx))),
                            )
                            .child(
                                Button::new(("column-drop", index), "Drop")
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_drop(format!("Drop column “{drop_name}”?"), SchemaChange::DropColumn { name: drop_name.clone() }, cx)
                                    })),
                            )
                    })
                    .into_any_element();
                vec![
                    text((index + 1).to_string()),
                    text(column.name.clone()),
                    text(column.data_type.clone()),
                    text(if column.nullable { "yes" } else { "no" }),
                    text(column.default.clone().unwrap_or_default()),
                    text(flags.join(", ")),
                    actions,
                ]
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when(can_alter, |section| {
                section.child(
                    div().child(
                        Button::new("column-add", "+ Add Column")
                            .on_click(cx.listener(|this, _, window, cx| this.open_column_form(None, window, cx))),
                    ),
                )
            })
            .child(table(
                &[
                    Column { title: "#", width: Some(36.) },
                    Column { title: "Name", width: Some(190.) },
                    Column { title: "Type", width: Some(170.) },
                    Column { title: "Null", width: Some(50.) },
                    Column { title: "Default", width: None },
                    Column { title: "Key / Extra", width: Some(140.) },
                    Column { title: "", width: Some(120.) },
                ],
                rows,
                "No columns",
                cx,
            ))
            .into_any_element()
    }

    fn indexes_section(&self, details: &TableDetails, cx: &mut Context<Self>) -> AnyElement {
        let can_alter = self.can_alter();
        let rows = details
            .indexes
            .iter()
            .enumerate()
            .map(|(position, index)| {
                let kind = if index.is_primary {
                    "primary"
                } else if index.is_unique {
                    "unique"
                } else {
                    "index"
                };
                let name = index.name.clone();
                let action = if can_alter && !index.is_primary {
                    Button::new(("index-drop", position), "Drop")
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_drop(format!("Drop index “{name}”?"), SchemaChange::DropIndex { name: name.clone() }, cx)
                        }))
                        .into_any_element()
                } else {
                    div().into_any_element()
                };
                vec![text(index.name.clone()), text(index.columns.clone()), text(kind), action]
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when(can_alter, |section| {
                section.child(div().child(
                    Button::new("index-add", "+ Add Index").on_click(cx.listener(|this, _, window, cx| this.open_index_form(window, cx))),
                ))
            })
            .child(table(
                &[
                    Column { title: "Name", width: Some(260.) },
                    Column { title: "Columns", width: None },
                    Column { title: "Kind", width: Some(90.) },
                    Column { title: "", width: Some(70.) },
                ],
                rows,
                "This table has no indexes.",
                cx,
            ))
            .into_any_element()
    }

    fn foreign_keys_section(&self, details: &TableDetails, cx: &App) -> AnyElement {
        let rows = details
            .foreign_keys
            .iter()
            .map(|key| {
                vec![
                    text(key.name.clone()),
                    text(key.columns.clone()),
                    text(format!("{} ({})", key.referenced_display(), key.referenced_columns)),
                ]
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(table(
                &[
                    Column { title: "Name", width: Some(260.) },
                    Column { title: "Columns", width: Some(200.) },
                    Column { title: "References", width: None },
                ],
                rows,
                "This table has no foreign keys.",
                cx,
            ))
            .when(!details.foreign_keys.is_empty(), |section| {
                section.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().colors.text_faint)
                        .child("In the Data tab, ⌘-click a foreign-key value (shown as a link) to open the referenced row."),
                )
            })
            .into_any_element()
    }

    fn triggers_section(&self, details: &TableDetails, cx: &App) -> AnyElement {
        let mono = cx.theme().mono_font.clone();
        let rows = details
            .triggers
            .iter()
            .map(|trigger| {
                vec![
                    text(trigger.name.clone()),
                    div().font_family(mono.clone()).text_xs().child(trigger.definition.clone()).into_any_element(),
                ]
            })
            .collect();
        table(
            &[Column { title: "Name", width: Some(220.) }, Column { title: "Definition", width: None }],
            rows,
            "This table has no triggers.",
            cx,
        )
    }

    fn ddl_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        match &self.ddl {
            None | Some(Load::Loading) => div().text_sm().text_color(colors.text_muted).child("Loading DDL…").into_any_element(),
            Some(Load::Failed(message)) => div().text_sm().text_color(colors.danger).child(message.clone()).into_any_element(),
            Some(Load::Ready(ddl)) => {
                let copy = ddl.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div().flex().gap_2().child(Button::new("ddl-copy", "Copy DDL").on_click(cx.listener(move |_, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                            cx.emit(TableViewEvent::Toast(ToastKind::Info, "Copied DDL".into()));
                        }))),
                    )
                    .child(
                        div()
                            .p_3()
                            .rounded_md()
                            .bg(colors.surface)
                            .border_1()
                            .border_color(colors.border_subtle)
                            .font_family(cx.theme().mono_font.clone())
                            .text_xs()
                            .text_color(colors.text)
                            .child(ddl.clone()),
                    )
                    .into_any_element()
            }
        }
    }

    pub(super) fn render_structure(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let details = match &self.details {
            Load::Loading => return div().text_sm().text_color(colors.text_muted).child("Loading structure…").into_any_element(),
            Load::Failed(message) => return div().text_sm().text_color(colors.danger).child(message.clone()).into_any_element(),
            Load::Ready(details) => details.clone(),
        };
        let content = match self.section {
            Section::Columns => self.columns_section(&details, cx),
            Section::Indexes => self.indexes_section(&details, cx),
            Section::ForeignKeys => self.foreign_keys_section(&details, cx),
            Section::Triggers => self.triggers_section(&details, cx),
            Section::Ddl => self.ddl_section(cx),
            Section::Data => div().into_any_element(),
        };
        div()
            .id("table-structure")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(content)
            .into_any_element()
    }

    pub(super) fn render_schema_form(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let state = self.schema_form.as_ref()?;
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        let label = |text: &'static str| div().w(px(90.)).flex_none().text_sm().text_color(colors.text_muted).child(text);
        let row = |name: &'static str, field: AnyElement| div().flex().items_center().gap_3().child(label(name)).child(div().flex_1().child(field));
        let (title, body): (SharedString, Vec<AnyElement>) = match &state.form {
            SchemaForm::Column {
                original,
                name,
                data_type,
                default,
                nullable,
            } => (
                match original {
                    Some(column) => format!("Edit column “{}”", column.name).into(),
                    None => "Add column".into(),
                },
                vec![
                    row("Name", name.clone().into_any_element()).into_any_element(),
                    row("Type", data_type.clone().into_any_element()).into_any_element(),
                    row("Default", default.clone().into_any_element()).into_any_element(),
                    row(
                        "Nullable",
                        Checkbox::new("form-nullable", "Allow NULL", *nullable)
                            .on_toggle(cx.listener(|this, _, _, cx| {
                                if let Some(SchemaFormState { form: SchemaForm::Column { nullable, .. }, .. }) = this.schema_form.as_mut() {
                                    *nullable = !*nullable;
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                    )
                    .into_any_element(),
                ],
            ),
            SchemaForm::Index { name, columns, unique } => (
                "Add index".into(),
                vec![
                    row("Name", name.clone().into_any_element()).into_any_element(),
                    row("Columns", columns.clone().into_any_element()).into_any_element(),
                    row(
                        "Unique",
                        Checkbox::new("form-unique", "Unique index", *unique)
                            .on_toggle(cx.listener(|this, _, _, cx| {
                                if let Some(SchemaFormState { form: SchemaForm::Index { unique, .. }, .. }) = this.schema_form.as_mut() {
                                    *unique = !*unique;
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                    )
                    .into_any_element(),
                ],
            ),
            SchemaForm::Drop { title, .. } => (title.clone(), vec!["This can't be undone.".into_any_element()]),
        };
        let preview = match self.schema_statements(cx) {
            Ok(statements) => div()
                .p_2()
                .rounded_md()
                .bg(colors.surface)
                .border_1()
                .border_color(colors.border_subtle)
                .font_family(mono)
                .text_xs()
                .text_color(colors.text)
                .child(statements.iter().map(|statement| format!("{statement};")).collect::<Vec<_>>().join("\n")),
            Err(message) => div().text_xs().text_color(colors.text_faint).child(message),
        };
        let mut modal = Modal::new(title).width(560.);
        for element in body {
            modal = modal.child(element);
        }
        let destructive = matches!(state.form, SchemaForm::Drop { .. });
        Some(
            modal
                .child(div().text_xs().text_color(colors.text_faint).child("SQL that will run:"))
                .child(preview)
                .when_some(state.error.clone(), |modal, error| modal.child(div().text_sm().text_color(colors.danger).child(error)))
                .footer_item(Button::new("schema-cancel", "Cancel").on_click(cx.listener(|this, _, _, cx| {
                    this.schema_form = None;
                    cx.notify();
                })))
                .footer_item(
                    Button::new("schema-apply", if state.applying { "Running…" } else if destructive { "Drop" } else { "Apply" })
                        .variant(ButtonVariant::Primary)
                        .disabled(state.applying)
                        .on_click(cx.listener(|this, _, _, cx| this.apply_schema_form(cx))),
                )
                .on_dismiss(cx.listener(|this, _, _, cx| {
                    if this.schema_form.as_ref().is_some_and(|state| !state.applying) {
                        this.schema_form = None;
                        cx.notify();
                    }
                })),
        )
    }
}
