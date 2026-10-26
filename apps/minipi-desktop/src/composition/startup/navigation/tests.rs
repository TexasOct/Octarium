#[path = "tests/native_menu_controls.rs"]
mod native_menu_controls;
use minipi_ui_app::client::{NativeWindowResources as _, StartupView as _};

use super::*;
fn empty() -> (tempfile::TempDir, NativeStartupResources) {
    let dir = tempfile::tempdir().unwrap();
    let resources = NativeStartupResources::new(
        LocalStartup(AppServices::from_config(
            minipi_backend::app::StartupConfig {
                metadata_path: dir.path().join("metadata.json"),
                session_root_override: Some(dir.path().join("history")),
            },
        ))
        .resolve(1),
    );
    (dir, resources)
}
fn flush(resources: &NativeStartupResources) {
    resources
        .0
        .writer
        .activated
        .as_ref()
        .unwrap()
        .flush(Duration::from_secs(5))
        .unwrap();
}
fn session_dock(
    workspace: WorkspaceId,
    root: &std::path::Path,
    session: minipi_domain::SessionId,
) -> minipi_backend::workspaces::dock::DockSnapshot {
    use minipi_backend::workspaces::dock::*;
    let mut snapshot = WorkspaceSnapshot::for_workspace(workspace, root);
    snapshot.dock.center.children = vec![PanelSnapshot {
        panel_name: TAB_PANEL_NAME.into(),
        children: vec![encode_panel_snapshot(&WorkspacePanelPayload::Session(
            session,
        ))],
        info: PanelSnapshotInfo::Tabs { active_index: 0 },
    }];
    if let PanelSnapshotInfo::Stack { sizes, .. } = &mut snapshot.dock.center.info {
        *sizes = vec![600.];
    }
    snapshot.dock
}
#[test]
fn navigator_native_rename_preserves_new_session_tabs_before_and_after_snapshot_flush() {
    use minipi_ui_app::client::{
        SessionCapture, WorkspaceCapture, WorkspaceCaptureWriter as _, WorkspaceLayoutCapture,
    };
    for snapshot_flushed in [false, true] {
        let (dir, mut resources) = empty();
        let root = dir.path().join("project");
        std::fs::create_dir(&root).unwrap();
        resources
            .navigate(NavigationOperation::AddProject(root.clone()))
            .unwrap();
        let scope = resources.0.selected.as_ref().unwrap();
        let key = scope.workspace.clone();
        let token = scope.token.clone();
        let summary = resources.register_new_session(&key, &[]).unwrap();
        let dock = session_dock(key.workspace.clone(), &root, summary.id.clone());
        resources
            .0
            .writer
            .schedule_workspace_capture(WorkspaceCapture {
                layout: WorkspaceLayoutCapture {
                    workspace: key.workspace.clone(),
                    dock: crate::dock_to_gpui(&dock),
                    expanded_paths: vec![],
                    session_width: 330.,
                    session_visible: true,
                    files_width: 290.,
                    files_visible: true,
                },
                sessions: vec![SessionCapture {
                    id: summary.id.clone(),
                    summary: summary.clone(),
                    prompt: "draft λ".into(),
                    displayed: None,
                }],
            })
            .unwrap();
        if snapshot_flushed {
            flush(&resources);
        }
        let registry = resources.0.owner.as_ref().unwrap().0.registry();
        assert!(
            !registry
                .snapshot()
                .workspaces
                .iter()
                .find(|w| w.id == key.workspace)
                .unwrap()
                .session_ids
                .contains(&summary.id)
        );
        let before = resources.0.writer.metadata.snapshots[&key.workspace].clone();
        resources
            .navigate(NavigationOperation::Rename {
                target: NavigationRenameTarget::Workspace(key.workspace.clone()),
                name: "Renamed workset".into(),
            })
            .unwrap();
        assert_eq!(resources.0.selected.as_ref().unwrap().token, token);
        assert_eq!(
            resources.0.writer.metadata.workspaces[&key.workspace].name,
            "Renamed workset"
        );
        assert_eq!(
            resources.0.writer.metadata.snapshots[&key.workspace],
            before
        );
        flush(&resources);
        let adopted = minipi_backend::app::read_adopted_split(
            &UiMetadataStore::new(dir.path().join("metadata.json")),
            &resources.0.drafts,
        )
        .unwrap();
        assert_eq!(
            adopted.published.backend_state.workspaces[&key.workspace].name,
            "Renamed workset"
        );
        assert!(
            adopted.published.backend_state.workspaces[&key.workspace]
                .session_ids
                .contains(&summary.id)
        );
        assert_eq!(
            client_view_from_published(&adopted.published).snapshots[&key.workspace],
            before
        );
    }
}
#[test]
fn navigator_native_foreign_session_merge_keeps_local_metadata_unchanged() {
    let (dir, mut resources) = empty();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    resources
        .navigate(NavigationOperation::AddProject(root.clone()))
        .unwrap();
    let first = resources
        .0
        .selected
        .as_ref()
        .unwrap()
        .workspace
        .workspace
        .clone();
    let project = resources.0.writer.metadata.workspaces[&first]
        .project_id
        .clone();
    resources
        .navigate(NavigationOperation::NewWorkspace(project))
        .unwrap();
    let key = resources.0.selected.as_ref().unwrap().workspace.clone();
    let summary = resources.register_new_session(&key, &[]).unwrap();
    let mut snapshot = resources.0.writer.metadata.snapshots[&key.workspace].clone();
    snapshot.dock = session_dock(key.workspace.clone(), &root, summary.id.clone());
    resources
        .0
        .writer
        .metadata
        .update_snapshot(snapshot)
        .unwrap();
    let registry = resources.0.owner.as_ref().unwrap().0.registry();
    registry.assign_session(&first, summary.id).unwrap();
    let before = resources.0.writer.metadata.clone();
    assert!(
        resources
            .merge_navigation_registry()
            .unwrap_err()
            .contains("ForeignSessionTab")
    );
    assert_eq!(resources.0.writer.metadata, before);
}
#[test]
fn navigator_native_registers_exact_default_then_second_workspace_and_retains_original_service() {
    let (dir, mut resources) = empty();
    let project_root = dir.path().join("project");
    std::fs::create_dir(&project_root).unwrap();
    std::fs::write(project_root.join("preserved.txt"), "original").unwrap();
    resources
        .navigate(NavigationOperation::AddProject(project_root.clone()))
        .unwrap();
    let first = resources
        .0
        .selected
        .as_ref()
        .unwrap()
        .workspace
        .workspace
        .clone();
    let first_token = resources.0.selected.as_ref().unwrap().token.clone();
    let first_service = resources.0.selected.as_ref().unwrap().handle.identity();
    let project = resources.workspaces().projects[0].id.clone();
    assert_eq!(
        resources
            .0
            .owner
            .as_ref()
            .unwrap()
            .0
            .registry()
            .snapshot()
            .workspaces[0]
            .id,
        first
    );
    resources
        .navigate(NavigationOperation::NewWorkspace(project.clone()))
        .unwrap();
    let second = resources
        .0
        .selected
        .as_ref()
        .unwrap()
        .workspace
        .workspace
        .clone();
    assert_ne!(first, second);
    assert!(resources.0.writer.metadata.snapshots.contains_key(&second));
    assert_eq!(
        resources.workspaces().navigation.workspace_order,
        vec![first.clone(), second.clone()]
    );
    resources
        .navigate(NavigationOperation::Select(first.clone()))
        .unwrap();
    assert_eq!(resources.0.selected.as_ref().unwrap().token, first_token);
    assert_eq!(
        resources.0.selected.as_ref().unwrap().handle.identity(),
        first_service
    );
    assert_eq!(
        resources
            .0
            .owner
            .as_ref()
            .unwrap()
            .0
            .workspace_tokens()
            .len(),
        2
    );
    resources
        .navigate(NavigationOperation::Rename {
            target: NavigationRenameTarget::Project(project.clone()),
            name: "  Renamed project  ".into(),
        })
        .unwrap();
    resources
        .navigate(NavigationOperation::Rename {
            target: NavigationRenameTarget::Workspace(second.clone()),
            name: "Second workset".into(),
        })
        .unwrap();
    let original = resources.0.writer.metadata.clone();
    assert!(
        resources
            .navigate(NavigationOperation::Rename {
                target: NavigationRenameTarget::Workspace(first.clone()),
                name: "Second workset".into()
            })
            .is_err()
    );
    assert_eq!(resources.0.writer.metadata, original);
    flush(&resources);
    let adopted = minipi_backend::app::read_adopted_split(
        &UiMetadataStore::new(dir.path().join("metadata.json")),
        &resources.0.drafts,
    )
    .unwrap();
    assert_eq!(
        adopted.published.backend_state.projects[&project].display_name,
        "Renamed project"
    );
    assert_eq!(
        adopted.published.backend_state.workspaces[&second].name,
        "Second workset"
    );
    let restored = client_view_from_published(&adopted.published);
    assert_eq!(restored.active_workspace, Some(first));
    assert_eq!(
        restored.workspace_order,
        resources.0.writer.metadata.workspace_order
    );
    assert_eq!(restored.snapshots.len(), 2);
    assert_eq!(
        std::fs::read_to_string(project_root.join("preserved.txt")).unwrap(),
        "original"
    );
}
#[test]
fn navigator_native_rejects_non_directory_before_registration_and_missing_selection_keeps_owner() {
    let (dir, mut resources) = empty();
    let file = dir.path().join("plain.txt");
    std::fs::write(&file, "keep").unwrap();
    assert!(
        resources
            .navigate(NavigationOperation::AddProject(file))
            .is_err()
    );
    assert!(
        resources
            .navigate(NavigationOperation::Select(
                WorkspaceId::parse("absent").unwrap()
            ))
            .is_err()
    );
    assert!(resources.0.selected.is_none());
    assert!(
        resources
            .0
            .owner
            .as_ref()
            .unwrap()
            .0
            .registry()
            .snapshot()
            .projects
            .is_empty()
    );
    assert!(resources.workspaces().projects.is_empty());
}
