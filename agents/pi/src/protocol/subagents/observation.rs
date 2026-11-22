use std::collections::HashSet;

use octarium_domain::session::subagents::{
    MAX_INSPECTION_BYTES, MAX_INSPECTION_MESSAGES, SubagentEvent, observation::*,
};
use serde_json::Value;

pub const OBSERVATION_WIDGET_KEY: &str = "octarium-subagents";
pub const OBSERVATION_WIDGET_PREFIX: &str = "OCTARIUM_SUBAGENTS_JSON:";
pub const OBSERVATION_INSPECT_WIDGET_KEY: &str = "octarium-subagents-inspect";
pub const OBSERVATION_INSPECT_WIDGET_PREFIX: &str = "OCTARIUM_SUBAGENTS_INSPECT_JSON:";
pub const OBSERVATION_CONTROL_WIDGET_KEY: &str = "octarium-subagents-control";
pub const OBSERVATION_CONTROL_WIDGET_PREFIX: &str = "OCTARIUM_SUBAGENTS_CONTROL_JSON:";
const MAX_REVISION: u64 = 9_007_199_254_740_991;
const MAX_CONTENT_BYTES: usize = 128 * 1024;
const MAX_DETAIL_BYTES: usize = 1024 * 1024;

pub(super) fn token(text: &str) -> Result<(), String> {
    if text.is_empty() || text.encode_utf16().count() > 256 || text.chars().any(char::is_control) {
        return Err("invalid observation identity".into());
    }
    Ok(())
}
pub(super) fn identity(value: &ObservationIdentity, owner: &str) -> Result<(), String> {
    if value.owner_session_uuid != owner
        || !matches!(
            value.provider_id.as_str(),
            "pi-subagents" | "pi-session-observer"
        )
    {
        return Err("foreign observation identity".into());
    }
    for text in [
        &value.owner_session_uuid,
        &value.provider_id,
        &value.run_id,
        &value.node_id,
    ] {
        token(text)?;
    }
    Ok(())
}
fn text(value: &str, chars: usize) -> Result<(), String> {
    if value.chars().count() > chars {
        Err("observation text exceeds bound".into())
    } else {
        Ok(())
    }
}
fn optional(value: &Option<String>, max: usize) -> Result<(), String> {
    value.as_deref().map_or(Ok(()), |value| text(value, max))
}
fn revision(value: u64) -> Result<(), String> {
    if value > MAX_REVISION {
        Err("observation revision exceeds producer range".into())
    } else {
        Ok(())
    }
}
fn node(
    value: &ObservationNode,
    owner: &str,
    parent: Option<&ObservationIdentity>,
    depth: usize,
    identities: &mut HashSet<ObservationIdentity>,
) -> Result<(), String> {
    if depth > 16 || identities.len() >= 1024 {
        return Err("observation tree exceeds bounds".into());
    }
    identity(&value.identity, owner)?;
    if !identities.insert(value.identity.clone()) {
        return Err("duplicate observation identity".into());
    }
    if let Some(parent) = parent {
        if value.parent.as_ref() != Some(parent) {
            return Err("observation parent does not match tree".into());
        }
    } else if let Some(parent) = &value.parent {
        identity(parent, owner)?;
    }
    if let Some(predecessor) = &value.predecessor {
        identity(predecessor, owner)?;
    }
    text(&value.label, 160)?;
    if value
        .controls
        .as_ref()
        .is_some_and(|controls| controls.steer)
        && value.kind != ObservationNodeKind::Agent
    {
        return Err("only an agent node can advertise steering".into());
    }
    for value in [&value.mode, &value.workflow_key, &value.context] {
        optional(value, 256)?;
    }
    if let Some(activity) = &value.activity {
        optional(&activity.state, 160)?;
        optional(&activity.current_tool, 160)?;
    }
    if let Some(runner) = &value.runner {
        text(&runner.kind, 64)?;
        optional(&runner.provider, 160)?;
        optional(&runner.machine, 160)?;
    }
    if (value.kind == ObservationNodeKind::HostStep) != value.host_step.is_some() {
        return Err("invalid observed host-step metadata".into());
    }
    if let Some(host) = &value.host_step {
        for value in [
            &host.provider,
            &host.role,
            &host.reason_code,
            &host.detail,
            &host.target,
            &host.report,
        ] {
            optional(value, 2000)?;
        }
    }
    for child in &value.children {
        node(child, owner, Some(&value.identity), depth + 1, identities)?;
    }
    Ok(())
}
pub(crate) fn snapshot(value: &ObservationSnapshot) -> Result<(), String> {
    if value.inventory_mode.as_deref().is_some_and(|mode| {
        !matches!(
            mode,
            "full-tree-companion" | "native-tree-companion" | "independent-companion"
        )
    }) {
        return Err("unsupported observation inventory mode".into());
    }
    token(&value.owner_session_uuid)?;
    token(&value.epoch)?;
    revision(value.revision)?;
    for count in [
        value.active_executions,
        value.omitted.roots,
        value.omitted.nodes,
        value.omitted.history,
    ] {
        revision(count)?;
    }
    if value.roots.len() > 50
        || value.coverage.modes.len() > 32
        || value.coverage.limitations.len() > 32
    {
        return Err("observation inventory exceeds bound".into());
    }
    for mode in &value.coverage.modes {
        text(mode, 64)?;
    }
    for limitation in &value.coverage.limitations {
        text(limitation, 2000)?;
    }
    optional(&value.history_error, 2000)?;
    let mut identities = HashSet::new();
    for root in &value.roots {
        node(root, &value.owner_session_uuid, None, 0, &mut identities)?;
    }
    Ok(())
}
fn structured_evidence(id: Option<&str>, content: Option<&Vec<Value>>) -> Result<(), String> {
    if let Some(id) = id {
        token(id)?;
    }
    if let Some(content) = content
        && serde_json::to_vec(content)
            .map_err(|e| e.to_string())?
            .len()
            > MAX_CONTENT_BYTES
    {
        return Err("observation structured content exceeds byte bound".into());
    }
    Ok(())
}
pub(super) fn original_evidence(
    raw: Option<&Value>,
    event: Option<&Value>,
    role: &str,
    tool_id: Option<&str>,
    kind: octarium_domain::session::subagents::InspectionMessageKind,
    phase: Option<ObservationStreamPhase>,
) -> Result<(), String> {
    if raw.is_some() && event.is_some() {
        return Err("ambiguous original observation evidence".into());
    }
    for value in [raw, event].into_iter().flatten() {
        if !value.is_object()
            || serde_json::to_vec(value).map_err(|e| e.to_string())?.len() > MAX_CONTENT_BYTES
        {
            return Err("original observation envelope exceeds bound or is not an object".into());
        }
    }
    if raw.is_some_and(|raw| {
        raw["role"].as_str() != Some(role)
            || (role == "toolResult" && raw["toolCallId"].as_str() != tool_id)
    }) {
        return Err("original observation message identity does not match".into());
    }
    if let Some(event) = event
        && (!matches!(
            event["type"].as_str(),
            Some("tool_execution_update" | "tool_execution_end")
        ) || role != "toolResult"
            || kind != octarium_domain::session::subagents::InspectionMessageKind::ToolResult
            || tool_id.is_none()
            || event["toolCallId"].as_str() != tool_id
            || phase
                != Some(if event["type"] == "tool_execution_update" {
                    ObservationStreamPhase::Streaming
                } else {
                    ObservationStreamPhase::Complete
                }))
    {
        return Err("original tool observation identity does not match".into());
    }
    Ok(())
}
pub(super) fn evidence_correspondence(
    raw: Option<&Value>,
    event: Option<&Value>,
    content: Option<&Vec<Value>>,
    name: Option<&str>,
    is_error: Option<bool>,
) -> Result<(), String> {
    let original = raw.or_else(|| {
        event.map(|event| {
            if event["type"] == "tool_execution_update" {
                &event["partialResult"]
            } else {
                &event["result"]
            }
        })
    });
    if let (Some(original), Some(content)) = (original, content)
        && original.get("content").is_some_and(|value| match value {
            Value::String(text) => !matches!(content.as_slice(), [block] if block["type"] == "text" && block["text"].as_str() == Some(text.as_str())),
            Value::Array(values) => values != content,
            _ => true,
        })
    {
        return Err("original observation content does not match".into());
    }
    if let Some(original) = raw.filter(|raw| raw["role"] == "toolResult").or(event)
        && (name.is_some()
            && original
                .get("toolName")
                .and_then(Value::as_str)
                .is_some_and(|original| Some(original) != name)
            || is_error.is_some()
                && original
                    .get("isError")
                    .and_then(Value::as_bool)
                    .is_some_and(|original| Some(original) != is_error))
    {
        return Err("original tool observation state does not match".into());
    }
    Ok(())
}
fn reply(value: &ObservationInspectReply) -> Result<(), String> {
    if !super::request_id_valid(&value.request_id) || value.messages.len() > MAX_INSPECTION_MESSAGES
    {
        return Err("invalid observation request or message count".into());
    }
    identity(
        &value.target.identity,
        &value.target.identity.owner_session_uuid,
    )?;
    token(&value.target.epoch)?;
    revision(value.revision)?;
    revision(value.truncated.messages)?;
    optional(&value.label, 160)?;
    optional(&value.task, 2000)?;
    optional(&value.execution_error, 2000)?;
    if value
        .final_output
        .as_ref()
        .is_some_and(|value| value.len() > 8000)
        || value
            .transcript
            .as_ref()
            .is_some_and(|value| value.len() > 16_000)
    {
        return Err("observation detail exceeds byte bound".into());
    }
    if let Some(error) = &value.error {
        text(&error.message, 2000)?;
    }
    if let Some(errors) = &value.field_errors {
        optional(&errors.transcript, 2000)?;
        optional(&errors.output, 2000)?;
    }
    for message in &value.messages {
        structured_evidence(message.tool_call_id.as_deref(), message.content.as_ref())?;
        original_evidence(
            message.raw_message.as_ref(),
            message.tool_event.as_ref(),
            &message.role,
            message.tool_call_id.as_deref(),
            message.kind,
            message.phase,
        )?;
        evidence_correspondence(
            message.raw_message.as_ref(),
            message.tool_event.as_ref(),
            message.content.as_ref(),
            message.name.as_deref(),
            message.is_error,
        )?;
        text(&message.role, 32)?;
        optional(&message.name, 96)?;
        if message.text.len() > MAX_CONTENT_BYTES {
            return Err("observation message exceeds byte bound".into());
        }
    }
    if let Some(stream) = &value.stream {
        token(&stream.attempt)?;
        token(&stream.session_id)?;
        if value
            .history
            .as_ref()
            .and_then(|history| history.session_id.as_ref())
            .is_some_and(|id| id != &stream.session_id)
        {
            return Err("observation stream and history sessions differ".into());
        }
        revision(stream.sequence)?;
        for id in [&stream.task_entry_id, &stream.task_message_key]
            .into_iter()
            .flatten()
        {
            token(id)?;
        }
        if let Some(loss) = &stream.content_loss {
            if loss.canonical_ids.len() > 200 {
                return Err("observation content loss exceeds bound".into());
            }
            let mut ids = HashSet::new();
            for id in &loss.canonical_ids {
                token(id)?;
                if !ids.insert(id) {
                    return Err("duplicate observation content loss identity".into());
                }
            }
        }
        if let Some(metadata) = &stream.metadata {
            optional(&metadata.model, 256)?;
            optional(&metadata.provider, 256)?;
            optional(&metadata.thinking, 256)?;
            for count in [metadata.context_tokens, metadata.context_window]
                .into_iter()
                .flatten()
            {
                revision(count)?;
            }
        }
        if let Some(id) = &stream.committed_through {
            token(id)?;
        }
        if stream.messages.len() > 32 {
            return Err("observation stream exceeds message bound".into());
        }
        let mut keys = HashSet::new();
        let mut slots = HashSet::new();
        for message in &stream.messages {
            structured_evidence(message.tool_call_id.as_deref(), message.content.as_ref())?;
            original_evidence(
                message.raw_message.as_ref(),
                message.tool_event.as_ref(),
                &message.role,
                message.tool_call_id.as_deref(),
                message.kind,
                Some(message.phase),
            )?;
            evidence_correspondence(
                message.raw_message.as_ref(),
                message.tool_event.as_ref(),
                message.content.as_ref(),
                message.name.as_deref(),
                Some(message.is_error),
            )?;
            token(&message.key)?;
            if !keys.insert(&message.key) {
                return Err("duplicate observation stream key".into());
            }
            text(&message.role, 32)?;
            optional(&message.name, 96)?;
            if message.text.len() > MAX_CONTENT_BYTES {
                return Err("observation stream text exceeds byte bound".into());
            }
            if let Some(key) = &message.message_key {
                token(key)?;
                let offset = message
                    .block_offset
                    .ok_or("message slot is missing its block offset")?;
                if !slots.insert((key, offset)) {
                    return Err("duplicate observation message slot".into());
                }
            }
            if message
                .block_offset
                .is_some_and(|offset| offset > 1_000_000)
            {
                return Err("observation block offset exceeds bound".into());
            }
            if let Some(id) = &message.canonical_id {
                token(id)?;
                if message.phase != ObservationStreamPhase::Complete {
                    return Err("uncommitted observation stream has canonical identity".into());
                }
            }
        }
    }
    if value.evidence_producer() == InspectProducer::Plugin && value.stream.is_some() {
        return Err("plugin reply must not carry live capture frames".into());
    }
    Ok(())
}

pub(super) fn decode_widget(raw: &Value) -> Option<SubagentEvent> {
    let key = raw.get("widgetKey")?.as_str()?;
    if key == OBSERVATION_CONTROL_WIDGET_KEY {
        let decode = || -> Result<SubagentEvent, String> {
            let Some(lines) = raw.get("widgetLines").filter(|lines| !lines.is_null()) else {
                return Ok(SubagentEvent::Observation(ObservationEvent::Control(None)));
            };
            let lines = lines
                .as_array()
                .ok_or("control widgetLines must be an array")?;
            if lines.len() != 1 {
                return Err("expected one control receipt line".into());
            }
            let source = lines[0]
                .as_str()
                .and_then(|line| line.strip_prefix(OBSERVATION_CONTROL_WIDGET_PREFIX))
                .ok_or("missing control receipt prefix")?;
            if source.len() > MAX_INSPECTION_BYTES {
                return Err("control receipt exceeds transport bound".into());
            }
            let receipt: ObservationControlReceipt =
                super::parse(source, OBSERVATION_CONTROL_KIND)?;
            if !super::request_id_valid(&receipt.request_id) {
                return Err("invalid control request ID".into());
            }
            identity(
                &receipt.target.identity,
                &receipt.target.identity.owner_session_uuid,
            )?;
            token(&receipt.target.epoch)?;
            optional(&receipt.reason, 2000)?;
            Ok(SubagentEvent::Observation(ObservationEvent::Control(Some(
                Box::new(receipt),
            ))))
        };
        return Some(decode().unwrap_or_else(|message| SubagentEvent::Malformed {
            widget_key: key.to_owned(),
            message,
        }));
    }
    let (prefix, is_snapshot) = match key {
        OBSERVATION_WIDGET_KEY => (OBSERVATION_WIDGET_PREFIX, true),
        OBSERVATION_INSPECT_WIDGET_KEY => (OBSERVATION_INSPECT_WIDGET_PREFIX, false),
        _ => return None,
    };
    let event = |event| SubagentEvent::Observation(event);
    let Some(lines) = raw.get("widgetLines").filter(|lines| !lines.is_null()) else {
        return Some(event(if is_snapshot {
            ObservationEvent::Snapshot(None)
        } else {
            ObservationEvent::Inspection(None)
        }));
    };
    let decode =
        || -> Result<SubagentEvent, String> {
            let lines = lines.as_array().ok_or("widgetLines must be an array")?;
            if lines.len() != 1 {
                return Err("expected one observation line".into());
            }
            let source = lines[0]
                .as_str()
                .and_then(|line| line.strip_prefix(prefix))
                .ok_or("missing observation prefix")?;
            let max_bytes = if is_snapshot {
                MAX_INSPECTION_BYTES
            } else {
                MAX_DETAIL_BYTES
            };
            if source.len() > max_bytes {
                return Err("observation frame exceeds byte bound".into());
            }
            if is_snapshot {
                let value: ObservationSnapshot = super::parse(source, OBSERVATION_KIND)?;
                snapshot(&value)?;
                Ok(event(ObservationEvent::Snapshot(Some(Box::new(value)))))
            } else {
                let mut value: ObservationInspectReply =
                    super::parse(source, OBSERVATION_INSPECTION_KIND)?;
                reply(&value)?;
                crate::agent::child::normalize_observation_reply(&mut value);
                crate::agent::child::locate_history(value.history.as_mut(), source);
                Ok(event(ObservationEvent::Inspection(Some(Box::new(
                    ObservationInspection {
                        history: {
                            if value.history.as_ref().is_some_and(|history| {
                                history.entries.len() > MAX_INSPECTION_MESSAGES
                            }) {
                                return Err("child history exceeds entry bound".into());
                            }
                            // The complete observation frame has its own bounded
                            // budget. Legacy detail retains its original 64-KiB cap.
                            super::select_child_history(value.history.as_mut(), false)?
                        },
                        reply: value,
                        source: source.to_owned(),
                    },
                )))))
            }
        };
    Some(decode().unwrap_or_else(|message| SubagentEvent::Malformed {
        widget_key: key.to_owned(),
        message,
    }))
}

pub fn inspection_command(request: &ObservationInspectRequest) -> Result<Value, String> {
    if !super::request_id_valid(&request.request_id)
        || !(1..=MAX_INSPECTION_MESSAGES).contains(&request.limit)
    {
        return Err("invalid observation request".into());
    }
    identity(
        &request.target.identity,
        &request.target.identity.owner_session_uuid,
    )?;
    token(&request.target.epoch)?;
    let source = serde_json::to_vec(request).map_err(|error| error.to_string())?;
    if source.len() > 4096 {
        return Err("observation request exceeds bound".into());
    }
    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(source);
    Ok(
        serde_json::json!({"type":"prompt", "message":format!("/octarium-subagents-inspect {encoded}")}),
    )
}

pub fn has_inspection_command(data: &Value) -> Result<bool, String> {
    super::has_extension_command(data, "octarium-subagents-inspect")
}

pub fn new_inspection_request(
    target: ObservationTarget,
    limit: usize,
) -> Result<ObservationInspectRequest, String> {
    let request_id = super::new_request_id()?;
    let request = ObservationInspectRequest {
        request_id,
        target,
        limit,
    };
    inspection_command(&request)?;
    Ok(request)
}

pub fn steer_command(request: &ObservationSteerRequest) -> Result<Value, String> {
    if !super::request_id_valid(&request.request_id)
        || request.request_id.len() > 128
        || !request
            .request_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        || (!request.receipt_only && request.message.trim().is_empty())
        || request.message.len() > MAX_STEER_TEXT_BYTES
    {
        return Err("invalid child steering request".into());
    }
    identity(
        &request.target.identity,
        &request.target.identity.owner_session_uuid,
    )?;
    token(&request.target.epoch)?;
    let source = serde_json::to_vec(request).map_err(|error| error.to_string())?;
    if source.len() > 24 * 1024 {
        return Err("encoded child steering request exceeds bound".into());
    }
    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(source);
    Ok(
        serde_json::json!({"type":"prompt", "message":format!("/octarium-subagents-steer {encoded}")}),
    )
}

pub fn has_steer_command(data: &Value) -> Result<bool, String> {
    super::has_extension_command(data, "octarium-subagents-steer")
}

pub fn new_steer_request(
    target: ObservationTarget,
    message: String,
) -> Result<ObservationSteerRequest, String> {
    let request_id = super::new_request_id()?;
    let request = ObservationSteerRequest {
        request_id,
        target,
        message,
        receipt_only: false,
    };
    steer_command(&request)?;
    Ok(request)
}

#[cfg(test)]
mod tests;
