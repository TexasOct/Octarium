use super::{Instant, PiEvent, message_end, pi_event, resource};

#[test]
fn ended_message_obligation_requires_matching_open_generation_and_live_body() {
    let mut resource = resource("history-obligation");
    assert!(!resource.ended_message_history_obligation(1));

    resource.attach_runtime(1).unwrap();
    assert!(!resource.ended_message_history_obligation(1));

    resource.route_runtime_event(
        (pi_event("history-obligation", 1, message_end("done"))).into(),
    );
    assert!(resource.ended_message_history_obligation(1));
    assert!(!resource.ended_message_history_obligation(2));
}

#[test]
fn ended_message_obligation_stops_at_prepared_switch_close_or_crash() {
    let mut prepared = resource("history-prepared");
    prepared.attach_runtime(1).unwrap();
    prepared.route_runtime_event((pi_event("history-prepared", 1, PiEvent::AgentStart)).into());
    prepared.prepare_workspace_switch(7).unwrap();
    prepared.route_runtime_event(
        (pi_event("history-prepared", 1, message_end("done"))).into(),
    );
    assert!(!prepared.ended_message_history_obligation(1));

    let mut closing = resource("history-closing");
    closing.attach_runtime(1).unwrap();
    closing.route_runtime_event((pi_event("history-closing", 1, PiEvent::AgentStart)).into());
    closing.route_runtime_event((pi_event("history-closing", 1, message_end("done"))).into());
    closing.request_close(Instant::now());
    assert!(!closing.ended_message_history_obligation(1));

    let mut crashed = resource("history-crashed");
    crashed.attach_runtime(1).unwrap();
    crashed.route_runtime_event((pi_event("history-crashed", 1, PiEvent::AgentStart)).into());
    crashed.route_runtime_event((pi_event("history-crashed", 1, message_end("done"))).into());
    crashed.note_exit(Some(1));
    assert!(!crashed.ended_message_history_obligation(1));
}
