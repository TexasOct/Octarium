use super::{FontPreferences, FontTarget, TerminalLineHeight};

#[test]
fn terminal_typography_defaults_round_trips_and_clamps() {
    let old: FontPreferences = serde_json::from_str(r#"{"terminal":"Agave"}"#).unwrap();
    assert_eq!(old.terminal_size(13), 13);
    assert_eq!(TerminalLineHeight::default().scale(), 1.20);
    assert_eq!(old.terminal_line_height_scale.scale(), 1.20);
    for (json, expected) in [
        (r#"{"terminalLineHeightScale":1.0}"#, (13, 1.0)),
        (r#"{"terminalLineHeightScale":1.3}"#, (13, 1.3)),
        (
            r#"{"terminalFontSize":99,"terminalLineHeightScale":1.9}"#,
            (32, 1.5),
        ),
        (
            r#"{"terminalFontSize":-1,"terminalLineHeightScale":0.2}"#,
            (8, 1.0),
        ),
        (
            r#"{"terminalFontSize":18,"terminalLineHeightScale":1.229}"#,
            (18, 1.25),
        ),
        (
            r#"{"terminalFontSize":"bad","terminalLineHeightScale":null}"#,
            (13, 1.20),
        ),
    ] {
        let fonts: FontPreferences = serde_json::from_str(json).unwrap();
        assert_eq!(
            (
                fonts.terminal_size(13),
                fonts.terminal_line_height_scale.scale()
            ),
            expected
        );
        let stored = serde_json::to_string(&fonts).unwrap();
        assert_eq!(
            serde_json::from_str::<FontPreferences>(&stored).unwrap(),
            fonts
        );
    }
    assert_eq!(TerminalLineHeight::new(f64::NAN).scale(), 1.0);
    assert_eq!(TerminalLineHeight::new(f64::INFINITY).scale(), 1.5);
}

#[test]
fn font_sizes_inherit_independently_of_families() {
    let mut fonts: FontPreferences = serde_json::from_str(
        r#"{"terminalFontSize":19,"ui":"Custom","unifiedFontSize":17,"fileFontSize":99}"#,
    )
    .unwrap();
    assert_eq!(fonts.resolve_size(FontTarget::Ui), Some(17));
    assert_eq!(fonts.resolve_size(FontTarget::File), Some(32));
    assert_eq!(fonts.resolve_size(FontTarget::Terminal), Some(19));
    fonts.set_size(FontTarget::File, None);
    assert_eq!(fonts.resolve_size(FontTarget::File), Some(17));
    fonts.set_size(FontTarget::Unified, None);
    assert_eq!(fonts.resolve_size(FontTarget::Ui), None);
    assert_eq!(fonts.resolve(FontTarget::Ui), Some("Custom"));
    assert_eq!(
        serde_json::from_str::<FontPreferences>(&serde_json::to_string(&fonts).unwrap()).unwrap(),
        fonts
    );
}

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
