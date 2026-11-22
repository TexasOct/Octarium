use serde_json::json;

use super::{ThinkingLevel, decode_levels, decode_model, decode_models, decode_selection};
#[test]
fn string_serde_and_conversion_apis_preserve_known_and_future_levels() {
    let cases = [
        ("off", ThinkingLevel::Off),
        ("minimal", ThinkingLevel::Minimal),
        ("low", ThinkingLevel::Low),
        ("medium", ThinkingLevel::Medium),
        ("high", ThinkingLevel::High),
        ("xhigh", ThinkingLevel::Xhigh),
        ("max", ThinkingLevel::Max),
        ("Future-Ω", ThinkingLevel::Unknown("Future-Ω".into())),
        ("HIGH", ThinkingLevel::Unknown("HIGH".into())),
        ("", ThinkingLevel::Unknown("".into())),
    ];
    for (wire, level) in cases {
        assert_eq!(ThinkingLevel::from(wire.to_owned()), level);
        assert_eq!(level.as_str(), wire);
        assert_eq!(String::from(level.clone()), wire);
        assert_eq!(
            level.is_known(),
            !matches!(level, ThinkingLevel::Unknown(_))
        );
        assert_eq!(serde_json::to_value(&level).unwrap(), json!(wire));
        assert_eq!(
            serde_json::from_value::<ThinkingLevel>(json!(wire)).unwrap(),
            level
        );
    }
    for invalid in [
        json!(null),
        json!(false),
        json!(1),
        json!([]),
        json!({"High":null}),
    ] {
        assert!(serde_json::from_value::<ThinkingLevel>(invalid.clone()).is_err());
        assert!(decode_levels(json!({"levels":[invalid]})).is_err());
    }
}

#[test]
fn generic_payloads_keep_envelopes_aliases_and_optional_state_fields() {
    use super::{
        AvailableModel, ModelCatalog, ModelIdentity, SelectionSnapshot, ThinkingLevels,
        decode_payload,
    };
    let model = json!({"provider":"p","id":"m","name":"M","reasoning":false,"future":[1]});
    let typed: AvailableModel = decode_payload(model.clone()).unwrap();
    assert_eq!(typed.metadata["future"], json!([1]));
    let catalog: ModelCatalog = decode_payload(json!({"models":[model.clone()]})).unwrap();
    assert_eq!(catalog.models, vec![typed.clone()]);
    assert_eq!(
        decode_models(json!({"models":[model]})).unwrap(),
        catalog.models
    );
    assert!(decode_payload::<ModelCatalog>(json!([])).is_err());
    assert!(decode_payload::<AvailableModel>(json!({"model":typed.metadata})).is_err());
    let levels: ThinkingLevels = decode_payload(json!({"levels":["off","future"]})).unwrap();
    assert_eq!(
        levels.levels,
        vec![ThinkingLevel::Off, ThinkingLevel::Unknown("future".into())]
    );
    for key in ["id", "modelId"] {
        let identity: ModelIdentity = decode_payload(json!({"provider":"p",key:"m"})).unwrap();
        assert_eq!(identity.id, "m");
        assert_eq!(
            serde_json::to_value(identity).unwrap(),
            json!({"provider":"p","modelId":"m"})
        );
    }
    let state: SelectionSnapshot = decode_payload(json!({"sessionId":"s"})).unwrap();
    assert_eq!(state, decode_selection(json!({"sessionId":"s"})).unwrap());
    assert!(state.model.is_none() && state.thinking_level.is_none());
    assert!(state.is_streaming.is_none() && state.is_compacting.is_none());
    assert!(state.session_name.is_none() && state.session_file.is_none());
    assert!(decode_payload::<SelectionSnapshot>(json!({"sessionId":"s","isStreaming":1})).is_err());
    let invalid = json!({"levels":[false]});
    assert_eq!(
        decode_levels(invalid.clone()).unwrap_err(),
        decode_payload::<ThinkingLevels>(invalid).unwrap_err()
    );
}
#[test]
fn exact_payload_shapes_and_future_values() {
    let model = json!({"provider":"p","id":"m","name":"M","reasoning":true,"future":{"x":1}});
    assert!(
        decode_model(model.clone())
            .unwrap()
            .metadata
            .contains_key("future")
    );
    assert_eq!(
        decode_models(json!({"models":[model.clone()]}))
            .unwrap()
            .len(),
        1
    );
    assert!(decode_model(json!({"model":model})).is_err());
    assert!(decode_levels(json!({"levels":[false]})).is_err());
    assert_eq!(
        decode_levels(json!({"levels":["xhigh","max","future"]})).unwrap(),
        vec![
            ThinkingLevel::Xhigh,
            ThinkingLevel::Max,
            ThinkingLevel::Unknown("future".into())
        ]
    );
    assert!(
        decode_selection(json!({"sessionId":"s","thinkingLevel":"off"}))
            .unwrap()
            .model
            .is_none()
    );
}
#[test]
fn live_thinking_feedback_has_no_recorded_marker_or_cursor() {
    let decoded =
        super::super::decode_record(json!({"type":"thinking_level_changed","level":"max"}));
    let super::super::DecodedRecord::Event(event) = decoded else {
        panic!("typed event")
    };
    let mut state = crate::domain::ConversationState::default();
    state.apply(*event);
    assert_eq!(state.current_thinking_level.as_deref(), Some("max"));
    assert!(state.timeline.is_empty());
    assert!(state.last_entry_id.is_none());
    assert!(
        matches!(super::super::decode_record(json!({"type":"thinking_level_changed"})),super::super::DecodedRecord::Event(e) if matches!(*e,super::super::PiEvent::Unknown(_)))
    );
}
