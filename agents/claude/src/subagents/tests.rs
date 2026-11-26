use super::*;
use octarium_domain::session::subagents::{
    InspectionMessageKind, observation::ObservationInspectRequest,
};
use serde_json::json;

fn started(tool_use_id: &str, task_id: &str, depth: u64) -> Value {
    json!({
        "type": "system",
        "subtype": "task_started",
        "task_id": task_id,
        "run_id": "run-1",
        "tool_use_id": tool_use_id,
        "description": "probe",
        "subagent_type": "Explore",
        "is_backgrounded": false,
        "spawn_depth": depth,
        "task_type": "local_agent",
        "prompt": "List the files"
    })
}

fn tracker() -> Tracker {
    Tracker::new("session-1".into(), 3)
}

#[test]
fn task_frames_project_one_run_from_start_to_completion() {
    let mut tracker = tracker();
    assert!(tracker.on_frame(&started("call_1", "agent-1", 1)));
    assert!(tracker.on_frame(&json!({
        "type": "system",
        "subtype": "task_progress",
        "task_id": "agent-1",
        "tool_use_id": "call_1",
        "last_tool_name": "Bash",
        "usage": {"total_tokens": 48, "tool_uses": 1, "duration_ms": 3589}
    })));
    assert!(tracker.on_frame(&json!({
        "type": "system",
        "subtype": "task_updated",
        "task_id": "agent-1",
        "patch": {"status": "completed", "end_time": 1795696997563.0}
    })));
    assert!(tracker.on_frame(&json!({
        "type": "system",
        "subtype": "task_notification",
        "task_id": "agent-1",
        "status": "completed",
        "summary": "forty-two files"
    })));

    let snapshot = tracker.publish().expect("snapshot");
    assert_eq!(snapshot.owner_session_uuid, "session-1");
    assert_eq!(snapshot.epoch, "claude:session-1:3");
    assert_eq!(snapshot.roots.len(), 1);
    let node = &snapshot.roots[0];
    assert_eq!(node.label, "probe");
    assert_eq!(node.mode.as_deref(), Some("Explore"));
    assert_eq!(node.state, SubagentState::Complete);
    assert_eq!(node.context.as_deref(), Some("List the files"));
    assert_eq!(node.execution, Some(ObservationExecution::Foreground));
    assert_eq!(node.identity.run_id, "agent-1");
    assert_eq!(node.identity.provider_id, "claude");
    assert_eq!(node.identity.owner_session_uuid, "session-1");
    let activity = node.activity.as_ref().expect("activity");
    assert_eq!(activity.current_tool.as_deref(), Some("Bash"));
    assert_eq!(activity.tool_count, Some(1));
    assert!(node.ended_at.is_some());
    assert_eq!(
        node.controls.as_ref().map(|controls| controls.steer),
        Some(false)
    );
}

#[test]
fn content_frames_are_a_partial_fallback_when_task_frames_are_absent() {
    let mut tracker = tracker();
    assert!(tracker.on_frame(&json!({
        "type": "assistant",
        "parent_tool_use_id": "call_9",
        "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "t1", "name": "Bash", "input": {}}]}
    })));
    let snapshot = tracker.publish().expect("snapshot");
    let node = &snapshot.roots[0];
    assert_eq!(node.identity.run_id, "call_9");
    assert_eq!(node.state, SubagentState::Running);
    assert_eq!(node.label, "Subagent");
    assert!(!snapshot.coverage.complete);

    // The parent's tool result closes the run with its reported output.
    assert!(tracker.on_frame(&json!({
        "type": "user",
        "parent_tool_use_id": null,
        "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "call_9", "is_error": false, "content": "all done"}
        ]}
    })));
    let snapshot = tracker.publish().expect("snapshot");
    assert_eq!(snapshot.roots[0].state, SubagentState::Complete);
}

#[test]
fn a_failed_run_keeps_its_error_as_output() {
    let mut tracker = tracker();
    tracker.on_frame(&started("call_2", "agent-2", 1));
    tracker.on_frame(&json!({
        "type": "system",
        "subtype": "task_updated",
        "task_id": "agent-2",
        "patch": {"status": "failed", "error": "tool exploded"}
    }));
    let snapshot = tracker.publish().expect("snapshot");
    assert_eq!(snapshot.roots[0].state, SubagentState::Failed);
    assert!(snapshot.roots[0].ended_at.is_some());
}

#[test]
fn nested_runs_attach_to_their_parent_content_frame() {
    let mut tracker = tracker();
    tracker.on_frame(&started("call_parent", "agent-parent", 1));
    // A nested Agent tool call is observed inside the parent's sidechain.
    tracker.on_frame(&json!({
        "type": "assistant",
        "parent_tool_use_id": "call_parent",
        "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": "call_child", "name": "Agent", "input": {"description": "child", "subagent_type": "Plan"}}
        ]}
    }));
    tracker.on_frame(&started("call_child", "agent-child", 2));
    let snapshot = tracker.publish().expect("snapshot");
    assert_eq!(snapshot.roots.len(), 1);
    let parent = &snapshot.roots[0];
    assert_eq!(parent.identity.run_id, "agent-parent");
    assert_eq!(parent.children.len(), 1);
    assert_eq!(parent.children[0].identity.run_id, "agent-child");
    assert!(parent.children[0].parent.is_some());
}

#[test]
fn a_spawned_count_above_the_observed_runs_marks_the_snapshot_incomplete() {
    let mut tracker = tracker();
    tracker.on_frame(&started("call_1", "agent-1", 1));
    assert!(tracker.on_frame(&json!({
        "type": "result",
        "subagent_stats": {"spawned": 3}
    })));
    let snapshot = tracker.publish().expect("snapshot");
    assert_eq!(snapshot.omitted.roots, 2);
    assert!(!snapshot.coverage.complete);
}

fn child_fixture(root: &Path, agent: &str) -> SessionDir {
    let home = root.join("home");
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&workspace).expect("workspace");
    let dir = SessionDir::new(&home, &workspace, "session-1");
    std::fs::create_dir_all(dir.subagents()).expect("subagents");
    std::fs::write(
        dir.subagents().join(format!("agent-{agent}.meta.json")),
        json!({
            "agentType": "Explore",
            "isBuiltIn": true,
            "description": "probe",
            "toolUseId": "call_1",
            "spawnDepth": 1,
            "finished": true
        })
        .to_string(),
    )
    .expect("meta");
    let entries = [
        json!({"type":"user","uuid":"u1","parentUuid":null,"isSidechain":true,"message":{"role":"user","content":"List the files"}}),
        json!({"type":"assistant","uuid":"a1","parentUuid":"u1","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"working"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}),
        json!({"type":"user","uuid":"u2","parentUuid":"a1","isSidechain":true,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":false,"content":"a.rs"}]}}),
        json!({"type":"assistant","uuid":"a2","parentUuid":"u2","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"one file"}]}}),
    ];
    let mut text = String::new();
    for entry in entries {
        text.push_str(&entry.to_string());
        text.push('\n');
    }
    std::fs::write(dir.transcript(agent), text).expect("transcript");
    dir
}

fn request(run_id: &str, limit: usize) -> ObservationInspectRequest {
    ObservationInspectRequest {
        request_id: "request-1".into(),
        target: ObservationTarget {
            identity: identity("session-1", run_id),
            epoch: "claude:session-1:3".into(),
        },
        limit,
    }
}

#[test]
fn inspection_reads_the_exact_child_transcript() {
    let root = tempfile::tempdir().expect("root");
    let dir = child_fixture(root.path(), "agent-1");
    let inspection = inspect(
        &request("agent-1", 100),
        &dir,
        "session-1",
        "claude:session-1:3",
        7,
        None,
    );
    let reply = &inspection.reply;
    assert_eq!(reply.kind, OBSERVATION_INSPECTION_KIND);
    assert_eq!(reply.request_id, "request-1");
    assert_eq!(reply.revision, 7);
    assert_eq!(reply.target.identity.run_id, "agent-1");
    assert_eq!(reply.label.as_deref(), Some("probe"));
    assert_eq!(reply.status, Some(SubagentState::Complete));
    assert_eq!(reply.task.as_deref(), Some("List the files"));
    assert_eq!(reply.final_output.as_deref(), Some("one file"));
    assert_eq!(reply.fields.task, ObservationField::Available);
    assert_eq!(reply.fields.transcript, ObservationField::Available);
    assert_eq!(reply.fields.output, ObservationField::Available);
    assert!(reply.error.is_none());
    let kinds: Vec<_> = reply.messages.iter().map(|message| message.kind).collect();
    assert_eq!(
        kinds,
        vec![
            InspectionMessageKind::Text,
            InspectionMessageKind::Text,
            InspectionMessageKind::ToolCall,
            InspectionMessageKind::ToolResult,
            InspectionMessageKind::Text
        ]
    );
    let tool = reply
        .messages
        .iter()
        .find(|message| message.kind == InspectionMessageKind::ToolCall)
        .expect("tool call");
    assert_eq!(tool.name.as_deref(), Some("Bash"));
    let history = reply.history.as_ref().expect("child history");
    assert_eq!(history.leaf_id.as_deref(), Some("a2"));
    assert_eq!(history.execution_leaf_id.as_deref(), Some("a2"));
    assert_eq!(history.task_entry_id.as_deref(), Some("u1"));
    assert_eq!(history.entries.len(), 4);
    assert_eq!(
        history
            .locator
            .as_ref()
            .map(|locator| locator.path.clone())
            .expect("locator"),
        dir.transcript("agent-1")
    );
    assert!(inspection.history.is_some());
}

#[test]
fn an_unreadable_child_is_reported_not_fabricated() {
    let root = tempfile::tempdir().expect("root");
    let dir = child_fixture(root.path(), "agent-1");
    let inspection = inspect(
        &request("agent-missing", 10),
        &dir,
        "session-1",
        "claude:session-1:3",
        1,
        None,
    );
    assert_eq!(inspection.reply.fields.transcript, ObservationField::Absent);
    assert!(inspection.reply.history.is_none());
    assert_eq!(
        inspection.reply.error.as_ref().map(|error| error.code),
        Some(InspectionErrorCode::NotFound)
    );
}

#[test]
fn inspection_bounds_reported_messages_and_records_truthful_truncation() {
    let root = tempfile::tempdir().expect("root");
    let dir = child_fixture(root.path(), "agent-1");
    let inspection = inspect(
        &request("agent-1", 2),
        &dir,
        "session-1",
        "claude:session-1:3",
        1,
        None,
    );
    assert_eq!(inspection.reply.messages.len(), 2);
    assert!(inspection.reply.truncated.messages >= 3);
    // Raw entries remain complete for the viewer within its own bound.
    let history = inspection.reply.history.expect("child history");
    assert_eq!(history.entries.len(), 4);
}

#[test]
fn disk_metadata_creates_runs_after_a_restart() {
    let root = tempfile::tempdir().expect("root");
    let dir = child_fixture(root.path(), "agent-1");
    let mut tracker = tracker();
    assert!(tracker.adopt_disk(&dir));
    let snapshot = tracker.publish().expect("snapshot");
    assert_eq!(snapshot.roots.len(), 1);
    assert_eq!(snapshot.roots[0].identity.run_id, "agent-1");
    assert_eq!(snapshot.roots[0].state, SubagentState::Complete);
    // A complete live scan can claim completeness; a file-only snapshot cannot.
    assert!(snapshot.coverage.complete);
    let disk =
        disk_snapshot(&dir, "session-1", "claude:session-1:3", 1, false).expect("disk snapshot");
    assert!(!disk.coverage.complete);
}

#[test]
fn request_allocation_rejects_foreign_or_unbounded_targets() {
    let foreign = ObservationTarget {
        identity: ObservationIdentity {
            owner_session_uuid: "session-1".into(),
            provider_id: "pi".into(),
            run_id: "run".into(),
            node_id: "run".into(),
        },
        epoch: "epoch".into(),
    };
    assert!(new_inspection_request(foreign, 10).is_err());

    let target = ObservationTarget {
        identity: identity("session-1", "run"),
        epoch: "claude:session-1:1".into(),
    };
    assert!(new_inspection_request(target.clone(), 0).is_err());
    assert!(new_inspection_request(target.clone(), MAX_MESSAGES + 1).is_err());
    let first = new_inspection_request(target.clone(), 10).expect("request");
    let second = new_inspection_request(target, 10).expect("request");
    assert_ne!(first.request_id, second.request_id);
}

#[test]
fn a_tool_use_alias_and_a_task_id_name_the_same_run() {
    let mut tracker = tracker();
    tracker.on_frame(&json!({
        "type": "assistant",
        "parent_tool_use_id": null,
        "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": "call_1", "name": "Agent", "input": {"description": "d"}}
        ]}
    }));
    assert!(tracker.same_run("call_1", "call_1"));
    assert!(!tracker.same_run("call_1", "agent-1"));
    tracker.on_frame(&started("call_1", "agent-1", 1));
    assert!(tracker.same_run("call_1", "agent-1"));
    assert!(tracker.live("call_1"));
    assert!(tracker.live("agent-1"));
    tracker.on_frame(&json!({
        "type": "system",
        "subtype": "task_updated",
        "task_id": "agent-1",
        "patch": {"status": "completed"}
    }));
    assert!(!tracker.live("agent-1"));
}

#[test]
fn snapshots_never_claim_a_run_from_another_generation() {
    let mut tracker = tracker();
    tracker.on_frame(&started("call_1", "agent-1", 1));
    let snapshot = tracker.publish().expect("snapshot");
    assert!(snapshot.epoch.starts_with("claude:session-1:"));
    assert_eq!(snapshot.revision, 1);
    let bumped = tracker.publish().expect("snapshot");
    assert_eq!(bumped.revision, 2);
}
