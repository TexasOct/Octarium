use super::*;

#[test]
fn reconnect_capture_selection_and_order_are_exactly_shared_policy() {
    let mut core = mount();
    engine(&mut core, || {
        let (model, _, _) = mounted();
        model.update(|model| {
            let snapshot = Arc::make_mut(model.sessions[0].subagents.observed.as_mut().unwrap());
            let mut replacement = snapshot.roots[0].clone();
            replacement.identity.node_id = "replacement-capture".into();
            snapshot.roots[0].freshness = Some(ObservationFreshness::Disconnected);
            snapshot.roots.push(replacement);
        });
    });
    engine(&mut core, || {
        let (_, _, panel) = mounted();
        let source = panel.source.get().unwrap();
        let shared = inventory_rows(
            source.view.inventory.as_deref(),
            source.view.observed.as_deref(),
            &HashSet::new(),
        );
        let actual = panel.rows.get();
        assert_eq!(actual.len(), shared.len());
        for (actual, expected) in actual.iter().zip(shared) {
            assert_eq!(actual.identity.key, expected.key);
            assert_eq!(actual.identity.target, expected.observation);
        }
        assert_eq!(
            actual[0].identity.target.as_ref().unwrap().identity.node_id,
            "replacement-capture"
        );
    });
}

#[test]
fn service_and_incarnation_replacement_reject_exact_old_disclosure_callback() {
    for incarnation in [false, true] {
        let mut core = mount();
        let (old, generation) = engine(&mut core, move || {
            let (model, _, panel) = mounted();
            let old = panel.rows.get()[0].identity.clone();
            let generation = panel.disclosure.get().generation;
            panel.toggle(&old, generation);
            model.update(|model| {
                if incarnation {
                    model.sessions[0].incarnation = Some(99);
                } else {
                    model.service.as_mut().unwrap().epoch += 1;
                }
            });
            (old, generation)
        });
        engine(&mut core, move || {
            let (_, _, panel) = mounted();
            assert!(panel.disclosure.get().collapsed.is_empty());
            panel.toggle(&old, generation);
            assert!(panel.disclosure.get().collapsed.is_empty());
        });
    }
}
