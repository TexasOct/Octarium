//! A correlated empty read of already-empty history is not a source change.
use super::*;

mod clearing;

#[test]
fn empty_history_confirmation_cannot_reject_an_unsent_prompt() {
    let mut h = harness();
    let key = open_and_attach(&mut h, "empty-history-confirmation");
    let generation = h.worker.attached_generation(&key).unwrap();
    let before = h.command_count("prompt");
    assert!(
        h.worker.state.sessions[&key.session]
            .conversation()
            .history_entries
            .is_empty()
    );
    let request = h
        .worker
        .state
        .runtime
        .send_command(
            &key.session,
            minipi_agent_protocol::SessionIntent::ReadHistory {
                anchor: minipi_agent_protocol::HistoryAnchor::Head,
            },
        )
        .unwrap();
    h.trace.lock().unwrap().events.push(RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: key.session.clone(),
        generation,
        kind: RuntimeEventKind::Record(crate::pi::protocol::decode_record(serde_json::json!({
            "type":"response", "id":request, "success":true,
            "data":{"entries":[],"leafId":null}
        }))),
    });
    h.worker.state.runtime.request_poll();
    h.run_jobs(); // correlated batch is ready, but not yet projected
    let runtime = h.worker.state.runtime.test_runtime();
    let held = runtime.lock().unwrap();
    let prompt = admit_test_prompt(&mut h, &key, "exact pending prompt");
    assert!(matches!(prompt.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(h.command_count("prompt"), before);
    drop(held);
    h.worker.inner.pump();
    h.drain_runtime();
    let outcome = prompt.try_poll().unwrap();
    assert!(
        matches!(outcome, RequestPoll::Ready(Ok(CommandResult::Delivered(_)))),
        "empty confirmation rejected unchanged source: {outcome:?}"
    );
    assert_eq!(h.command_count("prompt"), before + 1);
}
