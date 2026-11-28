mod model;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use db_core::{ConnectionConfig, ConnectionId, DatabaseSession, ObjectKind};
use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, EventEmitter, Hsla, MouseDownEvent, Pixels, Point, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use theme::ActiveTheme;
use ui::{Button, ButtonVariant, ContextMenu, ContextMenuEntry, SectionHeader, TextInput, TextInputEvent, ToastKind, TreeItem};

use crate::{app_state, connections};
use model::{Children, Node, NodeKind, SessionState, group_objects};

#[derive(Clone)]
pub struct TableTarget {
    pub session: Arc<dyn DatabaseSession>,
    pub connection_id: ConnectionId,
    pub connection_name: SharedString,
    pub database: String,
    pub schema: String,
    pub table: String,
    pub kind: ObjectKind,
    pub show_schema: bool,
    pub read_only: bool,
}

impl TableTarget {
    pub fn key(&self) -> SharedString {
        format!("table:{}/{}/{}/{}", self.connection_id, self.database, self.schema, self.table).into()
    }

    pub fn qualified_name(&self) -> String {
        if self.show_schema {
            format!("{}.{}", self.schema, self.table)
        } else {
            format!("{}.{}", self.database, self.table)
        }
    }
}

#[derive(Clone)]
pub struct NewQueryRequest {
    pub connection_id: ConnectionId,
    pub database: Option<String>,
    pub sql: Option<String>,
    pub run: bool,
}

pub enum ExplorerEvent {
    NewQuery(NewQueryRequest),
    OpenServer { connection_id: ConnectionId, roles: bool },
    OpenDiagram { connection_id: ConnectionId, database: String, schema: String },
    Backup { connection_id: ConnectionId, database: String, restore: bool },
    NewConnection,
    EditConnection(ConnectionConfig),
    DeleteConnection(ConnectionConfig),
    OpenTable(TableTarget),
    Toast(ToastKind, SharedString),
}

struct ExplorerMenu {
    position: Point<Pixels>,
    node: Node,
}

struct Row {
    node: Node,
    depth: usize,
}

pub struct Explorer {
    filter: Entity<TextInput>,
    connections: Vec<ConnectionConfig>,
    sessions: HashMap<ConnectionId, SessionState>,
    children: HashMap<SharedString, Children>,
    expanded: HashSet<SharedString>,
    selected: Option<SharedString>,
    menu: Option<ExplorerMenu>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ExplorerEvent> for Explorer {}

impl Explorer {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| TextInput::new("Filter connections and tables", cx));
        let subscriptions = vec![cx.subscribe(&filter, |_, _, event: &TextInputEvent, cx| {
            if matches!(event, TextInputEvent::Changed(_)) {
                cx.notify();
            }
        })];
        let mut explorer = Self {
            filter,
            connections: Vec::new(),
            sessions: HashMap::new(),
            children: HashMap::new(),
            expanded: HashSet::new(),
            selected: None,
            menu: None,
            _subscriptions: subscriptions,
        };
        explorer.reload_connections(cx);
        explorer
    }

    pub fn connections(&self) -> &[ConnectionConfig] {
        &self.connections
    }

    pub fn session(&self, id: &ConnectionId) -> Option<Arc<dyn DatabaseSession>> {
        self.sessions.get(id).and_then(SessionState::session)
    }

    pub fn tunnel_port(&self, id: &ConnectionId) -> Option<u16> {
        match self.sessions.get(id) {
            Some(SessionState::Connected { tunnel: Some(tunnel), .. }) => Some(tunnel.local_port()),
            _ => None,
        }
    }

    pub fn is_connecting(&self, id: &ConnectionId) -> bool {
        matches!(self.sessions.get(id), Some(SessionState::Connecting))
    }

    pub fn selected_connection(&self) -> Option<ConnectionId> {
        let selected = self.selected.as_ref()?;
        let id = selected.split('/').next()?;
        self.connections.iter().any(|config| config.id == id).then(|| id.to_string())
    }

    pub fn selected_database(&self) -> Option<String> {
        let selected = self.selected.as_ref()?;
        let mut parts = selected.split('/');
        let connection = parts.next()?;
        let database = parts.next()?;
        self.connections
            .iter()
            .any(|config| config.id == connection && !config.driver.is_file_based())
            .then(|| database.to_string())
    }

    pub fn connected_count(&self) -> usize {
        self.sessions
            .values()
            .filter(|state| matches!(state, SessionState::Connected { .. }))
            .count()
    }

    pub fn reload_connections(&mut self, cx: &mut Context<Self>) {
        let store = app_state::store(cx);
        match db_runtime::block_on(cx, store.list_connections()) {
            Ok(connections) => {
                let changed: Vec<ConnectionId> = connections
                    .iter()
                    .filter(|config| {
                        self.connections
                            .iter()
                            .any(|existing| existing.id == config.id && existing != *config)
                    })
                    .map(|config| config.id.clone())
                    .collect();
                let removed: Vec<ConnectionId> = self
                    .connections
                    .iter()
                    .filter(|existing| !connections.iter().any(|config| config.id == existing.id))
                    .map(|config| config.id.clone())
                    .collect();
                self.connections = connections;
                for id in changed.into_iter().chain(removed) {
                    self.disconnect(&id, cx);
                }
            }
            Err(error) => tracing::error!("could not load connections: {error:#}"),
        }
        cx.notify();
    }

    pub fn connect_and_expand(&mut self, id: &ConnectionId, cx: &mut Context<Self>) {
        let Some(config) = self.connections.iter().find(|config| &config.id == id).cloned() else {
            return;
        };
        let key: SharedString = id.clone().into();
        self.expanded.insert(key.clone());
        self.selected = Some(key);
        if matches!(self.sessions.get(id), Some(SessionState::Connected { .. } | SessionState::Connecting)) {
            cx.notify();
            return;
        }
        self.sessions.insert(id.clone(), SessionState::Connecting);
        let name = config.display_name();
        let task = db_runtime::spawn(cx, connections::connect(config.clone()));
        let id = id.clone();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(connections::Connected { session, server, tunnel }) => {
                        let version = connections::short_version(&server.version);
                        let tunnel = tunnel.map(Arc::new);
                        this.sessions.insert(id.clone(), SessionState::Connected { session, server, tunnel });
                        cx.emit(ExplorerEvent::Toast(ToastKind::Success, format!("Connected to {name} ({version})").into()));
                        let node = Node::connection(&id, name.clone());
                        this.load_children(&node, cx);
                    }
                    Err(error) => {
                        let message: SharedString = format!("{error:#}").into();
                        tracing::warn!("connection to {name} failed: {message}");
                        this.sessions.insert(id.clone(), SessionState::Failed(message.clone()));
                        cx.emit(ExplorerEvent::Toast(ToastKind::Error, format!("{name}: {message}").into()));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn disconnect(&mut self, id: &ConnectionId, cx: &mut Context<Self>) {
        if let Some(session) = self.sessions.remove(id).and_then(|state| state.session()) {
            db_runtime::spawn(cx, async move {
                session.close().await;
                Ok(())
            })
            .detach();
        }
        let prefix = format!("{id}/");
        self.children.retain(|key, _| key.as_ref() != id.as_str() && !key.starts_with(&prefix));
        self.expanded.retain(|key| !key.starts_with(&prefix));
        self.expanded.remove(&SharedString::from(id.clone()));
        cx.notify();
    }

    fn refresh(&mut self, node: &Node, cx: &mut Context<Self>) {
        let prefix = format!("{}/", node.key);
        self.children.retain(|key, _| key != &node.key && !key.starts_with(&prefix));
        if self.expanded.contains(&node.key) {
            self.load_children(node, cx);
        }
        cx.notify();
    }

    fn session_for(&self, node: &Node) -> Option<Arc<dyn DatabaseSession>> {
        self.sessions.get(&node.connection_id).and_then(SessionState::session)
    }

    fn connection_name(&self, id: &ConnectionId) -> SharedString {
        self.connections
            .iter()
            .find(|config| &config.id == id)
            .map(|config| SharedString::from(config.display_name()))
            .unwrap_or_default()
    }

    fn load_children(&mut self, node: &Node, cx: &mut Context<Self>) {
        let Some(session) = self.session_for(node) else {
            return;
        };
        if matches!(node.kind, NodeKind::Group { .. }) || self.children.contains_key(&node.key) {
            return;
        }
        self.children.insert(node.key.clone(), Children::Loading);
        let parent = node.clone();
        let has_schemas = session.driver().has_schemas();
        let task = db_runtime::spawn(cx, async move {
            let mut prefilled = Vec::new();
            let children = match &parent.kind {
                NodeKind::Connection => {
                    let databases = session.list_databases().await?;
                    databases.iter().map(|database| parent.database(database)).collect()
                }
                NodeKind::Database { database } if has_schemas => {
                    let schemas = session.list_schemas(database.clone()).await?;
                    schemas.iter().map(|schema| parent.schema(database, schema)).collect()
                }
                NodeKind::Database { .. } | NodeKind::Schema { .. } => {
                    let (database, schema) = parent.database_and_schema().unwrap_or_default();
                    let objects = session.list_objects(database.clone(), schema.clone()).await?;
                    let mut groups = Vec::new();
                    for (group, members) in group_objects(&parent, &database, &schema, &objects) {
                        prefilled.push((group.key.clone(), members));
                        groups.push(group);
                    }
                    groups
                }
                NodeKind::Relation {
                    database, schema, name, ..
                } => {
                    let columns = session.list_columns(database.clone(), schema.clone(), name.clone()).await?;
                    columns.iter().map(|column| parent.column(column)).collect()
                }
                _ => Vec::new(),
            };
            Ok((children, prefilled))
        });
        let key = node.key.clone();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok((children, prefilled)) => {
                        for (group_key, members) in prefilled {
                            this.children.insert(group_key, Children::Loaded(members));
                        }
                        this.children.insert(key, Children::Loaded(children));
                    }
                    Err(error) => {
                        tracing::warn!("loading {key} failed: {error:#}");
                        this.children.insert(key, Children::Failed(format!("{error:#}").into()));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn toggle(&mut self, node: &Node, cx: &mut Context<Self>) {
        if matches!(node.kind, NodeKind::Connection) && self.session_for(node).is_none() {
            self.connect_and_expand(&node.connection_id, cx);
            return;
        }
        if !self.expanded.remove(&node.key) {
            self.expanded.insert(node.key.clone());
            self.load_children(node, cx);
        }
        cx.notify();
    }

    fn activate(&mut self, node: &Node, cx: &mut Context<Self>) {
        self.selected = Some(node.key.clone());
        match &node.kind {
            NodeKind::Relation {
                database,
                schema,
                name,
                kind,
            } => {
                if let Some(session) = self.session_for(node) {
                    let show_schema = session.driver().has_schemas();
                    let read_only = self
                        .connections
                        .iter()
                        .find(|config| config.id == node.connection_id)
                        .is_some_and(|config| config.read_only);
                    cx.emit(ExplorerEvent::OpenTable(TableTarget {
                        session,
                        connection_id: node.connection_id.clone(),
                        connection_name: self.connection_name(&node.connection_id),
                        database: database.clone(),
                        schema: schema.clone(),
                        table: name.clone(),
                        kind: *kind,
                        show_schema,
                        read_only,
                    }));
                }
                cx.notify();
            }
            NodeKind::Routine { .. } | NodeKind::Column { .. } => cx.notify(),
            _ => self.toggle(node, cx),
        }
    }

    fn open_menu(&mut self, node: Node, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.selected = Some(node.key.clone());
        self.menu = Some(ExplorerMenu { position, node });
        cx.notify();
    }

    pub fn dismiss_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let had_menu = self.menu.take().is_some();
        if had_menu {
            cx.notify();
        }
        had_menu
    }

    fn collect_rows(&self, nodes: &[Node], depth: usize, filter: Option<&str>, rows: &mut Vec<Row>) {
        for node in nodes {
            let expanded = self.expanded.contains(&node.key);
            let mut child_rows = Vec::new();
            if let Some(Children::Loaded(children)) = self.children.get(&node.key)
                && (expanded || filter.is_some())
            {
                self.collect_rows(children, depth + 1, filter, &mut child_rows);
            }
            let matches = filter.is_none_or(|filter| node.label.to_lowercase().contains(filter));
            if filter.is_some() && !matches && child_rows.is_empty() {
                continue;
            }
            rows.push(Row {
                node: node.clone(),
                depth,
            });
            if expanded || (filter.is_some() && !child_rows.is_empty()) {
                rows.extend(child_rows);
            }
        }
    }

    fn render_row(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let node = row.node;
        let expanded = self.expanded.contains(&node.key);
        let (glyph, glyph_color, detail): (&str, Hsla, Option<SharedString>) = match &node.kind {
            NodeKind::Connection => {
                let config = self.connections.iter().find(|config| config.id == node.connection_id);
                let (color, detail) = match self.sessions.get(&node.connection_id) {
                    Some(SessionState::Connected { server, .. }) => {
                        (colors.success, Some(connections::short_version(&server.version).into()))
                    }
                    Some(SessionState::Connecting) => (colors.warning, Some("connecting…".into())),
                    Some(SessionState::Failed(_)) => (colors.danger, Some("failed".into())),
                    None => (colors.text_faint, config.map(|config| config.address().into())),
                };
                ("●", color, detail)
            }
            NodeKind::Database { .. } => ("▣", colors.accent, None),
            NodeKind::Schema { .. } => ("▤", colors.accent, None),
            NodeKind::Group { count, .. } => ("", colors.text_faint, Some(count.to_string().into())),
            NodeKind::Relation { kind, .. } => match kind {
                ObjectKind::View | ObjectKind::MaterializedView => ("V", colors.warning, None),
                _ => ("T", colors.accent, None),
            },
            NodeKind::Routine { kind, signature } => (
                if *kind == ObjectKind::Procedure { "P" } else { "ƒ" },
                colors.success,
                signature.clone().map(Into::into),
            ),
            NodeKind::Column { column } => (
                if column.is_primary_key { "⚷" } else { "·" },
                if column.is_primary_key { colors.warning } else { colors.text_faint },
                Some(column.data_type.clone().into()),
            ),
        };

        let mut item = TreeItem::new(SharedString::from(format!("explorer-{}", node.key)), node.label.clone())
            .depth(row.depth)
            .selected(self.selected.as_ref() == Some(&node.key))
            .kind_color(glyph_color)
            .muted(matches!(node.kind, NodeKind::Group { .. }));
        if !glyph.is_empty() {
            item = item.kind(glyph);
        }
        if let Some(detail) = detail {
            item = item.detail(detail);
        }
        if node.is_expandable() {
            let toggle_node = node.clone();
            item = item
                .expanded(expanded)
                .on_toggle(cx.listener(move |this, _, _, cx| this.toggle(&toggle_node, cx)));
        }
        let click_node = node.clone();
        let menu_node = node.clone();
        let mut rows = vec![
            item.on_click(cx.listener(move |this, _, _, cx| this.activate(&click_node, cx)))
                .on_context_menu(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.open_menu(menu_node.clone(), event.position, cx)
                }))
                .into_any_element(),
        ];

        let connection_error = match (&node.kind, self.sessions.get(&node.connection_id)) {
            (NodeKind::Connection, Some(SessionState::Failed(message))) => Some(message.clone()),
            _ => None,
        };
        if let Some(message) = connection_error {
            rows.push(status_row(message, colors.danger, row.depth + 1));
        }
        if expanded {
            let status: Option<(SharedString, Hsla)> = match self.children.get(&node.key) {
                Some(Children::Loading) => Some(("Loading…".into(), colors.text_faint)),
                Some(Children::Failed(message)) => Some((message.clone(), colors.danger)),
                Some(Children::Loaded(children)) if children.is_empty() && !matches!(node.kind, NodeKind::Group { .. }) => {
                    Some(("Empty".into(), colors.text_faint))
                }
                _ => None,
            };
            if let Some((text, color)) = status {
                rows.push(status_row(text, color, row.depth + 1));
            }
        }
        div().children(rows).into_any_element()
    }

    fn render_menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let menu = self.menu.as_ref()?;
        let node = menu.node.clone();
        let mut context_menu = ContextMenu::new(menu.position).on_dismiss(cx.listener(|this, _, _, cx| {
            this.dismiss_menu(cx);
        }));
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.menu = None;
            cx.notify();
        };

        match &node.kind {
            NodeKind::Connection => {
                let id = node.connection_id.clone();
                let connected = self.session_for(&node).is_some();
                let config = self.connections.iter().find(|config| config.id == id).cloned();
                context_menu = if connected {
                    let id = id.clone();
                    context_menu.entry(ContextMenuEntry::item(
                        "Disconnect",
                        cx.listener(move |this, _, _, cx| {
                            close(this, cx);
                            this.disconnect(&id, cx);
                        }),
                    ))
                } else {
                    let id = id.clone();
                    context_menu.entry(ContextMenuEntry::item(
                        "Connect",
                        cx.listener(move |this, _, _, cx| {
                            close(this, cx);
                            this.connect_and_expand(&id, cx);
                        }),
                    ))
                };
                let refresh_node = node.clone();
                let query_id = id.clone();
                context_menu = context_menu
                    .entry(
                        ContextMenuEntry::item(
                            "New Query",
                            cx.listener(move |this, _, _, cx| {
                                close(this, cx);
                                cx.emit(ExplorerEvent::NewQuery(NewQueryRequest {
                                    connection_id: query_id.clone(),
                                    database: None,
                                    sql: None,
                                    run: false,
                                }));
                            }),
                        )
                        .shortcut("⌘T"),
                    )
                    .entry(ContextMenuEntry::item(
                        "Refresh",
                        cx.listener(move |this, _, _, cx| {
                            close(this, cx);
                            this.refresh(&refresh_node, cx);
                        }),
                    ));
                let server_capable = connected && config.as_ref().is_some_and(|config| !config.driver.is_file_based());
                if server_capable {
                    let monitor_id = id.clone();
                    let roles_id = id.clone();
                    context_menu = context_menu
                        .entry(ContextMenuEntry::Separator)
                        .entry(ContextMenuEntry::item(
                            "Server Monitor",
                            cx.listener(move |this, _, _, cx| {
                                close(this, cx);
                                cx.emit(ExplorerEvent::OpenServer { connection_id: monitor_id.clone(), roles: false });
                            }),
                        ))
                        .entry(ContextMenuEntry::item(
                            "Users & Roles",
                            cx.listener(move |this, _, _, cx| {
                                close(this, cx);
                                cx.emit(ExplorerEvent::OpenServer { connection_id: roles_id.clone(), roles: true });
                            }),
                        ));
                }
                if let Some(config) = config {
                    let edit_config = config.clone();
                    context_menu = context_menu
                        .entry(ContextMenuEntry::Separator)
                        .entry(ContextMenuEntry::item(
                            "Edit Connection…",
                            cx.listener(move |this, _, _, cx| {
                                close(this, cx);
                                cx.emit(ExplorerEvent::EditConnection(edit_config.clone()));
                            }),
                        ))
                        .entry(
                            ContextMenuEntry::item(
                                "Delete Connection…",
                                cx.listener(move |this, _, _, cx| {
                                    close(this, cx);
                                    cx.emit(ExplorerEvent::DeleteConnection(config.clone()));
                                }),
                            )
                            .destructive(),
                        );
                }
            }
            NodeKind::Relation { database, schema, name, .. } => {
                let open_node = node.clone();
                let refresh_node = node.clone();
                let has_schemas = self.session_for(&node).is_some_and(|session| session.driver().has_schemas());
                let select_sql = if has_schemas {
                    format!("SELECT *\nFROM {}.{}\nLIMIT 100;", quote_pg(schema), quote_pg(name))
                } else {
                    format!("SELECT *\nFROM `{}`\nLIMIT 100;", name.replace('`', "``"))
                };
                let select_request = NewQueryRequest {
                    connection_id: node.connection_id.clone(),
                    database: Some(database.clone()),
                    sql: Some(select_sql),
                    run: true,
                };
                let name = name.clone();
                context_menu = context_menu
                    .entry(ContextMenuEntry::item(
                        "Open Table",
                        cx.listener(move |this, _, _, cx| {
                            close(this, cx);
                            this.activate(&open_node, cx);
                        }),
                    ))
                    .entry(ContextMenuEntry::item(
                        "Select Top 100 in Query",
                        cx.listener(move |this, _, _, cx| {
                            close(this, cx);
                            cx.emit(ExplorerEvent::NewQuery(select_request.clone()));
                        }),
                    ))
                    .entry(ContextMenuEntry::item(
                        "Copy Name",
                        cx.listener(move |this, _, _, cx| {
                            close(this, cx);
                            cx.write_to_clipboard(ClipboardItem::new_string(name.clone()));
                        }),
                    ))
                    .entry(ContextMenuEntry::item(
                        "Refresh Columns",
                        cx.listener(move |this, _, _, cx| {
                            close(this, cx);
                            this.refresh(&refresh_node, cx);
                        }),
                    ));
            }
            NodeKind::Column { column } => {
                let name = column.name.clone();
                context_menu = context_menu.entry(ContextMenuEntry::item(
                    "Copy Name",
                    cx.listener(move |this, _, _, cx| {
                        close(this, cx);
                        cx.write_to_clipboard(ClipboardItem::new_string(name.clone()));
                    }),
                ));
            }
            _ => {
                let refresh_node = node.clone();
                let has_schemas = self.session_for(&node).is_some_and(|session| session.driver().has_schemas());
                let diagram_target = match &node.kind {
                    NodeKind::Schema { database, schema } => Some((database.clone(), schema.clone())),
                    NodeKind::Database { database } if !has_schemas => Some((database.clone(), database.clone())),
                    _ => None,
                };
                if let NodeKind::Database { database } = &node.kind {
                    let file_based = self
                        .connections
                        .iter()
                        .find(|config| config.id == node.connection_id)
                        .is_some_and(|config| config.driver.is_file_based());
                    let backup_id = node.connection_id.clone();
                    let backup_database = database.clone();
                    context_menu = context_menu.entry(ContextMenuEntry::item(
                        "Back Up Database…",
                        cx.listener(move |this, _, _, cx| {
                            close(this, cx);
                            cx.emit(ExplorerEvent::Backup { connection_id: backup_id.clone(), database: backup_database.clone(), restore: false });
                        }),
                    ));
                    if !file_based {
                        let restore_id = node.connection_id.clone();
                        let restore_database = database.clone();
                        context_menu = context_menu.entry(
                            ContextMenuEntry::item(
                                "Restore into Database…",
                                cx.listener(move |this, _, _, cx| {
                                    close(this, cx);
                                    cx.emit(ExplorerEvent::Backup { connection_id: restore_id.clone(), database: restore_database.clone(), restore: true });
                                }),
                            )
                            .destructive(),
                        );
                    }
                    context_menu = context_menu.entry(ContextMenuEntry::Separator);
                }
                if let Some((database, schema)) = diagram_target {
                    let connection_id = node.connection_id.clone();
                    context_menu = context_menu.entry(ContextMenuEntry::item(
                        "ER Diagram",
                        cx.listener(move |this, _, _, cx| {
                            close(this, cx);
                            cx.emit(ExplorerEvent::OpenDiagram {
                                connection_id: connection_id.clone(),
                                database: database.clone(),
                                schema: schema.clone(),
                            });
                        }),
                    ));
                }
                context_menu = context_menu.entry(ContextMenuEntry::item(
                    "Refresh",
                    cx.listener(move |this, _, _, cx| {
                        close(this, cx);
                        this.refresh(&refresh_node, cx);
                    }),
                ));
            }
        }
        Some(context_menu)
    }

    fn render_empty_state(&self, filter_active: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let (headline, detail) = if filter_active {
            ("No matches", "Only loaded tables are searched; expand a schema to include it.")
        } else {
            ("No connections yet", "Add a PostgreSQL or MySQL connection to browse its schemas here.")
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_3()
            .px_6()
            .text_center()
            .child(div().text_sm().text_color(colors.text_muted).child(headline))
            .child(div().text_xs().text_color(colors.text_faint).child(detail))
            .when(!filter_active, |empty| {
                empty.child(
                    Button::new("explorer-new-connection", "New Connection")
                        .variant(ButtonVariant::Primary)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(ExplorerEvent::NewConnection))),
                )
            })
    }
}

impl Render for Explorer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filter_text = self.filter.read(cx).text().to_lowercase();
        let filter = (!filter_text.trim().is_empty()).then_some(filter_text.trim().to_string());
        let roots: Vec<Node> = self
            .connections
            .iter()
            .map(|config| Node::connection(&config.id, config.display_name()))
            .collect();
        let mut rows = Vec::new();
        self.collect_rows(&roots, 0, filter.as_deref(), &mut rows);
        let rendered: Vec<AnyElement> = rows.into_iter().map(|row| self.render_row(row, cx)).collect();
        let empty = rendered.is_empty();

        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                SectionHeader::new("Connections").end_slot(
                    Button::new("explorer-add-connection", "+")
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(ExplorerEvent::NewConnection))),
                ),
            )
            .child(div().px_2().pb_2().child(self.filter.clone()))
            .when(empty, |panel| panel.child(self.render_empty_state(filter.is_some(), cx)))
            .when(!empty, |panel| {
                panel.child(
                    div()
                        .id("explorer-rows")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .pb_2()
                        .children(rendered),
                )
            })
            .children(self.render_menu(cx))
    }
}

fn quote_pg(name: &str) -> String {
    let simple = name.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_')
        && !name.starts_with(|character: char| character.is_ascii_digit());
    if simple && !sql_lang::is_keyword(name) { name.to_string() } else { format!("\"{}\"", name.replace('"', "\"\"")) }
}

fn status_row(text: SharedString, color: Hsla, depth: usize) -> AnyElement {
    div()
        .pl(px(26. + depth as f32 * 14.))
        .pr_2()
        .py_1()
        .text_xs()
        .text_color(color)
        .child(text)
        .into_any_element()
}

pub fn new(cx: &mut App) -> Entity<Explorer> {
    cx.new(Explorer::new)
}
