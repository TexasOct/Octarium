//! Production worker admission of runtime preview growth.
//!
//! The domain rejects the 129th concurrent preview under its 128-preview
//! budget. The worker must hold the rejected event without losing it, keep
//! unrelated controls moving, and release the lane once budget is available.

use octarium_agent_protocol::{AgentEnvelope, AgentEvent, AgentObservation};
use octarium_domain::session::{
    event::SessionEvent,
    message::{ContentBlock, MessageRole, NormalizedMessage},
};

use super::*;

fn message(text: &str) -> NormalizedMessage {
    NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::Text(text.to_owned())],
        serde_json::Value::Null,
    )
}

fn preview_envelope(
    key: &octarium_api::SessionKey,
    generation: u64,
    event: SessionEvent,
) -> AgentEnvelope {
    AgentEnvelope {
        session_id: key.session.clone(),
        generation,
        observation: AgentObservation::synthetic(),
        kind: AgentEvent::Session(event),
    }
}

#[test]
fn rejected_preview_growth_is_held_and_released_by_a_barrier() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "preview-lane");
    let generation = h.worker.attached_generation(&key).unwrap();

    for index in 0..129 {
        let mut start = message(&format!("preview-{index}"));
        start.producer_message_id = Some(format!("producer-{index}"));
        h.trace
            .lock()
            .unwrap()
            .neutral_events
            .push(preview_envelope(
                &key,
                generation,
                SessionEvent::MessageStart { message: start },
            ));
    }
    h.drain_runtime();
    assert_eq!(
        h.worker.pending_preview_count(&key.session),
        1,
        "the rejected 129th preview is retained, not dropped"
    );

    let mut end = message("preview-127-final");
    end.producer_message_id = Some("producer-127".into());
    h.trace
        .lock()
        .unwrap()
        .neutral_events
        .push(preview_envelope(
            &key,
            generation,
            SessionEvent::MessageEnd { message: end },
        ));
    h.drain_runtime();
    assert_eq!(
        h.worker.pending_preview_count(&key.session),
        0,
        "a barrier releases the held preview lane"
    );

    let snapshot = public_snapshot(&mut h, &key);
    let streaming_producer = snapshot
        .conversation
        .streaming
        .as_ref()
        .and_then(|draft| draft.message.as_ref())
        .and_then(|message| message.producer_message_id.as_deref());
    assert_eq!(
        streaming_producer,
        Some("producer-128"),
        "the held 129th preview became the active stream"
    );
}
