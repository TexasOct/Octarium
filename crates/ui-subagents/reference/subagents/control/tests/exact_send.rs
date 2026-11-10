//! Exact child send, receipt handling and retained draft/steer semantics.
use super::*;

fn receipt(
    source: &mut SessionSource,
    request: &ObservationSteerRequest,
    state: ControlDeliveryState,
    cx: &mut VisualTestContext,
) {
    source.update(cx, |authority| {
        authority
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Control(Some(Box::new(ObservationControlReceipt {
                    kind: "octarium.subagents.control-reply".into(),
                    version: 1,
                    request_id: request.request_id.clone(),
                    target: request.target.clone(),
                    state,
                    reason: None,
                }))),
            )));
    });
}

#[gpui_kit::test]
fn exact_send_keeps_edits_and_parent_draft_and_clears_only_matching_accepted_text(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, resource), cx) = setup(cx);
    let inspection = source.backend.next();
    assert!(matches!(
        inspection.payload,
        Command::InspectSubagentObservation { .. }
    ));
    type_draft(&surface, " original 😀\n", cx);
    cx.update(|_, cx| {
        surface.update(cx, |surface, cx| surface.send_child_steer(cx));
        surface.update(cx, |surface, cx| surface.send_child_steer(cx));
    });
    draw(cx);
    let command = source.backend.next();
    let Command::SteerSubagentObservation { request, .. } = command.payload else {
        panic!("child command only")
    };
    assert_eq!(request.message, " original 😀\n");
    assert_eq!(
        surface
            .read_with(cx, |surface, _| surface
                .agent
                .as_ref()
                .unwrap()
                .request
                .clone())
            .unwrap(),
        request
    );
    command
        .completion
        .complete(Ok(CommandResult::ChildSteeringDispatched {
            lease: source.lease(),
            request: request.clone(),
        }))
        .unwrap();
    for _ in 0..4 {
        source.sessions.drain(cx);
    }
    type_draft(&surface, "edited while pending", cx);
    receipt(&mut source, &request, ControlDeliveryState::Delivered, cx);
    assert_eq!(
        surface.read_with(cx, |surface, cx| surface
            .agent_draft()
            .read(cx)
            .value()
            .to_string()),
        "edited while pending"
    );
    assert_eq!(
        resource.read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "parent draft"
    );
    type_draft(&surface, "exact next", cx);
    cx.update(|_, cx| surface.update(cx, |surface, cx| surface.send_child_steer(cx)));
    draw(cx);
    let next = source.backend.next();
    let Command::SteerSubagentObservation { request: next, .. } = next.payload else {
        panic!()
    };
    assert_ne!(next.request_id, request.request_id);
    receipt(&mut source, &next, ControlDeliveryState::Queued, cx);
    assert!(surface.read_with(cx, |surface, cx| {
        surface.agent_draft().read(cx).value().is_empty()
    }));
}

#[gpui_kit::test]
fn failed_receipt_read_preserves_unknown_original_and_never_reenables_resend(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, resource), cx) = setup(cx);
    let _ = source.backend.next();
    type_draft(&surface, "uncertain original", cx);
    cx.update(|_, cx| surface.update(cx, |surface, cx| surface.send_child_steer(cx)));
    draw(cx);
    let command = source.backend.next();
    let Command::SteerSubagentObservation { request, .. } = command.payload else {
        panic!()
    };
    command
        .completion
        .complete(Ok(CommandResult::ChildSteeringDispatched {
            lease: source.lease(),
            request: request.clone(),
        }))
        .unwrap();
    for _ in 0..4 {
        source.sessions.drain(cx);
    }
    receipt(&mut source, &request, ControlDeliveryState::Unknown, cx);
    cx.update(|_, cx| surface.update(cx, |surface, cx| surface.check_child_receipt(cx)));
    draw(cx);
    let query = source.backend.next();
    assert!(
        matches!(query.payload,Command::SteerSubagentObservation {request:ref actual,..} if actual.receipt_only && actual.request_id==request.request_id)
    );
    source.update(cx, |authority| {
        authority
            .conversation_mut()
            .subagent_observation
            .control_receipts
            .clear()
    });
    query
        .completion
        .complete(Err(octarium_api::BackendError::new(
            octarium_api::ErrorCode::InvalidInput,
            "query target unavailable",
        )))
        .unwrap();
    for _ in 0..4 {
        source.sessions.drain(cx);
    }
    draw(cx);
    surface.read_with(cx, |surface, cx| {
        let agent = surface.agent.as_ref().unwrap();
        assert!(agent.uncertain);
        assert!(!agent.refused);
        assert_eq!(
            agent.request.as_ref().unwrap().request_id,
            request.request_id
        );
        assert_eq!(agent.draft.read(cx).value().as_str(), "uncertain original");
    });
    assert!(resource.read_with(cx, |resource, _| {
        resource.drafts().prompt == "parent draft"
    }));
}

#[gpui_kit::test]
fn terminal_agent_disables_retained_keyboard_input_and_keeps_readable_details(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _resource), cx) = setup(cx);
    type_draft(&surface, "retained draft", cx);
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .subagent_observation
            .snapshot
            .as_mut()
            .unwrap()
            .roots[0]
            .state = SubagentState::Complete;
    });
    draw(cx);
    cx.update(|window, cx| window.input("must not insert", cx));
    draw(cx);
    surface.read_with(cx, |surface, cx| {
        assert!(surface.steer_target().is_none());
        assert!(surface.selected.is_some());
        assert_eq!(
            surface.agent_draft().read(cx).value().as_str(),
            "retained draft"
        );
    });
}

#[gpui_kit::test]
fn inactive_agent_pauses_reads_preserves_draft_and_withdraws_only_inspection(
    cx: &mut TestAppContext,
) {
    let ((surface, source, _resource), cx) = setup(cx);
    let inspection = source.backend.next();
    let Command::InspectSubagentObservation {
        request: reading, ..
    } = inspection.payload
    else {
        panic!()
    };
    type_draft(&surface, "close during send", cx);
    cx.update(|_, cx| surface.update(cx, |surface, cx| surface.send_child_steer(cx)));
    draw(cx);
    let sending = source.backend.next();
    let Command::SteerSubagentObservation {
        request: control, ..
    } = sending.payload
    else {
        panic!()
    };
    surface.update(cx, |surface, cx| surface.set_agent_active(false, cx));
    let cancellation = source.backend.next();
    assert!(
        matches!(cancellation.payload,Command::CancelSubagentInspection {ref request_id,..} if request_id == &reading.request_id)
    );
    surface.read_with(cx, |surface, cx| {
        let agent = surface.agent.as_ref().unwrap();
        assert!(!agent.active);
        assert!(surface._observation.is_none());
        assert!(surface._observation.is_none());
        assert_eq!(agent.request.as_ref().unwrap(), &control);
        assert_eq!(agent.draft.read(cx).value().as_str(), "close during send");
    });
}

#[gpui_kit::test]
fn host_adapter_child_close_reopen_keeps_exact_surface_draft_and_accepted_steer(
    cx: &mut TestAppContext,
) {
    use octarium_ui_framework::{CloseResolution, DockHost, PanelRegistry};

    use crate::{
        BrowserActions, SubagentDockPanel,
        host::{register_agent_kind, register_subagents_kind, subagent_registration},
    };
    let ((surface, mut source, resource), cx) = setup(cx);
    let inspection = source.backend.next();
    let Command::InspectSubagentObservation {
        request: reading, ..
    } = inspection.payload
    else {
        panic!("original child inspection")
    };
    type_draft(&surface, "close while accepted", cx);
    cx.update(|_, cx| surface.update(cx, |surface, cx| surface.send_child_steer(cx)));
    draw(cx);
    let sending = source.backend.next();
    let Command::SteerSubagentObservation {
        request: control, ..
    } = sending.payload
    else {
        panic!("exact child steer")
    };
    sending
        .completion
        .complete(Ok(CommandResult::ChildSteeringDispatched {
            lease: source.lease(),
            request: control.clone(),
        }))
        .unwrap();
    source.sessions.drain(cx);
    let (mut host, panel, registration, captured) = cx.update(|window, cx| {
        let identity = surface.read(cx).host_agent_identity().unwrap().clone();
        let actions = BrowserActions {
            hydrate: Rc::new(|_, _, _| {}),
            place: Rc::new(|_, _, _, _| {}),
            close: Rc::new(|_, _, _| panic!("child close must not close parent surface")),
        };
        let panel = cx.new(|cx| {
            SubagentDockPanel::new(
                source.key.session.clone(),
                surface.clone(),
                actions.clone(),
                None,
                Some((identity.clone(), "worker".into())),
                cx,
            )
        });
        let wrong = cx.new(|cx| {
            SubagentDockPanel::new(
                source.key.session.clone(),
                surface.clone(),
                actions,
                None,
                None,
                cx,
            )
        });
        let mut registry = PanelRegistry::default();
        register_subagents_kind(&mut registry).unwrap();
        register_agent_kind(&mut registry).unwrap();
        assert!(
            subagent_registration(registry.scope(), wrong, "Close".into(), cx).is_err(),
            "overview cannot masquerade as a child surface"
        );
        let registration = subagent_registration(
            registry.scope(),
            panel.clone(),
            "Close child view".into(),
            cx,
        )
        .unwrap();
        assert_eq!(
            registry.encode_key(registration.key()).unwrap(),
            octarium_ui_framework::encode_panel_state(
                &octarium_domain::workspace::WorkspacePanelPayload::Agent {
                    session_id: source.key.session.clone(),
                    identity
                }
            )
        );
        let area = cx.new(|cx| {
            gpui_kit::component::dock::DockArea::new("child-adapter", Some(1), window, cx)
        });
        let mut host = DockHost::from_area(area, registry);
        assert!(host.open(registration.clone(), window, cx).unwrap());
        assert!(!host.open(registration.clone(), window, cx).unwrap());
        assert_eq!(
            host.registry()
                .get(registration.key())
                .unwrap()
                .view()
                .entity_id(),
            panel.entity_id()
        );
        let saved = host.capture(cx);
        let report = host.restore(&saved, |_| Ok(()), window, cx).unwrap();
        assert!(report.rejected.is_empty() && report.admission_errors.is_empty());
        let request = host.request_close(&registration, cx).unwrap();
        assert!(host.resolve_close(&request, CloseResolution::Cancelled, window, cx));
        let captured = host.request_close(&registration, cx).unwrap();
        assert!(host.resolve_close(&captured, CloseResolution::Accepted, window, cx));
        assert!(host.registry().get(registration.key()).is_none());
        (host, panel, registration, captured)
    });
    let cancelled_read = source.backend.next();
    assert!(
        matches!(cancelled_read.payload, Command::CancelSubagentInspection { ref request_id, .. } if request_id == &reading.request_id)
    );
    assert!(
        source.backend.try_next().is_none(),
        "view close has no stop, release or accepted-steer cancellation"
    );
    surface.read_with(cx, |surface, cx| {
        let agent = surface.agent.as_ref().unwrap();
        assert!(!agent.active && surface._observation.is_none());
        assert_eq!(agent.request.as_ref(), Some(&control));
        assert_eq!(
            agent.draft.read(cx).value().as_str(),
            "close while accepted"
        );
    });
    receipt(&mut source, &control, ControlDeliveryState::Delivered, cx);
    cx.update(|window, cx| {
        assert!(host.open(registration.clone(), window, cx).unwrap());
        assert!(!host.resolve_close(&captured, CloseResolution::Accepted, window, cx));
        assert_eq!(
            host.registry()
                .get(registration.key())
                .unwrap()
                .view()
                .entity_id(),
            panel.entity_id()
        );
        surface.update(cx, |surface, cx| surface.set_agent_active(true, cx));
    });
    surface.read_with(cx, |surface, cx| {
        assert_eq!(
            surface
                .agent
                .as_ref()
                .unwrap()
                .receipt
                .as_ref()
                .unwrap()
                .state,
            ControlDeliveryState::Delivered
        );
        assert!(surface.agent_draft().read(cx).value().is_empty());
    });
    assert_eq!(source.resource().entity_id(), resource.entity_id());
    assert_eq!(
        source
            .sessions
            .read()
            .resource(&source.key.session)
            .unwrap()
            .read_with(cx, |resource, _| resource.drafts().prompt.clone()),
        "parent draft"
    );
    while let Some(command) = source.backend.try_next() {
        assert!(
            matches!(
                command.payload,
                Command::InspectSubagentObservation { .. }
                    | Command::CancelSubagentInspection { .. }
            ),
            "reopen has only view-read work: {:?}",
            command.payload
        );
    }
}

#[gpui_kit::test]
fn rework_retired_original_agent_and_title_update_preserve_accepted_steer_and_draft(
    cx: &mut TestAppContext,
) {
    let ((surface, source, resource), cx) = setup(cx);
    let inspection = source.backend.next();
    let Command::InspectSubagentObservation {
        request: reading, ..
    } = inspection.payload
    else {
        panic!("original inspection")
    };
    type_draft(&surface, "original accepted draft", cx);
    cx.update(|_, cx| surface.update(cx, |surface, cx| surface.send_child_steer(cx)));
    draw(cx);
    let sending = source.backend.next();
    let Command::SteerSubagentObservation {
        request: control, ..
    } = sending.payload
    else {
        panic!("original steer")
    };
    sending
        .completion
        .complete(Ok(CommandResult::ChildSteeringDispatched {
            lease: source.lease(),
            request: control.clone(),
        }))
        .unwrap();
    source.sessions.drain(cx);
    let panel = cx.new(|cx| {
        crate::SubagentDockPanel::new(
            source.key.session.clone(),
            surface.clone(),
            crate::BrowserActions {
                hydrate: Rc::new(|_, _, _| {}),
                place: Rc::new(|_, _, _, _| {}),
                close: Rc::new(|_, _, _| {}),
            },
            None,
            Some((
                surface.read(cx).host_agent_identity().unwrap().clone(),
                "original title".into(),
            )),
            cx,
        )
    });
    panel.update(cx, |panel, cx| {
        panel.set_agent_label("human readable renamed title".into(), cx)
    });
    surface.read_with(cx, |surface, cx| {
        let agent = surface.agent.as_ref().unwrap();
        assert_eq!(agent.request.as_ref(), Some(&control));
        assert_eq!(
            agent.draft.read(cx).value().as_str(),
            "original accepted draft"
        );
    });
    surface.update(cx, |surface, cx| surface.retire_presentation(cx));
    let cancellation = source.backend.next();
    assert!(
        matches!(cancellation.payload,Command::CancelSubagentInspection{ref request_id,..} if request_id==&reading.request_id)
    );
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.agent_label(), Some("human readable renamed title"))
    });
    surface.read_with(cx, |surface, cx| {
        let agent = surface.agent.as_ref().unwrap();
        assert!(!agent.active);
        assert!(surface._observation.is_none());
        assert!(surface._observation.is_none());
        assert_eq!(
            agent.request.as_ref(),
            Some(&control),
            "presentation retirement must not revoke or retarget accepted steer"
        );
        assert_eq!(
            surface.resource.entity_id(),
            resource.entity_id(),
            "original resource owner remains exact"
        );
        assert_eq!(
            agent.draft.read(cx).value().as_str(),
            "original accepted draft"
        );
    });
    assert!(
        source.backend.try_next().is_none(),
        "only original inspection withdrawal; no session stop/release or steer cancellation"
    );
}
