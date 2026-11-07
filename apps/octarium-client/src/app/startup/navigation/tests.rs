mod native_menu_controls;
use octarium_host::AppServices;
use octarium_ui_app::{
    client::{NativeWindowResources as _, StartupView as _},
    ports::StartupPort as _,
};

use super::*;
fn empty() -> (tempfile::TempDir, NativeStartupResources) {
    let dir = tempfile::tempdir().unwrap();
    let resources = NativeStartupResources::new(
        LocalStartup(AppServices::from_config(
            octarium_host::StartupConfig {
                metadata_path: dir.path().join("metadata.json"),
                session_root_override: Some(dir.path().join("history")),
            },
            octarium_host::RuntimeDependencies::from_registration(
                octarium_pi::test_support::registration(),
            )
            .unwrap(),
        ))
        .resolve(1),
    );
    (dir, resources)
}
/// Adds a project and then the first workspace its guided page registers, so a
/// test keeps one project row plus the workspace it navigates.
fn add_project_with_workspace(resources: &mut NativeStartupResources, root: std::path::PathBuf) {
    resources
        .navigate(NavigationOperation::AddProject(root.clone()))
        .unwrap();
    let canonical = root.canonicalize().unwrap();
    let project = resources
        .0
        .writer
        .metadata
        .projects
        .keys()
        .find(|id| id.as_path() == canonical)
        .cloned()
        .expect("registered project");
    resources
        .navigate(NavigationOperation::NewWorkspace {
            project,
            name: "Default".into(),
        })
        .unwrap();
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
    session: octarium_domain::SessionId,
) -> octarium_store::workspaces::dock::DockSnapshot {
    use octarium_store::workspaces::dock::*;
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
    use octarium_ui_app::client::{
        SessionCapture, WorkspaceCapture, WorkspaceCaptureWriter as _, WorkspaceLayoutCapture,
    };
    for snapshot_flushed in [false, true] {
        let (dir, mut resources) = empty();
        let root = dir.path().join("project");
        std::fs::create_dir(&root).unwrap();
        add_project_with_workspace(&mut resources, root.clone());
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
                    dock: crate::loader::capture::dock_to_gpui(&dock),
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
        let adopted = octarium_host::read_adopted_split(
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
    add_project_with_workspace(&mut resources, root.clone());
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
        .navigate(NavigationOperation::NewWorkspace {
            project,
            name: "Workspace 1".into(),
        })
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
    let registry = resources
        .0
        .owner
        .as_ref()
        .unwrap()
        .0
        .local()
        .expect("local fixture owner")
        .registry();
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
fn navigator_native_registers_first_then_second_workspace_and_retains_original_service() {
    let (dir, mut resources) = empty();
    let project_root = dir.path().join("project");
    std::fs::create_dir(&project_root).unwrap();
    std::fs::write(project_root.join("preserved.txt"), "original").unwrap();
    add_project_with_workspace(&mut resources, project_root.clone());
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
        .navigate(NavigationOperation::NewWorkspace {
            project: project.clone(),
            name: "Workspace 2".into(),
        })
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
    let adopted = octarium_host::read_adopted_split(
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

#[test]
fn logging_acquire_reports_first_ready_before_later_adoption_and_pending_is_silent() {
    let (_dir, mut resources) = empty();
    let project = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_filter("octarium=debug")
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    resources.0.metadata.logger = Some(logger.clone());
    add_project_with_workspace(&mut resources, project.path().into());
    assert!(resources.0.selected.is_some());
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "jsonl") {
            records.extend(
                std::fs::read_to_string(path)
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let acquired: Vec<_> = records
        .iter()
        .filter(|r| r["event"] == "workspace.acquire.result")
        .collect();
    assert_eq!(acquired.len(), 1);
    assert_eq!(acquired[0]["fields"]["reason"], "ready");
    assert_eq!(acquired[0]["fields"]["phase"], "acquire");
    assert!(acquired[0]["context"]["workspace_ref"].is_string());
}

#[test]
fn acquisition_pending_silent_and_ready_record_precedes_real_adoption_failure() {
    let (_dir, mut resources) = empty();
    let project = tempfile::tempdir().unwrap();
    add_project_with_workspace(&mut resources, project.path().into());
    let selected = resources.0.selected.as_ref().unwrap();
    let binding = selected.binding.clone();
    let handle = selected.handle.clone();
    let calls = std::cell::RefCell::new(Vec::new());
    let mut polls = 0;
    let result = wait_acquired(
        || {
            polls += 1;
            if polls < 4 {
                assert!(calls.borrow().is_empty());
                Ok(crate::workspaces::WorkspaceAcquirePoll::Pending)
            } else {
                Ok(crate::workspaces::WorkspaceAcquirePoll::Ready {
                    binding: binding.clone(),
                    handle: handle.clone(),
                })
            }
        },
        Instant::now() + Duration::from_secs(1),
        &|reason, _| calls.borrow_mut().push(reason),
    );
    assert!(result.is_ok());
    assert_eq!(*calls.borrow(), ["ready"]);
    let logs = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_filter("octarium=debug")
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    resources.0.metadata.logger = Some(logger.clone());
    let target = resources
        .0
        .selected
        .as_ref()
        .unwrap()
        .workspace
        .workspace
        .clone();
    resources
        .0
        .writer
        .activated
        .as_mut()
        .unwrap()
        .shutdown(Duration::from_secs(2))
        .unwrap();
    let context = octarium_logging::LogContext::new().with_reference(
        octarium_logging::IdentityKind::Operation,
        logger
            .reference(
                octarium_logging::IdentityKind::Operation,
                None,
                "PRIVATE_ACQUIRE_ORIGINAL",
            )
            .unwrap(),
    );
    let result = octarium_logging::LogScope::new(logger.clone(), context.clone())
        .run(|| resources.select_retained_workspace(target));
    assert!(result.is_err(), "preference adoption fails afterReady");
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            records.extend(
                std::fs::read_to_string(entry.path())
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let ready: Vec<_> = records
        .iter()
        .filter(|r| r["event"] == "workspace.acquire.result")
        .collect();
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0]["fields"]["reason"], "ready");
    assert_eq!(
        ready[0]["context"]["operation_id"],
        serde_json::to_value(context).unwrap()["operation_id"]
    );
    assert!(ready[0]["context"]["service_ref"].is_string());
    assert!(ready[0]["context"]["workspace_ref"].is_string());
}
