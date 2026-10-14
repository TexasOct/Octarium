use super::preset::{ThemePreset, ThemePresetExt};
use gpui_kit::component::ThemeMode;
use serde::Serialize;
use serde_json::Value;

/// The fixed embedded theme-set schema. Optional GPUI fields are omitted.
#[derive(Serialize)]
pub struct ThemeSetWire {
    pub(super) name: &'static str,
    pub(super) author: &'static str,
    pub(super) themes: Vec<ThemeConfigWire>,
}

/// One embedded light or dark configuration using GPUI's literal JSON keys.
#[derive(Serialize)]
pub struct ThemeConfigWire {
    pub(super) name: String,
    pub(super) mode: &'static str,
    #[serde(rename = "font.size")]
    pub(super) font_size: f64,
    #[serde(rename = "mono_font.size")]
    pub(super) mono_font_size: f64,
    pub(super) radius: u32,
    #[serde(rename = "radius.lg")]
    pub(super) radius_lg: u32,
    pub(super) shadow: bool,
    pub(super) colors: ThemeColorsWire,
}

// Double underscores separate dotted wire segments; single underscores stay
// inside compound names such as drop_target and tab_bar. Keys are computed in
// const evaluation, so serialization uses static strings without allocation.
const fn color_key_len(identifier: &str) -> usize {
    let bytes = identifier.as_bytes();
    let mut input = 0;
    let mut length = 0;
    while input < bytes.len() {
        if bytes[input] == b'_' && input + 1 < bytes.len() && bytes[input + 1] == b'_' {
            input += 2;
        } else {
            input += 1;
        }
        length += 1;
    }
    length
}

const fn color_key_bytes<const N: usize>(identifier: &str) -> [u8; N] {
    let bytes = identifier.as_bytes();
    let mut key = [0; N];
    let mut input = 0;
    let mut output = 0;
    while input < bytes.len() {
        if bytes[input] == b'_' && input + 1 < bytes.len() && bytes[input + 1] == b'_' {
            key[output] = b'.';
            input += 2;
        } else {
            key[output] = bytes[input];
            input += 1;
        }
        output += 1;
    }
    assert!(output == N, "color key length must match its static buffer");
    key
}

macro_rules! theme_colors_schema {
    ($($field:ident),* $(,)?) => {
        /// The fixed Material role mapping serialized for GPUI components.
        #[allow(non_snake_case, reason = "double underscores encode dotted wire segments")]
        pub struct ThemeColorsWire {
            $(pub(super) $field: &'static str,)*
        }

        impl Serialize for ThemeColorsWire {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                use serde::ser::SerializeStruct;
                let mut colors = serializer.serialize_struct(
                    "ThemeColorsWire", [$(stringify!($field)),*].len(),
                )?;
                $({
                    const BYTES: [u8; color_key_len(stringify!($field))] =
                        color_key_bytes(stringify!($field));
                    const KEY: &str = match std::str::from_utf8(&BYTES) {
                        Ok(key) => key,
                        Err(_) => panic!("color identifiers must produce UTF-8 keys"),
                    };
                    colors.serialize_field(KEY, &self.$field)?;
                })*
                colors.end()
            }
        }
    };
}

theme_colors_schema! {
    background,
    foreground,
    border,
    accent__background,
    accent__foreground,
    accordion__background,
    button__background,
    button__foreground,
    button__hover__background,
    button__active__background,
    button__primary__background,
    button__primary__foreground,
    button__primary__hover__background,
    button__primary__active__background,
    button__secondary__background,
    button__secondary__foreground,
    button__secondary__hover__background,
    button__secondary__active__background,
    button__success__background,
    button__success__foreground,
    button__success__hover__background,
    button__success__active__background,
    button__warning__background,
    button__warning__foreground,
    button__warning__hover__background,
    button__warning__active__background,
    button__danger__background,
    button__danger__foreground,
    button__danger__hover__background,
    button__danger__active__background,
    button__info__background,
    button__info__foreground,
    button__info__hover__background,
    button__info__active__background,
    caret,
    danger__background,
    danger__foreground,
    danger__hover__background,
    danger__active__background,
    drag__border,
    drop_target__background,
    group_box__background,
    group_box__foreground,
    info__background,
    info__foreground,
    info__hover__background,
    info__active__background,
    input__border,
    link__foreground,
    link__hover__foreground,
    link__active__foreground,
    list__background,
    list__active__background,
    list__active__border,
    list__even__background,
    list__head__background,
    list__hover__background,
    muted__background,
    muted__foreground,
    popover__background,
    popover__foreground,
    primary__background,
    primary__foreground,
    primary__hover__background,
    primary__active__background,
    progress_bar__background,
    ring,
    scrollbar__background,
    scrollbar__thumb__background,
    scrollbar__thumb__hover__background,
    secondary__background,
    secondary__foreground,
    secondary__hover__background,
    secondary__active__background,
    selection__background,
    sidebar__background,
    sidebar__foreground,
    sidebar__accent__background,
    sidebar__accent__foreground,
    sidebar__border,
    sidebar__primary__background,
    sidebar__primary__foreground,
    skeleton__background,
    slider__bar__background,
    slider__thumb__background,
    success__background,
    success__foreground,
    success__hover__background,
    success__active__background,
    switch__background,
    switch__thumb__background,
    tab__background,
    tab__foreground,
    tab__active__background,
    tab__active__foreground,
    tab_bar__background,
    tab_bar__segmented__background,
    table__background,
    table__active__background,
    table__active__border,
    table__even__background,
    table__head__background,
    table__head__foreground,
    table__hover__background,
    table__row__border,
    title_bar__background,
    title_bar__border,
    status_bar__background,
    status_bar__border,
    warning__background,
    warning__foreground,
    warning__hover__background,
    warning__active__background,
    overlay,
    window__border,
    base__red,
    base__red__light,
    base__green,
    base__green__light,
    base__blue,
    base__blue__light,
    base__yellow,
    base__yellow__light,
    base__magenta,
    base__magenta__light,
    base__cyan,
    base__cyan__light,
}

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
    serde_json::to_value(theme_set_wire()).expect("MiniPi themes serialize")
}

/// Build the embedded presets in their stable light-then-dark order.
pub fn theme_set_wire() -> ThemeSetWire {
    let themes: Vec<_> = ThemePreset::ALL
        .into_iter()
        .flat_map(|preset| {
            [
                theme_config_wire(preset, ThemeMode::Light),
                theme_config_wire(preset, ThemeMode::Dark),
            ]
        })
        .collect();
    ThemeSetWire {
        name: "MiniPi Material 3",
        author: "MiniPi",
        themes,
    }
}

fn theme_config_wire(preset: ThemePreset, mode: ThemeMode) -> ThemeConfigWire {
    let palette = super::preset::palette(preset);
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

    ThemeConfigWire {
        name,
        mode: mode.name(),
        font_size: 14.0,
        mono_font_size: 12.0,
        radius: 8,
        radius_lg: 16,
        shadow: true,
        colors: ThemeColorsWire {
            background,
            foreground,
            border: outline,
            accent__background: container,
            accent__foreground: on_container,
            accordion__background: surface,
            button__background: surface_high,
            button__foreground: foreground,
            button__hover__background: container,
            button__active__background: muted,
            button__primary__background: primary,
            button__primary__foreground: on_primary,
            button__primary__hover__background: primary_hover,
            button__primary__active__background: primary_active,
            button__secondary__background: secondary,
            button__secondary__foreground: on_secondary,
            button__secondary__hover__background: secondary_hover,
            button__secondary__active__background: secondary_hover,
            button__success__background: success,
            button__success__foreground: on_success,
            button__success__hover__background: success_hover,
            button__success__active__background: success_hover,
            button__warning__background: warning,
            button__warning__foreground: on_warning,
            button__warning__hover__background: warning_hover,
            button__warning__active__background: warning_hover,
            button__danger__background: danger,
            button__danger__foreground: on_danger,
            button__danger__hover__background: danger_hover,
            button__danger__active__background: danger_hover,
            button__info__background: info,
            button__info__foreground: on_info,
            button__info__hover__background: info_hover,
            button__info__active__background: info_hover,
            caret: primary,
            danger__background: danger,
            danger__foreground: on_danger,
            danger__hover__background: danger_hover,
            danger__active__background: danger_hover,
            drag__border: primary,
            drop_target__background: container,
            group_box__background: surface,
            group_box__foreground: foreground,
            info__background: info,
            info__foreground: on_info,
            info__hover__background: info_hover,
            info__active__background: info_hover,
            input__border: outline,
            link__foreground: primary,
            link__hover__foreground: primary_hover,
            link__active__foreground: primary_active,
            list__background: surface,
            list__active__background: container,
            list__active__border: primary,
            list__even__background: surface_low,
            list__head__background: surface_low,
            list__hover__background: muted,
            muted__background: muted,
            muted__foreground: muted_fg,
            popover__background: surface_high,
            popover__foreground: foreground,
            primary__background: primary,
            primary__foreground: on_primary,
            primary__hover__background: primary_hover,
            primary__active__background: primary_active,
            progress_bar__background: primary,
            ring: primary,
            scrollbar__background: "#00000000",
            scrollbar__thumb__background: scrollbar,
            scrollbar__thumb__hover__background: scrollbar_hover,
            secondary__background: secondary,
            secondary__foreground: foreground,
            secondary__hover__background: secondary_hover,
            secondary__active__background: secondary_hover,
            selection__background: container,
            sidebar__background: surface_low,
            sidebar__foreground: foreground,
            sidebar__accent__background: container,
            sidebar__accent__foreground: on_container,
            sidebar__border: outline_variant,
            sidebar__primary__background: primary,
            sidebar__primary__foreground: on_primary,
            skeleton__background: muted,
            slider__bar__background: primary,
            slider__thumb__background: container,
            success__background: success,
            success__foreground: on_success,
            success__hover__background: success_hover,
            success__active__background: success_hover,
            switch__background: outline_variant,
            switch__thumb__background: surface_high,
            tab__background: "#00000000",
            tab__foreground: muted_fg,
            tab__active__background: surface_high,
            tab__active__foreground: foreground,
            tab_bar__background: surface_low,
            tab_bar__segmented__background: muted,
            table__background: surface,
            table__active__background: container,
            table__active__border: primary,
            table__even__background: surface_low,
            table__head__background: surface_low,
            table__head__foreground: muted_fg,
            table__hover__background: muted,
            table__row__border: outline_variant,
            title_bar__background: surface_low,
            title_bar__border: outline_variant,
            status_bar__background: surface_low,
            status_bar__border: outline_variant,
            warning__background: warning,
            warning__foreground: on_warning,
            warning__hover__background: warning_hover,
            warning__active__background: warning_hover,
            overlay,
            window__border: outline_variant,
            base__red: danger,
            base__red__light: danger_hover,
            base__green: success,
            base__green__light: success_hover,
            base__blue: info,
            base__blue__light: info_hover,
            base__yellow: warning,
            base__yellow__light: warning_hover,
            base__magenta: primary,
            base__magenta__light: primary_hover,
            base__cyan: info,
            base__cyan__light: info_hover,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{color_key_bytes, color_key_len, theme_set_value};
    use crate::theme::preset::{ThemePreset, ThemePresetExt};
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
    fn wire_matches_prior_sixteen_theme_output() {
        // FNV-1a snapshots of the complete Value JSON captured before removing
        // literal schema keys. Separate per-theme snapshots identify a failing
        // configuration; the set snapshot also covers metadata and ordering.
        fn fingerprint(value: &serde_json::Value) -> u64 {
            serde_json::to_string(value)
                .unwrap()
                .bytes()
                .fold(0xcbf29ce484222325, |hash, byte| {
                    (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
                })
        }
        let expected = [
            0xc7567695cb67b0dd, // Teal Light
            0x68e100889df15713, // Teal Dark
            0x5e9a8de5ee062bd9, // Cyan Light
            0x55bdabbe0e9c73df, // Cyan Dark
            0xfd1fe54e382563b0, // Blue Light
            0xc518e64de5457aff, // Blue Dark
            0x6310c167b19d289b, // Indigo Light
            0x7d7aa1234b1ee947, // Indigo Dark
            0x1f258c7791da7dda, // Violet Light
            0xf88ca6eb28e3458e, // Violet Dark
            0x6c965dccf4a0c51f, // Rose Light
            0x61764033b89b627b, // Rose Dark
            0x5fb4c5f5e0a4dca0, // Amber Light
            0x800f3f009da0da59, // Amber Dark
            0x2d55a183a2ac06f9, // Green Light
            0x796aeed129fa85bf, // Green Dark
        ];
        let raw = theme_set_value();
        let themes = raw["themes"].as_array().unwrap();
        assert_eq!(themes.len(), expected.len());
        for (theme, expected) in themes.iter().zip(expected) {
            assert_eq!(fingerprint(theme), expected, "{}", theme["name"]);
        }
        assert_eq!(fingerprint(&raw), 0xc75c104f8fc18bc7);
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
                assert_eq!(value["radius.lg"].as_u64(), Some(16));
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
                assert_eq!(config.radius_lg, Some(16));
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
}
