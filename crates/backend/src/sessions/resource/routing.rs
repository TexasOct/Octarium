use super::{
    ClosePhase, DecodedRecord, EventRejection, PiEvent, RoutedEvent, RuntimeEvent,
    RuntimeEventKind, RuntimeState, SessionId, SessionResource,
};
use crate::domain::{ActivityState, ConversationPhase, DiagnosticOrigin};

impl SessionResource {
    /// Routes one normalized runtime event to its owner resource.
    ///
    /// The resource first checks session identity, close phase, and runtime
    /// generation, so an event for another session, a superseded generation, or
    /// a released resource can never mutate this state. Typed Pi events are
    /// applied to the conversation projection. An RPC response is returned to
    /// the caller untouched: the session controller owns response correlation
    /// and projection, and this resource never decodes one.
    pub fn route_runtime_event(&mut self, event: RuntimeEvent) -> RoutedEvent {
        if let Some(rejection) = self.rejection_for(&event.session_id, event.generation) {
            event.observation.trace(
                self.logger.as_ref(),
                &event.session_id.0,
                event.generation,
                "resource",
                "rejected",
                ("unknown", "unknown"),
            );
            return RoutedEvent::Rejected(rejection);
        }

        match event.kind {
            RuntimeEventKind::Record(DecodedRecord::Event(pi_event)) => {
                if matches!(pi_event.as_ref(), PiEvent::SessionLiveness { session_id, .. }
                    if session_id != &self.summary.id.0)
                    || matches!(pi_event.as_ref(), PiEvent::Subagents(minipi_domain::session::subagents::SubagentEvent::Observation(event))
                        if event.owner().is_some_and(|owner| owner != self.summary.id.0))
                {
                    event.observation.trace(
                        self.logger.as_ref(),
                        &event.session_id.0,
                        event.generation,
                        "resource",
                        "rejected",
                        ("unknown", "unknown"),
                    );
                    return RoutedEvent::Rejected(EventRejection::ForeignSession);
                }
                self.apply_observed_pi_event_at(
                    *pi_event,
                    std::time::Instant::now(),
                    &event.observation,
                );
                RoutedEvent::Applied
            }
            RuntimeEventKind::Record(DecodedRecord::Response(response)) => {
                RoutedEvent::RpcResponse(Box::new(response))
            }
            RuntimeEventKind::Record(DecodedRecord::Unknown(raw)) => {
                self.apply_observed_pi_event_at(
                    PiEvent::Unknown(raw),
                    std::time::Instant::now(),
                    &event.observation,
                );
                RoutedEvent::Applied
            }
            RuntimeEventKind::MalformedRecord { line, error } => {
                // Preserved verbatim from the pre-extraction shell behavior.
                self.apply_observed_pi_event_at(
                    PiEvent::Diagnostic {
                        message: format!(
                            "Ignored malformed Pi RPC record: {error}. Record: {line}"
                        ),
                        origin: DiagnosticOrigin::Unspecified,
                    },
                    std::time::Instant::now(),
                    &event.observation,
                );
                RoutedEvent::Applied
            }
            RuntimeEventKind::Stderr(line) => {
                self.apply_observed_pi_event_at(
                    PiEvent::Diagnostic {
                        message: line,
                        origin: DiagnosticOrigin::Unspecified,
                    },
                    std::time::Instant::now(),
                    &event.observation,
                );
                RoutedEvent::Applied
            }
            RuntimeEventKind::Exited { code } => {
                self.note_observed_exit(code, &event.observation);
                RoutedEvent::RuntimeExited { code }
            }
        }
    }

    pub(crate) fn rejection_for(
        &self,
        session_id: &SessionId,
        generation: u64,
    ) -> Option<EventRejection> {
        if self.summary.id != *session_id {
            return Some(EventRejection::ForeignSession);
        }
        match self.close {
            ClosePhase::Closed => return Some(EventRejection::Disposed),
            ClosePhase::Stopping { .. } => return Some(EventRejection::Closing),
            ClosePhase::ForceStopping { .. } => return Some(EventRejection::Closing),
            ClosePhase::Open | ClosePhase::Decision { .. } => {}
        }
        if !self.runtime.attached || self.runtime.generation != generation {
            return Some(EventRejection::StaleGeneration);
        }
        None
    }

    pub fn apply_pi_event(&mut self, pi_event: PiEvent) {
        self.apply_pi_event_at(pi_event, std::time::Instant::now());
    }

    pub(super) fn apply_pi_event_at(&mut self, pi_event: PiEvent, now: std::time::Instant) {
        self.apply_local_pi_event(pi_event, now);
    }
    fn apply_local_pi_event(
        &mut self,
        pi_event: PiEvent,
        now: std::time::Instant,
    ) -> minipi_pi::instrumentation::RuntimeObservation {
        let observation = self
            .observation_producer
            .observe(minipi_pi::instrumentation::ObservationSource::Synthetic);
        observation.trace(
            self.logger.as_ref(),
            &self.summary.id.0,
            self.runtime.generation,
            "created",
            "received",
            ("unknown", "unknown"),
        );
        self.apply_observed_pi_event_at(pi_event, now, &observation);
        observation
    }
    #[cfg(test)]
    pub(crate) fn apply_test_local_pi_event(
        &mut self,
        event: PiEvent,
    ) -> minipi_pi::instrumentation::RuntimeObservation {
        self.apply_local_pi_event(event, std::time::Instant::now())
    }
    fn apply_observed_pi_event_at(
        &mut self,
        mut pi_event: PiEvent,
        now: std::time::Instant,
        observation: &minipi_pi::instrumentation::RuntimeObservation,
    ) {
        if matches!(&pi_event, PiEvent::SessionLiveness { session_id, .. }
            if session_id != &self.summary.id.0)
            || matches!(&pi_event, PiEvent::Subagents(minipi_domain::session::subagents::SubagentEvent::Observation(event))
                if event.owner().is_some_and(|owner| owner != self.summary.id.0))
        {
            observation.trace(
                self.logger.as_ref(),
                &self.summary.id.0,
                self.runtime.generation,
                "resource",
                "rejected",
                ("unknown", "unknown"),
            );
            return;
        }
        let before = crate::instrumentation::state(&self.summary.runtime_state);
        let parent_was_settled = self.runtime.parent_settled;
        if let PiEvent::SessionInfoChanged { name } = pi_event {
            self.set_name(name);
            observation.trace(
                self.logger.as_ref(),
                &self.summary.id.0,
                self.runtime.generation,
                "resource",
                "applied",
                (before, before),
            );
            return;
        }
        if let PiEvent::EntryAppended { mut entry } = pi_event {
            if let minipi_domain::session::history::SessionEntryKind::Message(message) =
                &mut entry.kind
            {
                self.cache_first_message(message);
                // The persisted row is the final projection of this message.
                self.label_live_user_message(message);
            }
            for effect in self.conversation.apply_appended_entry(entry) {
                match effect {
                    minipi_domain::HistoryEffect::SessionName(name) => self.set_name(name),
                }
            }
            // Committed entries can replace prior live rows. Invalidate source
            // indices without completing or discarding the active stream epoch.
            self.transcript_revision.sources += 1;
            self.transcript_revision.completed.clear();
            observation.trace(
                self.logger.as_ref(),
                &self.summary.id.0,
                self.runtime.generation,
                "resource",
                "applied",
                (before, before),
            );
            return;
        }
        if matches!(pi_event, PiEvent::AgentSettled) {
            self.runtime.parent_settled = true;
        } else if matches!(
            pi_event,
            PiEvent::AgentStart
                | PiEvent::TurnStart
                | PiEvent::RetryStart { .. }
                | PiEvent::CompactionStart { .. }
        ) {
            self.runtime.parent_settled = false;
        }
        if let PiEvent::MessageEnd { message } = &mut pi_event {
            // A live user row is replaced by its persisted entry below; pair the
            // owed command here so both projections show it.
            self.label_live_user_message(message);
        }
        if let PiEvent::MessageStart { message } | PiEvent::MessageEnd { message } = &pi_event {
            self.cache_first_message(message);
        }
        if matches!(pi_event, PiEvent::AgentSettled) {
            // A background session raises its badge; the foreground session does not.
            self.summary.unread_activity = !self.presentation.is_active();
        }
        self.observe_tool_clock(&pi_event, now);
        let source_len = self.conversation.timeline.len();
        let generation = self.runtime_generation();
        match &pi_event {
            PiEvent::ThinkingLevelChanged { level } => {
                if !self.settings.operation.as_ref().is_some_and(|op| {
                    matches!(
                        op.stage,
                        super::settings::SettingsStage::Setting
                            | super::settings::SettingsStage::Synchronizing
                    )
                }) && let Some(state) = self.settings.confirmed.as_mut()
                {
                    state.thinking_level = Some(level.clone());
                }
            }
            PiEvent::MessageStart { message } => {
                self.transcript_revision.stream += 1;
                self.transcript_revision
                    .start(generation, message.role.clone());
                if let Some(active) = self.transcript_revision.active.as_mut() {
                    active.tool_call_id = message.tool_call_id.clone();
                    active.tool_name = message.tool_name.clone();
                    active.is_error = message.is_error;
                }
            }
            PiEvent::MessageUpdate { .. } => {
                self.transcript_revision.stream += 1;
                if self.transcript_revision.active.is_none() {
                    self.transcript_revision.start(
                        generation,
                        crate::domain::session::message::MessageRole::Assistant,
                    );
                }
            }
            PiEvent::MessageEnd { .. } => self.transcript_revision.stream += 1,
            PiEvent::SessionInfoChanged { .. }
            | PiEvent::EntryAppended { .. }
            | PiEvent::AgentStart
            | PiEvent::AgentEnd { .. }
            | PiEvent::AgentSettled
            | PiEvent::TurnStart
            | PiEvent::TurnEnd { .. }
            | PiEvent::ToolStart { .. }
            | PiEvent::ToolUpdate { .. }
            | PiEvent::ToolEnd { .. }
            | PiEvent::QueueUpdate { .. }
            | PiEvent::RetryStart { .. }
            | PiEvent::RetryEnd { .. }
            | PiEvent::CompactionStart { .. }
            | PiEvent::CompactionEnd { .. }
            | PiEvent::ExtensionRequest(_)
            | PiEvent::Subagents(_)
            | PiEvent::SessionLiveness { .. }
            | PiEvent::ExtensionNotification { .. }
            | PiEvent::ExtensionStatus { .. }
            | PiEvent::ExtensionWidget { .. }
            | PiEvent::ExtensionTitle { .. }
            | PiEvent::ExtensionEditorText { .. }
            | PiEvent::ExtensionError { .. }
            | PiEvent::BashUpdate { .. }
            | PiEvent::Diagnostic { .. }
            | PiEvent::Unknown(_) => {}
        }
        // Only completion needs the old block correspondence. Other events do
        // not clone the stream or committed payloads.
        let completion = match &pi_event {
            PiEvent::MessageEnd { .. } => {
                Some(self.conversation.streaming.as_ref().map(|stream| {
                    stream
                        .blocks
                        .iter()
                        .map(|(index, block)| (*index, super::BlockIdentity::of(block)))
                        .collect()
                }))
            }
            _ => None,
        };
        let previous_phase = self.conversation.phase.clone();
        let compaction_end = matches!(pi_event, PiEvent::CompactionEnd { .. });
        let next_state = runtime_state_after(&pi_event, &self.summary.runtime_state);
        if !compaction_end {
            self.summary.runtime_state = next_state.clone();
        }
        let event_schema = match &pi_event {
            PiEvent::AgentSettled if !parent_was_settled => {
                Some(&crate::instrumentation::PARENT_SETTLED)
            }
            PiEvent::RetryStart { .. } => Some(&crate::instrumentation::RETRY_SCHEDULED),
            PiEvent::RetryEnd { success: true, .. } => {
                Some(&crate::instrumentation::RETRY_RECOVERED)
            }
            PiEvent::CompactionStart { .. } => Some(&crate::instrumentation::COMPACTION_STARTED),
            PiEvent::CompactionEnd { .. } => Some(&crate::instrumentation::COMPACTION_FINISHED),
            _ => None,
        };
        let retry_numbers = match &pi_event {
            PiEvent::RetryStart { raw } => Some((
                raw.get("attempt").and_then(|v| v.as_u64()),
                raw.get("maxAttempts").and_then(|v| v.as_u64()),
                raw.get("delayMs").and_then(|v| v.as_u64()),
            )),
            _ => None,
        };
        let compaction = match &pi_event {
            PiEvent::CompactionEnd {
                aborted,
                will_retry,
                error_message,
                ..
            } => Some((*aborted, *will_retry, error_message.is_some())),
            _ => None,
        };
        let retry_event = matches!(&pi_event, PiEvent::RetryEnd { .. });
        self.conversation.apply(pi_event);
        if compaction_end && self.conversation.phase != previous_phase {
            self.summary.runtime_state = next_state;
        }
        let after = crate::instrumentation::state(&self.summary.runtime_state);
        observation.trace(
            self.logger.as_ref(),
            &self.summary.id.0,
            self.runtime.generation,
            "resource",
            "applied",
            (before, after),
        );
        if let Some(logger) = &self.logger {
            let schema = event_schema.or_else(|| {
                (before != after && !retry_event).then_some(&crate::instrumentation::STATE_CHANGED)
            });
            if let Some(schema) = schema {
                logger.emit(
                    schema,
                    &observation.context(logger, &self.summary.id.0, self.runtime.generation),
                    |f| {
                        f.label("before", before);
                        f.label("after", after);
                        if let Some((attempt, max, delay)) = retry_numbers {
                            if let Some(attempt) = attempt {
                                f.unsigned("attempt", attempt);
                            }
                            if let Some(max) = max {
                                f.unsigned("max_attempts", max);
                            }
                            if let Some(delay) = delay {
                                f.unsigned("delay_ms", delay);
                            }
                        }
                        if let Some((aborted, will_retry, error_present)) = compaction {
                            f.boolean("aborted", aborted);
                            f.boolean("will_retry", will_retry);
                            f.boolean("error_present", error_present);
                        }
                    },
                );
            }
        }
        if source_len != self.conversation.timeline.len() || compaction.is_some() {
            self.transcript_revision.sources += 1;
        }
        if let Some(old_blocks) = completion {
            self.transcript_revision.complete(
                old_blocks.as_ref(),
                &self.conversation.timeline[source_len..],
                source_len,
                generation,
            );
        }
        self.observe_work_clock(now);
    }

    pub fn note_exit(&mut self, code: Option<i32>) {
        let observation = self
            .observation_producer
            .observe(minipi_pi::instrumentation::ObservationSource::Synthetic);
        self.note_observed_exit(code, &observation);
    }
    pub(crate) fn note_observed_exit(
        &mut self,
        code: Option<i32>,
        observation: &minipi_pi::instrumentation::RuntimeObservation,
    ) {
        let was_attached = self.runtime.attached;
        let before = crate::instrumentation::state(&self.summary.runtime_state);
        self.omit_running_tool_timings();
        if self.conversation.interrupt_compaction() {
            self.transcript_revision.sources += 1;
        }
        self.conversation.subagent_observation.disconnect();
        self.conversation.subagents = None;
        self.conversation.subagent_inspections.clear();
        self.conversation.session_liveness = None;
        self.conversation.subagent_status_uncertain = false;
        self.settings.invalidate_runtime();
        let settled = matches!(self.conversation.phase, ConversationPhase::Settled)
            || (self.conversation.phase == ConversationPhase::Failed
                && self.runtime.parent_settled);
        self.summary.runtime_state =
            if matches!(self.summary.runtime_state, RuntimeState::Crashed { .. }) {
                self.summary.runtime_state.clone()
            } else if settled {
                RuntimeState::Dormant
            } else {
                RuntimeState::Crashed {
                    reason: format!("Pi RPC exited with status {code:?}"),
                }
            };
        if !settled {
            for activity in self.conversation.activities.values_mut() {
                if activity.state == ActivityState::Running {
                    activity.state = ActivityState::Interrupted;
                }
            }
        }
        if was_attached && let Some(logger) = &self.logger {
            logger.emit(
                if !settled {
                    &crate::instrumentation::WORK_INTERRUPTED
                } else {
                    &crate::instrumentation::STATE_CHANGED
                },
                &observation.context(logger, &self.summary.id.0, self.runtime.generation),
                |f| {
                    if !settled {
                        f.label("cause", "unknown");
                    }
                    f.label("before", before);
                    f.label(
                        "after",
                        crate::instrumentation::state(&self.summary.runtime_state),
                    );
                },
            );
        }
        observation.trace(
            self.logger.as_ref(),
            &self.summary.id.0,
            self.runtime.generation,
            "resource",
            "applied",
            (
                before,
                crate::instrumentation::state(&self.summary.runtime_state),
            ),
        );
        self.runtime.attached = false;
        self.transcript_revision.retire();
        if self.conversation.finish_work(std::time::Instant::now()) {
            self.transcript_revision.sources += 1;
        }
    }

    /// Omit unfinished observations at confirmed terminal boundaries. A stop
    /// request alone is not a completion; no fabricated end time is recorded.
    pub(super) fn omit_running_tool_timings(&mut self) {
        use minipi_domain::session::activity::ActivityTiming;
        self.conversation
            .tool_timings
            .retain(|_, observed| !matches!(observed.timing, ActivityTiming::Running { .. }));
        for observed in self.tool_clocks.values_mut() {
            if observed
                .as_ref()
                .is_some_and(|value| matches!(value.timing, ActivityTiming::Running { .. }))
            {
                *observed = None;
            }
        }
    }

    fn observe_tool_clock(&mut self, event: &PiEvent, now: std::time::Instant) {
        use minipi_domain::session::activity::{ActivityTiming, ObservedToolTiming};
        let (id, name, start) = match event {
            PiEvent::ToolStart {
                tool_call_id,
                tool_name,
                ..
            } => (tool_call_id, tool_name, true),
            PiEvent::ToolEnd {
                tool_call_id,
                tool_name,
                ..
            } => (tool_call_id, tool_name, false),
            PiEvent::AgentSettled => {
                self.omit_running_tool_timings();
                return;
            }
            PiEvent::MessageEnd { message } if message.was_aborted() => {
                self.omit_running_tool_timings();
                return;
            }
            _ => return,
        };
        // Only an attached runtime can establish local event observations.
        if !self.runtime.attached {
            return;
        }
        use std::collections::btree_map::Entry;
        match self.tool_clocks.entry(id.clone()) {
            Entry::Vacant(entry) => {
                // A reused ID from an earlier generation cannot borrow its
                // completed value or safely identify a new transcript row.
                let observed =
                    (start && !self.conversation.tool_timings.contains_key(id)).then(|| {
                        ObservedToolTiming {
                            tool_name: name.clone(),
                            timing: ActivityTiming::Running { started_at: now },
                        }
                    });
                entry.insert(observed);
            }
            Entry::Occupied(mut entry) => {
                // History reconciliation may have invalidated this identity.
                // A delayed/duplicate completion must not resurrect its value.
                if !self.conversation.tool_timings.contains_key(id) {
                    *entry.get_mut() = None;
                }
                if let Some(observed) = entry.get_mut() {
                    if observed.tool_name != *name
                        || (start && matches!(observed.timing, ActivityTiming::Completed { .. }))
                    {
                        // No attempt sequence exists: duplicate vs ID reuse is
                        // ambiguous after completion, so omit rather than lie.
                        *entry.get_mut() = None;
                    } else if !start && let ActivityTiming::Running { started_at } = observed.timing
                    {
                        observed.timing = ActivityTiming::Completed {
                            elapsed: now.saturating_duration_since(started_at),
                        };
                    }
                }
            }
        }
        if let Some(observed) = self.tool_clocks.get(id).and_then(Option::as_ref) {
            self.conversation
                .tool_timings
                .insert(id.clone(), observed.clone());
        } else {
            self.conversation.tool_timings.remove(id);
        }
    }

    pub(super) fn observe_work_clock(&mut self, now: std::time::Instant) {
        match self.summary.runtime_state {
            RuntimeState::Running | RuntimeState::Retrying | RuntimeState::Compacting => {
                self.conversation.start_work(now);
            }
            RuntimeState::Starting | RuntimeState::Stopping => {}
            _ => {
                if self.conversation.finish_work(now) {
                    self.transcript_revision.sources += 1;
                }
            }
        }
    }
}

/// Runtime-state transition for one typed Pi event.
///
/// This is the resource-side single source of truth for the catalog badge. It
/// replaces the shell-level helper of the same shape once session resources own
/// runtime state.
pub(super) fn runtime_state_after(event: &PiEvent, current: &RuntimeState) -> RuntimeState {
    match event {
        PiEvent::AgentStart | PiEvent::TurnStart => RuntimeState::Running,
        // Custom/subagent, system and echoed user messages can arrive outside
        // a parent turn. Their transcript streaming phase is not delivery
        // authority: promoting them would bind an idle composer to a queue
        // draft until the next settlement, hiding the visible Prompt.
        PiEvent::MessageStart { message }
            if message.role == crate::pi::protocol::MessageRole::Assistant =>
        {
            RuntimeState::Running
        }
        PiEvent::AgentSettled => RuntimeState::Idle,
        PiEvent::RetryStart { .. } => RuntimeState::Retrying,
        PiEvent::RetryEnd { .. } => RuntimeState::Running,
        PiEvent::CompactionStart { .. } => RuntimeState::Compacting,
        PiEvent::CompactionEnd { will_retry, .. } => {
            if *will_retry {
                RuntimeState::Retrying
            } else {
                RuntimeState::Running
            }
        }
        PiEvent::ExtensionRequest(_) => RuntimeState::WaitingForInput,
        PiEvent::ExtensionError { .. } => current.clone(),
        _ => current.clone(),
    }
}
