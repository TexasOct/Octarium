//! A late session-admission failure cannot resurrect an abandoned draft page.
use super::*;

#[gpui_kit::test]
fn navigation_away_invalidates_pending_creation_before_late_admission_failure(
    cx: &mut TestAppContext,
) {
    let (root, _, visual) = navigation_app(cx, true);
    settle(&root, visual);
    let held = Arc::new(Mutex::new(PendingSessionRead::default()));
    root.update_in(visual, |root, window, cx| {
        let resources = root
            .startup
            .as_mut()
            .unwrap()
            .resources_mut()
            .unwrap()
            .resources
            .as_mut()
            .unwrap();
        resources.inner.spy.lock().unwrap().held_admission = Some(held.clone());
        let project = resources.inner.workspaces.projects[0].id.clone();
        root.request_navigation(
            octarium_ui_workspace::navigation::NavigationIntent::NewWorkspace(project),
            window,
            cx,
        );
    });
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.input("Keep the abandoned draft", cx);
        window.press("enter", cx);
    });
    settle(&root, visual);
    root.read_with(visual, |root, _| {
        assert!(
            root.pending_creation
                .as_ref()
                .is_some_and(|pending| pending.admission.is_some()),
            "original creation remains cancellable while session admission is pending"
        );
    });
    root.update_in(visual, |root, window, cx| {
        root.request_navigation(
            octarium_ui_workspace::navigation::NavigationIntent::SelectWorkspace(
                WorkspaceId::parse("second").unwrap(),
            ),
            window,
            cx,
        )
    });
    settle(&root, visual);
    held.lock()
        .unwrap()
        .complete(Err("late controlled admission failure".into()));
    settle(&root, visual);
    root.read_with(visual, |root, _| {
        assert!(root.pending_creation.is_none());
        assert_eq!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .typed_client_scope()
                .map(|(key, _)| key.workspace.as_str()),
            Some("second")
        );
        assert!(
            !root
                .catalog
                .sessions
                .contains_key(&octarium_domain::SessionId::new("created"))
        );
    });
    visual.update(|window, _| assert!(window.try_find("workspace-create").is_none()));
}
