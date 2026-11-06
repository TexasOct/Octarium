use octarium_domain::session::subagents::observation::{
    ObservationEvent, ObservationFreshness, RetainedObservation,
};
use serde_json::json;

use super::{MAX_BYTES, read};
use crate::domain::SessionId;

fn fixture() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    std::path::PathBuf,
    serde_json::Value,
) {
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().canonicalize().unwrap().join("parent.jsonl");
    std::fs::write(
        &parent,
        "{\"type\":\"session\",\"version\":3,\"id\":\"owner\",\"cwd\":\"/workspace\"}\n",
    )
    .unwrap();
    let identity = json!({"ownerSessionUuid":"owner","providerId":"pi-subagents","runId":"run","nodeId":"child:0"});
    let index = json!({"version":1,"ownerSessionUuid":"owner","parentSessionFile":parent,"epoch":"producer-epoch","revision":42,
        "roots":[{"identity":identity,"kind":"agent","label":"worker","state":"running","children":[]}],
        "artifacts":[{"key":"[\"owner\",\"pi-subagents\",\"run\",\"child:0\"]","value":{"task":"  authored task 😀\n","taskTruncated":true,"finalOutput":" tail output\n","outputTruncated":true,"outputFile":"/never/read/this","transcriptPath":"/also/not/read"}}],
        "omittedHistory":3,"omittedDetails":0});
    let file = parent
        .parent()
        .unwrap()
        .join("subagent-artifacts/observer/owner/index-v1.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, index.to_string()).unwrap();
    (dir, parent, file, index)
}

#[test]
fn saved_observation_restores_exact_inline_content_without_opening_references_or_writing() {
    let (_dir, parent, file, _) = fixture();
    let before = std::fs::read(&file).unwrap();
    let saved =
        crate::pi::history::saved::read_saved_history(&parent, &SessionId::new("owner")).unwrap();
    let history = saved.observation;
    assert!(!history.connected);
    assert!(history.history_error.is_none());
    let snapshot = history.snapshot.as_ref().unwrap();
    assert_eq!(snapshot.active_executions, 0);
    assert_eq!(snapshot.omitted.history, 3);
    assert_eq!(snapshot.epoch, "history:producer-epoch");
    assert_eq!(
        snapshot.roots[0].freshness,
        Some(ObservationFreshness::LastKnown)
    );
    assert_eq!(
        history.saved_details[0].task.as_deref(),
        Some("  authored task 😀\n")
    );
    assert_eq!(
        history.saved_details[0].final_output.as_deref(),
        Some(" tail output\n")
    );
    assert!(history.saved_details[0].task_truncated && history.saved_details[0].output_truncated);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(
        std::fs::read_dir(file.parent().unwrap()).unwrap().count(),
        1
    );
}

#[test]
fn invalid_or_missing_observer_index_does_not_fail_valid_saved_conversation() {
    let (_dir, parent, file, mut index) = fixture();
    index["ownerSessionUuid"] = json!("foreign");
    std::fs::write(&file, index.to_string()).unwrap();
    let saved =
        crate::pi::history::saved::read_saved_history(&parent, &SessionId::new("owner")).unwrap();
    assert!(saved.observation.snapshot.is_none() && saved.observation.history_error.is_some());
    std::fs::remove_file(file).unwrap();
    let missing = read(&parent, &SessionId::new("owner"));
    assert!(missing.snapshot.is_none() && missing.history_error.is_none());
}

#[test]
fn malformed_detail_owner_parent_and_size_are_rejected_without_repair() {
    for case in 0..4 {
        let (_dir, parent, file, mut index) = fixture();
        match case {
            0 => index["parentSessionFile"] = json!("/foreign/session.jsonl"),
            1 => {
                index["artifacts"][0]["key"] =
                    json!("[\"owner\",\"pi-subagents\",\"foreign-run\",\"root\"]")
            }
            2 => index["artifacts"][0]["value"]["task"] = json!("x".repeat(2001)),
            _ => index["future"] = json!("x".repeat(MAX_BYTES as usize)),
        }
        std::fs::write(&file, index.to_string()).unwrap();
        let before = std::fs::read(&file).unwrap();
        let result = read(&parent, &SessionId::new("owner"));
        assert!(
            result.snapshot.is_none() && result.history_error.is_some(),
            "case {case}"
        );
        assert_eq!(std::fs::read(&file).unwrap(), before);
    }
}

#[cfg(unix)]
#[test]
fn symlink_index_is_rejected() {
    let (_dir, parent, file, index) = fixture();
    let elsewhere = parent.with_extension("observer.json");
    std::fs::write(&elsewhere, index.to_string()).unwrap();
    std::fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
    let result = read(&parent, &SessionId::new("owner"));
    assert!(result.snapshot.is_none() && result.history_error.is_some());
}

#[test]
fn late_history_cannot_replace_a_connected_feed() {
    let (_dir, parent, _, _) = fixture();
    let history = read(&parent, &SessionId::new("owner"));
    let mut snapshot = history.snapshot.clone().unwrap();
    snapshot.epoch = "live-epoch".into();
    let mut state = RetainedObservation::default();
    state.apply(ObservationEvent::Snapshot(Some(Box::new(snapshot))));
    state.restore(history);
    assert!(state.connected);
    assert_eq!(state.snapshot.as_ref().unwrap().epoch, "live-epoch");
    assert!(state.saved_details.is_empty());
}
