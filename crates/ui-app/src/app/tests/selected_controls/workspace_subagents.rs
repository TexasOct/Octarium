use super::*;

#[gpui_kit::test]
fn drawer_subagents_menu_acquires_the_browser_before_any_panel_is_open(cx: &mut TestAppContext) {
    let backend = empty_subagents_backend();
    let (root, _, cx) = mounted_app_with_empty(cx, backend.clone(), None, true);
    poll_app(&root, cx);
    assert_empty_browser_sessions(&root, &backend, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("chrome-title").label(), Some("Octarium"));
        assert!(window.try_find("open-subagents").is_none());
        window.click("toggle-workspace-files", cx);
        window.render_frame(cx);
        assert!(window.try_find("sa-workspace-browser").is_none());
        assert!(window.find("drawer-menu-subagents").visible());
        window.click("drawer-menu-subagents", cx);
    });
    poll_app(&root, cx);
    assert_empty_browser_sessions(&root, &backend, cx);
    let browser = root.read_with(cx, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .subagents_drawer()
            .unwrap()
            .entity_id()
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("sa-workspace-browser").visible());
        window.click("drawer-menu-files", cx);
        window.render_frame(cx);
        assert!(window.find("files-card").visible());
        window.click("drawer-menu-subagents", cx);
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert_eq!(
            root.selected
                .as_ref()
                .unwrap()
                .subagents_drawer()
                .unwrap()
                .entity_id(),
            browser
        );
    });
}

#[gpui_kit::test]
fn dock_request_opens_the_subagents_card_beside_the_files_card(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend, None);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("subagents-card").is_none(),
            "the docked panel starts closed"
        );
        assert!(window.try_find("open-subagents").is_none());
        assert!(
            window.try_find("open-subagents-count").is_none(),
            "a conversation without agents has no count badge"
        );
        // The files card lives in the workspace panel, which starts hidden.
        window.click("toggle-workspace-files", cx);
    });
    root.update(cx, |root, cx| {
        root.selected.as_ref().unwrap().request_subagents(cx);
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let key =
            octarium_ui_subagents::host::browser_key(features.dock.registry().scope()).unwrap();
        let registration = features
            .registrations
            .get(&key)
            .expect("the request registers the docked subagents panel");
        assert!(
            features.dock.is_mounted(registration, cx),
            "the retained owner handles the dock request"
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("subagents-card").visible());
        assert_eq!(
            window.find("subagents-card-title").label(),
            Some("Subagents")
        );
        assert!(window.try_find("open-subagents").is_none());
        assert!(window.find("files-card").visible());
        assert!(window.try_find("files-card-heading").is_none());
        assert!(window.try_find("files-card-root").is_none());
        // Even an unsplit dock retains its tabs in the pane, below the window
        // controls. The same row remains reachable for switching panels.
        let band = window.find("conversation-chrome").bounds();
        let workspace = window.find("workspace-window").bounds();
        assert!(window.try_find("dock-tab-strip").is_none());
        let tab = window.within("dock-area").find(0usize).bounds();
        assert!(tab.top() >= workspace.top());
        assert!(tab.top() >= band.bottom());
        window.within("dock-area").click(0usize, cx);
        window.render_frame(cx);
        assert!(window.try_find("subagents-card").is_none());
        window.within("dock-area").click(1usize, cx);
        window.render_frame(cx);
        assert!(window.find("subagents-card").visible());
    });
}

fn empty_subagents_backend() -> Arc<ClosingBackend> {
    let backend = ClosingBackend::new(false);
    backend
        .hub
        .publish(|state| {
            state.sessions.clear();
            octarium_api::events::BackendEvent::RegistryChanged(state.registry.clone())
        })
        .unwrap();
    backend
}
fn assert_empty_browser_sessions(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    backend: &ClosingBackend,
    cx: &gpui_kit::VisualTestContext,
) {
    root.read_with(cx, |root, _| {
        let sessions = root.selected.as_ref().unwrap().sessions.read();
        assert!(sessions.open_ids().is_empty());
        assert!(sessions.focused().is_none());
        assert!(root.catalog.selected.is_none());
    });
    assert_eq!(
        backend.opens.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "workspace browser open/restore/placement must never issue OpenSession"
    );
}

#[gpui_kit::test]
fn workspace_subagents_zero_sessions_dock_restore_and_placement_reuse(cx: &mut TestAppContext) {
    let backend = empty_subagents_backend();
    let (root, _, cx) = mounted_app_with_empty(cx, backend.clone(), None, true);
    assert_empty_browser_sessions(&root, &backend, cx);
    let (browser, saved) = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.request_subagents(cx);
        f.poll_subagents(window, cx).unwrap();
        let browser = f.subagents.browser.as_ref().unwrap().clone();
        assert_eq!(browser.read(cx).scope(), None);
        let key = octarium_ui_subagents::host::browser_key(f.dock.registry().scope()).unwrap();
        assert!(f.dock.is_mounted(&f.registrations[&key], cx));
        assert!(contains_slot(
            &f.dock,
            &octarium_domain::workspace::WorkspaceTabKey::SubagentsBrowser,
            cx
        ));
        (browser, f.dock.capture(cx))
    });
    assert_empty_browser_sessions(&root, &backend, cx);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.request_subagents_sidebar(cx);
        f.poll_subagents(window, cx).unwrap();
        assert_eq!(
            f.subagents.sidebar.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(
            f.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        let report = f.dock.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        f.poll_subagents(window, cx).unwrap();
        let key = octarium_ui_subagents::host::browser_key(f.dock.registry().scope()).unwrap();
        assert!(f.dock.is_mounted(&f.registrations[&key], cx));
        assert_eq!(
            f.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        f.request_subagents(cx);
        f.poll_subagents(window, cx).unwrap();
        assert!(f.subagents.sidebar.is_none());
        assert_eq!(
            f.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
    });
    assert_empty_browser_sessions(&root, &backend, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("sa-workspace-browser").visible());
        assert!(window.try_find("open-subagents").is_none());
    });
}

#[gpui_kit::test]
fn workspace_subagents_late_discovery_from_empty_workspace_keeps_browser_and_all_scope(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    rework_publish_tree(&backend, "anchor", "Late child");
    let late = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot
        .sessions[0]
        .clone();
    backend
        .hub
        .publish(|state| {
            state.sessions.clear();
            octarium_api::events::BackendEvent::RegistryChanged(state.registry.clone())
        })
        .unwrap();
    let (root, _, cx) = mounted_app_with_empty(cx, backend.clone(), None, true);
    root.update(cx, |root, cx| {
        root.selected
            .as_ref()
            .unwrap()
            .request_subagents_sidebar(cx)
    });
    poll_app(&root, cx);
    assert_empty_browser_sessions(&root, &backend, cx);
    let browser = root.read_with(cx, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .subagents
            .browser
            .as_ref()
            .unwrap()
            .clone()
    });
    backend
        .hub
        .publish(|state| {
            state.sessions.push(late.clone());
            octarium_api::events::BackendEvent::SessionChanged(late)
        })
        .unwrap();
    root.update_in(cx, |root, window, cx| {
        root.pending_eligible.push((
            root.selected_scope.clone().unwrap(),
            vec![SessionCapture {
                id: summary("anchor").id,
                summary: summary("anchor"),
                prompt: "late draft".into(),
                displayed: None,
            }],
        ));
        root.drain_eligible(window, cx);
    });
    for _ in 0..3 {
        poll_app(&root, cx);
        cx.run_until_parked();
    }
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(browser.read(cx).scope(), None);
        let id = octarium_domain::SessionId::new("anchor");
        assert_eq!(
            f.subagents.overviews[&id]
                .read(cx)
                .agent_label(&rework_identity(&id)),
            Some("Late child".into())
        );
        assert!(
            f.sessions.read().focused().is_none(),
            "discovery never steals main focus"
        );
        assert_eq!(
            f.sessions
                .read()
                .resource(&id)
                .unwrap()
                .read_with(cx, |r, _| r.drafts().prompt.clone()),
            "late draft"
        );
    });
}

#[gpui_kit::test]
fn workspace_subagents_browser_survives_retiring_former_anchor(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(true);
    rework_publish_tree(&backend, "anchor", "Anchor child");
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    root.update(cx, |root, cx| {
        root.selected
            .as_ref()
            .unwrap()
            .request_subagents_sidebar(cx)
    });
    poll_app(&root, cx);
    let browser = root.read_with(cx, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .subagents
            .browser
            .as_ref()
            .unwrap()
            .clone()
    });
    browser.update(cx, |b, cx| b.select_scope(None, cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    let pending = pending_session_commit(&root, &backend, cx);
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 5 }))
        .unwrap();
    poll_app(&root, cx);
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.subagents.sidebar.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(browser.read(cx).scope(), None);
        assert!(
            !f.subagents
                .overviews
                .contains_key(&octarium_domain::SessionId::new("anchor"))
        );
    });
}

#[gpui_kit::test]
fn workspace_subagents_main_focus_and_placement_keep_chosen_source(cx: &mut TestAppContext) {
    let (root, browser, _, cx) = rework_browser_with_b(cx);
    let chosen = octarium_domain::SessionId::new("B");
    browser.update(cx, |b, cx| b.select_scope(Some(chosen.clone()), cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.open_session(&chosen, None, window, cx).unwrap();
        f.request_subagents_sidebar(cx);
        f.poll_subagents(window, cx).unwrap();
        assert_eq!(
            f.subagents.sidebar.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(browser.read(cx).scope(), Some(&chosen));
        f.sessions
            .focus(&octarium_domain::SessionId::new("anchor"), cx);
        f.request_subagents(cx);
        f.poll_subagents(window, cx).unwrap();
        assert_eq!(
            f.subagents.browser.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        assert_eq!(browser.read(cx).scope(), Some(&chosen));
        assert_eq!(
            f.sessions.read().focused(),
            Some(&octarium_domain::SessionId::new("anchor"))
        );
    });
}

#[gpui_kit::test]
fn workspace_subagents_stale_dormant_hydration_cannot_adopt_replacement_seed(
    cx: &mut TestAppContext,
) {
    let (root, browser, backend, cx) = rework_browser_with_b(cx);
    assert_eq!(
        backend.opens.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "creating browser with dormant eligible sources issues no additional OpenSession"
    );
    let sessions = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let held = sessions.read();
    let id = octarium_domain::SessionId::new("B");
    browser.update(cx, |browser, cx| browser.select_scope(Some(id.clone()), cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    root.update(cx, |root, _| {
        root.selected
            .as_mut()
            .unwrap()
            .subagents
            .eligible
            .get_mut(&id)
            .unwrap()
            .prompt = "replacement seed".into();
    });
    drop(held);
    poll_app(&root, cx);
    assert!(
        sessions.read().resource(&id).is_none(),
        "old queued hydration must not acquire replacement seed"
    );
    assert_eq!(backend.opens.load(std::sync::atomic::Ordering::SeqCst), 1);
    browser.update(cx, |browser, cx| browser.select_scope(Some(id.clone()), cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    poll_app(&root, cx);
    root.read_with(cx, |_, cx| {
        assert_eq!(
            sessions
                .read()
                .resource(&id)
                .unwrap()
                .read_with(cx, |r, _| r.drafts().prompt.clone()),
            "replacement seed"
        );
    });
}

#[gpui_kit::test]
fn workspace_subagents_placement_waits_for_original_dock_close_fence(cx: &mut TestAppContext) {
    let backend = empty_subagents_backend();
    let (root, _, cx) = mounted_app_with_empty(cx, backend.clone(), None, true);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.request_subagents(cx);
        f.poll_subagents(window, cx).unwrap();
        let browser = f.subagents.browser.as_ref().unwrap().clone();
        let key = octarium_ui_subagents::host::browser_key(f.dock.registry().scope()).unwrap();
        let registration = f.registrations[&key].clone();
        let original = f.dock.request_close(&registration, cx).unwrap();
        f.request_subagents_sidebar(cx);
        f.poll_subagents(window, cx).unwrap();
        assert!(f.dock.is_mounted(&registration, cx));
        assert!(
            f.subagents.sidebar.is_none(),
            "pending exact close must not mount the same browser in a second host"
        );
        assert!(f.dock.is_close_current(&original, cx));
        assert!(f.dock.resolve_close(
            &original,
            octarium_ui_framework::CloseResolution::Cancelled,
            window,
            cx
        ));
        f.poll_subagents(window, cx).unwrap();
        assert!(!f.dock.is_mounted(&registration, cx));
        assert_eq!(
            f.subagents.sidebar.as_ref().unwrap().entity_id(),
            browser.entity_id()
        );
        f.request_subagents(cx);
        f.poll_subagents(window, cx).unwrap();
        assert!(f.registrations[&key].same_instance(&registration));
        assert!(f.dock.is_mounted(&registration, cx));
        assert!(f.subagents.sidebar.is_none());
    });
    assert_empty_browser_sessions(&root, &backend, cx);
}

#[gpui_kit::test]
fn workspace_subagents_fresh_owner_restores_browser_without_session_membership(
    cx: &mut TestAppContext,
) {
    let backend = empty_subagents_backend();
    let (root, _, cx) = mounted_app_with_empty(cx, backend.clone(), None, true);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.open_workspace_subagents(window, cx).unwrap();
        let original = f.subagents.browser.as_ref().unwrap().entity_id();
        let saved = f.dock.capture(cx);
        let sessions = octarium_ui_sessions::SessionsHandle::from_backend(
            backend.clone(),
            backend.workspace.clone(),
            None,
        )
        .unwrap();
        let files = octarium_ui_files::FilesSurface::new(
            octarium_ui_files::WorkspaceService::new(backend.workspace.workspace.clone(), |_| {
                Ok(vec![])
            }),
            Arc::new(Files),
            "Files".into(),
            vec![],
            window,
            cx,
        )
        .unwrap();
        let mut fresh = SelectedFeatures::new(
            sessions,
            files,
            f.navigator.clone(),
            octarium_ui_framework::PanelRegistry::default(),
            MaterialCallbacks(std::rc::Rc::new(|_, _, _| {})),
            window,
            cx,
        )
        .unwrap();
        assert!(fresh.subagents.browser.is_none());
        let report = fresh.dock.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        fresh.poll_subagents(window, cx).unwrap();
        let restored = fresh.subagents.browser.as_ref().unwrap();
        assert_ne!(
            restored.entity_id(),
            original,
            "factory creates a browser in the fresh workspace owner"
        );
        assert_eq!(restored.read(cx).scope(), None);
        assert!(fresh.sessions.read().open_ids().is_empty());
        assert!(fresh.sessions.read().focused().is_none());
        let key = octarium_ui_subagents::host::browser_key(fresh.dock.registry().scope()).unwrap();
        assert!(fresh.dock.is_mounted(&fresh.registrations[&key], cx));
        assert!(contains_slot(
            &fresh.dock,
            &octarium_domain::workspace::WorkspaceTabKey::SubagentsBrowser,
            cx
        ));
    });
    assert_empty_browser_sessions(&root, &backend, cx);
}
