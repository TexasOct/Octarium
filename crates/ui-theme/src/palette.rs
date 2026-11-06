use gpui_kit::component::ThemeMode;
use serde::Serialize;
use serde_json::Value;

use super::preset::{ThemePreset, ThemePresetExt};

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
// Containers are opaque sRGB mixes of primary over Quiet pane: 12% in light,
// 17% in dark. Foregrounds retain each preset's readable primary identity.
// The roles are precomputed and embedded; rendering never generates a palette.
pub(super) const PRESET_PALETTES: [PresetPalette; 8] = [
    PresetPalette {
        label: "Teal",
        seed: 0x006A6A,
        light: ["#006A6A", "#005D5D", "#004F50", "#DCEAEA", "#006A6A"],
        dark: [
            "#4FD8D8", "#6EE4E3", "#8AEEED", "#003737", "#233D41", "#4FD8D8",
        ],
    },
    PresetPalette {
        label: "Cyan",
        seed: 0x006781,
        light: ["#006781", "#005A72", "#004D62", "#DCE9ED", "#006781"],
        dark: [
            "#55D6F5", "#73E0FB", "#91E9FF", "#003543", "#243C46", "#55D6F5",
        ],
    },
    PresetPalette {
        label: "Blue",
        seed: 0x405F91,
        light: ["#405F91", "#345481", "#284873", "#E4E8EF", "#405F91"],
        dark: [
            "#AAC7FF", "#BDD3FF", "#D0DEFF", "#0A305F", "#323A48", "#AAC7FF",
        ],
    },
    PresetPalette {
        label: "Indigo",
        seed: 0x505F79,
        light: ["#505F79", "#44536C", "#38475F", "#E6E8EC", "#505F79"],
        dark: [
            "#B9C7E4", "#C8D3EB", "#D6DFF1", "#223147", "#353A43", "#B9C7E4",
        ],
    },
    PresetPalette {
        label: "Violet",
        seed: 0x6750A4,
        light: ["#6750A4", "#5B4597", "#4F378A", "#E8E6F1", "#6750A4"],
        dark: [
            "#CFBCFF", "#DAC9FF", "#E5D6FF", "#381E72", "#393848", "#CFBCFF",
        ],
    },
    PresetPalette {
        label: "Rose",
        seed: 0x8C4A60,
        light: ["#8C4A60", "#7D3F54", "#703448", "#EDE6E9", "#8C4A60"],
        dark: [
            "#FFB0CB", "#FFC1D2", "#FFD0DD", "#541D32", "#41363F", "#FFB0CB",
        ],
    },
    PresetPalette {
        label: "Amber",
        seed: 0x8B5000,
        light: ["#8B5000", "#7B4600", "#693C00", "#EDE6DE", "#8B5000"],
        dark: [
            "#FFB86E", "#FFC685", "#FFD39D", "#4A2800", "#41372F", "#FFB86E",
        ],
    },
    PresetPalette {
        label: "Green",
        seed: 0x386A20,
        light: ["#386A20", "#2E5E17", "#25520F", "#E3EAE2", "#386A20"],
        dark: [
            "#9CD67D", "#ADE18E", "#BEEBA0", "#143800", "#303C31", "#9CD67D",
        ],
    },
];

pub(super) fn theme_set_value() -> Value {
    serde_json::to_value(theme_set_wire()).expect("Octarium themes serialize")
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
        name: "Octarium Material 3",
        author: "Octarium",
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
            "#121418", // canvas
            "#E4E8EF", // text
            "#171A1F", // sidebar
            "#1A1D22", // pane
            "#1E2126", // chrome
            "#1F232A", // inset
            "#A9B2C1", // supporting text
            "#353C46", // line
            "#2B3139", // soft line
            "#B1CCCA",
            "#C0DAD8",
            "#1C3534",
            "#8FC8AA",
            "#ADE3B6",
            "#00391A",
            "#F3C04E",
            "#FFD069",
            "#402D00",
            "#E4A09D",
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
            "#E5E9EF", // canvas
            "#252A32", // text
            "#F1F3F5", // sidebar
            "#FAFBFC", // pane
            "#F5F6F8", // chrome
            "#F1F3F6", // inset
            "#5C6573", // supporting text
            "#D5DAE1", // line
            "#E4E8ED", // soft line
            "#4A635D",
            "#3D5651",
            "#FFFFFF",
            "#306E55", // Quiet green darkened for readable composited status chips
            "#0A5D25",
            "#FFFFFF",
            "#795900",
            "#694D00",
            "#FFFFFF",
            "#A44145",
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

    let (raised, hover) = if dark {
        ("#282D35", "#303640")
    } else {
        ("#EBEDF1", "#E4E7EC")
    };

    ThemeConfigWire {
        name,
        mode: mode.name(),
        font_size: f64::from(crate::typography::DEFAULT_INTERFACE_REM.as_f32()),
        mono_font_size: 12.0,
        radius: 6,
        radius_lg: 12,
        shadow: false,
        colors: ThemeColorsWire {
            background,
            foreground,
            border: outline,
            accent__background: container,
            accent__foreground: on_container,
            accordion__background: surface,
            button__background: muted,
            button__foreground: foreground,
            button__hover__background: hover,
            button__active__background: raised,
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
            list__hover__background: hover,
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
            scrollbar__background: surface,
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
            tab__background: surface_high,
            tab__foreground: muted_fg,
            tab__active__background: raised,
            tab__active__foreground: foreground,
            tab_bar__background: surface_high,
            tab_bar__segmented__background: muted,
            table__background: surface,
            table__active__background: container,
            table__active__border: primary,
            table__even__background: surface_low,
            table__head__background: surface_low,
            table__head__foreground: muted_fg,
            table__hover__background: hover,
            table__row__border: outline_variant,
            title_bar__background: surface_high,
            title_bar__border: outline_variant,
            status_bar__background: surface_high,
            status_bar__border: outline_variant,
            warning__background: warning,
            warning__foreground: on_warning,
            warning__hover__background: warning_hover,
            warning__active__background: warning_hover,
            overlay,
            window__border: outline,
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
mod tests;
