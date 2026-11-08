use super::*;

fn zeroed(field: LimitField) -> Limits {
    match field {
        LimitField::ControlFrame => Limits {
            max_control_frame: 0,
            ..Limits::default()
        },
        LimitField::BulkFrame => Limits {
            max_bulk_frame: 0,
            ..Limits::default()
        },
        LimitField::ChunkedBytes => Limits {
            max_chunked_bytes: 0,
            ..Limits::default()
        },
        LimitField::InFlight => Limits {
            max_in_flight: 0,
            ..Limits::default()
        },
        LimitField::EventBacklog => Limits {
            max_event_backlog: 0,
            ..Limits::default()
        },
        LimitField::ReplayEvents => Limits {
            max_replay_events: 0,
            ..Limits::default()
        },
        LimitField::Subscriptions => Limits {
            max_subscriptions: 0,
            ..Limits::default()
        },
        LimitField::RequestHistory => Limits {
            max_request_history: 0,
            ..Limits::default()
        },
    }
}

#[test]
fn defaults_are_the_ceiling_and_validate() {
    assert_eq!(Limits::default(), Limits::CEILING);
    assert_eq!(Limits::default().validate(), Ok(()));
}

#[test]
fn every_zero_field_is_refused() {
    for field in [
        LimitField::ControlFrame,
        LimitField::BulkFrame,
        LimitField::ChunkedBytes,
        LimitField::InFlight,
        LimitField::EventBacklog,
        LimitField::ReplayEvents,
        LimitField::Subscriptions,
        LimitField::RequestHistory,
    ] {
        assert_eq!(zeroed(field).validate(), Err(LimitsError::Zero(field)));
    }
}

#[test]
fn values_above_the_ceiling_are_refused() {
    assert_eq!(
        Limits {
            max_chunked_bytes: MAX_CHUNKED_BYTES as u32 + 1,
            ..Limits::default()
        }
        .validate(),
        Err(LimitsError::AboveCeiling {
            field: LimitField::ChunkedBytes,
            value: MAX_CHUNKED_BYTES + 1,
            ceiling: MAX_CHUNKED_BYTES,
        })
    );
    assert_eq!(
        Limits {
            max_control_frame: MAX_CONTROL_FRAME + 1,
            ..Limits::default()
        }
        .validate(),
        Err(LimitsError::AboveCeiling {
            field: LimitField::ControlFrame,
            value: u64::from(MAX_CONTROL_FRAME) + 1,
            ceiling: u64::from(MAX_CONTROL_FRAME),
        })
    );

    assert_eq!(
        Limits {
            max_in_flight: MAX_IN_FLIGHT.saturating_add(1),
            ..Limits::default()
        }
        .validate(),
        Err(LimitsError::AboveCeiling {
            field: LimitField::InFlight,
            value: u64::from(MAX_IN_FLIGHT) + 1,
            ceiling: u64::from(MAX_IN_FLIGHT),
        })
    );
}

#[test]
fn negotiation_takes_the_field_wise_minimum() {
    let client = Limits {
        max_in_flight: 8,
        max_bulk_frame: 1 << 20,
        max_chunked_bytes: 32 << 20,
        ..Limits::default()
    };
    let server = Limits {
        max_event_backlog: 16,
        max_in_flight: 32,
        ..Limits::default()
    };

    let agreed = negotiate(client, server).expect("negotiate");
    assert_eq!(agreed.max_in_flight, 8);
    assert_eq!(agreed.max_bulk_frame, 1 << 20);
    assert_eq!(agreed.max_chunked_bytes, 32 << 20);
    assert_eq!(agreed.max_event_backlog, 16);
    assert_eq!(agreed.max_control_frame, MAX_CONTROL_FRAME);
}

#[test]
fn negotiation_refuses_an_invalid_offer() {
    assert_eq!(
        negotiate(zeroed(LimitField::InFlight), Limits::default()),
        Err(LimitsError::Zero(LimitField::InFlight))
    );
    assert_eq!(
        negotiate(Limits::default(), zeroed(LimitField::BulkFrame)),
        Err(LimitsError::Zero(LimitField::BulkFrame))
    );
}

#[test]
fn frame_limit_depends_on_the_lane() {
    let limits = Limits::default();
    assert_eq!(limits.frame_limit(ChannelId::CONTROL), MAX_CONTROL_FRAME);
    assert_eq!(limits.frame_limit(ChannelId::new(1)), MAX_BULK_FRAME);
}
