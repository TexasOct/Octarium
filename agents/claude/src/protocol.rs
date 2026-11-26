//! Claude Code wire normalization.
//!
//! One long-lived child process emits JSONL frames: system notices, assistant
//! messages, streamed message deltas, tool results and one `result` per turn.
//! The product sends prompts as `user` frames and administers the session with
//! `control_request` frames. Everything in this module is adapter-private.
use std::{collections::HashMap, path::PathBuf};

use octarium_agent_protocol::{
    AgentEvent, AvailableModel, ModelCatalog, ModelDefaults, ResponsePayload, SessionOperation,
    SessionSelection, SubagentCapabilities,
    response::{AgentCommand, AgentResponse, CommandInventory, SelectionMetadata},
};
use octarium_domain::session::{
    activity::ActivityState,
    event::SessionEvent,
    message::{ContentBlock, MessageDelta, MessageRole, NormalizedMessage},
    usage::{TokenUsage, UsageObservation, UsageSnapshot},
};
use serde_json::{Map, Value, json};

pub(crate) const MAX_FRAME: usize = 4 * 1024 * 1024;
pub(crate) const MODEL_PROVIDER: &str = "claude";

/// One complete JSONL frame the agent wrote.
pub(crate) fn decode_line(line: &str) -> Result<Value, String> {
    if line.len() > MAX_FRAME {
        return Err("Claude Code frame exceeds the adapter bound".into());
    }
    let value: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
    if !value.is_object() || !value["type"].as_str().is_some_and(|kind| !kind.is_empty()) {
        return Err("Claude Code frame has no usable type".into());
    }
    Ok(value)
}

fn frame(kind: &str, body: Value) -> Value {
    let mut object = Map::new();
    object.insert("type".into(), json!(kind));
    if let Value::Object(fields) = body {
        object.extend(fields);
    }
    Value::Object(object)
}

/// Correlation id of the adapter's own handshake request.
pub(crate) const INITIALIZE_ID: &str = "octarium-initialize";
/// Second handshake that registers the host's steering callback.
pub(crate) const HOOKS_ID: &str = "octarium-hooks";
/// Callback id named by that registration.
pub(crate) const STEER_CALLBACK_ID: &str = "octarium-steer";

/// The session handshake. Answering it publishes commands and models.
pub(crate) fn initialize_frame() -> Value {
    frame(
        "control_request",
        json!({"request_id": INITIALIZE_ID, "request": {"subtype": "initialize"}}),
    )
}

/// Registers one host callback for every tool boundary. The agent then asks this
/// adapter before running a tool, which is the only host-to-child channel the
/// stream-json protocol exposes.
pub(crate) fn hooks_frame() -> Value {
    frame(
        "control_request",
        json!({
            "request_id": HOOKS_ID,
            "request": {
                "subtype": "initialize",
                "hooks": {
                    "PreToolUse": [{
                        "matcher": "*",
                        "hookCallbackIds": [STEER_CALLBACK_ID],
                    }]
                }
            }
        }),
    )
}

/// Answer to one `hook_callback`. Steering text becomes model-visible context
/// for that exact child, at that tool boundary.
pub(crate) fn hook_response(request_id: &str, steer: Option<&str>) -> Value {
    let response = match steer {
        Some(text) => json!({
            "continue": true,
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "additionalContext": text,
            }
        }),
        None => json!({"continue": true}),
    };
    frame(
        "control_response",
        json!({
            "response": {
                "subtype": "success",
                "request_id": request_id,
                "response": response,
            }
        }),
    )
}

/// One delegated tool boundary.
pub(crate) struct HookCallback {
    pub(crate) request_id: String,
    pub(crate) agent_id: Option<String>,
    pub(crate) agent_type: Option<String>,
    pub(crate) tool_name: Option<String>,
    pub(crate) tool_use_id: Option<String>,
}

pub(crate) fn interrupt_frame(request_id: &str) -> Value {
    frame(
        "control_request",
        json!({"request_id": request_id, "request": {"subtype": "interrupt"}}),
    )
}

pub(crate) fn rename_frame(request_id: &str, title: &str) -> Value {
    frame(
        "control_request",
        json!({"request_id": request_id, "request": {"subtype": "rename_session", "title": title}}),
    )
}

pub(crate) fn set_model_frame(request_id: &str, model: &str) -> Value {
    frame(
        "control_request",
        json!({"request_id": request_id, "request": {"subtype": "set_model", "model": model}}),
    )
}

/// One prompt, in the agent's own user-frame shape. Images are forwarded as
/// base64 content blocks; admission bounds live in the host, not here.
pub(crate) fn prompt_frame(
    text: &str,
    images: &[octarium_domain::session::PromptImage],
    session: &str,
) -> Value {
    let mut content = vec![json!({"type": "text", "text": text})];
    content.extend(images.iter().map(|image| {
        json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": image.mime_type,
                "data": image.data,
            }
        })
    }));
    frame(
        "user",
        json!({
            "message": {"role": "user", "content": content},
            "parent_tool_use_id": Value::Null,
            "session_id": session,
        }),
    )
}

/// Host answer to one agent-initiated `can_use_tool` request.
pub(crate) fn permission_response(
    request_id: &str,
    allow: bool,
    message: &str,
    input: Value,
) -> Value {
    let response = if allow {
        json!({"behavior": "allow", "updatedInput": input})
    } else {
        json!({"behavior": "deny", "message": message})
    };
    frame(
        "control_response",
        json!({
            "response": {
                "subtype": "success",
                "request_id": request_id,
                "response": response,
            }
        }),
    )
}

/// Refusal for an agent request this adapter does not serve. Answering keeps the
/// agent from waiting on a request nobody owns.
pub(crate) fn unsupported_response(request_id: &str, subtype: &str) -> Value {
    frame(
        "control_response",
        json!({
            "response": {
                "subtype": "error",
                "request_id": request_id,
                "error": format!("Unsupported control request subtype: {subtype}"),
                "error_code": "unsupported_request",
            }
        }),
    )
}

/// One answer to a request this adapter sent.
pub(crate) struct ControlReply {
    pub(crate) request_id: String,
    pub(crate) response: Result<Value, String>,
}

/// One permission decision the agent delegated to its host.
pub(crate) struct WirePermission {
    pub(crate) request_id: String,
    pub(crate) tool_name: String,
    pub(crate) input: Value,
    pub(crate) description: Option<String>,
}

pub(crate) struct Decoded {
    pub(crate) events: Vec<AgentEvent>,
    /// Replies this adapter owes the agent immediately.
    pub(crate) replies: Vec<Value>,
    pub(crate) control: Option<ControlReply>,
    pub(crate) permission: Option<WirePermission>,
    pub(crate) hook: Option<HookCallback>,
}

impl Decoded {
    fn empty() -> Self {
        Self {
            events: Vec::new(),
            replies: Vec::new(),
            control: None,
            permission: None,
            hook: None,
        }
    }
}

fn token(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|text| !text.is_empty() && text.len() <= 512 && !text.chars().any(char::is_control))
}

pub(crate) fn model_from_wire(value: &Value) -> Option<AvailableModel> {
    let id = token(&value["value"])?;
    let mut metadata = value.as_object().cloned().unwrap_or_default();
    metadata.insert("isDefault".into(), json!(id == "default"));
    Some(AvailableModel {
        provider: MODEL_PROVIDER.into(),
        id: id.into(),
        name: value["displayName"].as_str().unwrap_or(id).into(),
        reasoning: value["supportsEffort"].as_bool().unwrap_or(false),
        metadata,
    })
}

pub(crate) fn catalog_from_models(models: Vec<AvailableModel>) -> ModelCatalog {
    let default = models
        .iter()
        .find(|model| model.metadata.get("isDefault").and_then(Value::as_bool) == Some(true))
        .map(AvailableModel::identity);
    let mut catalog = ModelCatalog {
        models,
        ..ModelCatalog::default()
    };
    catalog.default = ModelDefaults {
        model: default,
        thinking: None,
    };
    catalog
}

fn block(value: &Value) -> ContentBlock {
    match value["type"].as_str() {
        Some("text") => ContentBlock::Text(value["text"].as_str().unwrap_or_default().to_owned()),
        Some("thinking") => {
            ContentBlock::Thinking(value["thinking"].as_str().unwrap_or_default().to_owned())
        }
        Some("tool_use") => ContentBlock::ToolCall {
            id: value["id"].as_str().unwrap_or_default().to_owned(),
            name: value["name"].as_str().unwrap_or_default().to_owned(),
            arguments: value["input"].clone(),
            argument_buffer: String::new(),
        },
        Some("image") => ContentBlock::Image {
            mime_type: value["source"]["media_type"].as_str().map(str::to_owned),
            data: value["source"]["data"].as_str().map(str::to_owned),
        },
        _ => ContentBlock::Unknown(value.clone()),
    }
}

fn blocks(content: &Value) -> Vec<ContentBlock> {
    match content {
        Value::Array(items) => items.iter().map(block).collect(),
        Value::String(text) => vec![ContentBlock::Text(text.clone())],
        Value::Null => Vec::new(),
        other => vec![ContentBlock::Unknown(other.clone())],
    }
}

fn tool_results(frame: &Value) -> Vec<(String, bool, String)> {
    let Some(content) = frame["message"]["content"].as_array() else {
        return Vec::new();
    };
    content
        .iter()
        .filter(|item| item["type"] == "tool_result")
        .filter_map(|item| {
            let id = item["tool_use_id"].as_str()?.to_owned();
            Some((
                id,
                item["is_error"].as_bool().unwrap_or(false),
                crate::tools::result_text(&item["content"]),
            ))
        })
        .collect()
}

fn context_tokens(usage: &Value) -> Option<u64> {
    let sum = [
        "input_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
    ]
    .iter()
    .filter_map(|key| usage[key].as_u64())
    .fold(0u64, u64::saturating_add);
    (sum > 0).then_some(sum)
}

fn counter(usage: &Value, key: &str) -> u64 {
    usage[key].as_u64().unwrap_or(0)
}

/// Absolute usage facts from one `result` frame. Per-model totals are explicit
/// source facts; this adapter never derives a total by adding a breakdown.
fn usage_snapshot(result: &Value, model: Option<&str>) -> Option<UsageSnapshot> {
    let usage = &result["usage"];
    if !usage.is_object() {
        return None;
    }
    let mut last = TokenUsage::default();
    last.input = counter(usage, "input_tokens");
    last.cached_input = counter(usage, "cache_read_input_tokens");
    last.cache_write_input = counter(usage, "cache_creation_input_tokens");
    last.output = counter(usage, "output_tokens");
    let mut total = TokenUsage::default();
    if let Some(models) = result["modelUsage"].as_object() {
        for entry in models.values() {
            total.input = total.input.saturating_add(
                counter(entry, "input_tokens")
                    .saturating_add(counter(entry, "cache_read_input_tokens")),
            );
            total.cached_input = total
                .cached_input
                .saturating_add(counter(entry, "cache_read_input_tokens"));
            total.cache_write_input = total
                .cache_write_input
                .saturating_add(counter(entry, "cache_creation_input_tokens"));
            total.output = total.output.saturating_add(counter(entry, "output_tokens"));
            total.total = total.total.saturating_add(
                counter(entry, "input_tokens")
                    .saturating_add(counter(entry, "cache_read_input_tokens"))
                    .saturating_add(counter(entry, "cache_creation_input_tokens"))
                    .saturating_add(counter(entry, "output_tokens")),
            );
        }
    }
    let mut snapshot = UsageSnapshot::default();
    snapshot.counters_available = Some(true);
    snapshot.last = last;
    snapshot.total = total;
    snapshot.context_tokens = context_tokens(usage);
    snapshot.provider = Some(MODEL_PROVIDER.into());
    snapshot.model = model.map(str::to_owned);
    snapshot.raw = usage.clone();
    Some(snapshot)
}

/// One active content block while a message streams.
struct BlockState {
    kind: String,
    id: String,
    name: String,
    text: String,
    arguments: String,
}

/// Live session projection. Confirmed facts only; unknown frames stay evidence.
pub(crate) struct Projection {
    session: String,
    model: Option<String>,
    permission_mode: Option<String>,
    commands: CommandInventory,
    command_revision: u64,
    models: Vec<AvailableModel>,
    streaming: bool,
    compacting: bool,
    aborted: bool,
    sequence: u64,
    usage_sequence: u64,
    announced: HashMap<String, bool>,
    blocks: HashMap<(String, usize), BlockState>,
    tools: HashMap<String, String>,
    announced_tools: std::collections::HashSet<String>,
    pending_permissions: HashMap<String, String>,
    session_name: Option<String>,
    session_file: Option<PathBuf>,
    dropped: u64,
}

impl Projection {
    /// The adapter always knows the native session id before startup completes:
    /// it either minted one or was given an exact resume locator.
    pub(crate) fn new(session: String) -> Self {
        Self {
            session,
            model: None,
            permission_mode: None,
            commands: CommandInventory::default(),
            command_revision: 0,
            models: Vec::new(),
            streaming: false,
            compacting: false,
            aborted: false,
            sequence: 0,
            usage_sequence: 0,
            announced: HashMap::new(),
            blocks: HashMap::new(),
            tools: HashMap::new(),
            announced_tools: std::collections::HashSet::new(),
            pending_permissions: HashMap::new(),
            session_name: None,
            session_file: None,
            dropped: 0,
        }
    }

    pub(crate) fn session(&self) -> &str {
        &self.session
    }

    pub(crate) fn models(&self) -> &[AvailableModel] {
        &self.models
    }

    pub(crate) fn commands(&self) -> &CommandInventory {
        &self.commands
    }

    pub(crate) fn set_session_file(&mut self, path: Option<PathBuf>) {
        self.session_file = path;
    }

    /// Abort evidence applies to the turn that was actually streaming. An abort
    /// while idle must not relabel a later terminal failure.
    pub(crate) fn set_aborted(&mut self) {
        if self.streaming {
            self.aborted = true;
        }
    }

    pub(crate) fn prompt_accepted(&mut self) -> Vec<AgentEvent> {
        self.streaming = true;
        vec![
            AgentEvent::Session(SessionEvent::AgentStart),
            AgentEvent::Session(SessionEvent::TurnStart),
        ]
    }

    fn next_sequence(&mut self) -> u64 {
        self.sequence = self.sequence.saturating_add(1);
        self.sequence
    }

    fn message(&mut self, role: MessageRole, content: &Value, raw: &Value) -> NormalizedMessage {
        let mut message = NormalizedMessage::new(role, blocks(content), raw.clone());
        message.producer_message_id = token(&raw["message"]["id"]).map(str::to_owned);
        message.observation_sequence = Some(self.next_sequence());
        message.model_identity = token(&raw["message"]["model"])
            .or(self.model.as_deref())
            .map(|model| (MODEL_PROVIDER.to_owned(), Some(model.to_owned())));
        message.context_tokens = context_tokens(&raw["message"]["usage"]);
        message.stop_reason = token(&raw["message"]["stop_reason"]).map(str::to_owned);
        message
    }

    /// Announce a streaming draft once per producer message identity.
    fn stream_start(&mut self, raw: &Value, events: &mut Vec<AgentEvent>) {
        let Some(id) = token(&raw["api_message_id"])
            .or_else(|| token(&raw["event"]["message"]["id"]))
            .or_else(|| token(&raw["message"]["id"]))
        else {
            return;
        };
        if self.announced.insert(id.to_owned(), true).is_some() {
            return;
        }
        let mut message = NormalizedMessage::new(MessageRole::Assistant, Vec::new(), raw.clone());
        message.producer_message_id = Some(id.to_owned());
        message.observation_sequence = Some(self.next_sequence());
        message.state = Some(ActivityState::Running);
        message.model_identity = token(&raw["event"]["message"]["model"])
            .or(self.model.as_deref())
            .map(|model| (MODEL_PROVIDER.to_owned(), Some(model.to_owned())));
        events.push(AgentEvent::Session(SessionEvent::MessageStart { message }));
    }

    fn stream_event(&mut self, raw: &Value, events: &mut Vec<AgentEvent>) {
        // Subagent output carries a parent tool-use identity this adapter does
        // not model; it is never merged into the parent transcript.
        if token(&raw["parent_tool_use_id"]).is_some() {
            return;
        }
        let event = &raw["event"];
        match event["type"].as_str() {
            Some("message_start") => self.stream_start(raw, events),
            Some("content_block_start") => {
                self.stream_start(raw, events);
                let Some(id) = token(&raw["api_message_id"]) else {
                    return;
                };
                let Some(index) = event["index"].as_u64() else {
                    return;
                };
                let block = &event["content_block"];
                let state = BlockState {
                    kind: block["type"].as_str().unwrap_or_default().to_owned(),
                    id: block["id"].as_str().unwrap_or_default().to_owned(),
                    name: block["name"].as_str().unwrap_or_default().to_owned(),
                    text: String::new(),
                    arguments: String::new(),
                };
                let mut delta = Vec::new();
                if state.kind == "tool_use" {
                    delta.push(MessageDelta::ToolStart {
                        index: index as usize,
                        id: state.id.clone(),
                        name: state.name.clone(),
                    });
                }
                if !state.id.is_empty() {
                    self.tools.insert(state.id.clone(), state.name.clone());
                    self.announced_tools.insert(state.id.clone());
                }
                self.blocks.insert((id.to_owned(), index as usize), state);
                if !delta.is_empty() {
                    events.push(AgentEvent::Session(SessionEvent::MessageUpdate {
                        delta: MessageDelta::Batch(delta),
                    }));
                }
            }
            Some("content_block_delta") => {
                let Some(id) = token(&raw["api_message_id"]) else {
                    return;
                };
                let Some(index) = event["index"].as_u64().map(|index| index as usize) else {
                    return;
                };
                let delta = &event["delta"];
                let Some(state) = self.blocks.get_mut(&(id.to_owned(), index)) else {
                    events.push(AgentEvent::Unknown {
                        origin: "claude:content_block_delta".into(),
                        raw: raw.clone(),
                    });
                    return;
                };
                let projected = match delta["type"].as_str() {
                    Some("text_delta") => {
                        let text = delta["text"].as_str().unwrap_or_default();
                        state.text.push_str(text);
                        Some(MessageDelta::Text {
                            index,
                            delta: text.to_owned(),
                        })
                    }
                    Some("thinking_delta") => {
                        let text = delta["thinking"].as_str().unwrap_or_default();
                        state.text.push_str(text);
                        Some(MessageDelta::Thinking {
                            index,
                            delta: text.to_owned(),
                        })
                    }
                    Some("input_json_delta") => {
                        let text = delta["partial_json"].as_str().unwrap_or_default();
                        state.arguments.push_str(text);
                        Some(MessageDelta::ToolArguments {
                            index,
                            delta: text.to_owned(),
                        })
                    }
                    _ => None,
                };
                if let Some(delta) = projected {
                    events.push(AgentEvent::Session(SessionEvent::MessageUpdate { delta }));
                }
            }
            Some("content_block_stop") => {
                let Some(id) = token(&raw["api_message_id"]) else {
                    return;
                };
                let Some(index) = event["index"].as_u64().map(|index| index as usize) else {
                    return;
                };
                let Some(state) = self.blocks.remove(&(id.to_owned(), index)) else {
                    return;
                };
                let delta = match state.kind.as_str() {
                    "text" => MessageDelta::TextEnd {
                        index,
                        content: state.text,
                    },
                    "thinking" => MessageDelta::ThinkingEnd {
                        index,
                        content: state.text,
                    },
                    "tool_use" => {
                        let arguments = serde_json::from_str(&state.arguments)
                            .unwrap_or_else(|_| Value::String(state.arguments.clone()));
                        events.push(AgentEvent::Session(SessionEvent::ToolStart {
                            tool_call_id: state.id.clone(),
                            tool_name: state.name.clone(),
                            args: arguments.clone(),
                        }));
                        let presentation = crate::tools::presentation(&state.name, &arguments);
                        if !presentation.preview.is_empty() || presentation.target.is_some() {
                            events.push(AgentEvent::Session(
                                SessionEvent::ToolPresentationUpdated {
                                    tool_call_id: state.id.clone(),
                                    tool_name: state.name.clone(),
                                    presentation,
                                },
                            ));
                        }
                        MessageDelta::ToolEnd {
                            index,
                            block: ContentBlock::ToolCall {
                                id: state.id,
                                name: state.name,
                                arguments,
                                argument_buffer: String::new(),
                            },
                        }
                    }
                    _ => return,
                };
                events.push(AgentEvent::Session(SessionEvent::MessageUpdate { delta }));
            }
            // `message_delta` carries the stop reason the committed `assistant`
            // frame also reports; the committed frame owns that fact.
            _ => {}
        }
    }

    fn assistant(&mut self, raw: &Value, events: &mut Vec<AgentEvent>) {
        if token(&raw["parent_tool_use_id"]).is_some() {
            return;
        }
        let role = match raw["message"]["role"].as_str() {
            Some("assistant") => MessageRole::Assistant,
            _ => return,
        };
        let message = self.message(role, &raw["message"]["content"], raw);
        if let Some(id) = message.producer_message_id.clone()
            && self.announced.insert(id, true).is_none()
        {
            let mut start = message.clone();
            start.blocks.clear();
            start.state = Some(ActivityState::Running);
            events.push(AgentEvent::Session(SessionEvent::MessageStart {
                message: start,
            }));
        }
        if let Some(model) = token(&raw["message"]["model"]) {
            self.model = Some(model.to_owned());
        }
        for block in &message.blocks {
            if let ContentBlock::ToolCall {
                id,
                name,
                arguments,
                ..
            } = block
            {
                self.tools.insert(id.clone(), name.clone());
                // Without partial deltas the committed frame is the first place a
                // tool call appears; it still needs its own start boundary.
                if self.announced_tools.insert(id.clone()) {
                    events.push(AgentEvent::Session(SessionEvent::ToolStart {
                        tool_call_id: id.clone(),
                        tool_name: name.clone(),
                        args: arguments.clone(),
                    }));
                    let presentation = crate::tools::presentation(name, arguments);
                    if !presentation.preview.is_empty() || presentation.target.is_some() {
                        events.push(AgentEvent::Session(SessionEvent::ToolPresentationUpdated {
                            tool_call_id: id.clone(),
                            tool_name: name.clone(),
                            presentation,
                        }));
                    }
                }
            }
        }
        events.push(AgentEvent::Session(SessionEvent::MessageEnd { message }));
    }

    fn user(&mut self, raw: &Value, events: &mut Vec<AgentEvent>) {
        if token(&raw["parent_tool_use_id"]).is_some() {
            return;
        }
        let results = tool_results(raw);
        if !results.is_empty() {
            for (id, is_error, text) in results {
                let name = self
                    .tools
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| "tool".to_owned());
                events.push(AgentEvent::Session(SessionEvent::ToolEnd {
                    state: if is_error {
                        ActivityState::Failed
                    } else {
                        ActivityState::Succeeded
                    },
                    tool_call_id: id,
                    tool_name: name,
                    result: json!({"content": [{"type": "text", "text": text}]}),
                    is_error,
                    execution_duration: None,
                    projection: None,
                }));
            }
            return;
        }
        // Agent-originated user content is product context (slash-command output,
        // injected notices), never the prompt this client already displayed.
        let message = self.message(MessageRole::User, &raw["message"]["content"], raw);
        if message.blocks.is_empty() {
            return;
        }
        let mut message = message;
        message.annotation = true;
        message.title_eligible = false;
        message.state = Some(ActivityState::Succeeded);
        events.push(AgentEvent::Session(SessionEvent::MessageEnd { message }));
    }

    fn result(&mut self, raw: &Value, events: &mut Vec<AgentEvent>) {
        self.streaming = false;
        self.compacting = false;
        if let Some(snapshot) = usage_snapshot(raw, self.model.as_deref()) {
            self.usage_sequence = self.usage_sequence.saturating_add(1);
            let mut snapshot = snapshot;
            snapshot.observation = Some(UsageObservation::new(
                format!("claude:{}", self.session),
                self.usage_sequence,
            ));
            events.push(AgentEvent::Session(SessionEvent::UsageUpdated(snapshot)));
        }
        let is_error = raw["is_error"].as_bool().unwrap_or(false);
        if is_error && !self.aborted {
            let message = raw["result"]
                .as_str()
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
                .or_else(|| {
                    token(&raw["subtype"])
                        .map(|subtype| format!("Claude Code turn ended: {subtype}"))
                })
                .unwrap_or_else(|| "Claude Code turn failed".into());
            events.push(AgentEvent::Diagnostic(
                octarium_agent_protocol::AgentDiagnostic::Advisory {
                    code: "turn_failed".into(),
                    detail: message,
                },
            ));
        }
        self.aborted = false;
        events.push(AgentEvent::Session(SessionEvent::TurnEnd {
            raw: raw.clone(),
        }));
        events.push(AgentEvent::Session(SessionEvent::AgentEnd {
            will_retry: false,
        }));
        events.push(AgentEvent::Session(SessionEvent::AgentSettled));
    }

    fn init(&mut self, raw: &Value) -> Vec<AgentEvent> {
        if let Some(session) = token(&raw["session_id"])
            && session != self.session
        {
            if self.session.is_empty() {
                self.session = session.to_owned();
            } else {
                return vec![AgentEvent::ForeignSession];
            }
        }
        if let Some(model) = token(&raw["model"]) {
            self.model = Some(model.to_owned());
        }
        self.permission_mode = token(&raw["permissionMode"]).map(str::to_owned);
        Vec::new()
    }

    fn status(&mut self, raw: &Value) {
        match raw["status"].as_str() {
            Some("requesting" | "streaming" | "thinking") => {
                self.streaming = true;
                self.compacting = false;
            }
            Some("compacting") => {
                self.compacting = true;
                self.streaming = true;
            }
            Some("idle") => {
                self.streaming = false;
                self.compacting = false;
            }
            _ => {}
        }
        if let Some(mode) = token(&raw["permissionMode"]) {
            self.permission_mode = Some(mode.to_owned());
        }
    }

    pub(crate) fn initialize(&mut self, response: &Value, steer: bool) -> Vec<AgentEvent> {
        if let Some(commands) = response["commands"].as_array() {
            let mut inventory = CommandInventory::default();
            for command in commands {
                let Some(name) = token(&command["name"]) else {
                    continue;
                };
                inventory.commands.push(AgentCommand {
                    name: name.to_owned(),
                    description: command["description"].as_str().map(str::to_owned),
                    input_hint: None,
                    source: "claude-code".into(),
                });
                if inventory.commands.len() > 4096 {
                    break;
                }
            }
            // Refresh and inspection read the agent's own files; steering is not
            // a native host channel, so it stays refused.
            inventory.subagents = SubagentCapabilities {
                refresh: true,
                inspect: true,
                steer,
            };
            self.command_revision = self.command_revision.saturating_add(1);
            inventory.revision = Some(self.command_revision);
            self.commands = inventory.normalized().unwrap_or_default();
        }
        if let Some(models) = response["models"].as_array() {
            self.models = models.iter().filter_map(model_from_wire).collect();
        }
        let mut events = vec![AgentEvent::CommandsChanged(self.commands.clone())];
        if !self.models.is_empty() {
            events.push(AgentEvent::SelectionChanged(Box::new(self.selection())));
        }
        events
    }

    fn control_request(&mut self, raw: &Value, decoded: &mut Decoded) {
        let Some(request_id) = token(&raw["request_id"]) else {
            return;
        };
        let request = &raw["request"];
        let subtype = request["subtype"].as_str().unwrap_or_default();
        if subtype == "hook_callback" {
            decoded.hook = Some(HookCallback {
                request_id: request_id.to_owned(),
                agent_id: token(&request["input"]["agent_id"]).map(str::to_owned),
                agent_type: token(&request["input"]["agent_type"]).map(str::to_owned),
                tool_name: token(&request["input"]["tool_name"]).map(str::to_owned),
                tool_use_id: token(&request["tool_use_id"])
                    .or_else(|| token(&request["input"]["tool_use_id"]))
                    .map(str::to_owned),
            });
            return;
        }
        if subtype != "can_use_tool" {
            decoded
                .replies
                .push(unsupported_response(request_id, subtype));
            return;
        }
        let Some(tool_use_id) = token(&request["tool_use_id"]) else {
            decoded
                .replies
                .push(unsupported_response(request_id, subtype));
            return;
        };
        let tool_name = token(&request["tool_name"])
            .or_else(|| token(&request["display_name"]))
            .unwrap_or("tool")
            .to_owned();
        self.pending_permissions
            .insert(tool_use_id.to_owned(), request_id.to_owned());
        decoded.permission = Some(WirePermission {
            request_id: request_id.to_owned(),
            tool_name,
            input: request["input"].clone(),
            description: request["description"].as_str().map(str::to_owned),
        });
    }

    fn control_response(&mut self, raw: &Value, decoded: &mut Decoded) {
        let response = &raw["response"];
        let Some(request_id) = token(&response["request_id"]) else {
            return;
        };
        let result = if response["subtype"] == "success" {
            Ok(response["response"].clone())
        } else {
            Err(token(&response["error"])
                .unwrap_or("Claude Code rejected the request")
                .to_owned())
        };
        decoded.control = Some(ControlReply {
            request_id: request_id.to_owned(),
            response: result,
        });
    }

    pub(crate) fn selection(&self) -> SessionSelection {
        SessionSelection {
            session_id: self.session.clone(),
            model: self
                .models
                .iter()
                .find(|model| Some(&model.id) == self.model.as_ref())
                .cloned(),
            thinking_level: None,
            session_name: self.session_name.clone(),
            session_file: self
                .session_file
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            is_streaming: Some(self.streaming),
            is_compacting: Some(self.compacting),
            settings: None,
        }
    }

    /// Permission settlement observed from the agent side, before any host answer.
    pub(crate) fn permission_settled(&mut self, raw: &Value) -> Option<AgentEvent> {
        let tool_use_id = token(&raw["tool_use_id"])?;
        // The product request id is the agent's own request id, not the tool call.
        let request = self.pending_permissions.remove(tool_use_id)?;
        Some(AgentEvent::PermissionSettled {
            request,
            timed_out: false,
        })
    }

    /// One frame in, product events out.
    pub(crate) fn frame(&mut self, raw: Value) -> Decoded {
        let mut decoded = Decoded::empty();
        match raw["type"].as_str() {
            Some("system") => match raw["subtype"].as_str() {
                Some("init") => decoded.events = self.init(&raw),
                Some("status") => self.status(&raw),
                Some("permission_denied") => {
                    if let Some(event) = self.permission_settled(&raw) {
                        decoded.events.push(event);
                    }
                }
                Some("compact_boundary") => {
                    decoded
                        .events
                        .push(AgentEvent::Session(SessionEvent::CompactionObserved {
                            source_id: token(&raw["uuid"]).unwrap_or("claude-compaction").into(),
                            state: ActivityState::Succeeded,
                            raw: raw.clone(),
                        }))
                }
                _ => decoded.events.push(AgentEvent::Unknown {
                    origin: raw["subtype"]
                        .as_str()
                        .map(|subtype| format!("claude:system:{subtype}"))
                        .unwrap_or_else(|| "claude:system".into()),
                    raw,
                }),
            },
            Some("stream_event") => self.stream_event(&raw, &mut decoded.events),
            Some("assistant") => self.assistant(&raw, &mut decoded.events),
            Some("user") => self.user(&raw, &mut decoded.events),
            Some("result") => self.result(&raw, &mut decoded.events),
            Some("control_request") => self.control_request(&raw, &mut decoded),
            Some("control_response") => self.control_response(&raw, &mut decoded),
            Some(other) => decoded.events.push(AgentEvent::Unknown {
                origin: format!("claude:{other}"),
                raw,
            }),
            None => decoded.events.push(AgentEvent::Unknown {
                origin: "claude".into(),
                raw,
            }),
        }
        decoded
    }

    pub(crate) fn note_dropped(&mut self) {
        self.dropped = self.dropped.saturating_add(1);
    }

    /// Replace coalesced loss evidence with one bounded diagnostic.
    pub(crate) fn dropped_diagnostic(&mut self) -> Option<AgentEvent> {
        if self.dropped == 0 {
            return None;
        }
        let count = std::mem::take(&mut self.dropped);
        Some(AgentEvent::Diagnostic(
            octarium_agent_protocol::AgentDiagnostic::DroppedOutput { count },
        ))
    }
}

/// Decoded response payloads for the operations this adapter serves.
pub(crate) fn response_for(operation: &SessionOperation, value: Value) -> AgentResponse {
    let payload = match operation {
        SessionOperation::SetModel => match model_from_wire(&json!({
            "value": value["model"],
            "displayName": value["model"],
        })) {
            Some(model) => ResponsePayload::Model(Ok(model)),
            None => ResponsePayload::Other,
        },
        _ => ResponsePayload::Ack,
    };
    AgentResponse {
        id: None,
        command: Some(operation.clone()),
        success: true,
        error: None,
        payload,
        selection_metadata: None,
        output: Some(value),
    }
}

pub(crate) fn invalid_response(operation: SessionOperation, error: String) -> AgentResponse {
    AgentResponse {
        id: None,
        command: Some(operation),
        success: false,
        error: Some(error),
        payload: ResponsePayload::Other,
        selection_metadata: None,
        output: None,
    }
}

pub(crate) fn selection_metadata(selection: &SessionSelection) -> SelectionMetadata {
    SelectionMetadata {
        session_id: Some(selection.session_id.clone()),
        name: Some(selection.session_name.clone()),
        file: selection.session_file.as_ref().map(PathBuf::from),
    }
}

#[cfg(test)]
mod tests;
