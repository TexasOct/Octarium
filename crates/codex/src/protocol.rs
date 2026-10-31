//! Codex-owned normalization. Raw evidence never selects a generic projection.
use std::collections::{HashMap, HashSet};

use minipi_agent_protocol::{AvailableModel, SessionSelection};
use minipi_domain::session::{
    event::SessionEvent,
    history::{EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind},
    message::{ContentBlock, MessageDelta, MessageRole, NormalizedMessage, PayloadCoverage},
};
use serde_json::{Value, json};

pub(crate) const MAX_FRAME: usize = 4 * 1024 * 1024;
pub(crate) const MAX_HISTORY: usize = 8 * 1024 * 1024;

pub(crate) fn token(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
}
pub(crate) fn model(value: &Value) -> Result<AvailableModel, String> {
    let id = token(&value["model"]).ok_or("missing Codex model")?;
    Ok(AvailableModel {
        provider: "codex".into(),
        id: id.into(),
        name: value["displayName"].as_str().unwrap_or(id).into(),
        reasoning: value["supportedReasoningEfforts"]
            .as_array()
            .is_some_and(|v| !v.is_empty()),
        metadata: value.as_object().cloned().unwrap_or_default(),
    })
}

pub(crate) struct Projection {
    pub(crate) thread: String,
    pub(crate) selection: SessionSelection,
    pub(crate) turn: Option<String>,
    streaming: Option<(String, String)>,
    history: Vec<SessionEntry>,
    records: Vec<Value>,
    committed: HashSet<(String, String)>,
    history_bytes: usize,
    active_bytes: usize,
    completed_turns: HashSet<String>,
    /// Unknown native fields remain evidence, not a source of semantic joins.
    items: HashMap<(String, String), Value>,
}
impl Projection {
    pub(crate) fn new(session: &str, result: &Value) -> Result<Self, String> {
        let thread = token(&result["thread"]["id"])
            .ok_or("missing Codex thread ID")?
            .to_owned();
        let id = token(&result["model"]).ok_or("missing effective Codex model")?;
        Ok(Self {
            thread,
            selection: SessionSelection {
                session_id: session.into(),
                model: Some(AvailableModel {
                    provider: "codex".into(),
                    id: id.into(),
                    name: id.into(),
                    reasoning: false,
                    metadata: Default::default(),
                }),
                thinking_level: result["reasoningEffort"].as_str().map(Into::into),
                session_name: result["thread"]["name"].as_str().map(str::to_owned),
                is_streaming: Some(false),
                is_compacting: Some(false),
                ..Default::default()
            },
            turn: None,
            streaming: None,
            history: vec![],
            records: vec![],
            committed: HashSet::new(),
            history_bytes: 0,
            active_bytes: 0,
            completed_turns: HashSet::new(),
            items: HashMap::new(),
        })
    }
    pub(crate) fn snapshot(&self) -> Value {
        json!({"items": self.records,
            "selection":{"model":self.selection.model,"thinking":self.selection.thinking_level,
                "name":self.selection.session_name},"completedTurns":self.completed_turns})
    }
    pub(crate) fn restore(&mut self, snapshot: &Value) -> Result<(), String> {
        let items = snapshot["items"]
            .as_array()
            .ok_or("Codex saved snapshot has no items")?;
        for item in items {
            self.commit(item)?;
        }
        if let Some(turns) = snapshot["completedTurns"].as_array() {
            for turn in turns {
                self.completed_turns
                    .insert(token(turn).ok_or("invalid completed turn")?.into());
            }
        }
        Ok(())
    }
    pub(crate) fn commit(&mut self, record: &Value) -> Result<Vec<SessionEntry>, String> {
        let turn = token(&record["turnId"])
            .ok_or("Codex history record has no turn identity")?
            .to_owned();
        let item = &record["item"];
        let id = token(&item["id"])
            .ok_or("Codex history record has no item identity")?
            .to_owned();
        let key = (turn.clone(), id.clone());
        if self.committed.contains(&key) {
            return Ok(vec![]);
        }
        let bytes = serde_json::to_vec(record).map_err(|e| e.to_string())?.len();
        if self.history_bytes + bytes > MAX_HISTORY || self.history.len() >= 4096 {
            return Err("Codex observed history capacity exceeded".into());
        }
        let tool_id = crate::tools::key(&self.thread, &turn, &id);
        let messages =
            crate::tools::messages(item, &tool_id).unwrap_or_else(|| vec![normalize(item)]);
        let mut entries = vec![];
        for (index, message) in messages.into_iter().enumerate() {
            let entry_id = serde_json::to_string(&json!([self.thread, turn, id, index]))
                .map_err(|e| e.to_string())?;
            let entry = SessionEntry {
                meta: EntryMeta::new(
                    Some(entry_id),
                    self.history.last().and_then(|entry| entry.meta.id.clone()),
                    None,
                    record.clone(),
                ),
                kind: SessionEntryKind::Message(message),
            };
            self.history.push(entry.clone());
            entries.push(entry);
        }
        self.history_bytes += bytes;
        self.records.push(record.clone());
        self.committed.insert(key);
        Ok(entries)
    }
    pub(crate) fn history(&self, after: Option<&str>) -> Result<HistoryBatch, String> {
        let start = match after {
            None => 0,
            Some(id) => self
                .history
                .iter()
                .position(|entry| entry.meta.id.as_deref() == Some(id))
                .map(|index| index + 1)
                .ok_or("Codex history cursor is no longer retained")?,
        };
        Ok(HistoryBatch {
            entries: self.history[start..].to_vec(),
            leaf_id: self.history.last().and_then(|entry| entry.meta.id.clone()),
        })
    }
    fn start_turn(&mut self, turn: &str, events: &mut Vec<SessionEvent>) -> Result<(), String> {
        if self.completed_turns.contains(turn) {
            return Err("late event for a completed Codex turn".into());
        }
        if let Some(active) = &self.turn {
            if active != turn {
                return Err("overlapping Codex turn identities".into());
            }
            return Ok(());
        }
        self.turn = Some(turn.into());
        self.selection.is_streaming = Some(true);
        events.extend([SessionEvent::AgentStart, SessionEvent::TurnStart]);
        Ok(())
    }
    pub(crate) fn accepted_turn(&mut self, value: &Value) -> Result<Vec<SessionEvent>, String> {
        let turn = token(&value["turn"]["id"]).ok_or("missing accepted Codex turn ID")?;
        // A very fast turn can complete before its start response arrives.
        if self.completed_turns.contains(turn) {
            return Ok(vec![]);
        }
        let mut events = vec![];
        self.start_turn(turn, &mut events)?;
        Ok(events)
    }
    pub(crate) fn notification(
        &mut self,
        method: &str,
        params: &Value,
    ) -> Result<Vec<SessionEvent>, String> {
        if params
            .get("threadId")
            .is_some_and(|id| id.as_str() != Some(&self.thread))
        {
            return Err("foreign Codex thread".into());
        }
        let mut events = vec![];
        match method {
            "thread/name/updated" => {
                self.selection.session_name = params["threadName"]
                    .as_str()
                    .or_else(|| params["name"].as_str())
                    .map(str::to_owned);
                events.push(SessionEvent::SessionInfoChanged {
                    name: self.selection.session_name.clone(),
                });
            }
            "thread/settings/updated" => {
                let settings = &params["threadSettings"];
                if let Some(model) = settings["model"].as_str() {
                    self.selection.model = Some(AvailableModel {
                        provider: "codex".into(),
                        id: model.into(),
                        name: model.into(),
                        reasoning: true,
                        metadata: Default::default(),
                    });
                }
                self.selection.thinking_level = settings["effort"].as_str().map(Into::into);
            }
            "item/commandExecution/outputDelta" => {
                let turn = token(&params["turnId"]).ok_or("missing command turn")?;
                let id = token(&params["itemId"]).ok_or("missing command item")?;
                if self.turn.as_deref() != Some(turn) {
                    return Err("stale command update".into());
                }
                events.push(SessionEvent::ToolUpdate {
                    tool_call_id: crate::tools::key(&self.thread, turn, id),
                    tool_name: "shell".into(),
                    partial_result: json!({"content":[{"type":"text","text":params["delta"]}]}),
                });
            }
            "turn/started" => {
                if params["threadId"].as_str() != Some(&self.thread) {
                    return Err("missing thread identity".into());
                }
                let turn = token(&params["turn"]["id"]).ok_or("missing turn ID")?;
                self.start_turn(turn, &mut events)?;
            }
            "item/started" | "item/completed" | "item/agentMessage/delta" => {
                if params["threadId"].as_str() != Some(&self.thread) {
                    return Err("missing thread identity".into());
                }
                let turn = token(&params["turnId"])
                    .ok_or("missing item turn ID")?
                    .to_owned();
                self.start_turn(&turn, &mut events)?;
                if method == "item/agentMessage/delta" {
                    let item = token(&params["itemId"]).ok_or("missing delta item ID")?;
                    if self
                        .streaming
                        .as_ref()
                        .is_some_and(|(t, id)| t == &turn && id == item)
                    {
                        let delta = params["delta"].as_str().ok_or("invalid text delta")?;
                        if let Some(partial) = self.items.get_mut(&(turn.clone(), item.to_owned()))
                        {
                            let text = partial["text"].as_str().unwrap_or("");
                            let growth = serde_json::to_vec(delta)
                                .map_err(|error| error.to_string())?
                                .len();
                            if text.len().saturating_add(delta.len()) > MAX_FRAME
                                || self.active_bytes.saturating_add(growth) > MAX_HISTORY
                            {
                                return Err("Codex streaming text exceeds bound".into());
                            }
                            self.active_bytes += growth;
                            partial["text"] = json!(format!("{text}{delta}"));
                        }
                        events.push(SessionEvent::MessageUpdate {
                            delta: MessageDelta::Text {
                                index: 0,
                                delta: delta.into(),
                            },
                        });
                    } else {
                        // The reducer has one stream slot. Never redirect a
                        // concurrent or out-of-order delta to a different item.
                        events.push(SessionEvent::Unknown {
                            event_type: Some(method.into()),
                            raw: params.clone(),
                        });
                    }
                    return Ok(events);
                }
                let item = &params["item"];
                let id = token(&item["id"])
                    .ok_or("missing item identity")?
                    .to_owned();
                let key = (turn.clone(), id.clone());
                if self.committed.contains(&key) {
                    return Ok(events);
                }
                if method == "item/started" {
                    if let Some(event) =
                        crate::tools::started(item, &crate::tools::key(&self.thread, &turn, &id))
                    {
                        events.push(event);
                    }
                    if item["type"] == "agentMessage" && self.streaming.is_none() {
                        self.streaming = Some(key.clone());
                        events.push(SessionEvent::MessageStart {
                            message: normalize(item),
                        });
                    }
                    let bytes = serde_json::to_vec(item)
                        .map_err(|error| error.to_string())?
                        .len();
                    if self.active_bytes.saturating_add(bytes) > MAX_HISTORY {
                        return Err("Codex active item byte capacity exceeded".into());
                    }
                    if self.items.len() >= 1024 {
                        return Err("Codex active item capacity exceeded".into());
                    }
                    if self.items.contains_key(&key) {
                        return Err("duplicate Codex item start".into());
                    }
                    self.active_bytes += bytes;
                    self.items.insert(key, item.clone());
                } else {
                    if let Some(previous) = self.items.remove(&key) {
                        let size = serde_json::to_vec(&previous)
                            .map_err(|error| error.to_string())?
                            .len();
                        self.active_bytes = self.active_bytes.saturating_sub(size);
                    }
                    let message = normalize(item);
                    if self.streaming.as_ref() == Some(&key) {
                        self.streaming = None;
                        events.push(SessionEvent::MessageEnd {
                            message: message.clone(),
                        });
                    }
                    if let Some(event) =
                        crate::tools::ended(item, &crate::tools::key(&self.thread, &turn, &id))
                    {
                        events.push(event);
                    }
                    for entry in self.commit(&json!({"turnId":turn,"item":item}))? {
                        events.push(SessionEvent::EntryAppended { entry });
                    }
                }
            }
            "turn/completed" => {
                if params["threadId"].as_str() != Some(&self.thread) {
                    return Err("missing thread identity".into());
                }
                let turn = token(&params["turn"]["id"]).ok_or("missing completed turn ID")?;
                if self.completed_turns.contains(turn) {
                    return Ok(events);
                }
                self.start_turn(turn, &mut events)?;
                let status = params["turn"]["status"]
                    .as_str()
                    .ok_or("missing terminal turn status")?;
                if !matches!(status, "completed" | "interrupted" | "failed") {
                    return Err("nonterminal completed-turn event".into());
                }
                let had_stream = self.streaming.is_some();
                if let Some(key) = self.streaming.take() {
                    let partial = self
                        .items
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| params.clone());
                    let mut message = normalize(&partial);
                    message.stop_reason = Some(
                        if status == "interrupted" {
                            "aborted"
                        } else {
                            "error"
                        }
                        .into(),
                    );
                    if status != "interrupted" {
                        message.error_message =
                            Some("Codex turn ended before the active item completed".into());
                    }
                    events.push(SessionEvent::MessageEnd { message });
                }
                if status == "failed" && !had_stream {
                    let mut message =
                        NormalizedMessage::new(MessageRole::Assistant, vec![], params.clone());
                    message.stop_reason = Some("error".into());
                    message.error_message = Some(
                        params["turn"]["error"]["message"]
                            .as_str()
                            .unwrap_or("Codex turn failed")
                            .into(),
                    );
                    events.push(SessionEvent::MessageEnd { message });
                }
                if let Some(error) = params["turn"]["error"]["message"].as_str() {
                    events.push(SessionEvent::Diagnostic {
                        message: error.into(),
                        origin: minipi_domain::DiagnosticOrigin::Unspecified,
                    });
                }
                if self.completed_turns.len() >= 4096 {
                    return Err("Codex completed-turn capacity exceeded".into());
                }
                self.completed_turns.insert(turn.into());
                self.turn = None;
                self.items.clear();
                self.active_bytes = 0;
                self.selection.is_streaming = Some(false);
                events.extend([
                    SessionEvent::TurnEnd {
                        raw: params.clone(),
                    },
                    SessionEvent::AgentEnd { will_retry: false },
                    SessionEvent::AgentSettled,
                ]);
            }
            _ => events.push(SessionEvent::Unknown {
                event_type: Some(method.into()),
                raw: params.clone(),
            }),
        }
        Ok(events)
    }
}

fn normalize(item: &Value) -> NormalizedMessage {
    let (role, blocks) = match item["type"].as_str() {
        Some("userMessage") => (
            MessageRole::User,
            item["content"]
                .as_array()
                .map(|content| {
                    content
                        .iter()
                        .map(|block| match block["type"].as_str() {
                            Some("text") if block["text"].is_string() => {
                                ContentBlock::Text(block["text"].as_str().unwrap().into())
                            }
                            Some("image")
                                if block["url"]
                                    .as_str()
                                    .is_some_and(|url| url.starts_with("data:image/")) =>
                            {
                                let url = block["url"].as_str().unwrap();
                                match url
                                    .strip_prefix("data:")
                                    .and_then(|value| value.split_once(";base64,"))
                                {
                                    Some((mime, data)) => ContentBlock::Image {
                                        mime_type: Some(mime.into()),
                                        data: Some(data.into()),
                                    },
                                    None => ContentBlock::Unknown(block.clone()),
                                }
                            }
                            _ => ContentBlock::Unknown(block.clone()),
                        })
                        .collect()
                })
                .unwrap_or_else(|| vec![ContentBlock::Unknown(item.clone())]),
        ),
        Some("agentMessage") if item["text"].is_string() => (
            MessageRole::Assistant,
            vec![ContentBlock::Text(item["text"].as_str().unwrap().into())],
        ),
        Some("reasoning") => (
            MessageRole::Assistant,
            vec![ContentBlock::Thinking(
                item["summary"]
                    .as_array()
                    .map(|parts| {
                        parts
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_default(),
            )],
        ),
        Some(kind) => (
            MessageRole::Unknown(kind.into()),
            vec![ContentBlock::Unknown(item.clone())],
        ),
        None => (
            MessageRole::Unknown("codex-item".into()),
            vec![ContentBlock::Unknown(item.clone())],
        ),
    };
    let mut message = NormalizedMessage::new(role, blocks, item.clone());
    // The original item is independent evidence; never reinterpret its metadata
    // in generic UI. Unknown items remain visible rather than fabricated tools.
    message.coverage = PayloadCoverage::normalized(vec![item.clone()]);
    message
}

#[cfg(test)]
mod tests;
