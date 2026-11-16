//! Deferred history admission owns its lease/deadline independently of settings.
use std::time::{Duration, Instant};

use octarium_agent_protocol::SessionIntent;
use octarium_api::{BackendError, ErrorCode, identity::RuntimeLease};

use crate::{
    LocalBackendWorker,
    domain::{RuntimeState, SessionId},
    sessions::{
        resource::ClosePhase,
        service::{CommandAttemptError, ExecutionFeedback, RuntimeAdapter},
    },
};

pub(in crate::backend) struct DeferredHistoryRead {
    lease: RuntimeLease,
    context: u64,
    deadline: Instant,
    command: SessionIntent,
}

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(in crate::backend) fn send_history_read(
        &mut self,
        id: &SessionId,
        command: SessionIntent,
    ) -> Result<(), BackendError> {
        debug_assert!(matches!(command, SessionIntent::ReadHistory { .. }));
        let lease = self.state.services.runtime.lease(id).ok_or_else(|| {
            BackendError::new(
                ErrorCode::NotRunning,
                "Agent runtime ended before history read",
            )
        })?;
        let context = self
            .state
            .sessions
            .sessions
            .get(id)
            .ok_or_else(|| {
                BackendError::new(ErrorCode::NotOpen, "Session ended before history read")
            })?
            .settings
            .context;
        match self
            .state
            .services
            .runtime
            .try_send_command(id, command.clone())
        {
            Ok(receipt) => {
                self.note_prompt_bootstrap_history(id, context, &receipt, &command);
                Ok(())
            }
            Err(CommandAttemptError::MutexWouldBlock) => {
                // Repeated contention must not renew the original admission deadline.
                self.state
                    .history
                    .deferred_history_reads
                    .entry(id.clone())
                    .or_insert(DeferredHistoryRead {
                        lease,
                        context,
                        deadline: Instant::now() + Duration::from_secs(30),
                        command,
                    });
                Ok(())
            }
            Err(CommandAttemptError::Refused(feedback)) => {
                self.refuse_history_read(id, context, feedback)
            }
        }
    }

    fn refuse_history_read(
        &mut self,
        id: &SessionId,
        context: u64,
        feedback: ExecutionFeedback,
    ) -> Result<(), BackendError> {
        let detail = format!("Could not read agent history: {feedback:?}");
        let current = self
            .state
            .sessions
            .sessions
            .get(id)
            .is_some_and(|r| r.settings.context == context);
        self.fail_history_projection(id, current, &detail);
        self.finish_failed_history_read(id);
        Err(BackendError::new(
            if feedback == ExecutionFeedback::Busy {
                ErrorCode::Busy
            } else {
                ErrorCode::ReadFailed
            },
            detail,
        ))
    }

    fn finish_failed_history_read(&mut self, id: &SessionId) {
        self.state.history.history_recovery.remove(id);
        // A newer attachment/explicit refresh may be waiting behind this read.
        // End the failed owner first, then admit that independent obligation.
        if self.state.history.history_refresh.remove(id) {
            self.refresh_settings_history(id);
        }
    }

    pub(in crate::backend) fn advance_history_reads(
        &mut self,
        now: Instant,
        changed: &mut Vec<SessionId>,
    ) {
        for (id, read) in std::mem::take(&mut self.state.history.deferred_history_reads) {
            let current = self
                .state
                .services
                .runtime
                .validate_lease(&read.lease)
                .is_ok()
                && self.state.services.runtime.extension_lifecycle_open(&id)
                && !self.state.services.runtime.retirement_started()
                && self.state.sessions.get(&id).is_some_and(|resource| {
                    resource.runtime_generation() == Some(read.lease.generation)
                        && matches!(resource.close_phase(), ClosePhase::Open)
                        && !matches!(resource.runtime_state(), RuntimeState::Crashed { .. })
                        && !resource.workspace_switch_prepared()
                });
            if !current {
                self.state.history.history_refresh.remove(&id);
                self.state.history.history_recovery.remove(&id);
                continue;
            }
            if now >= read.deadline {
                let current_context =
                    self.state.sessions.sessions[&id].settings.context == read.context;
                self.fail_history_projection(&id, current_context, "Agent history timed out");
                self.finish_failed_history_read(&id);
                if !changed.contains(&id) {
                    changed.push(id);
                }
                continue;
            }
            match self
                .state
                .services
                .runtime
                .try_send_command(&id, read.command.clone())
            {
                Ok(receipt) => {
                    let context = self.state.sessions.sessions[&id].settings.context;
                    self.note_prompt_bootstrap_history(&id, context, &receipt, &read.command);
                }
                Err(CommandAttemptError::MutexWouldBlock) => {
                    self.state.history.deferred_history_reads.insert(id, read);
                }
                Err(CommandAttemptError::Refused(feedback)) => {
                    let _ = self.refuse_history_read(&id, read.context, feedback);
                    if !changed.contains(&id) {
                        changed.push(id);
                    }
                }
            }
        }
    }
}
