//! Decode dedicated widgets before they reach the generic extension shelf.
use minipi_domain::session::subagents::*;
use serde::de::DeserializeOwned;
use serde_json::Value;
pub mod observation;

pub const STATUS_WIDGET_KEY: &str = "subagent-async";
pub const STATUS_WIDGET_PREFIX: &str = "PI_SUBAGENT_ASYNC_JSON:";
pub const INSPECT_WIDGET_KEY: &str = "subagent-inspect";
pub const INSPECT_WIDGET_PREFIX: &str = "PI_SUBAGENT_INSPECT_JSON:";
const MAX_NODES: usize = 1024;
const MAX_DEPTH: usize = 16;

pub(super) fn decode_widget(raw: &Value) -> Option<SubagentEvent> {
    if let Some(event) = observation::decode_widget(raw) {
        return Some(event);
    }
    let key = raw.get("widgetKey")?.as_str()?;
    let prefix = match key {
        STATUS_WIDGET_KEY => STATUS_WIDGET_PREFIX,
        INSPECT_WIDGET_KEY => INSPECT_WIDGET_PREFIX,
        _ => return None,
    };
    let retract = || {
        if key == STATUS_WIDGET_KEY {
            SubagentEvent::Snapshot(None)
        } else {
            SubagentEvent::Inspection(None)
        }
    };
    let Some(lines) = raw.get("widgetLines").filter(|lines| !lines.is_null()) else {
        return Some(retract());
    };
    let decode = || -> Result<SubagentEvent, String> {
        let lines = lines.as_array().ok_or("widgetLines must be an array")?;
        if lines.len() != 1 {
            return Err("expected one prefixed JSON line".into());
        }
        let source = lines[0]
            .as_str()
            .and_then(|line| line.strip_prefix(prefix))
            .ok_or("missing protocol prefix")?;
        if source.len()
            > if key == STATUS_WIDGET_KEY {
                4 * 1024 * 1024
            } else {
                MAX_INSPECTION_BYTES
            }
        {
            return Err("payload exceeds 64KB".into());
        }
        if key == STATUS_WIDGET_KEY {
            let value: Value = serde_json::from_str(source).map_err(|error| error.to_string())?;
            if value.get("projectionError").is_some() {
                return Err("producer rejected full projection".into());
            }
            let full = match value.get("projection").and_then(Value::as_str) {
                None if value.get("projection").is_none() => false,
                Some("bounded") => false,
                Some("full") => true,
                _ => return Err("invalid projection mode".into()),
            };
            if !full && source.len() > MAX_INSPECTION_BYTES {
                return Err("bounded payload exceeds 64KB".into());
            }
            prevalidate_tree(&value, full)?;
            if value.get("kind").and_then(Value::as_str) != Some(STATUS_KIND)
                || value.get("version").and_then(Value::as_u64) != Some(1)
            {
                return Err("unsupported kind or version".into());
            }
            let snapshot: SubagentSnapshot =
                serde_json::from_value(value).map_err(|error| error.to_string())?;
            validate_snapshot(&snapshot, full)?;
            Ok(SubagentEvent::Snapshot(Some(Box::new(snapshot))))
        } else {
            let mut reply: SubagentInspectReply = parse(source, INSPECT_KIND)?;
            validate_reply(&reply)?;
            Ok(SubagentEvent::Inspection(Some(Box::new(
                SubagentInspection {
                    history: decode_child_history(reply.history.as_mut())?,
                    reply,
                    source: source.to_owned(),
                },
            ))))
        }
    };
    Some(decode().unwrap_or_else(|message| SubagentEvent::Malformed {
        widget_key: key.to_owned(),
        message,
    }))
}

fn parse<T: DeserializeOwned>(source: &str, kind: &str) -> Result<T, String> {
    let value: Value = serde_json::from_str(source).map_err(|error| error.to_string())?;
    if value.get("kind").and_then(Value::as_str) != Some(kind)
        || value.get("version").and_then(Value::as_u64) != Some(1)
    {
        return Err("unsupported kind or version".into());
    }
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn bounded(text: &str, max: usize) -> Result<(), String> {
    if text.encode_utf16().count() > max {
        Err("string exceeds protocol bound".into())
    } else {
        Ok(())
    }
}
fn optional(text: &Option<String>, max: usize) -> Result<(), String> {
    text.as_deref().map_or(Ok(()), |text| bounded(text, max))
}
fn prevalidate_tree(value: &Value, full: bool) -> Result<(), String> {
    let roots = value
        .get("runs")
        .and_then(Value::as_array)
        .ok_or("missing runs")?;
    let mut stack: Vec<_> = roots.iter().map(|node| (node, 0)).collect();
    let mut count = 0;
    while let Some((node, depth)) = stack.pop() {
        count += 1;
        if depth > if full { 48 } else { MAX_DEPTH }
            || count > if full { 100000 } else { MAX_NODES }
        {
            return Err("tree exceeds depth or node bound".into());
        }
        if let Some(children) = node.get("children") {
            let children = children.as_array().ok_or("invalid children")?;
            stack.extend(children.iter().map(|child| (child, depth + 1)));
        }
    }
    Ok(())
}
fn validate_snapshot(snapshot: &SubagentSnapshot, full: bool) -> Result<(), String> {
    if let Some(companion) = &snapshot.observation_companion {
        if companion.version != 1 {
            return Err("unsupported observation companion".into());
        }
        observation::token(&companion.owner_session_uuid)?;
        observation::token(&companion.epoch)?;
    }
    if full
        && (snapshot.omitted.runs != 0
            || snapshot.omitted.children != 0
            || snapshot.omitted.byte_limit_exceeded)
    {
        return Err("full snapshot omitted nodes".into());
    }
    if !full && snapshot.runs.len() > snapshot.caps.max_runs {
        return Err("run count exceeds advertised cap".into());
    }
    let mut count = 0;
    for node in &snapshot.runs {
        validate_node(node, &snapshot.caps, 0, &mut count, full)?;
    }
    fn links(
        nodes: &[SubagentNode],
        companion: Option<&ObservationCompanion>,
    ) -> Result<(), String> {
        for node in nodes {
            if let Some(target) = &node.observation_target {
                let companion = companion.ok_or("observation link without companion")?;
                observation::identity(&target.identity, &companion.owner_session_uuid)?;
                observation::token(&target.epoch)?;
                if target.epoch != companion.epoch || node.kind == SubagentNodeKind::HostStep {
                    return Err("invalid observation link epoch or node kind".into());
                }
            }
            links(&node.children, companion)?;
        }
        Ok(())
    }
    links(&snapshot.runs, snapshot.observation_companion.as_ref())?;
    Ok(())
}
fn validate_node(
    node: &SubagentNode,
    caps: &SubagentCaps,
    depth: usize,
    count: &mut usize,
    full: bool,
) -> Result<(), String> {
    *count += 1;
    if depth
        > if full {
            48
        } else {
            caps.max_depth.min(MAX_DEPTH)
        }
        || *count > if full { 100000 } else { MAX_NODES }
        || (!full && node.children.len() > caps.max_children_per_node)
    {
        return Err("tree exceeds depth or node bound".into());
    }
    let max = caps.max_string_length.min(8192);
    bounded(&node.id, max)?;
    bounded(&node.label, max)?;
    if let Some(activity) = &node.activity {
        optional(&activity.state, max)?;
        optional(&activity.current_tool, max)?;
    }
    if (node.kind == SubagentNodeKind::HostStep) != node.host_step.is_some() {
        return Err("host-step metadata must belong to a host-step node".into());
    }
    if let Some(host) = &node.host_step {
        for text in [
            &host.provider,
            &host.role,
            &host.reason_code,
            &host.detail,
            &host.target,
            &host.report,
        ] {
            optional(text, max)?;
        }
    }
    for child in &node.children {
        validate_node(child, caps, depth + 1, count, full)?;
    }
    Ok(())
}
fn request_id_valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn validate_reply(reply: &SubagentInspectReply) -> Result<(), String> {
    if !request_id_valid(&reply.request_id) || reply.messages.len() > MAX_INSPECTION_MESSAGES {
        return Err("invalid request ID or message count".into());
    }
    optional(&reply.async_id, 256)?;
    optional(&reply.child_id, 256)?;
    optional(&reply.label, 160)?;
    optional(&reply.task, 2000)?;
    optional(&reply.final_output, 8000)?;
    if let Some(error) = &reply.error {
        bounded(&error.message, 1024)?;
    }
    for message in &reply.messages {
        observation::original_evidence(
            message.raw_message.as_ref(),
            message.tool_event.as_ref(),
            &message.role,
            message.tool_call_id.as_deref(),
            message.kind,
            message.phase,
        )?;
        observation::evidence_correspondence(
            message.raw_message.as_ref(),
            message.tool_event.as_ref(),
            message.content.as_ref(),
            message.name.as_deref(),
            message.is_error,
        )?;
        bounded(&message.role, 32)?;
        bounded(&message.text, 1000)?;
        optional(&message.name, 96)?;
    }
    Ok(())
}

/// Encode only identifiers the installed whitespace/flag parser can round-trip.
/// The registered slash command is intercepted by Pi before model/transcript work.
pub fn inspection_command(request: &SubagentInspectRequest) -> Result<Value, String> {
    fn identifier(id: &str) -> bool {
        !id.is_empty()
            && id.encode_utf16().count() <= 256
            && !id.starts_with("--")
            && !id
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || c == '\u{feff}')
    }
    if !request_id_valid(&request.request_id)
        || !identifier(&request.async_id)
        || request
            .child_id
            .as_deref()
            .is_some_and(|id| !identifier(id))
        || !(1..=MAX_INSPECTION_MESSAGES).contains(&request.lines)
    {
        return Err("inspection identifiers or line limit cannot round-trip".into());
    }
    let child = request
        .child_id
        .as_ref()
        .map(|id| format!(" {id}"))
        .unwrap_or_default();
    Ok(serde_json::json!({"type":"prompt", "message":format!(
        "/subagents-inspect-rpc {} {}{child} --lines {}", request.request_id, request.async_id, request.lines
    )}))
}

/// Allocate a process-independent 128-bit request identity through the OS RNG.
pub fn new_inspection_request(
    async_id: String,
    child_id: Option<String>,
    lines: usize,
) -> Result<SubagentInspectRequest, String> {
    let mut bytes = [0u8; 16];
    #[cfg(unix)]
    {
        // The buffer is writable for its declared length, below getentropy's 256-byte limit.
        if unsafe { libc::getentropy(bytes.as_mut_ptr().cast(), bytes.len()) } != 0 {
            return Err("could not allocate inspection identity".into());
        }
    }
    #[cfg(not(unix))]
    return Err("inspection identity allocation is unsupported on this platform".into());
    let request = SubagentInspectRequest {
        request_id: format!(
            "inspect_{}",
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        ),
        async_id,
        child_id,
        lines,
    };
    inspection_command(&request)?;
    Ok(request)
}

/// Installed get_commands replies contain {commands:[{name,source,...}]}.
/// Templates and skills with a matching name do not register an extension command.
pub fn has_inspection_command(data: &Value) -> Result<bool, String> {
    has_extension_command(data, "subagents-inspect-rpc")
}
pub(super) fn has_extension_command(data: &Value, expected: &str) -> Result<bool, String> {
    let commands = data
        .get("commands")
        .and_then(Value::as_array)
        .ok_or("malformed command inventory")?;
    if commands.len() > 4096 {
        return Err("command inventory exceeds bound".into());
    }
    let mut found = false;
    for command in commands {
        let name = command
            .get("name")
            .and_then(Value::as_str)
            .ok_or("command name is missing")?;
        let source = command
            .get("source")
            .and_then(Value::as_str)
            .ok_or("command source is missing")?;
        found |= name == expected && source == "extension";
    }
    Ok(found)
}

#[cfg(test)]
mod tests;

/// Select and validate original active ancestry before invoking the parent decoder.
pub(super) fn decode_child_history(
    history: Option<&mut ChildSessionHistory>,
) -> Result<Option<minipi_domain::session::history::HistoryBatch>, String> {
    select_child_history(history, true)
}

fn select_child_history(
    history: Option<&mut ChildSessionHistory>,
    wire_bounds: bool,
) -> Result<Option<minipi_domain::session::history::HistoryBatch>, String> {
    let Some(history) = history else {
        return Ok(None);
    };
    if history.version != 1 {
        return Err("unsupported child history version".into());
    }
    if wire_bounds
        && serde_json::to_vec(history)
            .map_err(|error| error.to_string())?
            .len()
            > MAX_INSPECTION_BYTES
    {
        return Err("child history exceeds byte bound".into());
    }
    if wire_bounds && history.entries.len() > MAX_INSPECTION_MESSAGES {
        return Err("child history exceeds entry bound".into());
    }
    optional(&history.session_id, 256)?;
    optional(&history.leaf_id, 256)?;
    optional(&history.task_entry_id, 256)?;
    optional(&history.error, 1024)?;
    if [
        history.truncated.oversized_records,
        history.truncated.malformed_records,
        history.truncated.partial_records,
    ]
    .into_iter()
    .any(|count| count > 9_007_199_254_740_991)
    {
        return Err("child history omission count exceeds producer range".into());
    }
    let mut by_id = std::collections::HashMap::new();
    for entry in &history.entries {
        let kind = entry
            .get("type")
            .and_then(Value::as_str)
            .filter(|kind| !kind.is_empty() && kind.len() <= 256)
            .ok_or("invalid child history entry type")?;
        if kind == "session" {
            continue;
        }
        let id = entry
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty() && id.len() <= 256)
            .ok_or("missing original child entry ID")?;
        match entry.get("parentId") {
            Some(Value::Null) => {}
            Some(Value::String(id)) if !id.is_empty() && id.len() <= 256 => {}
            _ => return Err("invalid child parent ID".into()),
        }
        if by_id.insert(id.to_owned(), entry.clone()).is_some() {
            return Err("duplicate child entry ID".into());
        }
    }
    let mut selected = Vec::new();
    let mut visited = std::collections::HashSet::new();
    let mut current = history.leaf_id.clone();
    if current.is_none() && !by_id.is_empty() && history.error.is_none() {
        history.error = Some("Active child history leaf is unknown".into());
    }
    while let Some(id) = current {
        if !visited.insert(id.clone()) {
            return Err("child ancestry cycle".into());
        }
        let Some(entry) = by_id.get(&id) else {
            if selected.is_empty() {
                history.error = Some("Active child history leaf is unknown or omitted".into());
            } else {
                history.truncated.earlier = true;
            }
            break;
        };
        current = entry
            .get("parentId")
            .and_then(Value::as_str)
            .map(str::to_owned);
        selected.push(entry.clone());
    }
    selected.reverse();
    history.entries = selected;
    Ok(Some(crate::pi::history::entry::decode_history_batch(
        serde_json::json!({"entries":history.entries,"leafId":history.leaf_id}),
    )))
}

/// Defend direct child replay against batches assembled outside widget decoding.
/// Parent history decoding intentionally retains its existing semantics.
pub fn validate_child_history_batch(
    batch: &minipi_domain::session::history::HistoryBatch,
) -> Result<minipi_domain::session::history::HistoryBatch, String> {
    let mut history = ChildSessionHistory {
        version: 1,
        session_id: None,
        leaf_id: batch.leaf_id.clone(),
        task_entry_id: None,
        entries: batch
            .entries
            .iter()
            .map(|entry| entry.meta.raw.clone())
            .collect(),
        truncated: minipi_domain::session::subagents::ChildHistoryTruncated {
            earlier: false,
            oversized_records: 0,
            malformed_records: 0,
            partial_records: 0,
        },
        error: None,
    };
    select_child_history(Some(&mut history), false)?.ok_or_else(|| "missing child history".into())
}
