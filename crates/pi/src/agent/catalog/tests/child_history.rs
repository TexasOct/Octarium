use serde_json::{Value, json};

use super::*;

fn child_bytes(workspace: &Path, records: &[Value]) -> Vec<u8> {
    std::iter::once(json!({"type":"session","version":3,"id":"child","cwd":workspace}))
        .chain(records.iter().cloned())
        .map(|record| format!("{record}\n"))
        .collect::<String>()
        .into_bytes()
}

#[test]
fn captured_child_native_records_are_validated_before_lossy_hydration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("child.jsonl");
    let native = NativeSessionRef::file(&path);
    let id = SessionId::new("child");
    let catalog = PiCatalog::default();
    let root = json!({"type":"message","id":"root","parentId":null,"message":{"role":"user","content":"last good"}});
    let candidate = json!({"type":"message","id":"candidate","parentId":"root","message":{"role":"user","content":"corrupt capture"}});
    let mut cases = Vec::new();
    for value in [
        json!(123),
        json!(true),
        json!([]),
        json!({}),
        json!(""),
        json!("x".repeat(257)),
        json!("é".repeat(129)),
    ] {
        let mut entry = candidate.clone();
        entry["parentId"] = value;
        cases.push((entry, "invalid child parent ID"));
    }
    let mut missing_parent = candidate.clone();
    missing_parent.as_object_mut().unwrap().remove("parentId");
    cases.push((missing_parent, "invalid child parent ID"));
    for value in [
        json!(null),
        json!(123),
        json!(""),
        json!("x".repeat(257)),
        json!("é".repeat(129)),
    ] {
        let mut entry = candidate.clone();
        entry["id"] = value;
        cases.push((entry, "missing original child entry ID"));
    }
    let mut missing_id = candidate.clone();
    missing_id.as_object_mut().unwrap().remove("id");
    cases.push((missing_id, "missing original child entry ID"));
    for value in [
        json!(null),
        json!(123),
        json!(""),
        json!("x".repeat(257)),
        json!("é".repeat(129)),
    ] {
        let mut entry = candidate.clone();
        entry["type"] = value;
        cases.push((entry, "invalid child history entry type"));
    }
    let mut missing_type = candidate.clone();
    missing_type.as_object_mut().unwrap().remove("type");
    cases.push((missing_type, "invalid child history entry type"));
    cases.push((
        json!(["message", "candidate", "root"]),
        "invalid child history entry type",
    ));
    let mut duplicate = candidate.clone();
    duplicate["id"] = json!("root");
    cases.push((duplicate, "duplicate child entry ID"));
    // A later valid leaf cannot hide corrupt records on an abandoned branch.
    let tail = json!({"type":"message","id":"tail","parentId":"root","message":{"role":"user","content":"active branch"}});
    for (entry, expected) in cases {
        for active in [true, false] {
            let mut records = vec![root.clone(), entry.clone()];
            if !active {
                records.push(tail.clone());
            }
            std::fs::write(&path, child_bytes(dir.path(), &records)).unwrap();
            let captured = std::fs::read(&path).unwrap();
            let replacement = child_bytes(dir.path(), std::slice::from_ref(&root));
            std::fs::write(&path, &replacement).unwrap();
            // The former validator checked the inferred leaf bound before its
            // per-record identity checks; preserve that error precedence too.
            let expected = if active
                && entry["id"]
                    .as_str()
                    .is_some_and(|id| id.encode_utf16().count() > 256)
            {
                "string exceeds protocol bound"
            } else {
                expected
            };
            assert_eq!(
                catalog.read_child_history(&id, &native, &captured),
                Err(AgentCatalogError::Corrupt {
                    detail: expected.into()
                }),
                "invalid native entry must fail before generic coercion (active={active}): {entry}"
            );
            assert_eq!(
                std::fs::read(&path).unwrap(),
                replacement,
                "decode must use captured bytes without writing/reopening the transcript"
            );
        }
    }
}

#[test]
fn captured_child_accepts_complete_large_history_and_selects_exact_active_ancestry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("large-child.jsonl");
    let mut records = Vec::new();
    for n in 0..3501usize {
        records.push(json!({"type":"message","id":format!("m{n}"),"parentId":n.checked_sub(1).map(|p|format!("m{p}")),"message":{"role":"user","content":format!("exact child message {n}: {}", "x".repeat(64))}}));
        if n == 1000 {
            records.push(json!({"type":"model_change","id":"abandoned","parentId":"m0","provider":"wrong-provider","modelId":"wrong-model"}));
        }
    }
    // Unknown native entry kinds remain compatible when their identity is valid.
    records.push(json!({"type":"future-child-entry","id":"tail","parentId":"m3500","future":{"retained":true}}));
    std::fs::write(&path, child_bytes(dir.path(), &records)).unwrap();
    let captured = std::fs::read(&path).unwrap();
    assert!(captured.len() > minipi_domain::session::subagents::MAX_INSPECTION_BYTES);
    std::fs::write(&path, b"replaced after capture\n").unwrap();
    let batch = PiCatalog::default()
        .read_child_history(
            &SessionId::new("child"),
            &NativeSessionRef::file(&path),
            &captured,
        )
        .unwrap();
    assert_eq!(
        batch.entries.len(),
        3502,
        "complete files have no wire-tail entry-count cap"
    );
    assert_eq!(batch.leaf_id.as_deref(), Some("tail"));
    for (n, entry) in batch.entries[..3501].iter().enumerate() {
        assert_eq!(entry.meta.id.as_deref(), Some(format!("m{n}").as_str()));
        assert_eq!(
            entry.meta.parent_id,
            n.checked_sub(1).map(|p| format!("m{p}"))
        );
        assert_eq!(entry.meta.raw, records[n + usize::from(n > 1000)]);
    }
    assert!(
        matches!(&batch.entries[3501].kind, minipi_domain::session::history::SessionEntryKind::Unknown { entry_type } if entry_type.as_deref() == Some("future-child-entry"))
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"replaced after capture\n");
}

#[test]
fn captured_child_keeps_existing_source_errors_and_identity_boundary_acceptance() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("child.jsonl");
    let native = NativeSessionRef::file(&path);
    let catalog = PiCatalog::default();
    let id = SessionId::new("child");
    let root_id = "é".repeat(128);
    let tail_id = "t".repeat(256);
    let records = [
        json!({"type":"message","id":root_id,"parentId":null,"message":{"role":"user","content":"bounded root"}}),
        json!({"type":"f".repeat(256),"id":tail_id,"parentId":root_id}),
    ];
    let batch = catalog
        .read_child_history(&id, &native, &child_bytes(dir.path(), &records))
        .unwrap();
    assert_eq!(batch.entries.len(), 2);
    assert_eq!(
        batch.entries[1].meta.parent_id.as_deref(),
        Some(root_id.as_str())
    );
    assert_eq!(batch.leaf_id.as_deref(), Some(tail_id.as_str()));
    assert!(
        catalog
            .read_child_history(&id, &native, &child_bytes(dir.path(), &[]))
            .unwrap()
            .entries
            .is_empty()
    );
    for (bytes, reason) in [
        (
            child_bytes(
                dir.path(),
                &[json!({"type":"message","id":"self","parentId":"self"})],
            ),
            "Cyclic Pi session ancestry",
        ),
        (
            child_bytes(
                dir.path(),
                &[json!({"type":"message","id":"tail","parentId":"missing"})],
            ),
            "Missing Pi session ancestor",
        ),
        (
            format!(
                "{}\n",
                json!({"type":"session","version":3,"id":"foreign","cwd":dir.path()})
            )
            .into_bytes(),
            "Pi session header does not match",
        ),
        (
            format!("{}\n", json!({"type":"session","version":3,"id":"child"})).into_bytes(),
            "Pi session header does not match",
        ),
        (
            format!(
                "{}\n",
                json!({"type":"session","version":2,"id":"child","cwd":dir.path()})
            )
            .into_bytes(),
            "Read-only saved-history snapshots require version 3 or later",
        ),
        (
            [child_bytes(dir.path(), &[]), b"broken JSON\n".to_vec()].concat(),
            "Invalid Pi session record at line 2",
        ),
    ] {
        assert!(
            matches!(catalog.read_child_history(&id, &native, &bytes), Err(AgentCatalogError::Io { detail }) if detail.contains(reason)),
            "existing source error classification: {reason}"
        );
    }
    assert_eq!(
        catalog.read_child_history(
            &id,
            &NativeSessionRef::opaque("foreign", "child"),
            &child_bytes(dir.path(), &[])
        ),
        Err(AgentCatalogError::Unsupported)
    );
    let oversized_leaf = child_bytes(
        dir.path(),
        &[json!({"type":"session","id":"x".repeat(257)})],
    );
    assert_eq!(
        catalog.read_child_history(&id, &native, &oversized_leaf),
        Err(AgentCatalogError::Corrupt {
            detail: "string exceeds protocol bound".into()
        })
    );
}
