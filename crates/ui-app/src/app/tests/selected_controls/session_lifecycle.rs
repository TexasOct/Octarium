use super::*;

#[gpui_kit::test]
fn painted_idle_session_close_ignores_peer_and_metadata_loading(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let backend = ClosingBackend::new(true);
    let id = octarium_domain::SessionId::new("idle");
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    let mut idle = snapshot.sessions[0].clone();
    let value = Arc::make_mut(&mut idle);
    value.key.session = id.clone();
    value.summary = summary("idle");
    value.runtime = octarium_domain::RuntimeState::Idle;
    value.settings.catalog_loading = true;
    value.opening.as_mut().unwrap().history_loading = true;
    snapshot.sessions.push(idle);
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
    let (root, spy, cx) = mounted_app(cx, backend.clone(), None);
    root.update_in(cx, |root, window, cx| root.enable_native(window, cx));
    let panel = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.sessions
            .open_retained(summary("idle"), None, window, cx)
            .unwrap();
        f.open_session(&id, None, window, cx).unwrap();
        f.open_session(&octarium_domain::SessionId::new("anchor"), None, window, cx)
            .unwrap();
        f.sessions.panel(&id).unwrap()
    });
    poll_app(&root, cx);
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(&root, cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("session-close-confirm").is_none());
        assert!(window.try_find("window-close-confirm").is_none());
    });
    let token = backend.prepare();
    poll_app(&root, cx);
    let commit = backend.next();
    assert!(
        matches!(&commit.payload, Command::CommitSessionClose { token: original } if original == &token)
    );
    commit
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert!(f.sessions.panel(&id).is_none());
        assert!(!contains_slot(
            &f.dock,
            &octarium_domain::workspace::WorkspaceTabKey::session(id.clone()),
            cx
        ));
        let peer = octarium_domain::SessionId::new("anchor");
        assert!(f.sessions.panel(&peer).is_some());
        assert!(contains_slot(
            &f.dock,
            &octarium_domain::workspace::WorkspaceTabKey::session(peer.clone()),
            cx
        ));
        assert!(
            f.sessions
                .read()
                .resource(&peer)
                .unwrap()
                .read_with(cx, |r, _| r.has_active_work())
        );
    });
    root.read_with(cx, |root, cx| {
        let expected = root.selected.as_ref().unwrap().dock.capture(cx);
        let spy = spy.lock().unwrap();
        let capture = spy
            .workspace_captures
            .last()
            .expect("accepted painted close schedules persistence");
        assert_eq!(capture.layout.dock, expected);
        assert_eq!(capture.layout.workspace, backend.workspace.workspace);
    });
    assert!(backend.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn painted_session_close_keeps_exact_intent_through_cancel_refuse_pending_and_accept(
    cx: &mut TestAppContext,
) {
    use gpui_kit::test::TestWindowExt as _;
    let backend = ClosingBackend::new(true);
    let (root, spy, cx) = mounted_app(cx, backend.clone(), None);
    root.update_in(cx, |root, window, cx| root.enable_native(window, cx));
    let id = octarium_domain::SessionId::new("anchor");
    let (panel, resource) = root.read_with(cx, |root, _| {
        let sessions = &root.selected.as_ref().unwrap().sessions;
        (
            sessions.panel(&id).unwrap(),
            sessions.read().resource(&id).unwrap().clone(),
        )
    });
    root.update(cx, |root, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .sessions
            .set_draft(
                &id,
                octarium_domain::session::DraftMode::Prompt,
                " exact\n draft\t".into(),
                cx,
            )
            .unwrap()
    });
    let held_sessions = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let observation_lease = held_sessions.read();
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        let features = root.selected.as_ref().unwrap();
        assert_eq!(
            features.close_requests.lock().unwrap().len(),
            1,
            "Busy keeps the original captured host request queued"
        );
        assert!(features.session_closes.is_empty());
    });
    assert!(backend.pending.lock().unwrap().is_empty());
    drop(observation_lease);
    poll_app(&root, cx);
    assert_eq!(backend.pending.lock().unwrap().len(), 1);
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(&root, cx);
    assert_eq!(
        backend.pending.lock().unwrap().len(),
        1,
        "repeated painted close cannot duplicate acquisition"
    );
    let original = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().session_closes[0]
            .intent
            .clone()
    });
    cx.update(|window, cx| {
        assert!(window.try_find("session-close-cancel").is_some());
        window.click("session-close-cancel", cx);
    });
    let token = backend.prepare();
    poll_app(&root, cx);
    let cancel = backend.next();
    assert!(
        matches!(cancel.payload, Command::CancelSessionClose { token: ref original } if original == &token)
    );
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(features.session_closes.is_empty());
        assert!(!features.sessions.read().backend_close_completed(&original));
        assert_eq!(
            features.sessions.panel(&id).unwrap().entity_id(),
            panel.entity_id()
        );
        assert_eq!(
            features.sessions.read().resource(&id).unwrap().entity_id(),
            resource.entity_id()
        );
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            " exact\n draft\t"
        );
    });
    assert!(
        spy.lock().unwrap().workspace_captures.is_empty(),
        "cancelled close must not schedule persistence"
    );
    // A producer refusal keeps the same retained resource and permits another
    // explicit user attempt after its original cancellation settles.
    cx.update(|window, cx| click_tab_close(window, panel.entity_id(), cx));
    poll_app(&root, cx);
    backend
        .next()
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::Rejected,
            "original refusal",
        )))
        .unwrap();
    poll_app(&root, cx);
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .panel(&id)
                .is_some()
        )
    });
    cx.update(|window, cx| click_tab_close(window, panel.entity_id(), cx));
    poll_app(&root, cx);
    let token = backend.prepare();
    poll_app(&root, cx);
    root.update(cx, |root, cx| {
        root.decide_session_close(&original, true, cx)
    });
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "a stale callback captures the original intent and cannot commit a later close of the same SessionId"
    );
    cx.update(|window, cx| window.click("session-close-confirm", cx));
    poll_app(&root, cx);
    let commit = backend.next();
    assert!(
        matches!(commit.payload, Command::CommitSessionClose { token: ref original } if original == &token)
    );
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert_eq!(
            features.sessions.panel(&id).unwrap().entity_id(),
            panel.entity_id()
        );
        assert!(features.session_closes.is_empty());
        assert!(
            !contains_slot(
                &features.dock,
                &octarium_domain::workspace::WorkspaceTabKey::session(id.clone()),
                cx
            ),
            "pending cleanup must not keep the confirmed tab mounted"
        );
    });
    commit
        .completion
        .complete(Ok(CommandResult::Applied { revision: 3 }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(features.session_closes.is_empty());
        assert!(features.sessions.read().resource(&id).is_none());
        assert!(
            features
                .dock
                .registry()
                .get(
                    &octarium_ui_sessions::session_key(features.dock.registry().scope(), &id)
                        .unwrap()
                )
                .is_none()
        );
        assert!(!contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::session(id.clone()),
            cx
        ));
    });
}

#[gpui_kit::test]
fn retired_targets_are_inert_and_same_key_restore_requires_original_current_slot(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    let (root, spy, cx) = mounted_app(cx, backend.clone(), None);
    let late_id = octarium_domain::SessionId::new("correlated-late");
    root.update_in(cx, |root, window, cx| {
        root.enable_native(window, cx);
        let features = root.selected.as_mut().unwrap();
        let area = features
            .dock
            .mount()
            .downcast::<gpui_kit::component::dock::DockArea>()
            .ok()
            .unwrap();
        let target = current_target(&area, cx);
        let mut saved = features.dock.capture(cx);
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
        assert!(append(
            &mut saved.center,
            octarium_ui_framework::encode_panel_state(
                &octarium_domain::workspace::WorkspacePanelPayload::Session(late_id.clone())
            )
        ));
        let first = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(first.rejected.is_empty());
        assert!(first.admission_errors.is_empty());
        let original = features.restores.lock().unwrap().last().unwrap().clone();
        assert!(features.dock.is_restore_current(&original, cx));
        // Replacing the layout recreates the same saved logical key, but cannot
        // transfer authority from the original unavailable entity to its successor.
        let second = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(second.rejected.is_empty());
        assert!(second.admission_errors.is_empty());
        assert!(!features.dock.is_restore_current(&original, cx));
        assert!(!features.dock.has_target(target, cx));
        let stale = target;
        let before = features.dock.capture(cx);
        root.material_intent(
            &root.selected_scope.clone().unwrap(),
            MaterialIntent::NewSession { target: stale },
            window,
            cx,
        );
        root.material_intent(
            &root.selected_scope.clone().unwrap(),
            MaterialIntent::NewTerminal { target: stale },
            window,
            cx,
        );
        assert!(
            spy.lock().unwrap().inputs.is_empty(),
            "retired target cannot admit session metadata"
        );
        assert_eq!(
            spy.lock().unwrap().terminal_calls,
            0,
            "retired target cannot admit terminal work"
        );
        assert_eq!(
            format!("{before:?}"),
            format!("{:?}", root.selected.as_ref().unwrap().dock.capture(cx))
        );
        root.pending_eligible.push((
            root.selected_scope.clone().unwrap(),
            vec![SessionCapture {
                id: late_id.clone(),
                summary: summary(&late_id.0),
                prompt: "restored once".into(),
                displayed: None,
            }],
        ));
        root.drain_eligible(window, cx);
        let features = root.selected.as_mut().unwrap();
        assert!(features.sessions.panel(&late_id).is_some());
        let registration = features
            .registrations
            .get(
                &octarium_ui_sessions::session_key(features.dock.registry().scope(), &late_id)
                    .unwrap(),
            )
            .unwrap()
            .clone();
        assert!(
            features
                .dock
                .complete_restore(&original, registration, window, cx)
                .is_err(),
            "stale original request cannot adopt its same-key replacement"
        );
        assert_eq!(
            features
                .sessions
                .read()
                .resource(&late_id)
                .unwrap()
                .read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "restored once"
        );
        assert!(features.restores.lock().unwrap().is_empty());
        let entity = features
            .sessions
            .read()
            .resource(&late_id)
            .unwrap()
            .entity_id();
        assert!(
            root.session_capture_observers.contains_key(&entity),
            "restored pathless sessions must observe their eventual native locator"
        );
    });
    let before = spy.lock().unwrap().workspace_captures.len();
    backend
        .hub
        .publish(|state| {
            let mut restored = state.sessions[0].as_ref().clone();
            restored.key.session = late_id.clone();
            restored.summary.id = late_id.clone();
            restored.summary.session_file =
                Some("/selected/.octarium/codex/restored.codex.jsonl".into());
            let restored = Arc::new(restored);
            state.sessions.push(restored.clone());
            octarium_api::events::BackendEvent::SessionChanged(restored)
        })
        .unwrap();
    poll_app(&root, cx);
    cx.run_until_parked();
    assert_eq!(spy.lock().unwrap().workspace_captures.len(), before + 1);
    assert!(
        spy.lock()
            .unwrap()
            .workspace_captures
            .last()
            .unwrap()
            .sessions
            .iter()
            .any(|session| session.id == late_id && session.summary.session_file.is_some())
    );
}

#[gpui_kit::test]
fn confirmed_session_tab_closes_before_cleanup_and_stays_closed_after_timeout(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let pending = pending_session_commit(&root, &backend, cx);
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(!features.dock.is_mounted(&pending.registration, cx));
        assert!(!features.dock.is_retained(&pending.registration));
        assert!(features.session_closes.is_empty());
        assert!(
            !features
                .sessions
                .read()
                .backend_close_completed(&pending.intent)
        );
        assert!(
            features
                .sessions
                .read()
                .resource(&octarium_domain::SessionId::new("anchor"))
                .is_some()
        );
    });
    pending
        .command
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::DeadlineExceeded,
            "exact stop deadline exceeded",
        )))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(!features.dock.is_mounted(&pending.registration, cx));
        assert!(!contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::session(octarium_domain::SessionId::new(
                "anchor"
            )),
            cx
        ));
        assert!(features.session_closes.is_empty());
        assert!(
            !features
                .sessions
                .read()
                .backend_close_completed(&pending.intent)
        );
    });
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "cleanup failure must not replay the commit"
    );
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let id = octarium_domain::SessionId::new("anchor");
        assert!(features.background_closes.contains_key(&id));
        assert!(features.open_session(&id, None, window, cx).is_err());
    });
}

#[gpui_kit::test]
fn idle_session_tab_closes_while_original_preparation_is_still_pending(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = octarium_domain::SessionId::new("anchor");
    let panel = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.panel(&id).unwrap()
    });
    cx.update(|window, cx| {
        click_tab_close(window, panel.entity_id(), cx);
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(!contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::session(id.clone()),
            cx
        ));
        assert!(features.session_closes.is_empty());
        assert!(features.sessions.read().resource(&id).is_some());
    });
    // Workspace transitions must keep driving already dismissed cleanup.
    root.update(cx, |root, _| root.switching = true);
    let token = backend.prepare();
    poll_app(&root, cx);
    let commit = backend.next();
    assert!(
        matches!(commit.payload, Command::CommitSessionClose { token: original } if original == token)
    );
    commit
        .completion
        .complete(Ok(CommandResult::Applied { revision: 3 }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .read()
                .resource(&id)
                .is_none()
        )
    });
    root.update(cx, |root, _| root.switching = false);
}

fn omit_session(
    state: &mut gpui_kit::component::dock::PanelState,
    id: &octarium_domain::SessionId,
) {
    state.children.retain(|child| {
        let gpui_kit::component::dock::PanelInfo::Panel(value) = &child.info else {
            return true;
        };
        !matches!(octarium_domain::workspace::decode_panel_payload(value),
            Ok(octarium_domain::workspace::DecodedPanelPayload::Known(
                octarium_domain::workspace::WorkspacePanelPayload::Session(actual))) if &actual == id)
    });
    if let gpui_kit::component::dock::PanelInfo::Tabs { active_index } = &mut state.info {
        *active_index = (*active_index).min(state.children.len().saturating_sub(1));
    }
    for child in &mut state.children {
        omit_session(child, id);
    }
}

fn omit_committing_session(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    pending: &PendingSessionCommit,
    cx: &mut gpui_kit::VisualTestContext,
) -> gpui_kit::component::dock::DockAreaState {
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let saved = features.dock.capture(cx);
        let mut omitted = saved.clone();
        omit_session(
            &mut omitted.center,
            &octarium_domain::SessionId::new("anchor"),
        );
        let report = features
            .dock
            .restore(&omitted, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert!(
            !features.dock.is_close_current(&pending.host_request, cx),
            "omitting the page prunes its original HostCloseRequest"
        );
        assert!(!features.dock.is_mounted(&pending.registration, cx));
        assert!(features.dock.is_retained(&pending.registration));
        assert!(
            features
                .sessions
                .read()
                .resource(&octarium_domain::SessionId::new("anchor"))
                .is_some()
        );
        saved
    })
}

fn assert_committed_session_retired(
    root: &Entity<AppView<Resources, TerminalFixture>>,
    registration: &octarium_ui_framework::PanelRegistration,
    cx: &mut gpui_kit::VisualTestContext,
) {
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let id = octarium_domain::SessionId::new("anchor");
        assert!(features.sessions.read().resource(&id).is_none());
        assert!(features.sessions.panel(&id).is_none());
        assert!(!features.dock.is_mounted(registration, cx));
        assert!(!features.dock.is_retained(registration));
        assert!(features.dock.registry().get(registration.key()).is_none());
        assert!(!contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::session(id),
            cx
        ));
        assert!(!features.registrations.contains_key(registration.key()));
        assert!(features.session_closes.is_empty());
        assert!(features.close_requests.lock().unwrap().is_empty());
    });
}

#[gpui_kit::test]
fn session_commit_settlement_retires_exact_registration_after_omit_and_remount(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let pending = pending_session_commit(&root, &backend, cx);
    let saved = omit_committing_session(&root, &pending, cx);
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let report = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        assert!(
            !features
                .open_session(&octarium_domain::SessionId::new("anchor"), None, window, cx)
                .unwrap(),
            "opening after restore reuses the exact original registration"
        );
        assert!(
            features
                .registrations
                .get(pending.registration.key())
                .unwrap()
                .same_instance(&pending.registration)
        );
        assert!(features.dock.is_mounted(&pending.registration, cx));
        assert!(!features.dock.is_close_current(&pending.host_request, cx));
        assert!(
            !features
                .sessions
                .read()
                .backend_close_completed(&pending.intent)
        );
    });
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 4 }))
        .unwrap();
    poll_app(&root, cx);
    assert_committed_session_retired(&root, &pending.registration, cx);
}

#[gpui_kit::test]
fn session_commit_settlement_preserves_different_registration_with_same_key(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let pending = pending_session_commit(&root, &backend, cx);
    let original_resource = root.read_with(cx, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .sessions
            .read()
            .resource(&octarium_domain::SessionId::new("anchor"))
            .unwrap()
            .entity_id()
    });
    omit_committing_session(&root, &pending, cx);
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 5 }))
        .unwrap();
    // Settle through the real Session owner before retiring its detached view.
    // Install an actual new resource/panel before App sees the old completion;
    // the old SessionClose must not target this same-key replacement.
    let (replacement, panel, resource) = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        features.sessions.try_drain(cx).unwrap();
        assert!(
            features
                .sessions
                .read()
                .backend_close_completed(&pending.intent)
        );
        assert!(
            features
                .sessions
                .read()
                .resource(&octarium_domain::SessionId::new("anchor"))
                .is_none()
        );
        assert!(features.dock.retire_detached(&pending.registration, cx));
        assert_eq!(
            features
                .sessions
                .open_retained(summary("anchor"), None, window, cx)
                .unwrap(),
            octarium_ui_sessions::OpenResult::Opened
        );
        let id = octarium_domain::SessionId::new("anchor");
        features
            .sessions
            .set_draft(
                &id,
                octarium_domain::session::DraftMode::Prompt,
                "replacement survives".into(),
                cx,
            )
            .unwrap();
        let panel = features.sessions.panel(&id).unwrap();
        let resource = features.sessions.read().resource(&id).unwrap().clone();
        assert_ne!(resource.entity_id(), original_resource);
        let replacement = octarium_ui_sessions::session_registration(
            pending.registration.key().scope(),
            &id,
            panel.clone(),
            "Close".into(),
        )
        .unwrap();
        assert_eq!(replacement.key(), pending.registration.key());
        assert!(!replacement.same_instance(&pending.registration));
        assert!(features.dock.open(replacement.clone(), window, cx).unwrap());
        features
            .registrations
            .insert(replacement.key().clone(), replacement.clone());
        (replacement, panel, resource)
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let id = octarium_domain::SessionId::new("anchor");
        assert!(
            features
                .sessions
                .read()
                .backend_close_completed(&pending.intent)
        );
        assert_eq!(
            features.sessions.read().resource(&id).unwrap().entity_id(),
            resource.entity_id()
        );
        assert_eq!(
            features.sessions.panel(&id).unwrap().entity_id(),
            panel.entity_id()
        );
        assert_eq!(
            resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
            "replacement survives"
        );
        assert!(features.dock.is_mounted(&replacement, cx));
        assert!(features.dock.is_retained(&replacement));
        assert!(!features.dock.is_retained(&pending.registration));
        assert_eq!(
            features
                .dock
                .registry()
                .get(replacement.key())
                .unwrap()
                .view()
                .entity_id(),
            panel.entity_id()
        );
        assert!(contains_slot(
            &features.dock,
            &octarium_domain::workspace::WorkspaceTabKey::session(id),
            cx
        ));
        assert!(
            features
                .registrations
                .get(replacement.key())
                .unwrap()
                .same_instance(&replacement)
        );
        assert!(features.session_closes.is_empty());
        assert!(features.close_requests.lock().unwrap().is_empty());
    });
}

#[gpui_kit::test]
fn session_commit_settlement_keeps_tracking_until_exact_host_removal_succeeds(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let pending = pending_session_commit(&root, &backend, cx);
    omit_committing_session(&root, &pending, cx);
    let fence = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        assert!(
            features
                .open_session(&octarium_domain::SessionId::new("anchor"), None, window, cx)
                .unwrap()
        );
        features
            .dock
            .request_close(&pending.registration, cx)
            .unwrap()
    });
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 6 }))
        .unwrap();
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(
            features
                .sessions
                .read()
                .resource(&octarium_domain::SessionId::new("anchor"))
                .is_none()
        );
        assert!(features.dock.is_mounted(&pending.registration, cx));
        assert!(features.dock.is_retained(&pending.registration));
        assert!(
            features
                .registrations
                .get(pending.registration.key())
                .unwrap()
                .same_instance(&pending.registration)
        );
        assert_eq!(
            features.session_closes.len(),
            1,
            "failed exact host removal cannot discard the original owner's completion record"
        );
        assert_eq!(features.session_closes[0].intent, pending.intent);
        assert!(features.session_closes[0].completed);
    });
    root.update_in(cx, |root, window, cx| {
        assert!(root.selected.as_mut().unwrap().dock.resolve_close(
            &fence,
            octarium_ui_framework::CloseResolution::Cancelled,
            window,
            cx
        ));
    });
    poll_app(&root, cx);
    assert_committed_session_retired(&root, &pending.registration, cx);
}

#[gpui_kit::test]
fn native_idle_preparation_waits_for_original_commit_and_can_withdraw(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = octarium_domain::SessionId::new("anchor");
    let (sessions, key, resource) = root.update(cx, |root, cx| {
        let sessions = root.selected.as_ref().unwrap().sessions.clone();
        let resource = sessions.read().resource(&id).unwrap();
        sessions
            .set_draft(
                &id,
                octarium_domain::session::DraftMode::Prompt,
                "native original draft".into(),
                cx,
            )
            .unwrap();
        assert!(
            sessions
                .prepare_native_close(
                    &id,
                    std::time::Instant::now(),
                    std::time::Instant::now() + std::time::Duration::from_secs(2),
                    cx
                )
                .is_some()
        );
        let key = sessions.read().backend_close_key(&id).unwrap();
        (sessions, key, resource)
    });
    let token = backend.prepare();
    poll_app(&root, cx);
    poll_app(&root, cx);
    assert!(
        matches!(sessions.read().backend_close_status(&key),Some(octarium_ui_sessions::CloseDecisionStatus::Prepared{token:ref original,..}) if original==&token)
    );
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "an idle native preflight must never auto-commit before capture"
    );
    root.update(cx, |_, cx| {
        assert!(sessions.withdraw_native_preparation(&id, cx))
    });
    let cancel = backend.next();
    assert!(
        matches!(cancel.payload,Command::CancelSessionClose{token:ref original} if original==&token)
    );
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 2 }))
        .unwrap();
    poll_app(&root, cx);
    assert!(sessions.read().is_open(&id));
    assert_eq!(
        sessions.read().resource(&id).unwrap().entity_id(),
        resource.entity_id()
    );
    resource.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().prompt, "native original draft")
    });
    assert!(backend.pending.lock().unwrap().is_empty());
}
