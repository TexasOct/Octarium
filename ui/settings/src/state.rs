use octarium_domain::settings::{
    appearance::{AppearancePreference, ThemePreset},
    fonts::{FontPreferences, FontTarget},
    locale::LocalePreference,
    material::{MaterialIntensity, MaterialPreferences},
    shortcuts::{Platform, ShortcutPatch, ShortcutPreferences},
    syntax::SyntaxThemePreferences,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsPreferences {
    pub appearance: AppearancePreference,
    pub theme_preset: ThemePreset,
    pub fonts: FontPreferences,
    pub shortcuts: ShortcutPreferences,
    pub materials: MaterialPreferences,
    pub locale_override: Option<String>,
    pub syntax: SyntaxThemePreferences,
}

#[derive(Clone, Debug)]
pub enum SettingsIntent {
    Appearance(AppearancePreference),
    ThemePreset(ThemePreset),
    Font(FontTarget, Option<String>),
    TerminalFontSize(u8),
    ResetFonts,
    Shortcuts(ShortcutPatch),
    MaterialEnabled(bool),
    MaterialIntensity(MaterialIntensity),
    ResetMaterials,
    Locale(LocalePreference),
    SyntaxTheme { dark: bool, id: Option<String> },
}

/// Apply this snapshot to live UI and schedule through the existing writer.
#[derive(Clone, Debug)]
pub struct PreferenceChange {
    pub intent: SettingsIntent,
    pub preferences: SettingsPreferences,
}

#[derive(Default)]
pub struct SettingsState {
    preferences: SettingsPreferences,
    pending: PendingOverrides,
    pub error: Option<String>,
    closing: bool,
}

impl SettingsState {
    pub fn preferences(&self) -> &SettingsPreferences {
        &self.preferences
    }

    pub fn set_closing(&mut self, closing: bool) {
        self.closing = closing;
    }

    /// True once the surface began closing; selections are refused from then on.
    pub fn is_closing(&self) -> bool {
        self.closing
    }

    /// Early choices, including explicit System/inherit, win over late loads.
    pub fn adopt(&mut self, mut loaded: SettingsPreferences) {
        self.pending.merge(&mut loaded);
        self.preferences = loaded;
    }

    pub fn select(&mut self, intent: SettingsIntent) -> Option<PreferenceChange> {
        if self.closing {
            return None;
        }
        let mut preferences = self.preferences.clone();
        apply(&mut preferences, &intent);
        if !preferences.fonts.is_valid()
            || !preferences.syntax.is_valid()
            || preferences.shortcuts.validate(Platform::current()).is_err()
        {
            return None;
        }
        self.preferences = preferences.clone();
        self.pending.record(&intent, &preferences);
        Some(PreferenceChange {
            intent,
            preferences,
        })
    }

    pub fn save_failed(&mut self, error: String) {
        self.error = Some(error);
    }

    /// Clear any surface bootstrap/read error once validated hydration succeeds.
    pub fn clear_error(&mut self) {
        self.error = None;
    }
}

#[derive(Default)]
struct PendingOverrides {
    appearance: Option<AppearancePreference>,
    preset: Option<ThemePreset>,
    fonts: [Option<Option<String>>; 4],
    terminal_font_size: Option<Option<u8>>,
    reset_terminal_line_height: bool,
    shortcuts: ShortcutPatch,
    material_enabled: Option<bool>,
    material_intensity: Option<MaterialIntensity>,
    locale: Option<Option<String>>,
    syntax: [Option<Option<String>>; 2],
}

impl PendingOverrides {
    fn record(&mut self, intent: &SettingsIntent, preferences: &SettingsPreferences) {
        match intent {
            SettingsIntent::Appearance(value) => self.appearance = Some(*value),
            SettingsIntent::ThemePreset(value) => self.preset = Some(*value),
            SettingsIntent::Font(target, _) => {
                self.fonts[target.index()] =
                    Some(preferences.fonts.get(*target).map(str::to_owned));
            }
            SettingsIntent::TerminalFontSize(_) => {
                self.terminal_font_size = Some(preferences.fonts.terminal_font_size);
            }
            SettingsIntent::ResetFonts => {
                self.fonts = std::array::from_fn(|_| Some(None));
                self.terminal_font_size = Some(None);
                self.reset_terminal_line_height = true;
            }
            SettingsIntent::Shortcuts(patch) => self.shortcuts.extend(patch.clone()),
            SettingsIntent::MaterialEnabled(value) => self.material_enabled = Some(*value),
            SettingsIntent::MaterialIntensity(value) => self.material_intensity = Some(*value),
            SettingsIntent::ResetMaterials => {
                self.material_enabled = Some(preferences.materials.enabled);
                self.material_intensity = Some(preferences.materials.intensity);
            }
            SettingsIntent::Locale(_) => self.locale = Some(preferences.locale_override.clone()),
            SettingsIntent::SyntaxTheme { dark, id } => {
                self.syntax[usize::from(*dark)] = Some(id.clone())
            }
        }
    }

    fn merge(&self, preferences: &mut SettingsPreferences) {
        if let Some(size) = self.terminal_font_size {
            preferences.fonts.terminal_font_size = size;
        }
        if self.reset_terminal_line_height {
            preferences.fonts.terminal_line_height_scale = Default::default();
        }
        let mut shortcuts = preferences.shortcuts.clone();
        shortcuts.apply(&self.shortcuts);
        if shortcuts.validate(Platform::current()).is_ok() {
            preferences.shortcuts = shortcuts;
        }
        if let Some(value) = self.appearance {
            preferences.appearance = value;
        }
        if let Some(value) = self.preset {
            preferences.theme_preset = value;
        }
        if let Some(value) = self.material_enabled {
            preferences.materials.enabled = value;
        }
        if let Some(value) = self.material_intensity {
            preferences.materials.intensity = value;
        }
        for target in FontTarget::ALL {
            if let Some(value) = &self.fonts[target.index()] {
                preferences.fonts.set(target, value.clone());
            }
        }
        if let Some(value) = &self.locale {
            preferences.locale_override = value.clone();
        }
        if let Some(value) = &self.syntax[0] {
            preferences.syntax.light = value.clone();
        }
        if let Some(value) = &self.syntax[1] {
            preferences.syntax.dark = value.clone();
        }
    }
}

fn apply(preferences: &mut SettingsPreferences, intent: &SettingsIntent) {
    match intent {
        SettingsIntent::Appearance(value) => preferences.appearance = *value,
        SettingsIntent::ThemePreset(value) => preferences.theme_preset = *value,
        SettingsIntent::Font(target, family) => preferences.fonts.set(*target, family.clone()),
        SettingsIntent::TerminalFontSize(size) => {
            use octarium_domain::settings::fonts::{
                MAX_TERMINAL_FONT_SIZE, MIN_TERMINAL_FONT_SIZE,
            };
            preferences.fonts.terminal_font_size =
                Some((*size).clamp(MIN_TERMINAL_FONT_SIZE, MAX_TERMINAL_FONT_SIZE));
        }
        SettingsIntent::ResetFonts => preferences.fonts = FontPreferences::default(),
        SettingsIntent::Shortcuts(patch) => preferences.shortcuts.apply(patch),
        SettingsIntent::MaterialEnabled(value) => preferences.materials.enabled = *value,
        SettingsIntent::MaterialIntensity(value) => preferences.materials.intensity = *value,
        SettingsIntent::ResetMaterials => preferences.materials = MaterialPreferences::default(),
        SettingsIntent::Locale(value) => {
            preferences.locale_override = value.persisted_override().map(str::to_owned);
        }
        SettingsIntent::SyntaxTheme { dark, id } => {
            if *dark {
                preferences.syntax.dark = id.clone();
            } else {
                preferences.syntax.light = id.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests;
