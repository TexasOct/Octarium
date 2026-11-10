use super::*;

#[gpui_kit::test]
fn returning_to_cards_preserves_exact_task_but_dismisses_a_hidden_host_detail(
    cx: &mut TestAppContext,
) {
    let (surface, mut source, requests, cx) = setup(cx);
    toggle_tree(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one/6:step:0", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    emit(&mut source, reply(&request, "exact folded task\n"), cx);
    toggle_tree(cx);
    assert_eq!(
        surface.read_with(cx, |surface, _| surface
            .selected
            .as_ref()
            .unwrap()
            .key
            .clone()),
        "/3:one"
    );
    assert_eq!(
        requests.borrow().len(),
        1,
        "switching presentation must not inspect a different target"
    );
    cx.update(|window, cx| {
        window.click("sa-copy", cx);
        assert_eq!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some("exact folded task\n")
        );
    });
    toggle_tree(cx);
    cx.update(|window, cx| window.click("sa-node-/2:ci", cx));
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| {
        surface.selected.as_ref().unwrap().host.is_some()
    }));
    toggle_tree(cx);
    assert!(surface.read_with(cx, |surface, _| surface.selected.is_none()));
    assert_eq!(requests.borrow().len(), 1);
    cx.update(|window, _| assert!(window.try_find("sa-inspector").is_none()));
}

#[gpui_kit::test]
fn complete_tree_toggle_preserves_leaf_count_and_returns_to_task_view(cx: &mut TestAppContext) {
    let (surface, _, _, cx) = setup(cx);
    let count = surface.read_with(cx, |surface, _| {
        super::super::model::task_count(&super::super::model::inventory_rows(
            surface.snapshot.as_ref(),
            surface.observed.as_ref(),
            &Default::default(),
        ))
    });
    assert_eq!(count, 2);
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.rows(&Default::default()).len()),
        4
    );
    let original_count = cx.update(|window, _| window.find("sa-task-heading").bounds());
    toggle_tree(cx);
    assert!(surface.read_with(cx, |surface, _| surface.full_tree));
    assert_eq!(
        surface.read_with(cx, |surface, _| surface.rows(&Default::default()).len()),
        5
    );
    let folded_step = "sa-node-/3:one/6:step:0";
    cx.update(|window, _| assert!(window.find(folded_step).visible()));
    toggle_tree(cx);
    assert!(!surface.read_with(cx, |surface, _| surface.full_tree));
    cx.update(|window, _| {
        assert!(window.try_find(folded_step).is_none());
        assert_eq!(window.find("sa-task-heading").bounds(), original_count);
    });
    assert_eq!(
        surface.read_with(cx, |surface, _| {
            super::super::model::task_count(&super::super::model::inventory_rows(
                surface.snapshot.as_ref(),
                surface.observed.as_ref(),
                &Default::default(),
            ))
        }),
        count
    );
}

#[gpui_kit::test]
fn inspector_refresh_keeps_fixed_facts_geometry(cx: &mut TestAppContext) {
    let (surface, mut source, requests, cx) = setup(cx);
    surface.update(cx, |surface, cx| {
        surface.set_origin_title("UI 重构".into(), cx)
    });
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    for task in [None, Some("A retained task")] {
        let request = requests.borrow().last().unwrap().clone();
        let mut inspection = reply(&request, "");
        inspection.reply.task = task.map(str::to_owned);
        emit(&mut source, inspection, cx);
        let before = cx.update(|window, _| {
            window
                .find("sa-detail-subagents-detail-source")
                .bounds()
                .top()
                - window.find("sa-detail-title").bounds().top()
        });
        cx.update(|window, cx| window.click("sa-refresh", cx));
        draw(cx);
        assert!(surface.read_with(cx, |surface, _| surface.loading));
        cx.update(|window, _| {
            assert!(
                window.try_find("sa-detail-loading").is_none(),
                "retained detail must not re-enter initial loading"
            );
            assert!(window.try_find("sa-detail-source").is_none());
            assert!(window.try_find("sa-detail-empty").is_none());
            assert!(window.find("sa-detail-subagents-detail-model").visible());
            assert_eq!(
                window
                    .find("sa-detail-subagents-detail-source")
                    .bounds()
                    .top()
                    - window.find("sa-detail-title").bounds().top(),
                before,
                "refresh must not insert loading text or replace a settled empty state"
            );
        });
    }
}

#[gpui_kit::test]
fn inspector_running_step_requests_animation_frames_and_honors_reduced_motion(
    cx: &mut TestAppContext,
) {
    let (surface, mut source, requests, cx) = setup(cx);
    source.update(cx, |resource| {
        let roots = &mut resource.conversation_mut().subagents.as_mut().unwrap().runs;
        for root in roots.iter_mut() {
            root.state = octarium_domain::session::subagents::SubagentState::Complete;
            for child in &mut root.children {
                child.state = root.state;
            }
        }
        roots[0].children[0].state = octarium_domain::session::subagents::SubagentState::Running;
    });
    draw(cx);
    toggle_tree(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow().last().unwrap().clone();
    emit(&mut source, reply(&request, "Task"), cx);
    // Hide the running tree row so only the inspector can request animation.
    cx.update(|window, cx| window.click("sa-disclosure-/3:one", cx));
    draw(cx);
    assert!(
        !surface.read_with(cx, |surface, _| surface.loading),
        "not the refresh button's spinner"
    );
    cx.update(|window, cx| {
        assert!(window.find("sa-detail-step-/3:one/6:step:0").visible());
        assert!(window.try_find("sa-node-/3:one/6:step:0").is_none());
        window.simulate_next_frame(cx);
        window.render_frame(cx);
        assert!(
            window.simulate_next_frame(cx) > 0,
            "the running step must continuously animate"
        );
        cx.set_reduce_motion(true);
        window.render_frame(cx);
        // Drain a frame requested before the preference changed.
        window.simulate_next_frame(cx);
        window.render_frame(cx);
        assert_eq!(window.simulate_next_frame(cx), 0);
    });
}

#[gpui_kit::test]
fn inspector_disconnected_and_last_known_running_steps_do_not_animate(cx: &mut TestAppContext) {
    let (surface, mut source, _, cx) = setup(cx);
    surface.update(cx, |surface, _| {
        surface.sink = Rc::new(|_, _, _, _| Err(octarium_ui_sessions::CommandFeedback::NotOpen));
    });
    let mut snapshot = super::support::snapshot("epoch", 1);
    snapshot.roots.truncate(1);
    // Keep a structural root so the inspector also shows a descendant step.
    snapshot.roots[0].state = octarium_domain::session::subagents::SubagentState::Complete;
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Snapshot(None)));
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                octarium_domain::session::subagents::observation::ObservationEvent::Snapshot(Some(
                    Box::new(snapshot),
                )),
            )));
    });
    draw(cx);
    toggle_tree(cx);
    let row = surface.read_with(cx, |surface, _| {
        surface.rows(&Default::default())[0].clone()
    });
    cx.update(|window, cx| {
        window.click(format!("sa-node-{}", row.key), cx);
        window.click(format!("sa-disclosure-{}", row.key), cx);
    });
    draw(cx);
    for (connected, freshness) in [
        (
            true,
            octarium_domain::session::subagents::observation::ObservationFreshness::LastKnown,
        ),
        (
            false,
            octarium_domain::session::subagents::observation::ObservationFreshness::Live,
        ),
    ] {
        source.update(cx, |resource| {
            let observed = &mut resource.conversation_mut().subagent_observation;
            observed.connected = connected;
            observed.snapshot.as_mut().unwrap().roots[0].children[0].freshness = Some(freshness);
        });
        draw(cx);
        cx.update(|window, cx| {
            assert!(window.find("sa-detail-steps").visible());
            window.simulate_next_frame(cx);
            window.render_frame(cx);
            assert_eq!(
                window.simulate_next_frame(cx),
                0,
                "last-known execution is not live motion"
            );
        });
    }
}

#[gpui_kit::test]
fn preview_task_cards_show_real_duration_origin_and_child_model_without_fake_role(
    cx: &mut TestAppContext,
) {
    let (surface, mut source, requests, cx) = setup(cx);
    surface.update(cx, |surface, cx| {
        surface.set_origin_title("UI 重构".into(), cx)
    });
    source.update(cx, |resource| {
        let root = &mut resource.conversation_mut().subagents.as_mut().unwrap().runs[0];
        root.state = octarium_domain::session::subagents::SubagentState::Complete;
        root.children[0].state = root.state;
        root.started_at = Some(1000.);
        root.ended_at = Some(92000.);
    });
    draw(cx);
    cx.update(|window, cx| {
        assert!(
            window.try_find("sa-node-/3:two").is_none(),
            "the workflow container is not a task card"
        );
        assert_eq!(window.find("sa-task-count").label(), Some("2"));
        assert_eq!(window.find("sa-node-elapsed-/3:one").label(), Some("1:31"));
        window.click("sa-node-/3:one", cx);
    });
    draw(cx);
    let request = requests.borrow()[0].clone();
    let mut inspection = reply(&request, "真实任务说明，保留原文。\n");
    inspection.history = Some(crate::pi::history::entry::decode_history_batch(
        json!({"leafId":"answer","entries":[
            {"type":"message","id":"task","parentId":null,"message":{"role":"user","content":"real task"}},
            {"type":"thinking_level_change","id":"thinking","parentId":"task","thinkingLevel":"xhigh"},
            {"type":"message","id":"answer","parentId":"thinking","message":{"role":"assistant","provider":"child-provider","model":"child-model","content":"answer","usage":{"input":1200,"cacheRead":300,"cacheWrite":100,"output":20,"totalTokens":1620}}}
        ]}),
    ));
    let mut next = inspection.clone();
    emit(&mut source, inspection, cx);
    cx.update(|window, cx| {
        assert_eq!(
            window.find("sa-detail-subagents-detail-source").label(),
            Some("UI 重构")
        );
        assert_eq!(
            window.find("sa-detail-subagents-detail-model").label(),
            Some("child-model")
        );
        assert_eq!(
            window.find("sa-detail-subagents-detail-provider").label(),
            Some("child-provider")
        );
        assert_eq!(
            window.find("sa-detail-subagents-detail-thinking").label(),
            Some("xhigh")
        );
        assert_eq!(
            window.find("sa-detail-subagents-detail-context").label(),
            Some("1600 tokens")
        );
        assert!(
            window.try_find("sa-detail-subagents-detail-role").is_none(),
            "an absent role is not a preview example"
        );
        window.click("sa-copy", cx);
        assert_eq!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some("真实任务说明，保留原文。\n")
        );
        window.click("sa-refresh", cx);
    });
    draw(cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("sa-detail-subagents-detail-context").label(),
            Some("1600 tokens")
        );
    });
    next.reply.request_id = requests.borrow().last().unwrap().request_id.clone();
    next.history
        .as_mut()
        .unwrap()
        .entries
        .last_mut()
        .unwrap()
        .meta
        .raw["message"]["usage"]["input"] = json!(2400);
    // A new producer capture is normalized by Pi before UI adoption.
    let history = next.history.as_ref().unwrap();
    next.history = Some(crate::pi::history::entry::decode_history_batch(json!({
        "leafId": history.leaf_id,
        "entries": history.entries.iter().map(|entry| entry.meta.raw.clone()).collect::<Vec<_>>(),
    })));
    emit(&mut source, next, cx);
    for locale in [
        octarium_domain::settings::locale::SupportedLocale::EnUs,
        octarium_domain::settings::locale::SupportedLocale::ZhCn,
    ] {
        surface.update(cx, |surface, cx| surface.set_locale(locale, cx));
        draw(cx);
        cx.update(|window, _| {
            assert_eq!(
                window.find("sa-detail-subagents-detail-context").label(),
                Some("2800 tokens")
            )
        });
    }
    for rem in [16., 20.] {
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(180.), gpui_kit::px(900.)));
        cx.update(|window, cx| {
            gpui_kit::component::Theme::update(cx, |theme| theme.font_size = gpui_kit::px(rem));
            window.set_rem_size(gpui_kit::px(rem));
        });
        draw(cx);
        cx.update(|window, _| {
            let region = window.find("sa-detail-scroll").bounds();
            for field in ["model", "provider", "thinking", "context"] {
                let row = window
                    .find(format!("sa-detail-subagents-detail-{field}"))
                    .bounds();
                let value = window
                    .find(format!("sa-detail-value-subagents-detail-{field}"))
                    .bounds();
                assert!(
                    row.left() >= region.left() && row.right() <= region.right(),
                    "{field}"
                );
                assert!(
                    value.left() >= row.left() && value.right() <= row.right(),
                    "{field}"
                );
                assert!(
                    value.size.width > gpui_kit::px(0.),
                    "{field} value must retain a reading slot"
                );
            }
        });
    }
    cx.update(|window, cx| window.click("sa-node-/3:two/6:step:0", cx));
    draw(cx);
    cx.update(|window, _| {
        for id in ["model", "provider", "thinking", "context"] {
            assert_eq!(
                window
                    .find(format!("sa-detail-value-subagents-detail-{id}"))
                    .label(),
                Some("不可用"),
                "another child's facts must not leak"
            );
        }
    });
}

#[gpui_kit::test]
fn selected_task_shows_fixed_facts_instead_of_the_prompt(cx: &mut TestAppContext) {
    let (surface, mut source, requests, cx) = setup(cx);
    cx.update(|window, cx| window.click("sa-node-/3:one", cx));
    draw(cx);
    let request = requests.borrow()[0].clone();
    emit(
        &mut source,
        reply(&request, &"very long delegated prompt ".repeat(100)),
        cx,
    );
    cx.update(|window, _| {
        assert!(
            window.try_find("sa-detail-source").is_none(),
            "selected task must not display its prompt"
        );
        assert!(
            window.try_find("sa-task-disclosure").is_none(),
            "prompt expansion is no longer an inspector action"
        );
        for field in ["model", "provider", "thinking", "context"] {
            assert!(
                window
                    .find(format!("sa-detail-subagents-detail-{field}"))
                    .visible(),
                "fixed fact {field} is always present"
            );
            assert_eq!(
                window
                    .find(format!("sa-detail-value-subagents-detail-{field}"))
                    .label(),
                Some("Unavailable")
            );
        }
    });
    assert!(
        surface.read_with(cx, |surface, _| surface
            .source(super::super::DetailTab::Task)
            .is_some()),
        "raw evidence remains available for explicit Copy"
    );
}
