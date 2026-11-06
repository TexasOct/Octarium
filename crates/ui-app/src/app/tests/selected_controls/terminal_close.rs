use super::*;

fn without_terminal(state: &mut gpui_kit::component::dock::PanelState) {
    state.children.retain(|child| !matches!(&child.info, gpui_kit::component::dock::PanelInfo::Panel(value) if value.get("kind").and_then(|kind| kind.as_str()) == Some("terminal")));
    if let gpui_kit::component::dock::PanelInfo::Tabs { active_index } = &mut state.info {
        *active_index = (*active_index).min(state.children.len().saturating_sub(1));
    }
    for child in &mut state.children {
        without_terminal(child);
    }
}
#[gpui_kit::test]
fn managed_terminal_names_refresh_in_the_real_dock_without_forcing_a_root_redraw(
    cx: &mut TestAppContext,
) {
    use octarium_api::{
        identity::ServiceId,
        terminal_agents::{TerminalAgentKind, TerminalAgentRunId, TerminalAgentSnapshot},
    };
    let runtime = terminal_runtime();
    let (root, _, cx) = mounted_app(cx, ClosingBackend::new(false), Some(runtime.clone()));
    let id = octarium_domain::workspace::WorkspaceTerminalId::parse("live-named-terminal").unwrap();
    let mut state = root.read_with(cx, |root, _| {
        let workspace = root
            .selected
            .as_ref()
            .unwrap()
            .sessions
            .read()
            .typed_client_scope()
            .unwrap()
            .0
            .clone();
        TerminalAgentSnapshot::starting(
            TerminalAgentRunId::new(
                ServiceId {
                    backend: workspace.backend.clone(),
                    epoch: 1,
                },
                id.clone(),
                1,
            ),
            workspace,
            TerminalAgentKind::ClaudeCode,
        )
    });
    state.revision = 1;
    state.session_name = Some("Initial native name".into());
    *runtime.agent.lock().unwrap() = Some(Arc::new(state.clone()));
    root.update_in(cx, |root, window, cx| {
        let area = root
            .selected
            .as_ref()
            .unwrap()
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        let target = current_target(&area, cx);
        root.mount_terminal_agent(
            id.clone(),
            terminals::Placement::New(target),
            Some(state.kind),
            window,
            cx,
        )
        .unwrap();
    });
    cx.run_until_parked();
    poll_app(&root, cx);
    let title_id = format!("terminal-agent-name-{}", id.as_str());
    cx.update(|window, _| {
        assert_eq!(
            window.find(title_id.clone()).value(),
            Some("Initial native name")
        )
    });
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_session(&octarium_domain::SessionId::new("anchor"), None, window, cx)
            .unwrap();
    });
    for _ in 0..3 {
        cx.update(|window, app| window.draw(app).clear(app));
    }
    for (revision, kind, name) in [
        (2, TerminalAgentKind::ClaudeCode, Some("Claude renamed")),
        (3, TerminalAgentKind::Codex, Some("Codex generated title")),
        (4, TerminalAgentKind::Pi, Some("Pi renamed while idle")),
        (5, TerminalAgentKind::Pi, None),
    ] {
        state.revision = revision;
        state.kind = kind;
        state.session_name = name.map(str::to_owned);
        *runtime.agent.lock().unwrap() = Some(Arc::new(state.clone()));
        root.update_in(cx, |root, _, cx| root.poll_terminals(cx));
        cx.run_until_parked();
        cx.update(|window, app| {
            // Unlike render_frame(), draw does not force refresh of the Dock owner.
            window.draw(app).clear(app);
            assert_eq!(
                window.find(title_id.clone()).value(),
                Some(name.unwrap_or(kind.name()))
            );
        });
    }
    assert!(runtime.writes.lock().unwrap().is_empty());
    runtime
        .reaped
        .store(true, std::sync::atomic::Ordering::SeqCst);
}

#[gpui_kit::test]
fn painted_terminal_close_waits_for_cleanup_reuses_entity_and_rejects_stale_completion(
    cx: &mut TestAppContext,
) {
    painted_terminal_close_persistence(cx, false);
}

#[gpui_kit::test]
fn terminal_close_during_native_cleanup_does_not_schedule_mutated_layout(cx: &mut TestAppContext) {
    painted_terminal_close_persistence(cx, true);
}

fn painted_terminal_close_persistence(cx: &mut TestAppContext, native_cleanup: bool) {
    use std::sync::atomic::Ordering::SeqCst;
    let runtime = terminal_runtime();
    let backend = ClosingBackend::new(false);
    let (root, spy, cx) = mounted_app(cx, backend, Some(runtime.clone()));
    root.update_in(cx, |root, window, cx| root.enable_native(window, cx));
    let id = octarium_domain::workspace::WorkspaceTerminalId::parse("real-terminal").unwrap();
    mount_test_terminal(&root, &id, cx);
    let panel = root.read_with(cx, |root, _| {
        root.terminals
            .get(root.terminal_active.as_ref().unwrap(), &id)
            .unwrap()
            .clone()
    });
    mount_test_terminal(&root, &id, cx);
    assert_eq!(spy.lock().unwrap().terminal_calls, 1);
    assert_eq!(runtime.starts.load(SeqCst), 1);
    assert_eq!(
        root.read_with(cx, |root, _| root
            .terminals
            .get(root.terminal_active.as_ref().unwrap(), &id)
            .unwrap()
            .entity_id()),
        panel.entity_id()
    );
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    root.update_in(cx, |root, window, cx| {
        let area = root
            .selected
            .as_ref()
            .unwrap()
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        let target = current_target(&area, cx);
        assert!(
            root.mount_terminal(id.clone(), terminals::Placement::New(target), window, cx)
                .is_err(),
            "a queued close refuses duplicate opening"
        );
        assert_eq!(
            runtime.requests.load(SeqCst),
            0,
            "failed duplicate open cannot start shutdown before original close dispatch"
        );
    });
    poll_app(&root, cx);
    let (old_request, registration) = root.read_with(cx, |root, cx| {
        assert_eq!(root.terminal_closes.len(), 1);
        let close = &root.terminal_closes[0];
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .dock
                .is_mounted(&close.registration, cx)
        );
        (
            close.request.as_ref().unwrap().clone(),
            close.registration.clone(),
        )
    });
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(&root, cx);
    assert_eq!(runtime.requests.load(SeqCst), 1);
    root.read_with(cx, |root, _| assert_eq!(root.terminal_closes.len(), 1));
    assert!(spy.lock().unwrap().workspace_captures.is_empty());
    root.update(cx, |root, _| root.closing = native_cleanup);
    runtime.reaped.store(true, SeqCst);
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let spy = spy.lock().unwrap();
        if native_cleanup {
            assert!(
                spy.workspace_captures.is_empty(),
                "native cleanup preserves the retained restart capture"
            );
        } else {
            assert_eq!(spy.workspace_captures.len(), 1);
            assert_eq!(
                spy.workspace_captures[0].layout.dock,
                root.selected.as_ref().unwrap().dock.capture(cx)
            );
        }
    });
    root.update(cx, |root, _| root.closing = false);
    root.read_with(cx, |root, cx| {
        assert!(root.terminal_closes.is_empty());
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .dock
                .registry()
                .get(registration.key())
                .is_none()
        );
        assert!(!contains_slot(
            &root.selected.as_ref().unwrap().dock,
            &octarium_domain::workspace::WorkspaceTabKey::terminal(id.clone()),
            cx
        ));
    });
    let replacement = terminal_runtime();
    spy.lock().unwrap().terminal = Some(replacement.clone());
    mount_test_terminal(&root, &id, cx);
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        assert!(!features.dock.resolve_close(
            &old_request,
            octarium_ui_framework::CloseResolution::Accepted,
            window,
            cx
        ));
        assert!(contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::terminal(id.clone()),
            cx
        ));
        assert_ne!(
            root.terminals
                .get(root.terminal_active.as_ref().unwrap(), &id)
                .unwrap()
                .entity_id(),
            panel.entity_id()
        );
    });
    assert_eq!(replacement.requests.load(SeqCst), 0);
    // Layout removal cannot drop the admitted resource or its registration.
    let saved = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let saved = features.dock.capture(cx);
        let mut omitted = saved.clone();
        without_terminal(&mut omitted.center);
        let report = features
            .dock
            .restore(&omitted, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        saved
    });
    poll_app(&root, cx);
    assert_eq!(replacement.requests.load(SeqCst), 1);
    root.read_with(cx, |root, _| {
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .dock
                .registry()
                .get(registration.key())
                .is_some()
        )
    });
    // Reattaching the exact settling registration does not evade its original
    // cleanup. Once it settles, that same instance is removed and retired.
    root.update_in(cx, |root, window, cx| {
        let report = root
            .selected
            .as_mut()
            .unwrap()
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
    });
    replacement.reaped.store(true, SeqCst);
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(features.dock.registry().get(registration.key()).is_none());
        assert!(!contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::terminal(id.clone()),
            cx
        ));
        assert!(root.terminal_closes.is_empty());
    });
}

#[gpui_kit::test]
fn shell_exit_closes_its_terminal_tab_through_the_owner_close_request(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering::SeqCst;

    let runtime = terminal_runtime();
    let backend = ClosingBackend::new(false);
    let (root, spy, cx) = mounted_app(cx, backend, Some(runtime.clone()));
    let id = octarium_domain::workspace::WorkspaceTerminalId::parse("exited-terminal").unwrap();
    mount_test_terminal(&root, &id, cx);
    // A live shell keeps its tab across ordinary poll passes.
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert!(root.terminal_closes.is_empty());
        assert!(
            root.terminals
                .get(root.terminal_active.as_ref().unwrap(), &id)
                .is_some()
        );
    });
    runtime.exited.store(true, SeqCst);
    // The observed exit becomes the tab's ordinary close request; the panel is
    // retained until its physical cleanup completes.
    poll_app(&root, cx);
    assert_eq!(runtime.requests.load(SeqCst), 1);
    root.read_with(cx, |root, cx| {
        assert_eq!(root.terminal_closes.len(), 1);
        assert!(
            root.terminal_closes[0].request.is_some(),
            "exit close uses the same owner request as the tab control"
        );
        assert!(
            root.terminals
                .get(root.terminal_active.as_ref().unwrap(), &id)
                .is_none(),
            "the retiring registry owns the panel until cleanup ends"
        );
        assert!(
            contains_slot(
                &root.selected.as_ref().unwrap().dock,
                &octarium_domain::workspace::WorkspaceTabKey::terminal(id.clone()),
                cx
            ),
            "a pending close keeps the tab mounted"
        );
    });
    poll_app(&root, cx);
    assert_eq!(
        runtime.requests.load(SeqCst),
        1,
        "a second poll pass must not request the same exit again"
    );
    runtime.reaped.store(true, SeqCst);
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        assert!(root.terminal_closes.is_empty());
        let features = root.selected.as_ref().unwrap();
        assert!(
            features
                .dock
                .registry()
                .get(
                    &octarium_ui_terminal::terminal_key(features.dock.registry().scope(), &id)
                        .unwrap()
                )
                .is_none()
        );
        assert!(!contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::terminal(id.clone()),
            cx
        ));
        assert_eq!(spy.lock().unwrap().terminal_calls, 1);
    });
}

#[gpui_kit::test]
fn saved_terminal_adopts_original_request_without_moving_active_tab_or_focus(
    cx: &mut TestAppContext,
) {
    saved_terminal_restoration(cx, false);
}

#[gpui_kit::test]
fn managed_terminal_restore_forwards_exact_target_and_persists_later_selection(
    cx: &mut TestAppContext,
) {
    saved_terminal_restoration(cx, true);
}

fn saved_terminal_restoration(cx: &mut TestAppContext, managed: bool) {
    use std::sync::atomic::Ordering::SeqCst;

    use gpui_kit::Focusable as _;
    use octarium_api::terminal_agents::{
        TerminalAgentKind, TerminalAgentRestore, TerminalAgentRunId, TerminalAgentSnapshot,
    };
    let runtime = terminal_runtime();
    let (root, spy, cx) = mounted_app(cx, ClosingBackend::new(false), Some(runtime.clone()));
    if managed {
        // Production installs the capture owner before restoring dock leaves.
        // Otherwise the initial dirty intent enters the unavailable-owner retry
        // backoff, which is a different control from metadata deduplication.
        root.update_in(cx, |root, window, cx| root.enable_native(window, cx));
    }
    let id = octarium_domain::workspace::WorkspaceTerminalId::parse("restored-terminal").unwrap();
    let restore = TerminalAgentRestore::new(TerminalAgentKind::Pi)
        .with_locator(Some("exact-original-native-target".into()));
    let (request, expected, focus) = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let anchor = features
            .sessions
            .panel(&octarium_domain::SessionId::new("anchor"))
            .unwrap();
        let focus = anchor.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        let mut saved = features.dock.capture(cx);
        let payload = if managed {
            octarium_domain::workspace::WorkspacePanelPayload::ManagedTerminal {
                id: id.clone(),
                restore: restore.clone(),
            }
        } else {
            octarium_domain::workspace::WorkspacePanelPayload::Terminal(id.clone())
        };
        let leaf = octarium_ui_framework::encode_panel_state(&payload);
        fn append(
            state: &mut gpui_kit::component::dock::PanelState,
            leaf: gpui_kit::component::dock::PanelState,
        ) -> bool {
            if matches!(
                state.info,
                gpui_kit::component::dock::PanelInfo::Tabs { .. }
            ) {
                state.children.push(leaf);
                return true;
            }
            state
                .children
                .iter_mut()
                .any(|child| append(child, leaf.clone()))
        }
        assert!(append(&mut saved.center, leaf.clone()));
        let report = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        let request = features
            .restores
            .lock()
            .unwrap()
            .iter()
            .find(|request| request.key().kind().as_str() == "terminal")
            .unwrap()
            .clone();
        assert_eq!(
            request.saved_leaf(),
            &leaf,
            "original legacy payload is retained unchanged"
        );
        let expected = features.dock.capture(cx);
        root.restore_terminals(window, cx);
        (request, expected, focus)
    });
    cx.run_until_parked();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(!features.dock.is_restore_current(&request, cx));
        assert_eq!(format!("{:?}", features.dock.capture(cx)), format!("{expected:?}"),
            "complete_restore fills the original current slot without changing active indexes or leaf bytes");
        let panel = root.terminals.get(root.terminal_active.as_ref().unwrap(), &id).unwrap();
        let key = octarium_ui_terminal::terminal_key(features.dock.registry().scope(), &id).unwrap();
        assert_eq!(features.dock.registry().get(&key).unwrap().view().entity_id(), panel.entity_id());
        assert_eq!(root.startup.as_ref().unwrap().resources().unwrap().terminals.len(), 1);
    });
    cx.update(|window, _| {
        assert!(
            focus.is_focused(window),
            "restoring a saved background terminal preserves actual Session focus"
        )
    });
    assert_eq!(spy.lock().unwrap().terminal_calls, 1);
    assert_eq!(runtime.starts.load(SeqCst), 1);
    if managed {
        assert_eq!(*runtime.restore_requests.lock().unwrap(), [restore]);
        spy.lock().unwrap().workspace_captures.clear();
        let mut state = root.read_with(cx, |root, _| {
            let key = root
                .selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .typed_client_scope()
                .unwrap()
                .0
                .clone();
            TerminalAgentSnapshot::starting(
                TerminalAgentRunId::new(
                    ServiceId {
                        backend: key.backend.clone(),
                        epoch: 1,
                    },
                    id.clone(),
                    1,
                ),
                key.clone(),
                TerminalAgentKind::Pi,
            )
        });
        state.resume_observed = true;
        state.resume_locator = Some("exact-next-native-target".into());
        *runtime.agent.lock().unwrap() = Some(Arc::new(state));
        poll_app(&root, cx);
        poll_app(&root, cx);
        let capture = {
            let spy = spy.lock().unwrap();
            assert_eq!(
                spy.workspace_captures.len(),
                1,
                "native locator changes are persisted once, independently of PTY output"
            );
            spy.workspace_captures[0].layout.dock.clone()
        };
        fn saved_target(state: &gpui_kit::component::dock::PanelState) -> Option<String> {
            if let gpui_kit::component::dock::PanelInfo::Panel(value) = &state.info
                && let Ok(octarium_domain::workspace::DecodedPanelPayload::Known(
                    octarium_domain::workspace::WorkspacePanelPayload::ManagedTerminal {
                        restore,
                        ..
                    },
                )) = octarium_domain::workspace::decode_panel_payload(value)
            {
                return restore.locator().map(str::to_owned);
            }
            state.children.iter().find_map(saved_target)
        }
        assert_eq!(
            saved_target(&capture.center).as_deref(),
            Some("exact-next-native-target")
        );
        assert!(runtime.writes.lock().unwrap().is_empty());
        runtime.exited.store(true, SeqCst);
        poll_app(&root, cx);
        root.read_with(cx, |root, _| {
            assert!(
                root.terminal_closes.is_empty(),
                "managed exits retain their restore tab"
            )
        });
    } else {
        assert!(runtime.restore_requests.lock().unwrap().is_empty());
    }
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let panel = root
            .terminals
            .get(root.terminal_active.as_ref().unwrap(), &id)
            .unwrap();
        let duplicate = octarium_ui_terminal::terminal_registration(
            request.key().scope(),
            &id,
            panel.clone(),
            "Close".into(),
        )
        .unwrap();
        assert!(
            features
                .dock
                .complete_restore(&request, duplicate, window, cx)
                .is_err(),
            "a completed original restore cannot be replayed"
        );
    });
    runtime.reaped.store(true, SeqCst);
}
