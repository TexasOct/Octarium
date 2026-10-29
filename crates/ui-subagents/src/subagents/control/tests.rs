use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui_kit::{TestAppContext, VisualTestContext, Window, test::TestWindowExt as _};
use minipi_api::{
    BackendId, Command, CommandResult, SessionKey, WorkspaceKey, snapshots::OpeningSnapshot,
};
use minipi_domain::session::{
    DraftMode,
    subagents::{SubagentEvent, observation::ObservationEvent},
};
use minipi_ui_sessions::{SessionObservation, SessionsHandle};
use serde_json::json;

use super::*;
use crate::{pi::protocol::PiEvent, test_support::backend::ControlledBackend};

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

/// Live generation the fixture publishes for the opened session. Inspection and
/// steering admission require an observed runtime generation.
const GENERATION: u64 = 41;

/// One session projection owned by the controlled Backend fixture.
///
/// Mutations go to the authority-owned resource and are published as the exact
/// `SessionSnapshot` the real `SessionsHandle` intake adopts.
struct SessionSource {
    backend: Arc<ControlledBackend>,
    sessions: SessionsHandle,
    authority: minipi_backend::sessions::SessionResource,
    key: SessionKey,
}

impl SessionSource {
    fn open(id: SessionId, window: &mut Window, cx: &mut impl gpui_kit::AppContext) -> Self {
        let backend_id = BackendId::parse("agent-owner").unwrap();
        let workspace = WorkspaceKey {
            backend: backend_id,
            workspace: minipi_domain::workspace::WorkspaceId::parse("agent-workspace").unwrap(),
        };
        let backend = ControlledBackend::for_workspace(16, workspace.clone());
        let sessions = SessionsHandle::from_backend(backend.handle(), workspace.clone(), None)
            .expect("controlled backend scope");
        let key = SessionKey {
            workspace,
            session: id.clone(),
        };
        let mut summary = crate::test_support::pi::session_summary(&id.0);
        summary.runtime_state = crate::domain::RuntimeState::Idle;
        sessions.open_retained_initialized(summary.clone(), None, window, cx);
        backend.complete_open();
        let source = Self {
            backend,
            sessions,
            authority: minipi_backend::sessions::SessionResource::new(summary),
            key,
        };
        source.publish(cx);
        source
    }

    fn resource(&self) -> SessionObservation {
        self.sessions
            .read()
            .resource(&self.key.session)
            .expect("the session is retained")
    }

    fn lease(&self) -> minipi_api::identity::RuntimeLease {
        minipi_api::identity::RuntimeLease {
            service: self.backend.service().clone(),
            session: self.key.clone(),
            generation: GENERATION,
        }
    }

    /// Applies one authority-owned mutation, then publishes the resulting
    /// projection so the retained surface observes it.
    fn update<C: gpui_kit::AppContext>(
        &mut self,
        cx: &mut C,
        apply: impl FnOnce(&mut minipi_backend::sessions::SessionResource),
    ) {
        apply(&mut self.authority);
        self.publish(cx);
    }

    fn publish(&self, cx: &mut impl gpui_kit::AppContext) {
        self.publish_generation(GENERATION, cx);
    }

    fn publish_generation(&self, generation: u64, cx: &mut impl gpui_kit::AppContext) {
        let mut snapshot = minipi_backend::backend::session_snapshot(
            &self.authority,
            &self.key,
            self.backend.service(),
            Some(OpeningSnapshot {
                incarnation: 1,
                history_loading: false,
                history_error: None,
                source_revision: 0,
            }),
            None,
            None,
            false,
        );
        snapshot.generation = Some(generation);
        self.backend.publish_session(snapshot);
        self.sessions.drain(cx);
    }
}

fn setup(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    setup_with_owner(cx, "agent-owner".into())
}

// Protocol fixtures expose explicit test controls separately from the production panel.
struct ControlFixture {
    panel: Entity<crate::SubagentDockPanel>,
    surface: Entity<SubagentsSurface>,
}
impl gpui_kit::Render for ControlFixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        div()
            .v_flex()
            .size_full()
            .child(
                self.surface
                    .update(cx, |surface, cx| surface.render_agent_toolbar(cx)),
            )
            .child(div().flex_1().min_h_0().child(self.panel.clone()))
    }
}

fn setup_with_owner(cx: &mut TestAppContext, owner: String) -> (Fixture, &mut VisualTestContext) {
    setup_panel(cx, owner, true)
}

fn setup_panel(
    cx: &mut TestAppContext,
    owner: String,
    controls: bool,
) -> (Fixture, &mut VisualTestContext) {
    crate::test_support::app::init_themed_app(cx);
    let capture = Rc::new(RefCell::new(None));
    let saved = capture.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let id = SessionId::new(owner);
        let mut source = SessionSource::open(id.clone(), window, cx);
        let identity: ObservationIdentity = serde_json::from_value(json!({"ownerSessionUuid":id.0,"providerId":"pi-subagents","runId":"opaque run","nodeId":"child:0"})).unwrap();
        let snapshot = serde_json::from_value(json!({"kind":"minipi.subagents.snapshot","version":1,"ownerSessionUuid":id.0,"epoch":"epoch","revision":1,
            "coverage":{"complete":false,"modes":[],"limitations":[]},"roots":[{"identity":identity,"kind":"agent","label":"worker","state":"running","freshness":"live","controls":{"steer":true},"children":[]}],
            "activeExecutions":1,"omitted":{"roots":0,"nodes":0,"history":0}})).unwrap();
        source.update(cx, |resource| {
            resource
                .conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Snapshot(Some(Box::new(snapshot))),
                )));
        });
        let resource = source.resource();
        assert_eq!(resource.read_with(cx, |resource, _| resource.runtime_generation()), Some(GENERATION), "controlled projection must retain runtime generation");
        source.sessions.set_draft(&id, DraftMode::Prompt, "parent draft".into(), cx).unwrap();
        let surface = cx.new(|cx| {
            SubagentsSurface::new_agent(
                id,
                resource.clone(),
                source.sessions.downgrade(),
                identity,
                window,
                cx,
            )
        });
        surface.update(cx, |surface, cx| surface.set_agent_active(true, cx));
        assert!(surface.read(cx).loading, "initial inspection: {:?}, connected={}, selected={}", surface.read(cx).failure, surface.read(cx).observation_connected, surface.read(cx).selected.is_some());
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
                Some((surface.read(cx).host_agent_identity().unwrap().clone(), "A long worker task ".repeat(20))),
                cx,
            )
        });
        *saved.borrow_mut() = Some((surface.clone(), source, resource));
        let view: gpui_kit::AnyView = if controls {
            cx.new(|_| ControlFixture { panel, surface }).into()
        } else {
            panel.into()
        };
        gpui_kit::component::Root::new(view, window, cx)
    });
    let fixture = capture.borrow_mut().take().unwrap();
    draw(cx);
    (fixture, cx)
}

type Fixture = (Entity<SubagentsSurface>, SessionSource, SessionObservation);

/// Retain real child output, then retract observation without READY. Every
/// lifecycle test below uses the production controller and mounted toolbar.
fn disconnect_refresh_fixture(
    surface: &Entity<SubagentsSurface>,
    source: &mut SessionSource,
    cx: &mut VisualTestContext,
) -> ObservationSnapshot {
    let initial = source.backend.next();
    let Command::InspectSubagentObservation { lease, request } = initial.payload else {
        panic!("initial detail")
    };
    initial
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease,
            request: request.clone(),
        }))
        .unwrap();
    source.sessions.drain(cx);
    let mut recovered = source
        .authority
        .conversation()
        .subagent_observation
        .snapshot
        .clone()
        .unwrap();
    recovered.revision += 1;
    let raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[],"finalOutput":"retained child output","fields":{"task":"absent","transcript":"absent","output":"available"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}});
    let reply = ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(reply))),
            )));
    });
    draw(cx);
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(None),
            )));
    });
    draw(cx);
    let cancel = source.backend.next();
    assert!(matches!(
        cancel.payload,
        Command::CancelSubagentInspection { .. }
    ));
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.loading || s.refresh_pending()));
    assert!(source.backend.try_next().is_none());
    recovered
}

fn focus_refresh(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.blur(cx);
        window.render_frame(cx);
        for _ in 0..24 {
            if window.find("sa-refresh").focused() == Some(true) {
                return;
            }
            window.focus_next(cx);
            window.render_frame(cx);
        }
        assert_eq!(
            window.find("sa-refresh").focused(),
            Some(true),
            "Refresh must support keyboard focus"
        );
    });
}

fn assert_retained_copy(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.click("sa-copy", cx);
        assert!(
            cx.read_from_clipboard()
                .unwrap()
                .text()
                .unwrap()
                .contains("retained child output")
        );
    });
}

#[gpui_kit::test]
fn refresh_lifecycle_duplicate_pointer_enter_refusal_and_retry(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    disconnect_refresh_fixture(&surface, &mut source, cx);
    focus_refresh(cx);
    let bounds = cx.update(|window, _| {
        (
            window.find("sa-refresh").bounds(),
            window.find("sa-copy").bounds(),
        )
    });
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert!(surface.read_with(cx, |s, _| s.refresh_pending()));
    let original = source.backend.next();
    assert!(matches!(
        original.payload,
        Command::RefreshSubagentObservation { .. }
    ));
    let original_id = surface.read_with(cx, |s, _| {
        s.agent
            .as_ref()
            .unwrap()
            .refresh
            .as_ref()
            .unwrap()
            .receipt
            .request_id()
            .clone()
    });
    cx.update(|window, cx| {
        assert_eq!(window.find("sa-refresh").bounds(), bounds.0);
        assert_eq!(window.find("sa-copy").bounds(), bounds.1);
        window.click("sa-refresh", cx);
        window.press("enter", cx);
        window.press("enter", cx);
    });
    draw(cx);
    assert!(
        source.backend.try_next().is_none(),
        "pending pointer/Enter must consume no discovery slots"
    );
    assert_retained_copy(cx);
    original
        .completion
        .complete(Err(minipi_api::BackendError::new(
            minipi_api::ErrorCode::Unsupported,
            "Refresh refused by extension",
        )))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    cx.update(|window, _| {
        assert!(
            window
                .find("agent-error")
                .label()
                .unwrap()
                .contains("Refresh refused by extension")
        )
    });
    assert_retained_copy(cx);
    focus_refresh(cx);
    cx.update(|window, cx| window.press("enter", cx));
    draw(cx);
    let retry = source.backend.next();
    assert!(matches!(
        retry.payload,
        Command::RefreshSubagentObservation { .. }
    ));
    surface.read_with(cx, |s, _| {
        let refresh = s.agent.as_ref().unwrap().refresh.as_ref().unwrap();
        assert!(refresh.pending);
        assert!(refresh.error.is_none());
        assert_ne!(refresh.receipt.request_id(), &original_id);
    });
}

#[gpui_kit::test]
fn refresh_lifecycle_backend_expiry_is_child_visible_and_retry_is_explicit(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    cx.executor().advance_clock(Duration::from_secs(10));
    original
        .completion
        .complete(Err(minipi_api::BackendError::new(
            minipi_api::ErrorCode::DeadlineExceeded,
            "Observation refresh deadline exceeded",
        )))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    cx.update(|window, _| {
        assert!(
            window
                .find("agent-error")
                .label()
                .unwrap()
                .contains("deadline exceeded")
        )
    });
    assert_retained_copy(cx);
    cx.executor().advance_clock(Duration::from_secs(60));
    draw(cx);
    assert!(
        source.backend.try_next().is_none(),
        "terminal timeout cannot schedule retry"
    );
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert!(matches!(
        source.backend.next().payload,
        Command::RefreshSubagentObservation { .. }
    ));
    assert!(surface.read_with(cx, |s, _| s.refresh_pending()));
}

fn successful_refresh_order(cx: &mut TestAppContext, snapshot_first: bool) {
    let ((surface, mut source, _), cx) = setup(cx);
    let recovered = disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    let publish = |source: &mut SessionSource, cx: &mut VisualTestContext| {
        source.update(cx, |r| {
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Snapshot(Some(Box::new(recovered.clone()))),
                )))
        });
        draw(cx);
    };
    if snapshot_first {
        publish(&mut source, cx);
    }
    original
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    if !snapshot_first {
        assert!(
            surface.read_with(cx, |s, _| s.refresh_pending()),
            "ack alone is not a reconciled snapshot"
        );
        assert!(
            source.backend.try_next().is_none(),
            "detail stays gated before snapshot"
        );
        publish(&mut source, cx);
    }
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    let detail = source.backend.next();
    let Command::InspectSubagentObservation { lease, request } = detail.payload else {
        panic!("one gated detail after recovery")
    };
    assert_eq!(lease.generation, GENERATION);
    assert_eq!(
        request.target,
        surface.read_with(cx, |s, _| s
            .agent
            .as_ref()
            .unwrap()
            .refresh
            .as_ref()
            .unwrap()
            .target
            .clone())
    );
    assert!(source.backend.try_next().is_none());
    detail
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease,
            request: request.clone(),
        }))
        .unwrap();
    source.sessions.drain(cx);
    let raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":2,
        "messages":[],"finalOutput":"reconciled output","fields":{"task":"absent","transcript":"absent","output":"available"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}});
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(ObservationInspection {
                    history: None,
                    source: raw.to_string(),
                    reply: normalized_reply(raw),
                }))),
            )))
    });
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.loading || s.refresh_pending()));
    cx.executor().advance_clock(Duration::from_secs(60));
    draw(cx);
    assert!(
        source.backend.try_next().is_none(),
        "settled success never retries"
    );
}

#[gpui_kit::test]
fn refresh_lifecycle_snapshot_before_ack_reconciles(cx: &mut TestAppContext) {
    successful_refresh_order(cx, true);
}

#[gpui_kit::test]
fn refresh_lifecycle_ack_before_snapshot_reconciles(cx: &mut TestAppContext) {
    successful_refresh_order(cx, false);
}

#[gpui_kit::test]
fn refresh_lifecycle_missing_snapshot_times_out_and_keeps_copy(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    source
        .backend
        .next()
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(surface.read_with(cx, |s, _| s.refresh_pending()));
    cx.executor().advance_clock(Duration::from_secs(12));
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    cx.update(|window, _| {
        assert!(
            window
                .find("agent-error")
                .label()
                .unwrap()
                .contains("timed out")
        )
    });
    assert_retained_copy(cx);
    assert!(source.backend.try_next().is_none());
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert!(matches!(
        source.backend.next().payload,
        Command::RefreshSubagentObservation { .. }
    ));
}

#[gpui_kit::test]
fn refresh_lifecycle_closed_view_ignores_late_receipt(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let recovered = disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    surface.update(cx, |s, cx| s.retire_presentation(cx));
    original
        .completion
        .complete(Err(minipi_api::BackendError::new(
            minipi_api::ErrorCode::Unsupported,
            "late closed refusal",
        )))
        .unwrap();
    source.sessions.drain(cx);
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(Some(Box::new(recovered))),
            )))
    });
    cx.executor().advance_clock(Duration::from_secs(60));
    draw(cx);
    surface.read_with(cx, |s, _| {
        assert!(s.agent.as_ref().unwrap().refresh.is_none());
        assert!(!s.loading);
        assert!(s.failure.is_none());
        assert!(s.observed_reply.is_some());
    });
    assert!(
        source.backend.try_next().is_none(),
        "closed receipt cannot start detail or retry"
    );
}

#[gpui_kit::test]
fn refresh_lifecycle_retired_generation_rejects_late_success(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    let receipt = surface.read_with(cx, |s, _| {
        s.agent
            .as_ref()
            .unwrap()
            .refresh
            .as_ref()
            .unwrap()
            .receipt
            .clone()
    });
    source.publish_generation(GENERATION + 1, cx);
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    original
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(
        matches!(receipt.outcome(), Some(Err(error)) if error.code == minipi_api::ErrorCode::StaleGeneration)
    );
    cx.update(|window, _| {
        assert!(
            window
                .find("agent-error")
                .label()
                .unwrap()
                .contains("retired")
        )
    });
    assert_retained_copy(cx);
    assert!(source.backend.try_next().is_none());
}

#[gpui_kit::test]
fn refresh_lifecycle_foreign_epoch_cannot_settle_or_open_detail(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let mut foreign = disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    foreign.epoch = "foreign epoch".into();
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(Some(Box::new(foreign))),
            )))
    });
    original
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    assert!(surface.read_with(cx, |s, _| s.refresh_pending()));
    assert!(
        source.backend.try_next().is_none(),
        "same-name foreign epoch must not pass detail gate"
    );
    cx.executor().advance_clock(Duration::from_secs(12));
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    assert_retained_copy(cx);
}

#[gpui_kit::test]
fn refresh_lifecycle_late_ack_cannot_settle_new_explicit_retry(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    disconnect_refresh_fixture(&surface, &mut source, cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let original = source.backend.next();
    cx.executor().advance_clock(Duration::from_secs(12));
    draw(cx);
    assert!(!surface.read_with(cx, |s, _| s.refresh_pending()));
    // The backend command still owns its bounded slot. The child deadline must
    // not bypass that ownership, even after its spinner has stopped.
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    assert!(source.backend.try_next().is_none());
    original
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    draw(cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let retry = source.backend.next();
    assert!(matches!(
        retry.payload,
        Command::RefreshSubagentObservation { .. }
    ));
    source.publish(cx);
    draw(cx);
    assert!(
        surface.read_with(cx, |s, _| s.refresh_pending()),
        "old ack cannot clear the new receipt"
    );
}

#[gpui_kit::test]
fn refreshed_full_batch_retains_all_300_copy_records_with_native_error(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let initial = source.backend.next();
    let Command::InspectSubagentObservation { lease, request } = initial.payload else {
        panic!("initial")
    };
    initial
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease,
            request: request.clone(),
        }))
        .unwrap();
    source.sessions.drain(cx);
    let entries: Vec<_>=(0..300usize).map(|n|json!({"type":"message","id":format!("m{n}"),"parentId":n.checked_sub(1).map(|p|format!("m{p}")),"message":{"role":"user","content":format!("record {n}")}})).collect();
    let batch =
        crate::pi::history::entry::decode_history_batch(json!({"entries":entries,"leafId":"m299"}));
    let make =
        |request: &minipi_domain::session::subagents::observation::ObservationInspectRequest,
         error: Option<&str>| {
            let reply = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,"messages":[],"history":{"version":1,"sessionId":"child","entries":[],"leafId":null,"error":error,"truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},"fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false}});
            ObservationInspection {
                history: Some(batch.clone()),
                source: reply.to_string(),
                reply: normalized_reply(reply),
            }
        };
    let publish = |source: &mut SessionSource, inspection, cx: &mut VisualTestContext| {
        source.update(cx, |r| {
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Inspection(Some(Box::new(inspection))),
                )))
        });
        draw(cx);
    };
    publish(&mut source, make(&request, None), cx);
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let replacement = source.backend.next();
    let Command::InspectSubagentObservation { request: new, .. } = replacement.payload else {
        panic!("new reader admitted first")
    };
    assert!(matches!(
        source.backend.next().payload,
        Command::CancelSubagentInspection { .. }
    ));
    publish(
        &mut source,
        make(&new, Some("Child history read failed: foreign header")),
        cx,
    );
    let adopted = surface.read_with(cx, |s, _| s.observed_reply.clone().unwrap());
    assert_eq!(adopted.history.as_ref().unwrap().entries.len(), 300);
    // The same production Copy path handles both protocols; the backend fixture
    // independently executes exact admission/cancel/read-failure order for each.
    let legacy = super::super::model::adapt_inspection(&adopted);
    assert_eq!(
        super::super::model::source(&legacy, super::super::model::DetailTab::Transcript)
            .unwrap()
            .lines()
            .count(),
        300
    );
    cx.update(|window, cx| {
        window.click("sa-copy", cx);
        assert_eq!(
            cx.read_from_clipboard()
                .unwrap()
                .text()
                .unwrap()
                .lines()
                .count(),
            300
        );
        assert!(window.find("agent-history-error").visible());
    });
}

#[gpui_kit::test]
fn toolbar_refresh_rediscovers_retracted_observation_without_ready(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let initial = source.backend.next();
    let Command::InspectSubagentObservation { lease, request } = initial.payload else {
        panic!("initial")
    };
    initial
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease,
            request,
        }))
        .unwrap();
    source.sessions.drain(cx);
    let mut recovered = source
        .authority
        .conversation()
        .subagent_observation
        .snapshot
        .clone()
        .unwrap();
    recovered.revision += 1;
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(None),
            )))
    });
    draw(cx);
    let cancel = source.backend.next();
    assert!(matches!(
        cancel.payload,
        Command::CancelSubagentInspection { .. }
    ));
    cancel
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    assert!(
        source.backend.try_next().is_none(),
        "disconnect never retries by itself"
    );
    cx.update(|window, cx| window.click("sa-refresh", cx));
    draw(cx);
    let rediscover = source.backend.next();
    assert!(matches!(
        rediscover.payload,
        Command::RefreshSubagentObservation { .. }
    ));
    rediscover
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    // This is the validated snapshot returned by the explicit observe command;
    // no READY/runtime attachment or disconnected detail admission is involved.
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(Some(Box::new(recovered))),
            )))
    });
    draw(cx);
    let detail = source.backend.next();
    let Command::InspectSubagentObservation { request, .. } = detail.payload else {
        panic!("exact detail after rediscovery")
    };
    assert_eq!(
        request.target,
        surface.read_with(cx, |s, _| s
            .selected
            .as_ref()
            .unwrap()
            .observation
            .clone()
            .unwrap())
    );
}

#[gpui_kit::test]
fn monitoring_stream_admission_rejects_regression_retired_attempt_and_foreign_target(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    source.backend.next();
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap())
    else {
        panic!("observation")
    };
    let mut raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "stream":{"attempt":"first","sequence":2,"sessionId":"child","messages":[{"key":"one","role":"assistant","kind":"text","text":"answer","phase":"streaming"}]}});
    for (attempt, revision, sequence, node, expected) in [
        ("first", 1, 2, "child:0", "first"),
        ("first", 1, 1, "child:0", "first"),
        ("second", 2, 1, "child:0", "first"),
        ("foreign", 3, 99, "child:0", "first"),
        ("third", 4, 100, "same-name-foreign", "first"),
    ] {
        raw["stream"]["attempt"] = json!(attempt);
        raw["stream"]["sequence"] = json!(sequence);
        raw["revision"] = json!(revision);
        raw["target"]["nodeId"] = json!(node);
        let incoming = ObservationInspection {
            history: None,
            source: raw.to_string(),
            reply: normalized_reply(raw.clone()),
        };
        source.update(cx, |r| {
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Inspection(Some(Box::new(incoming))),
                )))
        });
        draw(cx);
        assert_eq!(
            surface.read_with(cx, |s, _| s
                .observed_reply
                .as_ref()
                .unwrap()
                .reply
                .stream
                .as_ref()
                .unwrap()
                .attempt
                .clone()),
            expected
        );
    }
}

#[gpui_kit::test]
fn monitoring_dirty_in_flight_drains_once_and_idle_close_reconnect_are_event_driven(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    let initial = surface.read_with(cx, |s, _| s.request.clone().unwrap());
    let initial_command = source.backend.next();
    if let Command::InspectSubagentObservation { lease, request } = initial_command.payload {
        initial_command
            .completion
            .complete(Ok(CommandResult::ObservationInspectionDispatched {
                lease,
                request,
            }))
            .unwrap();
        source.sessions.drain(cx);
    }
    let bump = |source: &mut SessionSource, revision, cx: &mut VisualTestContext| {
        source.update(cx, |r| {
            let mut snapshot = r
                .conversation()
                .subagent_observation
                .snapshot
                .clone()
                .unwrap();
            snapshot.revision = revision;
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Snapshot(Some(Box::new(snapshot))),
                )));
        });
        draw(cx);
    };
    bump(&mut source, 2, cx);
    bump(&mut source, 3, cx);
    assert_eq!(
        surface.read_with(cx, |s, _| s.request.clone()),
        Some(initial.clone())
    );
    assert!(
        source.backend.try_next().is_none(),
        "dirty pending requests coalesce"
    );
    let reply_for = |request: &SubagentInspectionRequest, revision| {
        let SubagentInspectionRequest::Observation(request) = request else {
            panic!("observation")
        };
        let raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":revision,
            "messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},
            "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
            "stream":{"attempt":"attempt","sequence":revision,"sessionId":"child","messages":[{"key":"text","role":"assistant","kind":"text","text":"live answer","phase":"streaming"}]}});
        ObservationInspection {
            history: None,
            source: raw.to_string(),
            reply: normalized_reply(raw),
        }
    };
    let publish = |source: &mut SessionSource, reply, cx: &mut VisualTestContext| {
        source.update(cx, |r| {
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Inspection(Some(Box::new(reply))),
                )))
        });
        draw(cx);
    };
    publish(&mut source, reply_for(&initial, 1), cx);
    let next = surface.read_with(cx, |s, _| {
        s.request.clone().unwrap_or_else(|| {
            panic!(
                "request missing: failure={:?} loading={} dirty={}",
                s.failure, s.loading, s.detail_dirty
            )
        })
    });
    assert_ne!(
        initial, next,
        "in-flight invalidation survives the older reply"
    );
    let dispatched = source.backend.next();
    let Command::InspectSubagentObservation { lease, request } = dispatched.payload else {
        panic!("replacement inspect")
    };
    dispatched
        .completion
        .complete(Ok(CommandResult::ObservationInspectionDispatched {
            lease,
            request,
        }))
        .unwrap();
    let withdrawal = source.backend.next();
    assert!(matches!(
        withdrawal.payload,
        Command::CancelSubagentInspection { .. }
    ));
    withdrawal
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    publish(&mut source, reply_for(&initial, 99), cx);
    assert!(
        surface.read_with(cx, |s, _| s.loading),
        "late request cannot settle newer request"
    );
    publish(&mut source, reply_for(&next, 3), cx);
    for _ in 0..4 {
        source.publish(cx);
        draw(cx);
    }
    assert!(
        source.backend.try_next().is_none(),
        "own detail publications must not inspect"
    );
    cx.executor().advance_clock(Duration::from_secs(8));
    draw(cx);
    assert!(
        source.backend.try_next().is_none(),
        "idle has no timer reads"
    );
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Snapshot(None),
            )))
    });
    draw(cx);
    assert!(
        surface.read_with(cx, |s, _| s.observed_reply.is_some()),
        "disconnect retains actual last evidence"
    );
    let withdrawal = source.backend.next();
    assert!(matches!(
        withdrawal.payload,
        Command::CancelSubagentInspection { .. }
    ));
    withdrawal
        .completion
        .complete(Ok(CommandResult::Applied { revision: 0 }))
        .unwrap();
    source.sessions.drain(cx);
    bump(&mut source, 4, cx);
    assert!(matches!(
        source.backend.next().payload,
        Command::InspectSubagentObservation { .. }
    ));
    surface.update(cx, |s, cx| s.set_agent_active(false, cx));
    draw(cx);
    source.backend.next();
    bump(&mut source, 5, cx);
    assert!(
        source.backend.try_next().is_none(),
        "inactive closes observer and read lease"
    );
}

#[gpui_kit::test]
fn execution_failure_remains_visible_when_canonical_history_recovers_projection_loss(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap())
    else {
        panic!("observation");
    };
    source.backend.next();
    let raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "status":"failed","executionError":"Subagent timed out after 1800000ms.",
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "history":{"version":1,"sessionId":"child","entries":[],"leafId":null,"executionLeafId":"canonical",
            "error":"Native monitoring failed; Refresh to retry","truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},
        "stream":{"attempt":"a","sequence":2,"sessionId":"child","contentLoss":{"canonicalIds":["canonical"],"unidentified":false},"messages":[
            {"key":"one","role":"assistant","kind":"text","text":"bounded prefix","canonicalId":"canonical","phase":"complete"}]}});
    let mut inspection = ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection.clone()))),
            )))
    });
    draw(cx);
    cx.update(|window, _| {
        assert!(window.find("agent-content-loss").visible());
        assert!(window.find("agent-execution-error").visible());
        assert!(window.find("agent-history-error").visible());
    });
    cx.update(|window, cx| {
        assert!(window.find("session-message-prose").visible());
        window.click("sa-copy", cx);
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        assert!(copied.contains("bounded prefix"));
        assert!(!copied.contains("resumed attempt B"));
    });
    inspection.history = Some(crate::pi::history::entry::decode_history_batch(
        json!({"leafId":"canonical","entries":[
        {"type":"message","id":"canonical","parentId":null,"message":{"role":"assistant","content":"complete committed answer"}},
        {"type":"message","id":"successor-B","parentId":"canonical","message":{"role":"assistant","content":"resumed attempt B"}}]}),
    ));
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )))
    });
    draw(cx);
    cx.update(|window, _| {
        assert!(window.try_find("agent-content-loss").is_none());
        assert!(window.find("agent-execution-error").visible());
        assert!(window.find("agent-history-error").visible());
    });
    cx.update(|window, cx| {
        assert!(window.find("session-message-prose").visible());
        window.click("sa-copy", cx);
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        assert!(copied.contains("complete committed answer"));
        assert!(!copied.contains("bounded prefix"));
        assert!(!copied.contains("resumed attempt B"));
    });
    assert_eq!(
        surface
            .read_with(cx, |s, _| s
                .observed_reply
                .as_ref()
                .unwrap()
                .reply
                .execution_error
                .clone())
            .as_deref(),
        Some("Subagent timed out after 1800000ms.")
    );
}

#[gpui_kit::test]
fn bounded_copy_keeps_two_text_blocks_through_canonical_handoff(cx: &mut TestAppContext) {
    assert_multiblock_copy_handoff(cx, false);
}

#[gpui_kit::test]
fn bounded_copy_keeps_answer_after_thinking_through_canonical_handoff(cx: &mut TestAppContext) {
    assert_multiblock_copy_handoff(cx, true);
}

fn assert_multiblock_copy_handoff(cx: &mut TestAppContext, thinking: bool) {
    let ((surface, mut source, _), cx) = setup(cx);
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap())
    else {
        panic!("observation");
    };
    source.backend.next();
    let first_text = "first block **exact** 中文\n";
    let answer = "final answer tail *must survive* 🦀\n";
    let first = if thinking {
        json!({"type":"thinking","thinking":first_text})
    } else {
        json!({"type":"text","text":first_text})
    };
    let last = json!({"type":"text","text":answer});
    let original = json!({"role":"assistant","content":[first,last],"provider":"child-provider","model":"child-model","durationMs":42});
    // Match the real producer's per-block envelopes, then cross the Pi adapter.
    // Adjacent messageKey/blockOffset projections merge into one typed message;
    // the first projection's preview remains only first_text.
    let projections: Vec<_> = [first.clone(), last.clone()]
        .into_iter()
        .enumerate()
        .map(|(offset, block)| {
            let mut envelope = original.clone();
            envelope["content"] = json!([block]);
            json!({"key":format!("one:{offset}"),"messageKey":"one","blockOffset":offset,
            "role":"assistant","kind":"text","text":if offset == 0 {first_text} else {answer},
            "rawMessage":envelope,"content":[block],"canonicalId":"canonical","phase":"complete"})
        })
        .collect();
    let raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "status":"failed","executionError":"Attempt A execution failed",
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "history":{"version":1,"sessionId":"child","entries":[],"leafId":null,"executionLeafId":"canonical",
            "error":"Native history unavailable; Refresh to retry","truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},
        "stream":{"attempt":"a","sequence":2,"sessionId":"child","contentLoss":{"canonicalIds":["canonical"],"unidentified":false},"messages":projections}});
    let mut inspection = ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    let stream = inspection.reply.stream.as_ref().unwrap();
    assert_eq!(stream.messages.len(), 1, "actual adapter rejoins blocks");
    assert_eq!(
        stream.messages[0].text, first_text,
        "preview does not represent the merged message"
    );
    assert_eq!(
        stream.messages[0]
            .normalized
            .as_ref()
            .unwrap()
            .message
            .blocks
            .len(),
        2
    );
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection.clone()))),
            )))
    });
    draw(cx);
    let live_source = surface.read_with(cx, |s, _| s.agent_source().unwrap());
    cx.update(|window, cx| {
        assert!(
            window
                .within("session-reading-column-1")
                .find("session-message-prose")
                .visible()
        );
        assert!(window.find("agent-content-loss").visible());
        assert!(window.find("agent-execution-error").visible());
        assert!(window.find("agent-history-error").visible());
        window.click("sa-copy", cx);
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        assert!(
            copied.contains("final answer tail"),
            "complete answer must survive merged preview: {copied}"
        );
        assert_eq!(
            copied, live_source,
            "toolbar and production Agent menu share agent_source"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&copied).unwrap(),
            original,
            "Copy retains all blocks and original metadata"
        );
    });
    inspection.history = Some(crate::pi::history::entry::decode_history_batch(
        json!({"leafId":"canonical","entries":[
            {"type":"message","id":"canonical","parentId":null,"message":original},
            {"type":"message","id":"successor-B","parentId":"canonical","message":{"role":"assistant","content":"resumed attempt B must stay hidden"}}
        ]}),
    ));
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )))
    });
    draw(cx);
    let canonical_source = surface.read_with(cx, |s, _| s.agent_source().unwrap());
    cx.update(|window, cx| {
        assert!(
            window
                .within("session-reading-column-1")
                .find("session-message-prose")
                .visible()
        );
        assert!(window.try_find("agent-content-loss").is_none());
        assert!(window.find("agent-execution-error").visible());
        assert!(window.find("agent-history-error").visible());
        window.click("sa-copy", cx);
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        assert_eq!(copied, canonical_source);
        assert!(copied.contains("final answer tail"));
        assert!(!copied.contains("successor-B"));
        assert!(!copied.contains("resumed attempt B"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&copied).unwrap()["message"],
            original
        );
    });
    assert!(
        source.backend.try_next().is_none(),
        "Copy/hydration never submits or refreshes"
    );
}

#[gpui_kit::test]
fn monitoring_canonical_id_merge_and_history_failure_keep_good_batch(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap())
    else {
        panic!("observation")
    };
    source.backend.next();
    let entry = json!({"type":"message","id":"canonical","parentId":null,"message":{"role":"assistant","content":[{"type":"text","text":"committed"}]}});
    let raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[{"kind":"text","role":"assistant","text":"compatibility duplicate"}],
        "fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "history":{"version":1,"sessionId":"child","entries":[],"leafId":null,"error":"Native monitoring failed; Refresh to retry","truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},
        "stream":{"attempt":"a","sequence":2,"sessionId":"child","committedThrough":"advisory","messages":[
            {"key":"one","role":"assistant","kind":"text","text":"committed","canonicalId":"canonical","phase":"complete"},
            {"key":"two","role":"assistant","kind":"text","text":"last live text","canonicalId":"not-adopted-yet","phase":"complete"}]}});
    let inspection = ObservationInspection {
        history: Some(crate::pi::history::entry::decode_history_batch(
            json!({"entries":[entry],"leafId":"canonical"}),
        )),
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    assert_eq!(
        crate::stream::live_messages(&inspection)
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["last live text"]
    );
    source.update(cx, |r| {
        r.conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )))
    });
    draw(cx);
    cx.update(|window, _| assert!(window.find("agent-history-error").visible()));
    let transcript = surface.read_with(cx, |s, _| s.child_transcript.clone());
    assert_eq!(
        transcript.read_with(cx, |s, _| s.retained_history().len()),
        1
    );
    assert!(source.backend.try_next().is_none());
}

#[gpui_kit::test]
fn monitoring_history_before_commit_mapping_keeps_coherent_capture_until_exact_id(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    source.backend.next();
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap())
    else {
        panic!("observation")
    };
    let mut raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "history":{"version":1,"sessionId":"child","entries":[],"leafId":null,"truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}},
        "stream":{"attempt":"a","sequence":1,"sessionId":"child","messages":[{"key":"one","role":"assistant","kind":"text","text":"answer","phase":"complete"}]}});
    let batch = crate::pi::history::entry::decode_history_batch(
        json!({"entries":[{"type":"message","id":"actual-record","parentId":null,"message":{"role":"assistant","content":"answer"}}],"leafId":"actual-record"}),
    );
    for phase in 0..4 {
        if phase == 2 {
            raw["stream"]["sequence"] = json!(2);
        }
        if phase == 3 {
            raw["stream"]["sequence"] = json!(3);
            raw["stream"]["messages"][0]["canonicalId"] = json!("actual-record");
        }
        let incoming = ObservationInspection {
            history: (phase > 0).then(|| batch.clone()),
            source: raw.to_string(),
            reply: normalized_reply(raw.clone()),
        };
        source.update(cx, |r| {
            r.conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Inspection(Some(Box::new(incoming))),
                )))
        });
        draw(cx);
        let adopted = surface.read_with(cx, |s, _| s.observed_reply.clone().unwrap());
        assert_eq!(adopted.history.is_some(), phase == 3);
        assert_eq!(
            crate::stream::live_messages(&adopted).len(),
            usize::from(phase < 3)
        );
        // Render inputs are cached once per adoption. Recomputing them here is
        // the reference, so an adoption path that forgot to refresh the cache
        // fails instead of showing stale evidence.
        let (cached, expected) = surface.read_with(cx, |s, _| {
            (
                s.child_evidence.history_key.clone(),
                crate::stream::ChildEvidenceCache::derive(
                    s.observed_reply.as_ref(),
                    s.reply.as_ref(),
                )
                .history_key,
            )
        });
        assert_eq!(cached, expected, "adoption must refresh the evidence cache");
    }
    assert!(
        source.backend.try_next().is_none(),
        "native history adoption never self-inspects"
    );
}

fn type_draft(surface: &Entity<SubagentsSurface>, text: &str, cx: &mut VisualTestContext) {
    let input = surface.read_with(cx, |surface, _| surface.agent_draft());
    cx.update(|window, cx| {
        input.update(cx, |input, cx| input.set_value(text, window, cx));
    });
    draw(cx);
}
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
                    kind: "minipi.subagents.control-reply".into(),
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
        .complete(Err(minipi_api::BackendError::new(
            minipi_api::ErrorCode::InvalidInput,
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
    use minipi_ui_framework::{CloseResolution, DockHost, PanelRegistry};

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
            minipi_ui_framework::encode_panel_state(
                &minipi_domain::workspace::WorkspacePanelPayload::Agent {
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

#[gpui_kit::test]
fn canonical_toolbar_copy_uses_original_records_without_querying(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let command = source.backend.next();
    let Command::InspectSubagentObservation { request, .. } = command.payload else {
        panic!("inspection only")
    };
    let entries = json!([
        {"type":"message","id":"original","parentId":null,"message":{"role":"assistant","content":[{"type":"thinking","thinking":"literal **reason**"},{"type":"toolCall","id":"call","name":"read","arguments":{"path":"x"}}]}},
        {"type":"future","id":"opaque","parentId":"original","data":{"keep":true}}
    ]);
    let reply = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "task":"different task", "messages":[],"transcript":"different summary",
        "fields":{"task":"available","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false},
        "history":{"version":1,"sessionId":"child","leafId":"opaque","entries":entries,"truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}}});
    let inspection = minipi_domain::session::subagents::observation::ObservationInspection {
        history: Some(crate::pi::history::entry::decode_history_batch(
            json!({"entries":entries,"leafId":"opaque"}),
        )),
        source: reply.to_string(),
        reply: normalized_reply(reply),
    };
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )));
    });
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| {
        surface
            .observed_reply
            .as_ref()
            .is_some_and(|reply| reply.history.is_some())
    }));
    cx.update(|window, cx| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("sentinel".into()));
        window.click("sa-copy", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some(
                entries
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|entry| serde_json::to_string(entry).unwrap())
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        );
    });
    assert!(
        source.backend.try_next().is_none(),
        "copy and replay must not send or launch"
    );
}

#[gpui_kit::test]
fn child_dock_reader_has_shared_body_without_fixed_chrome_or_input(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup_panel(cx, "agent-owner".into(), false);
    let command = source.backend.next();
    let Command::InspectSubagentObservation { request, .. } = command.payload else {
        panic!("inspection")
    };
    let raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,
        "requestId":request.request_id,"target":request.target,"revision":1,
        "task":"inspection task is not a user message", "messages":[
          {"role":"user","kind":"text","text":"Actual user question"},
          {"role":"assistant","kind":"text","text":"Actual child answer"}],
        "fields":{"task":"available","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}});
    let inspection = minipi_domain::session::subagents::observation::ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )))
    });
    type_draft(&surface, "retained independent draft", cx);
    draw(cx);
    cx.update(|window, _| {
        for id in [
            "subagents-card",
            "subagents-card-heading",
            "subagents-card-title",
            "agent-toolbar",
            "agent-composer",
            "agent-send",
            "child-task-disclosure",
        ] {
            assert!(
                window.try_find(id).is_none(),
                "unexpected child chrome: {id}"
            );
        }
        assert!(window.find("session-user-bubble").visible());
        let body = window.find("agent-stream-body").bounds();
        let viewport = window.find("session-conversation").bounds();
        assert_eq!(body, viewport);
        assert!(window.find("session-reading-column-0").visible());
    });
    assert_eq!(
        surface.read_with(cx, |s, cx| s.agent_draft().read(cx).value().to_string()),
        "retained independent draft"
    );
    assert!(surface.read_with(cx, |s, _| {
        s.agent_source().unwrap().contains("Actual user question")
    }));
    assert!(
        source.backend.try_next().is_none(),
        "reading must not execute"
    );
}

#[gpui_kit::test]
fn agent_same_wire_history_adopts_full_batches_and_copies_selected_records(
    cx: &mut TestAppContext,
) {
    let ((surface, mut source, _), cx) = setup(cx);
    let command = source.backend.next();
    let Command::InspectSubagentObservation { request, .. } = command.payload else {
        panic!("inspection")
    };
    let entries: Vec<_> = (0..301usize)
        .map(|n| {
            json!({"type":"message","id":format!("m{n}"),
        "parentId":n.checked_sub(1).map(|p|format!("m{p}")),
        "message":{"role":"user","content":format!("Original record {n}")}})
        })
        .collect();
    let reply = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,
        "target":request.target,"revision":1,"task":"task","messages":[],
        "fields":{"task":"available","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":299,"finalOutput":false,"transcript":true},
        "history":{"version":1,"sessionId":"child","leafId":"m299","entries":[entries[299]],
        "truncated":{"earlier":true,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0}}});
    // The producer's wire source never changes, only the backend's full batch does.
    for count in [1, 300, 301] {
        let selected = if count == 1 {
            vec![entries[299].clone()]
        } else {
            entries[..count].to_vec()
        };
        let leaf = if count == 1 {
            "m299".into()
        } else {
            format!("m{}", count - 1)
        };
        let inspection = minipi_domain::session::subagents::observation::ObservationInspection {
            history: Some(crate::pi::history::entry::decode_history_batch(
                json!({"entries":selected,"leafId":leaf}),
            )),
            source: reply.to_string(),
            reply: normalized_reply(reply.clone()),
        };
        source.update(cx, |resource| {
            resource
                .conversation_mut()
                .apply(PiEvent::Subagents(SubagentEvent::Observation(
                    ObservationEvent::Inspection(Some(Box::new(inspection))),
                )))
        });
        draw(cx);
        let transcript = surface.read_with(cx, |surface, _| surface.child_transcript.clone());
        transcript.read_with(cx, |view, _| {
            assert_eq!(view.retained_history().len(), count);
            assert_eq!(
                view.retained_history().last().unwrap().id.as_deref(),
                Some(leaf.as_str())
            );
        });
        cx.update(|window, cx| {
            window.click("sa-copy", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(
                    selected
                        .iter()
                        .map(|entry| serde_json::to_string(entry).unwrap())
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            );
        });
    }
    assert!(source.backend.try_next().is_none());
}

#[gpui_kit::test]
fn bounded_tool_evidence_toolbar_copies_exact_original_transcript_source(cx: &mut TestAppContext) {
    let ((surface, mut source, _), cx) = setup(cx);
    let command = source.backend.next();
    let Command::InspectSubagentObservation { request, .. } = command.payload else {
        panic!("inspection only")
    };
    let answer = "Actual assistant output";
    let input = " {\"path\":\"中文.rs\"} ";
    let result = "original result\n".repeat(1000);
    let raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,
        "requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[
            {"role":"assistant","kind":"text","text":answer},
            {"role":"assistant","kind":"toolCall","name":"read","text":input},
            {"role":"toolResult","kind":"toolResult","name":"read","text":result}
        ],
        "fields":{"task":"absent","transcript":"available","output":"absent"},
        "truncated":{"task":false,"messages":0,"finalOutput":false,"transcript":false}});
    let inspection = ObservationInspection {
        history: None,
        source: raw.to_string(),
        reply: normalized_reply(raw),
    };
    source.update(cx, |resource| {
        resource
            .conversation_mut()
            .apply(PiEvent::Subagents(SubagentEvent::Observation(
                ObservationEvent::Inspection(Some(Box::new(inspection))),
            )));
    });
    draw(cx);
    assert!(surface.read_with(cx, |surface, _| {
        surface
            .observed_reply
            .as_ref()
            .is_some_and(|reply| reply.history.is_none())
    }));
    cx.update(|window, cx| {
        assert!(window.find("child-canonical-conversation").visible());
        window.click("sa-copy", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some([answer, input, &result].join("\n\n"))
        );
    });
    assert!(
        source.backend.try_next().is_none(),
        "source Copy neither inspects nor submits"
    );
}

#[gpui_kit::test]
fn mounted_stream_resource_updates_render_partial_output_without_refresh(cx: &mut TestAppContext) {
    use minipi_ui_message::presentation::DisplayBody;
    let ((surface, mut source, _), cx) = setup(cx);
    source.backend.next();
    let SubagentInspectionRequest::Observation(request) =
        surface.read_with(cx, |s, _| s.request.clone().unwrap())
    else {
        panic!("observation")
    };
    let mut raw = json!({"kind":"minipi.subagents.inspect-reply","version":1,"requestId":request.request_id,"target":request.target,"revision":1,
        "messages":[],"fields":{"task":"absent","transcript":"available","output":"absent"},"truncated":{"task":false,"messages":0,"transcript":false,"finalOutput":false},
        "stream":{"attempt":"mounted","sequence":1,"sessionId":"child","taskMessageKey":"delegated-task","messages":[
            {"key":"task","messageKey":"delegated-task","blockOffset":0,"role":"user","kind":"text","text":"long original task ".repeat(60),"phase":"complete"},
            {"key":"call","role":"assistant","kind":"toolCall","name":"bash","text":"{}","toolCallId":"mounted-call","content":[{"type":"toolCall","id":"mounted-call","name":"bash","arguments":{"command":"printf partial"}}],"phase":"complete"},
            {"key":"result","role":"toolResult","kind":"toolResult","name":"bash","text":"first partial","toolCallId":"mounted-call","content":[{"type":"text","text":"first partial"}],"phase":"streaming"}]}});
    let publish =
        |source: &mut SessionSource, raw: &serde_json::Value, cx: &mut VisualTestContext| {
            let inspection = ObservationInspection {
                history: raw.get("history").map(|history| {
                    crate::pi::history::entry::decode_history_batch(history.clone())
                }),
                source: raw.to_string(),
                reply: normalized_reply(raw.clone()),
            };
            source.update(cx, |r| {
                r.conversation_mut()
                    .apply(PiEvent::Subagents(SubagentEvent::Observation(
                        ObservationEvent::Inspection(Some(Box::new(inspection))),
                    )));
            });
            draw(cx);
        };
    publish(&mut source, &raw, cx);
    let transcript = surface.read_with(cx, |s, _| s.child_transcript.clone());
    let (key, group) = transcript.read_with(cx, |view, _| {
        let state = view.transcript_state();
        let presentation = state.presentation.borrow();
        let (index, row) = presentation.rows.iter().enumerate().find(|(_, row)| matches!(&row.body, DisplayBody::Information(info) if info.kind.is_tool())).expect("the real invocation is a tool or terminal row");
        let group = state.activity_groups.borrow().headers.iter().find(|(_, group)| group.range.contains(&index)).map(|(key, _)| key.disclosure());
        (row.key.disclosure(), group)
    });
    if let Some(group) = group {
        cx.update(|window, cx| window.click(format!("{group}-header"), cx));
        draw(cx);
    }
    cx.update(|window, cx| window.click(format!("{key}-header"), cx));
    draw(cx);
    for (sequence, text) in [(1, "first partial"), (2, "second partial")] {
        if sequence == 2 {
            raw["stream"]["sequence"] = json!(sequence);
            raw["stream"]["messages"][2]["text"] = json!(text);
            raw["stream"]["messages"][2]["content"][0]["text"] = json!(text);
            publish(&mut source, &raw, cx);
        }
        cx.update(|window, cx| {
            let payload = window.find(format!("{key}-payload-1-0"));
            assert!(payload.visible());
            assert_eq!(payload.label(), Some(text));
            window.click(format!("{key}-payload-1-0-copy-control"), cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(text.into())
            );
        });
        transcript.read_with(cx, |view, _| {
            let state = view.transcript_state();
            let presentation = state.presentation.borrow();
            assert_eq!(
                presentation.rows.len(),
                2,
                "a normal user message and one actual-ID tool"
            );
            assert!(matches!(
                &presentation.rows[0].body,
                DisplayBody::Prose {
                    role: minipi_domain::session::message::MessageRole::User,
                    ..
                }
            ));
            let DisplayBody::Information(info) = &presentation.rows[1].body else {
                panic!("tool")
            };
            assert_eq!(info.state, Some(minipi_domain::ActivityState::Running));
        });
    }
    raw["stream"]["sequence"] = json!(3);
    raw["stream"]["messages"][2]["phase"] = json!("complete");
    raw["stream"]["messages"][2]["text"] = json!("final output");
    raw["stream"]["messages"][2]["content"][0]["text"] = json!("final output");
    publish(&mut source, &raw, cx);
    transcript.read_with(cx, |view, _| {
        let state = view.transcript_state();
        let presentation = state.presentation.borrow();
        assert_eq!(presentation.rows.len(), 2);
        let DisplayBody::Information(info) = &presentation.rows[1].body else {
            panic!("tool")
        };
        assert_eq!(info.state, Some(minipi_domain::ActivityState::Succeeded));
    });
    raw["stream"]["sequence"] = json!(4);
    raw["stream"]["taskEntryId"] = json!("task-record");
    raw["stream"]["messages"][0]["canonicalId"] = json!("task-record");
    raw["stream"]["messages"][1]["canonicalId"] = json!("call-record");
    raw["stream"]["messages"][2]["canonicalId"] = json!("result-record");
    raw["history"] = json!({
        "version":1,"sessionId":"child","leafId":"result-record",
        "entries":[
            {"type":"message","id":"task-record","parentId":null,"message":{"role":"user","content":raw["stream"]["messages"][0]["text"]}},
            {"type":"message","id":"call-record","parentId":"task-record","message":{"role":"assistant","content":raw["stream"]["messages"][1]["content"]}},
            {"type":"message","id":"result-record","parentId":"call-record","message":{"role":"toolResult","toolCallId":"mounted-call","toolName":"bash","content":[{"type":"text","text":"final output"}]}}
        ],
        "truncated":{"earlier":false,"oversizedRecords":0,"malformedRecords":0,"partialRecords":0},"error":null
    });
    publish(&mut source, &raw, cx);
    let (final_key, final_group) = transcript.read_with(cx, |view, _| {
        assert_eq!(view.retained_history().len(), 3);
        let state = view.transcript_state();
        let presentation = state.presentation.borrow();
        assert_eq!(
            presentation.rows.len(),
            2,
            "canonical handoff must not duplicate live records"
        );
        assert!(matches!(&presentation.rows[0].body,
            DisplayBody::Prose { role: minipi_domain::session::message::MessageRole::User, blocks }
                if blocks.iter().any(|block| block.text.as_deref() == Some("long original task ".repeat(60).as_str()))
        ), "marked delegated user remains visible after canonical commit");
        let DisplayBody::Information(info) = &presentation.rows[1].body else {
            panic!("tool")
        };
        assert_eq!(info.state, Some(minipi_domain::ActivityState::Succeeded));
        let output: Vec<_> = info
            .sections
            .iter()
            .filter(|section| section.kind == minipi_ui_message::presentation::SectionKind::Output)
            .flat_map(|section| {
                section
                    .contents
                    .iter()
                    .map(|content| content.text.to_string())
            })
            .collect();
        assert_eq!(output, vec!["final output"]);
        let group = state
            .activity_groups
            .borrow()
            .headers
            .iter()
            .find(|(_, group)| group.range.contains(&1))
            .map(|(key, _)| key.disclosure());
        (presentation.rows[1].key.disclosure(), group)
    });
    if let Some(group) = final_group {
        let collapsed =
            cx.update(|window, _| window.try_find(format!("{final_key}-header")).is_none());
        if collapsed {
            cx.update(|window, cx| window.click(format!("{group}-header"), cx));
            draw(cx);
        }
    }
    cx.update(|window, _| {
        assert!(
            window
                .within(final_key)
                .find("session-detail-summary")
                .visible()
        );
    });
    assert!(
        source.backend.try_next().is_none(),
        "resource publications do not request Refresh"
    );
}

fn normalized_reply(
    raw: serde_json::Value,
) -> minipi_domain::session::subagents::observation::ObservationInspectReply {
    let mut reply = serde_json::from_value(raw).unwrap();
    crate::pi::agent::child::normalize_observation_reply(&mut reply);
    reply
}
