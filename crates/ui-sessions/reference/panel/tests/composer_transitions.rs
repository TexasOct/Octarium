//! Painted Stop/Send controls retain exact payloads while runtime delivery changes.
use gpui_kit::test::TestWindowExt as _;
use octarium_domain::session::{DraftMode, PromptImage};

use super::{
    ComposerMode, ConversationPhase, DraftSlot, Rc, RefCell, RuntimeState, TestAppContext,
    activate, focus_composer, paint, setup_source, visible_draft,
};

fn image(name: &str) -> PromptImage {
    PromptImage {
        mime_type: "image/png".into(),
        data: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGP4z8DwHwQBEPgD/U6VwW8AAAAASUVORK5CYII=".into(),
        display_name: Some(name.into()),
    }
}

#[gpui_kit::test]
fn dirty_queue_editor_and_late_restoration_settle_into_prompt_without_loss(
    cx: &mut TestAppContext,
) {
    for mode in [ComposerMode::Steer, ComposerMode::FollowUp] {
        let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
        let source = match mode {
            ComposerMode::Steer => DraftMode::Steer,
            ComposerMode::FollowUp => DraftMode::FollowUp,
        };
        let sibling = match mode {
            ComposerMode::Steer => DraftMode::FollowUp,
            ComposerMode::FollowUp => DraftMode::Steer,
        };
        presentation_source
            .resource
            .set_runtime_state(RuntimeState::Running);
        presentation_source.publish(&resource, cx);
        resource.update(cx, |r, _| {
            r.set_composer_mode(mode);
            r.set_draft(source, "old \n\t".into());
            r.set_draft(sibling, "independent sibling".into());
            r.drafts_mut().prompt = "saved prompt \n\t".into();
        });
        activate(&panel, true, cx);
        focus_composer(&panel, cx);
        let delivered = Rc::new(RefCell::new(Vec::new()));
        let captured = delivered.clone();
        let idle = resource.clone();
        panel.update(cx, |p, _| {
            p.set_image_submit_sink(Rc::new(move |_, text, images, cx| {
                assert!(!idle.read(cx).uses_queue_drafts());
                captured.borrow_mut().push((text, images));
                true
            }))
        });
        // Queue the resource observer before the editor observer in the same GPUI update.
        // The input is painted and edited normally; its change event has not saved yet.
        cx.update(|w, cx| {
            resource.update(cx, |r, _| {
                r.drafts_mut().restore_payload(
                    source,
                    "returned \n\t".into(),
                    vec![image("late.png"), image("late.png")],
                );
            });
            presentation_source
                .resource
                .set_runtime_state(RuntimeState::Idle);
            presentation_source.publish(&resource, cx);
            w.input("new", cx);
        });
        cx.run_until_parked();
        paint(&panel, cx);
        let expected = "newold \n\t\n\nreturned \n\t\n\nsaved prompt \n\t";
        assert_eq!(visible_draft(&panel, cx), expected);
        assert_eq!(
            panel.read_with(cx, |p, _| p.composer_state.draft_binding.slot()),
            DraftSlot::Prompt
        );
        resource.read_with(cx, |r, _| {
            assert_eq!(r.drafts().prompt, expected);
            assert_eq!(
                r.drafts().prompt_images,
                vec![image("late.png"), image("late.png")]
            );
            assert!(r.drafts().draft(source).is_empty());
            assert!(r.drafts().draft_images(source).is_empty());
            assert_eq!(r.drafts().draft(sibling), "independent sibling");
        });
        cx.update(|w, _| assert!(w.find("session-draft-image-1").visible()));
        cx.update(|w, cx| w.click("session-composer-send", cx));
        cx.run_until_parked();
        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-composer-send", cx));
        assert_eq!(
            delivered.borrow().as_slice(),
            &[(
                expected.to_owned(),
                vec![image("late.png"), image("late.png")]
            )]
        );
        presentation_source
            .resource
            .set_runtime_state(RuntimeState::Running);
        presentation_source.publish(&resource, cx);
        cx.run_until_parked();
        assert_eq!(visible_draft(&panel, cx), "");
    }
}

#[gpui_kit::test]
fn text_only_stop_retains_exact_text_and_ordinary_prompt_delivery(cx: &mut TestAppContext) {
    for mode in [ComposerMode::Steer, ComposerMode::FollowUp] {
        let (presentation_source, resource, panel, cx) = setup_source(cx, 0);
        let presentation_source = Rc::new(RefCell::new(presentation_source));
        presentation_source
            .borrow_mut()
            .resource
            .set_runtime_state(RuntimeState::Running);
        presentation_source
            .borrow_mut()
            .resource
            .conversation_mut()
            .phase = ConversationPhase::Streaming;
        presentation_source.borrow_mut().publish(&resource, cx);
        resource.update(cx, |r, _| r.set_composer_mode(mode));
        let captured = Rc::new(RefCell::new(Vec::new()));
        let sent = captured.clone();
        let idle = resource.clone();
        let stopped_source = presentation_source.clone();
        let stopped_resource = resource.clone();
        panel.update(cx, |p, _| {
            p.set_stop_sink(Rc::new(move |_, cx| {
                let mut source = stopped_source.borrow_mut();
                source.resource.set_runtime_state(RuntimeState::Idle);
                source.resource.conversation_mut().phase = ConversationPhase::Settled;
                source.publish(&stopped_resource, cx);
            }));
            p.set_submit_sink(Rc::new(move |_, text, cx| {
                assert!(!idle.read(cx).uses_queue_drafts());
                sent.borrow_mut().push(text);
                true
            }));
        });
        activate(&panel, true, cx);
        focus_composer(&panel, cx);
        cx.update(|w, cx| w.input(" exact unsent \n\t", cx));
        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-stop", cx));
        cx.run_until_parked();
        paint(&panel, cx);
        assert_eq!(visible_draft(&panel, cx), " exact unsent \n\t");
        assert_eq!(
            panel.read_with(cx, |p, _| p.composer_state.draft_binding.slot()),
            DraftSlot::Prompt
        );
        cx.update(|w, cx| w.click("session-composer-send", cx));
        cx.run_until_parked();
        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-composer-send", cx));
        assert_eq!(captured.borrow().as_slice(), [" exact unsent \n\t"]);
        assert_eq!(visible_draft(&panel, cx), "");
    }
}

#[gpui_kit::test]
fn refused_delivery_keeps_newer_payload_visible_alongside_submitted_payload(
    cx: &mut TestAppContext,
) {
    let (_, resource, panel, cx) = setup_source(cx, 0);
    let newer = resource.clone();
    panel.update(cx, |p, _| {
        p.set_submit_sink(Rc::new(move |_, _, cx| {
            newer.update(cx, |r, cx| {
                r.drafts_mut().prompt = "newer \n\t".into();
                r.drafts_mut().prompt_images = vec![image("newer.png")];
                cx.notify();
            });
            false
        }))
    });
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    cx.update(|w, cx| w.input("submitted \n\t", cx));
    paint(&panel, cx);
    cx.update(|w, cx| w.click("session-composer-send", cx));
    cx.run_until_parked();
    paint(&panel, cx);
    assert_eq!(visible_draft(&panel, cx), "newer \n\t\n\nsubmitted \n\t");
    resource.read_with(cx, |r, _| {
        assert_eq!(r.drafts().prompt, "newer \n\t\n\nsubmitted \n\t");
        assert_eq!(r.drafts().prompt_images, vec![image("newer.png")]);
    });
    cx.update(|w, _| assert!(w.find("session-draft-image-0").visible()));
}

#[gpui_kit::test]
fn stop_and_settlement_keep_both_queue_modes_visible_and_send_once(cx: &mut TestAppContext) {
    for mode in [ComposerMode::Steer, ComposerMode::FollowUp] {
        for stop in [true, false] {
            for text in ["unfinished draft \n\t", " \n\t", ""] {
                let (presentation_source, resource, panel, cx) = setup_source(cx, 0);
                let presentation_source = Rc::new(RefCell::new(presentation_source));
                let source = match mode {
                    ComposerMode::Steer => DraftMode::Steer,
                    ComposerMode::FollowUp => DraftMode::FollowUp,
                };
                let sibling = match mode {
                    ComposerMode::Steer => DraftMode::FollowUp,
                    ComposerMode::FollowUp => DraftMode::Steer,
                };
                let queue_image = image("visible.png");
                let saved_image = image("saved.png");
                presentation_source
                    .borrow_mut()
                    .resource
                    .set_runtime_state(RuntimeState::Running);
                presentation_source
                    .borrow_mut()
                    .resource
                    .conversation_mut()
                    .phase = ConversationPhase::Streaming;
                presentation_source.borrow_mut().publish(&resource, cx);
                resource.update(cx, |r, _| {
                    r.set_composer_mode(mode);
                    r.set_draft_images(source, vec![queue_image.clone(), queue_image.clone()]);
                    r.set_draft(sibling, "independent sibling \n\t".into());
                    r.set_draft_images(sibling, vec![image("sibling.png")]);
                    if !text.is_empty() {
                        r.drafts_mut().prompt = "saved prompt \n\t".into();
                        r.drafts_mut().prompt_images = vec![saved_image.clone()];
                    }
                });
                let stopped_source = presentation_source.clone();
                let stopped_resource = resource.clone();
                let delivered = Rc::new(RefCell::new(Vec::new()));
                let captured = delivered.clone();
                let delivery_resource = resource.clone();
                panel.update(cx, |p, _| {
                    p.set_stop_sink(Rc::new(move |_, cx| {
                        let mut source = stopped_source.borrow_mut();
                        source.resource.set_runtime_state(RuntimeState::Idle);
                        source.resource.conversation_mut().phase = ConversationPhase::Settled;
                        source.publish(&stopped_resource, cx);
                    }));
                    p.set_image_submit_sink(Rc::new(move |_, text, images, cx| {
                        assert!(
                            !delivery_resource.read(cx).uses_queue_drafts(),
                            "idle sink uses ordinary Prompt routing"
                        );
                        captured.borrow_mut().push((text, images));
                        true
                    }));
                });
                activate(&panel, true, cx);
                focus_composer(&panel, cx);
                cx.update(|w, cx| w.input(text, cx));
                paint(&panel, cx);
                cx.update(|w, _| {
                    assert!(w.find("session-draft-image-0").visible());
                    assert!(w.find("session-draft-image-1").visible());
                });
                assert_eq!(visible_draft(&panel, cx), text);
                if stop {
                    cx.update(|w, cx| w.click("session-stop", cx));
                } else {
                    presentation_source
                        .borrow_mut()
                        .resource
                        .set_runtime_state(RuntimeState::Idle);
                    presentation_source
                        .borrow_mut()
                        .resource
                        .conversation_mut()
                        .phase = ConversationPhase::Settled;
                    presentation_source.borrow_mut().publish(&resource, cx);
                }
                cx.run_until_parked();
                paint(&panel, cx);
                let expected = if text.is_empty() {
                    String::new()
                } else {
                    format!("{text}\n\nsaved prompt \n\t")
                };
                let mut expected_images = vec![queue_image.clone(), queue_image.clone()];
                if !text.is_empty() {
                    expected_images.push(saved_image);
                }
                assert_eq!(visible_draft(&panel, cx), expected);
                assert_eq!(
                    panel.read_with(cx, |p, _| p.composer_state.draft_binding.slot()),
                    DraftSlot::Prompt
                );
                resource.read_with(cx, |r, _| {
                    assert_eq!(r.drafts().prompt, expected);
                    assert_eq!(r.drafts().prompt_images, expected_images);
                    assert!(r.drafts().draft(source).is_empty());
                    assert!(r.drafts().draft_images(source).is_empty());
                    assert_eq!(r.drafts().draft(sibling), "independent sibling \n\t");
                    assert_eq!(r.drafts().draft_images(sibling), &[image("sibling.png")]);
                });
                cx.update(|w, _| assert!(w.find("session-draft-image-0").visible()));
                cx.update(|w, cx| w.click("session-composer-send", cx));
                cx.run_until_parked();
                paint(&panel, cx);
                cx.update(|w, cx| w.click("session-composer-send", cx));
                assert_eq!(
                    delivered.borrow().as_slice(),
                    &[(expected, expected_images)]
                );
                assert_eq!(visible_draft(&panel, cx), "");
                presentation_source
                    .borrow_mut()
                    .resource
                    .set_runtime_state(RuntimeState::Starting);
                presentation_source.borrow_mut().publish(&resource, cx);
                cx.run_until_parked();
                assert_eq!(
                    panel.read_with(cx, |p, _| p.composer_state.draft_binding.slot()),
                    DraftSlot::Prompt
                );
                presentation_source
                    .borrow_mut()
                    .resource
                    .set_runtime_state(RuntimeState::Running);
                presentation_source.borrow_mut().publish(&resource, cx);
                cx.run_until_parked();
                assert_eq!(
                    visible_draft(&panel, cx),
                    "",
                    "transferred source cannot resurrect next turn"
                );
            }
        }
    }
}

#[gpui_kit::test]
fn settled_refusal_and_late_queue_reply_preserve_new_edits_and_slot_ownership(
    cx: &mut TestAppContext,
) {
    for mode in [ComposerMode::Steer, ComposerMode::FollowUp] {
        let (mut presentation_source, resource, panel, cx) = setup_source(cx, 0);
        let source = match mode {
            ComposerMode::Steer => DraftMode::Steer,
            ComposerMode::FollowUp => DraftMode::FollowUp,
        };
        presentation_source
            .resource
            .set_runtime_state(RuntimeState::Running);
        presentation_source.publish(&resource, cx);
        resource.update(cx, |r, _| r.set_composer_mode(mode));
        activate(&panel, true, cx);
        focus_composer(&panel, cx);
        cx.update(|w, cx| w.input("unsent \n\t", cx));
        // Resource notification is queued in the same update as a new editor edit.
        cx.update(|w, cx| {
            presentation_source
                .resource
                .set_runtime_state(RuntimeState::Idle);
            presentation_source.publish(&resource, cx);
            w.input("new", cx);
        });
        cx.run_until_parked();
        assert_eq!(visible_draft(&panel, cx), "unsent \n\tnew");
        let refused = resource.clone();
        panel.update(cx, |p, _| {
            p.set_submit_sink(Rc::new(move |_, _, cx| {
                refused.update(cx, |r, cx| {
                    r.drafts_mut().restore_payload(
                        source,
                        "late returned queue \n\t".into(),
                        vec![image("late.png")],
                    );
                    cx.notify();
                });
                false
            }))
        });
        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-composer-send", cx));
        cx.run_until_parked();
        assert_eq!(visible_draft(&panel, cx), "unsent \n\tnew");
        assert_eq!(
            panel.read_with(cx, |p, _| p.composer_state.draft_binding.slot()),
            DraftSlot::Prompt
        );
        resource.read_with(cx, |r, _| {
            assert_eq!(r.drafts().prompt, "unsent \n\tnew");
            assert_eq!(r.drafts().draft(source), "late returned queue \n\t");
            assert_eq!(r.drafts().draft_images(source), &[image("late.png")]);
        });
        let accepted = resource.clone();
        panel.update(cx, |p, _| {
            p.set_submit_sink(Rc::new(move |_, text, cx| {
                assert_eq!(text, "unsent \n\tnew");
                accepted.update(cx, |r, cx| {
                    r.drafts_mut().prompt = "newer edit \n\t".into();
                    cx.notify();
                });
                true
            }))
        });
        paint(&panel, cx);
        cx.update(|w, cx| w.click("session-composer-send", cx));
        cx.run_until_parked();
        assert_eq!(visible_draft(&panel, cx), "newer edit \n\t");
        resource.read_with(cx, |r, _| {
            assert_eq!(r.drafts().draft(source), "late returned queue \n\t")
        });
    }
}
