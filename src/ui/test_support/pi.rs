use crate::domain::{RuntimeState, SessionId, SessionSummary};
use std::path::PathBuf;

/// Identity-only summary used by controller and resource state-machine tests.
pub(in crate::ui) fn session_summary(id: &str) -> SessionSummary {
    SessionSummary {
        id: SessionId::new(id),
        session_file: None,
        workspace_root: PathBuf::from("/workspace"),
        name: None,
        first_message: None,
        name_display: None,
        last_activity: 0,
        runtime_state: RuntimeState::Idle,
        unread_activity: false,
    }
}
