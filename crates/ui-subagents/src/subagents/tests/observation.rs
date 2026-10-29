use std::{cell::RefCell, rc::Rc};

use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use minipi_domain::session::subagents::{
    SubagentEvent, SubagentInspectionRequest, SubagentInspectionTarget,
    observation::{ObservationEvent, ObservationInspectRequest, ObservationInspection},
};
use serde_json::json;

use super::support::{draw, setup, snapshot};
use crate::pi::protocol::PiEvent;

#[gpui_kit::test]
fn observed_buttons_query_exact_same_name_runs_and_preserve_source_on_disconnect(
    cx: &mut TestAppContext,
) {
    let (surface, mut source, legacy, cx) = setup(cx);
    let captured = Rc::new(RefCell::new(Vec::<ObservationInspectRequest>::new()));
    let sent = captured.clone();
    surface.update(cx, |surface, _| {
        surface.sink = Rc::new(move |_, target, limit, _| {
            let SubagentInspectionTarget::Observation(target) = target else {
                panic!("observed target")
            };
            let request = ObservationInspectRequest {
                request_id: format!("observed-{}", sent.borrow().len()),
                target: target.clone(),
                limit,
            };
            sent.borrow_mut().push(request.clone());
            Ok(SubagentInspectionRequest::Observation(request))
        })
    });
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(Some(Box::new(snapshot("epoch-a", 1)))),
            )));
    });
    draw(cx);
    let rows = surface.read_with(cx, |surface, _| surface.rows(&Default::default()));
    assert_eq!(
        rows.len(),
        2,
        "new feed supersedes legacy tree and folds only wrappers"
    );
    assert_eq!(rows[0].label, rows[1].label);
    assert_ne!(rows[0].key, rows[1].key);
    cx.update(|window, cx| window.click(format!("sa-node-{}", rows[0].key), cx));
    draw(cx);
    cx.update(|window, cx| window.click(format!("sa-node-{}", rows[1].key), cx));
    draw(cx);
    let requests = captured.borrow().clone();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].target.identity.run_id, "run-a");
    assert_eq!(requests[1].target.identity.run_id, "run-b");
    assert_eq!(requests[1].target.identity.node_id, "child:0");
    let emit = |request: &ObservationInspectRequest| {
        let reply = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
            "task":"  exact task 😀\n", "messages":[], "finalOutput":"  exact output\n", "fields":{"task":"available","transcript":"unavailable","output":"available"},
            "fieldErrors":{"transcript":"record missing"},"truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},"future":{"keep":true}});
        let source = format!("  {reply}\n");
        ObservationInspection {
            history: None,
            reply: serde_json::from_str(&source).unwrap(),
            source,
        }
    };
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(emit(&requests[0])))),
            )));
    });
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| surface.reply.is_none()));
    cx.update(|window, _| {
        for id in ["subagents-transcript", "subagents-output", "subagents-raw"] {
            assert!(window.try_find(id).is_none());
        }
    });
    let current = emit(&requests[1]);
    let raw = current.source.clone();
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(current))),
            )));
    });
    draw(cx);
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "  exact task 😀\n"
    );
    assert_eq!(
        surface.read_with(cx, |surface, _| surface
            .observed_reply
            .as_ref()
            .unwrap()
            .reply
            .final_output
            .clone()),
        Some("  exact output\n".into())
    );
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(None),
            )));
    });
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| surface.available()
        && !surface.observation_connected
        && surface.stale));
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "  exact task 😀\n"
    );
    assert_eq!(
        surface.read_with(cx, |surface, _| surface
            .observed_reply
            .as_ref()
            .unwrap()
            .source
            .clone()),
        raw
    );
    assert_eq!(
        captured.borrow().len(),
        2,
        "updates, retraction and copying do not query"
    );
    assert!(legacy.borrow().is_empty());
}

#[gpui_kit::test]
fn epoch_replacement_preserves_selection_but_refresh_uses_new_target(cx: &mut TestAppContext) {
    let (surface, mut source, _, cx) = setup(cx);
    let captured = Rc::new(RefCell::new(Vec::<ObservationInspectRequest>::new()));
    let sent = captured.clone();
    surface.update(cx, |surface, _| {
        surface.sink = Rc::new(move |_, target, limit, _| {
            let SubagentInspectionTarget::Observation(target) = target else {
                panic!("observation")
            };
            let request = ObservationInspectRequest {
                request_id: format!("epoch-{}", sent.borrow().len()),
                target: target.clone(),
                limit,
            };
            sent.borrow_mut().push(request.clone());
            Ok(SubagentInspectionRequest::Observation(request))
        })
    });
    for (index, epoch) in ["epoch-a", "epoch-b"].into_iter().enumerate() {
        source.update(cx, |resource| {
            resource
                .conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Snapshot(Some(Box::new(snapshot(epoch, 1)))),
                )));
        });
        draw(cx);
        if index == 0 {
            let row =
                surface.read_with(cx, |surface, _| surface.rows(&Default::default()).remove(0));
            cx.update(|window, cx| window.click(format!("sa-node-{}", row.key), cx));
            draw(cx);
        }
    }
    assert!(
        surface.read_with(cx, |surface, _| surface.selected.is_some()
            && surface.request.is_none()
            && surface.stale)
    );
    assert_eq!(captured.borrow().len(), 1);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert_eq!(captured.borrow().len(), 2);
    assert_eq!(captured.borrow()[1].target.epoch, "epoch-b");
}

#[gpui_kit::test]
fn dormant_saved_details_copy_task_and_retain_output_without_any_query(cx: &mut TestAppContext) {
    use minipi_domain::session::subagents::observation::{
        ObservationFreshness, ObservationSavedDetail, RetainedObservation,
    };
    let (surface, mut source, requests, cx) = setup(cx);
    let mut saved = snapshot("history:old-epoch", 9);
    saved.active_executions = 0;
    fn mark(nodes: &mut [minipi_domain::session::subagents::observation::ObservationNode]) {
        for node in nodes {
            node.freshness = Some(ObservationFreshness::LastKnown);
            mark(&mut node.children);
        }
    }
    mark(&mut saved.roots);
    let detail = ObservationSavedDetail {
        identity: saved.roots[0].children[0].identity.clone(),
        task: Some(" exact historical task\n".into()),
        task_truncated: true,
        final_output: Some(" historical output\n".into()),
        output_truncated: true,
        source: "{\"saved\":\"bounded evidence\"}".into(),
    };
    let mut history = RetainedObservation::default();
    history.snapshot = Some(saved);
    history.saved_details.push(detail);
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .subagent_observation
            .restore(history);
    });
    draw(cx);
    let row = surface.read_with(cx, |surface, _| surface.rows(&Default::default()).remove(0));
    cx.update(|window, cx| window.click(format!("sa-node-{}", row.key), cx));
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| !surface.loading
        && surface.stale
        && surface.request.is_none()));
    cx.update(|window, cx| window.click("sa-copy", cx));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        " exact historical task\n"
    );
    assert_eq!(
        surface.read_with(cx, |surface, _| surface
            .observed_reply
            .as_ref()
            .unwrap()
            .reply
            .final_output
            .clone()),
        Some(" historical output\n".into())
    );
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert!(requests.borrow().is_empty());
    assert!(surface.read_with(cx, |surface, _| {
        surface
            .observed_reply
            .as_ref()
            .unwrap()
            .reply
            .truncated
            .final_output
    }));
}

#[gpui_kit::test]
fn child_runtime_metadata_is_available_before_history_hydration(cx: &mut TestAppContext) {
    let (surface, _, _, cx) = setup(cx);
    let reply=ObservationInspection { history:None, source:String::new(), reply:serde_json::from_value(json!({
        "kind":"minipi.subagents.inspect-reply","version":1,"requestId":"metadata","revision":1,
        "target":{"ownerSessionUuid":"surface-owner","providerId":"pi-subagents","runId":"run","nodeId":"node","epoch":"epoch"},
        "messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
        "stream":{"attempt":"attempt","sequence":1,"sessionId":"child","messages":[],"metadata":{"model":"child-model","provider":"child-provider","thinking":"xhigh","contextTokens":1234}}
    })).unwrap() };
    let adapted = super::super::model::adapt_inspection(&reply);
    surface.update(cx, |surface, _| {
        surface.set_observed_reply(Some(reply));
        // Production intake adopts the normalized compatibility reply after the
        // observed one; this must not erase the just-received runtime metadata.
        surface.replace_reply(Some(adapted));
    });
    surface.read_with(cx, |surface, _| {
        assert_eq!(
            surface.child_observables.model.as_deref(),
            Some("child-model")
        );
        assert_eq!(
            surface.child_observables.provider.as_deref(),
            Some("child-provider")
        );
        assert_eq!(surface.child_observables.thinking.as_deref(), Some("xhigh"));
        assert_eq!(surface.child_observables.context_tokens, Some(1234));
    });
    surface.update(cx, |surface, _| {
        surface.replace_reply(None);
        surface.set_observed_reply(None);
    });
    surface.read_with(cx, |surface, _| {
        assert_eq!(
            surface.child_observables,
            super::super::model::ChildObservables::default(),
            "metadata cannot leak to the next child"
        )
    });
}
