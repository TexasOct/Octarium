//! Original queue observers and semantic phases. Transport receipts stay in the host.
use std::time::{Duration, Instant};

use minipi_api::identity::{RequestId, RuntimeLease, SessionKey};
use minipi_api::requests::RequestPhase;
use minipi_api::{
    BackendError, Command, CommandResult, ErrorCode, QueueControlKind, QueueControlReceipt,
    QueuedText,
};

use super::{CommandCompletion, LocalBackendWorker, RetainedOutcome};
use crate::domain::SessionId;
use crate::pi::protocol::{RpcResponse, decode_cleared_queue};
use crate::sessions::resource::ClosePhase;
use crate::sessions::runtime::host::PendingCommand;
use crate::sessions::service::RuntimeAdapter;

pub(super) const QUEUE_TIMEOUT: Duration = Duration::from_secs(30);

pub(super) struct PendingQueueControl {
    lease: RuntimeLease,
    kind: QueueControlKind,
    operation: RequestId,
    pub(super) deadline: Instant,
    epoch: Option<u64>,
    clear: Option<Result<QueuedText, BackendError>>,
    abort: Option<Result<(), BackendError>>,
    observers: Vec<CommandCompletion>,
}

fn queue_error(key: &SessionKey, code: ErrorCode, detail: impl Into<String>) -> BackendError {
    let mut error = BackendError::new(code, detail);
    error.resource = Some(Box::new(minipi_api::identity::ResourceKey::Session(
        key.clone(),
    )));
    error
}

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(super) fn pending_queue_outcome(&self, request: &RequestId) -> Option<RetainedOutcome> {
        self.state
            .queue_controls
            .values()
            .any(|slot| slot.observers.iter().any(|o| o.id() == request))
            .then_some(RetainedOutcome::Pending(RequestPhase::DownstreamAccepted))
    }

    /// Block competing mutations before their existing admission owners act.
    pub(super) fn queue_mutation_guard(&self, command: &Command) -> Result<(), BackendError> {
        let key = match command {
            Command::ClearQueue { .. } | Command::StopWork { .. } => return Ok(()),
            Command::OpenSession { session }
            | Command::Prompt { session, .. }
            | Command::PromptWithImages { session, .. }
            | Command::RenameSession { session, .. }
            | Command::Settings { session, .. }
            | Command::PrepareSessionClose { session }
            | Command::PrepareSessionCloseAt { session, .. }
            | Command::PrepareSessionCloseAtBy { session, .. }
            | Command::ArchiveSession { session, .. }
            | Command::RestoreSession { session } => Some(session),
            Command::ReleaseSession { lease } | Command::RespondToExtension { lease, .. } => {
                Some(&lease.session)
            }
            Command::PrepareWorkspaceRelease { workspace }
            | Command::PrepareWorkspaceReleaseBy { workspace, .. }
            | Command::RemoveWorkspace { workspace }
            | Command::CreateSession { workspace } => self
                .state
                .queue_controls
                .values()
                .find(|s| s.lease.session.workspace == *workspace)
                .map(|s| &s.lease.session),
            Command::CommitSessionClose { token } | Command::CancelSessionClose { token } => self
                .state
                .session_closes
                .get(&token.sequence)
                .map(|p| &p.session),
            Command::CommitWorkspaceRelease { token }
            | Command::ApproveWorkspaceRelease { token, .. }
            | Command::CancelWorkspaceRelease { token } => self
                .state
                .workspace_releases
                .get(&token.sequence)
                .and_then(|p| {
                    self.state
                        .queue_controls
                        .values()
                        .find(|s| s.lease.session.workspace == p.workspace)
                        .map(|s| &s.lease.session)
                }),
            Command::UpdateWorkspace { .. }
            | Command::RemoveProject { .. }
            | Command::UpdateProject { .. } => self
                .state
                .queue_controls
                .values()
                .next()
                .map(|s| &s.lease.session),
            _ => None,
        };
        if let Some(key) = key
            && self
                .state
                .queue_controls
                .get(&key.session)
                .is_some_and(|s| s.lease.session == *key)
        {
            return Err(queue_error(
                key,
                ErrorCode::Busy,
                "queue control owns this session",
            ));
        }
        Ok(())
    }

    pub(super) fn admit_queue_command(
        &mut self,
        command: &Command,
        completion: CommandCompletion,
    ) -> bool {
        let (lease, kind) = match command {
            Command::ClearQueue { lease } => (lease.clone(), QueueControlKind::ClearQueue),
            Command::StopWork { lease } => (lease.clone(), QueueControlKind::StopWork),
            _ => return false,
        };
        if let Err(error) = self.begin_queue_control(lease, kind, completion.clone()) {
            self.finish_queue_observer(completion, Err(error));
        }
        true
    }

    fn begin_queue_control(
        &mut self,
        lease: RuntimeLease,
        kind: QueueControlKind,
        completion: CommandCompletion,
    ) -> Result<(), BackendError> {
        self.validate_lease(&lease)?;
        let key = &lease.session;
        if self
            .state
            .queue_controls
            .values()
            .map(|s| s.observers.len())
            .sum::<usize>()
            >= super::OUTCOME_CAPACITY
        {
            return Err(queue_error(
                key,
                ErrorCode::Busy,
                "queue observer capacity reached",
            ));
        }
        if let Some(slot) = self.state.queue_controls.get_mut(&key.session) {
            if slot.lease != lease || slot.kind != kind {
                return Err(queue_error(
                    key,
                    ErrorCode::Busy,
                    "a different queue operation is pending",
                ));
            }
            let _ = completion.downstream_accepted();
            slot.observers.push(completion);
            return Ok(());
        }
        self.queue_lifecycle(
            &lease,
            self.state.opening.open_epochs.get(&key.session).copied(),
        )?;
        let resource = self
            .state
            .sessions
            .get(&key.session)
            .expect("validated open");
        if resource.settings.operation.is_some() || self.state.prompts.contains_key(&key.session) {
            return Err(queue_error(
                key,
                ErrorCode::Busy,
                "prompt or settings operation is pending",
            ));
        }
        let deadline = Instant::now() + QUEUE_TIMEOUT;
        self.state
            .runtime
            .send_queue_phase(&lease, false, deadline)
            .map_err(|mut error| {
                error.resource = Some(Box::new(minipi_api::identity::ResourceKey::Session(
                    key.clone(),
                )));
                error
            })?;
        let _ = completion.downstream_accepted();
        self.state.queue_controls.insert(
            key.session.clone(),
            PendingQueueControl {
                epoch: self.state.opening.open_epochs.get(&key.session).copied(),
                lease,
                kind,
                operation: completion.id().clone(),
                deadline,
                clear: None,
                abort: None,
                observers: vec![completion],
            },
        );
        Ok(())
    }

    fn queue_lifecycle(
        &self,
        lease: &RuntimeLease,
        epoch: Option<u64>,
    ) -> Result<(), BackendError> {
        self.validate_lease(lease)?;
        let key = &lease.session;
        let resource = self
            .state
            .sessions
            .get(&key.session)
            .ok_or_else(|| queue_error(key, ErrorCode::NotOpen, "session ownership ended"))?;
        if self.state.opening.open_epochs.get(&key.session).copied() != epoch {
            return Err(queue_error(
                key,
                ErrorCode::StaleRevision,
                "session opening changed",
            ));
        }
        if !matches!(resource.close_phase(), ClosePhase::Open)
            || resource.workspace_switch_prepared()
            || self.opening_workspace_prepared(&key.workspace)
            || self
                .state
                .session_closes
                .values()
                .any(|p| p.session == *key)
        {
            return Err(queue_error(
                key,
                ErrorCode::Busy,
                "session close or release is prepared",
            ));
        }
        self.state
            .runtime
            .validate_queue_lifecycle(lease)
            .map_err(|mut error| {
                error.resource = Some(Box::new(minipi_api::identity::ResourceKey::Session(
                    key.clone(),
                )));
                error
            })?;
        Ok(())
    }

    /// Called with the one consumed host receipt after session/generation routing.
    pub(super) fn project_queue_response(
        &mut self,
        id: &SessionId,
        generation: u64,
        receipt: PendingCommand,
        response: RpcResponse,
    ) {
        let Some(mut slot) = self.state.queue_controls.remove(id) else {
            return;
        };
        if slot.lease.generation != generation || slot.deadline != receipt.deadline {
            self.state.queue_controls.insert(id.clone(), slot);
            return;
        }
        let now = Instant::now();
        if now >= slot.deadline {
            self.fail_queue_control(
                slot,
                ErrorCode::DeadlineExceeded,
                "queue operation deadline exceeded",
            );
            return;
        }
        let rejection = || {
            queue_error(
                &slot.lease.session,
                ErrorCode::Rejected,
                response
                    .error
                    .clone()
                    .unwrap_or_else(|| "Pi rejected queue control".into()),
            )
        };
        match receipt.kind.as_str() {
            "clear_queue" if slot.clear.is_none() => {
                slot.clear = Some(if response.success {
                    let text =
                        decode_cleared_queue(response.data.unwrap_or(serde_json::Value::Null));
                    let (steering_images, follow_up_images) = self
                        .state
                        .runtime
                        .cleared_prompt_images(id, &text.steering, &text.follow_up);
                    Ok(QueuedText {
                        steering: text.steering,
                        follow_up: text.follow_up,
                        steering_images,
                        follow_up_images,
                    })
                } else {
                    Err(rejection())
                });
                if slot.kind == QueueControlKind::StopWork {
                    if let Err(error) = self.queue_lifecycle(&slot.lease, slot.epoch) {
                        slot.abort = Some(Err(error));
                        self.finish_queue_control(slot);
                        return;
                    }
                    if let Err(mut error) =
                        self.state
                            .runtime
                            .send_queue_phase(&slot.lease, true, slot.deadline)
                    {
                        error.resource = Some(Box::new(
                            minipi_api::identity::ResourceKey::Session(slot.lease.session.clone()),
                        ));
                        slot.abort = Some(Err(error));
                        self.finish_queue_control(slot);
                    } else {
                        self.state.queue_controls.insert(id.clone(), slot);
                    }
                } else {
                    self.finish_queue_control(slot);
                }
            }
            "abort" if slot.clear.is_some() && slot.kind == QueueControlKind::StopWork => {
                if let Err(error) = self.queue_lifecycle(&slot.lease, slot.epoch) {
                    self.fail_queue_with_error(slot, error);
                    return;
                }
                slot.abort = Some(if response.success {
                    Ok(())
                } else {
                    Err(rejection())
                });
                self.finish_queue_control(slot);
            }
            _ => {
                self.state.queue_controls.insert(id.clone(), slot);
            }
        }
    }

    pub(super) fn advance_queue_controls(&mut self, now: Instant) {
        let ids: Vec<_> = self.state.queue_controls.keys().cloned().collect();
        for id in ids {
            let slot = &self.state.queue_controls[&id];
            let error = if now >= slot.deadline {
                Some(queue_error(
                    &slot.lease.session,
                    ErrorCode::DeadlineExceeded,
                    "queue operation deadline exceeded",
                ))
            } else {
                self.queue_lifecycle(&slot.lease, slot.epoch).err()
            };
            if let Some(error) = error {
                let slot = self
                    .state
                    .queue_controls
                    .remove(&id)
                    .expect("pending queue ownership");
                self.fail_queue_with_error(slot, error);
            }
        }
    }

    fn fail_queue_control(&mut self, slot: PendingQueueControl, code: ErrorCode, detail: &str) {
        let error = queue_error(&slot.lease.session, code, detail);
        self.fail_queue_with_error(slot, error);
    }

    fn fail_queue_with_error(&mut self, mut slot: PendingQueueControl, error: BackendError) {
        if slot.clear.is_none() {
            slot.clear = Some(Err(error));
        } else if slot.kind == QueueControlKind::StopWork {
            slot.abort = Some(Err(error));
        }
        self.finish_queue_control(slot);
    }

    fn finish_queue_control(&mut self, slot: PendingQueueControl) {
        self.state
            .runtime
            .finish_queue_control(&slot.lease, slot.deadline);
        for observer in slot.observers {
            let receipt = QueueControlReceipt {
                kind: slot.kind,
                lease: slot.lease.clone(),
                request: observer.id().clone(),
                operation: slot.operation.clone(),
                clear: slot.clear.clone().expect("terminal clear phase"),
                abort: slot.abort.clone(),
            };
            self.finish_queue_observer(observer, Ok(CommandResult::QueueControlled(receipt)));
        }
    }

    fn finish_queue_observer(
        &mut self,
        observer: CommandCompletion,
        result: Result<CommandResult, BackendError>,
    ) {
        let _ = observer.complete(result.clone());
        self.state.retain(
            observer.id().clone(),
            RetainedOutcome::Command(result.map(Box::new)),
        );
        self.state
            .queue_terminal_order
            .push_back(observer.id().clone());
        while self.state.queue_terminal_order.len() > super::OUTCOME_CAPACITY {
            let expired = self
                .state
                .queue_terminal_order
                .pop_front()
                .expect("terminal queue ID");
            self.inner
                .command_completions
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&expired);
            self.state.retain(expired, RetainedOutcome::Expired);
        }
    }
}
