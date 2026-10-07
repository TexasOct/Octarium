use super::preset::ThemePreset;
use gpui_kit::component::ThemeMode;
use serde_json::{Value, json};

#[derive(Clone, Copy)]
pub(super) struct PresetPalette {
    pub(super) label: &'static str,
    pub(super) seed: u32,
    pub(super) light: [&'static str; 5],
    pub(super) dark: [&'static str; 6],
}

// [primary, hover, active, container, on-container] for light and
// [primary, hover, active, on-primary, container, on-container] for dark.
// The roles are precomputed and embedded; rendering never generates a palette.
pub(super) const PRESET_PALETTES: [PresetPalette; 8] = [
    PresetPalette {
        label: "Teal",
        seed: 0x006A6A,
        light: ["#006A6A", "#005D5D", "#004F50", "#9CF1F0", "#002020"],
        dark: [
            "#4FD8D8", "#6EE4E3", "#8AEEED", "#003737", "#004F50", "#9CF1F0",
        ],
    },
    PresetPalette {
        label: "Cyan",
        seed: 0x006781,
        light: ["#006781", "#005A72", "#004D62", "#B9EAFF", "#001F29"],
        dark: [
            "#55D6F5", "#73E0FB", "#91E9FF", "#003543", "#004D62", "#B9EAFF",
        ],
    },
    PresetPalette {
        label: "Blue",
        seed: 0x405F91,
        light: ["#405F91", "#345481", "#284873", "#D6E3FF", "#001B3E"],
        dark: [
            "#AAC7FF", "#BDD3FF", "#D0DEFF", "#0A305F", "#284873", "#D6E3FF",
        ],
    },
    PresetPalette {
        label: "Indigo",
        seed: 0x505F79,
        light: ["#505F79", "#44536C", "#38475F", "#D9E3F8", "#0C1C32"],
        dark: [
            "#B9C7E4", "#C8D3EB", "#D6DFF1", "#223147", "#38475F", "#D9E3F8",
        ],
    },
    PresetPalette {
        label: "Violet",
        seed: 0x6750A4,
        light: ["#6750A4", "#5B4597", "#4F378A", "#E9DDFF", "#21005D"],
        dark: [
            "#CFBCFF", "#DAC9FF", "#E5D6FF", "#381E72", "#4F378A", "#E9DDFF",
        ],
    },
    PresetPalette {
        label: "Rose",
        seed: 0x8C4A60,
        light: ["#8C4A60", "#7D3F54", "#703448", "#FFD9E2", "#3A071D"],
        dark: [
            "#FFB1C8", "#FFC1D2", "#FFD0DD", "#541D32", "#703448", "#FFD9E2",
        ],
    },
    PresetPalette {
        label: "Amber",
        seed: 0x8B5000,
        light: ["#8B5000", "#7B4600", "#693C00", "#FFDDB9", "#2C1600"],
        dark: [
            "#FFB86E", "#FFC685", "#FFD39D", "#4A2800", "#693C00", "#FFDDB9",
        ],
    },
    PresetPalette {
        label: "Green",
        seed: 0x386A20,
        light: ["#386A20", "#2E5E17", "#25520F", "#BAF398", "#0B2000"],
        dark: [
            "#9CD67D", "#ADE18E", "#BEEBA0", "#143800", "#25520F", "#BAF398",
        ],
    },
];

pub(super) fn theme_set_value() -> Value {
    let themes: Vec<_> = ThemePreset::ALL
        .into_iter()
        .flat_map(|preset| {
            [
                theme_value(preset, ThemeMode::Light),
                theme_value(preset, ThemeMode::Dark),
            ]
        })
        .collect();
    json!({ "name": "MiniPi Material 3", "author": "MiniPi", "themes": themes })
}

fn theme_value(preset: ThemePreset, mode: ThemeMode) -> Value {
    let palette = preset.palette();
    let dark = mode.is_dark();
    let (name, primary, primary_hover, primary_active, on_primary, container, on_container) =
        if dark {
            (
                preset.dark_theme_name(),
                palette.dark[0],
                palette.dark[1],
                palette.dark[2],
                palette.dark[3],
                palette.dark[4],
                palette.dark[5],
            )
        } else {
            (
                preset.light_theme_name(),
                palette.light[0],
                palette.light[1],
                palette.light[2],
                "#FFFFFF",
                palette.light[3],
                palette.light[4],
            )
        };
    let roles = if dark {
        [
            "#090B0B",
            "#E4E8E5",
            "#121615",
            "#191D1B",
            "#232825",
            "#2B312E",
            "#BAC3BE",
            "#87918C",
            "#353C38",
            "#B1CCCA",
            "#C0DAD8",
            "#1C3534",
            "#9BD7A6",
            "#ADE3B6",
            "#00391A",
            "#F3C04E",
            "#FFD069",
            "#402D00",
            "#FFB4AB",
            "#FFC5BE",
            "#690005",
            "#94CCFF",
            "#AED8FF",
            "#003353",
            "#5D6661",
            "#76807B",
            "#00000066",
        ]
    } else {
        [
            "#E9EEEB",
            "#191C1B",
            "#F0F4F1",
            "#F7FAF8",
            "#FFFFFF",
            "#E1E7E3",
            "#4F5753",
            "#747D78",
            "#C4CCC7",
            "#4A635D",
            "#3D5651",
            "#FFFFFF",
            "#146C2E",
            "#0A5D25",
            "#FFFFFF",
            "#795900",
            "#694D00",
            "#FFFFFF",
            "#B31519",
            "#A80710",
            "#FFFFFF",
            "#00639A",
            "#005686",
            "#FFFFFF",
            "#8A938E",
            "#6F7974",
            "#0000001F",
        ]
    };
    let [
        background,
        foreground,
        surface_low,
        surface,
        surface_high,
        muted,
        muted_fg,
        outline,
        outline_variant,
        secondary,
        secondary_hover,
        on_secondary,
        success,
        success_hover,
        on_success,
        warning,
        warning_hover,
        on_warning,
        danger,
        danger_hover,
        on_danger,
        info,
        info_hover,
        on_info,
        scrollbar,
        scrollbar_hover,
        overlay,
    ] = roles;

    json!({
        "name": name, "mode": mode.name(), "font.size": 14.0, "mono_font.size": 12.0,
        "radius": 8, "radius.lg": 16, "shadow": true,
        "colors": {
            "background": background, "foreground": foreground, "border": outline,
            "accent.background": container, "accent.foreground": on_container,
            "accordion.background": surface,
            "button.background": surface_high, "button.foreground": foreground,
            "button.hover.background": container, "button.active.background": muted,
            "button.primary.background": primary, "button.primary.foreground": on_primary,
            "button.primary.hover.background": primary_hover, "button.primary.active.background": primary_active,
            "button.secondary.background": secondary, "button.secondary.foreground": on_secondary,
            "button.secondary.hover.background": secondary_hover, "button.secondary.active.background": secondary_hover,
            "button.success.background": success, "button.success.foreground": on_success,
            "button.success.hover.background": success_hover, "button.success.active.background": success_hover,
            "button.warning.background": warning, "button.warning.foreground": on_warning,
            "button.warning.hover.background": warning_hover, "button.warning.active.background": warning_hover,
            "button.danger.background": danger, "button.danger.foreground": on_danger,
            "button.danger.hover.background": danger_hover, "button.danger.active.background": danger_hover,
            "button.info.background": info, "button.info.foreground": on_info,
            "button.info.hover.background": info_hover, "button.info.active.background": info_hover,
            "caret": primary,
            "danger.background": danger, "danger.foreground": on_danger,
            "danger.hover.background": danger_hover, "danger.active.background": danger_hover,
            "drag.border": primary, "drop_target.background": container,
            "group_box.background": surface, "group_box.foreground": foreground,
            "info.background": info, "info.foreground": on_info,
            "info.hover.background": info_hover, "info.active.background": info_hover,
            "input.border": outline,
            "link.foreground": primary, "link.hover.foreground": primary_hover, "link.active.foreground": primary_active,
            "list.background": surface, "list.active.background": container, "list.active.border": primary,
            "list.even.background": surface_low, "list.head.background": surface_low, "list.hover.background": muted,
            "muted.background": muted, "muted.foreground": muted_fg,
            "popover.background": surface_high, "popover.foreground": foreground,
            "primary.background": primary, "primary.foreground": on_primary,
            "primary.hover.background": primary_hover, "primary.active.background": primary_active,
            "progress_bar.background": primary, "ring": primary,
            "scrollbar.background": "#00000000", "scrollbar.thumb.background": scrollbar,
            "scrollbar.thumb.hover.background": scrollbar_hover,
            "secondary.background": secondary, "secondary.foreground": foreground,
            "secondary.hover.background": secondary_hover, "secondary.active.background": secondary_hover,
            "selection.background": container,
            "sidebar.background": surface_low, "sidebar.foreground": foreground,
            "sidebar.accent.background": container, "sidebar.accent.foreground": on_container,
            "sidebar.border": outline_variant, "sidebar.primary.background": primary,
            "sidebar.primary.foreground": on_primary,
            "skeleton.background": muted, "slider.bar.background": primary, "slider.thumb.background": container,
            "success.background": success, "success.foreground": on_success,
            "success.hover.background": success_hover, "success.active.background": success_hover,
            "switch.background": outline_variant, "switch.thumb.background": surface_high,
            "tab.background": "#00000000", "tab.foreground": muted_fg,
            "tab.active.background": surface_high, "tab.active.foreground": foreground,
            "tab_bar.background": surface_low, "tab_bar.segmented.background": muted,
            "table.background": surface, "table.active.background": container, "table.active.border": primary,
            "table.even.background": surface_low, "table.head.background": surface_low,
            "table.head.foreground": muted_fg, "table.hover.background": muted, "table.row.border": outline_variant,
            "title_bar.background": surface_low, "title_bar.border": outline_variant,
            "status_bar.background": surface_low, "status_bar.border": outline_variant,
            "warning.background": warning, "warning.foreground": on_warning,
            "warning.hover.background": warning_hover, "warning.active.background": warning_hover,
            "overlay": overlay, "window.border": outline_variant,
            "base.red": danger, "base.red.light": danger_hover,
            "base.green": success, "base.green.light": success_hover,
            "base.blue": info, "base.blue.light": info_hover,
            "base.yellow": warning, "base.yellow.light": warning_hover,
            "base.magenta": primary, "base.magenta.light": primary_hover,
            "base.cyan": info, "base.cyan.light": info_hover
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::{ThemeConfig, ThemeSet};
    use std::collections::{HashMap, HashSet};

    fn parsed_themes() -> Vec<ThemeConfig> {
        serde_json::from_value::<ThemeSet>(theme_set_value())
            .unwrap()
            .themes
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
}
