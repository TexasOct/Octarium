mod discovered_opening;
mod drafts;
mod driver;
mod no_prompt_fixture;
mod owner;
mod restoration;
mod runtime;
mod settings;
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use driver::TestController;
use gpui_kit::{
    Context, Entity, IntoElement, ParentElement as _, Render, TestAppContext, VisualTestContext,
    Window, div,
};
use octarium_domain::session::message::{ExtensionMethod, ExtensionRequest};
use octarium_sessions::service::MAX_START_RETRIES;
use runtime::FakeRuntime;
use serde_json::{Value, json};

use super::{CommandFeedback, DrainResult, EVENT_QUOTA, OpenResult, SessionController};
use crate::{
    domain::{ConversationPhase, DiagnosticOrigin, RuntimeState, SessionId, TimelineItem},
    pi::{
        process::{RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeStopOutcome},
        protocol::{DecodedRecord, PiEvent, RpcResponse},
    },
    resource::{ClosePhase, CloseRequest, ComposerMode, SessionResource, StopDirective},
};

struct Harness {
    panels: Vec<Entity<crate::panel::SessionPanel>>,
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

use owner::WorkerCell;

struct Probe {
    root: Entity<Harness>,
    /// Startup reads already answered by the fixture, so a settle loop makes
    /// progress instead of replaying the same receipt.
    answered_startup: RefCell<std::collections::HashSet<String>>,
    controller: Rc<RefCell<TestController>>,
    owner: owner::FixtureOwner,
    /// Kept alive so the session root exists for the whole test.
    _session_root: tempfile::TempDir,
}

fn probe(cx: &mut TestAppContext) -> (Probe, &mut VisualTestContext) {
    probe_with_owner(cx, owner::FixtureOwner::new)
}

/// Fixture whose offline catalog reader belongs to the test, so delayed,
/// per-open and virtual-model discovery stay expressible.
fn probe_with_reader(
    cx: &mut TestAppContext,
    reader: octarium_agent_protocol::ModelCatalogReader,
) -> (Probe, &mut VisualTestContext) {
    probe_with_owner(cx, move |root| {
        owner::FixtureOwner::with_reader(root, reader)
    })
}

/// Fixture bound to a caller-supplied Backend, for tests that drive typed
/// command/query receipts themselves. The retained `FixtureOwner` only supplies
/// isolated storage roots; its backend is never bound or pumped here.
fn probe_with_backend(
    cx: &mut TestAppContext,
    handle: octarium_api::BackendHandle,
    workspace: octarium_api::WorkspaceKey,
) -> (Probe, &mut VisualTestContext) {
    probe_with_owner_and_binding(cx, owner::FixtureOwner::new, handle, workspace)
}

/// Fixture with a short idle grace so backend-owned idle settlement is
/// observable without multi-second wall-clock waits.
fn probe_with_lifetime(
    cx: &mut TestAppContext,
    lifetime: octarium_api::LocalLifetimePolicy,
) -> (Probe, &mut VisualTestContext) {
    probe_with_owner(cx, move |root| {
        owner::FixtureOwner::with_lifetime(root, lifetime)
    })
}

fn probe_with_owner(
    cx: &mut TestAppContext,
    make_owner: impl FnOnce(&Path) -> owner::FixtureOwner,
) -> (Probe, &mut VisualTestContext) {
    probe_with_owner_binding(cx, make_owner, None)
}

fn probe_with_owner_and_binding(
    cx: &mut TestAppContext,
    make_owner: impl FnOnce(&Path) -> owner::FixtureOwner,
    handle: octarium_api::BackendHandle,
    workspace: octarium_api::WorkspaceKey,
) -> (Probe, &mut VisualTestContext) {
    probe_with_owner_binding(cx, make_owner, Some((handle, workspace)))
}

fn probe_with_owner_binding(
    cx: &mut TestAppContext,
    make_owner: impl FnOnce(&Path) -> owner::FixtureOwner,
    binding: Option<(octarium_api::BackendHandle, octarium_api::WorkspaceKey)>,
) -> (Probe, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let session_root = tempfile::tempdir().expect("session root");
    let owner = make_owner(session_root.path());
    let external = binding.is_some();
    let (handle, workspace) = match binding {
        Some(binding) => binding,
        None => (owner.backend.handle(), owner.workspace.clone()),
    };
    let controller = Rc::new(RefCell::new(TestController {
        inner: SessionController::from_backend(handle, workspace, None)
            .expect("actual typed fixture scope"),
        jobs: owner.jobs.clone(),
        worker: (!external).then(|| owner.worker.clone()),
        runtime: (!external).then(|| owner.runtime.clone()),
    }));
    let (root, cx) = cx.add_window_view(|_, _| Harness {
        panels: Vec::new(),
        renders: Cell::new(0),
    });
    (
        Probe {
            root,
            answered_startup: RefCell::new(std::collections::HashSet::new()),
            controller,
            owner,
            _session_root: session_root,
        },
        cx,
    )
}

use crate::test_support::pi::session_summary as summary;

fn open(probe: &Probe, cx: &mut VisualTestContext, id: &str) -> OpenResult {
    let mut summary = summary(id);
    summary.workspace_root = probe._session_root.path().to_path_buf();
    probe.root.update_in(cx, |_harness, window, cx| {
        probe
            .controller
            .borrow_mut()
            .open_or_focus(summary, window, cx)
    })
}

/// Advance the real Backend; this is deliberately not a queued-worker shim.
/// Cases asserting exact job chronology must move to the authority owner.
fn pump_backend(probe: &Probe) -> usize {
    probe.controller.borrow_mut().step()
}

/// Complete the real history/catalog reads before testing runtime admission.
/// Tests that hold an opening job intentionally do not call this helper.
fn settle_opening(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    for _ in 0..32 {
        drain_all(probe, cx);
        let ready = probe
            .controller
            .borrow()
            .sessions
            .get(id)
            .is_some_and(|session| session.history_loaded && !session.history_loading);
        if ready {
            return;
        }
    }
    panic!("the original opening reads settled for {id}");
}

/// Authority setup: the Backend owns the start request and its worker job.
/// The bounded loop advances real worker steps until the adopted observation
/// carries a runtime generation; nothing is fabricated.
fn attach(probe: &Probe, cx: &mut VisualTestContext, id: &SessionId) {
    probe
        .controller
        .borrow_mut()
        .ensure_runtime(id, cx)
        .expect("the start request is accepted");
    let mut attached = false;
    for _ in 0..32 {
        pump_backend(probe);
        probe.controller.borrow_mut().drain(cx);
        if resource_entity(probe, id).read_with(cx, |resource, _| resource.has_runtime()) {
            attached = true;
            break;
        }
    }
    assert!(attached, "the start worker attached a generation");
}

/// Answers one outstanding startup settings read, newest first, skipping ids
/// this fixture already answered.
fn answer_settings(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    let next = {
        let runtime = probe.owner.runtime.lock().expect("fake runtime");
        let answered = probe.answered_startup.borrow();
        runtime
            .commands
            .iter()
            .zip(&runtime.command_sessions)
            .rev()
            .filter_map(|(command, session)| {
                if session != id {
                    return None;
                }
                let kind = command["type"].as_str()?;
                if !matches!(
                    kind,
                    "get_state" | "get_available_thinking_levels" | "get_entries"
                ) {
                    return None;
                }
                let request = command["id"].as_str()?.to_owned();
                (!answered.contains(&request)).then(|| (kind.to_owned(), request))
            })
            .next()
    };
    let Some((kind, request)) = next else {
        return;
    };
    probe.answered_startup.borrow_mut().insert(request.clone());
    let data: Value = match kind.as_str() {
        "get_state" => json!({
            "sessionId": id.0,
            "model": {"provider":"p","id":"a","name":"A","reasoning":false},
            "thinkingLevel": "off"
        }),
        "get_available_thinking_levels" => json!({"levels":["off"]}),
        _ => json!({"entries":[],"leafId":null}),
    };
    push_event(
        probe,
        response_event(
            id,
            generation(probe, id),
            Some(&request),
            &kind,
            true,
            Some(data),
            None,
        ),
    );
    drain_all(probe, cx);
}

/// Settles the Backend-owned startup settings reads, so the retained session
/// reports no settings work in flight.
fn settle_settings(probe: &Probe, id: &SessionId, cx: &mut VisualTestContext) {
    for _ in 0..16 {
        // A completed poll job still needs a worker pump to correlate its
        // response and publish the next read, even when there is nothing to answer.
        drain_all(probe, cx);
        let pending = resource_entity(probe, id).read_with(cx, |resource, _| {
            resource
                .settings()
                .is_some_and(|settings| settings.operation.is_some())
        });
        if !pending {
            return;
        }
        answer_settings(probe, id, cx);
    }
    panic!("the startup settings reads settled");
}

/// Advances real Backend steps until the adopted presentation reports `state`,
/// then asserts the exact value. Bounded, so a missing owner fails fast.
fn expect_runtime_state(
    probe: &Probe,
    cx: &mut VisualTestContext,
    id: &SessionId,
    state: RuntimeState,
) {
    for _ in 0..16 {
        if resource_entity(probe, id)
            .read_with(cx, |resource, _| resource.runtime_state() == &state)
        {
            break;
        }
        pump_backend(probe);
        probe.controller.borrow_mut().drain(cx);
    }
    assert_eq!(
        resource_entity(probe, id).read_with(cx, |resource, _| resource.runtime_state().clone()),
        state
    );
}

/// Executes the exact queued worker jobs; no fabricated chronology.
fn run_jobs(probe: &Probe) -> usize {
    probe.controller.borrow().run_jobs()
}

fn run_next_job(probe: &Probe) -> bool {
    probe.controller.borrow().run_next_job()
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
    let runtime = probe.owner.runtime.lock().expect("fake runtime");
    runtime
        .running
        .get(id)
        .or_else(|| runtime.reserved.get(id))
        .copied()
        .expect("the session owns a live generation")
}

fn push_event(probe: &Probe, event: RuntimeEvent) {
    probe.owner.runtime.lock().unwrap().enqueue_event(event);
}

/// Drain with a generous budget, for tests that want every queued event
/// projected without relying on wall-clock speed.
fn drain_all(probe: &Probe, cx: &mut VisualTestContext) -> DrainResult {
    pump_backend(probe);
    probe
        .controller
        .borrow_mut()
        .drain_with_budget(Duration::from_secs(10), Instant::now, cx)
}

fn settle_backend(probe: &Probe, cx: &mut VisualTestContext) -> DrainResult {
    let mut total = DrainResult::default();
    // A poll job completes after the pump that scheduled it. Its receipt needs
    // a subsequent pump before the UI can adopt the resulting snapshot.
    for _ in 0..4 {
        pump_backend(probe);
        let next = probe.controller.borrow_mut().drain_with_budget(
            Duration::from_secs(10),
            Instant::now,
            cx,
        );
        total.processed += next.processed;
        total.deferred = next.deferred;
        total.needs_frame = next.needs_frame;
        total.poll_scheduled |= next.poll_scheduled;
        total.next_retry = next.next_retry;
    }
    total
}

fn pi_event(session: &SessionId, generation: u64, event: PiEvent) -> RuntimeEvent {
    RuntimeEvent {
        observation: octarium_agent_protocol::AgentObservation::synthetic(),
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
        observation: octarium_agent_protocol::AgentObservation::synthetic(),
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
        observation: octarium_agent_protocol::AgentObservation::synthetic(),
        session_id: session.clone(),
        generation,
        kind: RuntimeEventKind::Exited { code: Some(0) },
    }
}

fn diagnostics(resource: &Entity<SessionResource>, cx: &mut VisualTestContext) -> Vec<String> {
    resource
        .read_with(cx, |resource, _| {
            resource.conversation().unwrap().timeline.clone()
        })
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
    settle_backend(probe, cx);
    // The process table loses the exited process.
    probe
        .owner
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
    use gpui_kit::{AppContext as _, component::dock::BasePanel as _, test::TestWindowExt as _};

    use super::{
        Duration, EVENT_QUOTA, Instant, PiEvent, SessionId, TestAppContext, VisualTestContext,
        attach, drain_all, generation, json, open, pi_event, probe, resource_entity, run_next_job,
    };
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/session_performance_fixture.rs"
    ));
}

mod close;
mod commands;
mod deferred;
mod extension_answers;
mod idle;
mod inspection;
mod opening;
mod polling;
mod projection;
mod queue_items;
mod startup;
mod startup_owner;
mod stop;
mod workspace;

mod typed_client;
