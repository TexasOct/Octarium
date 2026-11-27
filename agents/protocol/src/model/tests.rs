use serde_json::json;

use super::*;

#[test]
fn saved_message_defaults_use_continuation_for_recorded_and_fallback_models() {
    let data: ModelCatalog = serde_json::from_value(json!({
        "models":[{"provider":"p","id":"a","name":"A","reasoning":true}],
        "capabilities":[{"model":{"provider":"p","modelId":"a"},"levels":["low","high"],
            "defaultThinking":"high","continuationThinking":"low","isVirtual":false}],
        "default":{"model":{"provider":"p","modelId":"a"},"thinking":"high"}
    }))
    .unwrap();
    for model in [None, Some(data.models[0].identity())] {
        for has_messages in [false, true] {
            for thinking in [None, Some(ThinkingLevel::Max)] {
                let recorded = RecordedSelection {
                    model: model.clone(),
                    thinking: thinking.clone(),
                    has_messages,
                    ..Default::default()
                };
                let selected = ModelCatalog::selection(
                    &data.models,
                    &data.capabilities,
                    &data.default,
                    Some(&recorded),
                    "s",
                );
                assert_eq!(
                    selected.model.as_ref().unwrap().identity(),
                    data.models[0].identity()
                );
                assert_eq!(
                    selected.thinking_level,
                    thinking.or(Some(if has_messages {
                        ThinkingLevel::Low
                    } else {
                        ThinkingLevel::High
                    }))
                );
            }
        }
    }
}

#[test]
fn unavailable_registered_virtual_model_keeps_identity_without_forcing_fallback_thinking() {
    let data: ModelCatalog = serde_json::from_value(json!({
        "models":[{"provider":"physical","id":"answer","name":"Answer","reasoning":true}],
        "capabilities":[{"model":{"provider":"router","modelId":"auto"},
            "levels":["low"],"defaultThinking":"low","continuationThinking":"low","isVirtual":true}],
        "default":{"model":{"provider":"physical","modelId":"answer"},"thinking":"high"}
    })).unwrap();
    let mut recorded = RecordedSelection {
        model: Some(data.models[0].identity()),
        preceding_model_change: Some(data.capabilities[0].model.clone()),
        has_messages: true,
        ..Default::default()
    };
    assert_eq!(
        ModelCatalog::recorded_identity(&data.capabilities, Some(&recorded)),
        Some(&data.capabilities[0].model)
    );
    let select = |recorded: &RecordedSelection| {
        ModelCatalog::selection(
            &data.models,
            &data.capabilities,
            &data.default,
            Some(recorded),
            "s",
        )
    };
    let selected = select(&recorded);
    assert!(selected.model.is_none());
    assert!(selected.thinking_level.is_none());
    recorded.thinking = Some(ThinkingLevel::High);
    assert_eq!(select(&recorded).thinking_level, Some(ThinkingLevel::High));
}

#[test]
fn selection_matches_resolved_model_metadata_when_exact_id_is_an_alias() {
    let data: ModelCatalog = serde_json::from_value(json!({
        "models":[{
            "provider":"claude",
            "id":"default",
            "name":"Default",
            "reasoning":true,
            "resolvedModel":"claude-sonnet-4-5"
        }],
        "capabilities":[{
            "model":{"provider":"claude","modelId":"default"},
            "levels":["low","medium","high"],
            "defaultThinking":"medium",
            "continuationThinking":"medium",
            "isVirtual":true
        }],
        "default":{"model":{"provider":"claude","modelId":"default"},"thinking":"medium"}
    }))
    .unwrap();
    let recorded = RecordedSelection {
        model: Some(ModelIdentity::new("claude", "claude-sonnet-4-5")),
        has_messages: true,
        ..Default::default()
    };
    let selected = ModelCatalog::selection(
        &data.models,
        &data.capabilities,
        &data.default,
        Some(&recorded),
        "s",
    );
    assert_eq!(
        selected.model.as_ref().map(AvailableModel::identity),
        Some(ModelIdentity::new("claude", "default"))
    );
    assert_eq!(selected.thinking_level, Some(ThinkingLevel::Medium));
}
