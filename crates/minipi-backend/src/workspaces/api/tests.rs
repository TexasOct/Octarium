//! Isolated tests for the durable workspace registry adapter.

use std::fs;

use tempfile::tempdir;

use super::WorkspaceRegistryAdapter;
use crate::persistence::{DraftStore, SplitStorePaths, UiMetadataStore};
use minipi_api::BackendId;
use minipi_domain::SessionId;
use minipi_domain::workspace::{WorkspaceDefinition, WorkspaceId};

fn backend_id() -> BackendId {
    BackendId::parse("local-registry").unwrap()
}

fn open(root: &std::path::Path, generation: &str) -> (WorkspaceRegistryAdapter, SplitStorePaths) {
    let metadata = root.join("ui-metadata.json");
    let store = UiMetadataStore::new(&metadata);
    let drafts = DraftStore::for_metadata_path(&metadata);
    let adapter =
        WorkspaceRegistryAdapter::migrate_and_open(&store, &drafts, generation, backend_id())
            .unwrap();
    let paths = SplitStorePaths::new(root);
    (adapter, paths)
}

#[test]
fn registry_mutation_persists_before_the_identity_is_returned() {
    let dir = tempdir().unwrap();
    let project_root = dir.path().join("project");
    fs::create_dir_all(&project_root).unwrap();
    let (adapter, paths) = open(dir.path(), "gen-one");

    let result = adapter
        .register_project(project_root.clone(), "Project".into(), None)
        .unwrap();
    let minipi_api::commands::CommandResult::ProjectRegistered(project) = result else {
        panic!("expected a registered project");
    };
    assert_eq!(project.display_name, "Project");

    // The registry document on disk already contains the project because the
    // mutation persists before it returns.
    let text = String::from_utf8(fs::read(paths.backend_state_path("gen-one")).unwrap()).unwrap();
    assert!(text.contains("Project"));
    assert_eq!(adapter.snapshot().projects.len(), 1);
}

#[test]
fn registry_reload_reads_the_published_generation() {
    let dir = tempdir().unwrap();
    let project_root = dir.path().join("project");
    fs::create_dir_all(&project_root).unwrap();
    let (adapter, paths) = open(dir.path(), "gen-one");
    adapter
        .register_project(project_root.clone(), "Project".into(), None)
        .unwrap();

    // Reopening the published generation reflects the persisted mutation.
    let reopened =
        WorkspaceRegistryAdapter::open_published(paths, "gen-one", backend_id()).unwrap();
    assert_eq!(reopened.snapshot().projects.len(), 1);
    assert_eq!(reopened.snapshot().workspaces.len(), 1);
}

#[test]
fn a_rejected_mutation_leaves_the_durable_registry_unchanged() {
    let dir = tempdir().unwrap();
    let project_root = dir.path().join("project");
    fs::create_dir_all(&project_root).unwrap();
    let (adapter, paths) = open(dir.path(), "gen-one");
    adapter
        .register_project(project_root.clone(), "Project".into(), None)
        .unwrap();
    let before = fs::read(paths.backend_state_path("gen-one")).unwrap();

    let definition = adapter.snapshot().workspaces[0].clone();
    // Registering a project whose root is not absolute is rejected before any
    // persistence, so the on-disk document is byte-for-byte unchanged.
    let rejected = adapter.register_project(
        std::path::PathBuf::from("relative/path"),
        "Bad".into(),
        None,
    );
    assert!(rejected.is_err());
    assert_eq!(
        fs::read(paths.backend_state_path("gen-one")).unwrap(),
        before
    );

    // Removing a project that still owns a workspace is also rejected.
    let project = definition.project_id.clone();
    assert!(adapter.remove_project(&project).is_err());
    assert_eq!(
        fs::read(paths.backend_state_path("gen-one")).unwrap(),
        before
    );
}

#[test]
fn workspace_registration_and_session_assignment_are_scoped() {
    let dir = tempdir().unwrap();
    let project_root = dir.path().join("project");
    fs::create_dir_all(&project_root).unwrap();
    let (adapter, _paths) = open(dir.path(), "gen-one");
    let minipi_api::commands::CommandResult::ProjectRegistered(project) = adapter
        .register_project(project_root, "Project".into(), None)
        .unwrap()
    else {
        panic!("expected a registered project");
    };

    let workspace = WorkspaceId::parse("ws-main").unwrap();
    let result = adapter
        .register_workspace(WorkspaceDefinition {
            id: workspace.clone(),
            project_id: project.id.clone(),
            name: "Main".into(),
            session_ids: vec![],
        })
        .unwrap();
    let minipi_api::commands::CommandResult::WorkspaceRegistered(key) = result else {
        panic!("expected a registered workspace");
    };
    assert_eq!(key.backend, backend_id());
    assert_eq!(key.workspace, workspace);
    assert!(adapter.registered(&workspace).is_some());

    adapter
        .assign_session(&workspace, SessionId::new("sess-1"))
        .unwrap();
    let (definition, _) = adapter.registered(&workspace).unwrap();
    assert!(definition.session_ids.contains(&SessionId::new("sess-1")));
    // Assigning the same session to the same workspace is a duplicate owner.
    assert!(
        adapter
            .assign_session(&workspace, SessionId::new("sess-1"))
            .is_err()
    );
}
