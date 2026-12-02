//! Session title operations target the current retained session in the daemon.
use octarium_api::{Command, ServiceId, SessionKey, WorkspaceKey};
use octarium_ui_sessions::row::SessionRow;

/// Captured from the current observed row, not the currently selected tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionCapture {
    pub(crate) request: u64,
    pub(crate) service: ServiceId,
    pub(crate) session: SessionKey,
    pub(crate) opening_incarnation: u64,
}
impl SessionCapture {
    pub(crate) fn current(
        &self,
        request: u64,
        scope: Option<(&ServiceId, &WorkspaceKey)>,
        sessions: &[SessionRow],
    ) -> bool {
        let mut matching = sessions.iter().filter(|row| row.key == self.session);
        request == self.request
            && scope == Some((&self.service, &self.session.workspace))
            && self.service.backend == self.session.workspace.backend
            && matching
                .next()
                .is_some_and(|row| row.incarnation == Some(self.opening_incarnation))
            && matching.next().is_none()
    }
}

impl SessionCapture {
    pub(crate) fn validate_title(name: &str) -> bool {
        octarium_ui_sessions::tab::validate_session_title(name).is_ok()
            && name.len() <= 256
            && !name.chars().any(char::is_control)
    }
    pub(crate) fn rename(self, name: String) -> Result<Command, String> {
        if !Self::validate_title(&name) {
            return Err("Invalid session title".into());
        }
        Ok(Command::SetSessionTitle {
            session: self.session,
            name: Some(name),
        })
    }
}
