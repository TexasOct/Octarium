use super::{
    Probe, SessionId, TestAppContext, VisualTestContext, WorkerCell, attach, generation, open,
    probe, probe_with_reader, resource_entity, response_event, run_jobs, run_next_job, summary,
};
use crate::domain::{DiagnosticOrigin, TimelineItem};
use crate::pi::offline::{OfflineReader, OfflineSettings};
use crate::pi::protocol::{ModelIdentity, ThinkingLevel, decode_model};
use minipi_api::commands::{ModelChoice, SettingsIntent, ThinkingChoice};
use serde_json::json;
use std::sync::{Arc, Mutex};

/// Deterministic catalog reader for the whole fixture lifetime.
fn catalog_reader(settings: OfflineSettings) -> OfflineReader {
    Arc::new(move |_| Ok(settings.clone()))
}

/// Applies one bounded Backend step and adopts its observations without
/// draining the queued worker jobs, so a test keeps exact job chronology.
fn deliver(p: &Probe, cx: &mut VisualTestContext) {
    p.owner.worker.borrow_mut().pump();
    p.controller.borrow_mut().adopt(cx);
}

/// Requests a close and drives the Backend-owned release to completion.
fn close_tab(p: &Probe, cx: &mut VisualTestContext, id: &SessionId) {
    p.controller
        .borrow_mut()
        .request_close(id, super::Instant::now(), cx);
    for _ in 0..8 {
        if !p.controller.borrow().is_open(id) {
            break;
        }
        p.controller.borrow_mut().advance(cx);
    }
    assert!(
        !p.controller.borrow().is_open(id),
        "the dormant tab was released"
    );
}

/// Drives a close without executing the queued worker jobs, so a superseded
/// opening's result is still pending when the replacement opens.
fn close_tab_keeping_jobs(p: &Probe, cx: &mut VisualTestContext, id: &SessionId) {
    let request = p
        .controller
        .borrow_mut()
        .request_close(id, super::Instant::now(), cx);
    if request == Some(super::CloseRequest::AwaitDecision) {
        p.controller
            .borrow_mut()
            .confirm_stop_and_close(id, super::Instant::now(), cx)
            .expect("the held opening close is confirmed");
    }
    for _ in 0..8 {
        if !p.controller.borrow().is_open(id) {
            break;
        }
        p.owner.worker.borrow_mut().pump();
        p.controller.borrow_mut().adopt(cx);
    }
    assert!(
        !p.controller.borrow().is_open(id),
        "the dormant tab was released"
    );
}

/// First read yields `first`, every later read yields `then`.
fn sequenced_reader(first: OfflineSettings, then: OfflineSettings) -> OfflineReader {
    let calls = Arc::new(Mutex::new(0usize));
    Arc::new(move |_| {
        let mut calls = calls.lock().expect("catalog call count");
        *calls += 1;
        Ok(if *calls == 1 {
            first.clone()
        } else {
            then.clone()
        })
    })
}

fn model_choice(identity: &ModelIdentity) -> ModelChoice {
    ModelChoice {
        provider: identity.provider.clone(),
        id: identity.id.clone(),
    }
}

fn level_choice(level: &ThinkingLevel) -> ThinkingChoice {
    ThinkingChoice(level.as_str().to_owned())
}

fn catalog(default: &str) -> OfflineSettings {
    serde_json::from_value(json!({
        "models":[
            {"provider":"p","id":"a","name":"Model A","reasoning":true},
            {"provider":"p","id":"b","name":"Model B","reasoning":true}
        ],
        "capabilities":[
            {"model":{"provider":"p","modelId":"a"},"levels":["off","low","high","max"],"defaultThinking":"high","continuationThinking":"low","isVirtual":false},
            {"model":{"provider":"p","modelId":"b"},"levels":["off","low"],"defaultThinking":"low","continuationThinking":"off","isVirtual":false}
        ],
        "default":{"model":{"provider":"p","modelId":default},"thinking":"low"}
    })).unwrap()
}

/// Current-contract consumer control: hold the original hydration, rather than
/// inventing a second hydration through the read-only resource.
#[gpui_kit::test]
fn held_initial_saved_read_preserves_explicit_choice_exact_rows_and_attached_source(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe_with_reader(cx, catalog_reader(catalog("b")));
    let id = SessionId::new("held-initial");
    let path = p._session_root.path().join("held-initial.jsonl");
    let records = [
        json!({"type":"session","version":3,"id":id.0,"cwd":p._session_root.path()}),
        json!({"type":"model_change","id":"model-b","parentId":null,"provider":"p","modelId":"b"}),
        json!({"type":"message","id":"exact-source","parentId":"model-b","message":{"role":"user","content":"preserve original\n中文 $literal"}}),
    ];
    let bytes = records.iter().map(|r| format!("{r}\n")).collect::<String>();
    std::fs::write(&path, &bytes).unwrap();
    let mut saved = summary(&id.0);
    saved.workspace_root = p._session_root.path().to_path_buf();
    saved.session_file = Some(path.clone());
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    deliver(&p, cx);
    assert_eq!(p.owner.jobs.lock().unwrap().len(), 3);
    let history = p.owner.jobs.lock().unwrap().remove(1).unwrap();
    run_jobs(&p); // poll and catalog only
    deliver(&p, cx);
    let resource = resource_entity(&p, &id);
    let entity = resource.entity_id();
    let token = p.controller.borrow().sessions[&id].open_token;
    let initial_sources = resource.read_with(cx, |r, _| r.snapshot().unwrap().transcript.sources);
    assert!(resource.read_with(cx, |r, _| {
        r.snapshot()
            .unwrap()
            .opening
            .as_ref()
            .unwrap()
            .history_loading
    }));
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Model(model_choice(&catalog("a").models[0].identity())),
        cx,
    );
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Thinking(level_choice(&ThinkingLevel::Max)),
        cx,
    );
    assert!(matches!(
        p.controller
            .borrow_mut()
            .submit_prompt(&id, "continue held history", cx),
        Err(super::CommandFeedback::Deferred)
    ));
    let original = p
        .controller
        .borrow()
        .typed_client
        .as_ref()
        .unwrap()
        .original_prompt_handle(&id);
    let original_id = original.id().clone();
    deliver(&p, cx);
    assert!(matches!(
        original.try_poll().unwrap(),
        minipi_api::RequestPoll::Pending
    ));
    assert_eq!(p.owner.runtime.lock().unwrap().start_calls, 0);
    assert_eq!(resource_entity(&p, &id).entity_id(), entity);
    assert_eq!(p.controller.borrow().sessions[&id].open_token, token);
    assert!(resource.read_with(cx, |r, _| {
        r.snapshot()
            .unwrap()
            .opening
            .as_ref()
            .unwrap()
            .history_loading
    }));
    history();
    deliver(&p, cx);
    assert_eq!(resource_entity(&p, &id).entity_id(), entity);
    assert_eq!(p.controller.borrow().sessions[&id].open_token, token);
    resource.read_with(cx, |r, _| {
        let settings = r.settings().unwrap();
        assert_eq!(
            settings.displayed().unwrap().model.as_ref().unwrap(),
            &model_choice(&catalog("a").models[0].identity())
        );
        assert_eq!(
            settings.displayed().unwrap().thinking,
            Some(level_choice(&ThinkingLevel::Max))
        );
        assert!(settings.confirmed_lease.is_none());
        let c = r.conversation().unwrap();
        assert_eq!(c.last_entry_id.as_deref(), Some("exact-source"));
        assert_eq!(c.history_entries.len(), 2);
        assert_eq!(c.history_entries[0].raw, records[1]);
        assert_eq!(c.history_entries[1].raw, records[2]);
    });
    let sources = resource.read_with(cx, |r, _| r.snapshot().unwrap().transcript.sources);
    assert!(sources > initial_sources);
    attach(&p, cx, &id);
    let live = generation(&p, &id);
    let request = p.owner.runtime.lock().unwrap().request_id_for("get_state");
    p.controller.borrow_mut().route_event(response_event(&id, live, Some(&request), "get_state", true,
        Some(json!({"sessionId":id.0,"model":{"provider":"p","id":"a","name":"Model A","reasoning":true},"thinkingLevel":"max"})), None), cx);
    resource.read_with(cx, |r, _| {
        assert_eq!(
            r.settings()
                .unwrap()
                .confirmed_lease
                .as_ref()
                .unwrap()
                .generation,
            live
        );
        assert_eq!(
            r.settings()
                .unwrap()
                .displayed()
                .unwrap()
                .model
                .as_ref()
                .unwrap(),
            &model_choice(&catalog("a").models[0].identity())
        );
        assert_eq!(
            r.settings().unwrap().displayed().unwrap().thinking,
            Some(level_choice(&ThinkingLevel::Max))
        );
        assert_eq!(r.snapshot().unwrap().transcript.sources, sources);
        assert_eq!(r.conversation().unwrap().history_entries[1].raw, records[2]);
    });
    assert_eq!(resource_entity(&p, &id).entity_id(), entity);
    assert_eq!(p.controller.borrow().sessions[&id].open_token, token);
    assert_eq!(original.id(), &original_id);
    assert_eq!(p.owner.runtime.lock().unwrap().start_calls, 1);
    let minipi_api::RequestPoll::Ready(Ok(minipi_api::CommandResult::Delivered(delivered))) =
        original.try_poll().unwrap()
    else {
        panic!("original held prompt must deliver through attachment")
    };
    assert_eq!(delivered.request, original_id);
    assert_eq!(delivered.lease.generation, live);
    assert_eq!(delivered.lease.session.session, id);
    assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
}

#[gpui_kit::test]
fn held_initial_saved_read_crosses_real_close_reopen_without_old_adoption(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let id = SessionId::new("held-reopen");
    let path = p._session_root.path().join("held-reopen.jsonl");
    let row = json!({"type":"message","id":"old","parentId":null,"message":{"role":"user","content":"old"}});
    let bytes = format!(
        "{}\n{row}\n",
        json!({"type":"session","version":3,"id":id.0,"cwd":p._session_root.path()})
    );
    std::fs::write(&path, &bytes).unwrap();
    let mut saved = summary(&id.0);
    saved.workspace_root = p._session_root.path().to_path_buf();
    saved.session_file = Some(path.clone());
    p.root.update_in(cx, |_, window, cx| {
        p.controller
            .borrow_mut()
            .open_retained(saved.clone(), window, cx)
    });
    deliver(&p, cx);
    let old = resource_entity(&p, &id).entity_id();
    let token = p.controller.borrow().sessions[&id].open_token;
    let history = p.owner.jobs.lock().unwrap().remove(1).unwrap();
    close_tab_keeping_jobs(&p, cx, &id);
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx)
    });
    deliver(&p, cx);
    assert_ne!(resource_entity(&p, &id).entity_id(), old);
    assert!(p.controller.borrow().sessions[&id].open_token > token);
    history();
    deliver(&p, cx);
    assert!(resource_entity(&p, &id).read_with(cx, |r, _| {
        r.conversation().unwrap().history_entries.is_empty()
    }));
    run_jobs(&p);
    deliver(&p, cx);
    resource_entity(&p, &id).read_with(cx, |r, _| {
        let c = r.conversation().unwrap();
        assert_eq!(c.last_entry_id.as_deref(), Some("old"));
        assert_eq!(c.timeline.len(), 1);
        assert_eq!(c.history_entries.len(), 1);
        assert_eq!(c.history_entries[0].raw, row);
    });
    assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
    assert_eq!(p.owner.runtime.lock().unwrap().start_calls, 0);
}

/// Held reader evidence: the fixture holds the real disk reader's result across
/// a selection/attachment.
#[gpui_kit::test]
#[ignore = "B5: a second disk hydration is unreachable from the read-only resource (no public history refresh) and attach_started_runtime is gone; the opening identity/result guard is owned by minipi-backend/src/backend/tests/initialization.rs::saved_history_name_wins_while_explicit_dormant_choice_survives_both_read_orders"]
fn held_saved_history_keeps_explicit_choice_and_exact_source(cx: &mut TestAppContext) {
    held_saved_history_guard(cx, false);
}

#[gpui_kit::test]
#[ignore = "B5: a second disk hydration is unreachable from the read-only resource (no public history refresh) and attach_started_runtime is gone; the opening identity/result guard is owned by minipi-backend/src/backend/tests/initialization.rs::saved_history_name_wins_while_explicit_dormant_choice_survives_both_read_orders"]
fn held_saved_history_cannot_overwrite_attached_confirmation(cx: &mut TestAppContext) {
    held_saved_history_guard(cx, true);
}

fn held_saved_history_guard(cx: &mut TestAppContext, attached: bool) {
    let (p, cx) = probe_with_reader(cx, catalog_reader(catalog("b")));
    let path = p._session_root.path().join("held.jsonl");
    let records = [
        json!({"type":"session","version":3,"id":"held","cwd":"/workspace"}),
        json!({"type":"model_change","id":"model-b","parentId":null,"provider":"p","modelId":"b"}),
        json!({"type":"message","id":"exact-source","parentId":"model-b","message":{"role":"user","content":"preserve original\n中文 $literal"}}),
    ];
    let bytes = records
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>();
    std::fs::write(&path, &bytes).unwrap();
    let mut saved = summary("held");
    saved.session_file = Some(path.clone());
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    run_jobs(&p);
    deliver(&p, cx);
    let id = SessionId::new("held");
    let resource = resource_entity(&p, &id);
    let entity = resource.entity_id();
    let open_token = p.controller.borrow().sessions[&id].open_token;
    let source_revision = resource.read_with(cx, |r, _| {
        r.snapshot()
            .expect("adopted opening snapshot")
            .transcript
            .sources
    });
    // Rearming is fixture state; completion still uses the real
    // read_saved_history closure and the Backend's own identity guards.
    p.controller
        .borrow_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .history_loaded = false;
    p.controller.borrow_mut().load_history(&id, cx);
    assert!(run_next_job(&p));
    if attached {
        attach(&p, cx, &id);
        let live = generation(&p, &id);
        let request = p.owner.runtime.lock().unwrap().request_id_for("get_state");
        p.controller.borrow_mut().route_event(response_event(&id, live, Some(&request), "get_state", true,
            Some(json!({"sessionId":"held","model":{"provider":"p","id":"a","name":"Model A","reasoning":true},"thinkingLevel":"max"})), None), cx);
    } else {
        p.controller.borrow_mut().settings_intent(
            &id,
            SettingsIntent::Model(model_choice(&catalog("a").models[0].identity())),
            cx,
        );
        p.controller.borrow_mut().settings_intent(
            &id,
            SettingsIntent::Thinking(level_choice(&ThinkingLevel::Max)),
            cx,
        );
    }
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(resource_entity(&p, &id).entity_id(), entity);
    assert_eq!(p.controller.borrow().sessions[&id].open_token, open_token);
    resource.read_with(cx, |r, _| {
        let settings = r.settings().expect("adopted settings snapshot");
        assert_eq!(
            settings.displayed().unwrap().model.as_ref().unwrap(),
            &model_choice(&catalog("a").models[0].identity())
        );
        assert_eq!(
            settings.displayed().unwrap().thinking,
            Some(level_choice(&ThinkingLevel::Max))
        );
        assert_eq!(settings.confirmed_lease.is_some(), attached);
        let conversation = r.conversation().expect("adopted history snapshot");
        assert_eq!(conversation.last_entry_id.as_deref(), Some("exact-source"));
        assert_eq!(conversation.history_entries.len(), 2);
        assert_eq!(conversation.history_entries[0].raw, records[1]);
        assert_eq!(conversation.history_entries[1].raw, records[2]);
        let sources = r.snapshot().unwrap().transcript.sources;
        if attached {
            assert_eq!(sources, source_revision);
        } else {
            assert!(sources > source_revision);
        }
    });
    assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
}

#[gpui_kit::test]
fn saved_reopen_titles_match_shared_sdk_fixtures_without_writing_files(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let fixtures: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/minipi-pi/tests/fixtures/pi-session-titles.json"
    )))
    .unwrap();
    for fixture in fixtures.as_array().unwrap() {
        let key = fixture["id"].as_str().unwrap();
        let file = p._session_root.path().join(format!("{key}.jsonl"));
        let mut records = vec![json!({"type":"session","version":3,"id":key,"cwd":"/workspace"})];
        let mut parent = serde_json::Value::Null;
        for (index, message) in fixture["messages"].as_array().unwrap().iter().enumerate() {
            let entry = format!("m-{index}");
            records.push(json!({"type":"message","id":entry,"parentId":parent,"message":message}));
            parent = json!(entry);
        }
        for (index, name) in fixture["names"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let entry = format!("n-{index}");
            records.push(json!({"type":"session_info","id":entry,"parentId":parent,"name":name}));
            parent = json!(entry);
        }
        let bytes = records.iter().map(|r| format!("{r}\n")).collect::<String>();
        std::fs::write(&file, &bytes).unwrap();
        for _ in 0..2 {
            let mut saved = summary(key);
            saved.workspace_root = p._session_root.path().to_path_buf();
            saved.name = None;
            saved.session_file = Some(file.clone());
            p.root.update_in(cx, |_, window, cx| {
                p.controller.borrow_mut().open_retained(saved, window, cx);
            });
            let id = SessionId::new(key);
            super::settle_opening(&p, &id, cx);
            assert_eq!(
                resource_entity(&p, &id).read_with(cx, |r, _| r
                    .summary()
                    .display_name_or("(no messages)")
                    .to_owned()),
                fixture["display"].as_str().unwrap_or("(no messages)"),
                "{key}"
            );
            close_tab(&p, cx, &id);
            assert!(!p.controller.borrow().is_open(&id));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), bytes);
        }
    }
    let _controller = p.controller.borrow();
    let runtime = p.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 0);
    assert!(runtime.commands.is_empty());
}

#[gpui_kit::test]
fn saved_generated_and_legacy_unnamed_sessions_open_without_naming_commands(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    for (id, name) in [("generated", Some("New session 12")), ("legacy", None)] {
        let file = p._session_root.path().join(format!("{id}.jsonl"));
        let mut records = vec![json!({"type":"session","version":3,"id":id,"cwd":"/workspace"})];
        if let Some(name) = name {
            records.push(json!({"type":"session_info","id":"title","parentId":null,"name":name}));
        }
        let bytes = records.iter().map(|r| format!("{r}\n")).collect::<String>();
        std::fs::write(&file, &bytes).unwrap();
        let mut saved = summary(id);
        saved.workspace_root = p._session_root.path().to_path_buf();
        saved.name = None;
        saved.session_file = Some(file.clone());
        p.root.update_in(cx, |_, window, cx| {
            p.controller.borrow_mut().open_retained(saved, window, cx);
        });
        let id = SessionId::new(id);
        super::settle_opening(&p, &id, cx);
        assert_eq!(
            resource_entity(&p, &id).read_with(cx, |r, _| r.summary().name.clone()),
            name.map(str::to_owned)
        );
        assert!(
            !p.owner
                .runtime
                .lock()
                .unwrap()
                .command_types()
                .iter()
                .any(|kind| kind == "set_session_name"),
            "a saved title never issues an automatic rename"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), bytes);
    }
    let _controller = p.controller.borrow();
    let runtime = p.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 0);
    assert!(runtime.commands.is_empty());
}

#[gpui_kit::test]
fn dormant_tabs_select_independently_and_first_prompt_captures_parameters_once(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe_with_reader(cx, catalog_reader(catalog("b")));
    open(&p, cx, "a");
    open(&p, cx, "b");
    let a = SessionId::new("a");
    let b = SessionId::new("b");
    super::settle_opening(&p, &a, cx);
    super::settle_opening(&p, &b, cx);
    let identity = decode_model(json!({"provider":"p","id":"a","name":"A","reasoning":true}))
        .unwrap()
        .identity();
    p.controller.borrow_mut().settings_intent(
        &a,
        SettingsIntent::Model(model_choice(&identity)),
        cx,
    );
    p.controller.borrow_mut().settings_intent(
        &a,
        SettingsIntent::Thinking(level_choice(&ThinkingLevel::Max)),
        cx,
    );
    deliver(&p, cx);
    assert_eq!(
        resource_entity(&p, &a).read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .displayed()
            .unwrap()
            .thinking
            .clone()),
        Some(level_choice(&ThinkingLevel::Max))
    );
    assert_eq!(
        resource_entity(&p, &b).read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .displayed()
            .unwrap()
            .model
            .clone()
            .unwrap()
            .id),
        "b"
    );
    assert_eq!(p.owner.runtime.lock().unwrap().start_calls, 0);
    assert!(
        std::fs::read_dir(p._session_root.path())
            .unwrap()
            .all(|entry| entry
                .unwrap()
                .path()
                .extension()
                .is_none_or(|ext| ext != "jsonl")),
        "no session file is written before the first prompt"
    );
    p.controller
        .borrow_mut()
        .settings_intent(&a, SettingsIntent::Refresh, cx);
    let result = p.controller.borrow_mut().submit_prompt(&a, "first", cx);
    assert!(matches!(result, Err(super::CommandFeedback::Deferred)));
    for _ in 0..super::MAX_START_RETRIES + 5 {
        p.controller
            .borrow_mut()
            .tick_startups(std::time::Instant::now(), cx);
    }
    assert!(
        !p.owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .any(|kind| kind == "prompt"),
        "the first prompt stays unsent until the start attaches"
    );
    assert_eq!(p.owner.runtime.lock().unwrap().start_calls, 0);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    p.controller
        .borrow_mut()
        .tick_startups(std::time::Instant::now(), cx);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    let _controller = p.controller.borrow();
    let runtime = p.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert_eq!(runtime.startup_selections.len(), 1);
    assert_eq!(
        runtime.startup_selections[0].1.model.as_ref(),
        Some(&identity)
    );
    assert_eq!(
        runtime.startup_selections[0].1.thinking,
        Some(ThinkingLevel::Max)
    );
    assert_eq!(
        runtime
            .command_types()
            .iter()
            .filter(|kind| kind.as_str() == "prompt")
            .count(),
        1
    );
    assert_eq!(runtime.last_command()["message"], "first");
}

#[gpui_kit::test]
fn saved_history_arrives_before_catalog_and_restored_settings_override_defaults(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe_with_reader(cx, catalog_reader(catalog("b")));
    let id = SessionId::new("saved");
    let file = p._session_root.path().join("saved.jsonl");
    let records = [
        json!({"type":"session","version":3,"id":"saved","cwd":"/workspace"}),
        json!({"type":"model_change","id":"model","parentId":null,"provider":"p","modelId":"a"}),
        json!({"type":"thinking_level_change","id":"thinking","parentId":"model","thinkingLevel":"high"}),
        json!({"type":"message","id":"latest","parentId":"thinking","message":{"role":"assistant","content":[{"type":"text","text":"LATEST"}]}}),
        json!({"type":"session_info","id":"name","parentId":"latest","name":"Saved"}),
    ];
    let bytes = records.iter().map(|v| format!("{v}\n")).collect::<String>();
    std::fs::write(&file, &bytes).unwrap();
    let mut saved = summary("saved");
    saved.workspace_root = p._session_root.path().to_path_buf();
    saved.session_file = Some(file.clone());
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    deliver(&p, cx);
    assert!(run_next_job(&p)); // initial runtime poll; no reader has run
    assert!(run_next_job(&p)); // history only; catalog remains blocked in its queue
    deliver(&p, cx);
    let resource = resource_entity(&p, &id);
    assert_eq!(
        resource
            .read_with(cx, |r, _| r.conversation().unwrap().last_entry_id.clone())
            .as_deref(),
        Some("name")
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .recorded
            .as_ref()
            .unwrap()
            .model
            .as_ref()
            .unwrap()
            .id
            .clone()),
        "a"
    );
    assert!(
        resource.read_with(cx, |r, _| r.settings().unwrap().catalog_loading
            && r.conversation().unwrap().timeline.len() == 3
            && !r.has_runtime())
    );
    run_jobs(&p);
    deliver(&p, cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .displayed()
            .unwrap()
            .model
            .as_ref()
            .unwrap()
            .id
            .clone()),
        "a"
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .displayed()
            .unwrap()
            .thinking
            .clone()),
        Some(level_choice(&ThinkingLevel::High))
    );
    assert_eq!(p.owner.runtime.lock().unwrap().start_calls, 0);
    assert_eq!(std::fs::read_to_string(file).unwrap(), bytes);
    p.controller
        .borrow_mut()
        .submit_prompt(&id, "continue", cx)
        .unwrap_err();
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        p.owner.runtime.lock().unwrap().startup_selections[0]
            .1
            .thinking,
        Some(ThinkingLevel::High)
    );
}

#[gpui_kit::test]
fn catalog_supersession_explicit_choices_and_runtime_confirmation_reject_old_results(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe_with_reader(cx, catalog_reader(catalog("b")));
    open(&p, cx, "s");
    let id = SessionId::new("s");
    // A newer read supersedes the first queued catalog worker.
    deliver(&p, cx);
    p.controller
        .borrow_mut()
        .settings_intent(&id, SettingsIntent::Refresh, cx);
    deliver(&p, cx);
    assert!(run_next_job(&p)); // the initial runtime poll precedes both catalogs
    run_next_job(&p);
    deliver(&p, cx);
    assert!(resource_entity(&p, &id).read_with(cx, |r, _| {
        let settings = r.settings().unwrap();
        settings.catalog_loading && settings.local.is_none()
    }));
    run_next_job(&p);
    deliver(&p, cx);
    assert!(
        resource_entity(&p, &id).read_with(cx, |r, _| r.settings().unwrap().local.is_some()),
        "the superseding catalog read is the one the Backend adopts"
    );
    let identity = catalog("a").models[0].identity();
    p.controller.borrow_mut().settings_intent(
        &id,
        SettingsIntent::Model(model_choice(&identity)),
        cx,
    );
    p.controller
        .borrow_mut()
        .settings_intent(&id, SettingsIntent::Refresh, cx);
    deliver(&p, cx);
    run_jobs(&p);
    deliver(&p, cx);
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .displayed()
            .unwrap()
            .model
            .clone()
            .unwrap()
            .id),
        "a"
    );
    super::attach(&p, cx, &id);
    let request = p.owner.runtime.lock().unwrap().request_id_for("get_state");
    let event = response_event(
        &id,
        generation(&p, &id),
        Some(&request),
        "get_state",
        true,
        Some(
            json!({"sessionId":"s","model":{"provider":"p","id":"b","name":"B","reasoning":true},"thinkingLevel":"low"}),
        ),
        None,
    );
    p.controller.borrow_mut().route_event(event, cx);
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .displayed()
            .unwrap()
            .model
            .as_ref()
            .unwrap()
            .id
            .clone()),
        "b"
    );
}

#[gpui_kit::test]
fn close_reopen_does_not_accept_the_previous_open_catalog(cx: &mut TestAppContext) {
    let (p, cx) = probe_with_reader(cx, sequenced_reader(catalog("a"), catalog("b")));
    open(&p, cx, "s");
    let id = SessionId::new("s");
    let first = p.controller.borrow().sessions[&id].open_token;
    deliver(&p, cx);
    // The first opening's catalog job stays queued across the close, so its
    // result can only be accepted by the identity that requested it.
    close_tab_keeping_jobs(&p, cx, &id);
    open(&p, cx, "s");
    deliver(&p, cx);
    assert!(p.controller.borrow().sessions[&id].open_token > first);
    run_next_job(&p);
    deliver(&p, cx);
    assert!(resource_entity(&p, &id).read_with(cx, |r, _| r.settings().unwrap().local.is_none()));
    run_jobs(&p);
    deliver(&p, cx);
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .displayed()
            .unwrap()
            .model
            .clone()
            .unwrap()
            .id),
        "b"
    );
    assert_eq!(p.owner.runtime.lock().unwrap().start_calls, 0);
}

#[gpui_kit::test]
fn runtime_start_waits_for_catalog_then_runtime_confirmation_controls_display(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe_with_reader(cx, catalog_reader(catalog("b")));
    open(&p, cx, "s");
    let id = SessionId::new("s");
    // Hold the catalog result so it can only settle after the runtime attached.
    deliver(&p, cx);
    let catalog_job = p.owner.jobs.lock().unwrap().pop_back().unwrap();
    p.controller
        .borrow_mut()
        .ensure_session_runtime(&id)
        .unwrap();
    super::settle_backend(&p, cx);
    assert_eq!(
        p.owner.runtime.lock().unwrap().start_calls,
        0,
        "normal runtime admission waits for the held catalog"
    );
    assert!(!resource_entity(&p, &id).read_with(cx, |r, _| r.has_runtime()));
    catalog_job();
    deliver(&p, cx);
    attach(&p, cx, &id);
    let live = generation(&p, &id);
    let request = p.owner.runtime.lock().unwrap().request_id_for("get_state");
    p.controller.borrow_mut().route_event(response_event(&id, live, Some(&request), "get_state", true,
        Some(json!({"sessionId":"s","model":{"provider":"p","id":"a","name":"A","reasoning":true},"thinkingLevel":"max"})), None), cx);
    p.controller.borrow_mut().receive_workers(cx);
    assert!(
        resource_entity(&p, &id).read_with(cx, |r, _| {
            let settings = r.settings().unwrap();
            settings.confirmed_lease.is_some()
        }),
        "the runtime owns its confirmed selection after ordinary attachment"
    );
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .displayed()
            .unwrap()
            .thinking
            .clone()),
        Some(level_choice(&ThinkingLevel::Max))
    );
}

#[gpui_kit::test]
#[ignore = "B5: a reopened incarnation cannot be reached while holding the reader result (closing pumps it) and the read-only resource exposes no history mutator; the identity/advanced-history guard is owned by minipi-backend/src/backend/tests/initialization.rs::saved_history_name_wins_while_explicit_dormant_choice_survives_both_read_orders"]
fn saved_completion_rejects_reopened_identity_and_advanced_history(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    let path = p._session_root.path().join("saved.jsonl");
    std::fs::write(&path, format!("{}\n{}\n",
        json!({"type":"session","version":3,"id":"s","cwd":"/workspace"}),
        json!({"type":"message","id":"old","parentId":null,"message":{"role":"user","content":"old"}}))).unwrap();
    let mut saved = summary("s");
    saved.session_file = Some(path);
    p.root.update_in(cx, |_, window, cx| {
        p.controller
            .borrow_mut()
            .open_retained(saved.clone(), window, cx);
    });
    run_jobs(&p); // capture the previous opening result before closing
    let id = SessionId::new("s");
    close_tab(&p, cx, &id);
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    deliver(&p, cx);
    assert!(resource_entity(&p, &id).read_with(cx, |r, _| {
        r.conversation()
            .map(|conversation| conversation.timeline.is_empty())
            .unwrap_or(true)
    }));
    run_jobs(&p);
    deliver(&p, cx);
    assert_eq!(
        resource_entity(&p, &id)
            .read_with(cx, |r, _| r.conversation().unwrap().last_entry_id.clone())
            .as_deref(),
        Some("old")
    );
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r.conversation().unwrap().timeline.len()),
        1
    );
}

#[gpui_kit::test]
fn history_failure_does_not_finish_a_pending_catalog_or_start_with_missing_defaults(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe_with_reader(cx, catalog_reader(catalog("b")));
    let mut saved = summary("missing");
    saved.workspace_root = p._session_root.path().to_path_buf();
    saved.session_file = Some(p._session_root.path().join("missing.jsonl"));
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    deliver(&p, cx);
    assert!(run_next_job(&p)); // initial runtime poll
    run_next_job(&p); // missing history; catalog has not run
    deliver(&p, cx);
    let id = SessionId::new("missing");
    assert!(resource_entity(&p, &id).read_with(cx, |r, _| {
        let settings = r.settings().unwrap();
        settings.catalog_loading && settings.failure.is_some()
    }));
    p.controller
        .borrow_mut()
        .submit_prompt(&id, "first", cx)
        .unwrap_err();
    assert_eq!(p.owner.runtime.lock().unwrap().start_calls, 0);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    p.controller
        .borrow_mut()
        .tick_startups(std::time::Instant::now(), cx);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    super::settle_backend(&p, cx);
    assert_eq!(
        p.owner.runtime.lock().unwrap().start_calls,
        0,
        "a failed saved-history read cannot silently start with workspace defaults"
    );
    assert!(resource_entity(&p, &id).read_with(cx, |r, _| {
        r.snapshot()
            .unwrap()
            .opening
            .as_ref()
            .unwrap()
            .history_error
            .is_some()
    }));
}

#[gpui_kit::test]
fn catalog_finishing_before_saved_history_never_displays_workspace_defaults(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe_with_reader(cx, catalog_reader(catalog("b")));
    let file = p._session_root.path().join("saved.jsonl");
    std::fs::write(&file, format!("{}\n{}\n{}\n",
        json!({"type":"session","version":3,"id":"s","cwd":"/workspace"}),
        json!({"type":"model_change","id":"model","parentId":null,"provider":"p","modelId":"a"}),
        json!({"type":"thinking_level_change","id":"thinking","parentId":"model","thinkingLevel":"high"}))).unwrap();
    let mut saved = summary("s");
    saved.session_file = Some(file);
    saved.workspace_root = p._session_root.path().to_path_buf();
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    deliver(&p, cx);
    let catalog_job = p.owner.jobs.lock().unwrap().pop_back().unwrap();
    catalog_job();
    deliver(&p, cx);
    let id = SessionId::new("s");
    assert!(resource_entity(&p, &id).read_with(cx, |r, _| {
        let settings = r.settings().unwrap();
        settings.local.is_none()
            && settings.catalog_loaded
            && r.snapshot()
                .unwrap()
                .opening
                .as_ref()
                .unwrap()
                .history_loading
    }));
    assert!(p.controller.borrow().sessions[&id].history_loading);
    run_jobs(&p);
    deliver(&p, cx);
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .displayed()
            .unwrap()
            .model
            .as_ref()
            .unwrap()
            .id
            .clone()),
        "a"
    );
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r
            .settings()
            .unwrap()
            .displayed()
            .unwrap()
            .thinking
            .clone()),
        Some(level_choice(&ThinkingLevel::High))
    );
    assert_eq!(p.owner.runtime.lock().unwrap().start_calls, 0);
}

#[gpui_kit::test]
fn delayed_saved_virtual_selection_resolves_in_both_worker_orders_before_one_prompt(
    cx: &mut TestAppContext,
) {
    for registered in [true, false] {
        for catalog_first in [true, false] {
            let name = format!("virtual-{registered}-{catalog_first}");
            let id = SessionId::new(&name);
            let data = {
                let mut data = catalog("b");
                if registered {
                    data.models.push(
                        decode_model(json!({
                            "provider":"router","id":"auto","name":"Router","reasoning":true
                        }))
                        .unwrap(),
                    );
                    data.capabilities
                        .push(crate::pi::offline::ModelCapabilities {
                            model: data.models.last().unwrap().identity(),
                            levels: vec![ThinkingLevel::Low, ThinkingLevel::High],
                            default_thinking: ThinkingLevel::High,
                            continuation_thinking: ThinkingLevel::Low,
                            is_virtual: true,
                        });
                }
                data
            };
            let (p, cx) = probe_with_reader(cx, catalog_reader(data));
            let file = p._session_root.path().join(format!("{name}.jsonl"));
            let records = [
                json!({"type":"session","version":3,"id":name,"cwd":"/workspace"}),
                json!({"type":"model_change","id":"marker","parentId":null,"provider":"router","modelId":"auto"}),
                json!({"type":"message","id":"answer","parentId":"marker","message":{"role":"assistant","api":"physical","provider":"p","model":"a","content":[{"type":"text","text":"answer"}]}}),
                json!({"type":"session_info","id":"tail","parentId":"answer","name":"Saved"}),
            ];
            let bytes = records.iter().map(|v| format!("{v}\n")).collect::<String>();
            std::fs::write(&file, &bytes).unwrap();
            let mut saved = summary(&name);
            saved.workspace_root = p._session_root.path().to_path_buf();
            saved.session_file = Some(file.clone());
            p.root.update_in(cx, |_, window, cx| {
                p.controller.borrow_mut().open_retained(saved, window, cx);
            });
            assert!(matches!(
                p.controller.borrow_mut().submit_prompt(&id, "continue", cx),
                Err(super::CommandFeedback::Deferred)
            ));
            let before = p.owner.runtime.lock().unwrap().start_calls;
            for _ in 0..super::MAX_START_RETRIES + 5 {
                p.controller
                    .borrow_mut()
                    .tick_startups(std::time::Instant::now(), cx);
            }
            assert_eq!(
                p.owner.jobs.lock().unwrap().len(),
                3,
                "poll, saved history and catalog"
            );
            assert!(run_next_job(&p)); // only the ordinary runtime poll
            let (history, catalog) = {
                let mut jobs = p.owner.jobs.lock().unwrap();
                (jobs.pop_front().unwrap(), jobs.pop_front().unwrap())
            };
            let (first, remaining) = if catalog_first {
                (catalog, history)
            } else {
                (history, catalog)
            };
            first();
            deliver(&p, cx);
            for _ in 0..super::MAX_START_RETRIES + 5 {
                p.controller
                    .borrow_mut()
                    .tick_startups(std::time::Instant::now(), cx);
            }
            assert!(
                !p.owner
                    .runtime
                    .lock()
                    .unwrap()
                    .command_types()
                    .iter()
                    .any(|kind| kind == "prompt"),
                "the unsent prompt waits for the remaining opening read"
            );
            assert!(
                resource_entity(&p, &id).read_with(cx, |r, _| {
                    if catalog_first {
                        r.snapshot()
                            .unwrap()
                            .opening
                            .as_ref()
                            .unwrap()
                            .history_loading
                    } else {
                        r.settings().unwrap().catalog_loading
                    }
                }),
                "the other original reader is still held outside the executable queue"
            );
            assert_eq!(p.owner.runtime.lock().unwrap().start_calls, before);
            remaining();
            deliver(&p, cx);
            let expected = if registered { "auto" } else { "a" };
            assert_eq!(
                resource_entity(&p, &id).read_with(cx, |r, _| {
                    r.settings()
                        .unwrap()
                        .displayed()
                        .unwrap()
                        .model
                        .clone()
                        .unwrap()
                        .id
                }),
                expected
            );
            p.controller
                .borrow_mut()
                .tick_startups(std::time::Instant::now(), cx);
            run_jobs(&p);
            p.controller.borrow_mut().receive_workers(cx);
            p.controller
                .borrow_mut()
                .tick_startups(std::time::Instant::now(), cx);
            let _controller = p.controller.borrow();
            let runtime = p.owner.runtime.lock().unwrap();
            assert_eq!(runtime.start_calls, before + 1);
            let selection = &runtime.startup_selections.last().unwrap().1;
            assert_eq!(selection.model.as_ref().unwrap().id, expected);
            assert_eq!(selection.thinking, Some(ThinkingLevel::Low));
            assert_eq!(
                runtime
                    .command_types()
                    .iter()
                    .filter(|t| t.as_str() == "prompt")
                    .count(),
                before + 1
            );
            assert_eq!(runtime.last_command()["message"], "continue");
            assert_eq!(std::fs::read_to_string(file).unwrap(), bytes);
        }
    }
}

#[gpui_kit::test]
fn delayed_new_catalog_keeps_the_first_prompt_and_uses_new_session_defaults(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe_with_reader(cx, catalog_reader(catalog("b")));
    open(&p, cx, "new");
    let id = SessionId::new("new");
    assert!(matches!(
        p.controller.borrow_mut().submit_prompt(&id, "first", cx),
        Err(super::CommandFeedback::Deferred)
    ));
    for _ in 0..super::MAX_START_RETRIES + 5 {
        p.controller
            .borrow_mut()
            .tick_startups(std::time::Instant::now(), cx);
    }
    assert!(
        !p.owner
            .runtime
            .lock()
            .unwrap()
            .command_types()
            .iter()
            .any(|kind| kind == "prompt"),
        "the first prompt waits for the catalog read"
    );
    assert_eq!(p.owner.runtime.lock().unwrap().start_calls, 0);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    p.controller
        .borrow_mut()
        .tick_startups(std::time::Instant::now(), cx);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    p.controller
        .borrow_mut()
        .tick_startups(std::time::Instant::now(), cx);
    let _controller = p.controller.borrow();
    let runtime = p.owner.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert_eq!(runtime.startup_selections.len(), 1);
    assert_eq!(
        runtime.startup_selections[0].1.model.as_ref().unwrap().id,
        "b"
    );
    assert_eq!(
        runtime.startup_selections[0].1.thinking,
        Some(ThinkingLevel::Low)
    );
    assert_eq!(
        runtime
            .command_types()
            .iter()
            .filter(|t| t.as_str() == "prompt")
            .count(),
        1
    );
    assert_eq!(runtime.last_command()["message"], "first");
}

#[gpui_kit::test]
fn offline_catalog_failure_emits_a_retryable_stream_diagnostic(cx: &mut TestAppContext) {
    let (p, cx) = probe_with_reader(cx, Arc::new(|_| Err("isolated catalog read failed".into())));
    let id = SessionId::new("catalog-failure");
    let path = p._session_root.path().join("catalog-failure.jsonl");
    std::fs::write(
        &path,
        format!(
            "{}\n",
            json!({"type":"session","version":3,"id":"catalog-failure","cwd":"/workspace"})
        ),
    )
    .unwrap();
    let mut saved = summary("catalog-failure");
    saved.workspace_root = p._session_root.path().to_path_buf();
    saved.session_file = Some(path);
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    super::settle_opening(&p, &id, cx);
    let resource = resource_entity(&p, &id);
    let diagnostics = resource.read_with(cx, |r, _| {
        r.conversation()
            .expect("adopted history snapshot")
            .timeline
            .iter()
            .filter_map(|item| match item {
                TimelineItem::Diagnostic { message, origin } => Some((message.clone(), *origin)),
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(
        diagnostics,
        vec![(
            "isolated catalog read failed".to_string(),
            DiagnosticOrigin::ModelDiscovery
        )]
    );
    assert!(resource.read_with(cx, |r, _| {
        let settings = r.settings().unwrap();
        settings.catalog_error.is_some() && settings.failure.is_some()
    }));
}
