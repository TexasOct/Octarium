use super::{FontPreferences, FontTarget};

#[test]
fn each_override_inherits_independently_and_can_be_cleared() {
    let mut fonts = FontPreferences::default();
    for target in FontTarget::ALL {
        assert_eq!(fonts.resolve(target), None);
    }
    fonts.set(FontTarget::Unified, Some("Shared".into()));
    for target in [FontTarget::Ui, FontTarget::Terminal, FontTarget::File] {
        fonts.set(target, Some(format!("{target:?}")));
        assert_eq!(fonts.resolve(target), fonts.get(target));
        fonts.set(target, Some("  ".into()));
        assert_eq!(fonts.resolve(target), Some("Shared"));
    }
    fonts.set(FontTarget::File, Some("Code".into()));
    fonts.set(FontTarget::Unified, None);
    assert_eq!(fonts.resolve(FontTarget::File), Some("Code"));
    assert_eq!(fonts.resolve(FontTarget::Terminal), None);
    assert_eq!(fonts.resolve(FontTarget::Ui), None);
    assert!(fonts.is_valid());
}

#[test]
fn partial_documents_default_and_invalid_names_are_rejected() {
    let fonts: FontPreferences = serde_json::from_str(r#"{"file":"Code"}"#).unwrap();
    assert_eq!(fonts.resolve(FontTarget::Ui), None);
    assert_eq!(fonts.resolve(FontTarget::File), Some("Code"));
    for name in [
        "".to_owned(),
        " x ".into(),
        "bad\nfont".into(),
        "x".repeat(257),
    ] {
        assert!(
            !FontPreferences {
                unified: Some(name),
                ..Default::default()
            }
            .is_valid()
        );
    }
}
