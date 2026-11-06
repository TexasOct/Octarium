use octarium_domain::{ActivityState, ConversationState, TimelineItem};

use super::*;

#[test]
fn internal_hooks_do_not_escape_live_or_native_history_output() {
    let (root, mut host, session, wake) = host("hooks");
    let started = host
        .start(AgentLaunchRequest::new(session.clone(), root.path()))
        .unwrap();
    host.send(&session, prompt()).unwrap();
    let live = wait(&mut host, &wake, settled);
    assert!(
        !live.iter().any(|event| matches!(
            &event.kind,
            AgentEvent::Session(
                SessionEvent::HookObserved(_)
                    | SessionEvent::HookRetentionUpdated(_)
                    | SessionEvent::Unknown { .. }
            ) | AgentEvent::Unknown { .. }
        )),
        "internal hook frames must not become stream or raw fallback events"
    );
    assert!(live.iter().any(|event|matches!(&event.kind,AgentEvent::Session(SessionEvent::ToolEnd{state:ActivityState::Succeeded,result,..}) if result["content"][0]["text"]=="tool still ran")));
    let mut conversation = ConversationState::default();
    for event in &live {
        if let AgentEvent::Session(event) = &event.kind {
            conversation.apply(event.clone());
        }
    }
    assert!(!conversation.timeline.iter().any(|item| matches!(
        item,
        TimelineItem::Hook(_) | TimelineItem::HookRetention(_) | TimelineItem::Unknown(_)
    )));
    assert!(
        conversation
            .activities
            .values()
            .any(|activity| activity.state == ActivityState::Succeeded)
    );
    let native = started.native.locator.clone();
    for generation in 1..=3 {
        let receipt = host
            .send(
                &session,
                SessionIntent::ReadHistory {
                    anchor: HistoryAnchor::Head,
                },
            )
            .unwrap();
        let events = wait(&mut host, &wake, |events| {
            events.iter().any(|event|matches!(&event.kind,AgentEvent::Response(response) if response.id.as_deref()==Some(receipt.as_str())))
        });
        let batch = events
            .iter()
            .find_map(|event| match &event.kind {
                AgentEvent::Response(response) => match &response.payload {
                    ResponsePayload::History(Some(batch)) => Some(batch),
                    _ => None,
                },
                _ => None,
            })
            .unwrap();
        assert_eq!(
            batch.entries.len(),
            4,
            "hook notifications are not native item/cursor entries"
        );
        assert!(
            batch.hooks.is_empty(),
            "internal hooks do not reappear on history reads"
        );
        let retention = batch.hook_retention.as_ref().unwrap();
        assert_eq!(retention.revision, 0);
        assert!(retention.retained_ids.is_empty());
        assert_eq!(retention.omitted_observations, 0);
        assert!(host.stop(&session, Duration::from_secs(1)).is_terminal());
        let saved = octarium_codex::registration(CodexConfig::new(root.path().join("codex fixture")))
            .catalog
            .unwrap()
            .open_saved(root.path(), &started.native.session_id, &native)
            .unwrap();
        assert!(
            saved.history.batch.hooks.is_empty(),
            "native items did not persist hook notifications"
        );
        assert_eq!(saved.history.batch.entries.len(), batch.entries.len());
        for (recovered, observed) in saved.history.batch.entries.iter().zip(&batch.entries) {
            assert_eq!(recovered.kind, observed.kind);
            assert_eq!(recovered.meta.id, observed.meta.id);
            assert_eq!(recovered.meta.parent_id, observed.meta.parent_id);
            assert_eq!(recovered.meta.timestamp, observed.meta.timestamp);
            let mut metadata = recovered.meta.raw.clone();
            assert!(
                metadata
                    .get("completedAtMs")
                    .is_some_and(serde_json::Value::is_u64),
                "public history independently supplies the completion receipt"
            );
            if observed.meta.raw.get("completedAtMs").is_none() {
                assert_eq!(
                    generation, 1,
                    "later live batches already use public history metadata"
                );
                metadata.as_object_mut().unwrap().remove("completedAtMs");
            }
            assert_eq!(metadata, observed.meta.raw);
        }
        if generation < 3 {
            host.start(
                AgentLaunchRequest::new(session.clone(), root.path()).resuming(native.clone()),
            )
            .unwrap();
        }
    }
}
