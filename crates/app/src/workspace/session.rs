use gpui::{Context, Window};
use serde::{Deserialize, Serialize};

use super::Workspace;
use super::tabs::TabKind;
use crate::app_state;
use crate::query::QueryTabState;

const SESSION_KEY: &str = "workspace.session";

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct SavedSession {
    query_tabs: Vec<QueryTabState>,
    active_query: Option<usize>,
}

impl Workspace {
    pub(super) fn save_session(&self, cx: &mut Context<Self>) {
        let mut session = SavedSession::default();
        for (index, tab) in self.tabs.iter().enumerate() {
            if let TabKind::Query { view, .. } = &tab.kind {
                if index == self.active_tab {
                    session.active_query = Some(session.query_tabs.len());
                }
                session.query_tabs.push(view.read(cx).session_state(cx));
            }
        }
        match serde_json::to_string(&session) {
            Ok(json) => app_state::save_value_now(cx, SESSION_KEY, &json),
            Err(error) => tracing::warn!("could not encode the session: {error}"),
        }
    }

    pub(super) fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = app_state::load_value(cx, SESSION_KEY).and_then(|json| serde_json::from_str::<SavedSession>(&json).ok()) else {
            return;
        };
        if session.query_tabs.is_empty() {
            return;
        }
        self.tabs.retain(|tab| !matches!(tab.kind, TabKind::Welcome));
        let first_restored = self.tabs.len();
        for state in session.query_tabs {
            self.open_query(Some(state.title.into()), state.connection_id, state.sql, state.database, state.saved_query_id, false, window, cx);
        }
        let active = first_restored + session.active_query.unwrap_or(0);
        self.active_tab = active.min(self.tabs.len().saturating_sub(1));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_round_trips_through_json() {
        let session = SavedSession {
            query_tabs: vec![QueryTabState {
                title: "Orders".into(),
                sql: "select 1".into(),
                connection_id: Some("abc".into()),
                database: Some("shop".into()),
                saved_query_id: None,
            }],
            active_query: Some(0),
        };
        let json = serde_json::to_string(&session).unwrap();
        assert_eq!(serde_json::from_str::<SavedSession>(&json).unwrap(), session);
        assert!(serde_json::from_str::<SavedSession>("{\"query_tabs\":[]}").unwrap().query_tabs.is_empty());
    }
}
