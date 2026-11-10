use gpui_kit::test::TestWindowExt as _;

use super::{
    Cell, ConversationPhase, Rc, RefCell, RuntimeState, TestAppContext, activate, focus_composer,
    paint, setup, setup_source, visible_draft,
};
use crate::{
    controller::{QueueAction, QueueCard, QueueTarget},
    panel::QueuedCompact,
};

#[gpui_kit::test]
fn many_cards_scroll_without_displacing_editor_send_or_stop(cx: &mut TestAppContext) {
    use gpui_kit::{ScrollDelta, ScrollEvent, point, px, size};
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    cx.simulate_resize(size(px(1000.), px(520.)));
    let actions = Rc::new(RefCell::new(Vec::new()));
    let action_log = actions.clone();
    let sent = Rc::new(RefCell::new(Vec::new()));
    let sent_log = sent.clone();
    let stopped = Rc::new(Cell::new(false));
    let stop_log = stopped.clone();
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Running);
    presentation_source.publish(&resource, cx);
    panel.update(cx, |panel, cx| {
        panel.set_queue_sink(Rc::new(move |_, target, _, _| {
            action_log.borrow_mut().push(target);
            false
        }));
        panel.set_submit_sink(Rc::new(move |_, text, _| {
            sent_log.borrow_mut().push(text);
            true
        }));
        panel.set_stop_sink(Rc::new(move |_, _| stop_log.set(true)));
        panel.set_queue_cards(
            (0..30)
                .map(|index| QueueCard {
                    mutable: true,
                    target: QueueTarget {
                        item: None,
                        generation: 7,
                        request: format!("card-{index}"),
                    },
                    text: format!("queued {index}"),
                    images: 0,
                })
                .collect(),
            false,
            cx,
        );
    });
    activate(&panel, true, cx);
    for _ in 0..4 {
        paint(&panel, cx);
    }
    cx.update(|window, cx| {
        window.click("session-composer-input", cx);
        window.input("still reachable", cx);
    });
    paint(&panel, cx);
    let (queue, last_before, input) = cx.update(|window, _| {
        let pane = window.find("session-pane-left").bounds();
        let queue = window.find("session-pending-queue").bounds();
        let input = window.find("session-composer-input").bounds();
        for id in [
            "session-composer-input",
            "session-composer-send",
            "session-stop",
        ] {
            let bounds = window.find(id).bounds();
            assert!(
                bounds.top() >= pane.top() && bounds.bottom() <= pane.bottom(),
                "{id} must remain reachable: {bounds:?} / {pane:?}"
            );
        }
        (
            queue,
            window.find(("session-queued-delete", 29usize)).bounds(),
            input,
        )
    });
    for _ in 0..8 {
        cx.simulate_event(ScrollEvent {
            position: queue.center(),
            delta: ScrollDelta::Pixels(point(px(0.), px(-180.))),
            ..Default::default()
        });
        paint(&panel, cx);
    }
    cx.update(|window, cx| {
        let last = window.find(("session-queued-delete", 29usize)).bounds();
        assert!(
            last.top() < last_before.top(),
            "wheel must move queue content"
        );
        assert!(last.top() >= queue.top() && last.bottom() <= queue.bottom());
        assert_eq!(window.find("session-composer-input").bounds(), input);
        window.click(("session-queued-delete", 29usize), cx);
    });
    assert_eq!(actions.borrow().last().unwrap().request, "card-29");
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert_eq!(&*sent.borrow(), &["still reachable".to_string()]);
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-stop", cx));
    assert!(stopped.get());
}

#[gpui_kit::test]
fn queued_compact_uses_a_regular_queue_row_and_delete_clears_the_intent(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 0);
    panel.update(cx, |panel, cx| {
        panel.composer_state.queued_compact = Some(QueuedCompact {
            display: "/compact focus on the API".into(),
            instructions: Some("focus on the API".into()),
        });
        cx.notify();
    });
    activate(&panel, true, cx);
    paint(&panel, cx);
    cx.update(|window, cx| {
        let row = window.find("session-queued-compact");
        assert!(row.visible());
        assert_eq!(row.label(), Some("/compact focus on the API"));
        window.click(("session-queued-compact-delete", 0usize), cx);
    });
    paint(&panel, cx);
    assert!(
        panel.read_with(cx, |panel, _| panel.composer_state.queued_compact.is_none()),
        "removing the waiting command must not dispatch or retain it"
    );
}

#[gpui_kit::test]
fn painted_queue_controls_dispatch_exact_identity_and_keep_visible_unsent_input(
    cx: &mut TestAppContext,
) {
    let (_, panel, cx) = setup(cx, 0);
    let received = Rc::new(RefCell::new(Vec::new()));
    let received_sink = received.clone();
    let target = QueueTarget {
        item: None,
        generation: 7,
        request: "second-equal-caption".into(),
    };
    panel.update(cx, |panel, cx| {
        panel.set_queue_sink(Rc::new(move |_, target, action, _| {
            received_sink.borrow_mut().push((target, action));
            false
        }));
        panel.set_queue_cards(
            vec![QueueCard {
                mutable: true,
                target: target.clone(),
                text: "same caption".into(),
                images: 2,
            }],
            false,
            cx,
        );
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("new unsent \n\t", cx));
    paint(&panel, cx);
    for (id, action) in [
        ("session-queued-edit", QueueAction::Edit),
        ("session-queued-delete", QueueAction::Delete),
        ("session-queued-priority", QueueAction::Priority),
    ] {
        cx.update(|window, cx| window.click((id, 0usize), cx));
        assert_eq!(received.borrow().last(), Some(&(target.clone(), action)));
        assert_eq!(visible_draft(&panel, cx), "new unsent \n\t");
    }
}

#[gpui_kit::test]
fn paused_queue_resume_is_explicit_identity_bound_and_keeps_the_editor_draft(
    cx: &mut TestAppContext,
) {
    use octarium_agent_protocol::{
        AgentEnvelope, AgentEvent, AgentObservation, SessionSelection, SessionSettingsFacts,
    };
    use octarium_domain::session::queue::{QueuePauseReason, QueueState};
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    source.resource.attach_runtime(7).unwrap();
    source.resource.set_runtime_state(RuntimeState::Idle);
    source.resource.settings.confirmed = Some(SessionSelection {
        session_id: "session-probe".into(),
        settings: Some(SessionSettingsFacts::discovered(9, vec![], false, false)),
        ..Default::default()
    });
    source.resource.settings.runtime_confirmed = true;
    source.input_capabilities = Some(
        octarium_api::snapshots::InputCapabilities::new(false, true, true).with_queue_resume(true),
    );
    source.resource.route_runtime_event(AgentEnvelope {
        session_id: source.resource.summary().id.clone(),
        generation: 7,
        observation: AgentObservation::synthetic(),
        kind: AgentEvent::QueueStateChanged(QueueState::new(Some(
            QueuePauseReason::SettingsChanged,
        ))),
    });
    source.publish(&resource, cx);
    let lease = resource.read_with(cx, |r, _| {
        r.settings().unwrap().confirmed_lease.clone().unwrap()
    });
    let target = QueueTarget {
        item: Some(octarium_api::identity::QueueItemId::new(
            lease,
            std::num::NonZeroU64::new(1).unwrap(),
        )),
        generation: 7,
        request: "retained-occurrence".into(),
    };
    let received = Rc::new(RefCell::new(Vec::new()));
    let sink = received.clone();
    panel.update(cx, |panel, cx| {
        panel.set_queue_sink(Rc::new(move |_, target, action, _| {
            sink.borrow_mut().push((target, action));
            false
        }));
        panel.set_queue_cards(
            vec![QueueCard {
                target: target.clone(),
                mutable: true,
                text: "waiting".into(),
                images: 2,
            }],
            false,
            cx,
        );
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| {
        window.input("unsent draft", cx);
        window.press("enter", cx);
    });
    assert!(
        received.borrow().is_empty(),
        "editor Enter is not queue resume"
    );
    for width in [1040., 760.] {
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(800.)));
        paint(&panel, cx);
        cx.update(|window, cx| {
            let button = window.find("session-queue-resume");
            assert_ne!(button.disabled(), Some(true));
            let pane = window.find("session-pane-left").bounds();
            assert!(
                button.bounds().left() >= pane.left() && button.bounds().right() <= pane.right()
            );
            window.click("session-queue-resume", cx);
        });
        assert_eq!(
            received.borrow().last(),
            Some(&(target.clone(), QueueAction::Resume))
        );
        assert_eq!(visible_draft(&panel, cx), "unsent draft");
    }
    panel.update(cx, |panel, cx| {
        panel.set_queue_cards(
            vec![QueueCard {
                target: target.clone(),
                mutable: true,
                text: "waiting".into(),
                images: 2,
            }],
            true,
            cx,
        )
    });
    paint(&panel, cx);
    let count = received.borrow().len();
    cx.update(|window, cx| {
        assert_eq!(window.find("session-queue-resume").disabled(), Some(true));
        window.click("session-queue-resume", cx);
    });
    assert_eq!(received.borrow().len(), count);
    assert_eq!(visible_draft(&panel, cx), "unsent draft");
}

#[gpui_kit::test]
fn running_composer_submits_queue_input_and_preserves_stop_control(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    let sent = Rc::new(RefCell::new(Vec::new()));
    let sink = sent.clone();
    let stopped = Rc::new(Cell::new(false));
    let stop = stopped.clone();
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Running);
    presentation_source.resource.conversation_mut().phase = ConversationPhase::Streaming;
    presentation_source.publish(&resource, cx);
    panel.update(cx, |panel, _| {
        panel.set_submit_sink(Rc::new(move |_, text, _| {
            sink.borrow_mut().push(text);
            true
        }));
        panel.set_stop_sink(Rc::new(move |_, _| stop.set(true)));
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("queued while running", cx));
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert_eq!(&*sent.borrow(), &["queued while running".to_string()]);
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-stop", cx));
    assert!(stopped.get());
}
