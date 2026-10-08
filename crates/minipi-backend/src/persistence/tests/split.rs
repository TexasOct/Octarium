//! Isolated tests for the versioned split client/backend store and migration.

use std::fs;
use std::path::Path;

use tempfile::tempdir;

use super::*;
use crate::domain::SessionId;
use crate::domain::workspace::{ProjectId, ProjectMetadata, WorkspaceId};
use crate::persistence::drafts::{DraftSourceState, FileDraft};
use crate::persistence::{
    BackendStateV1, DraftScope, GenerationDraftStore, MigrationError, MigrationOutcome,
    MigrationRequest, SplitStorePaths, load_activation, migrate, paths_for_metadata_store,
    plan_generation, read_generation, valid_generation_name, valid_workspace_reference,
};
use crate::workspaces::dock::WorkspaceSnapshot;
use minipi_api::BackendId;
use minipi_domain::settings::appearance::{AppearancePreference, ThemePreset};
use minipi_domain::workspace::WorkspaceDefinition;

fn backend_id() -> BackendId {
    BackendId::parse("local-test-backend").unwrap()
}

#[test]
fn workspace_reference_names_are_bounded_and_control_free() {
    assert!(valid_workspace_reference("Default"));
    assert!(!valid_workspace_reference(""));
    assert!(!valid_workspace_reference(" with-padding "));
    assert!(!valid_workspace_reference("line\nbreak"));
}

#[test]
fn registered_workspace_validation_requires_a_matching_live_resolver() {
    let dir = tempdir().unwrap();
    let (source, workspace, _) = rich_v3(dir.path());
    let published = plan_generation(&source, "gen-one", backend_id()).unwrap();
    let resolver = super::FakeResolver::new(dir.path());
    // The fake resolver has a fresh identity, so it does not match the registry.
    assert!(matches!(
        crate::persistence::backend_state::validate_registered_workspace(
            &published.backend_state,
            &workspace,
            &resolver,
        ),
        Err(crate::persistence::BackendStateError::WorkspaceIdentityMismatch)
    ));
    let matching = super::FakeResolver::for_workspace(dir.path(), workspace.clone());
    crate::persistence::backend_state::validate_registered_workspace(
        &published.backend_state,
        &workspace,
        &matching,
    )
    .unwrap();
}

/// Build a v3 document with a project, workspace, selection, dock snapshot and
/// a distinct appearance/locale so migration can assert each owner.
fn rich_v3(root: &Path) -> (UiStateV3, WorkspaceId, ProjectId) {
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
        navigator_visible: false,
        files_panel_visible: true,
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
fn generation_names_are_bounded_single_segments() {
    assert!(valid_generation_name("gen-1a"));
    assert!(valid_generation_name("A1"));
    assert!(!valid_generation_name(""));
    assert!(!valid_generation_name("a/b"));
    assert!(!valid_generation_name("../escape"));
    assert!(!valid_generation_name("with space"));
    assert!(!valid_generation_name(&"a".repeat(129)));
    assert!(valid_generation_name(&"a".repeat(128)));
}

#[test]
fn plan_generation_splits_appearance_layout_and_registry_by_owner() {
    let dir = tempdir().unwrap();
    let (source, workspace, project) = rich_v3(dir.path());
    let published = plan_generation(&source, "gen-one", backend_id()).unwrap();

    // Client owns appearance, theme, locale and selection.
    assert_eq!(
        published.client_state.appearance,
        AppearancePreference::Dark
    );
    assert_eq!(published.client_state.theme_preset, ThemePreset::Rose);
    assert_eq!(
        published.client_state.locale_override.as_deref(),
        Some("zh-CN")
    );
    let active = published.client_state.active_workspace.clone().unwrap();
    assert_eq!(active.workspace, workspace);
    assert_eq!(active.backend, backend_id());

    // Backend owns definitions; the client only orders/snapshots them.
    assert!(published.backend_state.projects.contains_key(&project));
    assert!(published.backend_state.workspaces.contains_key(&workspace));
    assert_eq!(published.backend_state.projects.len(), 1);
    assert_eq!(published.backend_state.workspaces.len(), 1);
    let entry = &published.client_state.backends[0];
    assert_eq!(entry.project_order, vec![project.clone()]);
    assert_eq!(entry.workspace_order, vec![workspace.clone()]);
    assert_eq!(entry.snapshots[&workspace].navigator_width, 321.5);
    // No order, selection, layout or session authority leaks into backend state.
    let encoded = serde_json::to_string(&published.backend_state).unwrap();
    for forbidden in [
        "appearance",
        "themePreset",
        "activeWorkspace",
        "snapshot",
        "navigator",
    ] {
        assert!(
            !encoded.contains(forbidden),
            "backend state leaked client field {forbidden}"
        );
    }
}

#[test]
fn migrate_writes_both_documents_then_publishes_activation() {
    let dir = tempdir().unwrap();
    let metadata = dir.path().join("ui-metadata.json");
    let store = UiMetadataStore::new(&metadata);
    let (source, workspace, project) = rich_v3(dir.path());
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
    let MigrationOutcome::Activated(published) = outcome else {
        panic!("first migration must activate");
    };
    assert_eq!(published.backend_state.workspaces.len(), 1);

    // Activation manifest is on disk and selects the new generation.
    let activation = load_activation(&paths).unwrap().unwrap();
    assert_eq!(activation.generation, "gen-one");
    assert_eq!(activation.backend_id, backend_id());
    assert!(paths.backend_state_path("gen-one").exists());
    assert!(paths.client_state_path("gen-one").exists());

    // The original v3 document and its bytes are preserved as rollback input.
    assert_eq!(store.load().unwrap(), source);
    let reread = read_generation(&paths, &activation).unwrap();
    assert_eq!(reread.client_state.appearance, AppearancePreference::Dark);
    assert_eq!(reread.backend_state.workspaces[&workspace].name, "Default");
    assert_eq!(
        project,
        reread.backend_state.projects.keys().next().unwrap().clone()
    );
}

#[test]
fn repeated_startup_with_the_same_generation_is_idempotent() {
    let dir = tempdir().unwrap();
    let metadata = dir.path().join("ui-metadata.json");
    let store = UiMetadataStore::new(&metadata);
    let (source, _, _) = rich_v3(dir.path());
    store.save(&source).unwrap();
    let paths = paths_for_metadata_store(&store);
    let drafts = DraftStore::for_metadata_path(&metadata);

    let request = || MigrationRequest {
        metadata_store: &store,
        draft_store: &drafts,
        paths: paths.clone(),
        generation: "gen-one".into(),
        backend_id: backend_id(),
    };
    assert!(matches!(
        migrate(request()).unwrap(),
        MigrationOutcome::Activated(_)
    ));
    let second = migrate(request()).unwrap();
    assert!(matches!(second, MigrationOutcome::AlreadyActive(_)));
    // A second activation did not rewrite the documents.
    let activation = load_activation(&paths).unwrap().unwrap();
    assert_eq!(activation.generation, "gen-one");
}

#[test]
fn a_different_active_generation_is_never_overwritten() {
    let dir = tempdir().unwrap();
    let metadata = dir.path().join("ui-metadata.json");
    let store = UiMetadataStore::new(&metadata);
    let (source, _, _) = rich_v3(dir.path());
    store.save(&source).unwrap();
    let paths = paths_for_metadata_store(&store);
    let drafts = DraftStore::for_metadata_path(&metadata);

    migrate(MigrationRequest {
        metadata_store: &store,
        draft_store: &drafts,
        paths: paths.clone(),
        generation: "gen-one".into(),
        backend_id: backend_id(),
    })
    .unwrap();
    let original_bytes = fs::read(paths.backend_state_path("gen-one")).unwrap();

    let error = migrate(MigrationRequest {
        metadata_store: &store,
        draft_store: &drafts,
        paths: paths.clone(),
        generation: "gen-two".into(),
        backend_id: backend_id(),
    })
    .unwrap_err();
    assert_eq!(error, MigrationError::AlreadyActivated("gen-one".into()));
    // The first generation is untouched.
    assert_eq!(
        fs::read(paths.backend_state_path("gen-one")).unwrap(),
        original_bytes
    );
    assert!(!paths.generation_dir("gen-two").exists());
}

#[test]
fn migration_without_a_publication_leaves_no_activation_and_no_partial_pair() {
    let dir = tempdir().unwrap();
    let metadata = dir.path().join("ui-metadata.json");
    let store = UiMetadataStore::new(&metadata);
    let (source, _, _) = rich_v3(dir.path());
    store.save(&source).unwrap();
    let paths = paths_for_metadata_store(&store);
    let drafts = DraftStore::for_metadata_path(&metadata);

    // Pre-occupy the generation directory with a file so the fresh-name
    // precondition fails before either document is written.
    fs::create_dir_all(paths.generation_dir("gen-one")).unwrap();
    fs::write(paths.generation_dir("gen-one").join("occupied"), "x").unwrap();
    let error = migrate(MigrationRequest {
        metadata_store: &store,
        draft_store: &drafts,
        paths: paths.clone(),
        generation: "gen-one".into(),
        backend_id: backend_id(),
    })
    .unwrap_err();
    assert_eq!(error, MigrationError::AlreadyActivated("gen-one".into()));
    // No activation and no split documents were published.
    assert!(load_activation(&paths).unwrap().is_none());
    assert!(!paths.backend_state_path("gen-one").exists());
    assert!(!paths.client_state_path("gen-one").exists());
    // The rollback input is still the selected v3 document.
    assert_eq!(store.load().unwrap(), source);
}

#[test]
fn drafts_are_copied_into_the_generation_without_touching_rollback_input() {
    let dir = tempdir().unwrap();
    let metadata = dir.path().join("ui-metadata.json");
    let store = UiMetadataStore::new(&metadata);
    let (source, workspace, _) = rich_v3(dir.path());
    store.save(&source).unwrap();
    let paths = paths_for_metadata_store(&store);
    let drafts = DraftStore::new(dir.path().join("drafts-v1"));

    let file = crate::domain::workspace::WorkspaceFileId::new("src/main.rs").unwrap();
    let draft = FileDraft {
        workspace_id: workspace.clone(),
        file_id: file.clone(),
        revision: 3,
        text: "unsaved body".into(),
        baseline_text: None,
        baseline_fingerprint: None,
        line_ending: crate::files::LineEnding::Lf,
        source_state: DraftSourceState::Dirty,
    };
    drafts.save(&draft).unwrap();
    let legacy_draft_path = dir
        .path()
        .join("drafts-v1")
        .join(super::hex_digest(workspace.as_str().as_bytes()))
        .join(format!(
            "{}.json",
            super::hex_digest(file.to_string().as_bytes())
        ));
    let original_draft_bytes = fs::read(&legacy_draft_path).unwrap();

    migrate(MigrationRequest {
        metadata_store: &store,
        draft_store: &drafts,
        paths: paths.clone(),
        generation: "gen-one".into(),
        backend_id: backend_id(),
    })
    .unwrap();

    // The generation namespace holds an equivalent copy under scoped digests.
    let scope = DraftScope::new(backend_id(), workspace.clone());
    let adapter = GenerationDraftStore::new(paths.clone(), "gen-one", scope);
    let loaded = crate::persistence::FilesClientPersistence::load_file(
        &adapter,
        &minipi_api::FileKey {
            workspace: minipi_api::WorkspaceKey {
                backend: backend_id(),
                workspace: workspace.clone(),
            },
            file: file.clone(),
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(loaded.text, "unsaved body");
    assert_eq!(loaded.revision, 3);

    // The rollback input under drafts-v1 is byte-for-byte unchanged.
    assert_eq!(fs::read(&legacy_draft_path).unwrap(), original_draft_bytes);
}

#[test]
fn unavailable_selected_workspace_keeps_its_selection_and_definitions() {
    let dir = tempdir().unwrap();
    let (source, workspace, _) = rich_v3(dir.path());
    let published = plan_generation(&source, "gen-one", backend_id()).unwrap();
    // A valid `None` selection stays unselected, never derived from the process dir.
    let mut unselected = source.clone();
    unselected.active_workspace = None;
    let published_unselected = plan_generation(&unselected, "gen-two", backend_id()).unwrap();
    assert!(published_unselected.client_state.active_workspace.is_none());
    // Selection points at an unavailable root but keeps its registry metadata.
    assert_eq!(
        published.client_state.active_workspace.unwrap().workspace,
        workspace
    );
    assert!(published.backend_state.workspaces.contains_key(&workspace));
    assert!(
        published.client_state.backends[0]
            .snapshots
            .contains_key(&workspace)
    );
}

#[test]
fn client_validation_rejects_order_and_snapshot_reference_errors() {
    let dir = tempdir().unwrap();
    let (source, workspace, project) = rich_v3(dir.path());
    let published = plan_generation(&source, "gen-one", backend_id()).unwrap();

    // An unknown active workspace is rejected.
    let mut broken = published.client_state.clone();
    broken.active_workspace = Some(minipi_api::WorkspaceKey {
        backend: backend_id(),
        workspace: WorkspaceId::parse("missing").unwrap(),
    });
    assert!(broken.validate(&published.backend_state).is_err());

    // Order referencing an unregistered workspace is rejected.
    let mut broken = published.client_state.clone();
    broken.backends[0]
        .workspace_order
        .push(WorkspaceId::parse("missing").unwrap());
    assert!(
        broken
            .validate_against_registry(&published.backend_state)
            .is_err()
    );

    // A snapshot whose root does not match its project is rejected.
    let mut broken = published.client_state.clone();
    if let Some(snapshot) = broken.backends[0].snapshots.get_mut(&workspace) {
        snapshot.workspace_root = Path::new("/definitely/not/here").to_path_buf();
    }
    assert!(
        broken
            .validate_against_registry(&published.backend_state)
            .is_err()
    );
    assert!(published.backend_state.projects.contains_key(&project));
}

#[test]
fn backend_state_mutation_is_validated_before_it_replaces_the_document() {
    let dir = tempdir().unwrap();
    let (source, workspace, project) = rich_v3(dir.path());
    let mut state = BackendStateV1::new("gen-one".into(), backend_id());
    state.projects = source.projects.clone();
    state.workspaces = source.workspaces.clone();
    state.validate().unwrap();
    let before = state.clone();

    // Removing the project that still owns a workspace is rejected and the
    // in-memory document is unchanged.
    assert_eq!(
        state.remove_project(&project),
        Err(crate::persistence::BackendStateError::ProjectHasWorkspaces)
    );
    assert_eq!(state, before);

    // A successful mutation bumps the revision exactly once.
    state.remove_workspace(&workspace).unwrap();
    assert_eq!(state.revision, before.revision + 1);
}

#[test]
fn session_and_file_draft_adapters_enforce_scoped_keys() {
    let dir = tempdir().unwrap();
    let paths = SplitStorePaths::new(dir.path());
    let workspace = WorkspaceId::parse("ws-one").unwrap();
    let scope = DraftScope::new(backend_id(), workspace.clone());
    let adapter = GenerationDraftStore::new(paths, "gen-one", scope.clone());
    let file = crate::domain::workspace::WorkspaceFileId::new("a.txt").unwrap();

    // A key for another backend is refused without touching storage.
    let foreign = minipi_api::FileKey {
        workspace: minipi_api::WorkspaceKey {
            backend: BackendId::parse("other").unwrap(),
            workspace: workspace.clone(),
        },
        file: file.clone(),
    };
    assert!(matches!(
        crate::persistence::FilesClientPersistence::load_file(&adapter, &foreign),
        Err(crate::persistence::DraftAdapterError::WrongBackend)
    ));

    // The scoped key round-trips a real draft.
    let key = minipi_api::FileKey {
        workspace: minipi_api::WorkspaceKey {
            backend: backend_id(),
            workspace: workspace.clone(),
        },
        file: file.clone(),
    };
    let draft = FileDraft {
        workspace_id: workspace.clone(),
        file_id: file.clone(),
        revision: 1,
        text: "hello".into(),
        baseline_text: None,
        baseline_fingerprint: None,
        line_ending: crate::files::LineEnding::Lf,
        source_state: DraftSourceState::Dirty,
    };
    assert_eq!(
        crate::persistence::FilesClientPersistence::store_file(&adapter, &key, draft).unwrap(),
        1
    );
    let loaded = crate::persistence::FilesClientPersistence::load_file(&adapter, &key)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.text, "hello");
    crate::persistence::FilesClientPersistence::remove_file(&adapter, &key, 1).unwrap();
    assert!(
        crate::persistence::FilesClientPersistence::load_file(&adapter, &key)
            .unwrap()
            .is_none()
    );
}

#[test]
fn the_client_view_inverts_the_split_owner_assignment() {
    let dir = tempfile::tempdir().unwrap();
    let metadata_path = dir.path().join("ui-metadata.json");
    let metadata = UiMetadataStore::new(&metadata_path);
    let drafts = DraftStore::for_metadata_path(&metadata_path);
    let source = UiStateV3 {
        appearance: crate::domain::settings::appearance::AppearancePreference::Dark,
        theme_preset: crate::domain::settings::appearance::ThemePreset::Amber,
        locale_override: Some("de-DE".to_owned()),
        ..UiStateV3::default()
    };
    metadata.save(&source).unwrap();

    let paths = crate::persistence::paths_for_metadata_store(&metadata);
    let outcome = crate::persistence::migrate(crate::persistence::MigrationRequest {
        metadata_store: &metadata,
        draft_store: &drafts,
        paths: paths.clone(),
        generation: "gen-view".to_owned(),
        backend_id: minipi_api::BackendId::parse("local-view").unwrap(),
    })
    .unwrap();
    let published = match outcome {
        crate::persistence::MigrationOutcome::Activated(published)
        | crate::persistence::MigrationOutcome::AlreadyActive(published) => published,
    };

    // The inverse projection rebuilds the client-facing view from the split
    // pair, so hydration reads the activated owners without re-reading v3.
    let view = crate::persistence::client_view_from_published(&published);
    assert_eq!(view.appearance, source.appearance);
    assert_eq!(view.theme_preset, source.theme_preset);
    assert_eq!(view.locale_override, source.locale_override);
    assert_eq!(view.projects, source.projects);
    assert_eq!(view.workspaces, source.workspaces);
    assert_eq!(view.project_order, source.project_order);
    assert_eq!(view.workspace_order, source.workspace_order);
    assert_eq!(view.snapshots, source.snapshots);
    assert_eq!(view.active_workspace, source.active_workspace);
}
