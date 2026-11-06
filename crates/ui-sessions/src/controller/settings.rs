//! Typed settings intent dispatch. Backend owns selection, reads and deadlines.
use super::{AppContext, SessionController, SessionId};

impl SessionController {
    pub(crate) fn settings_intent<C: AppContext>(
        &mut self,
        id: &SessionId,
        intent: octarium_api::commands::SettingsIntent,
        cx: &mut C,
    ) {
        self.backend_settings(id, intent, cx);
    }
}
