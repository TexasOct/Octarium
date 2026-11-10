//! Session-scoped admission notices; Backend owns runtime/history projection.
use super::{SessionController, SessionId};
use crate::host::{SessionHost, SessionPanelPort};

impl<H: SessionHost + 'static> SessionController<H> {
    pub(super) fn diagnostic(&self, id: &SessionId, message: String) {
        if let Some(panel) = self.panel(id) {
            panel.show_command_failure(&message);
        }
    }
}
