//! Session-scoped admission notices; Backend owns runtime/history projection.
use super::{AppContext, SessionController, SessionId};

impl SessionController {
    pub(super) fn diagnostic<C: AppContext>(&self, id: &SessionId, message: String, cx: &mut C) {
        if let Some(panel) = self.panel(id) {
            panel.update(cx, |panel, cx| panel.show_command_failure(message, cx));
        }
    }
}
