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
    let first = read_child(dir.path(), &workspace, &path, &SessionId("child".into())).unwrap();
    assert_eq!(first.entries.len(), 300);
    assert_eq!(first.entries[0].meta.id.as_deref(), Some("m0"));
    writeln!(file, "{}", record(300)).unwrap();
    let next = read_child(dir.path(), &workspace, &path, &SessionId("child".into())).unwrap();
    assert_eq!(next.entries.len(), 301);
    assert_eq!(next.leaf_id.as_deref(), Some("m300"));
    assert_eq!(&next.entries[..300], first.entries.as_slice());
    assert!(read_child(dir.path(), &workspace, &path, &SessionId("foreign".into())).is_err());
    // Partial append fails closed; callers keep the last successful batch.
    write!(file, "{{").unwrap();
    assert!(read_child(dir.path(), &workspace, &path, &SessionId("child".into())).is_err());
    assert_eq!(next.entries.len(), 301);
}
#[test]
fn child_history_refuses_outside_and_symlink_sources() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let path = outside.path().join("child.jsonl");
    std::fs::write(&path, "{}").unwrap();
    let workspace = minipi_domain::workspace::WorkspaceId::new();
    assert!(read_child(root.path(), &workspace, &path, &SessionId("child".into())).is_err());
    #[cfg(unix)]
    {
        let link = root.path().join("link.jsonl");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(read_child(root.path(), &workspace, &link, &SessionId("child".into())).is_err());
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
fn partial_tail_foreign_replacement_and_repair_project_errors_without_losing_last_good() {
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
    ] {
        std::fs::write(&path, bad).unwrap();
        p.complete(read_child(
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
        dir.path(),
        &p.lease.session.workspace.workspace,
        &path,
        &p.session,
    ));
    p.project(&mut history, &mut evidence);
    assert_eq!(history, good);
    std::fs::write(&path, format!("{content}{}\n", record(1))).unwrap();
    p.complete(read_child(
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
