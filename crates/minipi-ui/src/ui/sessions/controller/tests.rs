use super::backend::WorkerJob;
mod settings;
use super::{MAX_INTENT_ATTEMPTS, MAX_START_RETRIES, RetiringStart};
use crate::pi::runtime::{RuntimeEvent, RuntimeEventKind};
use gpui_kit::{Entity, ParentElement as _};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_kit::{Context, IntoElement, Render, TestAppContext, VisualTestContext, Window, div};
use serde_json::json;

use super::{
    CommandFeedback, DrainResult, EVENT_BUDGET, EVENT_QUOTA, LIFECYCLE_QUOTA, OpenResult,
    SessionController, SessionRuntime, StartOutcome, WorkerSpawner, WorkspaceCommitOutcome,
    WorkspacePrepareOutcome, WorkspaceReleaseProgress, WorkspaceValidateOutcome,
};
use crate::domain::{
    ActivityState, ConversationPhase, DiagnosticOrigin, RuntimeState, SessionId, TimelineItem,
};
use crate::pi::protocol::{DecodedRecord, ExtensionMethod, ExtensionRequest, PiEvent, RpcResponse};
use crate::pi::runtime::{EventReadyWake, RuntimeCommandError, RuntimeStatus, RuntimeStopOutcome};
use crate::ui::sessions::resource::{
    ClosePhase, CloseRequest, ComposerMode, SessionResource, StopDirective, WorkspaceSwitchPrepare,
};

/// Deterministic stand-in for `RuntimeSupervisor`.
///
/// It records delivered commands and stop/extension calls, and hands back
/// canned poll batches and stop outcomes so worker paths are assertable
/// without spawning Pi.
#[derive(Default)]
struct FakeRuntime {
    running: HashMap<SessionId, u64>,
    reserved: HashMap<SessionId, u64>,
    next_generation: u64,
    start_calls: usize,
    startup_selections: Vec<(SessionId, crate::pi::history::saved::RecordedSelection)>,
    start_error: Option<String>,
    next_request: u64,
    commands: Vec<Value>,
    command_sessions: Vec<SessionId>,
    send_error: Option<RuntimeCommandError>,
    disappear_on_prompt: bool,
    poll_batches: VecDeque<VecDeque<RuntimeEvent>>,
    event_ready_wake: Option<EventReadyWake>,
    stop_outcome: Option<RuntimeStopOutcome>,
    stop_calls: Vec<(SessionId, u64)>,
    extension_calls: Vec<(SessionId, String, Value)>,
}

impl FakeRuntime {
    fn last_command(&self) -> &Value {
        self.commands.last().expect("a command was delivered")
    }

    fn command_types(&self) -> Vec<String> {
        self.commands
            .iter()
            .map(|command| {
                command
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_owned()
            })
            .collect()
    }

    /// Request id of the most recently delivered command of `kind`.
    fn request_id_for(&self, kind: &str) -> String {
        self.commands
            .iter()
            .rev()
            .find(|command| command.get("type").and_then(Value::as_str) == Some(kind))
            .and_then(|command| command.get("id").and_then(Value::as_str))
            .expect("a command of that kind was delivered")
            .to_owned()
    }

    fn queue_poll(&mut self, events: Vec<RuntimeEvent>) {
        self.poll_batches.push_back(events.into());
    }

    fn enqueue_event(&mut self, event: RuntimeEvent) {
        self.poll_batches
            .back_mut()
            .map(|batch| batch.push_back(event.clone()))
            .unwrap_or_else(|| self.queue_poll(vec![event]));
        self.trigger_event_ready();
    }

    fn trigger_event_ready(&self) {
        if let Some(wake) = &self.event_ready_wake {
            wake();
        }
    }
}

impl SessionRuntime for FakeRuntime {
    fn start_selected(
        &mut self,
        session_id: SessionId,
        workspace: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
        selection: &crate::pi::history::saved::RecordedSelection,
    ) -> anyhow::Result<u64> {
        self.startup_selections
            .push((session_id.clone(), selection.clone()));
        self.start(session_id, workspace, session_root, session_file)
    }
    fn test_pending_events(&self) -> usize {
        self.poll_batches.iter().map(VecDeque::len).sum()
    }
    fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        self.event_ready_wake = wake;
    }

    fn status(&self, session_id: &SessionId) -> RuntimeStatus {
        if let Some(generation) = self.reserved.get(session_id) {
            return RuntimeStatus::Stopping {
                generation: *generation,
            };
        }
        match self.running.get(session_id) {
            Some(generation) => RuntimeStatus::Running {
                generation: *generation,
            },
            None => RuntimeStatus::NotRunning,
        }
    }

    fn start(
        &mut self,
        session_id: SessionId,
        _workspace: &Path,
        _session_root: &Path,
        _session_file: Option<&Path>,
    ) -> anyhow::Result<u64> {
        self.start_calls += 1;
        if let Some(error) = &self.start_error {
            return Err(anyhow::anyhow!(error.clone()));
        }
        if let Some(generation) = self.reserved.get(&session_id) {
            return Err(anyhow::anyhow!(
                "session {session_id} is still stopping generation {generation}"
            ));
        }
        if let Some(generation) = self.running.get(&session_id) {
            return Ok(*generation);
        }
        self.next_generation += 1;
        self.running.insert(session_id, self.next_generation);
        Ok(self.next_generation)
    }

    fn send_command(
        &mut self,
        session_id: &SessionId,
        mut command: Value,
    ) -> Result<String, RuntimeCommandError> {
        if command["type"] == "prompt" && self.disappear_on_prompt {
            self.disappear_on_prompt = false;
            self.running.remove(session_id);
            return Err(RuntimeCommandError::NotRunning {
                session_id: session_id.clone(),
            });
        }
        if let Some(error) = self.send_error.clone() {
            return Err(error);
        }
        self.next_request += 1;
        let request = format!("fake-{}", self.next_request);
        if let Some(object) = command.as_object_mut() {
            object.insert("id".into(), Value::String(request.clone()));
        }
        self.commands.push(command);
        self.command_sessions.push(session_id.clone());
        Ok(request)
    }

    fn extension_response(
        &mut self,
        session_id: &SessionId,
        request_id: &str,
        value: Value,
    ) -> anyhow::Result<()> {
        if let Some(error) = self.send_error.clone() {
            return Err(anyhow::Error::from(error));
        }
        self.extension_calls
            .push((session_id.clone(), request_id.to_owned(), value));
        Ok(())
    }

    fn stop(&mut self, session_id: &SessionId, _timeout: Duration) -> RuntimeStopOutcome {
        let generation = self
            .running
            .get(session_id)
            .or_else(|| self.reserved.get(session_id))
            .copied()
            .unwrap_or(0);
        self.stop_calls.push((session_id.clone(), generation));
        if let Some(outcome) = self.stop_outcome.clone() {
            return outcome;
        }
        self.running.remove(session_id);
        self.reserved.remove(session_id);
        RuntimeStopOutcome::Stopped {
            session_id: session_id.clone(),
            generation,
            code: Some(0),
        }
    }

    fn poll(&mut self) -> Vec<RuntimeEvent> {
        self.poll_batches
            .pop_front()
            .map(|batch| batch.into_iter().collect())
            .unwrap_or_default()
    }
}

struct Harness {
    panels: Vec<Entity<crate::ui::sessions::panel::SessionPanel>>,
    renders: Cell<usize>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        // Keep all three entities retained, but mount only the selected
        // panel, as the shell and dock do in production.
        match self.panels.last() {
            Some(panel) => div().child(panel.clone()),
            None => div(),
        }
    }
}

struct Probe {
    root: Entity<Harness>,
    controller: Rc<RefCell<SessionController<FakeRuntime>>>,
    jobs: Arc<Mutex<VecDeque<WorkerJob>>>,
    /// Kept alive so the session root exists for the whole test.
    _session_root: tempfile::TempDir,
}

fn probe(cx: &mut TestAppContext) -> (Probe, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let jobs: Arc<Mutex<VecDeque<WorkerJob>>> = Arc::new(Mutex::new(VecDeque::new()));
    let session_root = tempfile::tempdir().expect("session root");
    let controller = Rc::new(RefCell::new(SessionController::with_runtime(
        FakeRuntime::default(),
        WorkerSpawner::queued(Arc::clone(&jobs)),
        session_root.path().to_path_buf(),
    )));
    let (root, cx) = cx.add_window_view(|_, _| Harness {
        panels: Vec::new(),
        renders: Cell::new(0),
    });
    (
        Probe {
            root,
            controller,
            jobs,
            _session_root: session_root,
        },
        cx,
    )
}

use crate::ui::test_support::pi::session_summary as summary;

fn open(probe: &Probe, cx: &mut VisualTestContext, id: &str) -> OpenResult {
    let summary = summary(id);
    probe.root.update_in(cx, |_harness, window, cx| {
        probe
            .controller
            .borrow_mut()
            .open_or_focus(summary, window, cx)
    })
}

/// The runtime start runs on a worker. Tests pump exactly one queued job at
/// a time so a slow start can be observed before its generation attaches.
fn run_next_job(probe: &Probe) -> bool {
    let job = probe.jobs.lock().expect("worker job queue").pop_front();
    match job {
        Some(job) => {
            job();
            true
        }
        None => false,
    }
}

/// Attaches a session by completing its deferred start worker. This mirrors
/// the production sequence: request, worker start, receive on a later frame.
fn attach(probe: &Probe, cx: &mut VisualTestContext, id: &SessionId) {
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(id, cx)
        .expect("the start request is accepted");
    run_jobs(probe);
    probe.controller.borrow_mut().receive_workers(cx);
    assert!(
        resource_entity(probe, id).read_with(cx, |resource, _| resource.has_runtime()),
        "the start worker attached a generation"
    );
}

fn resource_entity(probe: &Probe, id: &SessionId) -> Entity<SessionResource> {
    probe
        .controller
        .borrow()
        .resource(id)
        .cloned()
        .expect("the session is open")
}

/// Live generation the fake reports for an open session.
fn generation(probe: &Probe, id: &SessionId) -> u64 {
    let controller = probe.controller.borrow();
    let runtime = controller.runtime.lock().expect("fake runtime");
    runtime
        .running
        .get(id)
        .or_else(|| runtime.reserved.get(id))
        .copied()
        .expect("the session owns a live generation")
}

fn push_event(probe: &Probe, event: RuntimeEvent) {
    probe.controller.borrow_mut().events.push_back(event);
}

/// Runs every queued worker job to completion, in order.
fn run_jobs(probe: &Probe) -> usize {
    let mut ran = 0;
    loop {
        let job = probe.jobs.lock().expect("worker job queue").pop_front();
        match job {
            Some(job) => {
                job();
                ran += 1;
            }
            None => break,
        }
    }
    ran
}

/// Drain with a generous budget, for tests that want every queued event
/// projected without relying on wall-clock speed.
fn drain_all(probe: &Probe, cx: &mut VisualTestContext) -> DrainResult {
    probe
        .controller
        .borrow_mut()
        .drain_with_budget(Duration::from_secs(10), Instant::now, cx)
}

fn pi_event(session: &SessionId, generation: u64, event: PiEvent) -> RuntimeEvent {
    RuntimeEvent {
        session_id: session.clone(),
        generation,
        kind: RuntimeEventKind::Record(DecodedRecord::Event(Box::new(event))),
    }
}

fn response_event(
    session: &SessionId,
    generation: u64,
    request_id: Option<&str>,
    command: &str,
    success: bool,
    data: Option<Value>,
    error: Option<&str>,
) -> RuntimeEvent {
    RuntimeEvent {
        session_id: session.clone(),
        generation,
        kind: RuntimeEventKind::Record(DecodedRecord::Response(RpcResponse {
            id: request_id.map(str::to_owned),
            command: Some(command.to_owned()),
            success,
            data,
            error: error.map(str::to_owned),
            raw: json!({"type": "response"}),
        })),
    }
}

fn exited(session: &SessionId, generation: u64) -> RuntimeEvent {
    RuntimeEvent {
        session_id: session.clone(),
        generation,
        kind: RuntimeEventKind::Exited { code: Some(0) },
    }
}

fn diagnostics(resource: &Entity<SessionResource>, cx: &mut VisualTestContext) -> Vec<String> {
    resource
        .read_with(cx, |resource, _| resource.conversation().timeline.clone())
        .into_iter()
        .filter_map(|item| match item {
            TimelineItem::Diagnostic { message, .. } => Some(message),
            _ => None,
        })
        .collect()
}

/// A test diagnostic with no retry origin. Model-discovery origins are built
/// explicitly where the retry path is under test.
fn diagnostic_event(message: impl Into<String>) -> PiEvent {
    PiEvent::Diagnostic {
        message: message.into(),
        origin: DiagnosticOrigin::Unspecified,
    }
}

fn history(entries: Value, leaf: &str) -> Value {
    json!({ "leafId": leaf, "entries": entries })
}

/// Exits the current generation and attaches a fresh one.
fn replace_generation(probe: &Probe, cx: &mut VisualTestContext, id: &SessionId) -> (u64, u64) {
    let first = generation(probe, id);
    push_event(probe, exited(id, first));
    drain_all(probe, cx);
    // The process table loses the exited process.
    probe
        .controller
        .borrow()
        .runtime
        .lock()
        .expect("fake runtime")
        .running
        .remove(id);
    attach(probe, cx, id);
    let second = generation(probe, id);
    assert!(second > first);
    (first, second)
}

#[cfg(test)]
mod performance {
    use super::{
        Duration, Instant, PiEvent, SessionId, TestAppContext, attach, generation, json, open,
        pi_event, probe, resource_entity, run_jobs, run_next_job,
    };
    use gpui_kit::AppContext as _;
    use gpui_kit::component::dock::BasePanel as _;
    use gpui_kit::test::TestWindowExt as _;
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/session_performance_fixture.rs"
    ));
}

mod close;
mod commands;
mod deferred;
mod idle;
mod inspection;
mod opening;
mod polling;
mod projection;
mod startup;
mod stop;
mod workspace;

mod typed_client;
