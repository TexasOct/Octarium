//! Session title operations need a live, identity-matched native session.
use octarium_api::{Command, ServiceId, SessionKey, WorkspaceKey};
use octarium_ui_sessions::row::SessionRow;

/// Captured from the current observed row, not the currently selected tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionCapture {
    pub(crate) request: u64,
    pub(crate) service: ServiceId,
    pub(crate) session: SessionKey,
    pub(crate) opening_incarnation: u64,
    pub(crate) agent: String,
}
impl SessionCapture {
    pub(crate) fn current(
        &self,
        request: u64,
        scope: Option<(&ServiceId, &WorkspaceKey)>,
        sessions: &[SessionRow],
        settings_agent: Option<&str>,
    ) -> bool {
        request == self.request
            && scope == Some((&self.service, &self.session.workspace))
            && self.service.backend == self.session.workspace.backend
            && sessions
                .iter()
                .filter(|row| row.key == self.session)
                .count()
                == 1
            && sessions.iter().any(|row| {
                row.key == self.session && row.incarnation == Some(self.opening_incarnation)
            })
            && matches!(self.agent.as_str(), "pi" | "codex" | "claude")
            && settings_agent == Some(self.agent.as_str())
    }
}

impl SessionCapture {
    pub(crate) fn validate_title(name: &str) -> bool {
        !name.is_empty() && name.trim() == name
    }
    pub(crate) fn rename(self, name: String) -> Result<Command, String> {
        if !Self::validate_title(&name) {
            return Err("Use a nonempty session name".into());
        }
        Ok(Command::RenameSession {
            session: self.session,
            name,
            expected_service: self.service,
            expected_opening_incarnation: self.opening_incarnation,
        })
    }
}
