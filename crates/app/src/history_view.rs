use gpui::{App, Context, Entity, EventEmitter, FontWeight, SharedString, Subscription, Window, div, prelude::*, px};
use storage::{HistoryEntry, SavedQuery};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, SegmentedControl, TextInput, TextInputEvent};

use crate::app_state;

const HISTORY_PAGE: i64 = 300;

pub enum HistoryEvent {
    Open {
        title: SharedString,
        sql: String,
        connection_id: Option<String>,
        saved_query_id: Option<String>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    History,
    Saved,
}

pub struct HistoryView {
    section: Section,
    search: Entity<TextInput>,
    history: Vec<HistoryEntry>,
    saved: Vec<SavedQuery>,
    _subscription: Subscription,
}

impl EventEmitter<HistoryEvent> for HistoryView {}

impl HistoryView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new("Search queries", cx));
        let subscription = cx.subscribe(&search, |this, _, event: &TextInputEvent, cx| {
            if matches!(event, TextInputEvent::Changed(_)) {
                this.refresh(cx);
            }
        });
        let mut view = Self {
            section: Section::History,
            search,
            history: Vec::new(),
            saved: Vec::new(),
            _subscription: subscription,
        };
        view.refresh(cx);
        view
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let store = app_state::store(cx);
        let term = self.search.read(cx).text().to_string();
        let task = db_runtime::spawn(cx, async move {
            let history = store.search_history(&term, HISTORY_PAGE).await?;
            let saved = store.list_saved_queries(&term).await?;
            Ok((history, saved))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Ok((history, saved)) = result {
                    this.history = history;
                    this.saved = saved;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        let store = app_state::store(cx);
        let task = db_runtime::spawn(cx, async move { store.clear_history().await });
        cx.spawn(async move |this, cx| {
            task.await.ok();
            this.update(cx, |this, cx| this.refresh(cx)).ok();
        })
        .detach();
    }

    fn delete_saved(&mut self, id: String, cx: &mut Context<Self>) {
        let store = app_state::store(cx);
        let task = db_runtime::spawn(cx, async move { store.delete_saved_query(&id).await });
        cx.spawn(async move |this, cx| {
            task.await.ok();
            this.update(cx, |this, cx| this.refresh(cx)).ok();
        })
        .detach();
    }

    fn render_history(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        self.history
            .iter()
            .map(|entry| {
                let preview: String = entry.sql.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
                let meta = match (&entry.error, entry.row_count, entry.duration_ms) {
                    (Some(_), _, _) => "error".to_string(),
                    (None, Some(rows), Some(ms)) => format!("{rows} rows · {ms} ms"),
                    _ => String::new(),
                };
                let sql = entry.sql.clone();
                let connection_id = entry.connection_id.clone();
                let failed = entry.error.is_some();
                div()
                    .id(("history", entry.id as usize))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .cursor_pointer()
                    .hover(move |style| style.bg(colors.hover))
                    .child(div().font_family(mono.clone()).text_xs().text_color(colors.text).truncate().child(preview))
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .text_xs()
                            .text_color(colors.text_faint)
                            .child(entry.started_at.chars().take(19).collect::<String>())
                            .child(div().text_color(if failed { colors.danger } else { colors.text_faint }).child(meta)),
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(HistoryEvent::Open {
                            title: "History query".into(),
                            sql: sql.clone(),
                            connection_id: connection_id.clone(),
                            saved_query_id: None,
                        });
                    }))
                    .into_any_element()
            })
            .collect()
    }

    fn render_saved(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let colors = cx.theme().colors;
        let mono = cx.theme().mono_font.clone();
        self.saved
            .iter()
            .enumerate()
            .map(|(index, query)| {
                let preview: String = query.sql.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
                let open = query.clone();
                let delete_id = query.id.clone();
                div()
                    .id(("saved", index))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_subtle)
                    .cursor_pointer()
                    .hover(move |style| style.bg(colors.hover))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(query.name.clone()))
                            .child(div().font_family(mono.clone()).text_xs().text_color(colors.text_faint).truncate().child(preview)),
                    )
                    .child(
                        Button::new(("saved-delete", index), "Delete")
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.delete_saved(delete_id.clone(), cx);
                            })),
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(HistoryEvent::Open {
                            title: open.name.clone().into(),
                            sql: open.sql.clone(),
                            connection_id: open.connection_id.clone(),
                            saved_query_id: Some(open.id.clone()),
                        });
                    }))
                    .into_any_element()
            })
            .collect()
    }
}

impl Render for HistoryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let index = if self.section == Section::History { 0 } else { 1 };
        let rows = match self.section {
            Section::History => self.render_history(cx),
            Section::Saved => self.render_saved(cx),
        };
        let empty = rows.is_empty();
        let empty_text = match self.section {
            Section::History => "Queries you run appear here.",
            Section::Saved => "Save a query with ⌘S to keep it here.",
        };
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
                    .child(
                        SegmentedControl::new(
                            "history-section",
                            [format!("History ({})", self.history.len()), format!("Saved ({})", self.saved.len())],
                            index,
                        )
                        .on_select({
                            let this = cx.entity();
                            move |index, _, cx| {
                                this.update(cx, |view, cx| {
                                    view.section = if index == 0 { Section::History } else { Section::Saved };
                                    cx.notify();
                                });
                            }
                        }),
                    )
                    .child(div().w(px(280.)).child(self.search.clone()))
                    .when(self.section == Section::History && !self.history.is_empty(), |bar| {
                        bar.child(
                            Button::new("history-clear", "Clear history")
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.clear_history(cx))),
                        )
                    }),
            )
            .child(
                div()
                    .id("history-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(empty, |list| list.child(div().p_4().text_sm().text_color(colors.text_faint).child(empty_text)))
                    .children(rows),
            )
    }
}

pub fn new(cx: &mut App) -> Entity<HistoryView> {
    cx.new(HistoryView::new)
}
