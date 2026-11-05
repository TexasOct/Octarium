use super::*;
use crate::{ChannelId, FrameKind, Limits, decode, decode_payload, encode, encode_payload};

fn id() -> RequestId {
    RequestId::new("local", Epoch(7), 42)
}

#[test]
fn a_result_round_trips_through_its_frame() {
    let result = OperationResult::new(
        id(),
        Outcome::completed(serde_json::json!({"session": "s1"})),
    );
    let frame = encode(
        FrameKind::Result,
        ChannelId::new(3),
        &result,
        &Limits::default(),
    )
    .expect("encode");

    let (header, decoded) = decode::<OperationResult>(&frame, &Limits::default()).expect("decode");

    assert_eq!(header.kind, FrameKind::Result);
    assert_eq!(header.channel, ChannelId::new(3));
    assert_eq!(decoded, result);
}

#[test]
fn outcomes_use_explicit_status_tags() {
    let failed = Outcome::failed(ErrorBody::new("unsupported", "no such operation"));
    let wire = serde_json::to_value(&failed).expect("serialize");
    assert_eq!(wire["status"], "failed");
    assert_eq!(wire["error"]["code"], "unsupported");

    let unknown = Outcome::unknown("host_restart");
    assert_eq!(
        serde_json::to_value(&unknown).expect("serialize")["status"],
        "unknown"
    );
    assert!(unknown.may_have_side_effects());
    assert!(!Outcome::Cancelled.may_have_side_effects());
    assert!(!Outcome::completed(serde_json::json!(null)).may_have_side_effects());
}

#[test]
fn an_id_keeps_its_epoch_as_a_decimal_string() {
    let wire = serde_json::to_value(id()).expect("serialize");
    assert_eq!(
        wire,
        serde_json::json!({"backend": "local", "epoch": "7", "sequence": 42})
    );
}

#[test]
fn an_id_round_trips_at_the_epoch_ceiling() {
    let edge = RequestId::new("local", Epoch(u128::MAX), u64::MAX);
    let wire = serde_json::to_vec(&edge).expect("serialize");
    assert_eq!(
        serde_json::from_slice::<RequestId>(&wire).expect("deserialize"),
        edge
    );
}

#[test]
fn operation_names_reject_values_that_cannot_route() {
    assert!(matches!(OperationName::new(""), Err(NameError::Empty)));
    assert!(matches!(
        OperationName::new(&"a".repeat(OperationName::MAX_LENGTH + 1)),
        Err(NameError::TooLong(65))
    ));
    assert!(matches!(
        OperationName::new("Session.Submit"),
        Err(NameError::InvalidCharacter('S'))
    ));
    assert!(matches!(
        OperationName::new("session submit"),
        Err(NameError::InvalidCharacter(' '))
    ));
    assert_eq!(
        OperationName::new("session.submit")
            .expect("valid")
            .as_str(),
        "session.submit"
    );
}

#[test]
fn an_unknown_field_from_a_newer_peer_is_tolerated() {
    let mut wire =
        serde_json::to_value(OperationResult::new(id(), Outcome::Cancelled)).expect("serialize");
    wire["trace"] = serde_json::json!("abc");

    let decoded: OperationResult = serde_json::from_value(wire).expect("decode");
    assert_eq!(decoded.outcome, Outcome::Cancelled);
}

#[test]
fn a_cancel_names_only_the_operation() {
    let cancel = CancelRequest::new(id());
    let payload = serde_json::to_vec(&cancel).expect("serialize");
    let frame = encode_payload(
        FrameKind::Cancel,
        ChannelId::CONTROL,
        &payload,
        &Limits::default(),
    )
    .expect("encode");

    let (header, payload) = decode_payload(&frame, &Limits::default()).expect("decode");
    assert_eq!(header.kind, FrameKind::Cancel);
    assert_eq!(
        serde_json::from_slice::<CancelRequest>(payload).expect("deserialize"),
        cancel
    );
}
