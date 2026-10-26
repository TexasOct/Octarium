use serde_json::json;

use super::*;

#[test]
fn standard_session_info_event_distinguishes_clears_and_malformed_values() {
    for raw in [
        json!({"type":"session_info_changed"}),
        json!({"type":"session_info_changed","name":null}),
        json!({"type":"session_info_changed","name":""}),
    ] {
        assert!(
            matches!(decode_record(raw), DecodedRecord::Event(event) if matches!(*event, PiEvent::SessionInfoChanged { .. }))
        );
    }
    for name in [json!(12), json!({}), json!([]), json!(true)] {
        let raw = json!({"type":"session_info_changed","name":name});
        assert!(
            matches!(decode_record(raw.clone()), DecodedRecord::Event(event) if matches!(*event, PiEvent::Unknown(ref value) if value == &raw))
        );
    }
}
