use super::{
    SessionId, TestAppContext, generation, open, probe, resource_entity, response_event, run_jobs,
    run_next_job, summary,
};
use crate::domain::{DiagnosticOrigin, TimelineItem};
use crate::pi::offline::OfflineSettings;
use crate::pi::protocol::{ThinkingLevel, decode_model};
use crate::sessions::SettingsIntent;
use serde_json::json;
use std::sync::Arc;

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

/// Controller guard evidence: the fixture rearms disk hydration after a completed
/// opening, then holds that real reader's result across a selection/attachment.
#[gpui_kit::test]
fn held_saved_history_keeps_explicit_choice_and_exact_source(cx: &mut TestAppContext) {
    held_saved_history_guard(cx, false);
}

#[gpui_kit::test]
fn held_saved_history_cannot_overwrite_attached_confirmation(cx: &mut TestAppContext) {
    held_saved_history_guard(cx, true);
}

fn held_saved_history_guard(cx: &mut TestAppContext, attach: bool) {
    let (p, cx) = probe(cx);
    p.controller.borrow_mut().offline_reader = Some(Arc::new(|_| Ok(catalog("b"))));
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
    p.controller.borrow_mut().receive_workers(cx);
    let id = SessionId::new("held");
    let resource = resource_entity(&p, &id);
    let entity = resource.entity_id();
    let open_token = p.controller.borrow().sessions[&id].open_token;
    let source_revision = resource.read_with(cx, |r, _| r.transcript_revision().sources);
    // Rearming is controller fixture state; completion still uses the real
    // read_saved_history closure and ordinary result/identity guards.
    p.controller
        .borrow_mut()
        .sessions
        .get_mut(&id)
        .unwrap()
        .history_loaded = false;
    p.controller.borrow_mut().load_history(&id, cx);
    assert!(run_next_job(&p));
    if attach {
        p.controller
            .borrow_mut()
            .runtime
            .lock()
            .unwrap()
            .running
            .insert(id.clone(), 1);
        p.controller
            .borrow_mut()
            .attach_started_runtime(&id, 1, cx)
            .unwrap();
        let request = p
            .controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .request_id_for("get_state");
        p.controller.borrow_mut().route_event(response_event(&id, 1, Some(&request), "get_state", true,
            Some(json!({"sessionId":"held","model":{"provider":"p","id":"a","name":"Model A","reasoning":true},"thinkingLevel":"max"})), None), cx);
    } else {
        p.controller.borrow_mut().settings_intent(
            &id,
            SettingsIntent::Model(catalog("a").models[0].identity()),
            cx,
        );
        p.controller.borrow_mut().settings_intent(
            &id,
            SettingsIntent::Thinking(ThinkingLevel::Max),
            cx,
        );
    }
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(resource_entity(&p, &id).entity_id(), entity);
    assert_eq!(p.controller.borrow().sessions[&id].open_token, open_token);
    resource.read_with(cx, |r, _| {
        assert_eq!(
            r.settings
                .displayed()
                .unwrap()
                .model
                .as_ref()
                .unwrap()
                .identity(),
            catalog("a").models[0].identity()
        );
        assert_eq!(
            r.settings.displayed().unwrap().thinking_level,
            Some(ThinkingLevel::Max)
        );
        assert_eq!(r.settings.runtime_confirmed, attach);
        assert_eq!(
            r.conversation().last_entry_id.as_deref(),
            Some("exact-source")
        );
        assert_eq!(r.conversation().history_entries.len(), 2);
        assert_eq!(r.conversation().history_entries[0].raw, records[1]);
        assert_eq!(r.conversation().history_entries[1].raw, records[2]);
        if attach {
            assert_eq!(r.transcript_revision().sources, source_revision);
        } else {
            assert!(r.transcript_revision().sources > source_revision);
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
            saved.name = None;
            saved.session_file = Some(file.clone());
            p.root.update_in(cx, |_, window, cx| {
                p.controller.borrow_mut().open_retained(saved, window, cx);
            });
            run_jobs(&p);
            p.controller.borrow_mut().receive_workers(cx);
            let id = SessionId::new(key);
            assert_eq!(
                resource_entity(&p, &id).read_with(cx, |r, _| r
                    .summary()
                    .display_name_or("(no messages)")
                    .to_owned()),
                fixture["display"].as_str().unwrap_or("(no messages)"),
                "{key}"
            );
            p.controller
                .borrow_mut()
                .request_close(&id, super::Instant::now(), cx);
            assert!(!p.controller.borrow().is_open(&id));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), bytes);
        }
    }
    let controller = p.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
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
        saved.name = None;
        saved.session_file = Some(file.clone());
        p.root.update_in(cx, |_, window, cx| {
            p.controller.borrow_mut().open_retained(saved, window, cx);
        });
        run_jobs(&p);
        p.controller.borrow_mut().receive_workers(cx);
        let id = SessionId::new(id);
        assert_eq!(
            resource_entity(&p, &id).read_with(cx, |r, _| r.summary().name.clone()),
            name.map(str::to_owned)
        );
        assert!(
            p.controller
                .borrow()
                .sessions
                .get(&id)
                .unwrap()
                .pending_rename
                .is_none()
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), bytes);
    }
    let controller = p.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 0);
    assert!(runtime.commands.is_empty());
}

#[gpui_kit::test]
fn dormant_tabs_select_independently_and_first_prompt_captures_parameters_once(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    p.controller.borrow_mut().offline_reader = Some(Arc::new(|_| Ok(catalog("b"))));
    open(&p, cx, "a");
    open(&p, cx, "b");
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    let a = SessionId::new("a");
    let b = SessionId::new("b");
    let identity = decode_model(json!({"provider":"p","id":"a","name":"A","reasoning":true}))
        .unwrap()
        .identity();
    p.controller
        .borrow_mut()
        .settings_intent(&a, SettingsIntent::Model(identity.clone()), cx);
    p.controller
        .borrow_mut()
        .settings_intent(&a, SettingsIntent::Thinking(ThinkingLevel::Max), cx);
    assert_eq!(
        resource_entity(&p, &a).read_with(cx, |r, _| r.settings.startup_selection().thinking),
        Some(ThinkingLevel::Max)
    );
    assert_eq!(
        resource_entity(&p, &b).read_with(cx, |r, _| r
            .settings
            .startup_selection()
            .model
            .unwrap()
            .id),
        "b"
    );
    assert_eq!(p.controller.borrow().runtime.lock().unwrap().start_calls, 0);
    assert_eq!(
        std::fs::read_dir(p._session_root.path()).unwrap().count(),
        0
    );
    p.controller
        .borrow_mut()
        .settings_intent(&a, SettingsIntent::Refresh, cx);
    let result = p.controller.borrow_mut().submit_prompt(&a, "first", cx);
    assert!(matches!(result, Err(super::CommandFeedback::Deferred)));
    for _ in 0..super::super::MAX_START_RETRIES + 5 {
        p.controller
            .borrow_mut()
            .tick_startups(std::time::Instant::now(), cx);
    }
    assert!(
        p.controller.borrow().sessions[&a]
            .host
            .pending_prompt
            .is_some()
    );
    assert_eq!(p.controller.borrow().runtime.lock().unwrap().start_calls, 0);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    p.controller
        .borrow_mut()
        .tick_startups(std::time::Instant::now(), cx);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    let controller = p.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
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
    let (p, cx) = probe(cx);
    p.controller.borrow_mut().offline_reader = Some(Arc::new(|_| Ok(catalog("b"))));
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
    saved.session_file = Some(file.clone());
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    assert!(run_next_job(&p)); // history only; catalog remains blocked in its queue
    p.controller.borrow_mut().receive_workers(cx);
    let resource = resource_entity(&p, &id);
    assert_eq!(
        resource
            .read_with(cx, |r, _| r.conversation().last_entry_id.clone())
            .as_deref(),
        Some("name")
    );
    assert_eq!(
        resource.read_with(cx, |r, _| r.settings.startup_selection().model.unwrap().id),
        "a"
    );
    assert!(resource.read_with(cx, |r, _| r.settings.catalog_loading
        && r.conversation().timeline.len() == 3
        && !r.has_runtime()));
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource.read_with(cx, |r, _| r
            .settings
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
            .settings
            .displayed()
            .unwrap()
            .thinking_level
            .clone()),
        Some(ThinkingLevel::High)
    );
    assert_eq!(p.controller.borrow().runtime.lock().unwrap().start_calls, 0);
    assert_eq!(std::fs::read_to_string(file).unwrap(), bytes);
    p.controller
        .borrow_mut()
        .submit_prompt(&id, "continue", cx)
        .unwrap_err();
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        p.controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .startup_selections[0]
            .1
            .thinking,
        Some(ThinkingLevel::High)
    );
}

#[gpui_kit::test]
fn catalog_supersession_explicit_choices_and_runtime_confirmation_reject_old_results(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    p.controller.borrow_mut().offline_reader = Some(Arc::new(|_| Ok(catalog("b"))));
    open(&p, cx, "s");
    let id = SessionId::new("s");
    // A newer read supersedes the first queued catalog worker.
    p.controller.borrow_mut().load_offline_settings(&id, cx);
    let token = p.controller.borrow().sessions[&id].catalog_token;
    run_next_job(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert!(
        resource_entity(&p, &id).read_with(cx, |r, _| r.settings.catalog_loading
            && r.settings.local.is_none())
    );
    run_next_job(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(p.controller.borrow().sessions[&id].catalog_token, token);
    let identity = catalog("a").models[0].identity();
    p.controller
        .borrow_mut()
        .settings_intent(&id, SettingsIntent::Model(identity), cx);
    p.controller.borrow_mut().load_offline_settings(&id, cx);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r
            .settings
            .startup_selection()
            .model
            .unwrap()
            .id),
        "a"
    );
    super::attach(&p, cx, &id);
    let request = p
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .request_id_for("get_state");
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
            .settings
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
    let (p, cx) = probe(cx);
    p.controller.borrow_mut().offline_reader = Some(Arc::new(|_| Ok(catalog("a"))));
    open(&p, cx, "s");
    let id = SessionId::new("s");
    let first = p.controller.borrow().sessions[&id].open_token;
    p.controller.borrow_mut().sessions.remove(&id);
    p.controller.borrow_mut().offline_reader = Some(Arc::new(|_| Ok(catalog("b"))));
    open(&p, cx, "s");
    assert!(p.controller.borrow().sessions[&id].open_token > first);
    run_next_job(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert!(resource_entity(&p, &id).read_with(cx, |r, _| r.settings.local.is_none()));
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r
            .settings
            .startup_selection()
            .model
            .unwrap()
            .id),
        "b"
    );
    assert_eq!(p.controller.borrow().runtime.lock().unwrap().start_calls, 0);
}

#[gpui_kit::test]
fn late_catalog_cannot_replace_attached_runtime_state(cx: &mut TestAppContext) {
    let (p, cx) = probe(cx);
    p.controller.borrow_mut().offline_reader = Some(Arc::new(|_| Ok(catalog("b"))));
    open(&p, cx, "s");
    let id = SessionId::new("s");
    run_next_job(&p); // completion waits on the foreground drain
    p.controller
        .borrow_mut()
        .runtime
        .lock()
        .unwrap()
        .running
        .insert(id.clone(), 1);
    p.controller
        .borrow_mut()
        .attach_started_runtime(&id, 1, cx)
        .unwrap();
    let request = p
        .controller
        .borrow()
        .runtime
        .lock()
        .unwrap()
        .request_id_for("get_state");
    p.controller.borrow_mut().route_event(response_event(&id, 1, Some(&request), "get_state", true,
        Some(json!({"sessionId":"s","model":{"provider":"p","id":"a","name":"A","reasoning":true},"thinkingLevel":"max"})), None), cx);
    p.controller.borrow_mut().receive_workers(cx);
    assert!(
        resource_entity(&p, &id).read_with(cx, |r, _| r.settings.runtime_confirmed
            && r.settings.models.is_empty())
    );
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r
            .settings
            .displayed()
            .unwrap()
            .thinking_level
            .clone()),
        Some(ThinkingLevel::Max)
    );
}

#[gpui_kit::test]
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
    p.controller.borrow_mut().sessions.remove(&id);
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    p.controller.borrow_mut().receive_workers(cx);
    assert!(resource_entity(&p, &id).read_with(cx, |r, _| r.conversation().timeline.is_empty()));
    run_jobs(&p);
    resource_entity(&p, &id).update(cx, |r, _| {
        r.conversation_mut().apply_history_batch(crate::pi::history::entry::decode_history_batch(json!({
            "entries":[{"type":"message","id":"new","parentId":null,"message":{"role":"user","content":"new"}}],"leafId":"new"
        })), crate::domain::HistoryApplyMode::Full);
    });
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&p, &id)
            .read_with(cx, |r, _| r.conversation().last_entry_id.clone())
            .as_deref(),
        Some("new")
    );
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r.conversation().timeline.len()),
        1
    );
}

#[gpui_kit::test]
fn history_failure_does_not_finish_a_pending_catalog_or_start_with_missing_defaults(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    p.controller.borrow_mut().offline_reader = Some(Arc::new(|_| Ok(catalog("b"))));
    let mut saved = summary("missing");
    saved.session_file = Some(p._session_root.path().join("missing.jsonl"));
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    run_next_job(&p); // missing history; catalog has not run
    p.controller.borrow_mut().receive_workers(cx);
    let id = SessionId::new("missing");
    assert!(
        resource_entity(&p, &id).read_with(cx, |r, _| r.settings.catalog_loading
            && r.settings.failure.is_some())
    );
    p.controller
        .borrow_mut()
        .submit_prompt(&id, "first", cx)
        .unwrap_err();
    assert_eq!(p.controller.borrow().runtime.lock().unwrap().start_calls, 0);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    p.controller
        .borrow_mut()
        .tick_startups(std::time::Instant::now(), cx);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        p.controller
            .borrow()
            .runtime
            .lock()
            .unwrap()
            .startup_selections[0]
            .1
            .model
            .as_ref()
            .unwrap()
            .id,
        "b"
    );
}

#[gpui_kit::test]
fn catalog_finishing_before_saved_history_never_displays_workspace_defaults(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    p.controller.borrow_mut().offline_reader = Some(Arc::new(|_| Ok(catalog("b"))));
    let file = p._session_root.path().join("saved.jsonl");
    std::fs::write(&file, format!("{}\n{}\n{}\n",
        json!({"type":"session","version":3,"id":"s","cwd":"/workspace"}),
        json!({"type":"model_change","id":"model","parentId":null,"provider":"p","modelId":"a"}),
        json!({"type":"thinking_level_change","id":"thinking","parentId":"model","thinkingLevel":"high"}))).unwrap();
    let mut saved = summary("s");
    saved.session_file = Some(file);
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    let catalog_job = p.jobs.lock().unwrap().pop_back().unwrap();
    catalog_job();
    p.controller.borrow_mut().receive_workers(cx);
    let id = SessionId::new("s");
    assert!(
        resource_entity(&p, &id).read_with(cx, |r, _| r.settings.local.is_none()
            && r.settings.catalog_loaded
            && r.settings.operation.is_some())
    );
    assert!(p.controller.borrow().sessions[&id].history_loading);
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    assert_eq!(
        resource_entity(&p, &id).read_with(cx, |r, _| r
            .settings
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
            .settings
            .displayed()
            .unwrap()
            .thinking_level
            .clone()),
        Some(ThinkingLevel::High)
    );
    assert_eq!(p.controller.borrow().runtime.lock().unwrap().start_calls, 0);
}

#[gpui_kit::test]
fn delayed_saved_virtual_selection_resolves_in_both_worker_orders_before_one_prompt(
    cx: &mut TestAppContext,
) {
    let (p, cx) = probe(cx);
    for registered in [true, false] {
        for catalog_first in [true, false] {
            let name = format!("virtual-{registered}-{catalog_first}");
            let id = SessionId::new(&name);
            p.controller.borrow_mut().offline_reader = Some(Arc::new(move |_| {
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
                Ok(data)
            }));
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
            saved.session_file = Some(file.clone());
            p.root.update_in(cx, |_, window, cx| {
                p.controller.borrow_mut().open_retained(saved, window, cx);
            });
            assert!(matches!(
                p.controller.borrow_mut().submit_prompt(&id, "continue", cx),
                Err(super::CommandFeedback::Deferred)
            ));
            let before = p.controller.borrow().runtime.lock().unwrap().start_calls;
            for _ in 0..super::super::MAX_START_RETRIES + 5 {
                p.controller
                    .borrow_mut()
                    .tick_startups(std::time::Instant::now(), cx);
            }
            let first = if catalog_first {
                p.jobs.lock().unwrap().pop_back().unwrap()
            } else {
                p.jobs.lock().unwrap().pop_front().unwrap()
            };
            first();
            p.controller.borrow_mut().receive_workers(cx);
            for _ in 0..super::super::MAX_START_RETRIES + 5 {
                p.controller
                    .borrow_mut()
                    .tick_startups(std::time::Instant::now(), cx);
            }
            assert!(
                p.controller.borrow().sessions[&id]
                    .host
                    .pending_prompt
                    .is_some()
            );
            assert_eq!(
                p.controller.borrow().sessions[&id].host.start_retry,
                Some(0)
            );
            assert_eq!(
                p.controller.borrow().runtime.lock().unwrap().start_calls,
                before
            );
            run_jobs(&p);
            p.controller.borrow_mut().receive_workers(cx);
            let expected = if registered { "auto" } else { "a" };
            assert_eq!(
                resource_entity(&p, &id).read_with(cx, |r, _| {
                    r.settings
                        .displayed()
                        .unwrap()
                        .model
                        .as_ref()
                        .unwrap()
                        .id
                        .clone()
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
            let controller = p.controller.borrow();
            let runtime = controller.runtime.lock().unwrap();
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
    let (p, cx) = probe(cx);
    p.controller.borrow_mut().offline_reader = Some(Arc::new(|_| Ok(catalog("b"))));
    open(&p, cx, "new");
    let id = SessionId::new("new");
    assert!(matches!(
        p.controller.borrow_mut().submit_prompt(&id, "first", cx),
        Err(super::CommandFeedback::Deferred)
    ));
    for _ in 0..super::super::MAX_START_RETRIES + 5 {
        p.controller
            .borrow_mut()
            .tick_startups(std::time::Instant::now(), cx);
    }
    assert!(
        p.controller.borrow().sessions[&id]
            .host
            .pending_prompt
            .is_some()
    );
    assert_eq!(p.controller.borrow().runtime.lock().unwrap().start_calls, 0);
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
    let controller = p.controller.borrow();
    let runtime = controller.runtime.lock().unwrap();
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
    let (p, cx) = probe(cx);
    p.controller.borrow_mut().offline_reader =
        Some(Arc::new(|_| Err("isolated catalog read failed".into())));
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
    saved.session_file = Some(path);
    p.root.update_in(cx, |_, window, cx| {
        p.controller.borrow_mut().open_retained(saved, window, cx);
    });
    run_jobs(&p);
    p.controller.borrow_mut().receive_workers(cx);
    let resource = resource_entity(&p, &id);
    let diagnostics = resource.read_with(cx, |r, _| {
        r.conversation()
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
    assert!(
        resource.read_with(cx, |r, _| r.settings.catalog_error.is_some()
            && r.settings.failure.is_some())
    );
}
