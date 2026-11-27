use std::sync::Arc;

use db_core::{ColumnInfo, ConnectionId, DatabaseSession, DbObject, ObjectKind, ServerInfo};
use gpui::SharedString;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectGroup {
    Tables,
    Views,
    Routines,
}

impl ObjectGroup {
    pub const ALL: [ObjectGroup; 3] = [ObjectGroup::Tables, ObjectGroup::Views, ObjectGroup::Routines];

    pub fn label(self) -> &'static str {
        match self {
            ObjectGroup::Tables => "Tables",
            ObjectGroup::Views => "Views",
            ObjectGroup::Routines => "Functions",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            ObjectGroup::Tables => "#tables",
            ObjectGroup::Views => "#views",
            ObjectGroup::Routines => "#routines",
        }
    }

    pub fn contains(self, kind: ObjectKind) -> bool {
        match self {
            ObjectGroup::Tables => matches!(kind, ObjectKind::Table | ObjectKind::ForeignTable),
            ObjectGroup::Views => matches!(kind, ObjectKind::View | ObjectKind::MaterializedView),
            ObjectGroup::Routines => matches!(kind, ObjectKind::Function | ObjectKind::Procedure),
        }
    }
}

#[derive(Clone, Debug)]
pub enum NodeKind {
    Connection,
    Database { database: String },
    Schema { database: String, schema: String },
    Group { count: usize },
    Relation { database: String, schema: String, name: String, kind: ObjectKind },
    Routine { kind: ObjectKind, signature: Option<String> },
    Column { column: ColumnInfo },
}

#[derive(Clone, Debug)]
pub struct Node {
    pub key: SharedString,
    pub connection_id: ConnectionId,
    pub label: SharedString,
    pub kind: NodeKind,
}

impl Node {
    pub fn connection(connection_id: &ConnectionId, label: impl Into<SharedString>) -> Self {
        Self {
            key: connection_id.clone().into(),
            connection_id: connection_id.clone(),
            label: label.into(),
            kind: NodeKind::Connection,
        }
    }

    fn child(&self, segment: &str, label: impl Into<SharedString>, kind: NodeKind) -> Self {
        Self {
            key: format!("{}/{}", self.key, segment).into(),
            connection_id: self.connection_id.clone(),
            label: label.into(),
            kind,
        }
    }

    pub fn database(&self, database: &str) -> Self {
        self.child(
            database,
            database.to_string(),
            NodeKind::Database {
                database: database.to_string(),
            },
        )
    }

    pub fn schema(&self, database: &str, schema: &str) -> Self {
        self.child(
            schema,
            schema.to_string(),
            NodeKind::Schema {
                database: database.to_string(),
                schema: schema.to_string(),
            },
        )
    }

    pub fn group(&self, group: ObjectGroup, count: usize) -> Self {
        self.child(group.slug(), group.label(), NodeKind::Group { count })
    }

    pub fn object(&self, database: &str, schema: &str, object: &DbObject) -> Self {
        let kind = if object.kind.is_relation() {
            NodeKind::Relation {
                database: database.to_string(),
                schema: schema.to_string(),
                name: object.name.clone(),
                kind: object.kind,
            }
        } else {
            NodeKind::Routine {
                kind: object.kind,
                signature: object.signature.clone(),
            }
        };
        let segment = match &object.signature {
            Some(signature) => format!("{}({signature})", object.name),
            None => object.name.clone(),
        };
        self.child(&segment, object.name.clone(), kind)
    }

    pub fn column(&self, column: &ColumnInfo) -> Self {
        self.child(&column.name, column.name.clone(), NodeKind::Column { column: column.clone() })
    }

    pub fn is_expandable(&self) -> bool {
        !matches!(self.kind, NodeKind::Routine { .. } | NodeKind::Column { .. })
    }

    pub fn database_and_schema(&self) -> Option<(String, String)> {
        match &self.kind {
            NodeKind::Schema { database, schema } => Some((database.clone(), schema.clone())),
            NodeKind::Database { database } => Some((database.clone(), database.clone())),
            _ => None,
        }
    }
}

pub enum Children {
    Loading,
    Loaded(Vec<Node>),
    Failed(SharedString),
}

pub enum SessionState {
    Connecting,
    Connected {
        session: Arc<dyn DatabaseSession>,
        server: ServerInfo,
        tunnel: Option<Arc<net::Tunnel>>,
    },
    Failed(SharedString),
}

impl SessionState {
    pub fn session(&self) -> Option<Arc<dyn DatabaseSession>> {
        match self {
            SessionState::Connected { session, .. } => Some(session.clone()),
            _ => None,
        }
    }
}

pub fn group_objects(parent: &Node, database: &str, schema: &str, objects: &[DbObject]) -> Vec<(Node, Vec<Node>)> {
    ObjectGroup::ALL
        .into_iter()
        .filter_map(|group| {
            let members: Vec<&DbObject> = objects.iter().filter(|object| group.contains(object.kind)).collect();
            if members.is_empty() && group != ObjectGroup::Tables {
                return None;
            }
            let group_node = parent.group(group, members.len());
            let children = members
                .into_iter()
                .map(|object| group_node.object(database, schema, object))
                .collect();
            Some((group_node, children))
        })
        .collect()
}
