use serde_json::Value;

mod wire;
pub use wire::{
    BackgroundTaskStatusWire, BackgroundTaskWire, SubagentLaunchStatusWire, SubagentLaunchWire,
    SubagentNotificationStatusWire, SubagentNotificationWire,
};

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
    details.as_object()?;
    let task: BackgroundTaskWire = serde_json::from_value(details.clone()).ok()?;
    let state = match task.status {
        BackgroundTaskStatusWire::Queued => DetachedActivityState::Queued,
        BackgroundTaskStatusWire::Running => DetachedActivityState::Running,
        BackgroundTaskStatusWire::Completed => DetachedActivityState::Succeeded,
        BackgroundTaskStatusWire::Failed => DetachedActivityState::Failed,
        BackgroundTaskStatusWire::Killed => DetachedActivityState::Cancelled,
        BackgroundTaskStatusWire::Interrupted => DetachedActivityState::Interrupted,
    };
    let label = task
        .name
        .or(task.description)
        .or(task.command)
        .unwrap_or_else(|| "Background task".into());

    Some(DetachedActivitySnapshot {
        kind: DetachedActivityKind::BackgroundTask,
        external_id: task.id,
        label,
        state,
        source_tool_call_id,
        output_path: task.output_path,
        error: task.error,
        details: details.clone(),
    })
}

fn parse_subagent_launch(
    details: &Value,
    source_tool_call_id: Option<String>,
) -> Option<DetachedActivitySnapshot> {
    details.as_object()?;
    let launch: SubagentLaunchWire = serde_json::from_value(details.clone()).ok()?;
    let label = launch
        .description
        .or(launch.display_name)
        .or(launch.subagent_type)
        .unwrap_or_else(|| "Subagent".into());

    Some(DetachedActivitySnapshot {
        kind: DetachedActivityKind::Subagent,
        external_id: launch.agent_id,
        label,
        state: DetachedActivityState::Running,
        source_tool_call_id,
        output_path: launch.output_file,
        error: launch.error,
        details: details.clone(),
    })
}

fn parse_subagent_notification(details: &Value) -> Option<DetachedActivitySnapshot> {
    details.as_object()?;
    let notification: SubagentNotificationWire = serde_json::from_value(details.clone()).ok()?;
    let state = match notification.status {
        SubagentNotificationStatusWire::Running => DetachedActivityState::Running,
        SubagentNotificationStatusWire::Queued => DetachedActivityState::Queued,
        SubagentNotificationStatusWire::Completed => DetachedActivityState::Succeeded,
        SubagentNotificationStatusWire::Failed => DetachedActivityState::Failed,
        SubagentNotificationStatusWire::Aborted => DetachedActivityState::Cancelled,
        SubagentNotificationStatusWire::Interrupted => DetachedActivityState::Interrupted,
    };

    Some(DetachedActivitySnapshot {
        kind: DetachedActivityKind::Subagent,
        external_id: notification.id,
        label: notification
            .description
            .unwrap_or_else(|| "Subagent".into()),
        state,
        source_tool_call_id: None,
        output_path: notification.output_file,
        error: notification.error,
        details: details.clone(),
    })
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

    #[test]
    fn wire_status_aliases_remain_source_specific() {
        for (status, state) in [
            ("queued", DetachedActivityState::Queued),
            ("running", DetachedActivityState::Running),
            ("completed", DetachedActivityState::Succeeded),
            ("failed", DetachedActivityState::Failed),
            ("killed", DetachedActivityState::Cancelled),
            ("stopped", DetachedActivityState::Cancelled),
            ("aborted", DetachedActivityState::Cancelled),
            ("interrupted", DetachedActivityState::Interrupted),
        ] {
            let details = json!({"id":"b", "status":status});
            assert_eq!(parse_background_task(&details, None).unwrap().state, state);
        }
        for (status, state) in [
            ("background", DetachedActivityState::Running),
            ("running", DetachedActivityState::Running),
            ("queued", DetachedActivityState::Queued),
            ("completed", DetachedActivityState::Succeeded),
            ("steered", DetachedActivityState::Succeeded),
            ("error", DetachedActivityState::Failed),
            ("failed", DetachedActivityState::Failed),
            ("aborted", DetachedActivityState::Cancelled),
            ("stopped", DetachedActivityState::Cancelled),
            ("interrupted", DetachedActivityState::Interrupted),
        ] {
            let details = json!({"id":"a", "status":status});
            assert_eq!(parse_subagent_notification(&details).unwrap().state, state);
        }
        for status in ["background", "steered", "error", "future"] {
            assert!(parse_background_task(&json!({"id":"b", "status":status}), None).is_none());
        }
        assert!(parse_subagent_notification(&json!({"id":"a", "status":"killed"})).is_none());
        for status in ["running", "queued", "completed", "future"] {
            assert!(
                parse_subagent_launch(&json!({"agentId":"a", "status":status}), None).is_none()
            );
        }
    }

    #[test]
    fn wire_malformed_fields_and_nonobjects_preserve_fallbacks() {
        for details in [
            json!(null),
            json!(true),
            json!(42),
            json!("running"),
            json!(["id", "running", null, null, null, null, null]),
            json!({"status":"running"}),
            json!({"id":3,"status":"running"}),
            json!({"id":null,"status":"running"}),
            json!({"id":"id"}),
            json!({"id":"id","status":true}),
            json!({"id":"id","status":0}),
            json!({"id":"id","status":{"running":null}}),
            json!({"id":"id","status":null}),
            json!({"id":"id","status":"future"}),
        ] {
            assert!(parse_background_task(&details, None).is_none(), "{details}");
            assert!(parse_subagent_notification(&details).is_none(), "{details}");
        }
        for id in [json!(null), json!(false), json!(3), json!([]), json!({})] {
            assert!(
                parse_subagent_launch(&json!({"agentId":id,"status":"background"}), None).is_none()
            );
        }
        for status in [json!(0), json!({"background":null})] {
            assert!(parse_subagent_launch(&json!({"agentId":"a","status":status}), None).is_none());
        }
        let details = json!({"id":"", "status":"running", "name":false,
            "description":null, "command":"cmd", "outputPath":17,
            "error":[], "future":{"nested":true}});
        let snapshot = parse_background_task(&details, None).unwrap();
        assert_eq!(snapshot.label, "cmd");
        assert_eq!(snapshot.external_id, "");
        assert_eq!(snapshot.output_path, None);
        assert_eq!(snapshot.error, None);
        assert_eq!(snapshot.details, details);
        let launch = json!({"agentId":"a", "status":"background", "description":false,
            "displayName":"display", "subagentType":"type", "outputFile":{}, "error":4});
        let snapshot = parse_subagent_launch(&launch, None).unwrap();
        assert_eq!(snapshot.label, "display");
        assert_eq!(snapshot.output_path, None);
        assert_eq!(snapshot.error, None);
        assert_eq!(snapshot.details, launch);
        assert_eq!(
            parse_background_task(
                &json!({"id":"b","status":"running","name":"","description":"desc"}),
                None
            )
            .unwrap()
            .label,
            ""
        );
        assert_eq!(
            parse_subagent_notification(&json!({"id":"a","status":"running","description":false}))
                .unwrap()
                .label,
            "Subagent"
        );
    }

    #[test]
    fn structured_shape_priority_and_group_filtering_are_preserved() {
        let launch = json!({"status":"background","agentId":"a","task":null,
            "tasks":[{"id":"b","status":"running"}]});
        assert!(adapt_tool_result(&json!({"details":launch}), None).is_none());
        for tasks in [
            json!([]),
            json!([null, {"id":"b","status":"future"}]),
            json!(false),
        ] {
            assert!(
                adapt_tool_result(
                    &json!({"details":{"tasks":tasks,"status":"background","agentId":"a"}}),
                    None
                )
                .is_none()
            );
        }
        let projection = adapt_tool_result(
            &json!({"details":{"tasks":[null,
            {"id":4,"status":"running"}, {"id":"b","status":"running"}],
            "status":"background","agentId":"a"}}),
            Some("call"),
        )
        .unwrap();
        assert_eq!(projection.snapshots.len(), 1);
        assert!(!projection.replaces_tool_activity);
        assert_eq!(projection.snapshots[0].source_tool_call_id, None);
        let grouped = json!({"id":"a","status":"completed","others":[null,
            {"id":"bad","status":"future"}, {"id":7,"status":"error"},
            {"id":"b","status":"steered"}]});
        let snapshots =
            adapt_custom_message(Some("subagent-notification"), Some(&grouped)).unwrap();
        assert_eq!(snapshots.len(), 2);
        assert_eq!(snapshots[0].details, grouped);
        assert_eq!(snapshots[1].state, DetachedActivityState::Succeeded);
        assert!(
            adapt_custom_message(
                Some("subagent-notification"),
                Some(
                    &json!({"id":"a","status":"future","others":[{"id":"b","status":"completed"}]})
                )
            )
            .is_none()
        );
    }
}
