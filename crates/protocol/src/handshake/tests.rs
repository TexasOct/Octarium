use serde_json::json;

use super::*;

fn hello(version: u16) -> Hello {
    Hello {
        version,
        client: ClientIdentity {
            name: "octarium-desktop".to_owned(),
            version: "0.1.0".to_owned(),
        },
        limits: Limits::default(),
        credential: None,
    }
}

fn ready(version: u16, limits: Limits) -> Ready {
    Ready {
        version,
        server: ServerIdentity {
            backend_id: "local".to_owned(),
            epoch: Epoch(7),
        },
        limits,
    }
}

#[test]
fn current_version_is_accepted() {
    assert_eq!(hello(PROTOCOL_VERSION).check(), Ok(()));
    assert_eq!(
        ready(PROTOCOL_VERSION, Limits::default()).check(&Limits::default()),
        Ok(Limits::default())
    );
}

#[test]
fn future_and_past_versions_are_refused() {
    let refusal = hello(PROTOCOL_VERSION + 1).check().expect_err("future");
    assert_eq!(
        refusal.reason,
        RefusalReason::VersionMismatch {
            supported_min: MIN_PROTOCOL_VERSION,
            supported_max: PROTOCOL_VERSION,
            received: PROTOCOL_VERSION + 1,
        }
    );

    let refusal = ready(0, Limits::default())
        .check(&Limits::default())
        .expect_err("past");
    assert!(matches!(
        refusal.reason,
        RefusalReason::VersionMismatch { received: 0, .. }
    ));
}

#[test]
fn invalid_limits_are_refused_as_invalid_request() {
    let mut hello = hello(PROTOCOL_VERSION);
    hello.limits.max_in_flight = 0;
    assert!(matches!(
        hello.check().expect_err("zero limit").reason,
        RefusalReason::InvalidRequest
    ));

    let offer = Limits {
        max_replay_events: 0,
        ..Limits::default()
    };
    assert!(matches!(
        ready(PROTOCOL_VERSION, offer)
            .check(&Limits::default())
            .expect_err("zero limit")
            .reason,
        RefusalReason::InvalidRequest
    ));
}

#[test]
fn ready_returns_the_negotiated_limits() {
    let client = Limits {
        max_in_flight: 4,
        ..Limits::default()
    };
    let server = Limits {
        max_event_backlog: 8,
        ..Limits::default()
    };

    let agreed = ready(PROTOCOL_VERSION, server)
        .check(&client)
        .expect("ready");

    assert_eq!(agreed.max_in_flight, 4);
    assert_eq!(agreed.max_event_backlog, 8);
}

#[test]
fn epoch_travels_as_a_decimal_string() {
    let epoch = Epoch(u128::MAX);
    let encoded = serde_json::to_string(&epoch).expect("serialize");

    assert_eq!(encoded, "\"340282366920938463463374607431768211455\"");
    assert_eq!(
        serde_json::from_str::<Epoch>(&encoded).expect("string"),
        epoch
    );
    assert_eq!(
        serde_json::from_str::<Epoch>("42").expect("integer"),
        Epoch(42)
    );
}

#[test]
fn refusal_keeps_a_stable_wire_shape() {
    let refusal = Refusal {
        reason: RefusalReason::VersionMismatch {
            supported_min: 1,
            supported_max: 1,
            received: 9,
        },
        message: None,
    };

    assert_eq!(
        serde_json::to_value(&refusal).expect("serialize"),
        json!({
            "reason": {
                "code": "version_mismatch",
                "supported_min": 1,
                "supported_max": 1,
                "received": 9,
            }
        })
    );
    assert_eq!(
        serde_json::from_value::<Refusal>(serde_json::to_value(&refusal).expect("value"))
            .expect("roundtrip"),
        refusal
    );
}

#[test]
fn refusal_constructors_cover_the_transport_causes() {
    assert!(matches!(
        Refusal::unauthorized().reason,
        RefusalReason::Unauthorized
    ));
    assert!(matches!(Refusal::busy().reason, RefusalReason::Busy));
    assert!(matches!(
        Refusal::shutting_down().reason,
        RefusalReason::ShuttingDown
    ));
    assert!(Refusal::invalid_request("bad limits").message.is_some());
}
