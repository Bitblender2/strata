use std::collections::HashSet;

use gpui::{AnyElement, App, Context, Entity, FontWeight, SharedString, div, prelude::*, px};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, ListItem, TextInput, ToastKind, TreeItem};

use super::{ModalKind, Workspace};

struct DemoNode {
    id: &'static str,
    label: &'static str,
    kind: &'static str,
    children: &'static [DemoNode],
}

const fn leaf(id: &'static str, label: &'static str, kind: &'static str) -> DemoNode {
    DemoNode {
        id,
        label,
        kind,
        children: &[],
    }
}

const DEMO_TREE: &[DemoNode] = &[DemoNode {
    id: "conn",
    label: "Local PostgreSQL",
    kind: "◆",
    children: &[DemoNode {
        id: "db",
        label: "app_production",
        kind: "▣",
        children: &[DemoNode {
            id: "schema",
            label: "public",
            kind: "▤",
            children: &[
                DemoNode {
                    id: "tables",
                    label: "Tables",
                    kind: "",
                    children: &[
                        leaf("users", "users", "T"),
                        leaf("orders", "orders", "T"),
                        leaf("products", "products", "T"),
                    ],
                },
                DemoNode {
                    id: "views",
                    label: "Views",
                    kind: "",
                    children: &[leaf("active_users", "active_users", "V")],
                },
                DemoNode {
                    id: "functions",
                    label: "Functions",
                    kind: "",
                    children: &[leaf("order_total", "order_total()", "ƒ")],
                },
            ],
        }],
    }],
}];

pub(super) struct GalleryState {
    pub input: Entity<TextInput>,
    pub echo: SharedString,
    expanded: HashSet<&'static str>,
    selected: Option<&'static str>,
}

impl GalleryState {
    pub fn new(cx: &mut App) -> Self {
        Self {
            input: cx.new(|cx| TextInput::new("Type something and press Enter", cx)),
            echo: SharedString::default(),
            expanded: ["conn", "db", "schema", "tables"].into_iter().collect(),
            selected: Some("users"),
        }
    }
}

impl Workspace {
    fn toggle_tree_node(&mut self, id: &'static str, has_children: bool, cx: &mut Context<Self>) {
        if has_children && !self.gallery.expanded.remove(id) {
            self.gallery.expanded.insert(id);
        }
        self.gallery.selected = Some(id);
        cx.notify();
    }

    fn render_tree_nodes(&self, nodes: &'static [DemoNode], depth: usize, rows: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        for node in nodes {
            let has_children = !node.children.is_empty();
            let expanded = self.gallery.expanded.contains(node.id);
            let id = node.id;
            let mut item = TreeItem::new(SharedString::from(format!("tree-{id}")), node.label)
                .depth(depth)
                .selected(self.gallery.selected == Some(id))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_tree_node(id, has_children, cx)));
            if !node.kind.is_empty() {
                item = item.kind(node.kind);
            }
            if has_children {
                item = item.expanded(expanded);
            }
            rows.push(item.into_any_element());
            if has_children && expanded {
                self.render_tree_nodes(node.children, depth + 1, rows, cx);
            }
        }
    }

    pub(super) fn render_gallery(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let mut tree_rows = Vec::new();
        self.render_tree_nodes(DEMO_TREE, 0, &mut tree_rows, cx);
        let echo = if self.gallery.echo.is_empty() {
            SharedString::from("Nothing typed yet")
        } else {
            SharedString::from(format!("You typed: {}", self.gallery.echo))
        };

        div()
            .id("gallery-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_6()
                    .p_6()
                    .max_w(px(760.))
                    .child(
                        section("Buttons", cx).child(
                            div()
                                .flex()
                                .gap_2()
                                .child(Button::new("gallery-primary", "Primary").variant(ButtonVariant::Primary))
                                .child(Button::new("gallery-secondary", "Secondary"))
                                .child(Button::new("gallery-ghost", "Ghost").variant(ButtonVariant::Ghost))
                                .child(Button::new("gallery-shortcut", "With shortcut").shortcut("⌘K")),
                        ),
                    )
                    .child(
                        section("Text input", cx)
                            .child(div().w(px(360.)).child(self.gallery.input.clone()))
                            .child(div().text_xs().text_color(colors.text_faint).child(echo)),
                    )
                    .child(
                        section("Tree", cx).child(
                            div()
                                .w(px(320.))
                                .py_1()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.border_subtle)
                                .bg(colors.panel)
                                .children(tree_rows),
                        ),
                    )
                    .child(
                        section("List items", cx).child(
                            div()
                                .w(px(320.))
                                .py_1()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.border_subtle)
                                .bg(colors.panel)
                                .child(ListItem::new("gallery-list-1", "Local MySQL").detail("3306"))
                                .child(ListItem::new("gallery-list-2", "Local PostgreSQL").detail("5432").selected(true))
                                .child(ListItem::new("gallery-list-3", "Staging").detail("ssh")),
                        ),
                    )
                    .child(
                        section("Overlays", cx)
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(Button::new("gallery-modal", "Open modal").on_click(
                                        cx.listener(|this, _, _, cx| this.open_modal(ModalKind::About, cx)),
                                    ))
                                    .child(Button::new("gallery-toast-info", "Info toast").on_click(cx.listener(
                                        |this, _, _, cx| this.show_toast(ToastKind::Info, "Schema refreshed", cx),
                                    )))
                                    .child(Button::new("gallery-toast-success", "Success toast").on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.show_toast(ToastKind::Success, "Connected to Local MySQL", cx)
                                        }),
                                    ))
                                    .child(Button::new("gallery-toast-error", "Error toast").on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.show_toast(ToastKind::Error, "Connection refused on port 5432", cx)
                                        },
                                    ))),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(colors.text_faint)
                                    .child("Right-click any tab for a context menu. Drag the sidebar edge to resize it."),
                            ),
                    ),
            )
    }
}

fn section(title: &'static str, cx: &App) -> gpui::Div {
    let colors = cx.theme().colors;
    div().flex().flex_col().gap_2().child(
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text_faint)
            .child(title.to_uppercase()),
    )
}
