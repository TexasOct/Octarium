use octarium_api::{BackendId, ServiceId, SessionKey, WorkspaceKey};
use octarium_domain::{SessionId, workspace::WorkspaceId};

use super::*;

fn page() -> WireSessionHistoryPage {
    let backend = BackendId::parse("pages").unwrap();
    let value = SessionHistoryPage {
        session: SessionKey {
            workspace: WorkspaceKey {
                backend: backend.clone(),
                workspace: WorkspaceId::parse("workspace").unwrap(),
            },
            session: SessionId::new("saved"),
        },
        service: ServiceId { backend, epoch: 71 },
        incarnation: 9,
        view: "opaque-view".into(),
        entries: Vec::new(),
        next_older: Some("opaque-older".into()),
        source_bytes: 12,
        scanned_bytes: 4096,
    };
    (&value).into()
}

#[test]
fn page_result_roundtrips_service_and_continuation_fences() {
    let wire = page();
    let bytes = serde_json::to_vec(&wire).unwrap();
    let decoded: WireSessionHistoryPage = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(decoded, wire);
    let api = SessionHistoryPage::try_from(decoded).unwrap();
    assert_eq!(api.service.epoch, 71);
    assert_eq!(api.incarnation, 9);
    assert_eq!(api.view, "opaque-view");
    assert_eq!(api.next_older.as_deref(), Some("opaque-older"));
    assert_eq!(api.source_bytes, 12);
    assert_eq!(api.scanned_bytes, 4096);
    assert_eq!(WireSessionHistoryPage::from(&api), wire);
}

#[test]
fn expanded_page_boundary_is_accepted_but_not_one_extra_entry() {
    use crate::conversation::{
        WireCanonicalEntryKind, WireEntryMetadata, WireSessionEntry, WireSessionEntryKind,
    };
    let mut value = page();
    value.source_bytes = 512 * 1024;
    value.scanned_bytes = 2 * 1024 * 1024;
    value.entries = (0..512)
        .map(|id| WireSessionEntry {
            meta: WireEntryMetadata {
                id: Some(id.to_string()),
                parent_id: None,
                timestamp: None,
                raw: serde_json::Value::Null,
                canonical_kind: WireCanonicalEntryKind::Unknown,
            },
            kind: WireSessionEntryKind::Usage,
        })
        .collect();
    assert_eq!(
        SessionHistoryPage::try_from(value.clone())
            .unwrap()
            .entries
            .len(),
        512
    );
    value.entries.push(value.entries[0].clone());
    assert!(SessionHistoryPage::try_from(value).is_err());
}

#[test]
fn foreign_service_and_oversized_page_metadata_are_refused() {
    let mut foreign = page();
    foreign.service = (&ServiceId {
        backend: BackendId::parse("other").unwrap(),
        epoch: 71,
    })
        .into();
    assert!(SessionHistoryPage::try_from(foreign).is_err());
    for field in ["view", "next", "source", "scan"] {
        let mut value = page();
        match field {
            "view" => value.view = "x".repeat(129),
            "next" => value.next_older = Some("x".repeat(129)),
            "source" => value.source_bytes = 512 * 1024 + 1,
            "scan" => value.scanned_bytes = 2 * 1024 * 1024 + 1,
            _ => unreachable!(),
        }
        assert!(
            SessionHistoryPage::try_from(value).is_err(),
            "accepted {field}"
        );
    }
}
