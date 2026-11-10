//! Typed settings intent dispatch. Backend owns selection, reads and deadlines.
use super::{SessionController, SessionId};
use crate::host::SessionHost;

impl<H: SessionHost + 'static> SessionController<H> {
    pub(crate) fn settings_intent(
        &mut self,
        id: &SessionId,
        intent: octarium_api::commands::SettingsIntent,
    ) {
        self.backend_settings(id, intent);
    }
}
