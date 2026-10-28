//! Production authority and stock Root controls over the real local Backend.
use minipi_api::commands::{ModelChoice, PromptMode, ThinkingChoice};

use super::*;
use crate::SessionsHandle;

impl Fixture {
    /// The same opaque production owner used by workspace; Backend/worker stays
    /// in this real fixture and never becomes a frontend execution substitute.
    fn retained_sessions(&self) -> SessionsHandle {
        SessionsHandle::from_backend(self.backend.handle(), self.key.workspace.clone(), None)
            .unwrap()
    }

    fn queue_record(&mut self, raw: Value) {
        self.trace.lock().unwrap().events.push(RuntimeEvent {
            observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
            session_id: self.key.session.clone(),
            generation: 1,
            kind: RuntimeEventKind::Record(crate::pi::protocol::decode_record(raw)),
        });
        for _ in 0..8 {
            self.worker.pump();
            std::thread::yield_now();
        }
    }

    fn queue_reply(&mut self, index: usize, success: bool, data: Value) {
        let command = self.trace.lock().unwrap().commands[index]["type"].clone();
        self.queue_record(json!({"type":"response","id":format!("fixture-{}", index + 1),"command":command,"success":success,"data":data,"error":if success { "" } else { "refused" }}));
    }

    fn queue_send(&mut self, text: &str, mode: PromptMode) {
        let handle = self
            .backend
            .command(Command::PromptWithImages {
                session: self.key.clone(),
                text: text.into(),
                mode,
                images: vec![crate::domain::session::PromptImage {
                    mime_type: "image/png".into(),
                    data: "YWJj".into(),
                    display_name: None,
                }],
            })
            .unwrap();
        assert!(matches!(
            self.complete(&handle),
            CommandResult::Delivered(_)
        ));
    }

    fn queue_seed(&mut self) {
        self.queue_seed_in(PromptMode::FollowUp);
    }

    fn queue_seed_in(&mut self, mode: PromptMode) {
        self.queue_send("start", PromptMode::Prompt);
        let deadline = Instant::now() + BOUND;
        let mut replied = 0;
        loop {
            self.worker.pump();
            let commands = self.trace.lock().unwrap().commands.clone();
            for (index, command) in commands.iter().enumerate().skip(replied) {
                let data = match command["type"].as_str().unwrap() {
                    "get_state" => {
                        json!({"model":{"provider":"p","id":"a","name":"A","reasoning":false},"thinkingLevel":"off","isStreaming":true,"sessionId":self.key.session.0})
                    }
                    "get_available_thinking_levels" => json!({"levels":["off"]}),
                    "get_entries" => json!({"entries":[],"leafId":null}),
                    _ => Value::Null,
                };
                self.queue_reply(index, true, data);
            }
            replied = commands.len();
            let settings = self.snapshot().settings;
            assert!(
                settings.failure.is_none(),
                "attached settings failed: {:?}",
                settings.failure
            );
            if replied > 0 && !settings.pending {
                assert!(
                    settings.confirmed_lease.is_some(),
                    "attached settings lack runtime confirmation"
                );
                let confirmed = settings.confirmed.as_ref().expect("confirmed selection");
                let model = ModelChoice {
                    provider: "p".into(),
                    id: "a".into(),
                };
                assert_eq!(confirmed.model.as_ref(), Some(&model));
                assert_eq!(confirmed.thinking, Some(ThinkingChoice("off".into())));
                assert_eq!(settings.levels_model.as_ref(), Some(&model));
                assert_eq!(settings.levels, vec![ThinkingChoice("off".into())]);
                break;
            }
            assert!(
                Instant::now() < deadline,
                "attached settings settle: {commands:?}"
            );
            std::thread::yield_now();
        }
        self.queue_record(json!({"type":"agent_start"}));
        for _ in 0..2 {
            self.queue_send(" \nsame\n\t", mode);
            let index = self.trace.lock().unwrap().commands.len() - 1;
            self.queue_reply(index, true, json!({"disposition":"queued"}));
        }
        self.queue_record(if mode == PromptMode::Steer {
            json!({"type":"queue_update","steering":["same","same"],"followUp":[]})
        } else {
            json!({"type":"queue_update","steering":[],"followUp":["same","same"]})
        });
        let snapshot = self.snapshot();
        assert_eq!(snapshot.queue.len(), 2);
        assert!(snapshot.queue.iter().all(|card| card.mutable));
        assert_ne!(snapshot.queue[0].item, snapshot.queue[1].item);
    }
}

#[gpui_kit::test]
fn ordinary_stop_after_settled_root_appends_independent_payloads_once(cx: &mut TestAppContext) {
    use crate::domain::session::DraftMode;
    for mode in [PromptMode::Steer, PromptMode::FollowUp] {
        for newer in [" \nsame\n\t", " \n\t"] {
            let mut fixture = Fixture::new_queue();
            fixture.open();
            let initial = fixture.snapshot().summary;
            cx.update(gpui_kit::init);
            let controller = fixture.retained_sessions();
            let owner = controller.clone();
            let captured = Rc::new(RefCell::new(None));
            let capture = captured.clone();
            let (_, visual) = cx.add_window_view(|window, cx| {
                owner.open_retained_initialized(initial.clone(), None, window, cx);
                let panel = owner.panel(&initial.id).unwrap();
                let resource = panel.read(cx).resource.clone();
                owner.bind_panel_actions(&panel, cx);
                *capture.borrow_mut() = Some((panel.clone(), resource.clone()));
                let host = cx.new(|_| Harness {
                    resource,
                    panel: Some(panel),
                    right_pane: false,
                });
                gpui_kit::component::Root::new(host, window, cx)
            });
            let (panel, resource) = captured.borrow_mut().take().unwrap();
            fixture.queue_seed_in(mode);
            for _ in 0..16 {
                fixture.worker.pump();
                controller.drain(visual);
            }
            activate(&panel, true, visual);
            for _ in 0..4 {
                paint(&panel, visual);
            }
            resource.update(visual, |r, cx| {
                r.set_composer_mode(if mode == PromptMode::Steer {
                    crate::resource::ComposerMode::Steer
                } else {
                    crate::resource::ComposerMode::FollowUp
                });
                cx.notify();
            });
            paint(&panel, visual);
            visual.update(|window, cx| window.click("session-composer-input", cx));
            visual.update(|window, cx| window.input(newer, cx));
            paint(&panel, visual);
            let editor = panel.read_with(visual, |p, _| p.composer_state.composer.entity_id());
            let image = crate::domain::session::PromptImage {
                mime_type: "image/png".into(),
                data: "YWJj".into(),
                display_name: None,
            };
            resource.update(visual, |r, _| {
                r.set_draft(DraftMode::Prompt, "existing prompt \n".into());
                r.set_draft_images(DraftMode::Prompt, vec![image.clone()]);
                r.set_draft_images(
                    if mode == PromptMode::Steer {
                        DraftMode::Steer
                    } else {
                        DraftMode::FollowUp
                    },
                    vec![image.clone()],
                );
            });
            let before = fixture.trace.lock().unwrap().commands.len();
            visual.update(|window, cx| window.click("session-stop", cx));
            let deadline = Instant::now() + BOUND;
            while fixture.trace.lock().unwrap().commands.len() == before {
                fixture.worker.pump();
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            fixture.queue_reply(
                before,
                true,
                if mode == PromptMode::Steer {
                    json!({"steering":["same","same"],"followUp":[]})
                } else {
                    json!({"steering":[],"followUp":["same","same"]})
                },
            );
            while fixture.trace.lock().unwrap().commands.len() <= before + 1 {
                fixture.worker.pump();
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            assert_eq!(
                fixture.trace.lock().unwrap().commands[before + 1]["type"],
                "abort"
            );
            fixture.queue_record(json!({"type":"agent_settled"}));
            while resource.read_with(visual, |r, _| r.uses_queue_drafts()) {
                fixture.worker.pump();
                controller.drain(visual);
                paint(&panel, visual);
                assert!(
                    Instant::now() < deadline,
                    "actual settlement must bind Prompt before abort completes"
                );
                std::thread::yield_now();
            }
            for _ in 0..4 {
                paint(&panel, visual);
            }
            assert!(!resource.read_with(visual, |r, _| r.uses_queue_drafts()));
            let baseline = panel.read_with(visual, |p, cx| {
                p.composer_state.composer.read(cx).value().to_string()
            });
            assert!(baseline.contains(newer));
            assert!(baseline.contains("existing prompt \n"));
            assert_eq!(
                resource.read_with(visual, |r, _| r.drafts().prompt_images.len()),
                2
            );
            fixture.queue_reply(before + 1, true, Value::Null);
            for _ in 0..16 {
                fixture.worker.pump();
                controller.drain(visual);
                paint(&panel, visual);
            }
            let expected = format!("{baseline}\n\n \nsame\n\t\n\n \nsame\n\t");
            assert_eq!(
                panel.read_with(visual, |p, cx| p
                    .composer_state
                    .composer
                    .read(cx)
                    .value()
                    .to_string()),
                expected
            );
            assert_eq!(
                resource.read_with(visual, |r, _| r.drafts().prompt_images.clone()),
                vec![image.clone(); 4]
            );
            assert_eq!(
                panel.read_with(visual, |p, _| p.composer_state.composer.entity_id()),
                editor
            );
            visual.update(|window, cx| {
                assert!(panel.read(cx).composer_focus_handle(cx).is_focused(window))
            });
            fixture.queue_reply(before + 1, true, Value::Null);
            for _ in 0..8 {
                fixture.worker.pump();
                controller.drain(visual);
                paint(&panel, visual);
            }
            assert_eq!(
                resource.read_with(visual, |r, _| r.drafts().prompt.clone()),
                expected
            );
            assert_eq!(fixture.trace.lock().unwrap().commands.len(), before + 2);
            visual.update(|window, cx| window.click("session-composer-send", cx));
            while fixture.trace.lock().unwrap().commands.len() <= before + 2 {
                fixture.worker.pump();
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            let sent = fixture.trace.lock().unwrap().commands[before + 2].clone();
            assert_eq!(sent["message"], expected.trim());
            assert_eq!(sent["images"].as_array().unwrap().len(), 4);
            assert_eq!(fixture.trace.lock().unwrap().commands.len(), before + 3);
        }
    }
}

#[gpui_kit::test]
fn from_backend_stock_root_queue_actions_preserve_exact_drafts(cx: &mut TestAppContext) {
    use crate::domain::session::DraftMode;
    for action in [
        "edit",
        "delete",
        "priority",
        "stop",
        "reject-clear",
        "reject-replay",
    ] {
        let mut fixture = Fixture::new_queue();
        fixture.open();
        let initial = fixture.snapshot().summary;
        cx.update(gpui_kit::init);
        let controller = fixture.retained_sessions();
        let owner = controller.clone();
        let captured = Rc::new(RefCell::new(None));
        let capture = captured.clone();
        let (_, visual) = cx.add_window_view(|window, cx| {
            owner.open_retained_initialized(initial.clone(), None, window, cx);
            let panel = owner.panel(&initial.id).unwrap();
            let resource = panel.read(cx).resource.clone();
            owner.bind_panel_actions(&panel, cx);
            *capture.borrow_mut() = Some((panel.clone(), resource.clone()));
            let host = cx.new(|_| Harness {
                resource,
                panel: Some(panel),
                right_pane: false,
            });
            gpui_kit::component::Root::new(host, window, cx)
        });
        let (panel, resource) = captured.borrow_mut().take().unwrap();
        for _ in 0..16 {
            fixture.worker.pump();
            controller.drain(visual);
        }
        fixture.queue_seed();
        for _ in 0..16 {
            fixture.worker.pump();
            controller.drain(visual);
        }
        activate(&panel, true, visual);
        for _ in 0..4 {
            paint(&panel, visual);
        }
        resource.update(visual, |r, cx| {
            r.set_composer_mode(crate::resource::ComposerMode::FollowUp);
            cx.notify();
        });
        paint(&panel, visual);
        visual.update(|window, cx| window.click("session-composer-input", cx));
        visual.update(|window, cx| window.input("earlier editor", cx));
        paint(&panel, visual);
        let stale = panel.read_with(visual, |panel, _| panel.queue_cards[1].target.clone());
        let before = fixture.trace.lock().unwrap().commands.len();
        if action == "edit" {
            let mut stale_generation = stale.clone();
            let item = stale_generation.item.as_ref().unwrap();
            let mut lease = item.lease().clone();
            lease.generation += 1;
            stale_generation.item = Some(minipi_api::identity::QueueItemId::new(
                lease,
                item.sequence(),
            ));
            controller
                .queue_action(
                    &fixture.key.session,
                    stale_generation,
                    crate::controller::QueueAction::Delete,
                    visual,
                )
                .unwrap();
            for _ in 0..16 {
                fixture.worker.pump();
                controller.drain(visual);
            }
            assert_eq!(
                fixture.trace.lock().unwrap().commands.len(),
                before,
                "Backend stale-lease refusal sends nothing"
            );
        }
        let control = match action {
            "edit" | "stop" | "reject-clear" | "reject-replay" => "session-queued-edit",
            "delete" => "session-queued-delete",
            _ => "session-queued-priority",
        };
        visual.update(|window, cx| window.click((control, 1usize), cx));
        let deadline = Instant::now() + BOUND;
        while fixture.trace.lock().unwrap().commands.len() == before {
            fixture.worker.pump();
            assert!(
                Instant::now() < deadline,
                "painted action must reach Backend transport"
            );
            std::thread::yield_now();
        }
        assert_eq!(
            fixture.trace.lock().unwrap().commands[before]["type"],
            "clear_queue"
        );
        visual.update(|window, cx| window.click("session-composer-input", cx));
        visual.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        });
        visual.update(|window, cx| window.input("newer exact \n\t", cx));
        fixture.queue_record(json!({"type":"response","id":format!("fixture-{}", before + 1),"command":"prompt","success":true}));
        assert_eq!(
            fixture.trace.lock().unwrap().commands.len(),
            before + 1,
            "wrong-command clear receipt cannot replay"
        );
        if action == "reject-clear" {
            fixture.queue_reply(before, false, Value::Null);
            for _ in 0..16 {
                fixture.worker.pump();
                controller.drain(visual);
            }
            assert_eq!(
                resource.read_with(visual, |r, _| r.drafts().follow_up.clone()),
                "newer exact \n\t"
            );
            assert_eq!(
                fixture.snapshot().queue.len(),
                2,
                "rejected clear retains queued owners"
            );
            fixture.queue_reply(
                before,
                true,
                json!({"steering":[],"followUp":["same","same"]}),
            );
            for _ in 0..8 {
                fixture.worker.pump();
                controller.drain(visual);
            }
            assert_eq!(
                fixture.trace.lock().unwrap().commands.len(),
                before + 1,
                "late clear cannot revive terminal rejection"
            );
            continue;
        }
        if action == "stop" {
            paint(&panel, visual);
            visual.update(|window, cx| window.click("session-stop", cx));
            visual.run_until_parked();
            for _ in 0..16 {
                fixture.worker.pump();
                controller.drain(visual);
            }
            let commands = fixture.trace.lock().unwrap().commands.clone();
            assert_eq!(
                commands.len(),
                before + 1,
                "Stop takes over the original pending clear: {commands:?}"
            );
        }
        fixture.queue_reply(
            before,
            true,
            json!({"steering":[],"followUp":["same","same"]}),
        );
        let replays = if action == "priority" { 2 } else { 1 };
        for index in 0..replays {
            let deadline = Instant::now() + BOUND;
            while fixture.trace.lock().unwrap().commands.len() <= before + index + 1 {
                fixture.worker.pump();
                assert!(Instant::now() < deadline, "serial replay send");
                std::thread::yield_now();
            }
            if action == "stop" {
                assert_eq!(
                    fixture.trace.lock().unwrap().commands[before + index + 1]["type"],
                    "abort"
                );
            }
            if action == "priority" {
                assert_eq!(
                    fixture.trace.lock().unwrap().commands[before + index + 1]["streamingBehavior"],
                    if index == 0 { "steer" } else { "followUp" }
                );
            }
            fixture.queue_reply(
                before + index + 1,
                action != "reject-replay",
                json!({"disposition":"queued"}),
            );
        }
        for _ in 0..32 {
            fixture.worker.pump();
            controller.drain(visual);
        }
        paint(&panel, visual);
        assert_eq!(
            resource.read_with(visual, |r, _| r
                .drafts()
                .draft(DraftMode::FollowUp)
                .to_owned()),
            if action == "edit" {
                "newer exact \n\t\n\n \nsame\n\t"
            } else if action == "stop" || action == "reject-replay" {
                "newer exact \n\t\n\n \nsame\n\t\n\n \nsame\n\t"
            } else {
                "newer exact \n\t"
            }
        );
        assert_eq!(
            resource.read_with(visual, |r, _| r
                .drafts()
                .draft_images(DraftMode::FollowUp)
                .len()),
            if action == "stop" || action == "reject-replay" {
                2
            } else {
                usize::from(action == "edit")
            }
        );
        let sends = fixture.trace.lock().unwrap().commands.len();
        let restored = resource.read_with(visual, |r, _| {
            (
                r.drafts().follow_up.clone(),
                r.drafts().follow_up_images.clone(),
            )
        });
        fixture.queue_reply(
            before,
            true,
            json!({"steering":[],"followUp":["same","same"]}),
        );
        fixture.queue_reply(before + 1, true, json!({"disposition":"queued"}));
        for _ in 0..8 {
            fixture.worker.pump();
            controller.drain(visual);
        }
        assert_eq!(
            resource.read_with(visual, |r, _| (
                r.drafts().follow_up.clone(),
                r.drafts().follow_up_images.clone()
            )),
            restored,
            "duplicate/late receipts cannot restore twice"
        );
        assert!(
            controller
                .queue_action(
                    &fixture.key.session,
                    stale,
                    crate::controller::QueueAction::Delete,
                    visual
                )
                .is_ok()
        );
        for _ in 0..8 {
            fixture.worker.pump();
            controller.drain(visual);
        }
        assert_eq!(
            fixture.trace.lock().unwrap().commands.len(),
            sends,
            "consumed identity cannot send another clear"
        );
        assert_eq!(
            fixture
                .trace
                .lock()
                .unwrap()
                .commands
                .iter()
                .filter(|c| c["type"] == "abort")
                .count(),
            usize::from(action == "stop")
        );
        if action == "edit" {
            visual.update(|window, cx| window.click("session-composer-send", cx));
            let deadline = Instant::now() + BOUND;
            while fixture.trace.lock().unwrap().commands.len() == sends {
                fixture.worker.pump();
                assert!(Instant::now() < deadline, "edited draft resubmission");
                std::thread::yield_now();
            }
            let command = fixture.trace.lock().unwrap().commands[sends].clone();
            assert_eq!(command["type"], "prompt");
            assert_eq!(command["message"], "newer exact \n\t\n\n \nsame");
            assert_eq!(command["images"].as_array().unwrap().len(), 1);
            fixture.queue_reply(sends, true, json!({"disposition":"queued"}));
            for _ in 0..16 {
                fixture.worker.pump();
                controller.drain(visual);
            }
            assert!(resource.read_with(visual, |r, _| r.drafts().follow_up.is_empty()));
        }
    }
}
