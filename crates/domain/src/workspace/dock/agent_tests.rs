use super::*;
use crate::session::subagents::observation::ObservationIdentity;

fn agent(run: &str) -> WorkspacePanelPayload {
    WorkspacePanelPayload::Agent {
        session_id: SessionId::new("owner"),
        identity: ObservationIdentity {
            owner_session_uuid: "owner".into(),
            provider_id: "pi-subagents".into(),
            run_id: run.into(),
            node_id: "child:0".into(),
        },
    }
}

#[test]
fn agent_panel_roundtrip_preserves_exact_execution_without_runtime_or_draft_authority() {
    let panel = agent("opaque run / 空格");
    let wire = encode_panel_payload(&panel);
    assert_eq!(
        decode_panel_payload(&wire).unwrap(),
        DecodedPanelPayload::Known(panel.clone())
    );
    assert_eq!(panel.panel_name(), AGENT_PANEL_NAME);
    assert_ne!(panel.key(), agent("other execution").key());
    assert!(wire["identity"].get("epoch").is_none());
    assert!(wire.get("draft").is_none());
    assert!(wire.get("controls").is_none());
}

#[test]
fn restored_agent_identity_refuses_foreign_owner_or_runtime_fields() {
    for field in ["ownerSessionUuid", "epoch", "nodeId"] {
        let mut wire = encode_panel_payload(&agent("one"));
        wire["identity"][field] = serde_json::json!(if field == "nodeId" { "" } else { "foreign" });
        assert!(decode_panel_payload(&wire).is_err(), "field {field}");
    }
}
