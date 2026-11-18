use super::*;

#[test]
fn hosts_have_distinct_measurement_identity() {
    assert_eq!(Host::AppKit.name(), "appkit");
    #[cfg(feature = "nsh-gpui")]
    {
        assert_eq!(Host::Gpui.name(), "gpui");
        assert_ne!(Host::AppKit.name(), Host::Gpui.name());
    }
}

#[test]
fn geometry_evidence_keeps_only_a_bounded_tail_without_native_ack_claims() {
    let fixture = fixture::build(1).unwrap();
    let mut state = ProbeState {
        started: Instant::now(),
        driver: Driver::new(1),
        metrics: Metrics::new(
            fixture.stats,
            metrics::ProjectedCounts::default(),
            Instant::now(),
        ),
        scopes: RowScopes::default(),
        expected_rows: 1,
        geometry_changes: 0,
        observations: VecDeque::with_capacity(OBSERVATION_LIMIT),
        content_layout: None,
        engine_size: None,
        baseline: None,
        done: false,
        tearing_down: false,
    };
    for index in 0..OBSERVATION_LIMIT * 3 {
        state.record_geometry(
            "engine_scroll",
            Geometry {
                content: index as f32,
                offset: 0.0,
                viewport: 780.0,
                width: 1180.0,
            },
        );
    }
    assert_eq!(state.observations.len(), OBSERVATION_LIMIT);
    assert_eq!(
        state.observations.front().unwrap().content,
        (OBSERVATION_LIMIT * 2) as f32
    );
    assert_eq!(
        state.observations.back().unwrap().content,
        (OBSERVATION_LIMIT * 3 - 1) as f32
    );
    assert_eq!(state.driver.matched_observations, 0);
}

#[test]
fn virtualized_fixture_requires_partial_scopes_conservation_and_complete_disposal() {
    assert!(!RowScopes::default().mounted(1000));
    assert!(!RowScopes::default().released(1000));
    assert!(!RowScopes::default().mounted(0));
    let mounted = RowScopes {
        live: 8,
        created: 1500,
        disposed: 1492,
    };
    assert!(mounted.mounted(1000));
    assert!(!mounted.mounted(7));
    assert!(
        !RowScopes {
            disposed: 1491,
            ..mounted
        }
        .mounted(1000)
    );
    assert!(!mounted.released(1000));
    let disposed = RowScopes {
        live: 0,
        created: 1500,
        disposed: 1500,
    };
    assert!(disposed.released(1000));
    assert!(
        !RowScopes {
            disposed: 999,
            ..disposed
        }
        .released(1000)
    );
}

#[test]
fn diagnostic_context_exclusively_controls_scroll_without_affecting_normal_follow() {
    let source = include_str!("../../ui/conversation.rs");
    assert!(source.contains("let protocol_controls_scroll = memory_probe.is_some();"));
    assert!(source.contains("let protocol_controls_scroll = false;"));
    assert!(source.contains("if !protocol_controls_scroll"));
    let observe = source.find("probe.observe_scroll(event);").unwrap();
    let follow_update = source[observe..].find("set_follow(").unwrap();
    assert!(source[observe..observe + follow_update].contains("return;"));
}
