//! The published facts one retained composer needs, not a second app model.

use octarium_api::{ServiceId, WorkspaceKey};
use octarium_ui_sessions::{composer::state::ComposerModel, row::SessionRow};

use super::{HostId, Model};

#[derive(Clone, PartialEq)]
pub(crate) struct HostModel {
    request: u64,
    connected: bool,
    pub(crate) selected: Option<WorkspaceKey>,
    service: Option<ServiceId>,
    permission_submission: u64,
    pub(crate) error: Option<String>,
    pub(crate) sessions: Vec<SessionRow>,
}

impl HostModel {
    pub(super) fn project(published: &Model, id: &HostId, retired: bool) -> Self {
        let in_scope = !retired && published.selected.as_ref() == Some(&id.key.workspace);
        Self {
            request: published.request,
            connected: published.connected,
            selected: published.selected.clone(),
            service: published.service.clone(),
            permission_submission: published.watermarks.permission,
            error: published.error.clone(),
            // Filter while borrowing: unrelated rows, files, Git and registry
            // payloads are never cloned or retained by this host.
            sessions: published
                .sessions
                .iter()
                .filter(|row| in_scope && row.key == id.key && row.incarnation == id.incarnation)
                .cloned()
                .collect(),
        }
    }
}

impl ComposerModel for HostModel {
    fn request(&self) -> u64 {
        self.request
    }

    fn connected(&self) -> bool {
        self.connected
    }

    fn workspace(&self) -> Option<&WorkspaceKey> {
        self.selected.as_ref()
    }

    fn service(&self) -> Option<&ServiceId> {
        self.service.as_ref()
    }

    fn sessions(&self) -> &[SessionRow] {
        &self.sessions
    }

    fn permission_submission(&self) -> u64 {
        self.permission_submission
    }

    fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }
}

#[cfg(test)]
mod tests;
