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
        initial: Option<octarium_api::commands::SessionInitialState>,
        window: &mut Window,
        cx: &mut C,
    ) -> OpenResult {
        self.retain_initialized(summary, initial, false, window, cx)
    }

    pub(crate) fn restore_retained<C: AppContext>(
        &mut self,
        summary: SessionSummary,
        initial: Option<octarium_api::commands::SessionInitialState>,
        scope: Option<octarium_logging::LogScope>,
        window: &mut Window,
        cx: &mut C,
    ) -> OpenResult {
        if let Some(scope) = scope {
            self.begin_restore_logging(scope);
        }
        self.retain_initialized(summary, initial, true, window, cx)
    }

    fn retain_initialized<C: AppContext>(
        &mut self,
        summary: SessionSummary,
        initial: Option<octarium_api::commands::SessionInitialState>,
        restoring: bool,
        window: &mut Window,
        cx: &mut C,
    ) -> OpenResult {
        let id = summary.id.clone();
        if self.sessions.contains_key(&id) {
            OpenResult::Focused
        } else {
            self.next_load_token += 1;
            let open_token = self.next_load_token;
            let open_log_scope = restoring
                .then(|| self.register_restore_open(&id, open_token))
                .flatten();
            let opening_source = self
                .typed_client
                .as_ref()
                .map_or(Ok(None), |client| client.discovered_source(&summary))
                .map(|source| {
                    source.unwrap_or_else(|| {
                        summary
                            .session_file
                            .clone()
                            .map(octarium_api::commands::SessionOpenSource::SavedFile)
                            .unwrap_or(octarium_api::commands::SessionOpenSource::Pathless)
                    })
                });
            let opening_workspace_root = summary.workspace_root.clone();
            let resource = cx.new(|_| {
                let mut resource = SessionResource::new(summary);
                if self.draft_persistence.is_some() {
                    resource.begin_draft_loading();
                }
                resource
            });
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
                    opening_source,
                    opening_workspace_root,
                    history_loading: false,
                    history_loaded: false,
                    open_log_scope,
                },
            );
            self.begin_draft_loading(&id, open_token);
            self.drive_draft_persistence(std::time::Instant::now(), cx);
            self.open_backend_session(&id, cx);
            OpenResult::Opened
        }
    }
}
