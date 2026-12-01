//! App-owned preference bootstrap and document decoding. Call only on a worker:
//! remote import, registry validation and file identity resolution can block.
//! IPC owns remote adaptation; this module chooses the local store and seed policy.
use std::{path::Path, time::Instant};

use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::settings::{
    file_tree::FileTreePreferences, fonts::FontPreferences, material::MaterialPreferences,
    shortcuts::ShortcutPatch, syntax::SyntaxThemePatch,
};
use octarium_store::persistence::{
    ClientFlushReceipt, ClientPreferenceCoordinator, ClientPreferenceFinalization,
    ClientPreferenceFinalizeOutcome, ClientPreferenceStore, ClientPreferences, ClientStateV4,
    PersistenceEvent,
};
use octarium_ui_settings::preferences::{
    FinalizeOutcome, LoadedPreferences, LocalNavigation, PreferenceAppearance,
    PreferenceCoordinatorPort, PreferenceFinalizationPort, PreferenceFlushReceiptPort,
    PreferenceStorePort, WriterEvent,
};

use crate::ClientControl;

#[derive(Clone)]
pub(crate) struct ClientPreferencePort(pub(crate) ClientPreferenceStore);

pub(crate) struct ClientFlushReceiptPort(ClientFlushReceipt);
pub(crate) struct ClientFinalizationPort(ClientPreferenceFinalization);
pub(crate) struct ClientCoordinatorPort(ClientPreferenceCoordinator);

impl PreferenceFlushReceiptPort for ClientFlushReceiptPort {
    fn revision(&self) -> u64 {
        self.0.revision()
    }

    fn try_poll(&mut self) -> Option<Result<u64, String>> {
        self.0.try_poll()
    }
}

impl PreferenceFinalizationPort for ClientFinalizationPort {
    fn subscribe_wake(&self) -> Option<tokio::sync::watch::Receiver<u64>> {
        self.0.subscribe_wake()
    }

    fn retirement_complete(&self) -> bool {
        self.0.retirement_complete()
    }

    fn poll(&mut self) -> Option<FinalizeOutcome> {
        self.0.poll().map(|outcome| match outcome {
            ClientPreferenceFinalizeOutcome::Persisted { .. } => FinalizeOutcome::Persisted,
            ClientPreferenceFinalizeOutcome::Failed { error } => FinalizeOutcome::Failed { error },
            ClientPreferenceFinalizeOutcome::TimedOut => FinalizeOutcome::TimedOut,
        })
    }
}

impl PreferenceCoordinatorPort for ClientCoordinatorPort {
    type FlushReceipt = ClientFlushReceiptPort;
    type Finalization = ClientFinalizationPort;

    fn subscribe_wake(&self) -> tokio::sync::watch::Receiver<u64> {
        self.0.subscribe_wake()
    }

    fn schedule_preferences(&mut self, preferences: PreferenceAppearance) -> Result<u64, String> {
        self.0.schedule(ClientPreferences::new(
            preferences.appearance,
            preferences.theme_preset,
            preferences.locale_override,
        ))
    }

    fn schedule_fonts(&mut self, fonts: FontPreferences) -> Result<u64, String> {
        self.0.schedule_fonts(fonts)
    }

    fn schedule_materials(&mut self, materials: MaterialPreferences) -> Result<u64, String> {
        self.0.schedule_materials(materials)
    }

    fn schedule_syntax_theme(&mut self, patch: SyntaxThemePatch) -> Result<u64, String> {
        self.0.schedule_syntax_theme(patch)
    }

    fn schedule_shortcut_patch(&mut self, patch: ShortcutPatch) -> Result<u64, String> {
        self.0.schedule_shortcut_patch(patch)
    }

    fn schedule_file_tree(&mut self, preferences: FileTreePreferences) -> Result<u64, String> {
        self.0.schedule_file_tree(preferences)
    }

    fn schedule_active_workspace(&mut self, key: WorkspaceKey) -> Result<u64, String> {
        self.0.schedule_active_workspace(key)
    }

    fn begin_flush(&mut self) -> Result<Self::FlushReceipt, String> {
        self.0.begin_flush().map(ClientFlushReceiptPort)
    }

    fn try_recv(&mut self) -> Option<WriterEvent> {
        self.0.try_recv().map(|event| match event {
            PersistenceEvent::Persisted { revision, .. } => WriterEvent::Persisted { revision },
            PersistenceEvent::Failed {
                revision, error, ..
            } => WriterEvent::Failed { revision, error },
        })
    }

    fn begin_finalization(self, deadline: Instant) -> Self::Finalization {
        ClientFinalizationPort(self.0.begin_finalization(deadline))
    }
}

impl PreferenceStorePort for ClientPreferencePort {
    type Coordinator = ClientCoordinatorPort;

    fn load(&self) -> Result<LoadedPreferences, String> {
        let backend = self.0.backend_id().map_err(|error| error.to_string())?;
        let document = self.0.load_document().map_err(|error| error.to_string())?;
        Ok(LoadedPreferences {
            backend,
            settings: octarium_ui_settings::SettingsPreferences {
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

    fn into_coordinator(self, runtime: &tokio::runtime::Handle) -> Self::Coordinator {
        ClientCoordinatorPort(ClientPreferenceCoordinator::new_on(self.0, runtime))
    }
}

pub(crate) fn client_directory() -> std::path::PathBuf {
    octarium_paths::UserPaths::discover().client().to_path_buf()
}

/// Read-only local settings bootstrap. No daemon identity, registry or live
/// workspace authority is needed for these client-global fields.
pub(crate) fn load_local_preferences(
    directory: &Path,
) -> Result<octarium_ui_settings::SettingsPreferences, String> {
    let document =
        ClientPreferenceStore::read_local_document(&directory.join("client-state-v4.json"))
            .map_err(|error| error.to_string())?;
    Ok(document.map_or_else(Default::default, |document| {
        octarium_ui_settings::SettingsPreferences {
            appearance: document.appearance,
            theme_preset: document.theme_preset,
            locale_override: document.locale_override,
            fonts: document.fonts,
            shortcuts: document.shortcuts,
            materials: document.materials,
            syntax: document.syntax_themes,
        }
    }))
}

/// The opener Settings runs on the shared blocking executor: connect
/// this profile, resolve its Backend and open the one remote preference store.
/// Settings never connects by itself; it only receives this.
pub(crate) fn open_profile_preferences(
    profile: crate::management::LocalProfile,
    directory: std::path::PathBuf,
) -> impl FnMut() -> Result<ClientPreferencePort, String> + Send + 'static {
    move || {
        let control = ClientControl::connect_profile(
            profile.clone(),
            "octarium-ui",
            env!("CARGO_PKG_VERSION"),
        )
        .map_err(|e| e.to_string())?;
        let backend = control
            .daemon_service_id()
            .map_err(|e| e.to_string())?
            .backend;
        open_remote_preferences(&control, &directory, backend).map(ClientPreferencePort)
    }
}

pub(crate) fn open_remote_preferences(
    control: &ClientControl,
    directory: &Path,
    backend_id: BackendId,
) -> Result<ClientPreferenceStore, String> {
    let document_path = directory.join("client-state-v4.json");
    let seed = if document_path.try_exists().map_err(|e| e.to_string())? {
        None
    } else {
        let bytes = control
            .client_import(&backend_id)
            .map_err(|e| e.to_string())?;
        Some(decode_import(&bytes)?)
    };
    build_remote_preference_store(control, document_path, backend_id, seed)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) async fn fetch_remote_preference_seed_async(
    control: &ClientControl,
    directory: &Path,
    backend_id: &BackendId,
) -> Result<Option<ClientStateV4>, String> {
    let document_path = directory.join("client-state-v4.json");
    if document_path.try_exists().map_err(|e| e.to_string())? {
        Ok(None)
    } else {
        let bytes = control
            .client_import_async(backend_id)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Some(decode_import(&bytes)?))
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) fn open_remote_preferences_with_seed(
    control: &ClientControl,
    directory: &Path,
    backend_id: BackendId,
    seed: Option<ClientStateV4>,
) -> Result<ClientPreferenceStore, String> {
    let document_path = directory.join("client-state-v4.json");
    build_remote_preference_store(control, document_path, backend_id, seed)
}

fn build_remote_preference_store(
    control: &ClientControl,
    document_path: std::path::PathBuf,
    backend_id: BackendId,
    seed: Option<ClientStateV4>,
) -> Result<ClientPreferenceStore, String> {
    let registry_control = control.clone();
    let authority_control = control.clone();
    let file_control = control.clone();
    let file_backend = backend_id.clone();
    let validation_backend = backend_id.clone();
    let store = ClientPreferenceStore::remote_with_full_registry(
        document_path,
        backend_id,
        seed,
        move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            loop {
                match registry_control.preference_registry(&validation_backend) {
                    Ok(snapshot) => return Ok(snapshot),
                    Err(crate::RemoteError::Operation(error))
                        if error.code == octarium_api::ErrorCode::Busy
                            && std::time::Instant::now() < deadline =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(error) => return Err(error.to_string()),
                }
            }
        },
    )
    .map_err(|e| e.to_string())?
    .with_removal_authority(move || {
        authority_control
            .registry_authority()
            .map_err(|e| e.to_string())
    })
    .with_file_identity(move |workspace, file| {
        let key = octarium_api::WorkspaceKey {
            backend: file_backend.clone(),
            workspace: workspace.clone(),
        };
        let observation = file_control
            .open_workspace_key(key)
            .map_err(|e| e.to_string())?;
        observation.files().resolve_file(file)
    });
    Ok(store)
}

fn decode_import(bytes: &[u8]) -> Result<ClientStateV4, String> {
    serde_json::from_slice::<ClientStateV4>(bytes).map_err(|e| {
        format!("Invalid client migration artifact; existing data was not replaced: {e}")
    })
}

#[cfg(test)]
mod tests;
