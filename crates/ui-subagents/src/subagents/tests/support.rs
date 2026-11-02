//! Harness shared by this unit-test tree: a retained surface over a controlled
//! Backend, plus the observation snapshot fixture both inspection phases publish.
use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::Arc};

use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, Window, test::TestWindowExt as _,
};
use minipi_api::{BackendId, SessionKey, WorkspaceKey, snapshots::OpeningSnapshot};
use minipi_domain::session::subagents::{
    SubagentEvent, SubagentSnapshot,
    observation::{ObservationEvent, ObservationInspectRequest, ObservationSnapshot},
};
use minipi_ui_sessions::{SessionObservation, SessionsHandle, WeakSessionsHandle};
use serde_json::json;

use super::SubagentsSurface;
use crate::{
    domain::{RuntimeState, SessionId, SessionSummary},
    pi::protocol::PiEvent,
    test_support::backend::ControlledBackend,
};

pub(super) type InspectionRequests = Rc<RefCell<Vec<ObservationInspectRequest>>>;

pub(super) fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

pub(super) fn toggle_tree(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.click("sa-full-tree", cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.within("popup-menu").click(0usize, cx));
    draw(cx);
}

/// One session whose projection belongs to the controlled Backend.
///
/// The test seeds the authority-owned resource, publishes the exact
/// `SessionSnapshot` and lets the real `SessionsHandle` intake adopt it, so the
/// surface always reads an observed conversation instead of a UI-local copy.
pub(super) struct SessionSource {
    backend: Arc<ControlledBackend>,
    sessions: SessionsHandle,
    authority: minipi_backend::sessions::SessionResource,
    key: SessionKey,
}

impl SessionSource {
    fn open(
        id: SessionId,
        workspace_root: PathBuf,
        window: &mut Window,
        cx: &mut impl gpui_kit::AppContext,
    ) -> Self {
        let backend_id = BackendId::parse("surface-owner").unwrap();
        let workspace = WorkspaceKey {
            backend: backend_id,
            workspace: minipi_domain::workspace::WorkspaceId::parse("surface-workspace").unwrap(),
        };
        let backend = ControlledBackend::for_workspace(16, workspace.clone());
        let sessions = SessionsHandle::from_backend(backend.handle(), workspace.clone(), None)
            .expect("controlled backend scope");
        let key = SessionKey {
            workspace,
            session: id.clone(),
        };
        let summary = SessionSummary {
            id,
            session_file: None,
            workspace_root,
            name: None,
            first_message: None,
            name_display: None,
            last_activity: 0,
            runtime_state: RuntimeState::Dormant,
            unread_activity: false,
        };
        sessions.open_retained_initialized(summary.clone(), None, window, cx);
        backend.complete_open();
        let authority = minipi_backend::sessions::SessionResource::new(summary);
        Self {
            backend,
            sessions,
            authority,
            key,
        }
    }

    fn resource(&self) -> SessionObservation {
        self.sessions
            .read()
            .resource(&self.key.session)
            .expect("the session is retained")
    }

    /// Applies one authority-owned mutation, then publishes the resulting
    /// snapshot so the retained surface observes it through the real intake.
    pub(super) fn update<C: gpui_kit::AppContext>(
        &mut self,
        cx: &mut C,
        apply: impl FnOnce(&mut minipi_backend::sessions::SessionResource),
    ) {
        apply(&mut self.authority);
        self.publish(cx);
    }

    fn publish(&self, cx: &mut impl gpui_kit::AppContext) {
        let snapshot = minipi_backend::backend::session_snapshot(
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
        self.backend.publish_session(snapshot);
        self.sessions.drain(cx);
    }
}

pub(super) fn setup(
    cx: &mut TestAppContext,
) -> (
    Entity<SubagentsSurface>,
    SessionSource,
    InspectionRequests,
    &mut VisualTestContext,
) {
    crate::test_support::app::init_themed_app(cx);
    let capture = Rc::new(RefCell::new(None));
    let saved = capture.clone();
    let requests = Rc::new(RefCell::new(Vec::new()));
    let sent = requests.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let id = SessionId::new("surface-owner");
        let mut source = SessionSource::open(id.clone(), PathBuf::from("/tmp"), window, cx);
        let mut snapshot: SubagentSnapshot = serde_json::from_value(json!({
            "kind":"pi-subagents.async-status-snapshot","version":1,"generatedAt":1,
            "caps":{"maxRuns":20,"maxChildrenPerNode":8,"maxDepth":3,"maxStringLength":160,"maxSerializedBytes":32768},
            "omitted":{"runs":0,"children":0,"byteLimitExceeded":false},
            "runs":[
                {"id":"one","kind":"subagent","label":"Build","state":"running", "children":[
                    {"id":"step:0","kind":"step","label":"Build","state":"running"}]},
                {"id":"two","kind":"workflow","label":"Review","state":"running", "children":[
                    {"id":"step:0","kind":"step","label":"Check","state":"queued"}]},
                {"id":"ci","kind":"host-step","label":"CI","state":"complete","hostStep":{"kind":"ci","state":"done","stale":true,"target":"local target","report":"  exact host report\n"}}
            ]
        })).unwrap();
        let observed = link_companion(&mut snapshot);
        source.update(cx, |authority| {
            // Seed presentation state; native-owner admission is covered by backend tests.
            authority.conversation_mut().apply(PiEvent::Subagents(SubagentEvent::Snapshot(Some(Box::new(snapshot)))));
            authority.conversation_mut().apply(PiEvent::Subagents(SubagentEvent::Observation(ObservationEvent::Snapshot(Some(Box::new(observed))))));
        });
        let resource = source.resource();
        let surface = cx.new(|cx| {
            SubagentsSurface::new(id, resource.clone(), WeakSessionsHandle::default(), cx)
        });
        surface.update(cx, |surface, _| surface.sink = Rc::new(move |_, target, lines, _| {
            let minipi_domain::session::subagents::SubagentInspectionTarget::Observation(target) = target;
            let request = ObservationInspectRequest { request_id: format!("request-{}", sent.borrow().len() + 1), target: target.clone(), limit: lines };
            sent.borrow_mut().push(request.clone()); Ok(minipi_domain::session::subagents::SubagentInspectionRequest::Observation(request))
        }));
        *saved.borrow_mut() = Some((surface.clone(), source));
        gpui_kit::component::Root::new(surface, window, cx)
    });
    let (surface, source) = capture.borrow_mut().take().unwrap();
    draw(cx);
    (surface, source, requests, cx)
}

/// Native wrappers and their one child refer to the same captured execution;
/// workflow containers retain their own identity and contain captured children.
pub(super) fn link_companion(snapshot: &mut SubagentSnapshot) -> ObservationSnapshot {
    let identity = |run: &str, node: &str| json!({"ownerSessionUuid":"surface-owner","providerId":"pi-subagents","runId":run,"nodeId":node});
    let target = |run: &str, node: &str| {
        serde_json::from_value(json!({"ownerSessionUuid":"surface-owner","providerId":"pi-subagents","runId":run,"nodeId":node,"epoch":"epoch"})).unwrap()
    };
    let mut roots = Vec::new();
    for run in &mut snapshot.runs {
        if run.id == "ci" {
            continue;
        }
        let node = if run.id == "one" { "step:0" } else { "root" };
        run.observation_target = Some(target(&run.id, node));
        let mut children = Vec::new();
        for child in &mut run.children {
            child.observation_target = Some(target(&run.id, &child.id));
            if child.id != node {
                children.push(json!({"identity":identity(&run.id, &child.id),"parent":identity(&run.id, node),"kind":"agent","state":child.state,"label":child.label,"freshness":"live","children":[]}));
            }
        }
        roots.push(json!({"identity":identity(&run.id,node),"kind":if run.id == "one" { "agent" } else { "run" },"state":run.state,"label":run.label,"freshness":"live","children":children}));
    }
    snapshot.observation_companion = Some(
        serde_json::from_value(
            json!({"version":1,"ownerSessionUuid":"surface-owner","epoch":"epoch"}),
        )
        .unwrap(),
    );
    serde_json::from_value(json!({"kind":"minipi.subagents.snapshot","version":1,"ownerSessionUuid":"surface-owner","epoch":"epoch","revision":1,"inventoryMode":"native-tree-companion",
        "coverage":{"complete":false,"modes":["single"],"limitations":[]},"roots":roots,"activeExecutions":2,"omitted":{"roots":0,"nodes":0,"history":0}})).unwrap()
}

pub(super) fn snapshot(epoch: &str, revision: u64) -> ObservationSnapshot {
    let identity = |run: &str, node: &str| json!({"ownerSessionUuid":"surface-owner","providerId":"pi-subagents","runId":run,"nodeId":node});
    let roots = ["run-a", "run-b"].map(|run| json!({"identity":identity(run,"root"),"kind":"run","mode":"single","state":"running","label":"single","freshness":"live", "children":[
        {"identity":identity(run,"child:0"),"parent":identity(run,"root"),"kind":"agent","state":"running","label":"worker","freshness":"live","children":[]}
    ]}));
    serde_json::from_value(json!({"kind":"minipi.subagents.snapshot","version":1,"ownerSessionUuid":"surface-owner","epoch":epoch,"revision":revision,
        "coverage":{"complete":false,"modes":["single"],"limitations":[]},"roots":roots,"activeExecutions":2,"omitted":{"roots":0,"nodes":0,"history":0}})).unwrap()
}
