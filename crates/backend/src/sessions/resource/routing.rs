use super::{ClosePhase, EventRejection, RoutedEvent, SessionResource};
use super::{DecodedRecord, PiEvent, RuntimeEvent, RuntimeEventKind, RuntimeState, SessionId};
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
            if let RuntimeEventKind::Record(DecodedRecord::Event(pi_event)) = &event.kind
                && let Some(mut fields) = minipi_pi::process::diagnostics::event_fields(pi_event)
            {
                fields["stage"] = serde_json::json!("resource_rejected");
                fields["rejection"] = serde_json::json!(format!("{rejection:?}"));
                fields["current_generation"] = serde_json::json!(self.runtime_generation());
                minipi_pi::process::diagnostics::emit(&event.session_id, event.generation, fields);
            }
            return RoutedEvent::Rejected(rejection);
        }

        match event.kind {
            RuntimeEventKind::Record(DecodedRecord::Event(pi_event)) => {
                if matches!(pi_event.as_ref(), PiEvent::SessionLiveness { session_id, .. }
                    if session_id != &self.summary.id.0)
                    || matches!(pi_event.as_ref(), PiEvent::Subagents(minipi_domain::session::subagents::SubagentEvent::Observation(event))
                        if event.owner().is_some_and(|owner| owner != self.summary.id.0))
                {
                    return RoutedEvent::Rejected(EventRejection::ForeignSession);
                }
                self.apply_pi_event(*pi_event);
                RoutedEvent::Applied
            }
            RuntimeEventKind::Record(DecodedRecord::Response(response)) => {
                RoutedEvent::RpcResponse(Box::new(response))
            }
            RuntimeEventKind::Record(DecodedRecord::Unknown(raw)) => {
                self.apply_pi_event(PiEvent::Unknown(raw));
                RoutedEvent::Applied
            }
            RuntimeEventKind::MalformedRecord { line, error } => {
                // Preserved verbatim from the pre-extraction shell behavior.
                self.apply_pi_event(PiEvent::Diagnostic {
                    message: format!("Ignored malformed Pi RPC record: {error}. Record: {line}"),
                    origin: DiagnosticOrigin::Unspecified,
                });
                RoutedEvent::Applied
            }
            RuntimeEventKind::Stderr(line) => {
                self.apply_pi_event(PiEvent::Diagnostic {
                    message: line,
                    origin: DiagnosticOrigin::Unspecified,
                });
                RoutedEvent::Applied
            }
            RuntimeEventKind::Exited { code } => {
                self.note_exit(code);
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
        if matches!(&pi_event, PiEvent::SessionLiveness { session_id, .. }
            if session_id != &self.summary.id.0)
            || matches!(&pi_event, PiEvent::Subagents(minipi_domain::session::subagents::SubagentEvent::Observation(event))
                if event.owner().is_some_and(|owner| owner != self.summary.id.0))
        {
            return;
        }
        if let PiEvent::SessionInfoChanged { name } = pi_event {
            self.set_name(name);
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
        if let PiEvent::MessageStart { message } | PiEvent::MessageEnd { message } = &pi_event {
            self.cache_first_message(message);
        }
        if matches!(pi_event, PiEvent::AgentSettled) {
            // A background session raises its badge; the foreground session does not.
            self.summary.unread_activity = !self.presentation.is_active();
        }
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
        let next_state = runtime_state_after(&pi_event, &self.summary.runtime_state);
        if let Some(mut fields) = minipi_pi::process::diagnostics::event_fields(&pi_event) {
            fields["stage"] = serde_json::json!("resource_applied");
            fields["before"] = serde_json::json!(state_label(&self.summary.runtime_state));
            fields["after"] = serde_json::json!(state_label(&next_state));
            minipi_pi::process::diagnostics::emit(
                &self.summary.id,
                self.runtime.generation,
                fields,
            );
        }
        self.summary.runtime_state = next_state;
        self.conversation.apply(pi_event);
        if source_len != self.conversation.timeline.len() {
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
        self.runtime.attached = false;
        self.transcript_revision.retire();
        if self.conversation.finish_work(std::time::Instant::now()) {
            self.transcript_revision.sources += 1;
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

// Never format Crashed.reason: it can contain provider or extension payloads.
fn state_label(state: &RuntimeState) -> &'static str {
    match state {
        RuntimeState::Dormant => "dormant",
        RuntimeState::Starting => "starting",
        RuntimeState::Idle => "idle",
        RuntimeState::Running => "running",
        RuntimeState::Retrying => "retrying",
        RuntimeState::Compacting => "compacting",
        RuntimeState::WaitingForInput => "waiting_for_input",
        RuntimeState::Stopping => "stopping",
        RuntimeState::Crashed { .. } => "crashed",
    }
}

#[cfg(test)]
mod diagnostics_tests {
    use super::*;
    #[test]
    fn error_end_and_compaction_preserve_busy_until_settlement_without_reason_payloads() {
        let mut state = RuntimeState::Running;
        for event in [
            PiEvent::AgentEnd { will_retry: false },
            PiEvent::CompactionStart {
                raw: serde_json::json!({"secret":"BODY"}),
            },
            PiEvent::CompactionEnd {
                result: None,
                aborted: false,
                will_retry: false,
                error_message: None,
                raw: serde_json::Value::Null,
            },
            PiEvent::AgentSettled,
        ] {
            let fields = minipi_pi::process::diagnostics::event_fields(&event).unwrap();
            assert!(!fields.to_string().contains("BODY"));
            state = runtime_state_after(&event, &state);
        }
        assert_eq!(state_label(&state), "idle");
        assert_eq!(
            state_label(&RuntimeState::Crashed {
                reason: "SECRET".into()
            }),
            "crashed"
        );
        assert_eq!(
            runtime_state_after(
                &PiEvent::AgentEnd { will_retry: false },
                &RuntimeState::Running
            ),
            RuntimeState::Running
        );
    }
}
