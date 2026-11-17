//! Window-scoped accent projection. Preference authority stays with Settings;
//! bindings retain their native nodes when the selected palette changes.
use std::rc::Rc;

use nsh_core::{
    element::{IntoReactive, Reactive},
    prelude::*,
};
use octarium_domain::settings::appearance::ThemePreset;

use crate::design::{ColorPair, ColorRole};

#[derive(Clone, Copy)]
struct AccentPreset(Memo<ThemePreset>);

/// Install the effective preference for this owner and its descendants, and
/// keep framework token controls on the same palette as explicit role colors.
/// Call once at the shell root, before constructing any styled descendants.
pub fn install_preset(preset: Memo<ThemePreset>) {
    provide_context(AccentPreset(preset));
    effect(move || nsh_core::element::set_tokens(super::tokens_for_preset(Some(preset.get()))));
}

/// A semantic color binding, resolved against the nearest shell's preset.
/// Direct setters and closures both subscribe without remounting their owners.
#[derive(Clone, Copy, Debug)]
pub struct RoleColor {
    role: ColorRole,
    opacity: f32,
}

impl RoleColor {
    pub(super) fn new(role: ColorRole) -> Self {
        Self { role, opacity: 1.0 }
    }

    pub fn opacity(mut self, factor: f32) -> Self {
        self.opacity *= factor;
        self
    }

    fn resolve(self, preset: Option<ThemePreset>) -> AdaptiveColor {
        let pair = pair(self.role, preset);
        AdaptiveColor::rgb(pair.light, pair.dark).opacity(self.opacity)
    }
}

impl IntoReactive<AdaptiveColor> for RoleColor {
    fn into_reactive(self) -> Reactive<AdaptiveColor> {
        match use_context::<AccentPreset>() {
            Some(preset) => Reactive::Bound(Rc::new(move || self.resolve(Some(preset.0.get())))),
            None => Reactive::Static(self.resolve(None)),
        }
    }
}

// NSH's closure blanket implementation converts the returned value during
// tracked evaluation on the engine; this is a snapshot only outside a binding.
impl From<RoleColor> for AdaptiveColor {
    fn from(color: RoleColor) -> Self {
        color.resolve(use_context::<AccentPreset>().map(|preset| preset.0.get()))
    }
}

pub(super) fn pair(role: ColorRole, preset: Option<ThemePreset>) -> ColorPair {
    let fallback = crate::design::color(role);
    let Some(preset) = preset else {
        return fallback;
    };
    let palette = preset.palette();
    let (light, dark) = match role {
        ColorRole::Accent | ColorRole::SelectionBorder | ColorRole::Focus => {
            (palette.light[0], palette.dark[0])
        }
        ColorRole::AccentHover => (palette.light[1], palette.dark[1]),
        ColorRole::OnAccent => {
            return ColorPair {
                light: fallback.light,
                dark: rgb(palette.dark[3]),
            };
        }
        ColorRole::Selection => (palette.light[3], palette.dark[4]),
        _ => return fallback,
    };
    ColorPair {
        light: rgb(light),
        dark: rgb(dark),
    }
}

fn rgb(hex: &str) -> u32 {
    u32::from_str_radix(&hex[1..], 16).expect("embedded preset colors are six-digit RGB")
}
