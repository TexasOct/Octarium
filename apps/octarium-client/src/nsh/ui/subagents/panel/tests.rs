use std::{cell::RefCell, sync::Arc};

use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, element::Root};
use octarium_domain::session::subagents::{SubagentState, observation::*};

use super::*;
use crate::nsh::{
    controller::agent::picker::tests::fixture as snapshot_fixture, model::SessionRow,
};

fn node(run: &str, child: &str) -> ObservationNode {
    ObservationNode {
        identity: ObservationIdentity {
            owner_session_uuid: "owner".into(),
            provider_id: "observer".into(),
            run_id: run.into(),
            node_id: child.into(),
        },
        parent: None,
        kind: ObservationNodeKind::Agent,
        label: "Equal label".into(),
        state: SubagentState::Running,
        mode: None,
        execution: None,
        detached: false,
        workflow_key: None,
        predecessor: None,
        context: None,
        runner: None,
        freshness: Some(ObservationFreshness::Live),
        controls: None,
        started_at: None,
        updated_at: None,
        ended_at: None,
        activity: None,
        host_step: None,
        children: vec![],
    }
}
fn observation() -> ObservationSnapshot {
    let mut parent = node("one", "capture-a");
    parent.children.push(node("nested", "nested"));
    ObservationSnapshot {
        kind: OBSERVATION_KIND.into(),
        inventory_mode: Some("independent-companion".into()),
        version: 1,
        owner_session_uuid: "owner".into(),
        epoch: "capture-epoch".into(),
        revision: 1,
        coverage: ObservationCoverage {
            complete: false,
            modes: vec!["foreground".into()],
            limitations: vec!["External runners not observed".into()],
        },
        roots: vec![parent, node("two", "capture-b")],
        active_executions: 2,
        omitted: ObservationOmitted {
            roots: 3,
            nodes: 4,
            history: 5,
        },
        history_error: None,
    }
}
fn model() -> Model {
    let (service, mut snapshot, _) = snapshot_fixture();
    snapshot.conversation.subagent_observation.snapshot = Some(observation());
    snapshot.conversation.subagent_observation.connected = true;
    let mut model = Model::connecting(1);
    model.service = Some(service);
    model.connected = true;
    model
        .sessions
        .push(SessionRow::from_snapshot(&snapshot, Arc::new(vec![])));
    model
}

thread_local! {
    static STEP: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static MOUNTED: RefCell<Option<(Signal<Model>, Signal<Option<SessionKey>>, Panel)>> = const { RefCell::new(None) };
    static LIFETIME: RefCell<(usize, usize)> = const { RefCell::new((0, 0)) };
}
#[component]
fn Sibling() -> impl IntoElement {
    LIFETIME.with(|counts| counts.borrow_mut().0 += 1);
    cleanup(|| LIFETIME.with(|counts| counts.borrow_mut().1 += 1));
    text("Retained transcript/editor sibling sentinel")
}
#[component]
fn Fixture() -> impl IntoElement {
    let initial = model();
    let selected = signal(Some(initial.sessions[0].key.clone()));
    let model = signal(initial);
    let panel = Panel::bind(model, selected);
    MOUNTED.with(|slot| *slot.borrow_mut() = Some((model, selected, panel)));
    view().child(panel.element()).child(sibling()).child(
        style::action()
            .label("Fixture step")
            .on_press(|| {
                STEP.with(|slot| {
                    let step = slot.borrow_mut().take();
                    if let Some(step) = step {
                        step();
                    }
                })
            })
            .child(text("Fixture step")),
    )
}
fn mount() -> Core<ApproxTextEngine> {
    LIFETIME.with(|counts| *counts.borrow_mut() = (0, 0));
    let mut core = Core::new(
        ApproxTextEngine,
        nsh_core::Size::new(Points(700.0), Points(650.0)),
    );
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<Fixture>(|| ()));
    core
}
fn mounted() -> (Signal<Model>, Signal<Option<SessionKey>>, Panel) {
    MOUNTED.with(|slot| slot.borrow().as_ref().copied().unwrap())
}

fn engine<R: 'static>(
    core: &mut Core<ApproxTextEngine>,
    operation: impl FnOnce() -> R + 'static,
) -> R {
    let batch = core.commit().unwrap();
    let button = batch.items.iter().find_map(|item| match item {
        MountItem::ViewProps { id, props }
            if props.accessibility.label.as_deref() == Some("Fixture step") =>
        {
            Some(*id)
        }
        _ => None,
    });
    let button = button
        .or_else(|| STEP_BUTTON.with(|slot| *slot.borrow()))
        .expect("fixture step");
    STEP_BUTTON.with(|slot| *slot.borrow_mut() = Some(button));
    let result = std::rc::Rc::new(RefCell::new(None));
    let output = result.clone();
    STEP.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || *output.borrow_mut() = Some(operation())))
    });
    assert!(core.component_event(button, EventKind::Press, &EventPayload::None));
    let value = result.borrow_mut().take().unwrap();
    value
}
thread_local! { static STEP_BUTTON: RefCell<Option<nsh_core::NodeId>> = const { RefCell::new(None) }; }

#[test]
fn mounted_snapshot_projection_shared_rows_native_press_preserves_sibling_and_live_disclosure() {
    let mut core = mount();
    let batch = core.commit().unwrap();
    let target = |label: &str| {
        batch
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props
                        .accessibility
                        .label
                        .as_deref()
                        .is_some_and(|value| value.starts_with(label)) =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("named native button mounted")
    };
    STEP_BUTTON.with(|slot| *slot.borrow_mut() = Some(target("Fixture step")));
    assert!(core.component_event(
        target("Toggle subagent"),
        EventKind::Press,
        &EventPayload::None
    ));
    engine(&mut core, || {
        let (model, _, panel) = mounted();
        assert_eq!(panel.rows.get().len(), 2);
        model.update(|model| {
            let snapshot = Arc::make_mut(model.sessions[0].subagents.observed.as_mut().unwrap());
            snapshot.revision += 1;
            snapshot.roots[0].label = "Updated label".into();
            snapshot.roots[0].freshness = Some(ObservationFreshness::LastKnown);
        });
    });
    engine(&mut core, || {
        let (_, _, panel) = mounted();
        assert_eq!(panel.rows.get().len(), 2, "revision preserves collapse");
        assert_eq!(panel.rows.get()[0].label, "Updated label");
        assert!(panel.rows.get()[0].facts.contains("LastKnown"));
        LIFETIME.with(|counts| assert_eq!(*counts.borrow(), (1, 0)));
    });
}

#[test]
fn actual_selected_b_not_composer_pin_a_scope_replacement_and_old_callback_rejected() {
    let mut core = mount();
    let (old, generation) = engine(&mut core, || {
        let (model, selected, panel) = mounted();
        let old = panel.rows.get()[0].identity.clone();
        let generation = panel.disclosure.get().generation;
        let mut b = model.get().sessions[0].clone();
        b.key.session = octarium_domain::SessionId::new("B");
        Arc::make_mut(b.subagents.observed.as_mut().unwrap()).roots[0].label = "B selected".into();
        let key = b.key.clone();
        model.update(|model| model.sessions.push(b));
        selected.set(Some(key));
        (old, generation)
    });
    let old_a = old.clone();
    engine(&mut core, move || {
        let (_, selected, panel) = mounted();
        assert_eq!(panel.rows.get()[0].label, "B selected");
        panel.toggle(&old_a, generation);
        assert!(panel.disclosure.get().collapsed.is_empty());
        selected.set(Some(old_a.scope.session.clone()));
    });
    engine(&mut core, move || {
        let (model, _, panel) = mounted();
        panel.toggle(&old, generation);
        assert!(
            panel.disclosure.get().collapsed.is_empty(),
            "A→B→A cannot revive callback"
        );
        let current = panel.rows.get()[0].identity.clone();
        panel.toggle(&current, panel.disclosure.get().generation);
        assert_eq!(panel.disclosure.get().collapsed.len(), 1);
        model.update(|model| model.sessions[0].incarnation = Some(99));
    });
    engine(&mut core, || {
        let (model, _, panel) = mounted();
        assert!(panel.disclosure.get().collapsed.is_empty());
        model.update(|model| model.service.as_mut().unwrap().epoch += 1);
    });
    engine(&mut core, || {
        assert!(mounted().2.disclosure.get().collapsed.is_empty())
    });
}

#[test]
fn equal_labels_exact_targets_epoch_freshness_shared_policy_and_vanished_keys_pruned() {
    let mut core = mount();
    let (old, generation) = engine(&mut core, || {
        let (model, _, panel) = mounted();
        let rows = panel.rows.get();
        assert_eq!(rows[0].label, rows[2].label);
        assert_ne!(rows[0].identity, rows[2].identity);
        let old = rows[0].identity.clone();
        let generation = panel.disclosure.get().generation;
        panel.toggle(&old, generation);
        model.update(|model| {
            let snapshot = Arc::make_mut(model.sessions[0].subagents.observed.as_mut().unwrap());
            snapshot.epoch = "new-epoch".into();
            snapshot.roots[0].freshness = Some(ObservationFreshness::Disconnected);
        });
        (old, generation)
    });
    engine(&mut core, move || {
        let (model, _, panel) = mounted();
        panel.toggle(&old, generation);
        assert_eq!(
            panel.disclosure.get().collapsed.len(),
            1,
            "old epoch cannot expand"
        );
        let rows = panel.rows.get();
        assert!(rows[0].facts.contains("Disconnected"));
        assert_eq!(rows[0].identity.target.as_ref().unwrap().epoch, "new-epoch");
        model.update(|model| {
            Arc::make_mut(model.sessions[0].subagents.observed.as_mut().unwrap())
                .roots
                .remove(0);
        });
    });
    engine(&mut core, || {
        assert!(mounted().2.disclosure.get().collapsed.is_empty())
    });
}

#[test]
fn absent_empty_disconnected_errors_omissions_and_internal_native_jobs_are_distinct() {
    let mut core = mount();
    engine(&mut core, || {
        let (model, _, _) = mounted();
        model.update(|model| {
            model.connected = false;
            let view = &mut model.sessions[0].subagents;
            view.connected = false;
            view.protocol_error = Some("bad inventory".into());
            view.history_error = Some("history unavailable".into());
            view.status_uncertain = true;
        });
    });
    engine(&mut core, || {
        let (model, _, panel) = mounted();
        let status_text = status(panel.source.get().as_ref());
        for expected in [
            "retained evidence",
            "incomplete",
            "3 roots, 4 nodes, 5 history",
            "bad inventory",
            "history unavailable",
            "uncertain",
        ] {
            assert!(status_text.contains(expected), "{expected}: {status_text}");
        }
        assert_eq!(panel.rows.get().len(), 3);
        model.update(|model| model.sessions[0].subagents.observed = None);
    });
    engine(&mut core, || {
        let (model, _, panel) = mounted();
        let status_text = status(panel.source.get().as_ref());
        assert!(status_text.contains("undiscovered / not observed"));
        assert!(!status_text.contains("0 roots"));
        assert!(panel.rows.get().is_empty());
        model.update(|model| {
            let view = &mut model.sessions[0].subagents;
            let mut snapshot = observation();
            snapshot.roots.clear();
            view.observed = Some(Arc::new(snapshot));
            view.inventory = Some(Arc::new(serde_json::from_value(serde_json::json!({
                "kind": "pi-subagents.async-status-snapshot", "version": 1, "generatedAt": 1.0,
                "caps": {"maxRuns": 10, "maxChildrenPerNode": 10, "maxDepth": 10, "maxStringLength": 100, "maxSerializedBytes": 10000},
                "omitted": {"runs": 8, "children": 9, "byteLimitExceeded": true},
                "runs": [{"id": "internal", "kind": "subagent", "label": "Secret internal job", "state": "running"}]
            })).unwrap()));
        });
    });
    engine(&mut core, || {
        let (_, _, panel) = mounted();
        assert!(
            panel.rows.get().is_empty(),
            "empty independent captures cannot expose native jobs"
        );
        let status_text = status(panel.source.get().as_ref());
        assert!(status_text.contains("Snapshot contains no displayable rows; child count unknown"));
        assert!(status_text.contains("8 runs, 9 children"));
        assert!(!status_text.contains("Secret internal job"));
    });
}

mod reconnect_tests;

mod scope_callbacks;

mod empty_status;
