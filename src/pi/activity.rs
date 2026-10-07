use serde_json::Value;

pub use crate::domain::session::activity::{
    DetachedActivityKind, DetachedActivitySnapshot, DetachedActivityState, ToolActivityProjection,
};
pub fn adapt_tool_result(
    payload: &Value,
    source_tool_call_id: Option<&str>,
) -> Option<ToolActivityProjection> {
    let details = payload.get("details")?;

    if let Some(task) = details.get("task") {
        return Some(ToolActivityProjection {
            snapshots: vec![parse_background_task(
                task,
                source_tool_call_id.map(str::to_owned),
            )?],
            replaces_tool_activity: true,
        });
    }

    if let Some(tasks) = details.get("tasks") {
        let tasks = tasks.as_array()?;
        if tasks.is_empty() {
            return None;
        }
        let snapshots = tasks
            .iter()
            .filter_map(|task| parse_background_task(task, None))
            .collect::<Vec<_>>();
        if snapshots.is_empty() {
            return None;
        }
        return Some(ToolActivityProjection {
            snapshots,
            replaces_tool_activity: false,
        });
    }

    parse_subagent_launch(details, source_tool_call_id.map(str::to_owned)).map(|snapshot| {
        ToolActivityProjection {
            snapshots: vec![snapshot],
            replaces_tool_activity: true,
        }
    })
}

pub fn adapt_custom_message(
    custom_type: Option<&str>,
    details: Option<&Value>,
) -> Option<Vec<DetachedActivitySnapshot>> {
    let details = details?;
    match custom_type? {
        "background-task-notification" => Some(vec![parse_background_task(details, None)?]),
        "subagent-notification" => {
            let mut snapshots = vec![parse_subagent_notification(details)?];
            if let Some(others) = details.get("others").and_then(Value::as_array) {
                snapshots.extend(others.iter().filter_map(parse_subagent_notification));
            }
            Some(snapshots)
        }
        _ => None,
    }
}

fn parse_background_task(
    details: &Value,
    source_tool_call_id: Option<String>,
) -> Option<DetachedActivitySnapshot> {
    let external_id = string_field(details, "id")?;
    let state = match details.get("status")?.as_str()? {
        "queued" => DetachedActivityState::Queued,
        "running" => DetachedActivityState::Running,
        "completed" => DetachedActivityState::Succeeded,
        "failed" => DetachedActivityState::Failed,
        "killed" | "stopped" | "aborted" => DetachedActivityState::Cancelled,
        "interrupted" => DetachedActivityState::Interrupted,
        _ => return None,
    };
    let label = string_field(details, "name")
        .or_else(|| string_field(details, "description"))
        .or_else(|| string_field(details, "command"))
        .unwrap_or_else(|| "Background task".into());

    Some(DetachedActivitySnapshot {
        kind: DetachedActivityKind::BackgroundTask,
        external_id,
        label,
        state,
        source_tool_call_id,
        output_path: string_field(details, "outputPath"),
        error: string_field(details, "error"),
        details: details.clone(),
    })
}

fn parse_subagent_launch(
    details: &Value,
    source_tool_call_id: Option<String>,
) -> Option<DetachedActivitySnapshot> {
    if details.get("status")?.as_str()? != "background" {
        return None;
    }
    let external_id = string_field(details, "agentId")?;
    let label = string_field(details, "description")
        .or_else(|| string_field(details, "displayName"))
        .or_else(|| string_field(details, "subagentType"))
        .unwrap_or_else(|| "Subagent".into());

    Some(DetachedActivitySnapshot {
        kind: DetachedActivityKind::Subagent,
        external_id,
        label,
        state: DetachedActivityState::Running,
        source_tool_call_id,
        output_path: string_field(details, "outputFile"),
        error: string_field(details, "error"),
        details: details.clone(),
    })
}

fn parse_subagent_notification(details: &Value) -> Option<DetachedActivitySnapshot> {
    let external_id = string_field(details, "id")?;
    let state = match details.get("status")?.as_str()? {
        "background" | "running" => DetachedActivityState::Running,
        "queued" => DetachedActivityState::Queued,
        "completed" | "steered" => DetachedActivityState::Succeeded,
        "error" | "failed" => DetachedActivityState::Failed,
        "aborted" | "stopped" => DetachedActivityState::Cancelled,
        "interrupted" => DetachedActivityState::Interrupted,
        _ => return None,
    };

    Some(DetachedActivitySnapshot {
        kind: DetachedActivityKind::Subagent,
        external_id,
        label: string_field(details, "description").unwrap_or_else(|| "Subagent".into()),
        state,
        source_tool_call_id: None,
        output_path: string_field(details, "outputFile"),
        error: string_field(details, "error"),
        details: details.clone(),
    })
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn background_launch_status_and_notification_share_a_stable_key() {
        let launch = adapt_tool_result(
            &json!({"details":{"task":{"id":"b123","name":"build","command":"cargo build","status":"running","outputPath":"/tmp/b123.log"}}}),
            Some("call-launch"),
        )
        .unwrap();
        let status = adapt_tool_result(
            &json!({"details":{"tasks":[{"id":"b123","name":"build","command":"cargo build","status":"running","outputPath":"/tmp/b123.log"}]}}),
            Some("call-status"),
        )
        .unwrap();
        let notification = adapt_custom_message(
            Some("background-task-notification"),
            Some(&json!({"id":"b123","name":"build","command":"cargo build","status":"completed","outputPath":"/tmp/b123.log"})),
        )
        .unwrap();

        assert!(launch.replaces_tool_activity);
        assert!(!status.replaces_tool_activity);
        assert_eq!(launch.snapshots[0].key(), "background-task:b123");
        assert_eq!(status.snapshots[0].key(), launch.snapshots[0].key());
        assert_eq!(notification[0].key(), launch.snapshots[0].key());
        assert_eq!(notification[0].state, DetachedActivityState::Succeeded);
        assert_eq!(
            launch.snapshots[0].source_tool_call_id.as_deref(),
            Some("call-launch")
        );
        assert_eq!(status.snapshots[0].source_tool_call_id, None);
    }

    #[test]
    fn detached_subagent_launch_and_group_notification_decode_every_agent() {
        let launch = adapt_tool_result(
            &json!({"details":{"status":"background","agentId":"agent-1","description":"Review code","displayName":"reviewer","modelName":"sonnet"}}),
            Some("call-agent"),
        )
        .unwrap();
        let grouped = adapt_custom_message(
            Some("subagent-notification"),
            Some(&json!({
                "id":"agent-1","description":"Review code","status":"completed","toolUses":2,"durationMs":10,"resultPreview":"done",
                "others":[
                    {"id":"agent-2","description":"Run tests","status":"error","toolUses":1,"durationMs":20,"error":"failed","resultPreview":"failed"},
                    {"id":"agent-3","description":"Inspect logs","status":"stopped","toolUses":0,"durationMs":5,"resultPreview":"stopped"}
                ]
            })),
        )
        .unwrap();

        assert!(launch.replaces_tool_activity);
        assert_eq!(launch.snapshots[0].key(), "subagent:agent-1");
        assert_eq!(grouped.len(), 3);
        assert_eq!(grouped[0].state, DetachedActivityState::Succeeded);
        assert_eq!(grouped[1].state, DetachedActivityState::Failed);
        assert_eq!(grouped[2].state, DetachedActivityState::Cancelled);
    }

    #[test]
    fn malformed_or_unknown_payloads_are_rejected() {
        assert!(
            adapt_tool_result(&json!({"details":{"task":{"status":"running"}}}), None).is_none()
        );
        assert!(
            adapt_custom_message(
                Some("subagent-notification"),
                Some(&json!({"id":"agent-1","status":"future"}))
            )
            .is_none()
        );
        assert!(adapt_custom_message(Some("other-extension"), Some(&json!({"id":"x"}))).is_none());
    }
}
