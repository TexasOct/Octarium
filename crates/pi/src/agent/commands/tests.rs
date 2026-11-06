use octarium_agent_protocol::{ModelIdentity, ThinkingLevel};
use octarium_domain::session::PromptImage;
use serde_json::json;

use super::*;

#[test]
fn shared_intents_have_exact_pi_wire_shapes_and_operation_identity() {
    let cases = [
        (SessionIntent::ReadSelection, json!({"type":"get_state"})),
        (
            SessionIntent::ReadModels,
            json!({"type":"get_available_models"}),
        ),
        (
            SessionIntent::ReadThinkingLevels,
            json!({"type":"get_available_thinking_levels"}),
        ),
        (
            SessionIntent::DiscoverCommands,
            json!({"type":"get_commands"}),
        ),
        (
            SessionIntent::ReadHistory {
                anchor: HistoryAnchor::Head,
            },
            json!({"type":"get_entries"}),
        ),
        (
            SessionIntent::ReadHistory {
                anchor: HistoryAnchor::After("entry-雪".into()),
            },
            json!({"type":"get_entries","since":"entry-雪"}),
        ),
        (
            SessionIntent::SetModel {
                model: ModelIdentity::new("p", "m"),
            },
            json!({"type":"set_model","provider":"p","modelId":"m"}),
        ),
        (
            SessionIntent::SetThinking {
                level: ThinkingLevel::Unknown("future".into()),
            },
            json!({"type":"set_thinking_level","level":"future"}),
        ),
        (
            SessionIntent::RenameSession {
                name: Some(" name \n".into()),
            },
            json!({"type":"set_session_name","name":" name \n"}),
        ),
        (
            SessionIntent::Compact {
                instructions: Some(" keep 🦀 \n".into()),
            },
            json!({"type":"compact","customInstructions":" keep 🦀 \n"}),
        ),
        (
            SessionIntent::Compact { instructions: None },
            json!({"type":"compact"}),
        ),
        (SessionIntent::ClearQueue, json!({"type":"clear_queue"})),
        (SessionIntent::Abort, json!({"type":"abort"})),
        (
            SessionIntent::RunBash {
                command: " echo hi \n".into(),
            },
            json!({"type":"bash","command":" echo hi \n"}),
        ),
    ];
    for (intent, wire) in cases {
        assert_eq!(encode_intent(intent.clone()).unwrap(), wire);
        assert_eq!(intent_from_command(wire.clone()).unwrap(), intent);
        assert_eq!(
            operation_from_wire(wire["type"].as_str().unwrap()),
            intent.operation()
        );
        assert_eq!(intent.operation().as_str(), intent.name());
    }
    assert_eq!(
        encode_intent(SessionIntent::RenameSession { name: None }).unwrap(),
        json!({"type":"set_session_name","name":""})
    );
}

#[test]
fn prompts_preserve_image_bytes_and_delivery_while_normalizing_only_text() {
    let image = PromptImage {
        mime_type: "image/png".into(),
        data: "YWJj\nZGVm".into(),
        display_name: Some("private-photo.png".into()),
    };
    for (delivery, behavior) in [
        (PromptDelivery::Now, None),
        (PromptDelivery::Steer, Some("steer")),
        (PromptDelivery::FollowUp, Some("followUp")),
    ] {
        for (text, trimmed) in [(" \n caption 🦀\t", "caption 🦀"), ("\t", "")] {
            let mut expected = json!({"type":"prompt","message":trimmed,"images":[{"type":"image","data":"YWJj\nZGVm","mimeType":"image/png"}]});
            if let Some(behavior) = behavior {
                expected["streamingBehavior"] = behavior.into();
            }
            let wire = encode_intent(SessionIntent::Prompt {
                text: text.into(),
                images: vec![image.clone()],
                delivery,
            })
            .unwrap();
            assert_eq!(wire, expected);
            let SessionIntent::Prompt {
                text,
                images,
                delivery: decoded,
            } = intent_from_command(wire).unwrap()
            else {
                panic!("prompt");
            };
            assert_eq!(text, trimmed);
            assert_eq!(decoded, delivery);
            assert_eq!(images[0].mime_type, image.mime_type);
            assert_eq!(images[0].data, image.data);
            assert_eq!(images[0].display_name, None);
        }
    }
    assert_eq!(
        encode_intent(SessionIntent::Prompt {
            text: " text ".into(),
            images: Vec::new(),
            delivery: PromptDelivery::Now
        })
        .unwrap(),
        json!({"type":"prompt","message":"text"})
    );
}

#[test]
fn compatibility_ingress_and_unknown_operations_remain_bounded() {
    for command in [
        json!({}),
        json!({"type":"future_command"}),
        json!({"type":"extension_ui_response"}),
    ] {
        assert!(matches!(
            intent_from_command(command),
            Err(AgentCommandError::InvalidCommand)
        ));
    }
    assert_eq!(
        operation_from_wire("future_command"),
        SessionOperation::Other("future_command".into())
    );
    assert_eq!(
        operation_from_wire("extension_ui_response"),
        SessionOperation::Other("extension_ui_response".into())
    );
}
