use octarium_api as api;
use octarium_domain::session::PromptImage;

use super::*;

fn image() -> PromptImage {
    PromptImage {
        mime_type: "image/png".into(),
        data: "AAAA".into(),
        display_name: Some("shot.png".into()),
    }
}

#[test]
fn queue_control_recovery_owner_is_explicit_and_required() {
    use api::commands::{QueueControlKind, QueueControlReceipt, QueueControlRecovery, QueuedText};
    let lease = test_lease();
    let operation = api::RequestId {
        service: lease.service.clone(),
        sequence: 11,
    };
    let request = api::RequestId {
        sequence: 12,
        ..operation.clone()
    };
    for recovery in [
        QueueControlRecovery::ControlClear,
        QueueControlRecovery::QueueItem,
    ] {
        let receipt = QueueControlReceipt {
            kind: QueueControlKind::StopWork,
            recovery,
            lease: lease.clone(),
            request: request.clone(),
            operation: operation.clone(),
            clear: Ok(QueuedText {
                follow_up: vec![" exact 文 \n".into()],
                ..Default::default()
            }),
            abort: Some(Ok(())),
        };
        let wire = WireQueueControlReceipt::try_from(&receipt).unwrap();
        let json = serde_json::to_value(&wire).unwrap();
        let decoded: WireQueueControlReceipt = serde_json::from_value(json.clone()).unwrap();
        let restored: QueueControlReceipt = decoded.try_into().unwrap();
        assert_eq!(restored, receipt);
        assert_ne!(
            restored.request, restored.operation,
            "ID inequality is not custody evidence"
        );
        let mut missing = json.clone();
        missing.as_object_mut().unwrap().remove("recovery");
        assert!(serde_json::from_value::<WireQueueControlReceipt>(missing).is_err());
        let mut unknown = json;
        unknown["recovery"] = serde_json::json!("unrecognized_owner");
        assert!(serde_json::from_value::<WireQueueControlReceipt>(unknown).is_err());
    }
}

#[test]
fn queue_payload_keeps_owned_image_bytes() {
    let payload = api::commands::QueuePayload {
        text: "hello".into(),
        images: vec![image()],
        mode: api::commands::PromptMode::Steer,
    };
    let wire = WireQueuePayload::from(&payload);
    let restored: api::commands::QueuePayload = wire.into();
    assert_eq!(restored.images[0].data.as_ref(), "AAAA");
    assert_eq!(restored.mode, api::commands::PromptMode::Steer);
}

#[test]
fn settings_fenced_roundtrips_lease_and_change() {
    let intent = api::commands::SettingsIntent::Fenced {
        fence: api::commands::SessionSettingsFence::new(test_lease(), 7),
        change: api::commands::SettingsChange::Thinking(api::commands::ThinkingChoice(
            "high".into(),
        )),
    };
    let wire = WireSettingsIntent::try_from(&intent).unwrap();
    let json = serde_json::to_value(&wire).unwrap();
    assert_eq!(json["Fenced"]["fence"]["revision"], 7);
    let restored: api::commands::SettingsIntent = wire.try_into().unwrap();
    assert_eq!(restored, intent);
}

fn test_lease() -> api::identity::RuntimeLease {
    api::identity::RuntimeLease {
        service: api::ServiceId {
            backend: api::BackendId::parse("local").unwrap(),
            epoch: 1,
        },
        session: api::SessionKey {
            workspace: api::WorkspaceKey {
                backend: api::BackendId::parse("local").unwrap(),
                workspace: octarium_domain::workspace::WorkspaceId::parse("workspace").unwrap(),
            },
            session: octarium_domain::SessionId::new("session-1"),
        },
        generation: 3,
    }
}
