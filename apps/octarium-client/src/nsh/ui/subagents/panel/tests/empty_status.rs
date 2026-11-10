use super::*;

#[test]
fn empty_observation_copy_reports_snapshot_bounds_not_live_global_zero() {
    let mut core = mount();
    engine(&mut core, || {
        let (model, _, _) = mounted();
        model.update(|model| model.sessions[0].subagents.observed = None);
    });
    engine(&mut core, || {
        let (model, _, panel) = mounted();
        let copy = status(panel.source.get().as_ref());
        assert!(copy.contains("undiscovered / not observed"));
        assert!(!copy.contains("empty"));
        model.update(|model| {
            let mut snapshot = observation();
            snapshot.roots.clear();
            snapshot.coverage.complete = true;
            snapshot.coverage.limitations.clear();
            snapshot.omitted = ObservationOmitted {
                roots: 0,
                nodes: 0,
                history: 0,
            };
            snapshot.active_executions = 0;
            model.sessions[0].subagents.observed = Some(Arc::new(snapshot));
        });
    });
    engine(&mut core, || {
        let (model, _, panel) = mounted();
        let copy = status(panel.source.get().as_ref());
        assert!(copy.contains("Observed snapshot contains no capture rows"));
        assert!(copy.contains("Observation omitted: 0 roots, 0 nodes"));
        assert!(!copy.contains("no captured child conversations"));
        model.update(|model| {
            let snapshot = Arc::make_mut(model.sessions[0].subagents.observed.as_mut().unwrap());
            snapshot.coverage.complete = false;
            snapshot.omitted.roots = 3;
            snapshot.omitted.nodes = 4;
        });
    });
    engine(&mut core, || {
        let (model, _, panel) = mounted();
        let copy = status(panel.source.get().as_ref());
        assert!(copy.contains("Snapshot contains no displayable rows; child count unknown"));
        assert!(copy.contains("coverage incomplete"));
        assert!(copy.contains("3 roots, 4 nodes"));
        assert!(!copy.contains("Known empty"));
        assert!(!copy.contains("no captured child conversations"));
        model.update(|model| {
            model.connected = false;
            model.sessions[0].subagents.connected = false;
        });
    });
    engine(&mut core, || {
        let (model, _, panel) = mounted();
        let copy = status(panel.source.get().as_ref());
        assert!(copy.contains("disconnected"));
        assert!(copy.contains("retained evidence"));
        assert!(copy.contains("child count unknown"));
        assert!(!copy.contains("Known empty"));
        assert!(!copy.contains("live zero"));
        model.update(|model| {
            let view = &mut model.sessions[0].subagents;
            view.observed = Some(Arc::new(observation()));
            view.protocol_error = Some("inventory broken".into());
            view.history_error = Some("history broken".into());
        });
    });
    engine(&mut core, || {
        let (_, _, panel) = mounted();
        assert_eq!(panel.rows.get().len(), 3);
        let copy = status(panel.source.get().as_ref());
        for expected in [
            "retained evidence",
            "coverage incomplete",
            "3 roots, 4 nodes, 5 history",
            "inventory broken",
            "history broken",
        ] {
            assert!(
                copy.contains(expected),
                "missing simultaneous fact {expected}: {copy}"
            );
        }
        assert!(!copy.contains("no displayable rows"));
    });
}
