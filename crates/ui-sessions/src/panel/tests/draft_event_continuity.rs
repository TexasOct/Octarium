//! Decoded background messages must not select an empty queue draft.
use gpui_kit::test::TestWindowExt as _;

use super::{
    ComposerMode, DraftSlot, RoutedEvent, RuntimeEvent, RuntimeEventKind, RuntimeState, SessionId,
    TestAppContext, activate, focus_composer, json, paint, setup_source, visible_draft,
};
use crate::pi::protocol::{DecodedRecord, PiEvent, decode_record};

#[gpui_kit::test]
fn idle_background_presentation_keeps_send_and_hides_stop(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    let sent = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let capture = sent.clone();
    presentation_source.resource.attach_runtime(1).unwrap();
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Idle);
    presentation_source.publish(&resource, cx);
    panel.update(cx, |p, _| {
        p.set_submit_sink(std::rc::Rc::new(move |_, text, _| {
            capture.borrow_mut().push(text);
            true
        }));
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("visible prompt \n\t", cx));
    let event = RuntimeEvent {
        observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
        session_id: SessionId::new("session-probe"),
        generation: 1,
        kind: RuntimeEventKind::Record(decode_record(json!({
            "type":"message_start", "message":{"role":"custom", "content":"report"}
        }))),
    };
    assert_eq!(
        presentation_source
            .resource
            .route_runtime_event((event).into()),
        RoutedEvent::Applied
    );
    assert_eq!(
        presentation_source.resource.conversation().phase,
        super::ConversationPhase::Settled
    );
    assert!(!presentation_source.resource.conversation().streaming_hidden);
    assert!(presentation_source.resource.conversation().streaming.as_ref()
        .is_some_and(|stream| stream.blocks.values().any(|block|
            matches!(block, crate::domain::session::message::ContentBlock::Text(text) if text == "report"))));
    assert_eq!(
        presentation_source.resource.runtime_state(),
        &RuntimeState::Idle
    );
    presentation_source.publish(&resource, cx);
    cx.run_until_parked();
    paint(&panel, cx);
    cx.update(|window, cx| {
        assert!(window.try_find("session-stop").is_none());
        assert!(window.find("session-composer-send").bounds().size.width > gpui_kit::px(0.));
        window.click("session-composer-send", cx);
    });
    assert_eq!(&*sent.borrow(), &["visible prompt \n\t".to_string()]);
    assert_eq!(visible_draft(&panel, cx), "");
    assert_eq!(
        panel.read_with(cx, |p, _| p.composer_state.draft_binding.slot()),
        DraftSlot::Prompt
    );
}

#[gpui_kit::test]
fn normalized_background_messages_keep_dirty_editor_identity_focus_and_selection(
    cx: &mut TestAppContext,
) {
    for mode in [ComposerMode::Steer, ComposerMode::FollowUp] {
        for running in [false, true] {
            let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
            presentation_source.resource.attach_runtime(1).unwrap();
            presentation_source.resource.set_runtime_state(if running {
                RuntimeState::Running
            } else {
                RuntimeState::Idle
            });
            presentation_source.publish(&resource, cx);
            resource.update(cx, |r, _| {
                r.set_composer_mode(mode);
                r.drafts_mut().prompt = "prompt \n\t".into();
                if running {
                    r.drafts_mut().steer = "steer \n\t".into();
                    r.drafts_mut().follow_up = "follow up \n\t".into();
                }
            });
            activate(&panel, true, cx);
            focus_composer(&panel, cx);
            let slot = panel.read_with(cx, |p, _| p.composer_state.draft_binding.slot());
            let original = visible_draft(&panel, cx);
            let editor = panel.read_with(cx, |p, _| p.composer_state.composer.entity_id());
            for role in ["custom", "subagent", "system", "user", "toolResult"] {
                let message =
                    json!({"role":role,"customType":"subagent","content":"background report"});
                // Notify first, then type before GPUI delivers either observer.
                // This is the resource-before-editor dirty-input race.
                cx.update(|window, cx| {
                    let record = decode_record(json!({"type":"message_start","message":message.clone()}));
                    assert!(matches!(&record, DecodedRecord::Event(event) if matches!(event.as_ref(), PiEvent::MessageStart { .. })));
                    assert_eq!(presentation_source.resource.route_runtime_event((RuntimeEvent {
                        observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
session_id: SessionId::new("session-probe"), generation: 1,
                        kind: RuntimeEventKind::Record(record),
                    }).into()), RoutedEvent::Applied);
                    presentation_source.publish(&resource, cx);
                    window.input("typed ", cx);
                });
                cx.run_until_parked();
                paint(&panel, cx);
                assert_eq!(
                    panel.read_with(cx, |p, _| p.composer_state.draft_binding.slot()),
                    slot
                );
                assert_eq!(
                    panel.read_with(cx, |p, _| p.composer_state.composer.entity_id()),
                    editor
                );
                assert!(visible_draft(&panel, cx).contains(&original));
                cx.update(|window, cx| {
                    assert!(panel.read(cx).composer_focus_handle(cx).is_focused(window))
                });

                // Select with the real editor action; a resource repaint must
                // retain that selection (typing afterwards replaces all text).
                cx.simulate_keystrokes("cmd-a");
                let record = decode_record(json!({"type":"message_end","message":message}));
                assert_eq!(
                    presentation_source.resource.route_runtime_event(
                        (RuntimeEvent {
                            observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(
                            ),
                            session_id: SessionId::new("session-probe"),
                            generation: 1,
                            kind: RuntimeEventKind::Record(record),
                        })
                        .into()
                    ),
                    RoutedEvent::Applied
                );
                presentation_source.publish(&resource, cx);
                cx.run_until_parked();
                paint(&panel, cx);
                cx.update(|window, cx| window.input(&original, cx));
                cx.run_until_parked();
                assert_eq!(visible_draft(&panel, cx), original);
            }
            assert_eq!(slot == DraftSlot::Prompt, !running);
            resource.read_with(cx, |r, _| {
                assert_eq!(r.drafts().prompt, "prompt \n\t");
                assert_eq!(r.drafts().steer, if running { "steer \n\t" } else { "" });
                assert_eq!(
                    r.drafts().follow_up,
                    if running { "follow up \n\t" } else { "" }
                );
            });
        }
    }
}
