use super::*;

fn root_precommit_refusal(cx: &mut TestAppContext, active: bool, preferences: bool) {
    let backend = ClosingBackend::new(active);
    let (root, host, spy, mut visual) = mounted_native_app(cx, backend.clone(), None);
    {
        let mut state = spy.lock().unwrap();
        state.fail_native_admission = !preferences;
        state.fail_preferences = preferences;
        state.preferences.clear();
        state.workspace_captures.clear();
    }
    let id = octarium_domain::SessionId::new("anchor");
    let sessions = root.read_with(&visual, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let original = sessions.read().resource(&id).unwrap();
    root.update(&mut visual, |_, cx| {
        sessions
            .set_draft(
                &id,
                octarium_domain::session::DraftMode::Prompt,
                "root original draft".into(),
                cx,
            )
            .unwrap()
    });
    assert!(!visual.simulate_close());
    assert!(host.is_closing());
    if active {
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.click("window-close-confirm", cx);
        });
    }
    poll_native_root(&root, &mut visual);
    let token = backend.prepare();
    for _ in 0..100 {
        visual.run_until_parked();
        poll_native_root(&root, &mut visual);
        if !host.is_closing() {
            break;
        }
    }
    assert!(!host.is_closing());
    assert!(!root.read_with(&visual, |root, _| root.closing));
    poll_native_root(&root, &mut visual);
    let cancel = backend.next();
    assert!(
        matches!(cancel.payload,Command::CancelSessionClose{token:ref actual} if actual==&token)
    );
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    poll_native_root(&root, &mut visual);
    assert_eq!(
        sessions.read().resource(&id).unwrap().entity_id(),
        original.entity_id()
    );
    original.read_with(&visual, |r, _| {
        assert_eq!(r.drafts().prompt, "root original draft")
    });
    assert_eq!(spy.lock().unwrap().native_retired, 0);
    assert_eq!(spy.lock().unwrap().native_cancelled, 1);
    if preferences {
        let state = spy.lock().unwrap();
        assert_eq!(state.preferences.len(), 1);
        assert!(state.workspace_captures.is_empty());
        assert!(backend.pending.lock().unwrap().is_empty());
    }
}
#[gpui_kit::test]
fn root_precommit_refusal_cases(cx: &mut TestAppContext) {
    for (label, active) in [
        ("idle close withdraws original preparation", false),
        ("active confirm withdraws original preparation", true),
    ] {
        eprintln!("root precommit refusal case: {label}");
        root_precommit_refusal(cx, active, false);
        root_precommit_refusal(cx, active, true);
    }
}
#[gpui_kit::test]
fn native_close_checkpoints_managed_selection_after_preparation_and_before_shutdown(
    cx: &mut TestAppContext,
) {
    use std::sync::atomic::Ordering::SeqCst;

    use octarium_api::terminal_agents::{
        TerminalAgentKind, TerminalAgentRunId, TerminalAgentSnapshot,
    };
    fn target(node: &gpui_kit::component::dock::PanelState) -> Option<String> {
        if let gpui_kit::component::dock::PanelInfo::Panel(value) = &node.info
            && let Ok(octarium_domain::workspace::DecodedPanelPayload::Known(
                octarium_domain::workspace::WorkspacePanelPayload::ManagedTerminal {
                    restore, ..
                },
            )) = octarium_domain::workspace::decode_panel_payload(value)
        {
            return restore.locator().map(str::to_owned);
        }
        node.children.iter().find_map(target)
    }
    let runtime = terminal_runtime();
    let backend = ClosingBackend::new(false);
    let id = octarium_domain::workspace::WorkspaceTerminalId::new();
    let mut state = TerminalAgentSnapshot::starting(
        TerminalAgentRunId::new(backend.service.clone(), id.clone(), 1),
        backend.workspace.clone(),
        TerminalAgentKind::Pi,
    );
    state.resume_observed = true;
    state.resume_locator = Some("selection-at-preparation".into());
    *runtime.agent.lock().unwrap() = Some(Arc::new(state.clone()));
    let (root, _host, spy, mut visual) =
        mounted_native_app(cx, backend.clone(), Some(runtime.clone()));
    root.update_in(&mut visual, |root, window, cx| {
        let area = root
            .selected
            .as_ref()
            .unwrap()
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        root.mount_terminal_agent(
            id,
            terminals::Placement::New(current_target(&area, cx)),
            Some(TerminalAgentKind::Pi),
            window,
            cx,
        )
        .unwrap();
    });
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    spy.lock().unwrap().workspace_captures.clear();
    assert!(!visual.simulate_close());
    for _ in 0..100 {
        poll_native_root(&root, &mut visual);
        if !backend.pending.lock().unwrap().is_empty() {
            break;
        }
        visual.run_until_parked();
    }
    assert!(!backend.pending.lock().unwrap().is_empty());
    state.resume_locator = Some("selection-before-admission".into());
    *runtime.agent.lock().unwrap() = Some(Arc::new(state.clone()));
    let token = backend.prepare();
    for _ in 0..100 {
        poll_native_root(&root, &mut visual);
        if !backend.pending.lock().unwrap().is_empty() {
            break;
        }
        visual.run_until_parked();
    }
    let commit = backend.next();
    assert!(
        matches!(&commit.payload, Command::CommitSessionClose { token: actual } if actual == &token)
    );
    assert_eq!(
        spy.lock()
            .unwrap()
            .workspace_captures
            .last()
            .and_then(|c| target(&c.layout.dock.center))
            .as_deref(),
        Some("selection-before-admission")
    );
    state.resume_locator = Some("selection-before-shutdown".into());
    *runtime.agent.lock().unwrap() = Some(Arc::new(state));
    commit
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    for _ in 0..100 {
        poll_native_root(&root, &mut visual);
        if runtime.requests.load(SeqCst) > 0 {
            break;
        }
        visual.run_until_parked();
    }
    assert!(runtime.requests.load(SeqCst) > 0);
    let spy = spy.lock().unwrap();
    let final_capture = spy.workspace_captures.last().unwrap();
    assert_eq!(
        target(&final_capture.layout.dock.center).as_deref(),
        Some("selection-before-shutdown")
    );
    assert!(
        final_capture
            .sessions
            .iter()
            .any(|session| session.id.0 == "anchor"),
        "the final checkpoint must preserve original native session observations"
    );
    assert!(runtime.writes.lock().unwrap().is_empty());
    runtime.reaped.store(true, SeqCst);
}

#[gpui_kit::test]
fn rework_root_terminal_physically_settles_before_native_bundle_retirement(
    cx: &mut TestAppContext,
) {
    let runtime = terminal_runtime();
    let backend = ClosingBackend::new(false);
    let (root, host, spy, mut visual) = mounted_native_app(cx, backend, Some(runtime.clone()));
    mount_test_terminal(
        &root,
        &octarium_domain::workspace::WorkspaceTerminalId::new(),
        &mut visual,
    );
    // This root has no Session presentations; the terminal still has its admitted start guard.
    let retained = root.update(&mut visual, |root, _| root.selected.take());
    spy.lock().unwrap().preferences.clear();
    assert!(!visual.simulate_close());
    poll_native_root(&root, &mut visual);
    std::thread::sleep(std::time::Duration::from_millis(2));
    poll_native_root(&root, &mut visual);
    assert!(root.read_with(&visual, |root, _| root.selected.is_none()));
    assert_eq!(spy.lock().unwrap().preferences.len(), 1);
    assert!(runtime.requests.load(std::sync::atomic::Ordering::SeqCst) > 0);
    assert_eq!(
        spy.lock().unwrap().native_retired,
        0,
        "Backend/writers must retain the original bundle while terminal cleanup is blocked"
    );
    assert!(host.is_closing());
    runtime
        .reaped
        .store(true, std::sync::atomic::Ordering::SeqCst);
    for _ in 0..100 {
        visual.run_until_parked();
        poll_native_root(&root, &mut visual);
        if spy.lock().unwrap().native_retired == 1 {
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(spy.lock().unwrap().native_retired, 1);
    {
        let state = spy.lock().unwrap();
        assert!(state.retirement_deadline.unwrap() > state.native_deadline.unwrap());
    }
    drop(retained);
}
