use super::{
    ColorRole, TypeRole, breakpoint, color, dimension, shape, space, state, typography, weight,
};

#[test]
fn feedback_levels_use_distinct_available_icons_and_semantic_colors() {
    use super::FeedbackLevel;
    for (level, icon, role) in [
        (FeedbackLevel::Error, "circle-x", ColorRole::Danger),
        (FeedbackLevel::Warning, "triangle-alert", ColorRole::Warning),
        (FeedbackLevel::Info, "info", ColorRole::Accent),
    ] {
        assert_eq!(level.icon(), icon);
        assert_eq!(level.color(), role);
        assert!(crate::icons::DRAWINGS.iter().any(|(name, _)| *name == icon));
        assert_ne!(color(role).light, color(ColorRole::Overlay).light);
        assert_ne!(color(role).dark, color(ColorRole::Overlay).dark);
    }
}

#[test]
fn material_intensity_maps_percentage_to_background_only_tint() {
    use octarium_domain::settings::material::MaterialIntensity;
    assert_eq!(
        super::material::shell_tint(MaterialIntensity::default()),
        super::material::SHELL_TINT
    );
    let mut previous = -1.0;
    for percent in 0..=100 {
        let tint = super::material::shell_tint(MaterialIntensity::new(percent).unwrap());
        assert!((0.0..=1.0).contains(&tint));
        assert!(tint > previous);
        previous = tint;
    }
}

#[test]
fn space_steps_stay_on_the_base_grid() {
    // The grid is what keeps independently authored insets visually related.
    let steps = [
        space::XXS,
        space::XS,
        space::SM,
        space::MD,
        space::LG,
        space::XL,
    ];
    let mut previous = 0.0;
    for step in steps {
        assert_eq!(step % 2.0, 0.0, "{step} is off the two-pixel grid");
        assert!(step > previous, "{step} does not grow after {previous}");
        previous = step;
    }
}

#[test]
fn tab_spacing_keeps_marks_and_title_uniform_with_independent_close_insets() {
    assert_eq!(dimension::TAB_INSET_X, space::SM);
    assert_eq!(dimension::TAB_GAP, space::XS);
    assert_eq!(dimension::TAB_MARK_GAP, dimension::TAB_GAP);
    assert_eq!(dimension::TAB_CLOSE_INSET, space::XS);
    assert_eq!(dimension::TAB_STATUS_DOT, space::XS);
    assert_eq!(dimension::TAB_STATUS_SLOT, space::SM);
    const {
        assert!(dimension::TAB_STATUS_DOT < dimension::TAB_STATUS_SLOT);
        assert!(dimension::TAB_STATUS_SLOT < dimension::ICON);
    }
    assert_eq!(dimension::TAB_CLOSE_TARGET, 20.0);
}

#[test]
fn dense_query_includes_1250_and_invalid_widths_stay_usable() {
    for width in [
        f32::NEG_INFINITY,
        -1.0,
        0.0,
        560.0,
        800.0,
        1080.0,
        1250.0,
        f32::NAN,
    ] {
        assert_eq!(dimension::navigation_width(width), 195.0);
        assert_eq!(dimension::inspector_width(width), 225.0);
        assert_eq!(dimension::pane_inset(width), 15.0);
    }
    assert!(dimension::navigation_width(1250.01) < 195.0);
    assert!(dimension::inspector_width(1250.01) < 225.0);
    assert!(dimension::pane_inset(1250.01) > 15.0);
}

#[test]
fn wide_geometry_matches_the_preview_clamps() {
    for (width, navigation, inspector, inset) in [
        (1251.0, 180.0, 210.0, 18.765),
        (1500.0, 190.5, 246.0, 22.5),
        (1800.0, 228.6, 295.2, 27.0),
        (2200.0, 262.5, 315.0, 28.5),
        (f32::INFINITY, 262.5, 315.0, 28.5),
    ] {
        for (actual, expected) in [
            (dimension::navigation_width(width), navigation),
            (dimension::inspector_width(width), inspector),
            (dimension::pane_inset(width), inset),
        ] {
            assert!(
                (actual - expected).abs() < 0.001,
                "width={width}: {actual} != {expected}"
            );
        }
    }
}

#[test]
fn modern_geometry_and_compatibility_names_are_explicit() {
    assert_eq!(dimension::WINDOW_HEADER, 41.0);
    assert_eq!(dimension::WINDOW_HEADER_COMPACT, 48.0);
    assert_eq!(dimension::PANE_HEADER, 38.0);
    assert_eq!(dimension::CARD_GAP, 6.0);
    assert_eq!(dimension::READING, 780.0);
    assert_eq!(dimension::READING_MAX, dimension::READING);
    assert_eq!(dimension::INSPECTOR_OVERLAY_WIDTH, 285.0);
    assert_eq!(dimension::NAVIGATION_OVERLAY, 255.0);
    assert_eq!(dimension::COMPOSER_POPUP_MAX, 225.0);
    assert_eq!(dimension::COMPOSER_POPUP_MAX_HEIGHT, 400.0);
    assert_eq!(dimension::COMPOSER_POPUP_HEIGHT_FRACTION, 0.5);
    assert_eq!(dimension::COMPOSER_THINKING_POPUP, 165.0);
    assert_eq!(dimension::SETTINGS_READING, 1120.0);
    assert_eq!(dimension::SETTINGS_MODE_PREVIEW, 48.0);
    assert_eq!(dimension::SETTINGS_FONT_SELECT, 244.0);
    assert_eq!(dimension::SETTINGS_PICKER_POPUP, 280.0);
    assert_eq!(dimension::SETTINGS_SWATCH, 27.0);
    assert_eq!(dimension::SETTINGS_SWATCH_OPTION, 40.0);
    assert_eq!(dimension::SETTINGS_ROW_INSET_Y, 16.0);
    assert_eq!(dimension::SETTINGS_NAV_ROW_INSET_Y, 8.0);
    assert_eq!(shape::CARD, 12.0);
    assert_eq!(shape::TAB, 6.0);
    assert_eq!(shape::COMPOSER, 13.5);
    assert_eq!(shape::MESSAGE, shape::CARD);
    assert_eq!(shape::PANE, shape::CARD);
    assert_eq!(
        [
            breakpoint::COMPACT,
            breakpoint::INSPECTOR_OVERLAY,
            breakpoint::DENSE
        ],
        [560.0, 1080.0, 1250.0]
    );
}

#[test]
fn palette_matches_every_opaque_preview_role_in_both_appearances() {
    // Compare against the visual authority, without a second table of raw RGB.
    let preview = include_str!("../../../../docs/previews/modern.html");
    let block = |selector| {
        preview
            .split_once(selector)
            .expect("preview selector")
            .1
            .split_once('}')
            .expect("preview block")
            .0
    };
    let dark = block(":root {");
    let light = block(":root[data-theme=\"light\"] {");
    for (role, token) in [
        (ColorRole::Shell, "shell"),
        (ColorRole::Pane, "surface"),
        (ColorRole::Chrome, "chrome"),
        (ColorRole::Inset, "inset"),
        (ColorRole::Raised, "raised"),
        (ColorRole::Hover, "hover"),
        (ColorRole::Text, "text"),
        (ColorRole::Body, "body"),
        (ColorRole::Muted, "muted"),
        (ColorRole::Quiet, "quiet"),
        (ColorRole::Border, "line"),
        (ColorRole::SoftBorder, "soft-line"),
        (ColorRole::InputBorder, "input-line"),
        (ColorRole::Accent, "accent"),
        (ColorRole::OnAccent, "on-accent"),
        (ColorRole::Selection, "accent-surface"),
        (ColorRole::SelectionBorder, "accent-border"),
        (ColorRole::Focus, "focus"),
        (ColorRole::Success, "success"),
        (ColorRole::SuccessSurface, "success-surface"),
        (ColorRole::Warning, "warning"),
        (ColorRole::Danger, "danger"),
        (ColorRole::DangerSurface, "danger-surface"),
        (ColorRole::Overlay, "overlay-surface"),
        (ColorRole::WindowEdge, "window-edge"),
        (ColorRole::UserMessage, "message-surface"),
        (ColorRole::UserMessageBorder, "message-border"),
        (ColorRole::Composer, "composer-surface"),
        (ColorRole::ComposerBorder, "composer-border"),
    ] {
        let pair = color(role);
        for (css, rgb) in [(light, pair.light), (dark, pair.dark)] {
            let declaration = format!("--{token}:");
            let value = css.split_once(&declaration).expect("preview token").1;
            let value = value.split_once(';').expect("preview value").0.trim();
            assert_eq!(format!("#{rgb:06x}"), value, "{role:?}");
        }
    }
}

#[test]
fn typography_and_weights_keep_preview_intermediate_values() {
    assert_eq!(
        [
            weight::REGULAR.0,
            weight::MEDIUM.0,
            weight::EMPHASIS.0,
            weight::STRONG.0,
            weight::BRAND.0
        ],
        [400, 500, 550, 600, 650]
    );
    assert_eq!(
        typography::UI,
        TypeRole {
            size: 14.0,
            line_height: 20.0
        }
    );
    assert_eq!(
        typography::BODY,
        TypeRole {
            size: 14.0,
            line_height: 25.9
        }
    );
    assert_eq!(
        typography::COMPOSER,
        TypeRole {
            size: 13.95,
            line_height: 22.32
        }
    );
    assert_eq!(dimension::COMPOSER_TEXTAREA, 66.0);
    assert_eq!(dimension::COMPOSER_ACTION, 30.0);
    assert_eq!(dimension::STATUS_DOT, 6.0);
    assert_eq!(state::DISABLED_OPACITY, 0.45);
}
