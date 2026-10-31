//! Real picker -> original preference receipt -> same-group session creation.
mod late;
use gpui_kit::component::dock::{DockArea, DockPlacement};

use super::*;

fn with_agents(backend: &ClosingBackend) {
    let mut snapshot = backend
        .hub
        .snapshot_subscribe(std::num::NonZeroUsize::new(32).unwrap(), None)
        .unwrap()
        .snapshot;
    let settings = &mut Arc::make_mut(&mut snapshot.sessions[0]).settings;
    settings.agent = Some("first".into());
    settings.project_agent = Some("first".into());
    settings.project = Some(
        minipi_domain::workspace::ProjectId::from_persisted_path(std::path::Path::new("/selected"))
            .unwrap(),
    );
    settings.agents = ["first", "second"]
        .into_iter()
        .map(|key| minipi_api::snapshots::AgentOption::new(key, key, true, None))
        .collect();
    backend
        .hub
        .replace_snapshot_and_require_resync(|cursor| {
            snapshot.cursor = cursor.clone();
            snapshot
        })
        .unwrap();
}

#[gpui_kit::test]
fn agent_picker_waits_for_original_success_then_opens_same_group_without_rebinding_source(
    cx: &mut TestAppContext,
) {
    let backend = ClosingBackend::new(false);
    with_agents(&backend);
    let (root, _, spy, mut visual) = mounted_native_app(cx, backend.clone(), None);
    poll_app(&root, &mut visual);
    let (source, area, group) = root.read_with(&visual, |root, cx| {
        let features = root.selected.as_ref().unwrap();
        let source = features
            .sessions
            .panel(&minipi_domain::SessionId::new("anchor"))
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
        assert!(
            window.find("session-agent").bounds().right()
                <= window.find("session-model-context").bounds().left()
        );
        window.click("session-agent", cx);
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.render_frame(cx);
        window.click("session-agent-option-second", cx);
    });
    visual.run_until_parked();
    assert!(
        spy.lock().unwrap().inputs.is_empty(),
        "admission is not a successful preference receipt"
    );
    let pending = backend.next();
    assert!(
        matches!(&pending.payload, Command::SetProjectAgent { agent, .. } if agent == "second")
    );
    pending
        .completion
        .complete(Ok(CommandResult::Applied { revision: 1 }))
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
            .contains(&Some("second".into()))
    );
    root.read_with(&visual, |root, cx| {
        let sessions = &root.selected.as_ref().unwrap().sessions;
        assert_eq!(
            sessions
                .panel(&minipi_domain::SessionId::new("anchor"))
                .unwrap()
                .entity_id(),
            source.entity_id()
        );
        let created = sessions
            .panel(&minipi_domain::SessionId::new("created"))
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
                &minipi_domain::SessionId::new("anchor"),
                cx,
                |resource| resource.settings().unwrap().agent.clone()
            ),
            Some(Some("first".into()))
        );
    });
}

#[gpui_kit::test]
fn refused_agent_preference_never_opens_a_session_or_consumes_the_draft(cx: &mut TestAppContext) {
    let backend = ClosingBackend::new(false);
    with_agents(&backend);
    let (root, _, spy, mut visual) = mounted_native_app(cx, backend.clone(), None);
    poll_app(&root, &mut visual);
    let source = root.read_with(&visual, |root, _| {
        root.selected
            .as_ref()
            .unwrap()
            .sessions
            .panel(&minipi_domain::SessionId::new("anchor"))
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
    backend
        .next()
        .completion
        .complete(Err(BackendError::new(
            ErrorCode::WriteFailed,
            "controlled preference refusal",
        )))
        .unwrap();
    visual.run_until_parked();
    poll_app(&root, &mut visual);
    assert!(spy.lock().unwrap().inputs.is_empty());
    assert_eq!(
        source.read_with(&visual, |panel, cx| panel.composer_snapshot(cx).text),
        "Still mine"
    );
    root.read_with(&visual, |root, _| {
        assert_eq!(
            root.selected.as_ref().unwrap().sessions.read().open_ids(),
            [minipi_domain::SessionId::new("anchor")]
        )
    });
}
