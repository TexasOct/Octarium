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
        if source.len() > MAX_INSPECTION_BYTES {
            return Err("payload exceeds 64KB".into());
        }
        if key == STATUS_WIDGET_KEY {
            let snapshot: SubagentSnapshot = parse(source, STATUS_KIND)?;
            validate_snapshot(&snapshot)?;
            Ok(SubagentEvent::Snapshot(Some(Box::new(snapshot))))
        } else {
            let reply: SubagentInspectReply = parse(source, INSPECT_KIND)?;
            validate_reply(&reply)?;
            Ok(SubagentEvent::Inspection(Some(Box::new(
                SubagentInspection {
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
fn validate_snapshot(snapshot: &SubagentSnapshot) -> Result<(), String> {
    if snapshot.runs.len() > snapshot.caps.max_runs {
        return Err("run count exceeds advertised cap".into());
    }
    let mut count = 0;
    for node in &snapshot.runs {
        validate_node(node, &snapshot.caps, 0, &mut count)?;
    }
    Ok(())
}
fn validate_node(
    node: &SubagentNode,
    caps: &SubagentCaps,
    depth: usize,
    count: &mut usize,
) -> Result<(), String> {
    *count += 1;
    if depth > caps.max_depth
        || depth > MAX_DEPTH
        || *count > MAX_NODES
        || node.children.len() > caps.max_children_per_node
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
        validate_node(child, caps, depth + 1, count)?;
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
