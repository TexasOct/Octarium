//! Renderer-neutral preferences with application-owned persistence and fan-out.
mod state;

pub use state::{PreferenceChange, SettingsIntent, SettingsPreferences, SettingsState};

// Removed with the GPUI renderer (2026-11-09). The old desktop settings view is
// not retained; NSH owns the settings UI. Re-enabling a desktop page needs a new
// NSH-compatible view, not the retired GPUI source.
