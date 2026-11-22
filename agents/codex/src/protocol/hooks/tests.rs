use super::*;

fn projection() -> Projection {
    Projection::new(
        "local",
        &json!({"thread":{"id":"thread"},"model":"fixture-model"}),
    )
    .unwrap()
}

#[test]
fn internal_hook_diagnostics_keep_exact_bounded_envelopes_without_public_retention() {
    let mut projection = projection();
    let before = projection.history(None).unwrap().hook_retention;
    let params = json!({"threadId":"thread","run":{
        "id":"internal","eventName":"preToolUse","status":"future",
        "entries":[{"text":"diagnostic evidence"}]
    }});
    let internal_events = ["preToolUse", "postToolUse", "userPromptSubmit", "stop"];
    for index in 0..132 {
        let mut raw = params.clone();
        raw["run"]["id"] = json!(index.to_string());
        raw["run"]["eventName"] = json!(internal_events[index % internal_events.len()]);
        assert!(
            projection
                .notification("hook/started", &raw)
                .unwrap()
                .is_empty()
        );
    }
    let log = &projection.internal_hooks;
    assert_eq!(log.records.len(), MAX_HOOKS);
    assert_eq!(log.omitted, 4);
    assert_eq!(log.records.front().unwrap().0["params"]["run"]["id"], "4");
    let mut last = params.clone();
    last["run"]["id"] = json!("131");
    last["run"]["eventName"] = json!("stop");
    assert_eq!(
        log.records.back().unwrap().0,
        json!({"method":"hook/started","params":last})
    );
    assert_eq!(
        log.bytes,
        log.records.iter().map(|(_, bytes)| bytes).sum::<usize>()
    );
    assert_eq!(projection.history(None).unwrap().hook_retention, before);
    assert!(projection.history(None).unwrap().hooks.is_empty());

    let mut oversized = params;
    oversized["run"]["eventName"] = json!("userPromptSubmit");
    oversized["run"]["detail"] = json!("x".repeat(64 * 1024));
    let before_bytes = projection.internal_hooks.bytes;
    assert!(
        projection
            .notification("hook/completed", &oversized)
            .unwrap()
            .is_empty()
    );
    assert_eq!(projection.internal_hooks.records.len(), MAX_HOOKS);
    assert_eq!(projection.internal_hooks.bytes, before_bytes);
    assert_eq!(projection.internal_hooks.omitted, 5);
}

#[test]
fn internal_hook_diagnostics_obey_aggregate_bytes_without_affecting_tools_or_history() {
    let mut projection = projection();
    let params = json!({"threadId":"thread","run":{
        "eventName":"stop","detail":"x".repeat(60 * 1024)
    }});
    for _ in 0..20 {
        assert!(
            projection
                .notification("hook/completed", &params)
                .unwrap()
                .is_empty()
        );
    }
    let log = &projection.internal_hooks;
    assert!(log.bytes <= MAX_HOOK_BYTES);
    assert!(log.records.len() < 20);
    assert_eq!(log.omitted, 20 - log.records.len() as u64);
    assert!(projection.hooks.is_empty());
    assert!(projection.live_hooks.is_empty());
    assert_eq!(projection.hook_revision, 0);
    assert_eq!(projection.hook_omitted, 0);
    assert!(projection.items.is_empty());
    assert!(projection.records.is_empty());
    assert!(projection.history(None).unwrap().entries.is_empty());
}
