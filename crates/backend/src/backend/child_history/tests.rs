use super::*;
use serde_json::json;
use std::io::Write;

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
