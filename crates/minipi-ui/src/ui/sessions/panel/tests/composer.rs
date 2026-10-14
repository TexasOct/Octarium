use super::{
    Cell, ComposerMode, DraftSlot, Rc, RefCell, RuntimeState, SubmitSink, TestAppContext, activate,
    focus_composer, paint, setup, visible_draft,
};

use gpui_kit::test::TestWindowExt as _;

#[gpui_kit::test]
fn accepted_sink_preserves_newer_resource_draft_exact_bytes(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    let sink_resource = resource.clone();
    panel.update(cx, |panel, _| {
        panel.set_submit_sink(Rc::new(move |_, prompt, cx| {
            assert_eq!(prompt, "submitted \n\t");
            sink_resource.update(cx, |resource, cx| {
                resource.drafts_mut().prompt = "newer \n\t".into();
                cx.notify();
            });
            true
        }));
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("submitted \n\t", cx));
    panel.update_in(cx, |panel, window, cx| panel.submit_draft(window, cx));
    cx.run_until_parked();
    assert_eq!(visible_draft(&panel, cx), "newer \n\t");
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "newer \n\t"
    );
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.draft_binding.slot()),
        DraftSlot::Prompt
    );
}

#[gpui_kit::test]
fn composer_draft_is_retained_by_the_resource_across_activation(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    paint(&panel, cx);
    let composer_focus = panel.read_with(cx, |panel, cx| {
        panel
            .composer
            .read(cx)
            .presentation()
            .focus_handle()
            .clone()
    });
    cx.update(|window, cx| {
        composer_focus.focus(window, cx);
        window.input("half typed prompt", cx);
    });
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "half typed prompt"
    );

    activate(&panel, false, cx);
    activate(&panel, true, cx);
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel.composer.read(cx).value().to_string()),
        "half typed prompt"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        None,
        "editing a draft must not start a Pi runtime"
    );
}

#[gpui_kit::test]
fn focused_composer_restores_resource_draft_without_writing_it_back(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("original", cx));
    assert_eq!(visible_draft(&panel, cx), "original");

    resource.update(cx, |resource, cx| {
        resource.drafts_mut().prompt = "restored".into();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(visible_draft(&panel, cx), "restored");
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "restored"
    );
    cx.update(|window, cx| window.input("!", cx));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "!restored"
    );
}

#[gpui_kit::test]
fn running_to_idle_preserves_both_slots_and_next_keystroke(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running);
        resource.drafts_mut().prompt = "saved prompt".into();
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("steering", cx));
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.draft_binding.slot()),
        DraftSlot::Steer
    );

    resource.update(cx, |resource, cx| {
        resource.set_runtime_state(RuntimeState::Idle);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(visible_draft(&panel, cx), "steering\n\nsaved prompt");
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.draft_binding.slot()),
        DraftSlot::Prompt
    );
    cx.update(|window, cx| window.input("!", cx));
    resource.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().steer, "");
        assert_eq!(resource.drafts().prompt, "!steering\n\nsaved prompt");
    });
}

#[gpui_kit::test]
fn steer_and_follow_up_switches_preserve_independent_drafts(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    resource.update(cx, |resource, _| {
        resource.set_runtime_state(RuntimeState::Running)
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("steer me", cx));

    resource.update(cx, |resource, cx| {
        resource.set_composer_mode(ComposerMode::FollowUp);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(visible_draft(&panel, cx), "");
    cx.update(|window, cx| window.input("later", cx));

    resource.update(cx, |resource, cx| {
        resource.set_composer_mode(ComposerMode::Steer);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(visible_draft(&panel, cx), "steer me");
    cx.update(|window, cx| window.input("!", cx));
    resource.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().steer, "!steer me");
        assert_eq!(resource.drafts().follow_up, "later");
    });
}

#[gpui_kit::test]
fn accepted_sink_transition_clears_only_submitted_slot(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().steer = "keep this queued draft".into();
    });
    let sink_resource = resource.clone();
    panel.update(cx, |panel, _| {
        panel.set_submit_sink(Rc::new(move |_, prompt, cx| {
            assert_eq!(prompt, "send me");
            sink_resource.update(cx, |resource, cx| {
                resource.set_runtime_state(RuntimeState::Starting);
                cx.notify();
            });
            true
        }));
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.draft_binding.slot()),
        DraftSlot::Prompt
    );
    cx.update(|window, cx| window.input("send me", cx));
    panel.update_in(cx, |panel, window, cx| panel.submit_draft(window, cx));
    cx.run_until_parked();
    // Starting still delivers the first prompt plainly, so the composer
    // stays on the prompt slot, the accepted text is gone, and the
    // preseeded steering draft is untouched.
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.draft_binding.slot()),
        DraftSlot::Prompt
    );
    resource.read_with(cx, |resource, _| {
        assert_eq!(resource.runtime_state(), &RuntimeState::Starting);
        assert!(resource.drafts().prompt.is_empty());
        assert_eq!(resource.drafts().steer, "keep this queued draft");
    });
    assert_eq!(visible_draft(&panel, cx), "");

    // The first turn is running, so the composer switches to the queue
    // slot. It shows the untouched preseeded steer, not the accepted prompt.
    resource.update(cx, |resource, cx| {
        resource.set_runtime_state(RuntimeState::Running);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.draft_binding.slot()),
        DraftSlot::Steer
    );
    assert_eq!(visible_draft(&panel, cx), "keep this queued draft");
    resource.read_with(cx, |resource, _| {
        assert!(resource.drafts().prompt.is_empty());
        assert_eq!(resource.drafts().steer, "keep this queued draft");
    });

    // Settling transfers the currently visible unsent queue draft to plain delivery.
    resource.update(cx, |resource, cx| {
        resource.set_runtime_state(RuntimeState::Idle);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.draft_binding.slot()),
        DraftSlot::Prompt
    );
    assert_eq!(visible_draft(&panel, cx), "keep this queued draft");
    resource.read_with(cx, |resource, _| {
        assert_eq!(resource.drafts().prompt, "keep this queued draft");
        assert!(resource.drafts().steer.is_empty());
    });
}

#[gpui_kit::test]
fn rejected_sink_transition_keeps_submitted_slot_and_visible_input(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    let sink_resource = resource.clone();
    panel.update(cx, |panel, _| {
        panel.set_submit_sink(Rc::new(move |_, _, cx| {
            sink_resource.update(cx, |resource, cx| {
                resource.set_runtime_state(RuntimeState::Starting);
                cx.notify();
            });
            false
        }));
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("keep me", cx));
    panel.update_in(cx, |panel, window, cx| panel.submit_draft(window, cx));
    cx.run_until_parked();
    assert_eq!(visible_draft(&panel, cx), "keep me");
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "keep me"
    );
    assert!(panel.read_with(cx, |panel, _| panel.notice.is_some()));
}

#[gpui_kit::test]
fn submit_routes_through_the_shell_and_a_refusal_keeps_the_draft(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    let submitted: Rc<RefCell<Vec<(String, String)>>> = Rc::new(RefCell::new(Vec::new()));
    let accepted = Rc::new(Cell::new(true));
    let sink_submitted = submitted.clone();
    let sink_accepted = accepted.clone();
    let sink: SubmitSink = Rc::new(move |session_id, prompt, _cx| {
        sink_submitted
            .borrow_mut()
            .push((session_id.0.clone(), prompt));
        sink_accepted.get()
    });
    panel.update(cx, |panel, _| panel.set_submit_sink(sink));
    activate(&panel, true, cx);
    paint(&panel, cx);
    let composer_focus = panel.read_with(cx, |panel, cx| {
        panel
            .composer
            .read(cx)
            .presentation()
            .focus_handle()
            .clone()
    });
    cx.update(|window, cx| {
        composer_focus.focus(window, cx);
        window.input("run the tests", cx);
        window.render_frame(cx);
    });

    accepted.set(false);
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert_eq!(submitted.borrow().len(), 1);
    assert_eq!(
        submitted.borrow()[0],
        ("session-probe".to_owned(), "run the tests".to_owned())
    );
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel.composer.read(cx).value().to_string()),
        "run the tests",
        "a refused command keeps the draft in the composer"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "run the tests"
    );
    assert!(panel.read_with(cx, |panel, _| panel.notice.is_some()));

    accepted.set(true);
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert_eq!(submitted.borrow().len(), 2);
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel.composer.read(cx).value().to_string()),
        "",
        "an accepted command clears the composer"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
    assert!(panel.read_with(cx, |panel, _| panel.notice.is_none()));
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.runtime_generation()),
        None,
        "the panel never owns the Pi process"
    );
}

#[gpui_kit::test]
fn queue_controls_are_compact_accessible_and_switch_draft_slots(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    resource.update(cx, |resource, cx| {
        resource.set_runtime_state(RuntimeState::Running);
        cx.notify();
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        for (id, label) in [
            ("session-queue-steer", "Steer"),
            ("session-queue-follow-up", "Follow-up"),
        ] {
            let button = window.find(id);
            assert_eq!(button.label(), Some(label));
            assert_eq!(button.role(), Some(gpui_kit::Role::Button));
            assert!(button.bounds().size.width <= gpui_kit::px(40.0));
            assert!(button.bounds().size.height <= gpui_kit::px(40.0));
        }
        let send = window.find("session-composer-send");
        assert_eq!(send.label(), Some("Send prompt"));
        assert!(send.bounds().size.width <= gpui_kit::px(40.0));
        assert!(send.bounds().size.height <= gpui_kit::px(40.0));
    });
    cx.update(|window, cx| window.input("steer draft", cx));
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-queue-follow-up", cx));
    assert_eq!(visible_draft(&panel, cx), "");
    resource.read_with(cx, |resource, _| {
        assert_eq!(resource.composer_mode(), ComposerMode::FollowUp);
        assert_eq!(resource.drafts().steer, "steer draft");
    });
    paint(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(window.find("session-queue-steer").label(), Some("Steer"));
        assert_eq!(
            window.find("session-queue-follow-up").label(),
            Some("Follow-up")
        );
    });
    cx.update(|window, cx| window.click("session-queue-steer", cx));
    assert_eq!(visible_draft(&panel, cx), "steer draft");
    resource.read_with(cx, |resource, _| {
        assert_eq!(resource.composer_mode(), ComposerMode::Steer);
    });
    paint(&panel, cx);
}

#[gpui_kit::test]
fn send_is_disabled_for_blank_drafts_and_enabled_for_sendable_text(cx: &mut TestAppContext) {
    let (resource, panel, cx) = setup(cx, 0);
    let submitted: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let sink_submitted = submitted.clone();
    panel.update(cx, |panel, _| {
        panel.set_submit_sink(Rc::new(move |_, prompt, _| {
            sink_submitted.borrow_mut().push(prompt);
            true
        }));
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert!(
        submitted.borrow().is_empty(),
        "disabled Send does not submit"
    );
    cx.update(|window, cx| window.input("   ", cx));
    paint(&panel, cx);
    cx.update(|window, _| {
        let send = window.find("session-composer-send");
        assert_eq!(send.label(), Some("Send prompt"));
    });
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert!(submitted.borrow().is_empty(), "whitespace is not sendable");

    cx.update(|window, cx| window.input("send this", cx));
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert_eq!(submitted.borrow().as_slice(), ["   send this"]);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
}
