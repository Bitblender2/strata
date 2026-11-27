use gpui::{App, Context, Entity, Pixels, Point, SharedString, prelude::*};
use ui::{Button, ButtonVariant, ContextMenu, ContextMenuEntry, Tab, TabBar};

use super::Workspace;
use crate::actions::NewQueryTab;
use crate::connection_form::ConnectionForm;
use crate::history_view::HistoryView;
use crate::query::QueryTab;
use crate::assistant::AiSettingsView;
use crate::diagram::DiagramView;
use crate::server_view::ServerView;
use crate::shortcuts_view::ShortcutsView;
use crate::table_view::TableView;

#[derive(Clone)]
pub(super) enum TabKind {
    Welcome,
    Gallery,
    Query { key: SharedString, view: Entity<QueryTab> },
    History { view: Entity<HistoryView> },
    Server { key: SharedString, view: Entity<ServerView> },
    Diagram { key: SharedString, view: Entity<DiagramView> },
    AiSettings { view: Entity<AiSettingsView> },
    Shortcuts { view: Entity<ShortcutsView> },
    ConnectionForm { key: SharedString, title: SharedString, form: Entity<ConnectionForm> },
    Table { key: SharedString, view: Entity<TableView> },
}

#[derive(Clone)]
pub(super) struct TabItem {
    pub kind: TabKind,
}

impl TabItem {
    pub fn title(&self, cx: &App) -> SharedString {
        match &self.kind {
            TabKind::Welcome => "Welcome".into(),
            TabKind::Gallery => "UI Gallery".into(),
            TabKind::Query { view, .. } => view.read(cx).title(),
            TabKind::History { .. } => "Query History".into(),
            TabKind::Server { view, .. } => view.read(cx).title(),
            TabKind::Diagram { view, .. } => view.read(cx).title(),
            TabKind::AiSettings { view } => view.read(cx).title(),
            TabKind::Shortcuts { view } => view.read(cx).title(),
            TabKind::ConnectionForm { title, .. } => title.clone(),
            TabKind::Table { view, .. } => view.read(cx).title(),
        }
    }

    pub fn key(&self) -> Option<SharedString> {
        match &self.kind {
            TabKind::Welcome => Some("welcome".into()),
            TabKind::Gallery => Some("gallery".into()),
            TabKind::History { .. } => Some("history".into()),
            TabKind::AiSettings { .. } => Some("ai-settings".into()),
            TabKind::Shortcuts { .. } => Some("shortcuts".into()),
            TabKind::Query { key, .. }
            | TabKind::ConnectionForm { key, .. }
            | TabKind::Table { key, .. }
            | TabKind::Server { key, .. }
            | TabKind::Diagram { key, .. } => Some(key.clone()),
        }
    }
}

pub(super) struct TabContextMenu {
    pub position: Point<Pixels>,
    pub tab_index: usize,
}

impl Workspace {
    pub(super) fn focus_tab_with_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match self.tabs.iter().position(|tab| tab.key().as_deref() == Some(key)) {
            Some(index) => {
                self.active_tab = index;
                cx.notify();
                true
            }
            None => false,
        }
    }

    pub(super) fn open_tab(&mut self, kind: TabKind, cx: &mut Context<Self>) {
        let item = TabItem { kind };
        if let Some(key) = item.key()
            && self.focus_tab_with_key(&key, cx)
        {
            return;
        }
        self.tabs.push(item);
        self.active_tab = self.tabs.len() - 1;
        cx.notify();
    }

    pub(super) fn close_tab_with_key(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.key().as_deref() == Some(key)) {
            self.close_tab(index, cx);
        }
    }

    pub(super) fn activate_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            self.active_tab = index;
            cx.notify();
        }
    }

    pub(super) fn cycle_tab(&mut self, step: isize, cx: &mut Context<Self>) {
        let count = self.tabs.len() as isize;
        if count == 0 {
            return;
        }
        self.active_tab = (self.active_tab as isize + step).rem_euclid(count) as usize;
        cx.notify();
    }

    pub(super) fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.active_tab > index || self.active_tab >= self.tabs.len() {
            self.active_tab = self.active_tab.saturating_sub(1);
        }
        cx.notify();
    }

    pub(super) fn close_other_tabs(&mut self, keep: usize, cx: &mut Context<Self>) {
        if keep < self.tabs.len() {
            let kept = self.tabs.swap_remove(keep);
            self.tabs = vec![kept];
            self.active_tab = 0;
            cx.notify();
        }
    }

    pub(super) fn close_all_tabs(&mut self, cx: &mut Context<Self>) {
        self.tabs.clear();
        self.active_tab = 0;
        cx.notify();
    }

    pub(super) fn render_tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = TabBar::new();
        for (index, tab) in self.tabs.iter().enumerate() {
            bar = bar.tab(
                Tab::new(("workspace-tab", index), tab.title(cx))
                    .selected(index == self.active_tab)
                    .on_click(cx.listener(move |this, _, _, cx| this.activate_tab(index, cx)))
                    .on_close(cx.listener(move |this, _, _, cx| this.close_tab(index, cx)))
                    .on_context_menu(cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                        this.tab_context_menu = Some(TabContextMenu {
                            position: event.position,
                            tab_index: index,
                        });
                        cx.notify();
                    })),
            );
        }
        bar.end_slot(
            Button::new("tab-bar-new-query", "+")
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|this, _, window, cx| this.new_query_tab(&NewQueryTab, window, cx))),
        )
    }

    pub(super) fn render_tab_context_menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let menu = self.tab_context_menu.as_ref()?;
        let index = menu.tab_index;
        Some(
            ContextMenu::new(menu.position)
                .entry(
                    ContextMenuEntry::item(
                        "Close Tab",
                        cx.listener(move |this, _, _, cx| {
                            this.tab_context_menu = None;
                            this.close_tab(index, cx);
                        }),
                    )
                    .shortcut("⌘W"),
                )
                .entry(ContextMenuEntry::item(
                    "Close Other Tabs",
                    cx.listener(move |this, _, _, cx| {
                        this.tab_context_menu = None;
                        this.close_other_tabs(index, cx);
                    }),
                ))
                .entry(ContextMenuEntry::Separator)
                .entry(
                    ContextMenuEntry::item(
                        "Close All Tabs…",
                        cx.listener(|this, _, _, cx| {
                            this.tab_context_menu = None;
                            this.open_modal(super::ModalKind::ConfirmCloseAll, cx);
                        }),
                    )
                    .destructive(),
                )
                .on_dismiss(cx.listener(|this, _, _, cx| {
                    this.tab_context_menu = None;
                    cx.notify();
                })),
        )
    }
}
