//! Retained panel creation; Backend owns history and offline settings loading.
use super::{AppContext, OpenResult, OwnedSession, SessionController, SessionSummary, Window};
use crate::{panel::SessionPanel, resource::SessionResource};

impl SessionController {
    /// Retains a dock-managed session without overriding its group's activation.
    pub(crate) fn open_retained<C: AppContext>(
        &mut self,
        summary: SessionSummary,
        window: &mut Window,
        cx: &mut C,
    ) -> OpenResult {
        self.open_retained_initialized(summary, None, window, cx)
    }

    pub(crate) fn open_retained_initialized<C: AppContext>(
        &mut self,
        summary: SessionSummary,
        initial: Option<minipi_api::commands::SessionInitialState>,
        window: &mut Window,
        cx: &mut C,
    ) -> OpenResult {
        let id = summary.id.clone();
        if self.sessions.contains_key(&id) {
            OpenResult::Focused
        } else {
            self.next_load_token += 1;
            let open_token = self.next_load_token;
            let resource = cx.new(|_| SessionResource::new(summary));
            let panel = cx.new(|cx| {
                let mut panel = SessionPanel::new(id.clone(), resource.clone(), window, cx);
                panel.set_locale(self.locale, window, cx);
                panel
            });
            self.sessions.insert(
                id.clone(),
                OwnedSession {
                    resource,
                    panel,
                    feedback: None,
                    open_token,
                    initial_state: initial,
                    history_loading: false,
                    history_loaded: false,
                },
            );
            self.open_backend_session(&id, cx);
            OpenResult::Opened
        }
    }
}
