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
        let rows: Vec<_> = sessions
            .iter()
            .map(|row| (&row.key, row.incarnation))
            .collect();
        octarium_ui_sessions::tab::RenameCapture {
            request: self.request,
            service: self.service.clone(),
            session: self.session.clone(),
            opening_incarnation: self.opening_incarnation,
            agent: self.agent.clone(),
        }
        .is_current(request, scope, &rows, settings_agent)
    }
}

impl SessionCapture {
    pub(crate) fn validate_title(name: &str) -> bool {
        octarium_ui_sessions::tab::validate_session_title(name).is_ok()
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
