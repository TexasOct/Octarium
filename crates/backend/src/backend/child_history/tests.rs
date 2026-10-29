use std::io::Write;

use serde_json::json;

use super::*;

fn record(index: usize) -> serde_json::Value {
    json!({"type":"message","id":format!("m{index}"),"parentId": index.checked_sub(1).map(|n|format!("m{n}")),"message":{"role":"user","content":[{"type":"text","text":"x".repeat(2048)}]}})
}
#[test]
fn complete_child_history_exceeds_wire_tail_and_tracks_append_with_original_ids() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("exact.jsonl");
    let mut file = std::fs::File::create(&path).unwrap();
    writeln!(
        file,
        "{}",
        json!({"type":"session","version":3,"id":"child","cwd":dir.path()})
    )
    .unwrap();
    for n in 0..300 {
        writeln!(file, "{}", record(n)).unwrap();
    }
    assert!(file.metadata().unwrap().len() > 256 * 1024);
    let workspace = minipi_domain::workspace::WorkspaceId::new();
    let first = read_child(
        &crate::pi::agent::catalog::PiCatalog::default(),
        dir.path(),
        &workspace,
        &path,
        &SessionId("child".into()),
    )
    .unwrap();
    assert_eq!(first.entries.len(), 300);
    assert_eq!(first.entries[0].meta.id.as_deref(), Some("m0"));
    writeln!(file, "{}", record(300)).unwrap();
    let next = read_child(
        &crate::pi::agent::catalog::PiCatalog::default(),
        dir.path(),
        &workspace,
        &path,
        &SessionId("child".into()),
    )
    .unwrap();
    assert_eq!(next.entries.len(), 301);
    assert_eq!(next.leaf_id.as_deref(), Some("m300"));
    assert_eq!(&next.entries[..300], first.entries.as_slice());
    assert!(
        read_child(
            &crate::pi::agent::catalog::PiCatalog::default(),
            dir.path(),
            &workspace,
            &path,
            &SessionId("foreign".into())
        )
        .is_err()
    );
    // Partial append fails closed; callers keep the last successful batch.
    write!(file, "{{").unwrap();
    assert!(
        read_child(
            &crate::pi::agent::catalog::PiCatalog::default(),
            dir.path(),
            &workspace,
            &path,
            &SessionId("child".into())
        )
        .is_err()
    );
    assert_eq!(next.entries.len(), 301);
}
#[test]
fn child_history_refuses_outside_and_symlink_sources() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let path = outside.path().join("child.jsonl");
    std::fs::write(&path, "{}").unwrap();
    let workspace = minipi_domain::workspace::WorkspaceId::new();
    assert!(
        read_child(
            &crate::pi::agent::catalog::PiCatalog::default(),
            root.path(),
            &workspace,
            &path,
            &SessionId("child".into())
        )
        .is_err()
    );
    #[cfg(unix)]
    {
        let link = root.path().join("link.jsonl");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(
            read_child(
                &crate::pi::agent::catalog::PiCatalog::default(),
                root.path(),
                &workspace,
                &link,
                &SessionId("child".into())
            )
            .is_err()
        );
    }
}

fn pending(path: PathBuf) -> Pending {
    use minipi_api::identity::{BackendId, ServiceId, SessionKey, WorkspaceKey};
    let backend = BackendId::parse("child-history-test").unwrap();
    let owner = SessionId("owner".into());
    Pending {
        owner: owner.clone(),
        serial: 1,
        source: json!({"history":{"sessionFile":path,"error":"producer evidence"}}).to_string(),
        lease: RuntimeLease {
            service: ServiceId {
                backend: backend.clone(),
                epoch: 1,
            },
            session: SessionKey {
                workspace: WorkspaceKey {
                    backend,
                    workspace: minipi_domain::workspace::WorkspaceId::new(),
                },
                session: owner,
            },
            generation: 1,
        },
        request: SubagentInspectionRequest::Legacy(
            crate::pi::protocol::subagents::new_inspection_request("run".into(), None, 100)
                .unwrap(),
        ),
        session: SessionId("child".into()),
        watch: HistoryWatch::new(&path),
        path,
        batch: None,
        read_error: None,
        producer_error: Some("producer evidence".into()),
    }
}

#[test]
fn corrupt_native_records_partial_tail_foreign_replacement_and_repair_keep_last_good() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("exact.jsonl");
    let header = format!(
        "{}\n",
        json!({"type":"session","version":3,"id":"child","cwd":dir.path()})
    );
    let content = format!("{header}{}\n", record(0));
    std::fs::write(&path, &content).unwrap();
    let mut p = pending(path.clone());
    let original_source = p.source.clone();
    let mut history = None;
    let mut evidence = Some(serde_json::from_value::<ChildSessionHistory>(json!({
        "version":1,"sessionId":"child","leafId":null,"entries":[],
        "truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}
    })).unwrap());
    p.complete(read_child(
        &crate::pi::agent::catalog::PiCatalog::default(),
        dir.path(),
        &p.lease.session.workspace.workspace,
        &path,
        &p.session,
    ));
    assert!(p.project(&mut history, &mut evidence));
    let good = history.clone();
    assert_eq!(good.as_ref().unwrap().entries.len(), 1);
    assert_eq!(
        evidence.as_ref().unwrap().error.as_deref(),
        Some("producer evidence")
    );
    for bad in [
        format!("{content}{{"),
        "{\"type\":\"session\",\"version\":3,\"id\":\"foreign\",\"cwd\":\"/\"}\n".to_owned(),
        format!(
            "{header}{}\n",
            json!({"type":"message","id":"bad","parentId":123,"message":{"role":"user","content":"must not replace last good"}})
        ),
        format!(
            "{header}{}\n",
            json!({"type":"message","id":"bad","message":{"role":"user","content":"missing parent"}})
        ),
        format!(
            "{header}{}\n",
            json!({"type":"message","id":"x".repeat(257),"parentId":null,"message":{"role":"user","content":"oversized ID"}})
        ),
        format!(
            "{header}{}\n",
            json!({"type":"message","id":"bad","parentId":"x".repeat(257),"message":{"role":"user","content":"oversized parent"}})
        ),
        format!(
            "{header}{}\n",
            json!({"type":"","id":"bad","parentId":null,"message":{"role":"user","content":"empty type"}})
        ),
    ] {
        std::fs::write(&path, bad).unwrap();
        p.complete(read_child(
            &crate::pi::agent::catalog::PiCatalog::default(),
            dir.path(),
            &p.lease.session.workspace.workspace,
            &path,
            &p.session,
        ));
        p.project(&mut history, &mut evidence);
        assert_eq!(history, good);
        let error = evidence.as_ref().unwrap().error.as_ref().unwrap();
        assert!(error.contains("producer evidence"));
        assert!(error.contains("Child history read failed"));
    }
    std::fs::remove_file(&path).unwrap();
    p.complete(read_child(
        &crate::pi::agent::catalog::PiCatalog::default(),
        dir.path(),
        &p.lease.session.workspace.workspace,
        &path,
        &p.session,
    ));
    p.project(&mut history, &mut evidence);
    assert_eq!(history, good);
    std::fs::write(&path, format!("{content}{}\n", record(1))).unwrap();
    p.complete(read_child(
        &crate::pi::agent::catalog::PiCatalog::default(),
        dir.path(),
        &p.lease.session.workspace.workspace,
        &path,
        &p.session,
    ));
    assert!(p.project(&mut history, &mut evidence));
    assert_eq!(history.as_ref().unwrap().entries.len(), 2);
    assert_eq!(
        evidence.as_ref().unwrap().error.as_deref(),
        Some("producer evidence")
    );
    assert_eq!(p.source, original_source);
    assert!(
        !p.project(&mut history, &mut evidence),
        "unchanged batches/errors must not republish"
    );
}

#[test]
fn watcher_registration_failure_is_projected_and_manual_refresh_retries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("not-created/child.jsonl");
    let p = pending(path.clone());
    let mut history = None;
    let mut evidence = Some(serde_json::from_value::<ChildSessionHistory>(json!({
        "version":1,"sessionId":"child","leafId":null,"entries":[],
        "truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}
    })).unwrap());
    assert!(p.project(&mut history, &mut evidence));
    assert!(
        evidence
            .as_ref()
            .unwrap()
            .error
            .as_ref()
            .unwrap()
            .contains("monitoring unavailable")
    );
    std::fs::create_dir(path.parent().unwrap()).unwrap();
    let mut refreshed = pending(path);
    assert!(refreshed.watch.failure().is_none());
    assert!(
        refreshed.watch.begin_read(),
        "explicit refresh always reconciles after new registration"
    );
    assert!(refreshed.project(&mut history, &mut evidence));
    assert_eq!(
        evidence.as_ref().unwrap().error.as_deref(),
        Some("producer evidence")
    );
}

fn retained_batch(id: &str, text_len: usize) -> RetainedBatch {
    let fixture = pending(PathBuf::from(format!("/synthetic/{id}.jsonl")));
    let batch = crate::pi::history::entry::decode_history_batch(json!({
        "leafId": id,
        "entries": [{
            "type": "message",
            "id": id,
            "parentId": null,
            "message": {"role": "assistant", "content": "x".repeat(text_len)}
        }]
    }));
    let bytes = retained_bytes(&batch);
    RetainedBatch {
        lease: fixture.lease,
        target: fixture.request.target(),
        path: fixture.path,
        session: fixture.session,
        batch,
        bytes,
    }
}

#[test]
fn retained_bytes_track_payload_size_without_allocating_through_debug() {
    let small = retained_batch("small", 16);
    let large = retained_batch("large", 8_192);
    assert!(large.bytes > small.bytes + 8_000);
    let empty = crate::pi::history::entry::decode_history_batch(json!({"entries": []}));
    assert!(retained_bytes(&empty) < small.bytes);
}

#[test]
fn retained_batches_evict_oldest_to_stay_within_the_byte_budget() {
    let mut retained = std::collections::VecDeque::new();
    for index in 0..6 {
        retain_child_batch(
            &mut retained,
            retained_batch(&format!("b{index}"), 2_000),
            // Roughly two captures fit; the exact estimate is content dependent.
            12_000,
        );
    }
    let total: usize = retained.iter().map(|r| r.bytes).sum();
    assert!(total <= 12_000, "retained bytes {total} exceed the budget");
    assert!(retained.len() < 6, "older captures are evicted by bytes");
    assert_ne!(
        retained.front().unwrap().batch.leaf_id.as_deref(),
        Some("b0"),
        "eviction is oldest-first"
    );
    assert_eq!(
        retained.back().unwrap().batch.leaf_id.as_deref(),
        Some("b5"),
        "the capture just retained survives eviction"
    );
}

#[test]
fn a_single_capture_over_the_byte_budget_is_still_retained() {
    let mut retained = std::collections::VecDeque::new();
    let batch = retained_batch("only", 8_192);
    let bytes = batch.bytes;
    retain_child_batch(&mut retained, batch, 1_024);
    assert_eq!(retained.len(), 1, "the newest capture is never dropped");
    assert!(bytes > 1_024);
    assert_eq!(
        retained.front().unwrap().batch.leaf_id.as_deref(),
        Some("only")
    );
}

#[test]
fn retained_batches_still_apply_the_per_session_count_limit() {
    let mut retained = std::collections::VecDeque::new();
    for index in 0..12 {
        // Same lease/session, distinct retrieval path: identity keys differ, so
        // only the per-session count limit can evict here.
        retain_child_batch(
            &mut retained,
            retained_batch(&format!("n{index}"), 64),
            usize::MAX,
        );
    }
    assert_eq!(retained.len(), 8);
}
