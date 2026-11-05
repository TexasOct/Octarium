use super::*;

#[test]
fn v3_wire_keys_default_locale_and_reject_unknown_fields() {
    let state = UiStateV3::default();
    let mut encoded = serde_json::to_value(&state).unwrap();
    assert_eq!(encoded["version"], serde_json::json!(METADATA_VERSION));
    assert!(encoded.get("activeWorkspace").is_some());
    assert!(encoded.get("themePreset").is_some());
    assert!(encoded.get("localeOverride").is_some());
    assert!(encoded.get("active_workspace").is_none());

    encoded.as_object_mut().unwrap().remove("localeOverride");
    assert_eq!(
        serde_json::from_value::<UiStateV3>(encoded.clone()).unwrap(),
        state
    );
    encoded["unrecognizedField"] = serde_json::json!(true);
    assert!(serde_json::from_value::<UiStateV3>(encoded).is_err());
}

#[test]
fn locale_override_validation_keeps_raw_supported_and_unsupported_values() {
    let mut state = UiStateV3 {
        locale_override: Some("future-Locale".into()),
        ..UiStateV3::default()
    };
    assert!(state.validate().is_ok());
    state.locale_override = Some("".into());
    assert_eq!(
        state.validate(),
        Err(MetadataValidationError::InvalidLocale)
    );
    state.locale_override = Some("a\nb".into());
    assert_eq!(
        state.validate(),
        Err(MetadataValidationError::InvalidLocale)
    );
    state.locale_override = Some("a".repeat(65));
    assert_eq!(
        state.validate(),
        Err(MetadataValidationError::InvalidLocale)
    );
}
