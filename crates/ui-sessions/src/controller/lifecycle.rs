//! Exact close intents use Backend preparations and original receipts.
use super::{
    AppContext, CloseRequest, CommandFeedback, Instant, SessionController, SessionId, StopDirective,
};

impl SessionController {
    pub(crate) fn request_close<C: AppContext>(
        &mut self,
        id: &SessionId,
        now: Instant,
        cx: &mut C,
    ) -> Option<CloseRequest> {
        self.request_backend_close(id, now, None, false, cx)
    }
    pub(crate) fn request_close_until<C: AppContext>(
        &mut self,
        id: &SessionId,
        now: Instant,
        lifecycle_deadline: Option<Instant>,
        cx: &mut C,
    ) -> Option<CloseRequest> {
        self.request_backend_close(id, now, lifecycle_deadline, false, cx)
    }
    pub(crate) fn prepare_native_close<C: AppContext>(
        &mut self,
        id: &SessionId,
        now: Instant,
        deadline: Instant,
        cx: &mut C,
    ) -> Option<CloseRequest> {
        self.request_backend_close(id, now, Some(deadline), true, cx)
    }
    pub(crate) fn cancel_close<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) -> bool {
        self.backend_close_key(id)
            .is_some_and(|key| self.cancel_close_intent(&key, cx))
    }
    pub(crate) fn confirm_stop_and_close<C: AppContext>(
        &mut self,
        id: &SessionId,
        now: Instant,
        cx: &mut C,
    ) -> Result<StopDirective, CommandFeedback> {
        let key = self.backend_close_key(id).ok_or(CommandFeedback::NotOpen)?;
        self.commit_close_intent(&key, now, cx)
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
