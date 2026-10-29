//! The only live-session wire adaptation. Supervisor framing, filtering and
//! physical stop/drain custody stay in the process owner.
use std::time::Duration;

use minipi_agent::{
    AgentCommandError, AgentEnvelope, AgentEvent, AgentResponse, AgentRuntimeHost, AgentStartError,
    AgentStatus, AgentStopOutcome, ExtensionReply, HistoryAnchor, PromptDelivery, ResponsePayload,
    SessionIntent, intent::ExtensionAnswer,
};
use minipi_domain::SessionId;

use crate::{
    process::{
        RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeStatus, RuntimeStopOutcome,
        RuntimeSupervisor,
    },
    protocol::{self, DecodedRecord, PiEvent},
};

pub fn encode_intent(intent: SessionIntent) -> Result<serde_json::Value, AgentCommandError> {
    use serde_json::json;
    Ok(match intent {
        SessionIntent::Prompt {
            text,
            images,
            delivery,
        } => {
            let mut command = minipi_domain::session::prompt::prompt_command(&text, &images);
            match delivery {
                PromptDelivery::Now => {}
                PromptDelivery::Steer => command["streamingBehavior"] = "steer".into(),
                PromptDelivery::FollowUp => command["streamingBehavior"] = "followUp".into(),
            }
            command
        }
        SessionIntent::SetModel { model } => {
            json!({"type":"set_model","provider":model.provider,"modelId":model.id})
        }
        SessionIntent::SetThinking { level } => {
            json!({"type":"set_thinking_level","level":level.as_str()})
        }
        SessionIntent::RenameSession { name } => {
            json!({"type":"set_session_name","name":name.unwrap_or_default()})
        }
        SessionIntent::Compact { instructions } => {
            serde_json::to_value(protocol::PiCommand::Compact {
                custom_instructions: instructions,
            })
            .expect("typed command")
        }
        SessionIntent::ClearQueue => json!({"type":"clear_queue"}),
        SessionIntent::Abort => json!({"type":"abort"}),
        SessionIntent::ReadSelection => json!({"type":"get_state"}),
        SessionIntent::ReadModels => json!({"type":"get_available_models"}),
        SessionIntent::ReadThinkingLevels => json!({"type":"get_available_thinking_levels"}),
        SessionIntent::DiscoverCommands => json!({"type":"get_commands"}),
        SessionIntent::ReadHistory { anchor } => match anchor {
            HistoryAnchor::Head => json!({"type":"get_entries"}),
            HistoryAnchor::After(since) => json!({"type":"get_entries","since":since}),
        },
        SessionIntent::RunBash { command } => json!({"type":"bash","command":command}),
    })
}

impl From<RuntimeCommandError> for AgentCommandError {
    fn from(error: RuntimeCommandError) -> Self {
        match error {
            RuntimeCommandError::NotRunning { session_id } => Self::NotRunning { session_id },
            RuntimeCommandError::Stopping { session_id } => Self::Stopping { session_id },
            RuntimeCommandError::Disconnected { session_id } => Self::Disconnected { session_id },
            RuntimeCommandError::Backpressure {
                session_id,
                capacity,
            } => Self::Backpressure {
                session_id,
                capacity,
            },
            RuntimeCommandError::InvalidCommand => Self::InvalidCommand,
        }
    }
}
impl From<RuntimeStatus> for AgentStatus {
    fn from(status: RuntimeStatus) -> Self {
        match status {
            RuntimeStatus::Running { generation } => Self::Running { generation },
            RuntimeStatus::Stopping { generation } => Self::Stopping { generation },
            RuntimeStatus::NotRunning => Self::NotRunning,
        }
    }
}
impl From<RuntimeStopOutcome> for AgentStopOutcome {
    fn from(outcome: RuntimeStopOutcome) -> Self {
        match outcome {
            RuntimeStopOutcome::Stopped {
                session_id,
                generation,
                code,
            } => Self::Stopped {
                session_id,
                generation,
                code,
            },
            RuntimeStopOutcome::Forced {
                session_id,
                generation,
                code,
            } => Self::Forced {
                session_id,
                generation,
                code,
            },
            RuntimeStopOutcome::TimedOut {
                session_id,
                generation,
            } => Self::TimedOut {
                session_id,
                generation,
            },
            RuntimeStopOutcome::NotRunning { session_id } => Self::NotRunning { session_id },
        }
    }
}
impl From<protocol::ExtensionUiResponse> for ExtensionReply {
    fn from(response: protocol::ExtensionUiResponse) -> Self {
        use protocol::ExtensionUiResponsePayload as P;
        Self {
            id: response.id,
            answer: match response.payload {
                P::Value { value } => ExtensionAnswer::Value(value),
                P::Confirm { confirmed } => ExtensionAnswer::Confirmed(confirmed),
                P::Cancelled { .. } => ExtensionAnswer::Cancelled,
            },
        }
    }
}
impl From<ExtensionReply> for protocol::ExtensionUiResponse {
    fn from(reply: ExtensionReply) -> Self {
        use protocol::ExtensionUiResponsePayload as P;
        Self::new(
            reply.id,
            match reply.answer {
                ExtensionAnswer::Value(value) => P::Value { value },
                ExtensionAnswer::Confirmed(confirmed) => P::Confirm { confirmed },
                ExtensionAnswer::Cancelled => P::Cancelled { cancelled: true },
            },
        )
    }
}

/// Decode using the accepted operation when available. The peer's optional
/// command remains intact so foreign/ambiguous answers cannot consume custody.
pub fn normalize_response(
    response: protocol::RpcResponse,
    accepted: Option<&str>,
) -> AgentResponse {
    let data = response.data.clone().unwrap_or(serde_json::Value::Null);
    let operation = accepted.or(response.command.as_deref());
    let selection_metadata =
        (operation == Some("get_state")).then(|| minipi_agent::response::SelectionMetadata {
            session_id: data
                .get("sessionId")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned),
            name: match data.get("sessionName") {
                None | Some(serde_json::Value::Null) => Some(None),
                Some(serde_json::Value::String(value)) => Some(Some(value.clone())),
                _ => None,
            },
            file: data
                .get("sessionFile")
                .and_then(serde_json::Value::as_str)
                .map(Into::into),
        });
    let payload = match operation {
        Some("get_commands") => {
            ResponsePayload::Commands(super::subagents::command_inventory(&data))
        }
        Some("get_state") => {
            ResponsePayload::Selection(protocol::decode_selection(data).map(Into::into))
        }
        Some("set_model") => ResponsePayload::Model(protocol::decode_model(data).map(Into::into)),
        Some("get_available_models") => ResponsePayload::Models(
            protocol::decode_models(data).map(|v| v.into_iter().map(Into::into).collect()),
        ),
        Some("get_available_thinking_levels") => ResponsePayload::ThinkingLevels(
            protocol::decode_levels(data).map(|v| v.into_iter().map(Into::into).collect()),
        ),
        Some("get_entries") => ResponsePayload::History(
            response
                .data
                .clone()
                .map(crate::history::entry::decode_history_batch),
        ),
        Some("clear_queue") => {
            let clear = protocol::decode_cleared_queue(data);
            ResponsePayload::ClearedQueue(minipi_agent::ClearedQueue {
                steering: clear.steering,
                follow_up: clear.follow_up,
            })
        }
        Some("prompt") => ResponsePayload::Prompt {
            queued: data.get("disposition").and_then(serde_json::Value::as_str) == Some("queued"),
        },
        Some("compact") => {
            ResponsePayload::Compaction(crate::protocol::normalize_compaction_result(data))
        }
        Some("abort" | "set_thinking_level" | "set_session_name") => ResponsePayload::Ack,
        _ => ResponsePayload::Other,
    };
    let output = (matches!(operation, Some("bash")) || matches!(payload, ResponsePayload::Other))
        .then_some(response.data)
        .flatten();
    AgentResponse {
        id: response.id,
        command: response.command.map(|tag| operation_from_wire(&tag)),
        success: response.success,
        error: response.error,
        payload,
        selection_metadata,
        output,
    }
}
impl From<protocol::RpcResponse> for AgentResponse {
    fn from(response: protocol::RpcResponse) -> Self {
        normalize_response(response, None)
    }
}
/// Foreign liveness carries identity which SessionEvent intentionally omits.
/// Validate before From<PiEvent>, preserving the rejection as an explicit fact.
pub fn normalize_event(event: RuntimeEvent, accepted: Option<&str>) -> AgentEnvelope {
    let kind = match event.kind {
        RuntimeEventKind::Record(DecodedRecord::Event(pi)) => {
            if matches!(pi.as_ref(), PiEvent::SessionLiveness { session_id, .. } if session_id != &event.session_id.0)
                || matches!(pi.as_ref(), PiEvent::Subagents(minipi_domain::session::subagents::SubagentEvent::Observation(value)) if value.owner().is_some_and(|owner| owner != event.session_id.0))
            {
                AgentEvent::ForeignSession
            } else {
                AgentEvent::Session((*pi).into())
            }
        }
        RuntimeEventKind::Record(DecodedRecord::Response(response)) => {
            AgentEvent::Response(Box::new(normalize_response(response, accepted)))
        }
        RuntimeEventKind::Record(DecodedRecord::Unknown(raw)) => {
            AgentEvent::Session(minipi_domain::session::event::SessionEvent::Unknown(raw))
        }
        RuntimeEventKind::MalformedRecord { line, error } => {
            AgentEvent::MalformedRecord { line, error }
        }
        RuntimeEventKind::Stderr(line) => AgentEvent::Stderr(line),
        RuntimeEventKind::Exited { code } => AgentEvent::Exited { code },
    };
    AgentEnvelope {
        session_id: event.session_id,
        generation: event.generation,
        observation: event.observation,
        kind,
    }
}
impl From<RuntimeEvent> for AgentEnvelope {
    fn from(event: RuntimeEvent) -> Self {
        normalize_event(event, None)
    }
}

impl AgentRuntimeHost for RuntimeSupervisor {
    fn set_logger(&mut self, logger: Option<minipi_logging::Logger>) {
        RuntimeSupervisor::set_logger(self, logger);
    }
    fn bind_session_identity(&mut self, id: &SessionId, context: minipi_logging::LogContext) {
        RuntimeSupervisor::bind_session_identity(self, id, context);
    }
    fn set_event_ready_wake(&mut self, wake: Option<minipi_agent::AgentWake>) {
        RuntimeSupervisor::set_event_ready_wake(self, wake);
    }
    fn status(&self, id: &SessionId) -> AgentStatus {
        RuntimeSupervisor::status(self, id).into()
    }
    fn start(&mut self, request: minipi_agent::AgentLaunchRequest) -> Result<u64, AgentStartError> {
        let file = request
            .resume
            .as_ref()
            .and_then(minipi_agent::NativeSessionRef::as_file);
        let invalid = if request.resume.is_some() && file.is_none() {
            Some(AgentStartError::InvalidResume {
                detail: "Pi requires a file-backed resume reference".into(),
            })
        } else if request.storage_root.is_none() {
            Some(AgentStartError::Transport {
                detail: "launch requires captured storage authority".into(),
                phase: "adoption",
                reason: "invalid_input",
            })
        } else {
            None
        };
        if let Some(error) = invalid {
            self.abandon_start_identity();
            return Err(error);
        }
        let id = request.session;
        let generation = RuntimeSupervisor::start_selected(
            self,
            id.clone(),
            &request.workspace,
            request
                .storage_root
                .as_deref()
                .expect("validated storage authority"),
            file,
            &request.selection.into(),
        )
        .map_err(|error| {
            if let Some(typed) = error.downcast_ref::<crate::process::RuntimeStartError>() {
                return match typed {
                    crate::process::RuntimeStartError::Stopping {
                        session_id,
                        generation,
                    } => AgentStartError::Stopping {
                        session_id: session_id.clone(),
                        generation: *generation,
                    },
                    crate::process::RuntimeStartError::Capacity { capacity } => {
                        AgentStartError::Capacity {
                            capacity: *capacity,
                        }
                    }
                };
            }
            let (phase, reason) = error
                .downcast_ref::<crate::process::RuntimeStartPhaseError>()
                .map(|e| (e.phase, e.reason))
                .unwrap_or(("unknown", "unknown"));
            AgentStartError::Transport {
                detail: error.to_string(),
                phase,
                reason,
            }
        })?;
        self.agent_pending
            .retain(|(session, live, _), _| session != &id || *live == generation);
        Ok(generation)
    }
    fn send(
        &mut self,
        id: &SessionId,
        intent: SessionIntent,
    ) -> Result<minipi_agent::Receipt, AgentCommandError> {
        let kind = intent.name().to_owned();
        let generation = RuntimeSupervisor::status(self, id);
        let request = RuntimeSupervisor::send_command(self, id, encode_intent(intent)?)?;
        if let RuntimeStatus::Running { generation } = generation {
            self.agent_pending
                .insert((id.clone(), generation, request.clone()), kind);
        }
        Ok(minipi_agent::Receipt(request))
    }
    fn extension_response_typed(
        &mut self,
        id: &SessionId,
        reply: ExtensionReply,
    ) -> Result<(), AgentCommandError> {
        RuntimeSupervisor::extension_response_typed(self, id, reply.into()).map_err(|error| {
            error
                .downcast_ref::<RuntimeCommandError>()
                .cloned()
                .map(Into::into)
                .unwrap_or(AgentCommandError::InvalidCommand)
        })
    }
    fn stop(&mut self, id: &SessionId, timeout: Duration) -> AgentStopOutcome {
        RuntimeSupervisor::stop(self, id, timeout).into()
    }
    fn poll(&mut self) -> Vec<AgentEnvelope> {
        RuntimeSupervisor::poll(self)
            .into_iter()
            .map(|event| {
                let accepted = if let RuntimeEventKind::Record(DecodedRecord::Response(response)) =
                    &event.kind
                {
                    response
                        .id
                        .as_ref()
                        .and_then(|id| {
                            self.agent_pending.get(&(
                                event.session_id.clone(),
                                event.generation,
                                id.clone(),
                            ))
                        })
                        .cloned()
                } else {
                    None
                };
                if let RuntimeEventKind::Record(DecodedRecord::Response(response)) = &event.kind
                    && response
                        .command
                        .as_deref()
                        .is_none_or(|kind| accepted.as_deref() == Some(kind))
                    && let Some(id) = &response.id
                {
                    self.agent_pending.remove(&(
                        event.session_id.clone(),
                        event.generation,
                        id.clone(),
                    ));
                }
                if matches!(event.kind, RuntimeEventKind::Exited { .. }) {
                    self.agent_pending.retain(|(id, generation, _), _| {
                        id != &event.session_id || *generation != event.generation
                    });
                }
                normalize_event(event, accepted.as_deref())
            })
            .collect()
    }
    fn subagents(&mut self) -> Option<&mut dyn minipi_agent::SubagentObserver> {
        Some(self)
    }
    fn queue_custody(&mut self) -> Option<&mut dyn minipi_agent::QueueCustody> {
        Some(self)
    }
}

/// Compatibility ingress for wire fixtures and the deferred extension-control
/// owner. Live product orchestration constructs SessionIntent directly.
pub fn intent_from_command(command: serde_json::Value) -> Result<SessionIntent, AgentCommandError> {
    let text = |key: &str| {
        command
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Ok(match text("type").as_str() {
        "get_state" => SessionIntent::ReadSelection,
        "get_entries" => SessionIntent::ReadHistory {
            anchor: command
                .get("since")
                .and_then(serde_json::Value::as_str)
                .map(|v| HistoryAnchor::After(v.into()))
                .unwrap_or(HistoryAnchor::Head),
        },
        "get_available_models" => SessionIntent::ReadModels,
        "get_available_thinking_levels" => SessionIntent::ReadThinkingLevels,
        "get_commands" => SessionIntent::DiscoverCommands,
        "set_model" => SessionIntent::SetModel {
            model: minipi_agent::ModelIdentity::new(text("provider"), text("modelId")),
        },
        "set_thinking_level" => SessionIntent::SetThinking {
            level: text("level").into(),
        },
        "set_session_name" => SessionIntent::RenameSession {
            name: Some(text("name")),
        },
        "compact" => SessionIntent::Compact {
            instructions: command
                .get("customInstructions")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned),
        },
        "clear_queue" => SessionIntent::ClearQueue,
        "abort" => SessionIntent::Abort,
        "bash" => SessionIntent::RunBash {
            command: text("command"),
        },
        "prompt" => {
            let images = command
                .get("images")
                .and_then(serde_json::Value::as_array)
                .map(|images| {
                    images
                        .iter()
                        .filter_map(|v| {
                            Some(minipi_domain::session::PromptImage {
                                mime_type: v.get("mimeType")?.as_str()?.to_owned(),
                                data: v.get("data")?.as_str()?.into(),
                                display_name: None,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            SessionIntent::Prompt {
                text: text("message"),
                images,
                delivery: match text("streamingBehavior").as_str() {
                    "steer" => PromptDelivery::Steer,
                    "followUp" => PromptDelivery::FollowUp,
                    _ => PromptDelivery::Now,
                },
            }
        }
        _ => return Err(AgentCommandError::InvalidCommand),
    })
}

fn operation_from_wire(tag: &str) -> minipi_agent::response::SessionOperation {
    use minipi_agent::response::SessionOperation as O;
    match tag {
        "prompt" => O::Prompt,
        "bash" => O::RunBash,
        "get_state" => O::ReadSelection,
        "get_entries" => O::ReadHistory,
        "get_available_models" => O::ReadModels,
        "set_model" => O::SetModel,
        "get_available_thinking_levels" => O::ReadThinkingLevels,
        "set_thinking_level" => O::SetThinking,
        "set_session_name" => O::RenameSession,
        "compact" => O::Compact,
        "clear_queue" => O::ClearQueue,
        "abort" => O::Abort,
        "get_commands" => O::DiscoverCommands,
        other => O::Other(other.into()),
    }
}

#[cfg(test)]
mod tests;
