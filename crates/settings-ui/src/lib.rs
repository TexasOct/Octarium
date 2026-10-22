//! Retained desktop preferences with application-owned persistence and fan-out.
mod state;
mod view;
pub use state::{PreferenceChange, SettingsIntent, SettingsPreferences, SettingsState};
pub use view::{SettingsPage, SettingsView};
