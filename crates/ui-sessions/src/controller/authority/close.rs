//! Exact close intent survives delayed preparation and dialog dismissal.
use std::{collections::HashMap, time::Instant};

use octarium_api::{
    BackendError, Command, CommandResult, ErrorCode, QueryResult, RequestHandle, RequestId,
    RequestPoll, ServiceId, SessionKey,
    identity::{PreparationToken, RuntimeLease},
    requests::{RequestPhase, RetainedOutcome},
};

use super::{
    super::typed_client::CommandOutcome, AppContext, ClosePhase, CommandFeedback, Pending, Purpose,
    SessionController, SessionId, feedback,
};
use crate::resource::{CloseRequest, StopDirective};

#[derive(Clone, Debug, PartialEq)]
pub struct CloseIntentKey {
    service: ServiceId,
    session: SessionKey,
    incarnation: u64,
    sequence: u64,
}

#[derive(Clone, Debug)]
pub enum CloseDecisionStatus {
    Preparing,
    Prepared {
        token: PreparationToken,
        lease: Option<RuntimeLease>,
    },
    Submitting,
    Admitted,
    Refused(BackendError),
    Unknown(BackendError),
}

#[derive(Clone, Copy)]
pub(super) enum CloseStep {
    Prepare,
    Finish { commit: bool },
}

#[derive(Default)]
pub(super) struct CloseIntents {
    sequence: u64,
    intents: HashMap<u64, Intent>,
    settled: HashMap<u64, CloseIntentKey>,
    closed: HashMap<u64, CloseIntentKey>,
}

struct Intent {
    key: CloseIntentKey,
    admission_deadline: Instant,
    choice: Option<bool>,
    binding: Option<(u64, Option<RuntimeLease>)>,
    preparation: Option<PreparationToken>,
    pending: Option<RequestId>,
    error: Option<BackendError>,
    retryable: bool,
    retry_after_cancel: bool,
    admitted: bool,
    // Correlated release succeeded; keep its identity until local drafts settle.
    terminal_committed: bool,
    admission_query: Option<RequestHandle<QueryResult>>,
    commit_pending: bool,
}

impl SessionController {
    pub(crate) fn backend_close_completed(&self, key: &CloseIntentKey) -> bool {
        self.backend_authority
            .as_ref()
            .is_some_and(|authority| authority.closes.closed.get(&key.sequence) == Some(key))
    }

    pub(crate) fn backend_close_awaits_decision(&self, id: &SessionId) -> bool {
        let Some(key) = self.backend_close_key(id) else {
            return true;
        };
        // A dormant close has no generation to present as Stopping. Its
        // Decision-shaped presentation is not an outstanding user choice.
        !matches!(
            self.backend_close_status(&key),
            Some(CloseDecisionStatus::Submitting | CloseDecisionStatus::Admitted)
        )
    }
    pub(crate) fn backend_close_status(&self, key: &CloseIntentKey) -> Option<CloseDecisionStatus> {
        let closes = &self.backend_authority.as_ref()?.closes;
        if closes.settled.get(&key.sequence) == Some(key) {
            return Some(CloseDecisionStatus::Admitted);
        }
        let intent = closes
            .intents
            .get(&key.sequence)
            .filter(|intent| intent.key == *key)?;
        if intent.admitted {
            return Some(CloseDecisionStatus::Admitted);
        }
        if let Some(error) = &intent.error {
            return Some(if intent.retryable {
                CloseDecisionStatus::Refused(error.clone())
            } else {
                CloseDecisionStatus::Unknown(error.clone())
            });
        }
        if intent.choice == Some(true) {
            return Some(CloseDecisionStatus::Submitting);
        }
        Some(match &intent.preparation {
            Some(token) if intent.pending.is_none() && intent.choice.is_none() => {
                CloseDecisionStatus::Prepared {
                    token: token.clone(),
                    lease: intent.binding.as_ref().and_then(|(_, lease)| lease.clone()),
                }
            }
            _ => CloseDecisionStatus::Preparing,
        })
    }
    pub(crate) fn backend_close_key(&self, id: &SessionId) -> Option<CloseIntentKey> {
        let incarnation = self.sessions.get(id)?.open_token;
        self.backend_authority
            .as_ref()?
            .closes
            .intents
            .values()
            .find(|intent| {
                intent.key.session.session == *id && intent.key.incarnation == incarnation
            })
            .map(|intent| intent.key.clone())
    }

    fn close_current(&self, key: &CloseIntentKey) -> bool {
        self.typed_client.as_ref().is_some_and(|client| {
            client.service() == &key.service && client.workspace() == &key.session.workspace
        }) && self
            .sessions
            .get(&key.session.session)
            .is_some_and(|owned| owned.open_token == key.incarnation)
    }

    fn close_presentation<C: AppContext>(
        &mut self,
        key: &CloseIntentKey,
        phase: ClosePhase,
        cx: &mut C,
    ) {
        if self.close_current(key)
            && let Some(resource) = self.resource(&key.session.session)
        {
            resource.update(cx, |resource, cx| {
                resource.present_backend_close(phase);
                cx.notify();
            });
        }
    }

    pub(in crate::controller) fn request_backend_close<C: AppContext>(
        &mut self,
        id: &SessionId,
        now: Instant,
        lifecycle_deadline: Option<Instant>,
        prepare_only: bool,
        cx: &mut C,
    ) -> Option<CloseRequest> {
        let resource = self.resource(id)?.clone();
        if self.backend_close_key(id).is_some() {
            return Some(CloseRequest::AlreadyClosing);
        }
        self.drive_draft_persistence(now, cx);
        if !self.drafts_settled(id, cx) {
            self.backend_failure(id, &CommandFeedback::Busy, false, cx);
            return None;
        }
        let session = self.backend_key(id).ok()?;
        let (binding, active) = resource.read_with(cx, |resource, _| {
            let binding = resource.typed_observation().and_then(|observation| {
                observation
                    .opening_incarnation
                    .map(|incarnation| (incarnation, observation.lease.clone()))
            });
            (binding, resource.has_work_to_stop())
        });
        let authority = self.backend_authority.as_mut()?;
        if authority.closes.intents.len() >= 256 {
            self.backend_failure(id, &CommandFeedback::Backpressure, false, cx);
            return None;
        }
        let Some(sequence) = authority.closes.sequence.checked_add(1) else {
            self.backend_failure(
                id,
                &CommandFeedback::StartFailed("close identity exhausted".into()),
                false,
                cx,
            );
            return None;
        };
        authority.closes.sequence = sequence;
        let key = CloseIntentKey {
            service: self.typed_client.as_ref()?.service().clone(),
            session,
            incarnation: self.sessions[id].open_token,
            sequence,
        };
        let generation = binding
            .as_ref()
            .and_then(|(_, lease)| lease.as_ref().map(|lease| lease.generation));
        authority.closes.intents.insert(
            sequence,
            Intent {
                key: key.clone(),
                admission_deadline: lifecycle_deadline.map_or(
                    now + octarium_api::requests::PREPARATION_ADMISSION_BUDGET,
                    |deadline| {
                        deadline.min(now + octarium_api::requests::PREPARATION_ADMISSION_BUDGET)
                    },
                ),
                choice: (!active && !prepare_only).then_some(true),
                binding,
                preparation: None,
                pending: None,
                error: None,
                retryable: false,
                retry_after_cancel: false,
                admitted: false,
                terminal_committed: false,
                admission_query: None,
                commit_pending: false,
            },
        );
        self.invalidate_inspection(id);
        self.close_presentation(
            &key,
            if active {
                ClosePhase::Decision { generation }
            } else {
                phase(generation, now)
            },
            cx,
        );
        self.drive_backend_closes(cx);
        Some(if active {
            CloseRequest::AwaitDecision
        } else if let Some(generation) = generation {
            CloseRequest::ReleaseRuntime { generation }
        } else {
            CloseRequest::AlreadyClosing
        })
    }

    pub(crate) fn cancel_close_intent<C: AppContext>(
        &mut self,
        key: &CloseIntentKey,
        cx: &mut C,
    ) -> bool {
        let Some(intent) = self
            .backend_authority
            .as_mut()
            .and_then(|authority| authority.closes.intents.get_mut(&key.sequence))
            .filter(|intent| intent.key == *key)
        else {
            return false;
        };
        // on_close also follows accepted OK. It cannot reverse that choice.
        if intent.choice == Some(true)
            || intent.admitted
            || (intent.error.is_some() && !intent.retryable)
        {
            return false;
        }
        intent.error = None;
        intent.retryable = false;
        intent.retry_after_cancel = false;
        intent.choice = Some(false);
        self.drive_backend_closes(cx);
        true
    }

    pub(crate) fn withdraw_native_preparation<C: AppContext>(
        &mut self,
        id: &SessionId,
        cx: &mut C,
    ) -> bool {
        let Some(key) = self.backend_close_key(id) else {
            return self.cancel_close(id, cx);
        };
        let intent = self
            .backend_authority
            .as_mut()
            .unwrap()
            .closes
            .intents
            .get_mut(&key.sequence)
            .unwrap();
        if intent.commit_pending || intent.admitted || (intent.error.is_some() && !intent.retryable)
        {
            return false;
        }
        // Explicit application cancellation can withdraw automatic idle-close
        // preparation. Dialog on_close after accepted OK keeps its old guard.
        intent.choice = Some(false);
        intent.error = None;
        intent.retryable = false;
        intent.retry_after_cancel = false;
        self.drive_backend_closes(cx);
        true
    }

    pub(crate) fn commit_close_intent<C: AppContext>(
        &mut self,
        key: &CloseIntentKey,
        now: Instant,
        cx: &mut C,
    ) -> Result<StopDirective, CommandFeedback> {
        if !self.close_current(key) {
            return Err(CommandFeedback::NotOpen);
        }
        let observed = self.resource(&key.session.session).and_then(|resource| {
            resource.read_with(cx, |resource, _| {
                resource.typed_observation().and_then(|observation| {
                    observation
                        .opening_incarnation
                        .map(|incarnation| (incarnation, observation.lease.clone()))
                })
            })
        });
        let intent = self
            .backend_authority
            .as_mut()
            .and_then(|authority| authority.closes.intents.get_mut(&key.sequence))
            .filter(|intent| intent.key == *key)
            .ok_or(CommandFeedback::NotOpen)?;
        if intent.choice == Some(false) {
            return Err(CommandFeedback::Stopping);
        }
        if let Some(error) = &intent.error {
            if !intent.retryable {
                return Err(feedback(error.clone()));
            }
            if observed != intent.binding {
                return Err(CommandFeedback::NotOpen);
            }
            // Explicit retry withdraws the refused original token first. A
            // refreshed preparation requires a separate user approval.
            intent.error = None;
            intent.retryable = false;
            intent.retry_after_cancel = intent.preparation.is_some();
            intent.choice = intent.preparation.as_ref().map(|_| false);
            self.drive_backend_closes(cx);
            return Err(CommandFeedback::Busy);
        }
        if intent.choice == Some(true) {
            return Ok(StopDirective::AlreadyStopping);
        }
        intent.choice = Some(true);
        let generation = intent
            .binding
            .as_ref()
            .and_then(|(_, lease)| lease.as_ref().map(|lease| lease.generation));
        self.close_presentation(key, phase(generation, now), cx);
        self.drive_backend_closes(cx);
        Ok(generation
            .map(|generation| StopDirective::Stop { generation })
            .unwrap_or(StopDirective::AlreadyStopping))
    }

    pub(crate) fn commit_prepared_close<C: AppContext>(
        &mut self,
        key: &CloseIntentKey,
        token: &PreparationToken,
        lease: &Option<RuntimeLease>,
        now: Instant,
        cx: &mut C,
    ) -> Result<StopDirective, CommandFeedback> {
        let current = self.backend_close_status(key);
        if !matches!(current, Some(CloseDecisionStatus::Prepared { token: ref original, lease: ref bound }) if original == token && bound == lease)
        {
            return Err(CommandFeedback::Busy);
        }
        let observed = self.resource(&key.session.session).and_then(|resource| {
            resource.read_with(cx, |resource, _| {
                resource
                    .typed_observation()
                    .map(|observation| observation.lease.clone())
            })
        });
        if observed.as_ref() != Some(lease) {
            return Err(CommandFeedback::NotOpen);
        }
        self.commit_close_intent(key, now, cx)
    }

    fn admit_close(
        &mut self,
        key: &CloseIntentKey,
        step: CloseStep,
        command: Command,
    ) -> Result<RequestId, BackendError> {
        let request = self
            .typed_client
            .as_mut()
            .expect("authority required")
            .command(command)?;
        self.backend_authority.as_mut().unwrap().requests.insert(
            request.clone(),
            Pending {
                session: key.session.session.clone(),
                incarnation: key.incarnation,
                purpose: Purpose::Close {
                    key: key.clone(),
                    step,
                },
                prompt_superseded: false,
            },
        );
        Ok(request)
    }

    pub(super) fn drive_backend_closes<C: AppContext>(&mut self, cx: &mut C) -> bool {
        let mut changed = self.drive_draft_persistence(Instant::now(), cx);
        changed |= self.poll_close_admission(cx);
        // Cancel the original queued owner; keep its completion and any token
        // returned after execution won, so exact existing token cancellation
        // settles it. Replacing an incarnation never closes its replacement.
        let cancelled: Vec<_> = self
            .backend_authority
            .as_ref()
            .unwrap()
            .closes
            .intents
            .values()
            .filter(|intent| {
                intent.preparation.is_none()
                    && intent.pending.is_some()
                    && (intent.choice == Some(false) || !self.close_current(&intent.key))
            })
            .map(|intent| {
                (
                    intent.key.sequence,
                    intent.pending.clone(),
                    !self.close_current(&intent.key),
                )
            })
            .collect();
        for (sequence, request, replaced) in cancelled {
            if replaced {
                self.backend_authority
                    .as_mut()
                    .unwrap()
                    .closes
                    .intents
                    .get_mut(&sequence)
                    .unwrap()
                    .choice = Some(false);
            }
            if let Some(request) = request {
                let _ = self
                    .typed_client
                    .as_ref()
                    .unwrap()
                    .cancel_close_request(&request);
            }
        }
        let keys: Vec<_> = self
            .backend_authority
            .as_ref()
            .unwrap()
            .closes
            .intents
            .values()
            .filter(|intent| {
                !intent.terminal_committed && intent.pending.is_none() && intent.error.is_none()
            })
            .take(super::super::LIFECYCLE_QUOTA)
            .map(|intent| intent.key.clone())
            .collect();
        for key in keys {
            let current = self.close_current(&key);
            let commit_requested = self
                .backend_authority
                .as_ref()
                .unwrap()
                .closes
                .intents
                .get(&key.sequence)
                .is_some_and(|intent| intent.choice == Some(true) && intent.preparation.is_some());
            if current
                && commit_requested
                && (!self.drafts_settled(&key.session.session, cx)
                    || self.close_draft_producers_pending(&key))
            {
                continue;
            }
            let observed = current
                .then(|| {
                    self.resource(&key.session.session)
                        .unwrap()
                        .read_with(cx, |resource, _| {
                            resource.typed_observation().and_then(|observation| {
                                observation
                                    .opening_incarnation
                                    .map(|incarnation| (incarnation, observation.lease.clone()))
                            })
                        })
                })
                .flatten();
            let intent = self
                .backend_authority
                .as_mut()
                .unwrap()
                .closes
                .intents
                .get_mut(&key.sequence)
                .unwrap();
            if intent.choice != Some(true) && !current {
                intent.choice = Some(false);
            }
            if intent.choice == Some(false) && intent.preparation.is_none() {
                self.backend_authority
                    .as_mut()
                    .unwrap()
                    .closes
                    .intents
                    .remove(&key.sequence);
                self.close_presentation(&key, ClosePhase::Open, cx);
                changed = true;
                continue;
            }
            if intent.binding.is_none() {
                intent.binding = observed;
            }
            let (step, command) = if let Some(token) = &intent.preparation {
                let Some(commit) = intent.choice else {
                    continue;
                };
                (
                    CloseStep::Finish { commit },
                    if commit {
                        Command::CommitSessionClose {
                            token: token.clone(),
                        }
                    } else {
                        Command::CancelSessionClose {
                            token: token.clone(),
                        }
                    },
                )
            } else {
                if Instant::now() >= intent.admission_deadline {
                    let error = BackendError::new(
                        ErrorCode::DeadlineExceeded,
                        "close preparation admission deadline exceeded",
                    );
                    intent.error = Some(error.clone());
                    intent.retryable = true;
                    intent.choice = None;
                    let generation = intent
                        .binding
                        .as_ref()
                        .and_then(|(_, lease)| lease.as_ref().map(|lease| lease.generation));
                    if current {
                        self.backend_failure(&key.session.session, &feedback(error), false, cx);
                        self.close_presentation(&key, ClosePhase::Decision { generation }, cx);
                    }
                    changed = true;
                    continue;
                }
                let Some((incarnation, lease)) = &intent.binding else {
                    continue;
                };
                (
                    CloseStep::Prepare,
                    Command::PrepareSessionCloseAtBy {
                        session: key.session.clone(),
                        incarnation: *incarnation,
                        lease: lease.clone(),
                        admission_deadline: intent.admission_deadline,
                    },
                )
            };
            match self.admit_close(&key, step, command) {
                Ok(request) => {
                    let intent = self
                        .backend_authority
                        .as_mut()
                        .unwrap()
                        .closes
                        .intents
                        .get_mut(&key.sequence)
                        .unwrap();
                    intent.pending = Some(request);
                    intent.commit_pending = matches!(step, CloseStep::Finish { commit: true });
                    changed = true;
                }
                Err(error)
                    if matches!(
                        error.code,
                        ErrorCode::Busy | ErrorCode::Backpressure | ErrorCode::QueueFull
                    ) && !matches!(step, CloseStep::Finish { commit: true }) => {}
                Err(error) => {
                    let intent = self
                        .backend_authority
                        .as_mut()
                        .unwrap()
                        .closes
                        .intents
                        .get_mut(&key.sequence)
                        .unwrap();
                    intent.error = Some(error.clone());
                    intent.retryable = true; // synchronous admission refusal: no handle/effects
                    intent.choice = None;
                    let generation = intent
                        .binding
                        .as_ref()
                        .and_then(|(_, lease)| lease.as_ref().map(|lease| lease.generation));
                    if current {
                        self.backend_failure(&key.session.session, &feedback(error), false, cx);
                        // A stop approval must not replay automatically after
                        // an admission refusal, including queue contention.
                        self.close_presentation(&key, ClosePhase::Decision { generation }, cx);
                    }
                    changed = true;
                }
            }
        }
        changed
    }

    fn close_draft_producers_pending(&self, key: &CloseIntentKey) -> bool {
        self.backend_authority.as_ref().is_some_and(|authority| {
            authority.requests.values().any(|pending| {
                pending.session == key.session.session
                    && pending.incarnation == key.incarnation
                    && matches!(
                        pending.purpose,
                        Purpose::Prompt { .. } | Purpose::QueueItem | Purpose::Queue { .. }
                    )
            })
        })
    }

    /// Called after the bounded observation/receipt drain and draft IO pass.
    /// A successful release is retained, not resubmitted while IO is pending.
    pub(in crate::controller) fn finalize_backend_closes<C: AppContext>(
        &mut self,
        cx: &mut C,
    ) -> bool {
        let Some(authority) = self.backend_authority.as_ref() else {
            return false;
        };
        let keys: Vec<_> = authority
            .closes
            .intents
            .values()
            .filter(|intent| intent.terminal_committed)
            .map(|intent| intent.key.clone())
            .collect();
        let mut changed = false;
        for key in keys {
            if self.close_current(&key)
                && (!self.drafts_settled(&key.session.session, cx)
                    || self.close_draft_producers_pending(&key))
            {
                continue;
            }
            let intent = self
                .backend_authority
                .as_mut()
                .unwrap()
                .closes
                .intents
                .remove(&key.sequence)
                .unwrap();
            let lease = intent
                .binding
                .as_ref()
                .and_then(|(_, lease)| lease.as_ref());
            if self.close_current(&key) {
                let observed = self
                    .backend_authority
                    .as_ref()
                    .unwrap()
                    .leases
                    .get(&key.session.session);
                if observed.is_none() || observed == lease {
                    let closes = &mut self.backend_authority.as_mut().unwrap().closes;
                    if closes.closed.len() >= 256
                        && let Some(oldest) = closes.closed.keys().min().copied()
                    {
                        closes.closed.remove(&oldest);
                    }
                    closes.closed.insert(key.sequence, key.clone());
                    self.remove_closed(&key.session.session);
                } else {
                    self.close_presentation(&key, ClosePhase::Open, cx);
                    self.backend_failure(
                        &key.session.session,
                        &CommandFeedback::StartFailed("closed runtime was replaced".into()),
                        false,
                        cx,
                    );
                }
            }
            changed = true;
        }
        changed
    }

    fn poll_close_admission<C: AppContext>(&mut self, cx: &mut C) -> bool {
        let Some(authority) = self.backend_authority.as_ref() else {
            return false;
        };
        let keys: Vec<_> = authority
            .closes
            .intents
            .values()
            .filter(|intent| {
                intent.commit_pending
                    && !intent.admitted
                    && intent.error.is_none()
                    && intent.pending.is_some()
            })
            .take(super::super::LIFECYCLE_QUOTA)
            .map(|intent| intent.key.clone())
            .collect();
        let mut changed = false;
        for key in keys {
            let intent = self
                .backend_authority
                .as_mut()
                .unwrap()
                .closes
                .intents
                .get_mut(&key.sequence)
                .unwrap();
            if intent.admission_query.is_none() {
                match self
                    .typed_client
                    .as_ref()
                    .unwrap()
                    .close_request_outcome(intent.pending.as_ref().unwrap())
                {
                    Ok(query) => intent.admission_query = Some(query),
                    Err(error)
                        if matches!(
                            error.code,
                            ErrorCode::Busy | ErrorCode::QueueFull | ErrorCode::Backpressure
                        ) =>
                    {
                        continue;
                    }
                    Err(error) => {
                        intent.error = Some(error);
                        changed = true;
                        continue;
                    }
                }
            }
            let query = intent.admission_query.as_ref().unwrap();
            let result = match key
                .service
                .validate_request(query.id())
                .and_then(|()| query.try_poll())
            {
                Ok(RequestPoll::Pending) => continue,
                Err(error) if error.code == ErrorCode::Busy => continue,
                result => result,
            };
            intent.admission_query = None;
            match result {
                Ok(RequestPoll::Ready(Ok(QueryResult::RequestOutcome(
                    RetainedOutcome::Pending(RequestPhase::DownstreamAccepted),
                )))) => {
                    intent.admitted = true;
                    changed = true;
                }
                Ok(RequestPoll::Ready(Ok(QueryResult::RequestOutcome(
                    RetainedOutcome::Command(Ok(result)),
                )))) if original_close_applied(intent, &result) => {
                    intent.admitted = true;
                    changed = true;
                }
                // The original command completion owns terminal refusals.
                Ok(RequestPoll::Ready(Ok(QueryResult::RequestOutcome(_)))) => {}
                Ok(RequestPoll::Ready(Err(error))) if error.code == ErrorCode::Busy => {}
                Ok(RequestPoll::Ready(Err(error))) | Err(error) => {
                    intent.error = Some(error);
                    changed = true;
                }
                _ => {
                    intent.error = Some(BackendError::new(
                        ErrorCode::InvalidInput,
                        "close admission query returned a different result",
                    ));
                    changed = true;
                }
            }
            if intent.admitted {
                let generation = intent
                    .binding
                    .as_ref()
                    .and_then(|(_, lease)| lease.as_ref().map(|lease| lease.generation));
                self.close_presentation(&key, phase(generation, Instant::now()), cx);
            }
        }
        changed
    }

    pub(super) fn complete_backend_close<C: AppContext>(
        &mut self,
        key: CloseIntentKey,
        step: CloseStep,
        outcome: CommandOutcome,
        cx: &mut C,
    ) {
        let current = self.close_current(&key);
        let Some(intent) = self
            .backend_authority
            .as_mut()
            .unwrap()
            .closes
            .intents
            .get_mut(&key.sequence)
            .filter(|intent| {
                intent.key == key && intent.pending.as_ref() == Some(&outcome.request)
            })
        else {
            return;
        };
        intent.pending = None;
        intent.commit_pending = false;
        intent.admission_query = None;
        match (step, outcome.result) {
            (CloseStep::Prepare, Err(error))
                if outcome.correlated
                    && matches!(
                        error.code,
                        ErrorCode::Busy | ErrorCode::Cancelled | ErrorCode::DeadlineExceeded
                    )
                    && intent.choice == Some(false)
                    && intent.preparation.is_none() =>
            {
                // The original producer's Busy preparation refusal has no
                // token. Preserve Cancel while that exact request settles;
                // it must not turn back into a new undecided close intent.
                let binding = intent.binding.clone();
                self.backend_authority
                    .as_mut()
                    .unwrap()
                    .closes
                    .intents
                    .remove(&key.sequence);
                let observed = self.resource(&key.session.session).and_then(|resource| {
                    resource.read_with(cx, |resource, _| {
                        resource.typed_observation().and_then(|observation| {
                            observation
                                .opening_incarnation
                                .map(|incarnation| (incarnation, observation.lease.clone()))
                        })
                    })
                });
                if current && observed == binding {
                    self.backend_failure(&key.session.session, &feedback(error), false, cx);
                    self.close_presentation(&key, ClosePhase::Open, cx);
                }
            }
            (CloseStep::Prepare, Ok(CommandResult::SessionClosePrepared { token, .. })) => {
                intent.preparation = Some(token);
                if !current && intent.choice != Some(true) {
                    intent.choice = Some(false);
                }
            }
            (CloseStep::Finish { commit }, Ok(result))
                if (commit && original_close_applied(intent, &result))
                    || (!commit && matches!(result, CommandResult::Applied { .. })) =>
            {
                if !commit && intent.retry_after_cancel {
                    intent.retry_after_cancel = false;
                    intent.preparation = None;
                    intent.choice = None;
                    intent.error = None;
                    intent.retryable = false;
                    self.drive_backend_closes(cx);
                    return;
                }
                if commit {
                    intent.terminal_committed = true;
                    intent.admitted = true;
                    let closes = &mut self.backend_authority.as_mut().unwrap().closes;
                    if closes.settled.len() >= 256
                        && let Some(oldest) = closes.settled.keys().min().copied()
                    {
                        closes.settled.remove(&oldest);
                    }
                    closes.settled.insert(key.sequence, key.clone());
                    // Finalize only after the entire receipt/observation drain
                    // and local persistence, never from this outcome callback.
                    return;
                }
                self.backend_authority
                    .as_mut()
                    .unwrap()
                    .closes
                    .intents
                    .remove(&key.sequence);
                self.close_presentation(&key, ClosePhase::Open, cx);
            }
            (_, Err(error)) => {
                intent.error = Some(error.clone());
                if outcome.correlated {
                    match step {
                        CloseStep::Prepare => {
                            // The producer returns a preparation only after all
                            // fallible work; otherwise it removes the token.
                            intent.retryable = true;
                            intent.choice = None;
                        }
                        CloseStep::Finish { commit: true }
                            if !intent.admitted
                                && matches!(
                                    error.code,
                                    ErrorCode::Busy
                                        | ErrorCode::QueueFull
                                        | ErrorCode::Backpressure
                                        | ErrorCode::InvalidInput
                                        | ErrorCode::StaleGeneration
                                        | ErrorCode::StaleRevision
                                        | ErrorCode::WrongBackend
                                        | ErrorCode::NotOpen
                                        | ErrorCode::NotFound
                                ) =>
                        {
                            // Original correlated refusal precedes release.
                            // A user retry must cancel this token before fresh
                            // preparation, never replay its commit automatically.
                            intent.choice = None;
                            intent.retryable = true;
                        }
                        _ => {}
                    }
                }
                if current {
                    self.backend_failure(&key.session.session, &feedback(error), false, cx);
                    let refused =
                        self.backend_authority
                            .as_ref()
                            .unwrap()
                            .closes
                            .intents
                            .get(&key.sequence)
                            .filter(|intent| intent.retryable)
                            .map(|intent| {
                                intent.binding.as_ref().and_then(|(_, lease)| {
                                    lease.as_ref().map(|lease| lease.generation)
                                })
                            });
                    if let Some(generation) = refused {
                        self.close_presentation(&key, ClosePhase::Decision { generation }, cx);
                    }
                }
            }
            (_, Ok(_)) => {
                // A mismatched success is not proof that the original release
                // was admitted. Preserve its token and prohibit retry/cancel.
                intent.error = Some(BackendError::new(
                    ErrorCode::InvalidInput,
                    "close returned an unexpected successful result",
                ));
                intent.retryable = false;
            }
        }
        self.drive_backend_closes(cx);
    }
}

fn original_close_applied(intent: &Intent, result: &CommandResult) -> bool {
    match &intent.binding {
        Some((_, Some(original))) => {
            matches!(result, CommandResult::Released { lease } if lease == original)
        }
        Some((_, None)) => matches!(result, CommandResult::Applied { .. }),
        None => false,
    }
}

fn phase(generation: Option<u64>, now: Instant) -> ClosePhase {
    generation
        .map(|generation| ClosePhase::Stopping {
            generation,
            deadline: now + super::super::STOP_TIMEOUT,
        })
        .unwrap_or(ClosePhase::Decision { generation: None })
}
