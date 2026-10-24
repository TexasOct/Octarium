use super::{AppearancePreference, ThemePreset};

#[test]
fn persisted_appearance_identities_keep_defaults_and_wire_values() {
    assert_eq!(
        AppearancePreference::default(),
        AppearancePreference::System
    );
    assert_eq!(ThemePreset::default(), ThemePreset::Teal);
    for (preference, wire) in AppearancePreference::ALL
        .into_iter()
        .zip(["system", "light", "dark"])
    {
        let encoded = serde_json::to_value(preference).unwrap();
        assert_eq!(encoded, wire);
        assert_eq!(
            serde_json::from_value::<AppearancePreference>(encoded).unwrap(),
            preference
        );
    }
    for (preset, wire) in ThemePreset::ALL.into_iter().zip([
        "teal", "cyan", "blue", "indigo", "violet", "rose", "amber", "green",
    ]) {
        let encoded = serde_json::to_value(preset).unwrap();
        assert_eq!(encoded, wire);
        assert_eq!(
            serde_json::from_value::<ThemePreset>(encoded).unwrap(),
            preset
        );
    }
}
