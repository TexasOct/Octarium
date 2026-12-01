//! Storage-agnostic port for client preference hydration and debounced writes.
//!
//! UI settings schedules preference mutations and tracks category receipts
//! through this trait without depending on `octarium-store`.

use std::time::Instant;

use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::settings::{
    appearance::{AppearancePreference, ThemePreset},
    file_tree::FileTreePreferences,
    fonts::FontPreferences,
    material::MaterialPreferences,
    shortcuts::ShortcutPatch,
    syntax::SyntaxThemePatch,
};
use tokio::runtime::Handle;

use crate::SettingsPreferences;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalNavigation {
    pub active_workspace: Option<WorkspaceKey>,
    pub available_backends: Vec<BackendId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoadedPreferences {
    pub backend: BackendId,
    pub settings: SettingsPreferences,
    pub file_tree: FileTreePreferences,
    pub navigation: LocalNavigation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreferenceAppearance {
    pub appearance: AppearancePreference,
    pub theme_preset: ThemePreset,
    pub locale_override: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriterEvent {
    Persisted { revision: u64 },
    Failed { revision: u64, error: String },
}

impl WriterEvent {
    pub fn revision(&self) -> u64 {
        match self {
            Self::Persisted { revision } | Self::Failed { revision, .. } => *revision,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FinalizeOutcome {
    Persisted,
    Failed { error: String },
    TimedOut,
}

pub trait PreferenceFlushReceiptPort: Send {
    fn revision(&self) -> u64;
    fn try_poll(&mut self) -> Option<Result<u64, String>>;
}

pub trait PreferenceFinalizationPort: Send {
    fn subscribe_wake(&self) -> Option<tokio::sync::watch::Receiver<u64>>;
    fn retirement_complete(&self) -> bool;
    fn poll(&mut self) -> Option<FinalizeOutcome>;
}

pub trait PreferenceCoordinatorPort: Send {
    type FlushReceipt: PreferenceFlushReceiptPort;
    type Finalization: PreferenceFinalizationPort;

    fn subscribe_wake(&self) -> tokio::sync::watch::Receiver<u64>;
    fn schedule_preferences(&mut self, preferences: PreferenceAppearance) -> Result<u64, String>;
    fn schedule_fonts(&mut self, fonts: FontPreferences) -> Result<u64, String>;
    fn schedule_materials(&mut self, materials: MaterialPreferences) -> Result<u64, String>;
    fn schedule_syntax_theme(&mut self, patch: SyntaxThemePatch) -> Result<u64, String>;
    fn schedule_shortcut_patch(&mut self, patch: ShortcutPatch) -> Result<u64, String>;
    fn schedule_file_tree(&mut self, preferences: FileTreePreferences) -> Result<u64, String>;
    fn schedule_active_workspace(&mut self, key: WorkspaceKey) -> Result<u64, String>;
    fn begin_flush(&mut self) -> Result<Self::FlushReceipt, String>;
    fn try_recv(&mut self) -> Option<WriterEvent>;
    fn begin_finalization(self, deadline: Instant) -> Self::Finalization;
}

pub trait PreferenceStorePort: Send + 'static {
    type Coordinator: PreferenceCoordinatorPort;

    fn load(&self) -> Result<LoadedPreferences, String>;
    fn into_coordinator(self, runtime: &Handle) -> Self::Coordinator;
}

#[cfg(test)]
mod test_store_adapter {
    use octarium_store::persistence::{
        ClientFlushReceipt, ClientPreferenceCoordinator, ClientPreferenceFinalization,
        ClientPreferenceFinalizeOutcome, ClientPreferenceStore, ClientPreferences,
        PersistenceEvent,
    };

    use super::*;

    impl PreferenceFlushReceiptPort for ClientFlushReceipt {
        fn revision(&self) -> u64 {
            ClientFlushReceipt::revision(self)
        }

        fn try_poll(&mut self) -> Option<Result<u64, String>> {
            ClientFlushReceipt::try_poll(self)
        }
    }

    impl PreferenceFinalizationPort for ClientPreferenceFinalization {
        fn subscribe_wake(&self) -> Option<tokio::sync::watch::Receiver<u64>> {
            ClientPreferenceFinalization::subscribe_wake(self)
        }

        fn retirement_complete(&self) -> bool {
            ClientPreferenceFinalization::retirement_complete(self)
        }

        fn poll(&mut self) -> Option<FinalizeOutcome> {
            ClientPreferenceFinalization::poll(self).map(|outcome| match outcome {
                ClientPreferenceFinalizeOutcome::Persisted { .. } => FinalizeOutcome::Persisted,
                ClientPreferenceFinalizeOutcome::Failed { error } => {
                    FinalizeOutcome::Failed { error }
                }
                ClientPreferenceFinalizeOutcome::TimedOut => FinalizeOutcome::TimedOut,
            })
        }
    }

    impl PreferenceCoordinatorPort for ClientPreferenceCoordinator {
        type FlushReceipt = ClientFlushReceipt;
        type Finalization = ClientPreferenceFinalization;

        fn subscribe_wake(&self) -> tokio::sync::watch::Receiver<u64> {
            ClientPreferenceCoordinator::subscribe_wake(self)
        }

        fn schedule_preferences(
            &mut self,
            preferences: PreferenceAppearance,
        ) -> Result<u64, String> {
            ClientPreferenceCoordinator::schedule(
                self,
                ClientPreferences::new(
                    preferences.appearance,
                    preferences.theme_preset,
                    preferences.locale_override,
                ),
            )
        }

        fn schedule_fonts(&mut self, fonts: FontPreferences) -> Result<u64, String> {
            ClientPreferenceCoordinator::schedule_fonts(self, fonts)
        }

        fn schedule_materials(&mut self, materials: MaterialPreferences) -> Result<u64, String> {
            ClientPreferenceCoordinator::schedule_materials(self, materials)
        }

        fn schedule_syntax_theme(&mut self, patch: SyntaxThemePatch) -> Result<u64, String> {
            ClientPreferenceCoordinator::schedule_syntax_theme(self, patch)
        }

        fn schedule_shortcut_patch(&mut self, patch: ShortcutPatch) -> Result<u64, String> {
            ClientPreferenceCoordinator::schedule_shortcut_patch(self, patch)
        }

        fn schedule_file_tree(&mut self, preferences: FileTreePreferences) -> Result<u64, String> {
            ClientPreferenceCoordinator::schedule_file_tree(self, preferences)
        }

        fn schedule_active_workspace(&mut self, key: WorkspaceKey) -> Result<u64, String> {
            ClientPreferenceCoordinator::schedule_active_workspace(self, key)
        }

        fn begin_flush(&mut self) -> Result<Self::FlushReceipt, String> {
            ClientPreferenceCoordinator::begin_flush(self)
        }

        fn try_recv(&mut self) -> Option<WriterEvent> {
            ClientPreferenceCoordinator::try_recv(self).map(|event| match event {
                PersistenceEvent::Persisted { revision, .. } => WriterEvent::Persisted { revision },
                PersistenceEvent::Failed {
                    revision, error, ..
                } => WriterEvent::Failed { revision, error },
            })
        }

        fn begin_finalization(self, deadline: Instant) -> Self::Finalization {
            ClientPreferenceCoordinator::begin_finalization(self, deadline)
        }
    }

    impl PreferenceStorePort for ClientPreferenceStore {
        type Coordinator = ClientPreferenceCoordinator;

        fn load(&self) -> Result<LoadedPreferences, String> {
            let backend = self.backend_id().map_err(|error| error.to_string())?;
            let document = self.load_document().map_err(|error| error.to_string())?;
            Ok(LoadedPreferences {
                backend,
                settings: SettingsPreferences {
                    appearance: document.appearance,
                    theme_preset: document.theme_preset,
                    locale_override: document.locale_override,
                    fonts: document.fonts,
                    shortcuts: document.shortcuts,
                    materials: document.materials,
                    syntax: document.syntax_themes,
                },
                file_tree: document.file_tree,
                navigation: LocalNavigation {
                    active_workspace: document.active_workspace,
                    available_backends: document
                        .backends
                        .into_iter()
                        .map(|entry| entry.backend_id)
                        .collect(),
                },
            })
        }

        fn into_coordinator(self, runtime: &Handle) -> Self::Coordinator {
            ClientPreferenceCoordinator::new_on(self, runtime)
        }
    }
}
