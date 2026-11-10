use super::{AppearancePreference, PRESET_PALETTES, ThemePreset};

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

#[test]
fn preset_palettes_cover_every_identity_in_declared_order() {
    assert_eq!(PRESET_PALETTES.len(), ThemePreset::ALL.len());
    let labels: Vec<&str> = PRESET_PALETTES.iter().map(|preset| preset.label).collect();
    assert_eq!(
        labels,
        vec![
            "Teal", "Cyan", "Blue", "Indigo", "Violet", "Rose", "Amber", "Green"
        ]
    );
    for (index, preset) in ThemePreset::ALL.into_iter().enumerate() {
        assert_eq!(preset.palette().label, labels[index]);
    }
}

#[test]
fn every_seed_equals_its_light_primary() {
    for palette in PRESET_PALETTES {
        assert_eq!(
            format!("#{:06X}", palette.seed),
            palette.light[0],
            "{} seed must match its light primary",
            palette.label
        );
    }
}

#[test]
fn preset_accent_values_are_complete_hex_colors() {
    for palette in PRESET_PALETTES {
        for color in palette.light.iter().chain(palette.dark.iter()) {
            assert!(
                color.starts_with('#'),
                "{} has a non-hex colour",
                palette.label
            );
            assert_eq!(
                color.len(),
                7,
                "{} colour {color} is not opaque #RRGGBB",
                palette.label
            );
            assert!(
                color[1..].chars().all(|c| c.is_ascii_hexdigit()),
                "{} colour {color} has non-hex digits",
                palette.label
            );
        }
        assert_ne!(
            palette.light[0], palette.dark[0],
            "{} needs distinct light/dark primaries",
            palette.label
        );
    }
}
