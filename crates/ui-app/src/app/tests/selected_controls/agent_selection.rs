//! Real picker -> one atomic creation receipt -> same-group session creation.
mod late;
use gpui_kit::component::dock::{DockArea, DockPlacement};

use super::*;

fn with_agents(backend: &ClosingBackend) {
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    let session = Arc::make_mut(&mut snapshot.sessions[0]);
    session.input_capabilities =
        Some(octarium_api::snapshots::InputCapabilities::default().with_settings(true, false));
    let settings = &mut session.settings;
    settings.agent = Some("first".into());
    settings.project_agent = Some("first".into());
    settings.project = Some(
        octarium_domain::workspace::ProjectId::from_persisted_path(std::path::Path::new(
            "/selected",
        ))
        .unwrap(),
    );
    settings.agents = ["first", "second"]
        .into_iter()
        .map(|key| octarium_api::snapshots::AgentOption::new(key, key, true, None))
        .collect();
    octarium_service::project_settings_controls(
        settings,
        session.input_capabilities,
        None,
        &session.key,
        session.generation.is_some(),
    );
    assert!(session.settings.controls.agent.is_some());
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
}

#[gpui_kit::test]
fn agent_picker_waits_for_atomic_creation_then_opens_same_group_without_rebinding_source(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    with_agents(&backend);
    let (root, _, spy, mut visual) = mounted_native_app(cx, backend.clone(), None);
    root.update_in(&mut visual, |root, window, cx| {
        root.enable_native(window, cx)
    });
    poll_app(&root, &mut visual);
    let (source, area, group) = root.read_with(&visual, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let source = features
            .sessions
            .panel(&octarium_domain::SessionId::new("anchor"))
            .unwrap();
        let area = features.dock.mount().downcast::<DockArea>().ok().unwrap();
        let group = area
            .read(cx)
            .layout(DockPlacement::Center)
            .unwrap()
            .find_panel_node(source.entity_id().into())
            .unwrap();
        (source, area, group)
    });
    visual.update(|window, cx| {
        source.read(cx).composer_focus_handle(cx).focus(window, cx);
        window.input("Keep this exact draft 文", cx);
        window.render_frame(cx);
        let agent = window.find("session-agent").bounds();
        let model = window.find("session-model-context").bounds();
        let toolbar = window.find("session-composer-toolbar").bounds();
        assert!(
            window
                .try_find("session-composer-additional-settings")
                .is_none()
        );
        assert!(agent.left() >= toolbar.left() && agent.right() <= model.left());
        assert_eq!(agent.center().y, model.center().y);
        for control in [agent, model] {
            assert!(control.top() >= toolbar.top() && control.bottom() <= toolbar.bottom());
        }
        window.click("session-agent", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("session-agent-option-second", cx);
    });
    visual.run_until_parked();
    assert_eq!(spy.lock().unwrap().inputs.len(), 1);
    root.read_with(&visual, |root, _| {
        assert!(
            root.selected
                .as_ref()
                .unwrap()
                .sessions
                .panel(&octarium_domain::SessionId::new("created"))
                .is_none(),
            "admission is not a successful atomic receipt"
        );
    });
    let pending = backend.next();
    let workspace = match &pending.payload {
        Command::CreateSessionWithProjectAgent { workspace, agent } if agent == "second" => {
            workspace.clone()
        }
        command => panic!("expected one atomic creation command, got {command:?}"),
    };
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
    poll_app(&root, &mut visual);
    assert_eq!(spy.lock().unwrap().inputs.len(), 1);
    assert!(
        backend
            .initial_agents
            .lock()
            .unwrap()
            .iter()
            .all(Option::is_none),
        "agent ownership is committed by the atomic intent, not a second opening write"
    );
    assert!(
        spy.lock()
            .unwrap()
            .workspace_captures
            .iter()
            .any(|capture| capture
                .sessions
                .iter()
                .any(|session| session.id == octarium_domain::SessionId::new("created"))),
        "successful agent-session admission must persist its mounted Dock before close"
    );
    // Durable admission precedes native thread creation. Persist the descriptor
    // when its original service observation arrives, without saving each token.
    backend
        .hub
        .publish(|state| {
            let mut created = state.sessions[0].as_ref().clone();
            created.key.session = octarium_domain::SessionId::new("created");
            created.summary.id = created.key.session.clone();
            created.summary.session_file = None;
            let created = Arc::new(created);
            state.sessions.push(created.clone());
            octarium_api::events::BackendEvent::SessionChanged(created)
        })
        .unwrap();
    poll_app(&root, &mut visual);
    visual.run_until_parked();
    let before_locator = spy.lock().unwrap().workspace_captures.len();
    for revision in 1..=2 {
        backend
            .hub
            .publish(|state| {
                let created = state
                    .sessions
                    .iter_mut()
                    .find(|session| {
                        session.summary.id == octarium_domain::SessionId::new("created")
                    })
                    .unwrap();
                let snapshot = Arc::make_mut(created);
                snapshot.revision = revision;
                snapshot.summary.session_file =
                    Some("/selected/.octarium/codex/created.codex.jsonl".into());
                octarium_api::events::BackendEvent::SessionChanged(created.clone())
            })
            .unwrap();
        poll_app(&root, &mut visual);
        visual.run_until_parked();
        assert_eq!(
            spy.lock().unwrap().workspace_captures.len(),
            before_locator + 1,
            "only the locator transition, not subsequent resource updates, persists the Dock"
        );
    }
    assert!(
        spy.lock()
            .unwrap()
            .workspace_captures
            .last()
            .unwrap()
            .sessions
            .iter()
            .any(
                |session| session.id == octarium_domain::SessionId::new("created")
                    && session.summary.session_file.as_deref()
                        == Some(std::path::Path::new(
                            "/selected/.octarium/codex/created.codex.jsonl"
                        ))
            )
    );
    root.read_with(&visual, |root, cx| {
        let sessions = &root.selected.as_ref().unwrap().sessions;
        assert_eq!(
            sessions
                .panel(&octarium_domain::SessionId::new("anchor"))
                .unwrap()
                .entity_id(),
            source.entity_id()
        );
        let created = sessions
            .panel(&octarium_domain::SessionId::new("created"))
            .expect("new session");
        assert_eq!(
            area.read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(created.entity_id().into()),
            Some(group)
        );
        assert_eq!(
            source.read(cx).composer_snapshot(cx).text,
            "Keep this exact draft 文"
        );
        assert_eq!(
            sessions.read().observe_resource(
                &octarium_domain::SessionId::new("anchor"),
                cx,
                |resource| resource.settings().unwrap().agent.clone()
            ),
            Some(Some("first".into()))
        );
    });
}

#[gpui_kit::test]
fn refused_atomic_agent_creation_never_opens_a_session_or_consumes_the_draft(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    with_agents(&backend);
    let (root, _, spy, mut visual) = mounted_native_app(cx, backend.clone(), None);
    poll_app(&root, &mut visual);
    let source = root.read_with(&visual, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .sessions
            .panel(&octarium_domain::SessionId::new("anchor"))
            .unwrap()
    });
    visual.update(|window, cx| {
        source.read(cx).composer_focus_handle(cx).focus(window, cx);
        window.input("Still mine", cx);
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
    assert!(
        matches!(&pending.payload, Command::CreateSessionWithProjectAgent { agent, .. } if agent == "second")
    );
    pending
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::WriteFailed,
            "controlled atomic creation refusal",
        )))
        .unwrap();
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    assert_eq!(spy.lock().unwrap().inputs.len(), 1);
    assert_eq!(
        source.read_with(&visual, |panel, cx| panel.composer_snapshot(cx).text),
        "Still mine"
    );
    root.read_with(&visual, |root, _| {
        assert_eq!(
            root.selected.as_ref().unwrap().sessions.read().open_ids(),
            [octarium_domain::SessionId::new("anchor")]
        )
    });
}
