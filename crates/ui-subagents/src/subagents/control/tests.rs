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

mod bounded;
mod exact_send;
mod monitoring;
mod refresh;
mod surface;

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

fn type_draft(surface: &Entity<SubagentsSurface>, text: &str, cx: &mut VisualTestContext) {
    let input = surface.read_with(cx, |surface, _| surface.agent_draft());
    cx.update(|window, cx| {
        input.update(cx, |input, cx| input.set_value(text, window, cx));
    });
    draw(cx);
}

fn normalized_reply(
    raw: serde_json::Value,
) -> minipi_domain::session::subagents::observation::ObservationInspectReply {
    let mut reply = serde_json::from_value(raw).unwrap();
    crate::pi::agent::child::normalize_observation_reply(&mut reply);
    reply
}
