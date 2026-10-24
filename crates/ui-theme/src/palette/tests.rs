use super::{color_key_bytes, color_key_len, theme_set_value};
use crate::preset::{ThemePreset, ThemePresetExt};
use gpui_kit::component::ThemeMode;
use gpui_kit::component::{ThemeConfig, ThemeSet};
use std::collections::{HashMap, HashSet};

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
fn wire_matches_sixteen_theme_output() {
    // FNV-1a snapshots of the complete Value JSON. Per-theme snapshots cover
    // the palettes; the set snapshot also covers metadata and ordering.
    fn fingerprint(value: &serde_json::Value) -> u64 {
        serde_json::to_string(value)
            .unwrap()
            .bytes()
            .fold(0xcbf29ce484222325, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            })
    }
    let expected = [
        0x420a0cb9e5babfe0, // Teal Light
        0x045af32fc88bf3e1, // Teal Dark
        0xa0327a080f56d5ba, // Cyan Light
        0x9a14b7949875abef, // Cyan Dark
        0x2ed0a7006489547d, // Blue Light
        0x3b1afb3037d3b24d, // Blue Dark
        0xcc61122057025c4a, // Indigo Light
        0x51566be12314a061, // Indigo Dark
        0x2d63ba5488eb20bd, // Violet Light
        0xe1826b27763adefa, // Violet Dark
        0xd712902d598b5e30, // Rose Light
        0xc87157b41b1ed69b, // Rose Dark
        0x1d9c8619cd0ca167, // Amber Light
        0xe1e329538dc178e9, // Amber Dark
        0x0e9d3019be401d12, // Green Light
        0x473e296feffef43b, // Green Dark
    ];
    let raw = theme_set_value();
    let themes = raw["themes"].as_array().unwrap();
    assert_eq!(themes.len(), expected.len());
    assert_eq!(
        (
            themes.iter().map(fingerprint).collect::<Vec<_>>(),
            fingerprint(&raw)
        ),
        (expected.to_vec(), 0x888542e796d6016d)
    );
}

#[test]
fn wire_preserves_fixed_shape_types_order_and_gpui_defaults() {
    let raw = theme_set_value();
    assert_eq!(raw.as_object().unwrap().len(), 3);
    assert_eq!(raw["name"], "MiniPi Material 3");
    assert_eq!(raw["author"], "MiniPi");
    let parsed: ThemeSet = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(parsed.name.as_str(), "MiniPi Material 3");
    assert_eq!(parsed.author.unwrap().as_str(), "MiniPi");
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
            assert_eq!(value["radius"].as_u64(), Some(8));
            assert_eq!(value["radius.lg"].as_u64(), Some(8));
            assert_eq!(value["shadow"].as_bool(), Some(true));
            assert!(value.get("font").is_none());
            assert!(value.get("font.family").is_none());
            assert!(value.get("mono_font.family").is_none());
            assert!(value.get("highlight").is_none());
            assert!(value.get("is_default").is_none());
            let colors = value["colors"].as_object().unwrap();
            assert_eq!(colors.len(), 127);
            assert!(colors.values().all(|color| color.as_str().is_some()));
            assert_eq!(colors["tab.background"], "#00000000");
            assert_eq!(colors["scrollbar.background"], "#00000000");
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
            assert_eq!(config.radius, Some(8));
            assert_eq!(config.radius_lg, Some(8));
            assert_eq!(config.shadow, Some(true));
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

        let surface = colors["background"].as_str().unwrap();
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
fn neutral_surfaces_keep_the_same_tonal_hierarchy_for_every_preset() {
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
        let luminances = [background, sidebar, surface, raised]
            .map(parse_hex)
            .map(luminance);

        if theme["mode"].as_str().unwrap() == ThemeMode::Dark.name() {
            dark_neutrals.insert(neutral_key);
            assert!(luminances[0] < 0.01, "dark canvas must remain near-black");
        } else {
            light_neutrals.insert(neutral_key);
            assert!(
                luminances[0] > 0.75,
                "light canvas must remain a light low-chroma tone"
            );
        }
        assert!(
            luminances.windows(2).all(|pair| pair[0] < pair[1]),
            "{} must progress from canvas to raised surface",
            theme["name"].as_str().unwrap()
        );
        for role in [sidebar, surface, raised] {
            assert!(contrast(foreground, role) >= 4.5);
        }
    }

    assert_eq!(light_neutrals.len(), 1);
    assert_eq!(dark_neutrals.len(), 1);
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
