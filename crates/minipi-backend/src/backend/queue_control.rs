//! Original queue observers and semantic phases. Transport receipts stay in the host.
use crate::sessions::runtime::host::AcceptedPrompt;
use crate::sessions::service::CaptureAttemptError;
use minipi_api::commands::{
    PromptMode, QueueItemAction, QueueItemDisposition, QueueItemReceipt, QueuePayload,
};
use minipi_api::identity::QueueItemId;
use minipi_domain::session::DraftMode;
use std::collections::VecDeque;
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

#[cfg(test)]
mod inventory_tests;

pub(super) struct PendingQueueControl {
    lease: RuntimeLease,
    kind: QueueControlKind,
    operation: RequestId,
    pub(super) deadline: Instant,
    epoch: Option<u64>,
    clear: Option<Result<QueuedText, BackendError>>,
    abort: Option<Result<(), BackendError>>,
    observers: Vec<CommandCompletion>,
    item: Option<ItemMutation>,
}

struct ItemMutation {
    item: QueueItemId,
    action: QueueItemAction,
    request: RequestId,
    waiting: VecDeque<AcceptedPrompt>,
    flight: Option<AcceptedPrompt>,
    recovery: Vec<QueuePayload>,
    error: Option<BackendError>,
    stopped_unsent: Vec<QueuePayload>,
    originals: Vec<(QueueItemId, AcceptedPrompt)>,
}

fn payload(p: AcceptedPrompt) -> QueuePayload {
    QueuePayload {
        text: p.text,
        images: p.images,
        mode: if p.slot == DraftMode::Steer {
            PromptMode::Steer
        } else {
            PromptMode::FollowUp
        },
    }
}

fn inventory_matches(
    owned: &[(QueueItemId, AcceptedPrompt)],
    steering: &[String],
    follow: &[String],
) -> bool {
    inventory_matches_payloads(owned.iter().map(|(_, p)| p), steering, follow)
}

fn inventory_matches_payloads<'a>(
    owned: impl Iterator<Item = &'a AcceptedPrompt> + Clone,
    steering: &[String],
    follow: &[String],
) -> bool {
    [(DraftMode::Steer, steering), (DraftMode::FollowUp, follow)]
        .into_iter()
        .all(|(slot, texts)| {
            let items: Vec<_> = owned.clone().filter(|p| p.slot == slot).collect();
            items.len() == texts.len() && items.iter().zip(texts).all(|(p, t)| p.text.trim() == t)
        })
}

fn queue_error(key: &SessionKey, code: ErrorCode, detail: impl Into<String>) -> BackendError {
    let mut error = BackendError::new(code, detail);
    error.resource = Some(Box::new(minipi_api::identity::ResourceKey::Session(
        key.clone(),
    )));
    error
}

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(super) fn projected_queue(
        &self,
        key: &SessionKey,
    ) -> Vec<minipi_api::snapshots::QueueItemSnapshot> {
        let mut cards = self
            .state
            .runtime
            .queue_projection(key, !self.queue_items_mutable(key));
        if let Some(item) = self
            .state
            .queue_controls
            .get(&key.session)
            .and_then(|s| s.item.as_ref())
        {
            for p in item.flight.iter().chain(item.waiting.iter()) {
                if let Some((id, _)) = item
                    .originals
                    .iter()
                    .find(|(_, original)| original.request_id == p.request_id)
                {
                    cards.push(minipi_api::snapshots::QueueItemSnapshot {
                        item: id.clone(),
                        text: p.text.clone(),
                        image_count: p.images.len(),
                        mode: if p.slot == DraftMode::Steer {
                            PromptMode::Steer
                        } else {
                            PromptMode::FollowUp
                        },
                        mutable: false,
                    });
                }
            }
        }
        cards
    }
    pub(super) fn queue_items_mutable(&self, key: &SessionKey) -> bool {
        let Some(lease) = self.state.runtime.lease(&key.session) else {
            return false;
        };
        let Some(resource) = self.state.sessions.get(&key.session) else {
            return false;
        };
        let c = resource.conversation();
        !self.state.queue_controls.contains_key(&key.session)
            && !self.state.prompts.contains_key(&key.session)
            && resource.settings.operation.is_none()
            && self.state.runtime.queue_item_ready(&key.session)
            && self
                .queue_lifecycle(
                    &lease,
                    self.state.opening.open_epochs.get(&key.session).copied(),
                )
                .is_ok()
            && inventory_matches(
                &self.state.runtime.queue_inventory(&lease),
                &c.steering_queue,
                &c.follow_up_queue,
            )
    }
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
            Command::ClearQueue { .. }
            | Command::StopWork { .. }
            | Command::ChangeQueueItem { .. } => return Ok(()),
            Command::OpenSession { session }
            | Command::OpenSessionAt { session, .. }
            | Command::OpenSessionInitialized { session, .. }
            | Command::Prompt { session, .. }
            | Command::PromptWithImages { session, .. }
            | Command::RenameSession { session, .. }
            | Command::SetSessionTitle { session, .. }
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
        if let Command::ChangeQueueItem {
            lease,
            item,
            action,
        } = command
        {
            let result =
                self.begin_item_mutation(lease.clone(), item.clone(), *action, completion.clone());
            if let Err(error) = result {
                self.finish_queue_observer(completion, Err(error));
            }
            return true;
        }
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

    fn begin_item_mutation(
        &mut self,
        lease: RuntimeLease,
        item: QueueItemId,
        action: QueueItemAction,
        completion: CommandCompletion,
    ) -> Result<(), BackendError> {
        self.validate_lease(&lease)?;
        if item.lease() != &lease {
            return Err(queue_error(
                &lease.session,
                ErrorCode::StaleGeneration,
                "queue item belongs to another lease",
            ));
        }
        if self
            .state
            .queue_controls
            .contains_key(&lease.session.session)
        {
            return Err(queue_error(
                &lease.session,
                ErrorCode::Busy,
                "queue mutation pending",
            ));
        }
        let owned = self.state.runtime.queue_inventory(&lease);
        let c = self
            .state
            .sessions
            .get(&lease.session.session)
            .expect("validated session")
            .conversation();
        if !self.queue_items_mutable(&lease.session)
            || !owned.iter().any(|(id, _)| id == &item)
            || !inventory_matches(&owned, &c.steering_queue, &c.follow_up_queue)
        {
            return Err(queue_error(
                &lease.session,
                ErrorCode::StaleRevision,
                "queue inventory or target changed",
            ));
        }
        self.begin_queue_control(
            lease.clone(),
            QueueControlKind::ClearQueue,
            completion.clone(),
        )?;
        self.state
            .queue_controls
            .get_mut(&lease.session.session)
            .expect("admitted queue owner")
            .item = Some(ItemMutation {
            item,
            action,
            request: completion.id().clone(),
            waiting: VecDeque::new(),
            flight: None,
            recovery: Vec::new(),
            error: None,
            stopped_unsent: Vec::new(),
            originals: owned,
        });
        let _ = self.publish_session(&lease.session.session);
        Ok(())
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
            if slot.lease == lease
                && kind == QueueControlKind::StopWork
                && let Some(item) = slot.item.as_mut()
            {
                slot.kind = QueueControlKind::StopWork;
                item.stopped_unsent
                    .extend(item.waiting.drain(..).map(payload));
                item.stopped_unsent.append(&mut item.recovery);
                let _ = completion.downstream_accepted();
                slot.observers.push(completion);
                return Ok(());
            }
            if slot.lease != lease || slot.kind != kind {
                return Err(queue_error(
                    key,
                    ErrorCode::Busy,
                    "a different queue operation is pending",
                ));
            }
            if slot.item.is_some() {
                return Err(queue_error(
                    key,
                    ErrorCode::Busy,
                    "item mutation owns the queue",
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
                item: None,
            },
        );
        Ok(())
    }

    fn queue_lifecycle(
        &self,
        lease: &RuntimeLease,
        epoch: Option<u64>,
    ) -> Result<(), BackendError> {
        self.try_queue_lifecycle(lease, epoch)
            .map_err(|error| match error {
                CaptureAttemptError::MutexWouldBlock => queue_error(
                    &lease.session,
                    ErrorCode::Busy,
                    "runtime ownership is contended",
                ),
                CaptureAttemptError::Refused(error) => error,
            })
    }

    fn try_queue_lifecycle(
        &self,
        lease: &RuntimeLease,
        epoch: Option<u64>,
    ) -> Result<(), CaptureAttemptError> {
        self.validate_lease(lease)?;
        let key = &lease.session;
        let resource = self
            .state
            .sessions
            .get(&key.session)
            .ok_or_else(|| queue_error(key, ErrorCode::NotOpen, "session ownership ended"))?;
        if self.state.opening.open_epochs.get(&key.session).copied() != epoch {
            return Err(
                queue_error(key, ErrorCode::StaleRevision, "session opening changed").into(),
            );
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
            return Err(
                queue_error(key, ErrorCode::Busy, "session close or release is prepared").into(),
            );
        }
        self.state
            .runtime
            .try_validate_queue_lifecycle(lease)
            .map_err(|mut attempt| {
                if let CaptureAttemptError::Refused(error) = &mut attempt {
                    error.resource = Some(Box::new(minipi_api::identity::ResourceKey::Session(
                        key.clone(),
                    )));
                }
                attempt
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
                if response.success
                    && slot.item.is_some()
                    && slot.kind != QueueControlKind::StopWork
                {
                    self.item_clear_response(slot, response);
                    return;
                }
                slot.clear = Some(if response.success {
                    let text =
                        decode_cleared_queue(response.data.unwrap_or(serde_json::Value::Null));
                    Ok(self
                        .state
                        .runtime
                        .cleared_prompt_payload(id, text.steering, text.follow_up))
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
            "prompt" if slot.item.as_ref().is_some_and(|i| i.flight.is_some()) => {
                let flight = slot
                    .item
                    .as_mut()
                    .expect("item")
                    .flight
                    .take()
                    .expect("flight");
                let queued = response
                    .data
                    .as_ref()
                    .and_then(|d| d.get("disposition"))
                    .and_then(serde_json::Value::as_str)
                    == Some("queued");
                self.state.runtime.prompt_image_response(id, &response);
                if slot.kind == QueueControlKind::StopWork {
                    if !response.success {
                        slot.item
                            .as_mut()
                            .expect("item")
                            .stopped_unsent
                            .push(payload(flight));
                    }
                    // The first clear is acknowledged and this replay is now
                    // resolved. Clear the newly rebuilt queue, never an unknown
                    // in-flight operation, before aborting.
                    self.state
                        .runtime
                        .finish_queue_control(&slot.lease, slot.deadline);
                    slot.clear = None;
                    match self
                        .state
                        .runtime
                        .send_queue_phase(&slot.lease, false, slot.deadline)
                    {
                        Ok(()) => {
                            self.state.queue_controls.insert(id.clone(), slot);
                        }
                        Err(error) => self.fail_queue_with_error(slot, error),
                    }
                    return;
                }
                if !response.success {
                    let item = slot.item.as_mut().expect("item");
                    item.recovery.push(payload(flight));
                    item.error = Some(rejection());
                    self.finish_queue_control(slot);
                } else if !queued {
                    // An accepted immediate prompt is never eligible for replay.
                    self.advance_item_replay(slot);
                } else {
                    self.advance_item_replay(slot);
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

    fn item_clear_response(&mut self, mut slot: PendingQueueControl, response: RpcResponse) {
        let decoded = decode_cleared_queue(response.data.unwrap_or(serde_json::Value::Null));
        let owned = self.state.runtime.queue_inventory(&slot.lease);
        let proven = inventory_matches(&owned, &decoded.steering, &decoded.follow_up);
        let cleared = self.state.runtime.cleared_prompt_payload(
            &slot.lease.session.session,
            decoded.steering,
            decoded.follow_up,
        );
        slot.clear = Some(Ok(cleared.clone()));
        let item = slot.item.as_mut().expect("item");
        if !proven {
            item.error = Some(queue_error(
                &slot.lease.session,
                ErrorCode::StaleRevision,
                "clear inventory is not complete; replay refused",
            ));
            for (mode, texts, images) in [
                (PromptMode::Steer, cleared.steering, cleared.steering_images),
                (
                    PromptMode::FollowUp,
                    cleared.follow_up,
                    cleared.follow_up_images,
                ),
            ] {
                if !texts.is_empty() || !images.is_empty() {
                    item.recovery.push(QueuePayload {
                        text: texts.join("\n\n"),
                        images,
                        mode,
                    });
                }
            }
            self.finish_queue_control(slot);
            return;
        }
        let mut ordered = Vec::new();
        for mode in [DraftMode::Steer, DraftMode::FollowUp] {
            ordered.extend(owned.iter().filter(|(_, p)| p.slot == mode).cloned());
        }
        if let Some(index) = ordered.iter().position(|(id, _)| id == &item.item) {
            let (_, mut target) = ordered.remove(index);
            match item.action {
                QueueItemAction::Edit => item.recovery.push(payload(target)),
                QueueItemAction::Delete => {}
                QueueItemAction::Priority => {
                    target.slot = DraftMode::Steer;
                    ordered.insert(0, (item.item.clone(), target));
                }
            }
        } else {
            item.error = Some(queue_error(
                &slot.lease.session,
                ErrorCode::StaleRevision,
                "target was consumed before clear",
            ));
        }
        item.waiting = ordered.into_iter().map(|(_, p)| p).collect();
        self.advance_item_replay(slot);
    }

    fn advance_item_replay(&mut self, mut slot: PendingQueueControl) {
        let item = slot.item.as_mut().expect("item");
        let Some(next) = item.waiting.pop_front() else {
            self.finish_queue_control(slot);
            return;
        };
        if let Err(error) = self
            .queue_lifecycle(&slot.lease, slot.epoch)
            .and_then(|()| {
                self.state
                    .runtime
                    .replay_queue_payload(&slot.lease, &next, slot.deadline)
            })
        {
            item.recovery.push(payload(next));
            item.error = Some(error);
            self.finish_queue_control(slot);
            return;
        }
        item.flight = Some(next);
        self.state
            .queue_controls
            .insert(slot.lease.session.session.clone(), slot);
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
                match self.try_queue_lifecycle(&slot.lease, slot.epoch) {
                    // A poll may hold the supervisor while the accepted clear
                    // or replay is still unknown. Preserve its exact owner and
                    // deadline; only actual refusal or expiry may settle it.
                    Ok(()) | Err(CaptureAttemptError::MutexWouldBlock) => None,
                    Err(CaptureAttemptError::Refused(error)) => Some(error),
                }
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
        if slot.kind == QueueControlKind::StopWork
            && slot.item.as_ref().is_some_and(|i| i.flight.is_some())
        {
            slot.clear = Some(Err(error.clone()));
        }
        if let Some(item) = slot.item.as_mut() {
            item.error = Some(error.clone());
        }
        if slot.clear.is_none() {
            slot.clear = Some(Err(error));
        } else if slot.kind == QueueControlKind::StopWork {
            slot.abort = Some(Err(error));
        }
        self.finish_queue_control(slot);
    }

    fn finish_queue_control(&mut self, mut slot: PendingQueueControl) {
        if slot.kind == QueueControlKind::StopWork
            && let Some(item) = slot.item.as_mut()
        {
            if let Some(Ok(clear)) = slot.clear.as_mut() {
                for p in item.stopped_unsent.drain(..) {
                    let (texts, images) = if p.mode == PromptMode::Steer {
                        (&mut clear.steering, &mut clear.steering_images)
                    } else {
                        (&mut clear.follow_up, &mut clear.follow_up_images)
                    };
                    texts.push(p.text);
                    images.extend(p.images);
                }
                item.recovery.clear();
                for (mode, texts, images) in [
                    (PromptMode::Steer, &clear.steering, &clear.steering_images),
                    (
                        PromptMode::FollowUp,
                        &clear.follow_up,
                        &clear.follow_up_images,
                    ),
                ] {
                    if !texts.is_empty() || !images.is_empty() {
                        item.recovery.push(QueuePayload {
                            mode,
                            text: texts.join("\n\n"),
                            images: images.clone(),
                        });
                    }
                }
            } else {
                item.recovery.append(&mut item.stopped_unsent);
            }
        }
        self.state
            .runtime
            .finish_queue_control(&slot.lease, slot.deadline);
        for observer in slot.observers {
            if let Some(item) = slot.item.as_mut()
                && observer.id() == &item.request
            {
                item.recovery.extend(item.waiting.drain(..).map(payload));
                let stopped = slot.kind == QueueControlKind::StopWork;
                self.finish_queue_observer(
                    observer.clone(),
                    Ok(CommandResult::QueueItemChanged(QueueItemReceipt {
                        request: observer.id().clone(),
                        operation: slot.operation.clone(),
                        lease: slot.lease.clone(),
                        item: item.item.clone(),
                        action: item.action,
                        disposition: if stopped {
                            QueueItemDisposition::Stopped
                        } else if item.error.is_some()
                            || slot.clear.as_ref().is_some_and(Result::is_err)
                        {
                            QueueItemDisposition::Recovered
                        } else {
                            QueueItemDisposition::Applied
                        },
                        recovery: item.recovery.clone(),
                        error: item
                            .error
                            .clone()
                            .or_else(|| slot.clear.as_ref().and_then(|c| c.as_ref().err().cloned()))
                            .or_else(|| {
                                slot.abort.as_ref().and_then(|a| a.as_ref().err().cloned())
                            }),
                    })),
                );
                continue;
            }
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
        let _ = self.publish_session(&slot.lease.session.session);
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
