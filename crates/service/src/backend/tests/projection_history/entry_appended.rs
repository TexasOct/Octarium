//! Real request custody and append observations through the composed Backend.
use super::*;

#[test]
fn appended_entry_does_not_complete_history_receipt_or_advance_since_and_full_read_resets() {
    let (mut h, key, generation) = started_for_projection();
    let initial = startup_history(&mut h, &key, generation);
    let first = json!({"type":"message","id":"a","message":{"role":"user","content":"original"}});
    let second =
        json!({"type":"message","id":"b","message":{"role":"assistant","content":"answer"}});
    deliver(
        &mut h,
        vec![response(
            &key,
            generation,
            &initial,
            "get_entries",
            true,
            Some(history(json!([first, second]), "b")),
            None,
        )],
    );
    assert_eq!(
        h.worker.state.sessions.sessions[&key.session]
            .conversation()
            .last_entry_id
            .as_deref(),
        Some("b")
    );
    let full = h
        .worker
        .state
        .services
        .runtime
        .send_command(
            &key.session,
            crate::pi::agent::commands::intent_from_command(json!({"type":"get_entries"})).unwrap(),
        )
        .unwrap();
    let DecodedRecord::Event(appended) = crate::pi::protocol::decode_record(
        json!({"type":"entry_appended","entry":{
        "type":"custom_message","id":"newer","customType":"subagent_control_notice","display":true,"content":"newer observed notification"}}),
    ) else {
        panic!()
    };
    deliver(&mut h, vec![event(&key, generation, *appended)]);
    assert_eq!(
        h.worker.state.sessions.sessions[&key.session]
            .conversation()
            .last_entry_id
            .as_deref(),
        Some("b")
    );
    // The correlated full response precedes the newer observed entry. It removes
    // old b while keeping the unconfirmed notification, and owns the new cursor.
    deliver(
        &mut h,
        vec![response(
            &key,
            generation,
            &full,
            "get_entries",
            true,
            Some(history(json!([first]), "a")),
            None,
        )],
    );
    let state = h.worker.state.sessions.sessions[&key.session].conversation();
    assert_eq!(state.last_entry_id.as_deref(), Some("a"));
    assert_eq!(state.leaf_id.as_deref(), Some("a"));
    let text = state
        .timeline
        .iter()
        .filter_map(|i| match i {
            crate::domain::TimelineItem::Message(m)
            | crate::domain::TimelineItem::HistoryMessage(m) => Some(m.plain_text()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(text, ["original", "newer observed notification"]);
}
