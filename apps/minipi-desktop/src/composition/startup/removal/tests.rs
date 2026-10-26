use minipi_backend::{
    app::{AppServices, StartupConfig},
    persistence::{UiMetadataStore, UiStateV3},
    workspaces::dock::WorkspaceSnapshot,
};
use minipi_domain::workspace::*;
use minipi_ui_app::{
    client::{NativeWindowResources, StartupView},
    ports::StartupPort,
};

use super::*;

fn fixture() -> (tempfile::TempDir, NativeStartupResources) {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    std::fs::write(root.join("keep.txt"), "project file").unwrap();
    let project = ProjectId::from_persisted_path(&root).unwrap();
    let mut state = UiStateV3::default();
    state.projects.insert(
        project.clone(),
        ProjectMetadata {
            id: project.clone(),
            display_name: "Project".into(),
            description: None,
        },
    );
    state.project_order.push(project.clone());
    for name in ["first", "second"] {
        let id = WorkspaceId::parse(name).unwrap();
        state.workspaces.insert(
            id.clone(),
            WorkspaceDefinition {
                id: id.clone(),
                project_id: project.clone(),
                name: name.into(),
                session_ids: vec![],
            },
        );
        state.workspace_order.push(id.clone());
        state
            .snapshots
            .insert(id.clone(), WorkspaceSnapshot::for_workspace(id, &root));
    }
    state.active_workspace = Some(WorkspaceId::parse("first").unwrap());
    let path = root.join("metadata.json");
    UiMetadataStore::new(path.clone()).save(&state).unwrap();
    let resources = NativeStartupResources::new(
        LocalStartup(AppServices::from_config(StartupConfig {
            metadata_path: path,
            session_root_override: Some(root.join("history")),
        }))
        .resolve(1),
    );
    (directory, resources)
}
#[test]
fn native_removal_prunes_exact_client_refs_and_cascades_project_without_touching_files() {
    let (directory, mut resources) = fixture();
    let workspace = WorkspaceId::parse("first").unwrap();
    let file = WorkspaceFileId::new("keep.txt").unwrap();
    resources
        .0
        .drafts
        .save(&minipi_backend::persistence::FileDraft {
            workspace_id: workspace.clone(),
            file_id: file.clone(),
            revision: 7,
            text: "unsaved text".into(),
            baseline_text: None,
            baseline_fingerprint: None,
            line_ending: minipi_backend::files::LineEnding::Lf,
            source_state: minipi_backend::persistence::DraftSourceState::Dirty,
        })
        .unwrap();
    let history = directory.path().join("history");
    std::fs::create_dir_all(&history).unwrap();
    let transcript = "{\"type\":\"session\",\"id\":\"retained\"}\n";
    std::fs::write(history.join("retained.jsonl"), transcript).unwrap();
    let view = resources.workspaces();
    let first = view
        .workspaces
        .iter()
        .find(|w| w.id.as_str() == "first")
        .unwrap()
        .clone();
    let mut request = NavigationRemoval {
        authority: None,
        workspaces: vec![first],
        project: None,
    };
    resources.capture_navigation_removal(&mut request).unwrap();
    resources
        .remove_navigation(&request, Instant::now() + Duration::from_secs(10))
        .unwrap();
    assert_eq!(resources.workspaces().workspaces.len(), 1);
    assert!(resources.workspaces().navigation.active_workspace.is_none());
    assert!(resources.selected_descriptor().unwrap().is_none());
    let mut request = NavigationRemoval {
        authority: None,
        workspaces: resources.workspaces().workspaces.clone(),
        project: Some(resources.workspaces().projects[0].clone()),
    };
    resources.capture_navigation_removal(&mut request).unwrap();
    resources
        .remove_navigation(&request, Instant::now() + Duration::from_secs(10))
        .unwrap();
    assert!(resources.workspaces().projects.is_empty());
    assert!(resources.0.writer.metadata.snapshots.is_empty());
    let registry = resources.0.owner.as_ref().unwrap().0.registry();
    assert!(registry.snapshot().workspaces.is_empty());
    assert!(registry.snapshot().projects.is_empty());
    assert_eq!(
        std::fs::read_to_string(directory.path().join("keep.txt")).unwrap(),
        "project file"
    );
    assert_eq!(
        resources
            .0
            .drafts
            .load(&workspace, &file)
            .unwrap()
            .unwrap()
            .text,
        "unsaved text"
    );
    assert_eq!(
        std::fs::read_to_string(history.join("retained.jsonl")).unwrap(),
        transcript
    );
    // Reopen from disk rather than trusting only the updated view.
    let owner = &resources.0.owner.as_ref().unwrap().0;
    let backend: serde_json::Value = serde_json::from_slice(
        &std::fs::read(owner.paths().backend_state_path(owner.generation())).unwrap(),
    )
    .unwrap();
    assert!(backend["workspaces"].as_object().unwrap().is_empty());
    assert!(backend["projects"].as_object().unwrap().is_empty());
    let client =
        std::fs::read_to_string(owner.paths().client_state_path(owner.generation())).unwrap();
    assert!(!client.contains("\"first\"") && !client.contains("\"second\""));
}
#[test]
fn changed_target_is_refused_before_client_references_are_removed() {
    let (_directory, mut resources) = fixture();
    let mut request = NavigationRemoval {
        authority: None,
        workspaces: resources.workspaces().workspaces.clone(),
        project: Some(resources.workspaces().projects[0].clone()),
    };
    resources.capture_navigation_removal(&mut request).unwrap();
    let registry = resources.0.owner.as_ref().unwrap().0.registry();
    let mut changed = request.workspaces[0].clone();
    changed.name = "replacement".into();
    registry.update_workspace(changed).unwrap();
    let failure = resources
        .remove_navigation(&request, Instant::now() + Duration::from_secs(10))
        .unwrap_err();
    assert!(!failure.effect_uncertain);
    assert_eq!(resources.workspaces().workspaces.len(), 2);
    assert_eq!(resources.0.writer.metadata.snapshots.len(), 2);
}
