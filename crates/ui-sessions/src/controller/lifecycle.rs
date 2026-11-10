//! Exact close intents use Backend preparations and original receipts.
use super::{CloseRequest, CommandFeedback, Instant, SessionController, SessionId, StopDirective};
use crate::host::SessionHost;

impl<H: SessionHost + 'static> SessionController<H> {
    pub(crate) fn request_close(&mut self, id: &SessionId, now: Instant) -> Option<CloseRequest> {
        self.request_backend_close(id, now, None, false)
    }
    pub(crate) fn request_close_until(
        &mut self,
        id: &SessionId,
        now: Instant,
        lifecycle_deadline: Option<Instant>,
    ) -> Option<CloseRequest> {
        self.request_backend_close(id, now, lifecycle_deadline, false)
    }
    pub(crate) fn prepare_native_close(
        &mut self,
        id: &SessionId,
        now: Instant,
        deadline: Instant,
    ) -> Option<CloseRequest> {
        self.request_backend_close(id, now, Some(deadline), true)
    }
    pub(crate) fn cancel_close(&mut self, id: &SessionId) -> bool {
        self.backend_close_key(id)
            .is_some_and(|key| self.cancel_close_intent(&key))
    }
    pub(crate) fn confirm_stop_and_close(
        &mut self,
        id: &SessionId,
        now: Instant,
    ) -> Result<StopDirective, CommandFeedback> {
        let key = self.backend_close_key(id).ok_or(CommandFeedback::NotOpen)?;
        self.commit_close_intent(&key, now)
    }
    pub(super) fn remove_closed(&mut self, id: &SessionId) {
        self.invalidate_inspection(id);
        self.forget_draft_state(id);
        // Recovery custody is workspace-scoped, including claims whose replies
        // have not arrived. Revoke before dropping a session; surviving sessions
        // rediscover under a fresh consumer and retain their local import proof.
        if let Some(client) = &mut self.typed_client {
            client.withdraw_recovery();
        }
        self.synchronize_recovery_custody();
        if let Some(authority) = self.backend_authority.as_mut() {
            authority.forget_session(id);
        }
        if let Some(owned) = self.sessions.remove(id) {
            self.observe_restore_open(
                id,
                owned.open_token,
                super::restoration::RestoreOutcome::Abandoned,
            );
        }
        if self.focused.as_ref() == Some(id) {
            self.focused = None;
        }
    }
}
