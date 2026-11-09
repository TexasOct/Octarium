use super::*;

fn navigator_removal_case(cx: &mut TestAppContext, remove_project: bool, failure: Option<bool>) {
    use std::rc::Rc;

    use octarium_domain::workspace::{
        ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId,
    };
    use octarium_ui_workspace::navigation::{Navigator, ProjectRow, WorkspaceRow};
    let backend = ClosingBackend::new(false);
    let (root, _, spy, mut visual) = mounted_native_app(cx, backend, None);
    spy.lock().unwrap().navigation_removal_failure = failure;
    let logs = tempfile::tempdir().unwrap();
    let guard = octarium_logging::start(
        octarium_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    root.update(&mut visual, |root, _| root.set_logger(Some(logger.clone())));
    let other = WorkspaceId::parse("other").unwrap();
    let project = ProjectId::from_persisted_path(std::path::Path::new("/selected")).unwrap();
    root.update_in(&mut visual, |view, window, cx| {
        view.enable_native(window, cx);
        let metadata = ProjectMetadata {
            id: project.clone(),
            display_name: "Project".into(),
            description: None,
        };
        let definition = WorkspaceDefinition {
            id: other.clone(),
            project_id: project.clone(),
            name: "Other".into(),
            session_ids: vec![],
        };
        let resources = view
            .startup
            .as_mut()
            .unwrap()
            .resources_mut()
            .unwrap()
            .resources
            .as_mut()
            .unwrap();
        resources.workspaces.projects = vec![metadata];
        resources.workspaces.workspaces = vec![definition];
        resources.workspaces.navigation.project_order = vec![project.clone()];
        resources.workspaces.navigation.workspace_order = vec![other.clone()];
        let navigator = cx.new(|_| {
            Navigator::new(
                vec![ProjectRow {
                    id: project.clone(),
                    display_name: "Project".into(),
                    workspaces: vec![WorkspaceRow {
                        id: other.clone(),
                        name: "Other".into(),
                    }],
                }],
                None,
            )
        });
        let weak = cx.weak_entity();
        let scope = view.selected_scope.clone().unwrap();
        let callbacks = MaterialCallbacks(Rc::new(move |intent, window, cx| {
            let _ = weak.update(cx, |view, cx| {
                view.material_intent(&scope, intent, window, cx)
            });
        }));
        let prior = view.selected.as_ref().unwrap();
        let mut features = SelectedFeatures::new(
            prior.sessions.clone(),
            prior.files.clone(),
            navigator.clone().into(),
            octarium_ui_framework::PanelRegistry::default(),
            callbacks,
            window,
            cx,
        )
        .unwrap();
        view._subscriptions
            .push(features.navigation_subscription.take().unwrap());
        let slots = octarium_ui_shell::ShellSlots {
            navigator: navigator.clone().into(),
            center: features.dock.mount(),
            workspace: Some(features.files.mount()),
        };
        view.navigator = Some(navigator);
        view.shell
            .update(cx, |shell, cx| shell.hydrate_slots(slots, cx));
        view.selected = Some(features);
    });
    let click_remove = |visual: &mut gpui_kit::VisualTestContext| {
        visual.update(|window, cx| {
            window.render_frame(cx);
            let menu = if remove_project {
                format!("project-menu-{}", project.as_path().display())
            } else {
                format!("workspace-menu-{}", other.as_str())
            };
            window.hover(
                if remove_project {
                    format!("project-row-{}", project.as_path().display())
                } else {
                    format!("workspace-row-{}", other.as_str())
                },
                cx,
            );
            window.render_frame(cx);
            window.click(menu, cx);
            window.render_frame(cx);
            window.within("popup-menu").click(2usize, cx);
        });
        visual.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("navigation-remove-confirm").visible());
        });
    };
    click_remove(&mut visual);
    let (original_context, original_started) = root.read_with(&visual, |root, _| {
        let (context, started) = root.removal.as_ref().unwrap().logging_origin();
        (context.clone(), started)
    });
    std::thread::sleep(std::time::Duration::from_millis(12));
    visual.update(|window, cx| window.click("navigation-remove-cancel", cx));
    poll_native_root(&root, &mut visual);
    assert_eq!(spy.lock().unwrap().navigation_removals, 0);
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(
        guard
            .shutdown(std::time::Duration::from_millis(500))
            .is_completed()
    );
    let mut cancelled = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            assert!(!text.contains("PRIVATE_"));
            cancelled.extend(
                text.lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
                    .filter(|r| r["event"] == "workspace.removal.cancelled"),
            );
        }
    }
    assert_eq!(cancelled.len(), 1);
    let event = &cancelled[0];
    assert_eq!(event["fields"]["origin"], "user");
    assert_eq!(event["fields"]["effect"], "none");
    assert_eq!(event["fields"]["phase"], "decision");
    assert_eq!(event["fields"]["reason"], "declined");
    assert_eq!(event["fields"]["committed"], false);
    let elapsed = event["fields"]["duration_ms"].as_u64().unwrap();
    assert!(elapsed >= 12 && elapsed <= original_started.elapsed().as_millis() as u64);
    assert_eq!(
        event["context"],
        serde_json::to_value(original_context).unwrap()
    );
    root.update(&mut visual, |root, _| root.set_logger(None));
    click_remove(&mut visual);
    visual.update(|window, cx| window.click("navigation-remove-confirm", cx));
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        poll_native_root(&root, &mut visual);
        visual.run_until_parked();
        if root.read_with(&visual, |view, _| {
            view.removal.is_none() || view.removal.as_ref().is_some_and(|r| r.failed())
        }) {
            break;
        }
        assert!(std::time::Instant::now() < limit);
        std::thread::yield_now();
    }
    assert_eq!(spy.lock().unwrap().navigation_removals, 1);
    if let Some(uncertain) = failure {
        assert_eq!(root.read_with(&visual, |view, _| view.closing), uncertain);
        assert_eq!(
            root.read_with(&visual, |view, _| view.removal.is_some()),
            uncertain
        );
        visual.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.find("other").visible());
        });
        return;
    }
    visual.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("other").is_none());
        assert!(window.try_find("navigation-remove-confirm").is_none());
    });
    assert!(root.read_with(&visual, |view, _| view.selected.is_some()));
}

#[gpui_kit::test]
fn navigator_removal_cases(cx: &mut TestAppContext) {
    for (label, remove_project, failure) in [
        (
            "workspace remove confirms, cancels, and refreshes retained rows",
            false,
            None,
        ),
        ("project remove routes one cascade confirmation", true, None),
        (
            "pre-effect refusal preserves rows and reopens admission",
            false,
            Some(false),
        ),
        (
            "uncertain removal preserves rows and keeps admission closed",
            false,
            Some(true),
        ),
    ] {
        eprintln!("navigator removal case: {label}");
        navigator_removal_case(cx, remove_project, failure);
    }
}
