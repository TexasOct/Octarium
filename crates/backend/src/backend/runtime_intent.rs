//! Original observers for an explicit post-open process attachment intent.
use super::{session::feedback_error, *};
use crate::sessions::service::ExecutionFeedback;

pub(super) struct PendingRuntimeIntent {
    key: SessionKey,
    opening: Option<(u64, u64)>,
    owner: crate::sessions::resource::RetainedOwner,
    attempt: Option<u64>,
    starting_published: bool,
    failure_published: bool,
    diagnostic_published: bool,
    observers: Vec<CommandCompletion>,
}

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    pub(super) fn retire_runtime_intents(&mut self) {
        let slots = std::mem::take(&mut self.state.runtime_intents);
        for slot in slots.into_values() {
            for observer in slot.observers {
                self.finish_runtime_intent_observer(observer, Err(super::retirement::closed()));
            }
        }
    }
    pub(super) fn pending_runtime_intent_outcome(
        &self,
        request: &RequestId,
    ) -> Option<RetainedOutcome> {
        self.state
            .runtime_intents
            .values()
            .any(|slot| slot.observers.iter().any(|o| o.id() == request))
            .then_some(RetainedOutcome::Pending(
                minipi_api::requests::RequestPhase::Executing,
            ))
    }

    pub(super) fn admit_runtime_intent(&mut self, key: SessionKey, completion: CommandCompletion) {
        if let Err(error) = self.validate_session(&key) {
            completion.mark_no_effect();
            self.finish_runtime_intent_observer(completion, Err(error));
            return;
        }
        if !self.inner.identity.capabilities.sessions {
            completion.mark_no_effect();
            self.finish_runtime_intent_observer(
                completion,
                Err(BackendError::new(
                    ErrorCode::Unsupported,
                    "sessions capability is unavailable",
                )),
            );
            return;
        }
        self.advance_runtime_intents();
        let Some(resource) = self.state.sessions.get(&key.session) else {
            completion.mark_no_effect();
            self.finish_runtime_intent_observer(
                completion,
                Err(BackendError::new(ErrorCode::NotOpen, "session is not open")),
            );
            return;
        };
        let owner = resource.retained_owner();
        let count: usize = self
            .state
            .runtime_intents
            .values()
            .map(|s| s.observers.len())
            .sum();
        if count >= REQUEST_CAPACITY {
            completion.mark_no_effect();
            self.finish_runtime_intent_observer(
                completion,
                Err(BackendError::new(
                    ErrorCode::QueueFull,
                    "runtime intent observers are full",
                )),
            );
            return;
        }
        let opening = self.prompt_opening_guard(&key.session);
        self.state
            .runtime_intents
            .entry(key.session.clone())
            .or_insert_with(|| PendingRuntimeIntent {
                key,
                opening,
                owner,
                attempt: None,
                observers: Vec::new(),
                starting_published: false,
                failure_published: false,
                diagnostic_published: false,
            })
            .observers
            .push(completion);
        self.advance_runtime_intents();
    }

    pub(super) fn advance_runtime_intents(&mut self) {
        let ids: Vec<_> = self.state.runtime_intents.keys().cloned().collect();
        for id in ids {
            let key = self.state.runtime_intents[&id].key.clone();
            let result = self.advance_runtime_intent(&id, &key);
            if let Some(result) = result {
                let slot = self
                    .state
                    .runtime_intents
                    .remove(&id)
                    .expect("pending intent");
                for observer in slot.observers {
                    self.finish_runtime_intent_observer(observer, result.clone());
                }
            }
        }
    }

    fn advance_runtime_intent(
        &mut self,
        id: &SessionId,
        key: &SessionKey,
    ) -> Option<Result<CommandResult, BackendError>> {
        if let Err(error) = self.validate_session(key) {
            return Some(Err(error));
        }
        if !self.state.sessions.contains_key(id) || !self.state.runtime.is_open(id) {
            return Some(Err(BackendError::new(
                ErrorCode::NotOpen,
                "session is not open",
            )));
        }
        if self.prompt_prepared(key) {
            return Some(Err(BackendError::new(
                ErrorCode::Busy,
                "session is prepared for release",
            )));
        }
        let waiting_for_prompt = match self.state.runtime.runtime_intent_guard(id) {
            Ok(()) => false,
            Err(ExecutionFeedback::Starting) => true,
            Err(feedback) => return Some(Err(feedback_error(key, feedback))),
        };
        // The catalog fence protects selection capture. Canonical attachment
        // starts a new settings context without replacing this open owner.
        if self.state.runtime_intents[id].attempt.is_none()
            && self.prompt_opening_guard(id) != self.state.runtime_intents[id].opening
        {
            return Some(Err(BackendError::new(
                ErrorCode::StaleRevision,
                "opening incarnation changed",
            )));
        }
        if !self.state.runtime_intents[id]
            .owner
            .same_owner(&self.state.sessions[id].retained_owner())
        {
            return Some(Err(BackendError::new(
                ErrorCode::StaleRevision,
                "canonical session owner changed",
            )));
        }
        if let Some(expected) = self.state.runtime_intents[id].attempt {
            if self
                .state
                .runtime
                .start_attempt(id)
                .is_none_or(|a| a.identity != expected)
            {
                return Some(Err(BackendError::new(
                    ErrorCode::Cancelled,
                    "startup attempt replaced",
                )));
            }
            let attempt = self
                .state
                .runtime
                .start_attempt(id)
                .expect("validated attempt");
            if attempt.terminal.is_none()
                && attempt.worker_token.is_some()
                && attempt.worker_token != self.state.runtime.start_reservation(id)
            {
                return Some(Err(BackendError::new(
                    ErrorCode::Cancelled,
                    "startup reservation retired",
                )));
            }
        }
        if waiting_for_prompt {
            return None;
        }
        let failed_attempt = self.state.runtime_intents[id].attempt.is_some()
            && self
                .state
                .runtime
                .start_attempt(id)
                .is_some_and(|a| matches!(a.terminal, Some(Err(_))));
        if !failed_attempt
            && self.state.runtime.start_reservation(id).is_some()
            && !self.state.runtime_intents[id].starting_published
        {
            self.state
                .sessions
                .get_mut(id)
                .expect("retained session")
                .set_runtime_state(crate::domain::RuntimeState::Starting);
            self.invalidate_opening_transition(id);
            match self.publish_session(id) {
                Ok(()) => {
                    self.state
                        .runtime_intents
                        .get_mut(id)
                        .expect("pending intent")
                        .starting_published = true
                }
                Err(error) if error.code == ErrorCode::Busy => return None,
                Err(error) => return Some(Err(error)),
            }
        }
        if !failed_attempt && let Some(lease) = self.state.runtime.lease(id) {
            if self.state.runtime_intents[id].attempt.is_some()
                && self
                    .state
                    .runtime
                    .start_attempt(id)
                    .is_none_or(|a| a.terminal != Some(Ok(lease.generation)))
            {
                if self
                    .state
                    .runtime
                    .start_attempt(id)
                    .is_some_and(|a| a.terminal.is_some())
                {
                    return Some(Err(BackendError::new(
                        ErrorCode::StaleGeneration,
                        "attached generation differs from startup receipt",
                    )));
                }
                return None;
            }
            if self.state.sessions[id].runtime_generation() == Some(lease.generation) {
                return Some(Ok(CommandResult::RuntimeAttached { lease }));
            }
            if self.state.sessions[id].runtime_generation().is_some() {
                return Some(Err(BackendError::new(
                    ErrorCode::StaleGeneration,
                    "canonical runtime generation changed",
                )));
            }
            return None;
        }
        if let Some(expected) = self.state.runtime_intents[id].attempt {
            let Some(attempt) = self.state.runtime.start_attempt(id) else {
                return Some(Err(BackendError::new(
                    ErrorCode::Cancelled,
                    "startup ownership ended",
                )));
            };
            if attempt.identity != expected {
                return Some(Err(BackendError::new(
                    ErrorCode::Cancelled,
                    "startup attempt replaced",
                )));
            }
            if matches!(attempt.terminal, Some(Ok(_))) {
                return Some(Err(BackendError::new(
                    ErrorCode::NotRunning,
                    "attached startup runtime ownership ended",
                )));
            }
            if let Some(Err(failure)) = &attempt.terminal {
                use crate::sessions::service::StartAttemptFailure;
                let message = match failure {
                    StartAttemptFailure::Retired => {
                        return Some(Err(BackendError::new(
                            ErrorCode::Cancelled,
                            "runtime startup intent retired",
                        )));
                    }
                    StartAttemptFailure::Refused(feedback) => {
                        return Some(Err(feedback_error(key, feedback.clone())));
                    }
                    StartAttemptFailure::Failed(message) => message,
                };
                let message = message.clone();
                if !self.state.runtime_intents[id].failure_published {
                    self.state
                        .sessions
                        .get_mut(id)
                        .expect("retained session")
                        .set_runtime_state(crate::domain::RuntimeState::Crashed {
                            reason: message.clone(),
                        });
                    match self.publish_session(id) {
                        Ok(()) => {
                            self.state
                                .runtime_intents
                                .get_mut(id)
                                .expect("pending intent")
                                .failure_published = true
                        }
                        Err(error) if error.code == ErrorCode::Busy => return None,
                        Err(mut error) => {
                            error.detail =
                                format!("{}; native startup failed: {message}", error.detail);
                            return Some(Err(error));
                        }
                    }
                }
                if !self.state.runtime_intents[id].diagnostic_published {
                    let error = BackendError::new(ErrorCode::WorkerFailed, message.clone());
                    match self
                        .inner
                        .hub
                        .publish(|_| minipi_api::events::BackendEvent::Diagnostic {
                            resource: minipi_api::identity::ResourceKey::Session(key.clone()),
                            error,
                        }) {
                        Ok(_) => {
                            self.state
                                .runtime_intents
                                .get_mut(id)
                                .expect("pending intent")
                                .diagnostic_published = true
                        }
                        Err(error) if error.code == ErrorCode::Busy => return None,
                        Err(mut error) => {
                            error.detail =
                                format!("{}; native startup failed: {message}", error.detail);
                            return Some(Err(error));
                        }
                    }
                }
                return Some(Err(BackendError::new(
                    ErrorCode::WorkerFailed,
                    message.clone(),
                )));
            }
            return None;
        }
        match self.runtime_intent_reads_ready(key) {
            Ok(false) => return None,
            Err(error) => return Some(Err(error)),
            Ok(true) => {}
        }
        let selection = self.startup_selection(id);
        let prior = self
            .state
            .runtime
            .start_attempt(id)
            .map(|a| (a.identity, a.terminal.is_none()));
        let result = self.state.runtime.ensure_runtime(id, selection);
        if let Some(attempt) = self.state.runtime.start_attempt(id)
            && prior.is_none_or(|(identity, unfinished)| identity != attempt.identity || unfinished)
        {
            self.state
                .runtime_intents
                .get_mut(id)
                .expect("pending intent")
                .attempt = Some(attempt.identity);
        }
        match result {
            // An admitted first Prompt owns authorization until its reads settle.
            // Join its startup after authorization instead of terminating this observer.
            Err(ExecutionFeedback::Starting) => None,
            Ok(_) => self.advance_runtime_intent(id, key),
            Err(ExecutionFeedback::Busy) if self.state.runtime_intents[id].attempt.is_some() => {
                None
            }
            Err(ExecutionFeedback::StartFailed(_))
                if self.state.runtime_intents[id].attempt.is_some() =>
            {
                self.advance_runtime_intent(id, key)
            }
            Err(ExecutionFeedback::StartFailed(message)) => {
                Some(Err(BackendError::new(ErrorCode::WorkerFailed, message)))
            }
            Err(error) => Some(Err(feedback_error(key, error))),
        }
    }
}
