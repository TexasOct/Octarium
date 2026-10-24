use super::*;

#[test]
fn file_keys_are_exact_and_invalid_input_is_rejected() {
    for input in [
        r#"{"./src.rs":"source.rust"}"#,
        r#"{"a//b":"source.rust"}"#,
        r#"{"../src.rs":"source.rust"}"#,
        r#"{"src.rs":"source.rust","src.rs":"text.plain"}"#,
        r#"{"src.rs":""}"#,
    ] {
        assert!(serde_json::from_str::<FileLanguageOverrides>(input).is_err());
    }
    let input = r#"{"源.rs":"source.rust","removed.file":"user:unknown"}"#;
    let decoded: FileLanguageOverrides = serde_json::from_str(input).unwrap();
    assert_eq!(
        serde_json::from_str::<FileLanguageOverrides>(&serde_json::to_string(&decoded).unwrap())
            .unwrap(),
        decoded
    );
    let external =
        WorkspaceFileId::from_absolute_path(std::env::temp_dir().join("external.rs")).unwrap();
    let mut overrides = FileLanguageOverrides::default();
    overrides
        .set(external.clone(), Some("source.rust".into()))
        .unwrap();
    let restored: FileLanguageOverrides =
        serde_json::from_str(&serde_json::to_string(&overrides).unwrap()).unwrap();
    assert_eq!(restored.get(&external), Some("source.rust"));
}

#[test]
fn theme_patches_preserve_the_other_appearance() {
    let mut preferences = SyntaxThemePreferences::default();
    SyntaxThemePatch::Light(Some("builtin:InspiredGitHub".into())).apply_to(&mut preferences);
    SyntaxThemePatch::Dark(Some("user:dark.tmTheme".into())).apply_to(&mut preferences);
    SyntaxThemePatch::Light(None).apply_to(&mut preferences);
    assert_eq!(preferences.light, None);
    assert_eq!(preferences.dark.as_deref(), Some("user:dark.tmTheme"));
    assert!(preferences.is_valid());
}
