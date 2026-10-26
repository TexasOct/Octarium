use gpui_kit::test::TestWindowExt as _;

use super::{
    Cell, ComposerMode, DraftSlot, Rc, RefCell, RuntimeState, SubmitSink, TestAppContext, activate,
    focus_composer, paint, setup, setup_source, visible_draft,
};

#[gpui_kit::test]
fn focused_enter_queue_and_multiline_paste_use_existing_sink(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Running);
    presentation_source.publish(&resource, cx);
    let sent = Rc::new(RefCell::new(Vec::new()));
    panel.update(cx, |panel, _| {
        let sent = sent.clone();
        panel.set_submit_sink(Rc::new(move |_, text, _| {
            sent.borrow_mut().push(text);
            true
        }));
    });
    activate(&panel, true, cx);
    paint(&panel, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("one\ntwo".into()));
        window.press("secondary-v", cx);
        window.press("shift-enter", cx);
    });
    assert!(sent.borrow().is_empty());
    assert_eq!(visible_draft(&panel, cx), "one\ntwo\n");
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(*sent.borrow(), ["one\ntwo\n"]);
    assert_eq!(visible_draft(&panel, cx), "");
}

#[gpui_kit::test]
fn send_hover_shortcuts_keep_accessible_labels_in_both_locales_and_queue_modes(
    cx: &mut TestAppContext,
) {
    use crate::{domain::settings::locale::SupportedLocale, i18n::message::MessageId};
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("hover draft", cx));
    for queued in [false, true] {
        resource.update(cx, |resource, _| {
            if queued {
                resource.drafts_mut().steer = "hover draft".into();
            }
        });
        presentation_source.resource.set_runtime_state(if queued {
            RuntimeState::Running
        } else {
            RuntimeState::Idle
        });
        presentation_source.publish(&resource, cx);
        for (locale, hint, label) in [
            (
                SupportedLocale::EnUs,
                if queued {
                    "Enter to add to queue · Shift+Enter for a newline"
                } else {
                    "Enter to send · Shift+Enter for a newline"
                },
                if queued {
                    "Add message to queue"
                } else {
                    "Send prompt"
                },
            ),
            (
                SupportedLocale::ZhCn,
                if queued {
                    "Enter 添加到队列 · Shift+Enter 换行"
                } else {
                    "Enter 发送 · Shift+Enter 换行"
                },
                if queued {
                    "添加消息到队列"
                } else {
                    "发送提示"
                },
            ),
        ] {
            panel.update_in(cx, |panel, window, cx| panel.set_locale(locale, window, cx));
            for _ in 0..3 {
                paint(&panel, cx);
            }
            assert_eq!(
                panel.read_with(cx, |panel, _| panel.text(if queued {
                    MessageId::SessionQueueAddHint
                } else {
                    MessageId::SessionSendHint
                })),
                hint
            );
            cx.update(|window, cx| {
                assert_eq!(window.find("session-composer-send").label(), Some(label));
                window.hover("session-composer-send", cx);
            });
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(600));
            cx.run_until_parked();
            paint(&panel, cx);
            // Stock Tooltip's popup is not registered with test_support; this
            // exercises hover lifecycle, not a painted tooltip text oracle.
        }
    }
}

#[gpui_kit::test]
fn focused_enter_sends_once_and_guards_refusal_busy_empty_and_ime(cx: &mut TestAppContext) {
    use gpui_kit::InputHandler as _;
    let (_, panel, cx) = setup(cx, 0);
    let sent = Rc::new(RefCell::new(Vec::new()));
    let accept = Rc::new(Cell::new(true));
    panel.update(cx, |panel, _| {
        let sent = sent.clone();
        let accept = accept.clone();
        panel.set_submit_sink(Rc::new(move |_, text, _| {
            sent.borrow_mut().push(text);
            accept.get()
        }));
    });
    activate(&panel, true, cx);
    paint(&panel, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.press("enter", cx));
    assert!(sent.borrow().is_empty());
    cx.update(|window, cx| window.input("hello", cx));
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(*sent.borrow(), ["hello"]);
    assert_eq!(visible_draft(&panel, cx), "");
    cx.update(|window, cx| window.input("refused", cx));
    accept.set(false);
    cx.update(|window, cx| window.press("secondary-enter", cx));
    assert_eq!(*sent.borrow(), ["hello", "refused"]);
    assert_eq!(visible_draft(&panel, cx), "refused");
    panel.update(cx, |panel, _| panel.queue_busy = true);
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(sent.borrow().len(), 2);
    panel.update(cx, |panel, _| panel.queue_busy = false);
    cx.update(|window, cx| {
        window.press("secondary-a", cx);
        window.input(" \t", cx);
    });
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(sent.borrow().len(), 2);
    let editor = panel.read_with(cx, |panel, _| panel.composer_state.composer.clone());
    cx.update(|window, cx| {
        window.press("secondary-a", cx);
        let mut handler =
            gpui_kit::ElementInputHandler::new(editor.read(cx).input_bounds(), editor.clone());
        handler.replace_and_mark_text_in_range(None, "中文", Some(2..2), window, cx);
        assert_eq!(handler.marked_text_range(window, cx), Some(0..2));
    });
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(
        sent.borrow().len(),
        2,
        "marked candidate Enter must not submit"
    );
    cx.update(|window, cx| {
        let mut handler =
            gpui_kit::ElementInputHandler::new(editor.read(cx).input_bounds(), editor.clone());
        handler.replace_text_in_range(None, "中文", window, cx);
        assert_eq!(handler.marked_text_range(window, cx), None);
    });
    accept.set(true);
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(sent.borrow().last().unwrap(), "中文");
    assert_eq!(visible_draft(&panel, cx), "");
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.composer_state.composer.entity_id()),
        editor.entity_id()
    );
    cx.update(|window, cx| window.input("other focus", cx));
    panel.update_in(cx, |panel, window, cx| panel.focus(window, cx));
    cx.update(|window, cx| window.press("enter", cx));
    assert_eq!(sent.borrow().len(), 3);
    assert_eq!(visible_draft(&panel, cx), "other focus");
}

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
        panel.read_with(cx, |panel, _| panel.composer_state.draft_binding.slot()),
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
            .composer_state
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
        panel.read_with(cx, |panel, cx| panel
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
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
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Running);
    presentation_source.publish(&resource, cx);
    resource.update(cx, |resource, _| {
        resource.drafts_mut().prompt = "saved prompt".into();
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("steering", cx));
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.composer_state.draft_binding.slot()),
        DraftSlot::Steer
    );

    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Idle);
    presentation_source.publish(&resource, cx);
    cx.run_until_parked();
    assert_eq!(visible_draft(&panel, cx), "steering\n\nsaved prompt");
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.composer_state.draft_binding.slot()),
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
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Running);
    presentation_source.publish(&resource, cx);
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
    let (source, resource, panel, cx) = setup_source(cx, 0);
    let source = Rc::new(RefCell::new(source));
    resource.update(cx, |resource, _| {
        resource.drafts_mut().steer = "keep this queued draft".into();
    });
    let sink_resource = resource.clone();
    let sink_source = source.clone();
    panel.update(cx, |panel, _| {
        panel.set_submit_sink(Rc::new(move |_, prompt, cx| {
            assert_eq!(prompt, "send me");
            sink_source
                .borrow_mut()
                .resource
                .set_runtime_state(RuntimeState::Starting);
            sink_source.borrow_mut().publish(&sink_resource, cx);
            true
        }));
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.composer_state.draft_binding.slot()),
        DraftSlot::Prompt
    );
    cx.update(|window, cx| window.input("send me", cx));
    panel.update_in(cx, |panel, window, cx| panel.submit_draft(window, cx));
    cx.run_until_parked();
    // Starting still delivers the first prompt plainly, so the composer
    // stays on the prompt slot, the accepted text is gone, and the
    // preseeded steering draft is untouched.
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.composer_state.draft_binding.slot()),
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
    source
        .borrow_mut()
        .resource
        .set_runtime_state(RuntimeState::Running);
    source.borrow_mut().publish(&resource, cx);
    cx.run_until_parked();
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.composer_state.draft_binding.slot()),
        DraftSlot::Steer
    );
    assert_eq!(visible_draft(&panel, cx), "keep this queued draft");
    resource.read_with(cx, |resource, _| {
        assert!(resource.drafts().prompt.is_empty());
        assert_eq!(resource.drafts().steer, "keep this queued draft");
    });

    // Settling transfers the currently visible unsent queue draft to plain delivery.
    source
        .borrow_mut()
        .resource
        .set_runtime_state(RuntimeState::Idle);
    source.borrow_mut().publish(&resource, cx);
    cx.run_until_parked();
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.composer_state.draft_binding.slot()),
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
    let (source, resource, panel, cx) = setup_source(cx, 0);
    let source = Rc::new(RefCell::new(source));
    let sink_resource = resource.clone();
    let sink_source = source.clone();
    panel.update(cx, |panel, _| {
        panel.set_submit_sink(Rc::new(move |_, _, cx| {
            sink_source
                .borrow_mut()
                .resource
                .set_runtime_state(RuntimeState::Starting);
            sink_source.borrow_mut().publish(&sink_resource, cx);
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
            .composer_state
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
        panel.read_with(cx, |panel, cx| panel
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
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
        panel.read_with(cx, |panel, cx| panel
            .composer_state
            .composer
            .read(cx)
            .value()
            .to_string()),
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
fn queued_send_remains_compact_and_accessible(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Running);
    presentation_source.publish(&resource, cx);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|window, cx| window.input("queued draft", cx));
    paint(&panel, cx);
    cx.update(|window, _| {
        let send = window.find("session-composer-send");
        assert_eq!(send.label(), Some("Add message to queue"));
        assert!(send.bounds().size.width <= gpui_kit::px(40.0));
        assert!(send.bounds().size.height <= gpui_kit::px(40.0));
    });
}

#[gpui_kit::test]
fn idle_send_stays_visible_but_blank_drafts_cannot_submit(cx: &mut TestAppContext) {
    let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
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
    cx.update(|window, cx| {
        assert_eq!(
            window.find("session-composer-send").label(),
            Some("Send prompt")
        );
        assert!(window.try_find("session-stop").is_none());
        window.click("session-composer-send", cx);
        window.press("enter", cx);
    });
    assert!(
        submitted.borrow().is_empty(),
        "empty input cannot submit through Send or Enter"
    );
    cx.update(|window, cx| window.input("   ", cx));
    paint(&panel, cx);
    cx.update(|window, cx| {
        window.click("session-composer-send", cx);
        window.press("enter", cx);
    });
    assert!(submitted.borrow().is_empty(), "whitespace is not sendable");

    cx.update(|window, cx| window.input("send this", cx));
    paint(&panel, cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("session-composer-send").label(),
            Some("Send prompt")
        );
    });
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert_eq!(submitted.borrow().as_slice(), ["   send this"]);
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        ""
    );
    paint(&panel, cx);
    cx.update(|window, cx| window.click("session-composer-send", cx));
    assert_eq!(submitted.borrow().as_slice(), ["   send this"]);

    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Running);
    presentation_source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| {
        assert!(window.try_find("session-composer-send").is_none());
        assert!(window.try_find("session-stop").is_some());
    });
    presentation_source
        .resource
        .set_runtime_state(RuntimeState::Idle);
    presentation_source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, cx| {
        assert!(window.try_find("session-stop").is_none());
        window.click("session-composer-send", cx);
    });
    assert_eq!(submitted.borrow().as_slice(), ["   send this"]);
}

#[gpui_kit::test]
fn stop_uses_runtime_eligibility_and_stopping_rejects_duplicate_clicks(cx: &mut TestAppContext) {
    let (mut source, resource, panel, cx) = setup_source(cx, 0);
    let stops = Rc::new(Cell::new(0));
    let received = stops.clone();
    panel.update(cx, |panel, _| {
        panel.set_stop_sink(Rc::new(move |_, _| received.set(received.get() + 1)));
    });
    activate(&panel, true, cx);
    source.resource.conversation_mut().phase = crate::domain::ConversationPhase::Streaming;
    source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-stop").is_none()));
    source.resource.set_runtime_state(RuntimeState::Running);
    source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, cx| {
        assert_eq!(
            window.find("session-stop").label(),
            Some("Stop active work")
        );
        let rem = window.rem_size();
        assert_eq!(
            window.find("session-stop").bounds().size,
            gpui_kit::size(rem * 2., rem * 2.)
        );
        assert_eq!(
            window.find("session-stop-icon").bounds().size,
            gpui_kit::size(rem * 1.125, rem * 1.125)
        );
        window.click("session-stop", cx);
    });
    assert_eq!(stops.get(), 1);
    source.resource.set_runtime_state(RuntimeState::Stopping);
    source.publish(&resource, cx);
    cx.run_until_parked();
    for _ in 0..3 {
        paint(&panel, cx);
    }
    cx.update(|window, cx| {
        assert_eq!(resource.read(cx).runtime_state(), &RuntimeState::Stopping);
        // Kit's stock Button blocks disabled events without projecting an
        // accessibility disabled flag; prove admission by the actual callback.
        window.hover("session-stop", cx);
        window.click("session-stop", cx);
    });
    assert_eq!(
        stops.get(),
        1,
        "disabled Stop must not emit another command"
    );
    source.resource.set_runtime_state(RuntimeState::Idle);
    source.publish(&resource, cx);
    paint(&panel, cx);
    cx.update(|window, _| assert!(window.try_find("session-stop").is_none()));
}
