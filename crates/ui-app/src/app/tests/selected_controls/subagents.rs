use super::*;

#[gpui_kit::test]
fn production_subagents_views_reuse_original_registration_and_restore_exact_owner(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = octarium_domain::SessionId::new("anchor");
    let (overview, child, saved) = root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        features.open_subagents(&id, window, cx).unwrap();
        let identity = octarium_domain::session::subagents::observation::ObservationIdentity {
            owner_session_uuid: id.0.clone(),
            provider_id: "provider:a".into(),
            run_id: "run:b".into(),
            node_id: "child".into(),
        };
        features.open_agent(&id, &identity, window, cx).unwrap();
        let overview_key =
            octarium_ui_subagents::host::subagents_key(features.dock.registry().scope(), &id)
                .unwrap();
        let agent_key = octarium_ui_subagents::host::agent_key(
            features.dock.registry().scope(),
            &id,
            &identity,
        )
        .unwrap();
        let overview = features.registrations[&overview_key].clone();
        let child = features.registrations[&agent_key].clone();
        let saved = features.dock.capture(cx);
        for registration in [&overview, &child] {
            let request = features.dock.request_close(registration, cx).unwrap();
            features.close_requests.lock().unwrap().push(request);
        }
        (overview, child, saved)
    });
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        assert!(features.sessions.read().is_open(&id));
        assert!(!features.dock.is_mounted(&overview, cx));
        assert!(!features.dock.is_mounted(&child, cx));
        // A different current selection cannot replace either saved owner or exact child.
        features
            .sessions
            .open_retained(summary("other"), None, window, cx)
            .unwrap();
        features
            .sessions
            .focus(&octarium_domain::SessionId::new("other"), cx);
        let report = features
            .dock
            .restore(&saved, |_| Ok(()), window, cx)
            .unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        for original in [&overview, &child] {
            let retained = &features.registrations[original.key()];
            assert!(original.same_instance(retained));
            assert!(features.dock.is_mounted(retained, cx));
        }
        assert!(features.sessions.read().is_open(&id));
        assert!(features.session_closes.is_empty());
    });
    assert!(
        backend.pending.lock().unwrap().is_empty(),
        "view removal/restoration must not prepare, cancel or commit a Session close"
    );
}

#[gpui_kit::test]
fn production_agent_keys_keep_provider_run_node_namespaces_and_reject_foreign_owner(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let id = octarium_domain::SessionId::new("anchor");
        let scope = features.dock.registry().scope();
        let identity = |provider: &str, run: &str, node: &str| {
            octarium_domain::session::subagents::observation::ObservationIdentity {
                owner_session_uuid: id.0.clone(),
                provider_id: provider.into(),
                run_id: run.into(),
                node_id: node.into(),
            }
        };
        let key =
            |identity: &octarium_domain::session::subagents::observation::ObservationIdentity| {
                octarium_ui_subagents::host::agent_key(scope, &id, identity).unwrap()
            };
        let namespaced = [
            identity("a:b", "c", "node"),
            identity("a", "b:c", "node"),
            identity("a", "b:c", "other"),
        ]
        .map(|identity| key(&identity));
        assert_ne!(
            namespaced[0], namespaced[1],
            "provider and run stay separated"
        );
        assert_ne!(
            namespaced[1], namespaced[2],
            "capture node stays in the key"
        );
        let foreign = octarium_domain::session::subagents::observation::ObservationIdentity {
            owner_session_uuid: "other".into(),
            provider_id: "a".into(),
            run_id: "b:c".into(),
            node_id: "node".into(),
        };
        assert!(features.open_agent(&id, &foreign, window, cx).is_err());
        assert!(features.session_closes.is_empty());
    });
    assert!(backend.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn production_agent_pane_follows_the_child_across_capture_reconnects(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = octarium_domain::SessionId::new("anchor");
    root.update_in(cx, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let identity = |provider: &str, run: &str, node: &str| {
            octarium_domain::session::subagents::observation::ObservationIdentity {
                owner_session_uuid: id.0.clone(),
                provider_id: provider.into(),
                run_id: run.into(),
                node_id: node.into(),
            }
        };
        let scope = features.dock.registry().scope();
        let key =
            |identity: &octarium_domain::session::subagents::observation::ObservationIdentity| {
                octarium_ui_subagents::host::agent_key(scope, &id, identity).unwrap()
            };
        let capture = identity("pi", "session", "capture");
        assert!(features.open_agent(&id, &capture, window, cx).unwrap());
        let original = features.registrations[&key(&capture)].clone();
        let baseline = features.registrations.len();
        let reconnected = identity("pi", "session", "reconnected");
        assert!(
            !features.open_agent(&id, &reconnected, window, cx).unwrap(),
            "the presented pane is focused, not opened again"
        );
        assert!(
            !features.registrations.contains_key(&key(&reconnected)),
            "a reconnect cannot add a second pane for one child"
        );
        assert_eq!(features.registrations.len(), baseline);
        assert!(original.same_instance(&features.registrations[&key(&capture)]));
        let sibling = identity("pi", "other-session", "capture");
        assert!(features.open_agent(&id, &sibling, window, cx).unwrap());
        assert_eq!(features.registrations.len(), baseline + 1);
        assert!(features.session_closes.is_empty());
    });
    assert!(backend.pending.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn rework_subagents_same_id_new_resource_retires_old_observation_and_restores_new_tree(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(true);
    rework_publish_tree(&backend, "anchor", "Old child");
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = octarium_domain::SessionId::new("anchor");
    let identity = rework_identity(&id);
    let (old, saved) = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.open_subagents(&id, window, cx).unwrap();
        f.open_agent(&id, &identity, window, cx).unwrap();
        (f.subagents.overviews[&id].clone(), f.dock.capture(cx))
    });
    assert_eq!(
        old.read_with(cx, |s, _| s.agent_label(&identity)),
        Some("Old child".into())
    );
    let pending = pending_session_commit(&root, &backend, cx);
    pending
        .command
        .completion
        .complete(Ok(CommandResult::Applied { revision: 5 }))
        .unwrap();
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.sessions
            .open_retained(summary("anchor"), None, window, cx)
            .unwrap();
    });
    rework_publish_tree(&backend, "anchor", "New child");
    poll_app(&root, cx);
    let replacement = root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.open_subagents(&id, window, cx).unwrap();
        let report = f.dock.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.rejected.is_empty());
        assert!(report.admission_errors.is_empty());
        f.subagents.overviews[&id].clone()
    });
    poll_app(&root, cx);
    poll_app(&root, cx);
    assert_ne!(old.entity_id(), replacement.entity_id());
    assert_eq!(
        replacement.read_with(cx, |s, _| s.agent_label(&identity)),
        Some("New child".into())
    );
    assert_eq!(
        old.read_with(cx, |s, _| s.agent_label(&identity)),
        Some("Old child".into()),
        "old controls/observations are never retargeted to a new owner"
    );
    let weak = old.downgrade();
    drop(old);
    assert!(
        weak.upgrade().is_some(),
        "retired original surface remains owned, rather than losing accepted-control state"
    );
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        let key = octarium_ui_subagents::host::agent_key(f.dock.registry().scope(), &id, &identity)
            .unwrap();
        assert!(f.dock.is_mounted(&f.registrations[&key], cx));
        assert_eq!(
            f.subagents.panels[&key].read(cx).agent_label(),
            Some("New child")
        );
    });
}

#[gpui_kit::test]
fn rework_all_conversations_hydrates_unvisited_b_and_preserves_parent_focus(
    cx: &mut TestAppContext,
) {
    let (root, browser, _, cx) = rework_browser_with_b(cx);
    browser.update(cx, |browser, cx| browser.select_scope(None, cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    poll_app(&root, cx);
    cx.run_until_parked();
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.subagents.overviews[&octarium_domain::SessionId::new("B")]
                .read(cx)
                .agent_label(&rework_identity(&octarium_domain::SessionId::new("B"))),
            Some("B child".into())
        );
        assert_eq!(
            f.sessions.read().focused(),
            Some(&octarium_domain::SessionId::new("anchor"))
        );
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find("sa-conversation-anchor").visible());
        assert!(window.find("sa-conversation-B").visible());
    });
}

#[gpui_kit::test]
fn rework_delayed_all_hydration_busy_retry_does_not_restore_old_selection(cx: &mut TestAppContext) {
    let (root, browser, _, cx) = rework_browser_with_b(cx);
    let sessions = root.read_with(cx, |root, _| {
        root.selected.as_ref().unwrap().sessions.clone()
    });
    let held = sessions.read();
    browser.update(cx, |browser, cx| browser.select_scope(None, cx));
    cx.run_until_parked();
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        assert!(
            !root
                .selected
                .as_ref()
                .unwrap()
                .subagents
                .overviews
                .contains_key(&octarium_domain::SessionId::new("B"))
        )
    });
    browser.update(cx, |browser, cx| {
        browser.select_scope(Some(octarium_domain::SessionId::new("B")), cx)
    });
    drop(held);
    cx.run_until_parked();
    poll_app(&root, cx);
    poll_app(&root, cx);
    assert_eq!(
        browser.read_with(cx, |b, _| b.scope().cloned()),
        Some(octarium_domain::SessionId::new("B"))
    );
    root.read_with(cx, |root, _| {
        let f = root.selected.as_ref().unwrap();
        assert!(
            f.subagents
                .overviews
                .contains_key(&octarium_domain::SessionId::new("B"))
        );
        assert_eq!(
            f.sessions.read().focused(),
            Some(&octarium_domain::SessionId::new("anchor"))
        );
    });
}

#[gpui_kit::test]
fn rework_agent_real_open_event_keeps_label_and_updates_same_surface(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    rework_publish_tree(&backend, "anchor", "Readable worker");
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = octarium_domain::SessionId::new("anchor");
    let identity = rework_identity(&id);
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_subagents(&id, window, cx)
            .unwrap();
    });
    poll_app(&root, cx);
    cx.update(|window, cx| window.click("sa-node-[\"anchor\",\"p\",\"r\",\"opaque\"]", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("sa-open-agent").label(),
            Some("Open conversation")
        );
        window.click("sa-open-agent", cx);
    });
    poll_app(&root, cx);
    let (key, surface, registration) = root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        let key = octarium_ui_subagents::host::agent_key(f.dock.registry().scope(), &id, &identity)
            .unwrap();
        assert_eq!(
            f.subagents.panels[&key].read(cx).agent_label(),
            Some("Readable worker")
        );
        (
            key.clone(),
            f.subagents.children[&key].entity_id(),
            f.registrations[&key].clone(),
        )
    });
    let saved = root.read_with(cx, |root, cx| {
        root.selected.as_ref().unwrap().dock.capture(cx)
    });
    rework_publish_tree(&backend, "anchor", "Renamed worker");
    poll_app(&root, cx);
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        let close = f
            .dock
            .request_close(&registration, cx)
            .expect("original child presentation close");
        assert!(f.dock.resolve_close(
            &close,
            octarium_ui_framework::CloseResolution::Accepted,
            window,
            cx
        ));
        let report = f.dock.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.admission_errors.is_empty());
        assert!(report.rejected.is_empty());
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.subagents.panels[&key].read(cx).agent_label(),
            Some("Renamed worker"),
            "restore resolves label from the exact original owner observation"
        );
        assert_eq!(f.subagents.children[&key].entity_id(), surface);
        assert!(f.registrations[&key].same_instance(&registration));
    });
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_subagents(&id, window, cx)
            .unwrap();
    });
    poll_app(&root, cx);
    cx.update(|window, cx| window.click("sa-node-[\"anchor\",\"p\",\"r\",\"opaque\"]", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("sa-open-agent").label(),
            Some("Open conversation")
        );
        window.click("sa-open-agent", cx);
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, cx| {
        let f = root.selected.as_ref().unwrap();
        assert_eq!(
            f.subagents.panels[&key].read(cx).agent_label(),
            Some("Renamed worker")
        );
        assert_eq!(f.subagents.children[&key].entity_id(), surface);
        assert!(f.registrations[&key].same_instance(&registration));
    });
}

/// A finished child keeps its open view; once that view is closed, the retained
/// panel, surface and registration are released instead of accumulating for the
/// life of the owner, and the same key reopens as a fresh object.
#[gpui_kit::test]
fn finished_agent_view_is_kept_while_open_and_released_after_it_closes(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    rework_publish_tree(&backend, "anchor", "Readable worker");
    let (root, _, cx) = mounted_app(cx, backend.clone(), None);
    let id = octarium_domain::SessionId::new("anchor");
    let identity = rework_identity(&id);
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_subagents(&id, window, cx)
            .unwrap();
    });
    poll_app(&root, cx);
    cx.update(|window, cx| window.click("sa-node-[\"anchor\",\"p\",\"r\",\"opaque\"]", cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("sa-open-agent", cx);
    });
    poll_app(&root, cx);
    let (key, surface) = root.read_with(cx, |root, _| {
        let f = root.selected.as_ref().unwrap();
        let key = octarium_ui_subagents::host::agent_key(f.dock.registry().scope(), &id, &identity)
            .unwrap();
        (key.clone(), f.subagents.children[&key].entity_id())
    });
    // The Dock still shows this finished child. Release never pulls the pane out
    // from under the user: the view stays and names its outcome.
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        f.subagents.set_finished_linger(std::time::Duration::ZERO);
        assert!(
            !f.poll_subagents(window, cx).unwrap(),
            "keeping a shown view is not a presentation change"
        );
        assert!(f.subagents.panels.contains_key(&key));
        assert!(f.dock.is_retained(&f.registrations[&key]));
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.find("sa-agent-outcome").visible(),
            "an open finished child states its outcome"
        );
    });
    root.update_in(cx, |root, window, cx| {
        let f = root.selected.as_mut().unwrap();
        let registration = f.registrations[&key].clone();
        let close = f
            .dock
            .request_close(&registration, cx)
            .expect("closed child presentation");
        assert!(f.dock.resolve_close(
            &close,
            octarium_ui_framework::CloseResolution::Accepted,
            window,
            cx
        ));
        assert!(!f.dock.is_mounted(&registration, cx));
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        let f = root.selected.as_ref().unwrap();
        assert!(
            !f.subagents.panels.contains_key(&key),
            "the retained panel is released once its view is gone"
        );
        assert!(!f.subagents.children.contains_key(&key));
        assert!(!f.registrations.contains_key(&key));
    });
    root.update_in(cx, |root, window, cx| {
        root.selected
            .as_mut()
            .unwrap()
            .open_agent(&id, &identity, window, cx)
            .unwrap();
    });
    poll_app(&root, cx);
    root.read_with(cx, |root, _| {
        let f = root.selected.as_ref().unwrap();
        assert!(
            f.subagents.panels.contains_key(&key),
            "the released key reopens instead of staying forgotten"
        );
        assert_ne!(
            f.subagents.children[&key].entity_id(),
            surface,
            "a released view is rebuilt, not resurrected"
        );
    });
}
