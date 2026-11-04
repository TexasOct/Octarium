//! ACP's typed updates enter the same domain stream as Pi and native Codex.
use std::collections::{BTreeMap, VecDeque};

use agent_client_protocol::{AcpAgentConfig, schema::v1 as acp};
use minipi_domain::session::{
    activity::ActivityState,
    event::SessionEvent,
    history::{EntryMeta, SessionEntry, SessionEntryKind},
    message::{ContentBlock, MessageDelta, MessageRole, NormalizedMessage},
    plan::{PlanStep, PlanStepStatus, SessionPlan},
};
use serde_json::{Value, json};

use crate::{AcpConnection, ConnectionError, Event, EventWake, SessionOptions};

mod content;
mod replay;
mod terminal;
mod tools;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamError {
    ForeignSession,
    NoActivePrompt,
    ReceiptMismatch,
    Busy,
    Capacity,
    InvalidContent,
    OrphanTool,
    ConflictingTool,
    Connection(ConnectionError),
}

impl std::fmt::Display for StreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for StreamError {}
impl From<ConnectionError> for StreamError {
    fn from(error: ConnectionError) -> Self {
        Self::Connection(error)
    }
}

#[derive(Debug)]
pub enum StreamEvent {
    Session(SessionEvent),
    /// Exact retained-entry observation from the imported continuation path,
    /// not an edit to the current prompt's transcript.
    ImportedHistoryEntry(Box<SessionEntry>),
    /// Control-plane metadata and connection evidence stay separate from the
    /// transcript. Consumers never decode raw ACP to infer a tool outcome.
    Source(Event),
    Refused(StreamError),
}

struct PreparedPrompt {
    raw: Value,
    blocks: Vec<ContentBlock>,
    bytes: usize,
}

struct Turn {
    receipt: u64,
    id: String,
    messages: BTreeMap<String, NormalizedMessage>,
    order: Vec<String>,
    focus: Option<String>,
    segment: u64,
}

/// Source-owned, bounded live projection. `scope` must identify this runtime
/// attachment, so locally allocated prompt IDs cannot alias a prior attachment.
pub struct StreamProjection {
    session: acp::SessionId,
    scope: String,
    turn: Option<Turn>,
    /// Loaded source messages can receive detached continuation; they never own
    /// an accepted prompt receipt or synthesize a live turn lifecycle.
    imported_turn: Option<Turn>,
    tools: BTreeMap<String, tools::Tool>,
    retained: usize,
    parent: Option<String>,
    last_receipt: u64,
    usage_sequence: u64,
    replaying: bool,
    replay_scope: Option<String>,
    /// Imported entry updates retain their original place in the history chain.
    history_parents: BTreeMap<String, Option<String>>,
}

impl StreamProjection {
    pub fn new(session: acp::SessionId, scope: String) -> Self {
        Self {
            session,
            scope,
            turn: None,
            imported_turn: None,
            tools: BTreeMap::new(),
            retained: 0,
            parent: None,
            last_receipt: 0,
            usage_sequence: 0,
            replaying: false,
            replay_scope: None,
            history_parents: BTreeMap::new(),
        }
    }

    fn key(&self, parts: &[&str]) -> String {
        let scope = if self.replaying {
            self.replay_scope.as_deref().unwrap_or(&self.scope)
        } else {
            &self.scope
        };
        json!([scope, self.session, parts]).to_string()
    }

    fn reserve(&mut self, bytes: usize) -> Result<(), StreamError> {
        if bytes > crate::connection::MAX_UPDATE_BYTES
            || self.retained.saturating_add(bytes) > crate::connection::EVENT_BYTES
        {
            return Err(StreamError::Capacity);
        }
        self.retained += bytes;
        Ok(())
    }

    fn entry(&mut self, id: String, mut message: NormalizedMessage) -> SessionEvent {
        message.source_entry_id = Some(id.clone());
        let parent = if let Some(parent) = self.history_parents.get(&id) {
            parent.clone()
        } else {
            let parent = self.parent.replace(id.clone());
            self.history_parents.insert(id.clone(), parent.clone());
            parent
        };
        let entry = SessionEntry {
            meta: EntryMeta::new(Some(id), parent, None, crate::history::encode(&message)),
            kind: SessionEntryKind::Message(message),
        };
        SessionEvent::EntryAppended { entry }
    }

    /// Call only after the corresponding session/prompt was accepted.
    pub fn begin_prompt(
        &mut self,
        receipt: u64,
        prompt: &[acp::ContentBlock],
    ) -> Result<Vec<SessionEvent>, StreamError> {
        if receipt == 0 || receipt <= self.last_receipt {
            return Err(StreamError::ReceiptMismatch);
        }
        let prepared = self.prepare_prompt(prompt)?;
        Ok(self.commit_prompt(receipt, prepared))
    }

    fn prepare_prompt(&self, prompt: &[acp::ContentBlock]) -> Result<PreparedPrompt, StreamError> {
        if self.turn.is_some() {
            return Err(StreamError::Busy);
        }
        let raw = serde_json::to_value(prompt).map_err(|_| StreamError::InvalidContent)?;
        let bytes = raw.to_string().len();
        let retained = self.tools.values().map(|tool| tool.bytes).sum::<usize>();
        if bytes > crate::connection::MAX_UPDATE_BYTES
            || retained.saturating_add(bytes) > crate::connection::EVENT_BYTES
        {
            return Err(StreamError::Capacity);
        }
        let blocks = prompt
            .iter()
            .map(content::block)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(PreparedPrompt { raw, blocks, bytes })
    }

    /// All fallible source conversion and capacity checks precede wire admission.
    fn commit_prompt(&mut self, receipt: u64, prepared: PreparedPrompt) -> Vec<SessionEvent> {
        debug_assert!(receipt > self.last_receipt && self.turn.is_none());
        let PreparedPrompt { raw, blocks, bytes } = prepared;
        self.retained = self.tools.values().map(|tool| tool.bytes).sum::<usize>() + bytes;
        let id = self.key(&["prompt", &receipt.to_string()]);
        let user_id = self.key(&[&id, "user"]);
        let mut message = NormalizedMessage::new(MessageRole::User, blocks, raw);
        message.producer_message_id = Some(user_id.clone());
        message.state = Some(ActivityState::Succeeded);
        let user = self.entry(user_id, message);
        self.turn = Some(Turn {
            receipt,
            id,
            messages: BTreeMap::new(),
            order: Vec::new(),
            focus: None,
            segment: 0,
        });
        self.last_receipt = receipt;
        vec![user, SessionEvent::AgentStart, SessionEvent::TurnStart]
    }

    pub fn notification(
        &mut self,
        notification: &acp::SessionNotification,
    ) -> Result<Vec<SessionEvent>, StreamError> {
        if notification.session_id != self.session {
            return Err(StreamError::ForeignSession);
        }
        if !self.replaying && self.is_imported_continuation(&notification.update) {
            return self.imported_continuation(notification);
        }
        // Usage is an absolute session observation, including between turns.
        // It replaces prior evidence and spends no retained transcript budget.
        if let acp::SessionUpdate::UsageUpdate(update) = &notification.update {
            self.usage_sequence = self.usage_sequence.saturating_add(1);
            let mut usage = minipi_domain::session::usage::UsageSnapshot::default();
            usage.observation = Some(minipi_domain::session::usage::UsageObservation::new(
                self.key(&["usage"]),
                self.usage_sequence,
            ));
            usage.counters_available = Some(false);
            usage.context_tokens = Some(update.used);
            usage.context_window = Some(update.size);
            usage.raw = serde_json::to_value(update).map_err(|_| StreamError::InvalidContent)?;
            return Ok(vec![SessionEvent::UsageUpdated(usage)]);
        }
        let mapped = matches!(
            &notification.update,
            acp::SessionUpdate::AgentMessageChunk(_)
                | acp::SessionUpdate::AgentThoughtChunk(_)
                | acp::SessionUpdate::ToolCall(_)
                | acp::SessionUpdate::ToolCallUpdate(_)
                | acp::SessionUpdate::Plan(_)
        );
        if !mapped {
            return Ok(Vec::new());
        }
        self.reserve(
            serde_json::to_vec(notification)
                .map_err(|_| StreamError::InvalidContent)?
                .len(),
        )?;
        match &notification.update {
            acp::SessionUpdate::AgentMessageChunk(chunk) => self.chunk(chunk, false),
            acp::SessionUpdate::AgentThoughtChunk(chunk) => self.chunk(chunk, true),
            acp::SessionUpdate::ToolCall(call) => self.tool_call(call.clone()),
            acp::SessionUpdate::ToolCallUpdate(update) => self.tool_update(update),
            acp::SessionUpdate::Plan(plan) => {
                let turn = self.turn.as_ref().ok_or(StreamError::NoActivePrompt)?;
                let steps = plan
                    .entries
                    .iter()
                    .map(|entry| {
                        let status = match entry.status {
                            acp::PlanEntryStatus::Pending => PlanStepStatus::Pending,
                            acp::PlanEntryStatus::InProgress => PlanStepStatus::Running,
                            acp::PlanEntryStatus::Completed => PlanStepStatus::Completed,
                            _ => PlanStepStatus::Pending,
                        };
                        PlanStep::new(entry.content.clone(), status)
                    })
                    .collect();
                Ok(vec![SessionEvent::PlanUpdated(SessionPlan::new(
                    turn.id.clone(),
                    None,
                    steps,
                    serde_json::to_value(plan).map_err(|_| StreamError::InvalidContent)?,
                ))])
            }
            _ => Ok(Vec::new()),
        }
    }

    fn chunk(
        &mut self,
        chunk: &acp::ContentChunk,
        thinking: bool,
    ) -> Result<Vec<SessionEvent>, StreamError> {
        let turn_id = self
            .turn
            .as_ref()
            .ok_or(StreamError::NoActivePrompt)?
            .id
            .clone();
        let key = if let Some(id) = &chunk.message_id {
            if self.replaying {
                self.key(&["history", "message", &id.to_string()])
            } else {
                self.key(&[&turn_id, "message", &id.to_string()])
            }
        } else if self.replaying {
            let segment = self
                .turn
                .as_ref()
                .ok_or(StreamError::NoActivePrompt)?
                .segment;
            self.key(&[&turn_id, "segment", &segment.to_string()])
        } else {
            self.key(&[&turn_id, "assistant"])
        };
        let normalized = content::block(&chunk.content)?;
        let turn = self.turn.as_mut().ok_or(StreamError::NoActivePrompt)?;
        if !turn.messages.contains_key(&key) {
            if turn.messages.len() >= 512 {
                return Err(StreamError::Capacity);
            }
            let mut message = NormalizedMessage::new(
                MessageRole::Assistant,
                Vec::new(),
                json!({"protocol":"acp","messageId":chunk.message_id,"chunks":[]}),
            );
            message.producer_message_id = Some(key.clone());
            message.state = Some(ActivityState::Running);
            turn.messages.insert(key.clone(), message);
            turn.order.push(key.clone());
        }
        let mut events = Vec::new();
        let message = turn
            .messages
            .get_mut(&key)
            .ok_or(StreamError::InvalidContent)?;
        if self.replaying {
            message.raw["chunks"]
                .as_array_mut()
                .ok_or(StreamError::InvalidContent)?
                .push(serde_json::to_value(chunk).map_err(|_| StreamError::InvalidContent)?);
        }
        if turn.focus.as_ref() != Some(&key) {
            events.push(SessionEvent::MessageStart {
                message: message.clone(),
            });
            turn.focus = Some(key);
        }
        if let ContentBlock::Text(text) = normalized {
            let append = matches!(
                (message.blocks.last(), thinking),
                (Some(ContentBlock::Text(_)), false) | (Some(ContentBlock::Thinking(_)), true)
            );
            if !append {
                message.blocks.push(if thinking {
                    ContentBlock::Thinking(String::new())
                } else {
                    ContentBlock::Text(String::new())
                });
            }
            let index = message.blocks.len() - 1;
            match &mut message.blocks[index] {
                ContentBlock::Text(value) | ContentBlock::Thinking(value) => value.push_str(&text),
                _ => return Err(StreamError::InvalidContent),
            }
            events.push(SessionEvent::MessageUpdate {
                delta: if thinking {
                    MessageDelta::Thinking { index, delta: text }
                } else {
                    MessageDelta::Text { index, delta: text }
                },
            });
        } else {
            message.blocks.push(normalized);
            events.push(SessionEvent::MessageStart {
                message: message.clone(),
            });
        }
        Ok(events)
    }

    pub fn finish_prompt(
        &mut self,
        receipt: u64,
        result: &Result<acp::PromptResponse, String>,
    ) -> Result<Vec<SessionEvent>, StreamError> {
        let turn = self.turn.as_ref().ok_or(StreamError::NoActivePrompt)?;
        if turn.receipt != receipt {
            return Err(StreamError::ReceiptMismatch);
        }
        let mut turn = self.turn.take().ok_or(StreamError::NoActivePrompt)?;
        let (state, stop, error) = match result {
            Ok(response) => (
                if response.stop_reason == acp::StopReason::Cancelled {
                    ActivityState::Cancelled
                } else {
                    ActivityState::Succeeded
                },
                if response.stop_reason == acp::StopReason::Cancelled {
                    Some("aborted".into())
                } else {
                    serde_json::to_value(response.stop_reason)
                        .map_err(|_| StreamError::InvalidContent)?
                        .as_str()
                        .map(str::to_owned)
                },
                None,
            ),
            Err(error) => (
                ActivityState::Failed,
                Some("error".into()),
                Some(error.clone()),
            ),
        };
        if error.is_some() && turn.messages.is_empty() {
            let key = self.key(&[&turn.id, "failure"]);
            let mut message =
                NormalizedMessage::new(MessageRole::Assistant, Vec::new(), Value::Null);
            message.producer_message_id = Some(key.clone());
            turn.messages.insert(key.clone(), message);
            turn.order.push(key);
        }
        let mut events = Vec::new();
        for key in turn.order {
            let mut message = turn
                .messages
                .remove(&key)
                .ok_or(StreamError::InvalidContent)?;
            message.state = Some(state);
            message.stop_reason = stop.clone();
            message.is_error = error.is_some();
            message.error_message = error.clone();
            events.push(SessionEvent::MessageEnd {
                message: message.clone(),
            });
            events.push(self.entry(key, message));
        }
        events.extend([
            SessionEvent::TurnEnd {
                raw: json!({"promptReceipt":receipt,"stopReason":stop,"sourceResult":result.as_ref().ok()}),
            },
            SessionEvent::AgentEnd { will_retry: false },
            SessionEvent::AgentSettled,
        ]);
        Ok(events)
    }
}

/// ACP live updates and a separately bounded authoritative load-history batch.
/// Loading never creates a local prompt receipt or replays an accepted input.
pub struct AcpStream {
    connection: AcpConnection,
    projection: StreamProjection,
    pending: VecDeque<StreamEvent>,
    // One connection snapshot at a time. Incremental consumers may stop under
    // output pressure without dropping later control/terminal evidence.
    sources: VecDeque<Event>,
    batch_open: bool,
    wake: Option<EventWake>,
    poisoned: bool,
    history: minipi_domain::session::history::HistoryBatch,
}

impl AcpStream {
    pub fn connect(
        config: AcpAgentConfig,
        options: SessionOptions,
        scope: String,
    ) -> Result<Self, StreamError> {
        use sha2::{Digest, Sha256};
        let history_scope = options.history_scope.clone().unwrap_or_else(|| {
            format!(
                "acp-history:{:x}",
                Sha256::digest(
                    serde_json::to_vec(&(&config, &options.workspace))
                        .expect("ACP history scope serialization")
                )
            )
        });
        let connection = AcpConnection::connect(config, options)?;
        let mut projection = StreamProjection::new(connection.session_id().clone(), scope);
        let (history, replay_events) =
            projection.replay(connection.take_startup_history(), history_scope)?;
        Ok(Self {
            connection,
            projection,
            pending: replay_events.into(),
            sources: VecDeque::new(),
            batch_open: false,
            wake: None,
            poisoned: false,
            history,
        })
    }

    pub fn session_id(&self) -> &acp::SessionId {
        self.connection.session_id()
    }

    pub(crate) fn take_history(&mut self) -> minipi_domain::session::history::HistoryBatch {
        std::mem::replace(&mut self.history, replay::empty_history())
    }

    pub fn physical_exit(&self) -> Option<Option<i32>> {
        self.connection.physical_exit()
    }

    /// Configuration changes retire occupancy without inventing attribution.
    /// Preserve the same source and advance its ordering so old history cannot
    /// restore the retired context before a fresh usage observation arrives.
    pub(crate) fn invalidate_usage(&mut self) -> SessionEvent {
        self.projection.usage_sequence = self.projection.usage_sequence.saturating_add(1);
        let mut usage = minipi_domain::session::usage::UsageSnapshot::default();
        usage.observation = Some(minipi_domain::session::usage::UsageObservation::new(
            self.projection.key(&["usage"]),
            self.projection.usage_sequence,
        ));
        usage.counters_available = Some(false);
        SessionEvent::UsageUpdated(usage)
    }

    pub(crate) fn input_policy(&self) -> minipi_domain::session::prompt::PromptInputPolicy {
        self.connection.input_policy()
    }

    pub fn prompt(&mut self, content: Vec<acp::ContentBlock>) -> Result<u64, StreamError> {
        self.prompt_with_original(content.clone(), content)
    }

    pub(crate) fn prompt_with_original(
        &mut self,
        wire: Vec<acp::ContentBlock>,
        original: Vec<acp::ContentBlock>,
    ) -> Result<u64, StreamError> {
        let id = self.prompt_without_wake(wire, original)?;
        if let Some(wake) = &self.wake {
            wake();
        }
        Ok(id)
    }

    /// Runtime queue dispatch holds its authorization mutex across this bounded
    /// commitment. Wake only after that mutex is released, never reentrantly.
    pub(crate) fn prompt_without_wake(
        &mut self,
        wire: Vec<acp::ContentBlock>,
        original: Vec<acp::ContentBlock>,
    ) -> Result<u64, StreamError> {
        if self.poisoned {
            return Err(StreamError::Connection(ConnectionError::Closed));
        }
        let prepared = self.projection.prepare_prompt(&original)?;
        let id = self.connection.prompt(wire)?;
        self.pending.extend(
            self.projection
                .commit_prompt(id, prepared)
                .into_iter()
                .map(StreamEvent::Session),
        );
        Ok(id)
    }

    pub(crate) fn producers_joined(&self) -> bool {
        self.connection.producers_joined()
    }

    pub fn set_event_ready_wake(&mut self, wake: Option<EventWake>) {
        self.wake = wake.clone();
        self.connection.set_event_ready_wake(wake.clone());
        if self.batch_pending()
            && let Some(wake) = wake
        {
            wake();
        }
    }
    pub(crate) fn set_config_option(
        &self,
        config_id: acp::SessionConfigId,
        value: acp::SessionConfigOptionValue,
    ) -> Result<u64, ConnectionError> {
        self.connection.set_config_option(config_id, value)
    }
    pub(crate) fn set_mode(&self, mode: acp::SessionModeId) -> Result<u64, ConnectionError> {
        self.connection.set_mode(mode)
    }
    pub(crate) fn decide_permission(
        &self,
        request: String,
        decision: minipi_domain::session::permission::PermissionDecision,
    ) -> Result<u64, ConnectionError> {
        self.connection.decide_permission(request, decision)
    }
    pub fn cancel(&self) -> Result<(), ConnectionError> {
        self.connection.cancel()
    }
    pub fn shutdown(&mut self, timeout: std::time::Duration) -> Result<(), ConnectionError> {
        self.connection.shutdown(timeout)
    }

    pub(crate) fn begin_batch(&mut self) {
        if !self.batch_open {
            self.sources.extend(self.connection.poll());
            self.batch_open = true;
        }
    }

    pub(crate) fn batch_pending(&self) -> bool {
        !self.pending.is_empty() || !self.sources.is_empty()
    }

    /// Never starts another source snapshot. A terminal/configuration event
    /// later in this snapshot must be consumed before automatic dispatch.
    pub(crate) fn next_in_batch(&mut self) -> Option<StreamEvent> {
        if let Some(event) = self.pending.pop_front() {
            return Some(event);
        }
        while let Some(event) = self.sources.pop_front() {
            if self.poisoned {
                return Some(StreamEvent::Source(event));
            }
            let imported = matches!(&event, Event::Update(update)
                if self.projection.is_imported_continuation(&update.update));
            let mapped = match &event {
                Event::Update(update) => self.projection.notification(update),
                Event::PromptFinished { id, result } => self.projection.finish_prompt(*id, result),
                _ => Ok(Vec::new()),
            };
            match mapped {
                Ok(events) => self
                    .pending
                    .extend(events.into_iter().map(|event| match event {
                        SessionEvent::EntryAppended { entry } if imported => {
                            StreamEvent::ImportedHistoryEntry(Box::new(entry))
                        }
                        event => StreamEvent::Session(event),
                    })),
                Err(error) => {
                    if let Some(turn) = &self.projection.turn {
                        let receipt = turn.receipt;
                        if let Ok(events) = self.projection.finish_prompt(
                            receipt,
                            &Err(format!("ACP stream projection refused: {error}")),
                        ) {
                            self.pending
                                .extend(events.into_iter().map(StreamEvent::Session));
                        }
                    }
                    self.pending.push_back(StreamEvent::Refused(error));
                    self.poisoned = true;
                    let _ = self.connection.shutdown(std::time::Duration::ZERO);
                }
            }
            self.pending.push_back(StreamEvent::Source(event));
            if let Some(event) = self.pending.pop_front() {
                return Some(event);
            }
        }
        self.batch_open = false;
        None
    }

    pub fn poll(&mut self) -> Vec<StreamEvent> {
        self.begin_batch();
        std::iter::from_fn(|| self.next_in_batch()).collect()
    }
}
