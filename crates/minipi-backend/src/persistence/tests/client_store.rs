//! Live client-preference persistence tests.
//!
//! These exercise the real write path: an activated `(backend-state-v1,
//! client-state-v4)` pair is migrated, the client store loads it, applies an
//! appearance/theme/locale change, and atomically replaces the same client
//! document. The legacy v3 document and the backend document must stay
//! untouched, and an invalid client document must never partially hydrate.

use std::fs;
use std::time::Duration;

use tempfile::tempdir;

use super::*;
use crate::persistence::{
    ClientPreferenceError, ClientPreferenceStore, ClientPreferences, DraftStore, MigrationOutcome,
    MigrationRequest, SplitStorePaths, UiMetadataStore, migrate, paths_for_metadata_store,
};
use minipi_api::BackendId;
use minipi_domain::settings::appearance::{AppearancePreference, ThemePreset};

fn backend_id() -> BackendId {
    BackendId::parse("local-client-store").unwrap()
}

/// Activate a generation beside a temp metadata path and return its store, the
/// split paths, the client-state path and the legacy document path.
fn activated(
    dir: &std::path::Path,
) -> (
    ClientPreferenceStore,
    SplitStorePaths,
    std::path::PathBuf,
    std::path::PathBuf,
) {
    let metadata = dir.join("ui-metadata.json");
    let store = UiMetadataStore::new(&metadata);
    let (source, _, _) = rich_v3(dir);
    store.save(&source).unwrap();
    let paths = paths_for_metadata_store(&store);
    let drafts = DraftStore::for_metadata_path(&metadata);
    let outcome = migrate(MigrationRequest {
        metadata_store: &store,
        draft_store: &drafts,
        paths: paths.clone(),
        generation: "gen-one".into(),
        backend_id: backend_id(),
    })
    .unwrap();
    let MigrationOutcome::Activated(_) = outcome else {
        panic!("first migration must activate");
    };
    let client_path = paths.client_state_path("gen-one");
    (
        ClientPreferenceStore::new(paths.clone(), "gen-one"),
        paths,
        client_path,
        metadata,
    )
}

/// A v3 document with a project, workspace and selection so migration produces
/// a registry the client store can validate against.
fn rich_v3(root: &std::path::Path) -> (UiStateV3, WorkspaceId, ProjectId) {
    use crate::domain::SessionId;
    use crate::domain::workspace::{ProjectMetadata, WorkspaceDefinition};
    use crate::workspaces::dock::WorkspaceSnapshot;

    let project = ProjectId::from_persisted_path(&root.canonicalize().unwrap()).unwrap();
    let mut state = UiStateV3 {
        appearance: AppearancePreference::Dark,
        theme_preset: ThemePreset::Rose,
        locale_override: Some("zh-CN".into()),
        ..UiStateV3::default()
    };
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Project".into(),
            description: Some("notes".into()),
        },
    );
    state.project_order.push(project.clone());
    let workspace = WorkspaceId::parse("ws-one").unwrap();
    state.workspaces.insert(
        workspace.clone(),
        WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project.clone(),
            name: "Default".into(),
            session_ids: vec![SessionId::new("sess-1")],
        },
    );
    state.workspace_order.push(workspace.clone());
    let snapshot = WorkspaceSnapshot {
        workspace_id: workspace.clone(),
        workspace_root: root.canonicalize().unwrap(),
        dock: crate::workspaces::dock::empty_dock_state(),
        navigator_mode: Default::default(),
        navigator_width: 321.5,
        navigator_visible: true,
        files_panel_visible: false,
        files_panel_width: 210.25,
        expanded_paths: vec![],
        sessions: Default::default(),
    };
    state.snapshots.insert(workspace.clone(), snapshot);
    state.active_workspace = Some(workspace.clone());
    state.validate().unwrap();
    (state, workspace, project)
}

#[test]
fn applied_preferences_round_trip_through_the_client_document() {
    let dir = tempdir().unwrap();
    let (store, paths, client_path, _legacy) = activated(dir.path());

    // The activated client document starts from the migrated v3 values.
    let loaded = store.load().unwrap();
    assert_eq!(loaded.appearance, AppearancePreference::Dark);
    assert_eq!(loaded.theme_preset, ThemePreset::Rose);
    assert_eq!(loaded.locale_override.as_deref(), Some("zh-CN"));

    let update = ClientPreferences::new(
        AppearancePreference::Light,
        ThemePreset::Cyan,
        Some("en-US".into()),
    );
    store.apply(&update).unwrap();

    // A fresh store re-reads the same file and sees the new values.
    let reloaded = ClientPreferenceStore::new(paths.clone(), "gen-one")
        .load()
        .unwrap();
    assert_eq!(reloaded, update);
    assert!(client_path.exists());

    // The document on disk is the versioned client document, not the legacy
    // shape: it carries version 4 and the generation name.
    let raw = fs::read_to_string(&client_path).unwrap();
    assert!(raw.contains("\"version\": 4"));
    assert!(raw.contains("\"generation\": \"gen-one\""));
    assert!(raw.contains("\"themePreset\": \"cyan\""));
}

#[test]
fn applying_preferences_preserves_selection_ordering_and_snapshots() {
    let dir = tempdir().unwrap();
    let (store, _paths, client_path, _legacy) = activated(dir.path());
    let before: crate::persistence::ClientStateV4 =
        serde_json::from_slice(&fs::read(&client_path).unwrap()).unwrap();

    store
        .apply(&ClientPreferences::new(
            AppearancePreference::Light,
            ThemePreset::Amber,
            None,
        ))
        .unwrap();

    let after: crate::persistence::ClientStateV4 =
        serde_json::from_slice(&fs::read(&client_path).unwrap()).unwrap();
    // Only the three client-global preference fields changed.
    assert_eq!(after.appearance, AppearancePreference::Light);
    assert_eq!(after.theme_preset, ThemePreset::Amber);
    assert_eq!(after.locale_override, None);
    assert_eq!(after.version, before.version);
    assert_eq!(after.generation, before.generation);
    assert_eq!(after.active_workspace, before.active_workspace);
    assert_eq!(after.backends, before.backends);
}

#[test]
fn apply_does_not_touch_backend_state_or_the_legacy_document() {
    let dir = tempdir().unwrap();
    let (store, paths, _client_path, legacy) = activated(dir.path());
    let backend_path = paths.backend_state_path("gen-one");
    let backend_before = fs::read(&backend_path).unwrap();
    let legacy_before = fs::read(&legacy).unwrap();
    let activation_path = paths.activation_path();
    let activation_before = fs::read(&activation_path).unwrap();

    store
        .apply(&ClientPreferences::new(
            AppearancePreference::Dark,
            ThemePreset::Green,
            Some("en-US".into()),
        ))
        .unwrap();

    // Backend state, activation manifest and legacy rollback input are intact.
    assert_eq!(fs::read(&backend_path).unwrap(), backend_before);
    assert_eq!(fs::read(&legacy).unwrap(), legacy_before);
    assert_eq!(fs::read(&activation_path).unwrap(), activation_before);
}

#[test]
fn invalid_client_document_is_rejected_without_partial_hydration() {
    let dir = tempdir().unwrap();
    let (store, _paths, client_path, _legacy) = activated(dir.path());

    // Corrupt the document so it cannot decode. The store must surface an error
    // and must not fall back to fabricated defaults.
    fs::write(&client_path, b"{ not json").unwrap();
    assert!(matches!(
        store.load(),
        Err(ClientPreferenceError::Encoding(_))
    ));
    assert!(matches!(
        store.apply(&ClientPreferences::new(
            AppearancePreference::Light,
            ThemePreset::Blue,
            None,
        )),
        Err(ClientPreferenceError::Encoding(_))
    ));
    // The invalid bytes are preserved; the store did not overwrite them with a
    // fabricated document.
    assert_eq!(fs::read(&client_path).unwrap(), b"{ not json");
}

#[test]
fn out_of_bounds_locale_is_rejected_before_any_write() {
    let dir = tempdir().unwrap();
    let (store, _paths, client_path, _legacy) = activated(dir.path());
    let before = fs::read(&client_path).unwrap();

    let runaway = "x".repeat(200);
    let error = store
        .apply(&ClientPreferences::new(
            AppearancePreference::Light,
            ThemePreset::Blue,
            Some(runaway),
        ))
        .unwrap_err();
    assert!(matches!(error, ClientPreferenceError::Client(_)));
    // A rejected candidate never reaches disk.
    assert_eq!(fs::read(&client_path).unwrap(), before);
}

#[test]
fn missing_generation_is_reported_as_not_activated() {
    let dir = tempdir().unwrap();
    let store = ClientPreferenceStore::new(SplitStorePaths::new(dir.path()), "gen-missing");
    assert!(matches!(
        store.load(),
        Err(ClientPreferenceError::NotActivated)
    ));
}

#[test]
fn unsupported_version_is_rejected() {
    let dir = tempdir().unwrap();
    let (store, _paths, client_path, _legacy) = activated(dir.path());
    let mut doc: crate::persistence::ClientStateV4 =
        serde_json::from_slice(&fs::read(&client_path).unwrap()).unwrap();
    doc.version = 3;
    fs::write(&client_path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    let before = fs::read(&client_path).unwrap();
    assert!(matches!(
        store.load(),
        Err(ClientPreferenceError::Client(_))
    ));
    assert!(
        store
            .apply(&ClientPreferences::new(
                AppearancePreference::Light,
                ThemePreset::Blue,
                None,
            ))
            .is_err()
    );
    assert_eq!(fs::read(&client_path).unwrap(), before);
}

#[test]
fn generation_mismatch_is_rejected_before_hydration() {
    let dir = tempdir().unwrap();
    let (store, _paths, client_path, _legacy) = activated(dir.path());
    let mut doc: crate::persistence::ClientStateV4 =
        serde_json::from_slice(&fs::read(&client_path).unwrap()).unwrap();
    // A document that names another generation must not hydrate the activated
    // one, even though its own fields are otherwise valid.
    doc.generation = "gen-somewhere-else".into();
    fs::write(&client_path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    let before = fs::read(&client_path).unwrap();
    assert!(store.load().is_err());
    assert!(
        store
            .apply(&ClientPreferences::new(
                AppearancePreference::Light,
                ThemePreset::Blue,
                None,
            ))
            .is_err()
    );
    assert_eq!(fs::read(&client_path).unwrap(), before);
}

#[test]
fn control_character_locale_is_rejected_without_a_write() {
    let dir = tempdir().unwrap();
    let (store, _paths, client_path, _legacy) = activated(dir.path());
    let before = fs::read(&client_path).unwrap();
    let error = store
        .apply(&ClientPreferences::new(
            AppearancePreference::Light,
            ThemePreset::Blue,
            Some("en\u{7}US".into()),
        ))
        .unwrap_err();
    assert!(matches!(error, ClientPreferenceError::Client(_)));
    assert_eq!(fs::read(&client_path).unwrap(), before);
}

#[test]
fn coordinator_coalesces_and_flushes_the_newest_preferences() {
    use crate::persistence::ClientPreferenceCoordinator;

    let dir = tempdir().unwrap();
    let (store, paths, _client_path, _legacy) = activated(dir.path());
    let mut coordinator =
        ClientPreferenceCoordinator::with_debounce(store, Duration::from_millis(50));

    // Two rapid schedules coalesce; only the newest is written.
    coordinator
        .schedule(ClientPreferences::new(
            AppearancePreference::Light,
            ThemePreset::Blue,
            None,
        ))
        .unwrap();
    let newest = ClientPreferences::new(
        AppearancePreference::Dark,
        ThemePreset::Rose,
        Some("en-US".into()),
    );
    coordinator.schedule(newest.clone()).unwrap();
    let revision = coordinator.flush(Duration::from_secs(2)).unwrap();
    assert_eq!(revision, 2);

    let reloaded = ClientPreferenceStore::new(paths, "gen-one").load().unwrap();
    assert_eq!(reloaded, newest);
    coordinator.shutdown(Duration::from_secs(2)).unwrap();
}

#[test]
fn preference_write_revalidates_the_current_backend_registry() {
    let dir = tempdir().unwrap();
    let (store, paths, client_path, legacy) = activated(dir.path());
    store.load().unwrap();
    let backend_path = paths.backend_state_path("gen-one");
    let mut backend: crate::persistence::BackendStateV1 =
        serde_json::from_slice(&fs::read(&backend_path).unwrap()).unwrap();
    let mut client: crate::persistence::ClientStateV4 =
        serde_json::from_slice(&fs::read(&client_path).unwrap()).unwrap();
    client.active_workspace = None;
    fs::write(&client_path, serde_json::to_vec_pretty(&client).unwrap()).unwrap();
    backend.workspaces.clear();
    fs::write(&backend_path, serde_json::to_vec_pretty(&backend).unwrap()).unwrap();
    let before = fs::read(&client_path).unwrap();
    let backend_before = fs::read(&backend_path).unwrap();
    let legacy_before = fs::read(&legacy).unwrap();
    let activation_before = fs::read(paths.activation_path()).unwrap();
    assert!(matches!(
        store.apply(&ClientPreferences::new(
            AppearancePreference::Light,
            ThemePreset::Blue,
            None,
        )),
        Err(ClientPreferenceError::Client(_))
    ));
    assert_eq!(fs::read(&client_path).unwrap(), before);
    assert_eq!(fs::read(&backend_path).unwrap(), backend_before);
    assert_eq!(fs::read(&legacy).unwrap(), legacy_before);
    assert_eq!(
        fs::read(paths.activation_path()).unwrap(),
        activation_before
    );
}

#[test]
fn failed_preference_write_retries_pending_revision_and_preserves_latest_layout() {
    use crate::persistence::ClientPreferenceCoordinator;
    let dir = tempdir().unwrap();
    let (store, paths, client_path, legacy) = activated(dir.path());
    let original = fs::read(&client_path).unwrap();
    let backend_before = fs::read(paths.backend_state_path("gen-one")).unwrap();
    let activation_before = fs::read(paths.activation_path()).unwrap();
    let legacy_before = fs::read(&legacy).unwrap();
    let mut coordinator =
        ClientPreferenceCoordinator::with_debounce(store.clone(), Duration::from_secs(30));
    let latest = ClientPreferences::new(AppearancePreference::Light, ThemePreset::Amber, None);
    let revision = coordinator.schedule(latest.clone()).unwrap();
    fs::remove_file(&client_path).unwrap();
    fs::create_dir(&client_path).unwrap();
    assert!(coordinator.flush(Duration::from_secs(2)).is_err());
    fs::remove_dir(&client_path).unwrap();
    let mut document: crate::persistence::ClientStateV4 =
        serde_json::from_slice(&original).unwrap();
    document.active_workspace = None;
    for snapshot in document.backends[0].snapshots.values_mut() {
        snapshot.navigator_width = 400.;
    }
    fs::write(&client_path, serde_json::to_vec_pretty(&document).unwrap()).unwrap();
    assert_eq!(coordinator.flush(Duration::from_secs(2)).unwrap(), revision);
    let after: crate::persistence::ClientStateV4 =
        serde_json::from_slice(&fs::read(&client_path).unwrap()).unwrap();
    assert_eq!(after.backends, document.backends);
    assert_eq!(after.active_workspace, None);
    assert_eq!(store.load().unwrap(), latest);
    assert_eq!(
        fs::read(paths.backend_state_path("gen-one")).unwrap(),
        backend_before
    );
    assert_eq!(
        fs::read(paths.activation_path()).unwrap(),
        activation_before
    );
    assert_eq!(fs::read(&legacy).unwrap(), legacy_before);
    coordinator.shutdown(Duration::from_secs(2)).unwrap();
}
