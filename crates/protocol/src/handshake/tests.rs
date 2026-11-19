use serde_json::json;

use super::*;

fn hello(version: u16) -> Hello {
    Hello {
        version,
        wire_schema_min: 8,
        wire_schema_max: 8,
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
        wire_schema_min: 8,
        wire_schema_max: 8,
        server: ServerIdentity {
            backend_id: "local".to_owned(),
            epoch: Epoch(7),
            hostname: None,
        },
        limits,
    }
}

#[test]
fn optional_hostname_is_additive_display_metadata() {
    let mut value = serde_json::to_value(ready(PROTOCOL_VERSION, Limits::default())).unwrap();
    assert!(value["server"].get("hostname").is_none());
    let legacy: Ready = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(legacy.server.hostname, None);
    value["server"]["hostname"] = json!("工作机");
    value["server"]["future_display_field"] = json!(true);
    let current: Ready = serde_json::from_value(value).unwrap();
    assert_eq!(current.server.hostname.as_deref(), Some("工作机"));
    assert!(current.check(&Limits::default()).is_ok());
    assert_eq!(current.server.backend_id, legacy.server.backend_id);
    assert_eq!(current.server.epoch, legacy.server.epoch);
}

#[test]
fn hostname_is_bounded_complete_utf8_without_controls() {
    for name in [
        "".into(),
        " host".into(),
        "host\n".into(),
        "a".repeat(256),
        "机".repeat(86),
    ] {
        let mut offer = ready(PROTOCOL_VERSION, Limits::default());
        offer.server.hostname = Some(name);
        assert_eq!(
            offer.check(&Limits::default()).unwrap_err().reason,
            RefusalReason::InvalidRequest
        );
    }
    for name in ["a".repeat(255), "机".repeat(85)] {
        let mut offer = ready(PROTOCOL_VERSION, Limits::default());
        offer.server.hostname = Some(name);
        assert!(offer.check(&Limits::default()).is_ok());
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
fn previous_protocol_is_refused_on_both_handshake_sides() {
    let previous = PROTOCOL_VERSION - 1;
    for refusal in [
        hello(previous).check().expect_err("legacy hello"),
        ready(previous, Limits::default())
            .check(&Limits::default())
            .expect_err("legacy ready"),
    ] {
        assert_eq!(
            refusal.reason,
            RefusalReason::VersionMismatch {
                supported_min: crate::MIN_PROTOCOL_VERSION,
                supported_max: PROTOCOL_VERSION,
                received: previous,
            }
        );
    }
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
fn wire_schema_negotiation_picks_the_highest_common_version() {
    let mut server = ready(PROTOCOL_VERSION, Limits::default());
    server.wire_schema_min = 8;
    server.wire_schema_max = 9;

    assert_eq!(
        server.negotiate_wire_schema(WireSchemaRange::new(8, 8)),
        Ok(8)
    );
    assert_eq!(
        server.negotiate_wire_schema(WireSchemaRange::new(8, 10)),
        Ok(9)
    );

    let refusal = server
        .negotiate_wire_schema(WireSchemaRange::new(10, 10))
        .expect_err("disjoint ranges");
    assert_eq!(
        refusal.wire_schema.expect("structured detail"),
        WireSchemaRefusal::new(WireSchemaRange::new(8, 9), WireSchemaRange::new(10, 10))
    );
}

#[test]
fn inverted_wire_schema_ranges_are_invalid_requests() {
    let mut greeting = hello(PROTOCOL_VERSION);
    greeting.wire_schema_min = 9;
    greeting.wire_schema_max = 8;

    assert!(matches!(
        greeting.check().expect_err("inverted range").reason,
        RefusalReason::InvalidRequest
    ));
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
        wire_schema: None,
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
