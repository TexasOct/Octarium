//! Admission may finish, but a moved source cannot publish into its old group.
use gpui_kit::component::dock::InsertTarget;

use super::*;

#[gpui_kit::test]
fn delayed_admission_cannot_open_a_tab_after_its_source_moves(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    let (root, _, spy, mut visual) = mounted_native_app(cx, backend, None);
    let held = Arc::new(Mutex::new(PendingSessionRead::default()));
    spy.lock().unwrap().held_admission = Some(held.clone());
    let (source, area, group) = root.update_in(&mut visual, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let sibling = octarium_domain::SessionId::new("sibling");
        features
            .sessions
            .open_retained(summary("sibling"), None, window, cx)
            .unwrap();
        features.open_session(&sibling, None, window, cx).unwrap();
        let anchor = octarium_domain::SessionId::new("anchor");
        features.open_session(&anchor, None, window, cx).unwrap();
        let source = features.sessions.panel(&anchor).unwrap();
        let area = features.dock.mount().downcast::<DockArea>().ok().unwrap();
        let group = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(source.entity_id().into())
            .unwrap();
        (source, area, group)
    });
    poll_app(&root, &mut visual);
    visual.update(|window, cx| {
        source.read(cx).composer_focus_handle(cx).focus(window, cx);
        window.input("/clear ", cx);
        window.press("escape", cx);
        window.press("enter", cx);
    });
    visual.run_until_parked();
    assert_eq!(spy.lock().unwrap().inputs.len(), 1);
    visual.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.move_panel(
                source.entity_id().into(),
                InsertTarget::Split {
                    node: group,
                    placement: gpui_kit::base::Placement::Right,
                    size: None,
                },
                window,
                cx,
            )
        });
    });
    held.lock().unwrap().complete(Ok(summary("created")));
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    root.read_with(&visual, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(
            features
                .sessions
                .panel(&octarium_domain::SessionId::new("created"))
                .is_none()
        );
        assert!(
            !root
                .catalog
                .sessions
                .contains_key(&octarium_domain::SessionId::new("created"))
        );
        assert_eq!(source.read(cx).composer_snapshot(cx).text, "/clear ");
        assert_ne!(
            area.read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(source.entity_id().into()),
            Some(group)
        );
    });
}

#[gpui_kit::test]
fn delayed_atomic_agent_creation_cannot_publish_after_its_source_moves(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    with_agents(&backend);
    let (root, _, spy, mut visual) = mounted_native_app(cx, backend.clone(), None);
    root.update_in(&mut visual, |root, window, cx| {
        root.enable_native(window, cx)
    });
    let (source, area, group) = root.update_in(&mut visual, |root, window, cx| {
        let features = root.selected.as_mut().unwrap();
        let sibling = octarium_domain::SessionId::new("sibling");
        features
            .sessions
            .open_retained(summary("sibling"), None, window, cx)
            .unwrap();
        features.open_session(&sibling, None, window, cx).unwrap();
        let anchor = octarium_domain::SessionId::new("anchor");
        features.open_session(&anchor, None, window, cx).unwrap();
        let source = features.sessions.panel(&anchor).unwrap();
        let area = features.dock.mount().downcast::<DockArea>().ok().unwrap();
        let group = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(source.entity_id().into())
            .unwrap();
        (source, area, group)
    });
    poll_app(&root, &mut visual);
    visual.update(|window, cx| {
        source.read(cx).composer_focus_handle(cx).focus(window, cx);
        window.input("Keep the late atomic draft 文", cx);
        window.render_frame(cx);
        window.click("session-agent", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("session-agent-option-second", cx);
    });
    visual.run_until_parked();
    let pending = backend.next();
    let workspace = match &pending.payload {
        Command::CreateSessionWithProjectAgent { workspace, agent } if agent == "second" => {
            workspace.clone()
        }
        command => panic!("expected one atomic creation command, got {command:?}"),
    };
    visual.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.move_panel(
                source.entity_id().into(),
                InsertTarget::Split {
                    node: group,
                    placement: gpui_kit::base::Placement::Right,
                    size: None,
                },
                window,
                cx,
            )
        });
    });
    pending
        .completion
        .complete(Ok(CommandResult::SessionCreated(SessionKey {
            workspace,
            session: octarium_domain::SessionId::new("created"),
        })))
        .unwrap();
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    visual.run_until_parked();
    root.read_with(&visual, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        assert!(
            features
                .sessions
                .panel(&octarium_domain::SessionId::new("created"))
                .is_none()
        );
        assert!(
            !root
                .catalog
                .sessions
                .contains_key(&octarium_domain::SessionId::new("created"))
        );
        assert_eq!(
            source.read(cx).composer_snapshot(cx).text,
            "Keep the late atomic draft 文"
        );
        assert_ne!(
            area.read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(source.entity_id().into()),
            Some(group)
        );
    });
    assert_eq!(spy.lock().unwrap().inputs.len(), 1);
    assert!(backend.initial_agents.lock().unwrap().is_empty());
}
