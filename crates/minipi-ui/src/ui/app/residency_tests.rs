//! Production Root navigation with controlled backend transport and real receipts.
use super::AppView;
use crate::domain::{
    SessionId,
    workspace::{
        ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceFileId, WorkspaceId,
        WorkspacePanelPayload,
    },
};
use crate::pi::{
    history::saved::RecordedSelection,
    protocol::{ExtensionUiResponse, decode_record},
    runtime::{
        RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeStatus, RuntimeStopOutcome,
    },
};
use gpui_kit::component::Root;
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use minipi_api::{Query, QueryResult, RequestPoll, SessionKey};
use minipi_backend::{
    app::{AppServices, OwnerShutdownPoll, RuntimeDependencies, StartupConfig},
    sessions::RuntimeAdapter,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[derive(Default)]
struct Trace {
    running: HashMap<SessionId, u64>,
    events: VecDeque<RuntimeEvent>,
    sends: Vec<(SessionId, Value)>,
    starts: Vec<SessionId>,
    stops: Vec<SessionId>,
    stop_gate: Option<Arc<Mutex<mpsc::Receiver<()>>>>,
}
struct Runtime {
    trace: Arc<Mutex<Trace>>,
    sessions: HashSet<SessionId>,
}
impl RuntimeAdapter for Runtime {
    fn status(&self, id: &SessionId) -> RuntimeStatus {
        self.trace
            .lock()
            .unwrap()
            .running
            .get(id)
            .map_or(RuntimeStatus::NotRunning, |generation| {
                RuntimeStatus::Running {
                    generation: *generation,
                }
            })
    }
    fn start_selected(
        &mut self,
        id: SessionId,
        _: &Path,
        _: &Path,
        _: Option<&Path>,
        _: &RecordedSelection,
    ) -> anyhow::Result<u64> {
        let mut trace = self.trace.lock().unwrap();
        let generation = 40 + trace.starts.len() as u64 + 1;
        trace.starts.push(id.clone());
        trace.running.insert(id.clone(), generation);
        self.sessions.insert(id);
        Ok(generation)
    }
    fn send_command(
        &mut self,
        id: &SessionId,
        command: Value,
    ) -> Result<String, RuntimeCommandError> {
        let mut trace = self.trace.lock().unwrap();
        let request = format!("residency-{}", trace.sends.len() + 1);
        let kind = command["type"].as_str().unwrap().to_owned();
        trace.sends.push((id.clone(), command));
        let data = match kind.as_str() {
            "get_state" => {
                json!({"sessionId":id.0,"model":{"provider":"isolated","id":"model","name":"Injected","reasoning":false},"thinkingLevel":"off"})
            }
            "get_entries" => json!({"entries":[]}),
            "get_available_models" => json!({"models":[]}),
            "get_available_thinking_levels" => json!({"levels":["off"]}),
            _ => json!({}),
        };
        let generation = trace.running[id];
        trace.events.push_back(RuntimeEvent {
            session_id: id.clone(),
            generation,
            kind: RuntimeEventKind::Record(decode_record(
                json!({"type":"response","id":request,"command":kind,"success":true,"data":data}),
            )),
        });
        if kind == "prompt" {
            trace.events.push_back(RuntimeEvent {
                session_id: id.clone(),
                generation,
                kind: RuntimeEventKind::Record(decode_record(json!({"type":"agent_start"}))),
            });
        }
        Ok(request)
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: ExtensionUiResponse,
    ) -> Result<(), RuntimeCommandError> {
        Ok(())
    }
    fn stop(&mut self, id: &SessionId, _: Duration) -> RuntimeStopOutcome {
        let gate = {
            let mut trace = self.trace.lock().unwrap();
            trace.stops.push(id.clone());
            trace.stop_gate.clone()
        };
        if let Some(gate) = gate {
            // Sender disconnection releases on assertion unwind; the watchdog
            // also bounds a defective production path without faking a stop.
            let _ = gate.lock().unwrap().recv_timeout(Duration::from_secs(5));
        }
        let generation = self
            .trace
            .lock()
            .unwrap()
            .running
            .remove(id)
            .expect("exact owned generation");
        RuntimeStopOutcome::Stopped {
            session_id: id.clone(),
            generation,
            code: Some(0),
        }
    }
    fn poll(&mut self) -> Vec<RuntimeEvent> {
        let mut trace = self.trace.lock().unwrap();
        let mut result = Vec::new();
        let mut retained = VecDeque::new();
        while let Some(event) = trace.events.pop_front() {
            if self.sessions.contains(&event.session_id) {
                result.push(event);
            } else {
                retained.push_back(event);
            }
        }
        trace.events = retained;
        result
    }
}
fn catalog() -> Result<crate::pi::offline::OfflineSettings, String> {
    serde_json::from_value(json!({"models":[{"provider":"isolated","id":"model","name":"Injected","reasoning":false}],"capabilities":[],"default":{"model":{"provider":"isolated","modelId":"model"},"thinking":"off"}})).map_err(|error| error.to_string())
}
fn fixture(
    cx: &mut TestAppContext,
    reader: crate::pi::offline::OfflineReader,
    restored: bool,
) -> (
    tempfile::TempDir,
    Entity<AppView>,
    [WorkspaceId; 2],
    Arc<Mutex<Trace>>,
    &mut VisualTestContext,
) {
    crate::ui::test_support::app::init_themed_app(cx);
    let directory = tempfile::tempdir().unwrap();
    let ids = [
        WorkspaceId::parse("residency-a").unwrap(),
        WorkspaceId::parse("residency-b").unwrap(),
    ];
    let mut state = crate::persistence::UiStateV3::default();
    for (index, id) in ids.iter().enumerate() {
        let root = directory.path().join(format!("project-{index}"));
        std::fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        std::fs::write(root.join("draft.txt"), "original editor\n").unwrap();
        let project = ProjectId::from_persisted_path(&root).unwrap();
        state.projects.insert(
            project.clone(),
            ProjectMetadata {
                id: project.clone(),
                display_name: format!("Project {index}"),
                description: None,
            },
        );
        state.project_order.push(project.clone());
        state.workspaces.insert(
            id.clone(),
            WorkspaceDefinition {
                id: id.clone(),
                project_id: project,
                name: format!("Workspace {index}"),
                session_ids: vec![],
            },
        );
        state.workspace_order.push(id.clone());
        state.snapshots.insert(
            id.clone(),
            crate::workspaces::dock::WorkspaceSnapshot::for_workspace(id.clone(), &root),
        );
    }
    state.active_workspace = Some(ids[0].clone());
    if restored {
        use crate::workspaces::dock::{
            PanelSnapshot, PanelSnapshotInfo, SessionHistoryState, SessionWorkspaceState,
            encode_panel_snapshot,
        };
        let sessions = [
            SessionId("restore-one".into()),
            SessionId("restore-two".into()),
        ];
        for id in &sessions {
            state.assign_session(&ids[0], id.clone()).unwrap();
        }
        let snapshot = state.snapshots.get_mut(&ids[0]).unwrap();
        snapshot.dock.center.children = vec![PanelSnapshot {
            panel_name: "TabPanel".into(),
            children: sessions
                .iter()
                .map(|id| encode_panel_snapshot(&WorkspacePanelPayload::Session(id.clone())))
                .collect(),
            info: PanelSnapshotInfo::Tabs { active_index: 0 },
        }];
        snapshot.dock.center.info = PanelSnapshotInfo::Stack {
            sizes: vec![600.],
            axis: 0,
        };
        for id in sessions {
            snapshot.sessions.insert(
                id,
                SessionWorkspaceState {
                    history: SessionHistoryState::Pathless,
                    name: None,
                    prompt_draft: "restored draft".into(),
                    model: None,
                    thinking_level: None,
                },
            );
        }
    }
    let trace = Arc::new(Mutex::new(Trace::default()));
    let observed = trace.clone();
    let services = AppServices::from_config_with_runtime_dependencies(
        StartupConfig {
            metadata_path: directory.path().join("metadata.json"),
            session_root_override: Some(directory.path().join("sessions")),
        },
        RuntimeDependencies::new(
            move || {
                Box::new(Runtime {
                    trace: observed.clone(),
                    sessions: HashSet::new(),
                })
            },
            reader,
        ),
    );
    services.metadata_store.save(&state).unwrap();
    minipi_backend::app::activate_for_desktop(&services.metadata_store, &services.draft_store)
        .unwrap();
    let capture = std::rc::Rc::new(std::cell::RefCell::new(None));
    let captured = capture.clone();
    let (_root, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| AppView::test_with_services(window, cx, services));
        *captured.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = capture.borrow_mut().take().unwrap();
    (directory, view, ids, trace, cx)
}
fn wait(
    view: &Entity<AppView>,
    cx: &mut VisualTestContext,
    predicate: impl Fn(&AppView, &gpui_kit::App) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        if view.read_with(cx, |view, cx| predicate(view, cx)) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "production state stalled: {:?}",
            view.read_with(cx, |view, cx| (
                view.shell.latest_banner().map(str::to_owned),
                view.saved.metadata.active_workspace.clone(),
                view.workspace.catalog_pending,
                view.workspace.restore_pending_sessions.clone(),
                view.workspace
                    .workspace_teardown
                    .as_ref()
                    .and_then(|state| state.error.clone()),
                view.session_ui
                    .sessions
                    .as_ref()
                    .map(|controller| controller.borrow().readiness_diagnostic(cx))
            ))
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn click(view: &Entity<AppView>, id: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.click(id.to_owned(), cx));
    wait(view, cx, |view, _| !view.workspace.selection_pending);
}
fn paint(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}
fn snapshot(
    handle: &minipi_api::BackendHandle,
    session: &SessionKey,
) -> minipi_api::snapshots::SessionSnapshot {
    let RequestPoll::Ready(Ok(QueryResult::Session(snapshot))) = handle
        .query(Query::Session {
            session: session.clone(),
        })
        .unwrap()
        .wait_timeout(Duration::from_secs(2))
        .unwrap()
    else {
        panic!("genuine query did not settle")
    };
    *snapshot
}
fn cleanup(view: &Entity<AppView>, cx: &mut VisualTestContext) {
    let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone().unwrap());
    owner
        .lock()
        .unwrap()
        .begin_shutdown(Duration::from_secs(2))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match owner.lock().unwrap().poll_shutdown().unwrap() {
            OwnerShutdownPoll::Complete => return,
            OwnerShutdownPoll::Failed(error) => panic!("{error}"),
            OwnerShutdownPoll::Pending => assert!(Instant::now() < deadline),
        };
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn start_session(
    view: &Entity<AppView>,
    cx: &mut VisualTestContext,
) -> (
    SessionId,
    minipi_api::BackendHandle,
    minipi_api::WorkspaceKey,
) {
    click(view, "new-session", cx);
    wait(view, cx, |view, _| {
        view.initial_workspace_ready()
            && view
                .session_ui
                .sessions
                .as_ref()
                .is_some_and(|controller| controller.borrow().open_count() == 1)
    });
    let (id, handle, key) = view.read_with(cx, |view, _| {
        let (handle, key) = view.catalog_source().unwrap();
        (
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow()
                .open_ids()[0]
                .clone(),
            handle,
            key,
        )
    });
    view.update(cx, |view, cx| {
        assert!(matches!(
            view.session_ui
                .sessions
                .as_ref()
                .unwrap()
                .borrow_mut()
                .submit_prompt(&id, "original scoped work", cx),
            Ok(_) | Err(crate::ui::sessions::controller::CommandFeedback::Deferred)
        ))
    });
    // Runtime delivery can precede the runtime opening's history response.
    // Read current producer readiness, not the UI's sticky initial-ready bit,
    // before capturing a close proof which includes its source revision.
    wait(view, cx, |view, cx| {
        view.session_resource(&id)
            .is_some_and(|resource| resource.read(cx).has_active_work())
            && handle
                .snapshot_subscribe(vec![], None)
                .ok()
                .is_some_and(|bootstrap| {
                    bootstrap
                        .snapshot
                        .sessions
                        .iter()
                        .find(|session| session.key.session == id)
                        .is_some_and(|session| {
                            session.opening.as_ref().is_some_and(|opening| {
                                !opening.history_loading && opening.history_error.is_none()
                            }) && session.settings.operation.is_none()
                                && !session.settings.catalog_loading
                        })
                })
    });
    (id, handle, key)
}

#[gpui_kit::test]
fn product_close_keeps_original_a_owner_through_b_drain_and_return(cx: &mut TestAppContext) {
    product_close_across_navigation(cx, false);
}

#[gpui_kit::test]
fn held_owner_keeps_paint_and_latest_navigation_before_release(cx: &mut TestAppContext) {
    let (_directory, view, ids, _trace, cx) = fixture(cx, Arc::new(|_| catalog()), false);
    wait(&view, cx, |view, _| {
        view.initial_workspace_ready() && view.session_ui.sessions.is_some()
    });
    let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone().unwrap());
    let (release, held) = mpsc::channel();
    let (ready, locked) = mpsc::channel();
    let holding = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let worker_holding = holding.clone();
    let worker_owner = owner.clone();
    let worker = std::thread::spawn(move || {
        let _guard = worker_owner.lock().unwrap();
        worker_holding.store(true, std::sync::atomic::Ordering::Release);
        ready.send(()).unwrap();
        let _ = held.recv_timeout(Duration::from_secs(2));
        worker_holding.store(false, std::sync::atomic::Ordering::Release);
    });
    locked.recv_timeout(Duration::from_secs(1)).unwrap();
    let before = Instant::now();
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(ids[1].clone(), window, cx)
    });
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(ids[0].clone(), window, cx)
    });
    paint(cx);
    assert!(
        before.elapsed() < Duration::from_secs(1),
        "GPUI waited for held owner"
    );
    assert!(
        holding.load(std::sync::atomic::Ordering::Acquire),
        "paint/navigation must precede physical owner release"
    );
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.active_workspace.as_ref(), Some(&ids[0]))
    });
    release.send(()).unwrap();
    worker.join().unwrap();
    wait(&view, cx, |view, _| !view.workspace.selection_pending);
    cleanup(&view, cx);
}

#[gpui_kit::test]
fn held_registry_keeps_owner_paint_cancel_and_original_navigation_deadline(
    cx: &mut TestAppContext,
) {
    let (_directory, view, ids, trace, cx) = fixture(cx, Arc::new(|_| catalog()), false);
    wait(&view, cx, |view, _| {
        view.initial_workspace_ready() && view.session_ui.sessions.is_some()
    });
    let (a, handle_a, key_a) = start_session(&view, cx);
    let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone().unwrap());
    let registry = view.read_with(cx, |view, _| {
        view.saved.owner_identity.as_ref().unwrap().registry.clone()
    });
    let (ready, locked) = mpsc::channel();
    let (release, held) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        registry.hold_state_for_test(ready, held, Duration::from_secs(3))
    });
    locked.recv_timeout(Duration::from_secs(1)).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(ids[1].clone(), window, cx)
    });
    let deadline = view.read_with(cx, |view, _| view.workspace.selection_deadline.unwrap());
    paint(cx);
    assert!(
        owner.try_lock().is_ok(),
        "registry contention must not monopolize owner"
    );
    assert_eq!(
        owner.try_lock().unwrap().workspace_tokens().len(),
        1,
        "held registry cannot admit B slot"
    );
    view.update_in(cx, |view, window, cx| {
        view.request_window_close(window, cx);
    });
    paint(cx);
    cx.update(|window, cx| window.click("cancel", cx));
    paint(cx);
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(ids[0].clone(), window, cx)
    });
    paint(cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.workspace.selection_deadline, Some(deadline));
        assert!(view.shutdown.owner_admission.is_none());
        assert!(view.shutdown.pending_native_close.is_none());
    });
    assert!(trace.lock().unwrap().stops.is_empty());
    assert!(
        matches!(
            view.read_with(cx, |view, _| view
                .saved
                .owner_identity
                .as_ref()
                .unwrap()
                .registry
                .try_snapshot()
                .unwrap()),
            minipi_backend::workspaces::RegistryAccess::WouldBlock
        ),
        "paint/Cancel precede registry release"
    );
    release.send(()).unwrap();
    worker.join().unwrap();
    wait(&view, cx, |view, _| {
        matches!(
            view.shutdown.session_shutdown,
            crate::ui::shell::close::SessionShutdown::Idle
        )
    });
    assert_eq!(
        owner.lock().unwrap().workspace_tokens().len(),
        1,
        "cancelled unadmitted B cannot create slot"
    );
    assert!(
        snapshot(
            &handle_a,
            &SessionKey {
                workspace: key_a,
                session: a
            }
        )
        .generation
        .is_some()
    );
    click(&view, ids[1].as_str(), cx);
    wait(&view, cx, |view, _| view.initial_workspace_ready());
    assert_eq!(owner.lock().unwrap().workspace_tokens().len(), 2);
    cleanup(&view, cx);
}

#[gpui_kit::test]
fn held_owner_native_ok_cancel_preserves_original_intent_and_deadline(cx: &mut TestAppContext) {
    use crate::ui::sessions::controller::CloseDecisionStatus;
    let (_directory, view, _ids, trace, cx) = fixture(cx, Arc::new(|_| catalog()), false);
    wait(&view, cx, |view, _| {
        view.initial_workspace_ready() && view.session_ui.sessions.is_some()
    });
    let (a, _, _) = start_session(&view, cx);
    let controller = view.read_with(cx, |view, _| view.session_ui.sessions.clone().unwrap());
    view.update_in(cx, |view, window, cx| {
        view.request_window_close(window, cx);
    });
    wait(&view, cx, |_, _| {
        controller
            .borrow()
            .backend_close_key(&a)
            .is_some_and(|key| {
                matches!(
                    controller.borrow().backend_close_status(&key),
                    Some(CloseDecisionStatus::Prepared { .. })
                )
            })
    });
    let intent = controller.borrow().backend_close_key(&a).unwrap();
    let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone().unwrap());
    let (ready, locked) = mpsc::channel();
    let (release, held) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _guard = owner.lock().unwrap();
        ready.send(()).unwrap();
        let _ = held.recv_timeout(Duration::from_secs(3));
    });
    locked.recv_timeout(Duration::from_secs(1)).unwrap();
    paint(cx);
    cx.update(|window, cx| window.click("ok", cx));
    let deadline = view.read_with(cx, |view, _| view.shutdown.finalization_deadline.unwrap());
    paint(cx);
    view.read_with(cx, |view, _| {
        assert!(view.shutdown.pending_native_close.is_some());
        assert!(view.shutdown.owner_admission.is_none());
        assert_eq!(view.shutdown.finalization_deadline, Some(deadline));
    });
    assert_eq!(controller.borrow().backend_close_key(&a), Some(intent));
    cx.update(|window, cx| window.click("cancel", cx));
    paint(cx);
    view.read_with(cx, |view, _| {
        assert!(view.shutdown.pending_native_close.is_none())
    });
    assert!(trace.lock().unwrap().stops.is_empty());
    assert!(
        release.send(()).is_ok(),
        "Cancel/paint precede owner release"
    );
    worker.join().unwrap();
    wait(&view, cx, |view, _| {
        matches!(
            view.shutdown.session_shutdown,
            crate::ui::shell::close::SessionShutdown::Idle
        )
    });
    assert!(controller.borrow().is_open(&a));
    assert!(trace.lock().unwrap().stops.is_empty());
    cleanup(&view, cx);
}

#[gpui_kit::test]
fn native_hold_cleanup_reclaims_only_original_token_after_owner_release(cx: &mut TestAppContext) {
    let (_directory, view, _ids, _trace, cx) = fixture(cx, Arc::new(|_| catalog()), false);
    wait(&view, cx, |view, _| {
        view.initial_workspace_ready() && view.session_ui.sessions.is_some()
    });
    let deadline = view.update(cx, |view, cx| {
        view.hold_native_owner_admission(cx).unwrap().unwrap()
    });
    let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone().unwrap());
    let original = owner
        .lock()
        .unwrap()
        .hold_shutdown_admission(deadline)
        .unwrap();
    let worker_owner = owner.clone();
    let (ready, locked) = mpsc::channel();
    let (release, held) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _guard = worker_owner.lock().unwrap();
        ready.send(()).unwrap();
        let _ = held.recv_timeout(Duration::from_secs(3));
    });
    locked.recv_timeout(Duration::from_secs(1)).unwrap();
    let before = Instant::now();
    view.update(cx, |view, cx| view.cancel_native_session_owners(cx));
    paint(cx);
    assert!(before.elapsed() < Duration::from_secs(1));
    release.send(()).unwrap();
    worker.join().unwrap();
    for _ in 0..5 {
        cx.background_executor
            .advance_clock(Duration::from_millis(2));
        cx.run_until_parked();
    }
    // A fresh token proves the original hold was withdrawn. Cleanup must not
    // consume this replacement; both identities come from the real owner.
    let replacement = owner
        .lock()
        .unwrap()
        .hold_shutdown_admission(deadline)
        .unwrap();
    assert_ne!(replacement, original);
    assert!(!owner.lock().unwrap().cancel_shutdown_admission(&original));
    assert!(
        owner
            .lock()
            .unwrap()
            .cancel_shutdown_admission(&replacement)
    );
    cleanup(&view, cx);
}

#[gpui_kit::test]
fn product_close_completes_in_hidden_a_without_changing_b(cx: &mut TestAppContext) {
    product_close_across_navigation(cx, true);
}

#[gpui_kit::test]
fn late_original_product_close_marker_cannot_remove_reopened_same_id(cx: &mut TestAppContext) {
    let (_directory, view, _ids, trace, cx) = fixture(cx, Arc::new(|_| catalog()), false);
    wait(&view, cx, |view, _| {
        view.initial_workspace_ready() && view.session_ui.sessions.is_some()
    });
    let (a, _, _) = start_session(&view, cx);
    let controller = view.read_with(cx, |view, _| view.session_ui.sessions.clone().unwrap());
    let original = controller.borrow().resource(&a).unwrap().clone();
    let summary = original.read_with(cx, |resource, _| resource.summary().clone());
    let (release, held) = mpsc::channel();
    trace.lock().unwrap().stop_gate = Some(Arc::new(Mutex::new(held)));
    view.update(cx, |view, cx| {
        view.request_session_close(&a, cx);
        view.request_session_close(&a, cx);
        assert_eq!(view.shutdown.product_closes.len(), 1);
    });
    // Preparing is not an actionable OK. Await the exact original token,
    // then paint one decision; never retry a terminal refusal here.
    let intent = controller.borrow().backend_close_key(&a).unwrap();
    wait(&view, cx, |_, _| {
        matches!(
            controller.borrow().backend_close_status(&intent),
            Some(crate::ui::sessions::controller::CloseDecisionStatus::Prepared { .. })
        )
    });
    paint(cx);
    cx.update(|window, cx| window.click("ok", cx));
    wait(&view, cx, |_, _| {
        trace.lock().unwrap().stops == vec![a.clone()]
    });
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        // Match the real AppView producer context: resource observers defer
        // until its borrow ends. Reopen after actual completion, before shell
        // bookkeeping consumes the original marker, in this same update.
        let reopened = view.update_in(cx, |_, window, cx| {
            controller.borrow_mut().drain(cx);
            if controller.borrow().is_open(&a) {
                return false;
            }
            controller
                .borrow_mut()
                .open_retained(summary.clone(), window, cx);
            true
        });
        if reopened {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let replacement = controller.borrow().resource(&a).unwrap().clone();
    assert_ne!(replacement.entity_id(), original.entity_id());
    wait(&view, cx, |view, _| view.shutdown.product_closes.is_empty());
    assert_eq!(
        controller.borrow().resource(&a).unwrap().entity_id(),
        replacement.entity_id()
    );
    assert_eq!(trace.lock().unwrap().stops, vec![a]);
    trace.lock().unwrap().stop_gate = None;
    cleanup(&view, cx);
}

fn product_close_across_navigation(cx: &mut TestAppContext, hidden: bool) {
    let (_directory, view, ids, trace, cx) = fixture(cx, Arc::new(|_| catalog()), false);
    wait(&view, cx, |view, _| {
        view.initial_workspace_ready() && view.session_ui.sessions.is_some()
    });
    let (a, _, key_a) = start_session(&view, cx);
    let controller_a = view.read_with(cx, |view, _| view.session_ui.sessions.clone().unwrap());
    click(&view, ids[1].as_str(), cx);
    wait(&view, cx, |view, _| view.initial_workspace_ready());
    let (b, handle_b, key_b) = start_session(&view, cx);
    let controller_b = view.read_with(cx, |view, _| view.session_ui.sessions.clone().unwrap());
    let resource_b = controller_b.borrow().resource(&b).unwrap().clone();
    let lease_b = snapshot(
        &handle_b,
        &SessionKey {
            workspace: key_b.clone(),
            session: b.clone(),
        },
    )
    .generation;
    click(&view, ids[0].as_str(), cx);
    let (release, held) = mpsc::channel();
    trace.lock().unwrap().stop_gate = Some(Arc::new(Mutex::new(held)));
    view.update(cx, |view, cx| view.request_session_close(&a, cx));
    wait(&view, cx, |_, _| {
        controller_a.borrow().backend_close_key(&a).is_some()
    });
    paint(cx);
    cx.update(|window, cx| window.click("ok", cx));
    wait(&view, cx, |_, _| {
        trace.lock().unwrap().stops == vec![a.clone()]
    });
    // Route the ordinary selection command while the accepted stop dialog is
    // still reporting pending. The dialog overlay consumes pointer clicks.
    view.update_in(cx, |view, window, cx| {
        view.request_workspace_switch(ids[1].clone(), window, cx)
    });
    wait(&view, cx, |view, _| {
        view.saved.metadata.active_workspace.as_ref() == Some(&ids[1])
            && !view.workspace.selection_pending
    });
    paint(cx);
    view.read_with(cx, |view, _| {
        assert!(
            view.shutdown.closing_sessions.contains(&a),
            "B absence cannot settle original A close"
        );
        assert!(controller_a.borrow().is_open(&a));
        assert!(std::rc::Rc::ptr_eq(
            view.session_ui.sessions.as_ref().unwrap(),
            &controller_b
        ));
        assert_eq!(
            controller_b.borrow().resource(&b).unwrap().entity_id(),
            resource_b.entity_id()
        );
    });
    if !hidden {
        view.update_in(cx, |view, window, cx| {
            view.request_workspace_switch(ids[0].clone(), window, cx)
        });
        wait(&view, cx, |view, _| {
            view.saved.metadata.active_workspace.as_ref() == Some(&ids[0])
                && !view.workspace.selection_pending
        });
    }
    release.send(()).unwrap();
    wait(&view, cx, |view, _| {
        !view.shutdown.closing_sessions.contains(&a)
    });
    assert!(!controller_a.borrow().is_open(&a));
    if hidden {
        view.read_with(cx, |view, _| {
            let resident = &view.workspace.residents[&key_a];
            assert!(!resident.dock.as_ref().unwrap().is_registered(
                &crate::domain::workspace::WorkspaceTabKey::session(a.clone())
            ));
            assert!(!resident.sessions.bound_panels.contains(&a));
        });
        click(&view, ids[0].as_str(), cx);
    }
    view.read_with(cx, |view, _| {
        assert!(
            !view
                .workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .is_registered(&crate::domain::workspace::WorkspaceTabKey::session(
                    a.clone()
                ))
        );
        assert!(!view.session_ui.bound_panels.contains(&a));
        assert!(!view.session_ui.catalog.active_order.contains(&a));
        assert!(
            !view.saved.metadata.snapshots[&ids[0]]
                .sessions
                .contains_key(&a)
        );
    });
    click(&view, ids[1].as_str(), cx);
    click(&view, ids[0].as_str(), cx);
    assert!(!controller_a.borrow().is_open(&a));
    assert_eq!(
        snapshot(
            &handle_b,
            &SessionKey {
                workspace: key_b,
                session: b.clone()
            }
        )
        .generation,
        lease_b
    );
    assert_eq!(
        controller_b.borrow().resource(&b).unwrap().entity_id(),
        resource_b.entity_id()
    );
    assert_eq!(trace.lock().unwrap().stops, vec![a]);
    trace.lock().unwrap().stop_gate = None;
    cleanup(&view, cx);
}

#[gpui_kit::test]
fn hidden_removal_cancel_then_commit_preserves_unrelated_b_and_durable_dirty_draft(
    cx: &mut TestAppContext,
) {
    use crate::ui::workspace::teardown::RemovalTarget;
    let (_directory, view, ids, trace, cx) = fixture(cx, Arc::new(|_| catalog()), false);
    wait(&view, cx, |view, _| {
        view.initial_workspace_ready() && view.session_ui.sessions.is_some()
    });
    let (a, _handle_a, _key_a) = start_session(&view, cx);
    let surface = view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    let file = WorkspaceFileId::new("draft.txt").unwrap();
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&file, window, cx)
    });
    wait(&view, cx, |_, cx| {
        surface
            .read(cx)
            .resource_for_test(&file, cx)
            .is_some_and(|resource| resource.read(cx).editor().is_some())
    });
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&file, "retained dirty ", window, cx)
    });
    let captured = surface.read_with(cx, |surface, cx| {
        surface.snapshot_drafts(cx).unwrap()[0].text.clone()
    });
    click(&view, ids[1].as_str(), cx);
    wait(&view, cx, |view, _| view.initial_workspace_ready());
    let (b, handle_b, key_b) = start_session(&view, cx);
    let lease_b = snapshot(
        &handle_b,
        &SessionKey {
            workspace: key_b.clone(),
            session: b.clone(),
        },
    )
    .generation;
    let controller_b = view.read_with(cx, |view, _| view.session_ui.sessions.clone().unwrap());
    view.update(cx, |view, cx| {
        assert!(view.begin_workspace_removal(RemovalTarget::Workspace(ids[0].clone()), cx))
    });
    wait(&view, cx, |view, cx| {
        view.removal_file_decision(cx).is_some()
    });
    let file_cancelled = view.read_with(cx, |view, cx| view.removal_file_decision(cx).unwrap());
    paint(cx);
    cx.update(|window, cx| window.click("workspace-removal-file-discard", cx));
    wait(&view, cx, |view, cx| {
        view.removal_file_decision(cx).is_none()
    });
    wait(&view, cx, |view, _| view.removal_decision().is_some());
    let cancelled = view.read_with(cx, |view, _| view.removal_decision().unwrap());
    assert_eq!(cancelled.session, a);
    assert!(trace.lock().unwrap().stops.is_empty());
    view.update(cx, |view, cx| {
        assert!(view.decide_workspace_removal(&cancelled, false, cx))
    });
    wait(&view, cx, |view, _| {
        view.workspace.workspace_teardown.is_none()
    });
    assert!(surface.read_with(cx, |surface, cx| {
        surface
            .resource_for_test(&file, cx)
            .unwrap()
            .read(cx)
            .is_dirty()
    }));
    assert!(trace.lock().unwrap().stops.is_empty());
    view.update(cx, |view, cx| {
        assert!(!view.decide_workspace_removal(&cancelled, true, cx));
        assert!(view.begin_workspace_removal(RemovalTarget::Workspace(ids[0].clone()), cx));
    });
    wait(&view, cx, |view, cx| {
        view.removal_file_decision(cx).is_some()
    });
    let file_confirmed = view.read_with(cx, |view, cx| view.removal_file_decision(cx).unwrap());
    view.update_in(cx, |view, window, cx| {
        assert!(!view.decide_workspace_removal_file(
            &file_cancelled,
            crate::files::CloseDecision::Discard,
            window,
            cx
        ))
    });
    paint(cx);
    cx.update(|window, cx| window.click("workspace-removal-file-discard", cx));
    wait(&view, cx, |view, cx| {
        view.removal_file_decision(cx).is_none()
    });
    view.update_in(cx, |view, window, cx| {
        assert!(!view.decide_workspace_removal_file(
            &file_confirmed,
            crate::files::CloseDecision::Discard,
            window,
            cx
        ))
    });
    wait(&view, cx, |view, _| view.removal_decision().is_some());
    let confirmed = view.read_with(cx, |view, _| view.removal_decision().unwrap());
    view.update(cx, |view, cx| {
        assert!(!view.decide_workspace_removal(&cancelled, true, cx));
        assert!(view.decide_workspace_removal(&confirmed, true, cx));
        assert!(!view.decide_workspace_removal(&confirmed, true, cx));
    });
    wait(&view, cx, |view, _| {
        view.workspace.workspace_teardown.is_none()
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.active_workspace.as_ref(), Some(&ids[1]));
        assert!(!view.saved.metadata.workspaces.contains_key(&ids[0]));
        assert!(std::rc::Rc::ptr_eq(
            &controller_b,
            view.session_ui.sessions.as_ref().unwrap()
        ));
        assert_eq!(
            view.saved
                .draft_store
                .load(&ids[0], &file)
                .unwrap()
                .unwrap()
                .text,
            captured
        );
    });
    assert_eq!(
        snapshot(
            &handle_b,
            &SessionKey {
                workspace: key_b,
                session: b
            }
        )
        .generation,
        lease_b
    );
    assert_eq!(trace.lock().unwrap().stops, vec![a]);
    assert_eq!(trace.lock().unwrap().starts.len(), 2);
    cleanup(&view, cx);
}

#[gpui_kit::test]
fn root_navigation_retains_backend_output_composer_and_editor_through_b_none_a(
    cx: &mut TestAppContext,
) {
    let (_directory, view, ids, trace, cx) = fixture(cx, Arc::new(|_| catalog()), false);
    wait(&view, cx, |view, _| {
        view.initial_workspace_ready() && view.session_ui.sessions.is_some()
    });
    click(&view, "new-session", cx);
    wait(&view, cx, |view, _| {
        view.session_ui
            .sessions
            .as_ref()
            .unwrap()
            .borrow()
            .open_count()
            == 1
            && view.initial_workspace_ready()
    });
    let (controller, id, handle, key, panel, surface, dock) = view.read_with(cx, |view, cx| {
        let controller = view.session_ui.sessions.clone().unwrap();
        let id = controller.borrow().open_ids()[0].clone();
        let (handle, key) = view.catalog_source().unwrap();
        let panel = controller.borrow().panel(&id).unwrap().clone();
        let surface = view.file_ui.files_surface.clone().unwrap();
        let dock = view
            .workspace
            .workspace_dock
            .as_ref()
            .unwrap()
            .area()
            .entity_id();
        assert!(panel.read(cx).restored_composer_value(cx).is_empty());
        (controller, id, handle, key, panel, surface, dock)
    });
    let result = view.update(cx, |_, cx| {
        controller
            .borrow_mut()
            .submit_prompt(&id, "original prompt", cx)
    });
    assert!(matches!(
        result,
        Ok(_) | Err(crate::ui::sessions::controller::CommandFeedback::Deferred)
    ));
    let session = SessionKey {
        workspace: key.clone(),
        session: id.clone(),
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    while snapshot(&handle, &session).generation.is_none() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let lease = snapshot(&handle, &session).generation.unwrap();
    wait(&view, cx, |view, cx| {
        view.initial_workspace_ready()
            && view
                .session_resource(&id)
                .is_some_and(|resource| resource.read(cx).has_runtime())
    });
    paint(cx);
    let focus = panel.read_with(cx, |panel, cx| panel.composer_focus_handle(cx));
    cx.update(|window, cx| focus.focus(window, cx));
    cx.update(|window, cx| window.input("retained composer 中文", cx));
    cx.run_until_parked();
    assert_eq!(
        panel.read_with(cx, |panel, cx| panel.restored_composer_value(cx)),
        "retained composer 中文"
    );
    let composer = panel.read_with(cx, |panel, cx| panel.locale_composer_probe(cx).0);
    let file = WorkspaceFileId::new("draft.txt").unwrap();
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&file, window, cx);
    });
    wait(&view, cx, |_, cx| {
        surface
            .read(cx)
            .resource_for_test(&file, cx)
            .is_some_and(|resource| resource.read(cx).editor().is_some())
    });
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&file, "dirty ", window, cx)
    });
    let editor = surface.read_with(cx, |surface, cx| {
        surface
            .resource_for_test(&file, cx)
            .unwrap()
            .read(cx)
            .editor()
            .unwrap()
            .entity_id()
    });
    click(&view, ids[1].as_str(), cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.saved.metadata.active_workspace.as_ref(), Some(&ids[1]));
        assert!(view.workspace.workspace_switch_state.is_none());
        assert!(view.shutdown.product_close_decision.is_none());
    });
    let before = trace.lock().unwrap().sends.len();
    drop(handle.snapshot_subscribe(vec![], None).unwrap());
    let text = "complete hidden output 中文\n";
    trace.lock().unwrap().events.push_back(RuntimeEvent {
        session_id: id.clone(),
        generation: lease,
        kind: RuntimeEventKind::Record(decode_record(
            json!({"type":"message_end","message":{"role":"user","content":text}}),
        )),
    });
    // No GPUI tick, poll, frame or live test observation while backend progresses.
    let deadline = Instant::now() + Duration::from_secs(2);
    while !snapshot(&handle,&session).conversation.timeline.iter().any(|item| matches!(item,crate::domain::TimelineItem::Message(message) if message.raw["content"]==text)) { assert!(Instant::now()<deadline); std::thread::sleep(Duration::from_millis(2)); }
    assert_eq!(snapshot(&handle, &session).generation, Some(lease));
    assert_eq!(trace.lock().unwrap().starts.len(), 1);
    assert!(trace.lock().unwrap().stops.is_empty());
    assert_eq!(trace.lock().unwrap().sends.len(), before);
    view.update_in(cx, |view, window, cx| {
        view.clear_workspace_selection(window, cx)
    });
    wait(&view, cx, |view, _| !view.workspace.selection_pending);
    assert!(view.read_with(cx, |view, _| view.saved.metadata.active_workspace.is_none()));
    click(&view, ids[0].as_str(), cx);
    view.read_with(cx, |view, cx| {
        assert!(std::rc::Rc::ptr_eq(
            view.session_ui.sessions.as_ref().unwrap(),
            &controller
        ));
        assert_eq!(
            view.catalog_source().unwrap().0.identity(),
            handle.identity()
        );
        assert_eq!(
            view.workspace
                .workspace_dock
                .as_ref()
                .unwrap()
                .area()
                .entity_id(),
            dock
        );
        assert_eq!(
            view.file_ui.files_surface.as_ref().unwrap().entity_id(),
            surface.entity_id()
        );
        assert_eq!(panel.read(cx).locale_composer_probe(cx).0, composer);
        assert_eq!(
            panel.read(cx).restored_composer_value(cx),
            "retained composer 中文"
        );
        let resource = surface.read(cx).resource_for_test(&file, cx).unwrap();
        assert!(resource.read(cx).is_dirty());
        assert_eq!(resource.read(cx).editor().unwrap().entity_id(), editor);
        assert!(view.initial_workspace_ready());
    });
    cleanup(&view, cx);
}

#[gpui_kit::test]
fn all_restored_settings_loading_and_stale_catalog_stay_workspace_scoped(cx: &mut TestAppContext) {
    let (first_tx, first_rx) = mpsc::channel();
    let (second_tx, second_rx) = mpsc::channel();
    let gates = Arc::new(Mutex::new(VecDeque::from([first_rx, second_rx])));
    let readers = gates.clone();
    let (_directory, view, ids, _trace, cx) = fixture(
        cx,
        Arc::new(move |_| {
            let gate = readers.lock().unwrap().pop_front();
            if let Some(gate) = gate {
                gate.recv_timeout(Duration::from_secs(5))
                    .map_err(|error| error.to_string())?;
            }
            catalog()
        }),
        true,
    );
    wait(&view, cx, |view, _| {
        view.saved.metadata_ready
            && view
                .session_ui
                .sessions
                .as_ref()
                .is_some_and(|controller| controller.borrow().open_count() == 2)
            && !view.workspace.catalog_pending
    });
    assert!(!view.read_with(cx, |view, _| view.initial_workspace_ready()));
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| {
        assert!(
            window
                .find("workspace-initial-loading")
                .bounds()
                .size
                .height
                > gpui_kit::px(0.)
        );
    });
    first_tx.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        view.update_in(cx, |view, window, cx| {
            view.poll_updates(window, cx);
        });
        if gates.lock().unwrap().is_empty() {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(
        !view.read_with(cx, |view, _| view.initial_workspace_ready()),
        "one restored session cannot reveal the dock"
    );
    click(&view, ids[1].as_str(), cx);
    wait(&view, cx, |view, _| view.initial_workspace_ready());
    let generation = view.read_with(cx, |view, _| view.background.catalog_generation);
    view.update_in(cx, |view, window, cx| {
        view.apply_background_event(
            crate::ui::shell::background::BackgroundEvent::Sessions(
                Some(ids[0].clone()),
                generation,
                Err("late A".into()),
            ),
            window,
            cx,
        )
    });
    assert!(view.read_with(cx, |view, _| view.initial_workspace_ready()));
    second_tx.send(()).unwrap();
    click(&view, ids[0].as_str(), cx);
    wait(&view, cx, |view, _| view.initial_workspace_ready());
    view.read_with(cx, |view, cx| {
        let mut state = view.saved.metadata.clone();
        view.capture_selected_workspace_snapshot(&mut state, cx)
            .unwrap();
        assert!(
            !serde_json::to_string(&state.snapshots[&ids[0]].dock)
                .unwrap()
                .contains("loading")
        );
    });
    cleanup(&view, cx);
}

#[gpui_kit::test]
fn restored_settings_errors_settle_initial_loading_and_none_keeps_dirty_draft(
    cx: &mut TestAppContext,
) {
    let (_directory, view, ids, _trace, cx) = fixture(
        cx,
        Arc::new(|_| Err("controlled catalog read failure".into())),
        true,
    );
    wait(&view, cx, |view, _| {
        view.initial_workspace_ready()
            && view
                .session_ui
                .sessions
                .as_ref()
                .is_some_and(|controller| controller.borrow().open_count() == 2)
    });
    let surface = view.read_with(cx, |view, _| view.file_ui.files_surface.clone().unwrap());
    let file = WorkspaceFileId::new("draft.txt").unwrap();
    surface.update_in(cx, |surface, window, cx| {
        surface.open_file(&file, window, cx)
    });
    wait(&view, cx, |_, cx| {
        surface
            .read(cx)
            .resource_for_test(&file, cx)
            .is_some_and(|resource| resource.read(cx).editor().is_some())
    });
    surface.update_in(cx, |surface, window, cx| {
        surface.edit_for_test(&file, "draft before None ", window, cx)
    });
    let captured = surface.read_with(cx, |surface, cx| {
        surface.snapshot_drafts(cx).unwrap()[0].text.clone()
    });
    let store = view.read_with(cx, |view, _| view.saved.draft_store.clone());
    view.update_in(cx, |view, window, cx| {
        view.clear_workspace_selection(window, cx)
    });
    wait(&view, cx, |view, _| {
        !view.workspace.selection_pending
            && view.initial_workspace_ready()
            && store
                .load(&ids[0], &file)
                .unwrap()
                .is_some_and(|draft| draft.text == captured)
    });
    assert!(view.read_with(cx, |view, _| view.saved.metadata.active_workspace.is_none()));
    click(&view, ids[0].as_str(), cx);
    wait(&view, cx, |view, _| view.initial_workspace_ready());
    assert_eq!(
        surface.entity_id(),
        view.read_with(cx, |view, _| view
            .file_ui
            .files_surface
            .as_ref()
            .unwrap()
            .entity_id())
    );
    cleanup(&view, cx);
}

#[gpui_kit::test]
fn native_close_captures_hidden_owner_and_cancel_keeps_both_generations(cx: &mut TestAppContext) {
    use crate::ui::shell::close::SessionShutdown;
    let (_directory, view, ids, trace, cx) = fixture(cx, Arc::new(|_| catalog()), false);
    wait(&view, cx, |view, _| {
        view.initial_workspace_ready() && view.session_ui.sessions.is_some()
    });
    let (a, handle_a, key_a) = start_session(&view, cx);
    let lease_a = snapshot(
        &handle_a,
        &SessionKey {
            workspace: key_a.clone(),
            session: a.clone(),
        },
    )
    .generation;
    click(&view, ids[1].as_str(), cx);
    wait(&view, cx, |view, _| view.initial_workspace_ready());
    let (b, handle_b, key_b) = start_session(&view, cx);
    let lease_b = snapshot(
        &handle_b,
        &SessionKey {
            workspace: key_b.clone(),
            session: b.clone(),
        },
    )
    .generation;
    view.update_in(cx, |view, window, cx| {
        assert!(!view.request_window_close(window, cx))
    });
    wait(&view, cx, |view, _| {
        matches!(
            view.shutdown.session_shutdown,
            SessionShutdown::Stopping {
                decision: Some(_),
                ..
            }
        )
    });
    let decision = view.read_with(cx, |view, _| {
        assert_eq!(view.shutdown.session_owners.len(), 2);
        let SessionShutdown::Stopping {
            decision: Some(id), ..
        } = &view.shutdown.session_shutdown
        else {
            unreachable!()
        };
        id.clone()
    });
    assert!(trace.lock().unwrap().stops.is_empty());
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&decision, false, window, cx)
    });
    wait(&view, cx, |view, _| {
        matches!(view.shutdown.session_shutdown, SessionShutdown::Idle)
    });
    assert_eq!(
        snapshot(
            &handle_a,
            &SessionKey {
                workspace: key_a.clone(),
                session: a.clone()
            }
        )
        .generation,
        lease_a
    );
    assert_eq!(
        snapshot(
            &handle_b,
            &SessionKey {
                workspace: key_b.clone(),
                session: b.clone()
            }
        )
        .generation,
        lease_b
    );
    assert!(trace.lock().unwrap().stops.is_empty());
    assert_eq!(trace.lock().unwrap().starts.len(), 2);
    assert_eq!(
        view.read_with(cx, |view, _| view.saved.metadata.active_workspace.clone()),
        Some(ids[1].clone())
    );
    // A later cancellation withdraws acquisition fencing without rolling back
    // the exact stop that the first confirmed native decision already issued.
    view.update_in(cx, |view, window, cx| {
        assert!(!view.request_window_close(window, cx));
    });
    wait(&view, cx, |view, _| {
        matches!(
            view.shutdown.session_shutdown,
            SessionShutdown::Stopping {
                decision: Some(_),
                ..
            }
        )
    });
    let first = view.read_with(cx, |view, _| {
        let SessionShutdown::Stopping {
            decision: Some(id), ..
        } = &view.shutdown.session_shutdown
        else {
            unreachable!()
        };
        id.clone()
    });
    let (remaining_key, remaining_handle, remaining_id, remaining_lease) = if first == a {
        (key_b.clone(), handle_b.clone(), b.clone(), lease_b)
    } else {
        (key_a.clone(), handle_a.clone(), a.clone(), lease_a)
    };
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&first, true, window, cx)
    });
    wait(&view, cx, |view, _| {
        trace.lock().unwrap().stops.len() == 1
            && matches!(&view.shutdown.session_shutdown, SessionShutdown::Stopping { decision: Some(id), .. } if id != &first)
    });
    let owner = view.read_with(cx, |view, _| view.saved.backend_owner.clone().unwrap());
    assert_eq!(
        owner
            .lock()
            .unwrap()
            .acquire_workspace(remaining_key.clone())
            .unwrap_err()
            .code,
        minipi_api::ErrorCode::Closed
    );
    view.update_in(cx, |view, window, cx| {
        view.decide_session_close(&remaining_id, false, window, cx)
    });
    wait(&view, cx, |view, _| {
        matches!(view.shutdown.session_shutdown, SessionShutdown::Idle)
    });
    assert!(
        owner
            .lock()
            .unwrap()
            .acquire_workspace(remaining_key.clone())
            .is_ok()
    );
    assert_eq!(
        snapshot(
            &remaining_handle,
            &SessionKey {
                workspace: remaining_key,
                session: remaining_id
            }
        )
        .generation,
        remaining_lease
    );
    assert_eq!(trace.lock().unwrap().stops.len(), 1);
    assert_eq!(trace.lock().unwrap().starts.len(), 2);
    cleanup(&view, cx);
}

#[gpui_kit::test]
fn root_hidden_file_removal_dialog_pointer_escape_programmatic_cancel_and_save(
    cx: &mut TestAppContext,
) {
    use crate::ui::workspace::teardown::RemovalTarget;
    for choice in ["cancel", "escape", "programmatic", "save", "refused-save"] {
        let (_directory, view, ids, trace, visual) = fixture(cx, Arc::new(|_| catalog()), false);
        wait(&view, visual, |view, _| {
            view.initial_workspace_ready() && view.session_ui.sessions.is_some()
        });
        let (surface, path) = view.read_with(visual, |view, _| {
            (
                view.file_ui.files_surface.clone().unwrap(),
                view.workspace
                    .workspace_root
                    .as_ref()
                    .unwrap()
                    .join("draft.txt"),
            )
        });
        let file = WorkspaceFileId::new("draft.txt").unwrap();
        surface.update_in(visual, |surface, window, cx| {
            surface.open_file(&file, window, cx)
        });
        wait(&view, visual, |_, cx| {
            surface
                .read(cx)
                .resource_for_test(&file, cx)
                .is_some_and(|resource| resource.read(cx).editor().is_some())
        });
        surface.update_in(visual, |surface, window, cx| {
            surface.edit_for_test(&file, "dialog saved ", window, cx)
        });
        let edited = surface.read_with(visual, |surface, cx| {
            surface.snapshot_drafts(cx).unwrap()[0].text.clone()
        });
        click(&view, ids[1].as_str(), visual);
        wait(&view, visual, |view, _| view.initial_workspace_ready());
        view.update(visual, |view, cx| {
            assert!(view.begin_workspace_removal(RemovalTarget::Workspace(ids[0].clone()), cx))
        });
        wait(&view, visual, |view, cx| {
            view.removal_file_decision(cx).is_some()
        });
        paint(visual);
        visual.update(|window, cx| assert!(window.has_active_dialog(cx)));
        if choice == "refused-save" {
            std::fs::write(&path, "external update\n").unwrap();
        }
        match choice {
            "cancel" => {
                visual.update(|window, cx| window.click("cancel", cx));
            }
            "escape" => visual.simulate_keystrokes("escape"),
            "programmatic" => {
                visual.update(|window, cx| window.close_dialog(cx));
            }
            "save" => {
                visual.update(|window, cx| window.click("ok", cx));
            }
            "refused-save" => {
                visual.update(|window, cx| window.click("ok", cx));
                wait(&view, visual, |view, cx| {
                    view.removal_file_decision(cx).is_some()
                        && surface
                            .read(cx)
                            .resource_for_test(&file, cx)
                            .is_some_and(|resource| {
                                matches!(
                                    resource.read(cx).state(),
                                    crate::files::FileResourceState::Conflict { .. }
                                )
                            })
                });
                assert!(view.read_with(visual, |view, _| {
                    view.saved.metadata.workspaces.contains_key(&ids[0])
                }));
                paint(visual);
                visual.update(|window, cx| window.click("cancel", cx));
            }
            _ => unreachable!(),
        }
        wait(&view, visual, |view, _| {
            view.workspace.workspace_teardown.is_none()
        });
        visual.update(|window, cx| assert!(!window.has_active_dialog(cx)));
        assert!(trace.lock().unwrap().starts.is_empty());
        assert!(trace.lock().unwrap().stops.is_empty());
        assert_eq!(
            view.read_with(visual, |view, _| view
                .saved
                .metadata
                .active_workspace
                .clone()),
            Some(ids[1].clone())
        );
        if choice == "save" {
            assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
            assert!(!view.read_with(visual, |view, _| {
                view.saved.metadata.workspaces.contains_key(&ids[0])
            }));
        } else {
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                if choice == "refused-save" {
                    "external update\n"
                } else {
                    "original editor\n"
                }
            );
            assert!(surface.read_with(visual, |surface, cx| {
                surface
                    .resource_for_test(&file, cx)
                    .unwrap()
                    .read(cx)
                    .is_dirty()
            }));
            assert!(view.read_with(visual, |view, _| {
                view.saved.metadata.workspaces.contains_key(&ids[0])
            }));
        }
        cleanup(&view, visual);
    }
}
