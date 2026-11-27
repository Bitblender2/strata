mod layout;

use std::collections::HashMap;
use std::sync::Arc;

use db_core::DatabaseSession;
use gpui::{
    Context, EventEmitter, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Point,
    SharedString, Window, canvas, div, point, prelude::*, px,
};
use theme::ActiveTheme;
use ui::{Button, ToastKind};

use layout::{CARD_WIDTH, DiagramColumn, DiagramEdge, DiagramTable, HEADER_HEIGHT, MAX_VISIBLE_COLUMNS, ROW_HEIGHT};

const MAX_TABLES: usize = 150;

pub enum DiagramEvent {
    Toast(ToastKind, SharedString),
}

enum Status {
    Loading,
    Ready,
    Failed(SharedString),
}

struct Drag {
    table: usize,
    grab: Point<Pixels>,
    origin: (f32, f32),
}

pub struct DiagramView {
    session: Arc<dyn DatabaseSession>,
    database: String,
    schema: String,
    title: SharedString,
    tables: Vec<DiagramTable>,
    edges: Vec<DiagramEdge>,
    status: Status,
    truncated: bool,
    drag: Option<Drag>,
}

impl EventEmitter<DiagramEvent> for DiagramView {}

impl DiagramView {
    pub fn new(session: Arc<dyn DatabaseSession>, database: String, schema: String, cx: &mut Context<Self>) -> Self {
        let title = format!("ER · {schema}").into();
        let mut view = Self {
            session,
            database,
            schema,
            title,
            tables: Vec::new(),
            edges: Vec::new(),
            status: Status::Loading,
            truncated: false,
            drag: None,
        };
        view.load(cx);
        view
    }

    pub fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.status = Status::Loading;
        let session = self.session.clone();
        let database = self.database.clone();
        let schema = self.schema.clone();
        let task = db_runtime::spawn(cx, async move {
            let objects = session.list_objects(database.clone(), schema.clone()).await?;
            let names: Vec<String> = objects
                .into_iter()
                .filter(|object| object.kind == db_core::ObjectKind::Table)
                .map(|object| object.name)
                .collect();
            let truncated = names.len() > MAX_TABLES;
            let mut details = Vec::new();
            for name in names.into_iter().take(MAX_TABLES) {
                let table = session.table_details(database.clone(), schema.clone(), name.clone()).await?;
                details.push((name, table));
            }
            Ok((details, truncated))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok((details, truncated)) => {
                        this.truncated = truncated;
                        this.build(details);
                        this.status = Status::Ready;
                    }
                    Err(error) => this.status = Status::Failed(format!("{error:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn build(&mut self, details: Vec<(String, db_core::TableDetails)>) {
        let index_of: HashMap<String, usize> = details.iter().enumerate().map(|(index, (name, _))| (name.clone(), index)).collect();
        let mut tables = Vec::new();
        let mut edges = Vec::new();
        for (index, (name, table)) in details.iter().enumerate() {
            let foreign_columns: Vec<String> = table.foreign_keys.iter().flat_map(|key| key.column_list()).collect();
            tables.push(DiagramTable {
                name: name.clone(),
                columns: table
                    .columns
                    .iter()
                    .map(|column| DiagramColumn {
                        name: column.name.clone(),
                        data_type: column.data_type.clone(),
                        primary: column.is_primary_key,
                        foreign: foreign_columns.contains(&column.name),
                    })
                    .collect(),
                x: 0.,
                y: 0.,
            });
            for key in &table.foreign_keys {
                let same_schema = key.referenced_schema.as_deref().is_none_or(|schema| schema == self.schema);
                let Some(target) = index_of.get(&key.referenced_table).filter(|_| same_schema) else { continue };
                let from_column = key.column_list().first().cloned().unwrap_or_default();
                let to_column = key.referenced_column_list().first().cloned().unwrap_or_default();
                edges.push(DiagramEdge {
                    from_table: index,
                    from_column,
                    to_table: *target,
                    to_column,
                });
            }
        }
        layout::arrange(&mut tables, &edges);
        self.tables = tables;
        self.edges = edges;
    }

    fn rearrange(&mut self, cx: &mut Context<Self>) {
        layout::arrange(&mut self.tables, &self.edges);
        cx.notify();
    }

    fn export_svg(&mut self, cx: &mut Context<Self>) {
        let svg = layout::to_svg(&self.tables, &self.edges);
        let directory = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir);
        let suggested = format!("{}-{}.svg", self.database, self.schema);
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = receiver.await {
                let result = std::fs::write(&path, svg);
                this.update(cx, |_, cx| match result {
                    Ok(()) => cx.emit(DiagramEvent::Toast(ToastKind::Success, format!("Saved {}", path.display()).into())),
                    Err(error) => cx.emit(DiagramEvent::Toast(ToastKind::Error, format!("Could not save: {error}").into())),
                })
                .ok();
            }
        })
        .detach();
    }

    fn start_drag(&mut self, table: usize, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(card) = self.tables.get(table) else { return };
        self.drag = Some(Drag {
            table,
            grab: event.position,
            origin: (card.x, card.y),
        });
        cx.stop_propagation();
    }

    fn drag_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else { return };
        if !event.dragging() {
            self.drag = None;
            return;
        }
        let dx = f32::from(event.position.x - drag.grab.x);
        let dy = f32::from(event.position.y - drag.grab.y);
        if let Some(table) = self.tables.get_mut(drag.table) {
            table.x = (drag.origin.0 + dx).max(0.);
            table.y = (drag.origin.1 + dy).max(0.);
        }
        cx.notify();
    }

    fn render_card(&self, index: usize, table: &DiagramTable, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        let hidden = table.columns.len().saturating_sub(MAX_VISIBLE_COLUMNS);
        div()
            .absolute()
            .left(px(table.x))
            .top(px(table.y))
            .w(px(CARD_WIDTH))
            .h(px(table.height()))
            .rounded_md()
            .border_1()
            .border_color(colors.border)
            .bg(colors.panel)
            .shadow_md()
            .overflow_hidden()
            .child(
                div()
                    .id(("diagram-card", index))
                    .h(px(HEADER_HEIGHT))
                    .flex()
                    .items_center()
                    .px_2()
                    .bg(colors.accent)
                    .text_color(colors.on_accent)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_grab()
                    .child(div().truncate().child(table.name.clone()))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, cx| this.start_drag(index, event, cx))),
            )
            .children(table.columns.iter().take(MAX_VISIBLE_COLUMNS).map(|column| {
                let marker = if column.primary {
                    "⚷"
                } else if column.foreign {
                    "↗"
                } else {
                    ""
                };
                div()
                    .h(px(ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .font_family(mono.clone())
                    .text_xs()
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .min_w_0()
                            .child(div().w(px(12.)).flex_none().text_color(if column.primary { colors.warning } else { colors.accent }).child(marker))
                            .child(div().truncate().text_color(colors.text).child(column.name.clone())),
                    )
                    .child(div().flex_none().max_w(px(90.)).truncate().text_color(colors.text_faint).child(column.data_type.clone()))
            }))
            .when(hidden > 0, |card| {
                card.child(div().h(px(ROW_HEIGHT)).px_2().text_xs().text_color(colors.text_faint).child(format!("+{hidden} more")))
            })
    }
}

impl Render for DiagramView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let (width, height) = layout::canvas_size(&self.tables);
        let segments: Vec<((f32, f32), (f32, f32))> = self
            .edges
            .iter()
            .filter_map(|edge| layout::edge_points(&self.tables, edge))
            .collect();
        let line_color = colors.accent.opacity(0.75);
        let status = match &self.status {
            Status::Loading => Some(("Loading tables and foreign keys…".to_string(), colors.text_muted)),
            Status::Failed(message) => Some((message.to_string(), colors.danger)),
            Status::Ready if self.tables.is_empty() => Some(("No tables in this schema.".to_string(), colors.text_faint)),
            Status::Ready => None,
        };
        let cards: Vec<_> = self.tables.iter().enumerate().map(|(index, table)| self.render_card(index, table, cx)).collect();
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(self.title.clone()))
                            .child(div().text_xs().text_color(colors.text_faint).child(format!(
                                "{} tables · {} relationships{}",
                                self.tables.len(),
                                self.edges.len(),
                                if self.truncated { format!(" · first {MAX_TABLES} tables") } else { String::new() }
                            )))
                            .child(div().text_xs().text_color(colors.text_faint).child("Drag a table's header to move it.")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(Button::new("diagram-arrange", "Re-arrange").on_click(cx.listener(|this, _, _, cx| this.rearrange(cx))))
                            .child(Button::new("diagram-reload", "Reload").on_click(cx.listener(|this, _, _, cx| this.load(cx))))
                            .child(Button::new("diagram-export", "Export SVG").on_click(cx.listener(|this, _, _, cx| this.export_svg(cx)))),
                    ),
            )
            .children(status.map(|(text, color)| div().p_4().text_sm().text_color(color).child(text)))
            .child(
                div()
                    .id("diagram-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_scroll()
                    .bg(colors.background)
                    .on_mouse_move(cx.listener(Self::drag_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
                    .child(
                        div()
                            .relative()
                            .w(px(width))
                            .h(px(height))
                            .child(
                                canvas(
                                    move |_, _, _| segments,
                                    move |bounds, segments, window, _| {
                                        for ((x1, y1), (x2, y2)) in segments {
                                            let start = point(bounds.origin.x + px(x1), bounds.origin.y + px(y1));
                                            let end = point(bounds.origin.x + px(x2), bounds.origin.y + px(y2));
                                            let bend = ((x2 - x1).abs() / 2.).max(40.);
                                            let (c1, c2) = if x1 <= x2 { (x1 + bend, x2 - bend) } else { (x1 - bend, x2 + bend) };
                                            let mut builder = PathBuilder::stroke(px(1.5));
                                            builder.move_to(start);
                                            builder.cubic_bezier_to(
                                                end,
                                                point(bounds.origin.x + px(c1), start.y),
                                                point(bounds.origin.x + px(c2), end.y),
                                            );
                                            if let Ok(path) = builder.build() {
                                                window.paint_path(path, line_color);
                                            }
                                            let dot = gpui::Bounds::new(point(end.x - px(3.), end.y - px(3.)), gpui::size(px(6.), px(6.)));
                                            window.paint_quad(gpui::fill(dot, line_color).corner_radii(px(3.)));
                                        }
                                    },
                                )
                                .absolute()
                                .size_full(),
                            )
                            .children(cards),
                    ),
            )
    }
}

