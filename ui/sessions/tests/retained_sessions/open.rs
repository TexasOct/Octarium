use octarium_domain::{SessionId, session::DraftMode};
use octarium_ui_sessions::OpenResult;

use super::*;

#[gpui_kit::test]
fn public_retained_open_preserves_selected_composer_focus_range_and_existing_state(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        octarium_ui_theme::register_themes(cx);
        octarium_component::selection::register(cx);
    });
    let mut fixture = Fixture::new();
    let handle =
        SessionsHandle::from_backend(fixture.backend.handle(), fixture.workspace.clone(), None)
            .unwrap();
    let a = fixture.session.clone();
    let b = SessionId::new("late-retained");
    let mut late = fixture.summary();
    late.id = b.clone();
    let original = handle.clone();
    let summary = fixture.summary();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        original.open(summary.clone(), None, SessionMount::Standalone, window, cx);
        let panel = original.panel(&summary.id).unwrap();
        original.bind_panel_actions(&panel, cx);
        Root::new(panel, window, cx)
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while !handle.read().initial_sessions_ready() {
        fixture.worker.pump();
        cx.update(|_, app| handle.drain(app));
        cx.run_until_parked();
        assert!(Instant::now() < deadline);
    }
    let panel = handle.panel(&a).unwrap();
    let resource = handle.read().resource(&a).unwrap();
    for _ in 0..3 {
        cx.update(|window, app| window.render_frame(app));
        cx.run_until_parked();
    }
    cx.update(|window, app| {
        panel
            .read(app)
            .composer_focus_handle(app)
            .focus(window, app);
    });
    cx.simulate_input("keep exact 文\n");
    for _ in 0..3 {
        cx.update(|window, app| window.render_frame(app));
        cx.run_until_parked();
    }
    cx.simulate_keystrokes("cmd-a");
    let (before, focus) = cx.update(|window, app| {
        window.render_frame(app);
        (
            panel.read(app).composer_snapshot(app),
            window.focused(app).unwrap(),
        )
    });
    assert_eq!(before.text, "keep exact 文\n");
    assert!(!before.selection.is_empty());
    let settings = resource.read_with(cx, |r, _| format!("{:?}", r.settings()));
    let read = handle.read();
    cx.update(|window, app| {
        assert_eq!(
            handle.open_retained(late.clone(), None, window, app),
            Err(CommandFeedback::Busy)
        )
    });
    drop(read);
    cx.update(|window, app| {
        assert_eq!(
            handle.open_retained(late.clone(), None, window, app),
            Ok(OpenResult::Opened)
        )
    });
    let late_resource = handle.read().resource(&b).unwrap();
    let late_panel = handle.panel(&b).unwrap();
    cx.update(|_, app| {
        handle
            .set_draft(&b, DraftMode::Prompt, "late draft".into(), app)
            .unwrap()
    });
    // Reopening either retained ID cannot replace drafts or apply new choices.
    for summary in [late, fixture.summary()] {
        cx.update(|window, app| {
            assert_eq!(
                handle.open_retained(
                    summary,
                    Some(octarium_api::commands::SessionInitialState {
                        agent: None,
                        name: Some("must not replace".into()),
                        model: None,
                        thinking: None
                    }),
                    window,
                    app
                ),
                Ok(OpenResult::Focused)
            )
        });
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while !handle.read().initial_sessions_ready() {
        fixture.worker.pump();
        cx.update(|_, app| handle.drain(app));
        cx.run_until_parked();
        assert!(Instant::now() < deadline);
    }
    cx.update(|window, app| {
        window.render_frame(app);
        assert_eq!(window.focused(app), Some(focus));
        let after = panel.read(app).composer_snapshot(app);
        assert_eq!(after.identity, before.identity);
        assert_eq!(after.text, before.text);
        assert_eq!(after.selection, before.selection);
        assert_eq!(after.cursor, before.cursor);
    });
    assert_eq!(handle.read().focused(), Some(&a));
    assert_eq!(handle.panel(&a).unwrap().entity_id(), panel.entity_id());
    assert_eq!(
        handle.read().resource(&a).unwrap().entity_id(),
        resource.entity_id()
    );
    assert_eq!(
        handle.panel(&b).unwrap().entity_id(),
        late_panel.entity_id()
    );
    assert_eq!(
        handle.read().resource(&b).unwrap().entity_id(),
        late_resource.entity_id()
    );
    assert_eq!(
        resource.read_with(cx, |r, _| format!("{:?}", r.settings())),
        settings
    );
    assert_eq!(
        late_resource.read_with(cx, |r, _| r.drafts().prompt.clone()),
        "late draft"
    );
    assert_ne!(
        late_resource.read_with(cx, |r, _| r.summary().name.clone()),
        Some("must not replace".into())
    );
    assert_eq!(fixture.starts(), 0);
    assert!(fixture.commands_empty());
}
