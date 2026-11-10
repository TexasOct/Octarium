//! Retained panel creation; Backend owns history and offline settings loading.
use super::{OpenResult, OwnedSession, SessionController, SessionSummary};
use crate::{
    host::{SessionHost, SessionPanelPort},
    resource::SessionResource,
};

impl<H: SessionHost + 'static> SessionController<H> {
    /// Retains a dock-managed session without overriding its group's activation.
    pub(crate) fn open_retained(&mut self, summary: SessionSummary) -> OpenResult {
        self.open_retained_initialized(summary, None)
    }

    pub(crate) fn open_retained_initialized(
        &mut self,
        summary: SessionSummary,
        initial: Option<octarium_api::commands::SessionInitialState>,
    ) -> OpenResult {
        self.retain_initialized(summary, initial, false)
    }

    pub(crate) fn restore_retained(
        &mut self,
        summary: SessionSummary,
        initial: Option<octarium_api::commands::SessionInitialState>,
        scope: Option<octarium_logging::LogScope>,
    ) -> OpenResult {
        if let Some(scope) = scope {
            self.begin_restore_logging(scope);
        }
        self.retain_initialized(summary, initial, true)
    }

    fn retain_initialized(
        &mut self,
        summary: SessionSummary,
        initial: Option<octarium_api::commands::SessionInitialState>,
        restoring: bool,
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
            let resource = self.host.create_resource(|slot| {
                let mut resource = SessionResource::new(summary);
                if self.draft_persistence.is_some() {
                    resource.begin_draft_loading();
                }
                *slot = resource;
            });
            let locale = self.locale;
            let panel = self.host.create_panel(|panel| panel.set_locale(locale));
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
            self.drive_draft_persistence(std::time::Instant::now());
            self.open_backend_session(&id);
            OpenResult::Opened
        }
    }
}
