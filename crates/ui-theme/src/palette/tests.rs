use std::collections::{HashMap, HashSet};

use gpui_kit::component::{ThemeConfig, ThemeMode, ThemeSet};

use super::{color_key_bytes, color_key_len, theme_set_value};
use crate::preset::{ThemePreset, ThemePresetExt};

fn parsed_themes() -> Vec<ThemeConfig> {
    serde_json::from_value::<ThemeSet>(theme_set_value())
        .unwrap()
        .themes
}

#[test]
fn color_key_rule_preserves_compounds_and_dotted_segments() {
    macro_rules! assert_key {
        ($identifier:ident, $expected:literal) => {{
            const BYTES: [u8; color_key_len(stringify!($identifier))] =
                color_key_bytes(stringify!($identifier));
            assert_eq!(std::str::from_utf8(&BYTES).unwrap(), $expected);
        }};
    }
    assert_key!(background, "background");
    assert_key!(
        button__primary__hover__background,
        "button.primary.hover.background"
    );
    assert_key!(drop_target__background, "drop_target.background");
    assert_key!(group_box__background, "group_box.background");
    assert_key!(progress_bar__background, "progress_bar.background");
    assert_key!(tab_bar__background, "tab_bar.background");
    assert_key!(
        tab_bar__segmented__background,
        "tab_bar.segmented.background"
    );
    assert_key!(title_bar__background, "title_bar.background");
    assert_key!(status_bar__background, "status_bar.background");
    // Unlisted compounds follow the same rule, without a known-name table.
    assert_key!(
        future_compound__nested_part__foreground,
        "future_compound.nested_part.foreground"
    );
}

#[test]
fn quiet_preserves_preset_primary_identity_and_mixes_opaque_containers() {
    let expected = [
        ("Teal", "#006A6A", "#4FD8D8"),
        ("Cyan", "#006781", "#55D6F5"),
        ("Blue", "#405F91", "#AAC7FF"),
        ("Indigo", "#505F79", "#B9C7E4"),
        ("Violet", "#6750A4", "#CFBCFF"),
        ("Rose", "#8C4A60", "#FFB0CB"),
        ("Amber", "#8B5000", "#FFB86E"),
        ("Green", "#386A20", "#9CD67D"),
    ];
    let raw = theme_set_value();
    let themes = raw["themes"].as_array().unwrap();
    assert_eq!(themes.len(), expected.len() * 2);
    for (ix, (label, light, dark)) in expected.into_iter().enumerate() {
        for (offset, mode, primary, pane, alpha) in [
            (0, "Light", light, "#FAFBFC", 0.12),
            (1, "Dark", dark, "#1A1D22", 0.17),
        ] {
            let theme = &themes[ix * 2 + offset];
            assert_eq!(theme["name"], format!("Octarium Material {label} {mode}"));
            let colors = &theme["colors"];
            assert_eq!(colors["primary.background"], primary);
            assert_eq!(colors["button.primary.background"], primary);
            assert_eq!(colors["accent.foreground"], primary);
            assert_eq!(
                parse_hex(colors["accent.background"].as_str().unwrap()),
                composite(primary, pane, alpha)
            );
        }
    }
}

#[test]
fn wire_preserves_fixed_shape_types_order_and_gpui_defaults() {
    let raw = theme_set_value();
    assert_eq!(raw.as_object().unwrap().len(), 3);
    assert_eq!(raw["name"], "Octarium Material 3");
    assert_eq!(raw["author"], "Octarium");
    let parsed: ThemeSet = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(parsed.name.as_str(), "Octarium Material 3");
    assert_eq!(parsed.author.unwrap().as_str(), "Octarium");
    assert!(parsed.url.is_none());
    for (index, preset) in ThemePreset::ALL.into_iter().enumerate() {
        for (offset, mode, name) in [
            (0, ThemeMode::Light, preset.light_theme_name()),
            (1, ThemeMode::Dark, preset.dark_theme_name()),
        ] {
            let index = index * 2 + offset;
            let value = &raw["themes"][index];
            let config = &parsed.themes[index];
            assert_eq!(value.as_object().unwrap().len(), 8);
            assert_eq!(value["name"], name);
            assert_eq!(value["mode"], mode.name());
            assert!(value["font.size"].as_number().unwrap().is_f64());
            assert!(value["mono_font.size"].as_number().unwrap().is_f64());
            assert_eq!(value["font.size"].as_f64(), Some(14.0));
            assert_eq!(value["mono_font.size"].as_f64(), Some(12.0));
            assert_eq!(value["radius"].as_u64(), Some(6));
            assert_eq!(value["radius.lg"].as_u64(), Some(12));
            assert_eq!(value["shadow"].as_bool(), Some(false));
            assert!(value.get("font").is_none());
            assert!(value.get("font.family").is_none());
            assert!(value.get("mono_font.family").is_none());
            assert!(value.get("highlight").is_none());
            assert!(value.get("is_default").is_none());
            let colors = value["colors"].as_object().unwrap();
            assert_eq!(colors.len(), 127);
            assert!(colors.values().all(|color| color.as_str().is_some()));
            // Only the modal scrim may retain transparency, never a paint surface.
            for (role, color) in colors {
                if role != "overlay" {
                    assert_eq!(color.as_str().unwrap().len(), 7, "{role} must be opaque");
                }
            }
            assert_eq!(
                colors["overlay"],
                if mode.is_dark() {
                    "#00000066"
                } else {
                    "#0000001F"
                }
            );
            assert_eq!(config.name.as_str(), name);
            assert_eq!(config.mode, mode);
            assert_eq!(config.font_size, Some(14.0));
            assert_eq!(config.mono_font_size, Some(12.0));
            assert_eq!(config.radius, Some(6));
            assert_eq!(config.radius_lg, Some(12));
            assert_eq!(config.shadow, Some(false));
            assert!(config.font_family.is_none());
            assert!(config.mono_font_family.is_none());
            assert!(config.highlight.is_none());
            assert!(!config.is_default);
        }
    }
}

#[test]
fn every_preset_has_one_complete_light_and_dark_theme() {
    let themes = parsed_themes();
    assert_eq!(themes.len(), ThemePreset::ALL.len() * 2);
    assert_eq!(
        themes
            .iter()
            .map(|theme| theme.name.to_string())
            .collect::<HashSet<_>>()
            .len(),
        themes.len()
    );
    for preset in ThemePreset::ALL {
        let pair: Vec<_> = themes
            .iter()
            .filter(|theme| {
                theme.name == preset.light_theme_name().as_str()
                    || theme.name == preset.dark_theme_name().as_str()
            })
            .collect();
        assert_eq!(pair.len(), 2, "{} must have a theme pair", preset.label());
        assert!(pair.iter().any(|theme| theme.mode == ThemeMode::Light));
        assert!(pair.iter().any(|theme| theme.mode == ThemeMode::Dark));
        for theme in pair {
            let c = &theme.colors;
            for present in [
                c.background.is_some(),
                c.foreground.is_some(),
                c.primary.is_some(),
                c.primary_foreground.is_some(),
                c.accent.is_some(),
                c.accent_foreground.is_some(),
                c.secondary.is_some(),
                c.info.is_some(),
                c.success.is_some(),
                c.warning.is_some(),
                c.danger.is_some(),
                c.border.is_some(),
                c.input.is_some(),
                c.ring.is_some(),
                c.list.is_some(),
                c.popover.is_some(),
                c.sidebar.is_some(),
                c.scrollbar_thumb.is_some(),
            ] {
                assert!(present, "{} has an incomplete role set", theme.name);
            }
        }
    }
}

#[test]
fn core_text_and_status_pairs_meet_contrast_targets() {
    let raw = theme_set_value();
    for theme in raw["themes"].as_array().unwrap() {
        let colors = theme["colors"].as_object().unwrap();
        for (fg, bg) in [
            ("foreground", "background"),
            ("primary.foreground", "primary.background"),
            ("accent.foreground", "accent.background"),
            ("secondary.foreground", "background"),
            ("sidebar.foreground", "sidebar.background"),
            ("success.foreground", "success.background"),
            ("warning.foreground", "warning.background"),
            ("danger.foreground", "danger.background"),
            ("info.foreground", "info.background"),
        ] {
            let ratio = contrast(colors[fg].as_str().unwrap(), colors[bg].as_str().unwrap());
            assert!(
                ratio >= 4.5,
                "{} {fg}/{bg} contrast was {ratio:.2}",
                theme["name"].as_str().unwrap()
            );
        }

        let surface = colors["list.background"].as_str().unwrap();
        for role in ["success", "warning", "danger", "info"] {
            let foreground = colors
                .get(&format!("{role}.background"))
                .unwrap()
                .as_str()
                .unwrap();
            let container = composite(foreground, surface, 0.14);
            let ratio = contrast_rgb(parse_hex(foreground), container);
            assert!(
                ratio >= 4.5,
                "{} rendered {role} chip contrast was {ratio:.2}",
                theme["name"].as_str().unwrap()
            );
        }
    }
}

#[test]
fn git_filename_status_colors_are_legible_on_all_list_surfaces() {
    for theme in theme_set_value()["themes"].as_array().unwrap() {
        let colors = theme["colors"].as_object().unwrap();
        for foreground in [
            "success.background",
            "warning.background",
            "danger.background",
        ] {
            for background in [
                "list.background",
                "sidebar.background",
                "popover.background",
                "list.hover.background",
                "list.active.background",
                "accent.background",
            ] {
                let fg = colors[foreground].as_str().unwrap();
                let bg = colors[background].as_str().unwrap();
                assert!(
                    contrast(fg, bg) >= 4.5,
                    "{} {foreground}/{background}: {:.2}",
                    theme["name"],
                    contrast(fg, bg)
                );
            }
        }
    }
}

#[test]
fn presets_have_documented_unique_seeds_and_independent_status_colors() {
    let expected = HashMap::from([
        (ThemePreset::Teal, 0x006A6A),
        (ThemePreset::Cyan, 0x006781),
        (ThemePreset::Blue, 0x405F91),
        (ThemePreset::Indigo, 0x505F79),
        (ThemePreset::Violet, 0x6750A4),
        (ThemePreset::Rose, 0x8C4A60),
        (ThemePreset::Amber, 0x8B5000),
        (ThemePreset::Green, 0x386A20),
    ]);
    assert_eq!(
        ThemePreset::ALL
            .iter()
            .map(|preset| preset.seed_hex())
            .collect::<HashSet<_>>()
            .len(),
        ThemePreset::ALL.len()
    );
    for preset in ThemePreset::ALL {
        assert_eq!(preset.seed_hex(), expected[&preset]);
        let seed = [
            ((preset.seed_hex() >> 16) & 0xff) as u8,
            ((preset.seed_hex() >> 8) & 0xff) as u8,
            (preset.seed_hex() & 0xff) as u8,
        ];
        assert!(
            contrast_rgb(seed, [255, 255, 255]) >= 4.5,
            "{} swatch check mark must remain legible",
            preset.label()
        );
    }
    for theme in theme_set_value()["themes"].as_array().unwrap() {
        let colors = theme["colors"].as_object().unwrap();
        let primary = colors["primary.background"].as_str().unwrap();
        for role in [
            "success.background",
            "warning.background",
            "danger.background",
            "info.background",
        ] {
            assert_ne!(primary, colors[role].as_str().unwrap());
        }
    }
}

#[test]
fn quiet_neutrals_match_preview_for_every_preset() {
    let raw = theme_set_value();
    let mut light_neutrals = HashSet::new();
    let mut dark_neutrals = HashSet::new();

    for theme in raw["themes"].as_array().unwrap() {
        let colors = theme["colors"].as_object().unwrap();
        let background = colors["background"].as_str().unwrap();
        let sidebar = colors["sidebar.background"].as_str().unwrap();
        let surface = colors["list.background"].as_str().unwrap();
        let raised = colors["popover.background"].as_str().unwrap();
        let foreground = colors["foreground"].as_str().unwrap();
        let neutral_key = [background, sidebar, surface, raised].join(":");
        let expected = if theme["mode"] == ThemeMode::Dark.name() {
            dark_neutrals.insert(neutral_key);
            [
                "#121418", "#171A1F", "#1A1D22", "#1E2126", "#1F232A", "#282D35", "#303640",
                "#353C46", "#2B3139", "#E4E8EF", "#A9B2C1",
            ]
        } else {
            light_neutrals.insert(neutral_key);
            [
                "#E5E9EF", "#F1F3F5", "#FAFBFC", "#F5F6F8", "#F1F3F6", "#EBEDF1", "#E4E7EC",
                "#D5DAE1", "#E4E8ED", "#252A32", "#5C6573",
            ]
        };
        for (role, expected) in [
            "background",
            "sidebar.background",
            "list.background",
            "popover.background",
            "muted.background",
            "tab.active.background",
            "list.hover.background",
            "border",
            "sidebar.border",
            "foreground",
            "muted.foreground",
        ]
        .into_iter()
        .zip(expected)
        {
            assert_eq!(colors[role], expected, "{} {role}", theme["name"]);
        }
        assert_eq!(colors["tab_bar.background"], colors["popover.background"]);
        assert_eq!(colors["title_bar.background"], colors["popover.background"]);
        assert_ne!(colors["tab.active.background"], colors["accent.background"]);
        for role in [sidebar, surface, raised] {
            assert!(contrast(foreground, role) >= 4.5);
        }
    }

    assert_eq!(light_neutrals.len(), 1);
    assert_eq!(dark_neutrals.len(), 1);
}

#[test]
fn material_projection_keeps_opaque_surfaces_and_status_containers() {
    use gpui_kit::{Hsla, Rgba, component::Theme};
    fn assert_color(actual: Hsla, expected: &str) {
        let actual = Rgba::from(actual);
        let expected = parse_hex(expected);
        for (actual, expected) in [actual.r, actual.g, actual.b].into_iter().zip(expected) {
            assert!((actual * 255.0 - f32::from(expected)).abs() < 0.01);
        }
        assert_eq!(actual.a, 1.0);
    }
    for config in parsed_themes() {
        let colors = config.colors.clone();
        let mut theme = Theme::default();
        theme.apply_config(&std::rc::Rc::new(config));
        let tokens = crate::MaterialTokens::from_theme(&theme);
        let rgb = |color: Hsla| {
            let color = Rgba::from(color);
            [color.r, color.g, color.b].map(|value| (value * 255.).round() as u8)
        };
        assert_eq!(tokens.question_surface.a, 1.);
        let separation = contrast_rgb(rgb(tokens.question_surface), rgb(tokens.surface));
        let minimum = if tokens.surface.l < tokens.on_surface.l {
            1.5
        } else {
            1.22
        };
        assert!(
            separation >= minimum,
            "user card must remain distinct from the pane: {separation}"
        );
        assert!(
            contrast_rgb(rgb(tokens.on_surface), rgb(tokens.question_surface)) >= 4.5,
            "stronger card fill must retain readable message text"
        );
        for (actual, expected) in [
            (tokens.outer_canvas, colors.background.as_ref().unwrap()),
            (tokens.surface, colors.list.as_ref().unwrap()),
            (
                tokens.surface_container_low,
                colors.sidebar.as_ref().unwrap(),
            ),
            (tokens.surface_container, colors.muted.as_ref().unwrap()),
            (
                tokens.surface_container_high,
                colors.popover.as_ref().unwrap(),
            ),
        ] {
            assert_color(actual, expected.as_str());
        }
        for (container, foreground) in [
            (tokens.info_container, tokens.tertiary),
            (tokens.warning_container, tokens.warning),
            (tokens.error_container, tokens.error),
        ] {
            assert_eq!(container.a, 1.0);
            let rgb = |color: Hsla| {
                let color = Rgba::from(color);
                [color.r, color.g, color.b].map(|v| (v * 255.0).round() as u8)
            };
            assert!(contrast_rgb(rgb(foreground), rgb(container)) >= 4.5);
        }
    }
}

#[test]
fn quiet_shape_roles_preserve_containment_and_legacy_panel() {
    use gpui_kit::px;

    use crate::shape;
    assert_eq!(shape::CONTROL, px(6.0));
    assert_eq!(shape::INPUT, px(10.0));
    assert_eq!(shape::MESSAGE, shape::INPUT);
    assert_eq!(shape::WINDOW, px(12.0));
    assert_eq!(shape::DIALOG, shape::WINDOW);
    assert_eq!(shape::PANEL, px(8.0));
    assert_eq!(shape::SEGMENTED_CONTAINER - px(3.0), shape::SEGMENTED_ITEM);
    assert!(shape::CONTROL < shape::INPUT && shape::INPUT < shape::DIALOG);
}

fn contrast(foreground: &str, background: &str) -> f64 {
    contrast_rgb(parse_hex(foreground), parse_hex(background))
}

fn contrast_rgb(foreground: [u8; 3], background: [u8; 3]) -> f64 {
    let fg = luminance(foreground);
    let bg = luminance(background);
    (fg.max(bg) + 0.05) / (fg.min(bg) + 0.05)
}

fn composite(foreground: &str, background: &str, alpha: f64) -> [u8; 3] {
    let foreground = parse_hex(foreground);
    let background = parse_hex(background);
    std::array::from_fn(|index| {
        (f64::from(foreground[index]) * alpha + f64::from(background[index]) * (1.0 - alpha))
            .round() as u8
    })
}

fn parse_hex(value: &str) -> [u8; 3] {
    let value = value.strip_prefix('#').unwrap();
    [
        u8::from_str_radix(&value[0..2], 16).unwrap(),
        u8::from_str_radix(&value[2..4], 16).unwrap(),
        u8::from_str_radix(&value[4..6], 16).unwrap(),
    ]
}

fn luminance(rgb: [u8; 3]) -> f64 {
    let channels = rgb.map(|channel| {
        let channel = f64::from(channel) / 255.0;
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]
}
