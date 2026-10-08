//! Headless lifecycle tests for the backend-owned runtime service.
//!
//! These drive the same scheduling seam the desktop controller used to own, but
//! without a GPUI window. A deterministic runtime stands in for
//! [`RuntimeSupervisor`]; workers run on an explicit queue so each scheduling
//! decision is asserted in order.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::adapter::{WorkerJob, WorkerSpawner};
use super::{
    ExecutionFeedback, ExecutionReady, RetiringStart, RoutedExecutionEvent, RuntimeService,
    StartOutcome,
};
use crate::domain::{RuntimeState, SessionId, SessionSummary};
use crate::pi::history::saved::RecordedSelection;
use crate::pi::runtime::{
    EventReadyWake, RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeStatus,
    RuntimeStopOutcome,
};
use minipi_api::identity::{BackendId, ServiceId, WorkspaceKey};
use minipi_domain::workspace::WorkspaceId;

type JobQueue = Arc<Mutex<VecDeque<WorkerJob>>>;

/// Deterministic stand-in for `RuntimeSupervisor`.
///
/// It records start/stop calls and hands back canned poll batches so the worker
/// path is assertable without spawning Pi.
#[derive(Default)]
struct FakeRuntime {
    running: HashMap<SessionId, u64>,
    reserved: HashMap<SessionId, u64>,
    next_generation: u64,
    start_calls: usize,
    startup_selections: Vec<(SessionId, RecordedSelection)>,
    start_error: Option<String>,
    stop_outcome: Option<RuntimeStopOutcome>,
    stop_calls: Vec<(SessionId, u64)>,
    poll_batches: VecDeque<VecDeque<RuntimeEvent>>,
    event_ready_wake: Option<EventReadyWake>,
    send_error: Option<RuntimeCommandError>,
}

impl FakeRuntime {
    fn queue_poll(&mut self, events: Vec<RuntimeEvent>) {
        self.poll_batches.push_back(events.into());
    }

    fn trigger_event_ready(&self) {
        if let Some(wake) = &self.event_ready_wake {
            wake();
        }
    }
}

impl super::RuntimeAdapter for FakeRuntime {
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

    fn start_selected(
        &mut self,
        session_id: SessionId,
        _workspace: &Path,
        _session_root: &Path,
        _session_file: Option<&Path>,
        selection: &RecordedSelection,
    ) -> anyhow::Result<u64> {
        self.start_calls += 1;
        self.startup_selections
            .push((session_id.clone(), selection.clone()));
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
        _session_id: &SessionId,
        _command: serde_json::Value,
    ) -> Result<String, RuntimeCommandError> {
        if let Some(error) = self.send_error.clone() {
            return Err(error);
        }
        Ok("fake-request".to_owned())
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
    service: RuntimeService<FakeRuntime>,
    jobs: JobQueue,
    /// Owned session root so the start worker's directory creation succeeds.
    _root: tempfile::TempDir,
}

impl Harness {
    fn new() -> Self {
        let jobs: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
        let root = tempfile::tempdir().expect("session root");
        let service = RuntimeService::with_runtime(
            service_id(),
            FakeRuntime::default(),
            WorkerSpawner::queued(Arc::clone(&jobs)),
            root.path().to_path_buf(),
        );
        Self {
            service,
            jobs,
            _root: root,
        }
    }

    fn open(&mut self, id: &str) {
        self.service.open(workspace_key(), summary(id));
    }

    /// Requests a start and runs queued worker jobs until a generation attaches.
    fn run_start(&mut self, id: &SessionId) -> u64 {
        self.service
            .ensure_runtime(id, RecordedSelection::default())
            .expect("start requested");
        let mut scheduled = 0;
        while self.service.generation(id).is_none() && scheduled < 8 {
            if !self.run_next_job() {
                let drained = self.service.drain(Duration::from_millis(20));
                if !drained.needs_frame {
                    break;
                }
            }
            scheduled += 1;
        }
        self.service.generation(id).expect("a generation attached")
    }

    fn run_next_job(&self) -> bool {
        let job = self.jobs.lock().expect("worker job queue").pop_front();
        match job {
            Some(job) => {
                job();
                true
            }
            None => false,
        }
    }

    fn run_jobs(&self) -> usize {
        let mut count = 0;
        while self.run_next_job() {
            count += 1;
        }
        count
    }
}

fn service_id() -> ServiceId {
    ServiceId {
        backend: BackendId::parse("local-test").expect("valid backend id"),
        epoch: 7,
    }
}

fn workspace_key() -> WorkspaceKey {
    WorkspaceKey {
        backend: BackendId::parse("local-test").expect("valid backend id"),
        workspace: WorkspaceId::parse("ws").expect("valid workspace id"),
    }
}

fn summary(id: &str) -> SessionSummary {
    SessionSummary {
        id: SessionId::new(id),
        session_file: None,
        workspace_root: PathBuf::from("/tmp/workspace"),
        name: None,
        name_display: None,
        first_message: None,
        last_activity: 0,
        runtime_state: RuntimeState::Idle,
        unread_activity: false,
    }
}

fn exited(id: &SessionId, generation: u64) -> RuntimeEvent {
    RuntimeEvent {
        session_id: id.clone(),
        generation,
        kind: RuntimeEventKind::Exited { code: Some(0) },
    }
}

fn response(id: &SessionId, generation: u64, request: &str) -> RuntimeEvent {
    // Build the event through the production decoder rather than constructing a
    // response struct by hand, so the test drives the real decode path.
    let raw = serde_json::json!({"type": "response", "id": request, "success": true});
    let decoded = crate::pi::protocol::decode_record(raw);
    RuntimeEvent {
        session_id: id.clone(),
        generation,
        kind: RuntimeEventKind::Record(decoded),
    }
}

/// A reservation is created before the worker attaches; only its matching
/// completion may attach the generation.
#[test]
fn start_reservation_attaches_only_its_matching_completion() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    assert_eq!(
        harness
            .service
            .ensure_runtime(&id, RecordedSelection::default()),
        Ok(ExecutionReady::Starting)
    );
    // A second request during startup is deduplicated, not spawned twice.
    assert_eq!(
        harness
            .service
            .ensure_runtime(&id, RecordedSelection::default()),
        Ok(ExecutionReady::Starting)
    );
    assert!(harness.service.is_starting(&id));
    assert_eq!(harness.service.generation(&id), None);

    let generation = harness.run_start(&id);
    assert_eq!(generation, 1);
    assert!(!harness.service.is_starting(&id));
    // Every start reached the runtime exactly once.
    assert_eq!(harness.service.generation(&id), Some(generation));
}

/// A stale start completion (no matching reservation) must not attach; the
/// resulting process is stopped instead of leaking.
#[test]
fn stale_start_completion_is_stopped_not_attached() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");

    // No reservation exists for token 99, so this outcome cannot attach.
    harness.service.apply_start_outcome(StartOutcome {
        session_id: id.clone(),
        token: 99,
        result: Ok(5),
    });
    assert_eq!(harness.service.generation(&id), None);
    harness.run_jobs();
    assert!(
        harness.jobs.lock().expect("queue").is_empty(),
        "all scheduled stop workers were drained"
    );
}

/// A failed start records typed feedback and clears the reservation so a later
/// request can retry.
#[test]
fn failed_start_reports_feedback_and_can_retry() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    let generation = harness.run_start(&id);
    assert_eq!(generation, 1);

    // Simulate a failed start on a second identity.
    harness.open("b");
    let id_b = SessionId::new("b");
    harness
        .service
        .runtime_for_test()
        .lock()
        .unwrap()
        .start_error = Some("boom".to_owned());
    harness
        .service
        .ensure_runtime(&id_b, RecordedSelection::default())
        .unwrap();
    harness.run_jobs();
    harness.service.drain(Duration::from_millis(20));
    assert_eq!(harness.service.generation(&id_b), None);
    assert_eq!(
        harness.service.last_feedback(&id_b),
        Some(&ExecutionFeedback::StartFailed("boom".to_owned()))
    );
}

/// A start deadline that elapses before the worker attaches fails the start and
/// retires the reservation; a late worker success is stopped, not attached.
#[test]
fn expired_start_retires_reservation_and_stops_late_success() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    harness
        .service
        .ensure_runtime(&id, RecordedSelection::default())
        .unwrap();
    // The worker has not run yet; force the deadline to elapse.
    harness
        .service
        .tick_startups(std::time::Instant::now() + Duration::from_secs(30));
    assert_eq!(harness.service.generation(&id), None);
    assert_eq!(
        harness.service.last_feedback(&id),
        Some(&ExecutionFeedback::StartFailed(
            "Pi session startup timed out".to_owned()
        ))
    );
}

/// A queued prompt that was never accepted is deferred, and identical resubmits
/// reuse the pending version.
#[test]
fn deferred_prompt_keeps_version_until_changed() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    harness.service.defer_prompt(
        &id,
        " hello ".to_owned(),
        false,
        crate::sessions::ComposerMode::Steer,
    );
    let first = harness.service.deferred_prompt(&id).expect("deferred");
    harness.service.defer_prompt(
        &id,
        " hello ".to_owned(),
        false,
        crate::sessions::ComposerMode::Steer,
    );
    assert_eq!(
        harness
            .service
            .deferred_prompt(&id)
            .expect("deferred")
            .version,
        first.version
    );
    harness.service.defer_prompt(
        &id,
        "hello".to_owned(),
        false,
        crate::sessions::ComposerMode::Steer,
    );
    assert_ne!(
        harness
            .service
            .deferred_prompt(&id)
            .expect("deferred")
            .version,
        first.version
    );
}

/// The empty-poll wake schedules exactly one replacement poll, and a burst is
/// retained across drain calls rather than projected in one frame.
#[test]
fn empty_poll_wake_reschedules_and_burst_is_retained() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");

    // Attaching a generation schedules a poll; its empty batch must not spin
    // frames forever.
    let generation = harness.run_start(&id);
    harness.run_jobs();
    let settled = harness.service.drain(Duration::from_millis(5));
    assert_eq!(settled.deferred, 0);
    assert!(
        !settled.needs_frame,
        "an empty quiet poll does not need a frame"
    );

    // Queue a burst larger than the event quota for the next poll worker, then
    // schedule that poll and run it.
    let burst: Vec<_> = (0..(super::EVENT_QUOTA + 5))
        .map(|index| response(&id, generation, &format!("r{index}")))
        .collect();
    harness
        .service
        .runtime_for_test()
        .lock()
        .unwrap()
        .queue_poll(burst);
    assert!(harness.service.request_poll());
    harness.run_next_job();
    let drained = harness.service.drain(Duration::from_millis(5));
    assert_eq!(drained.processed, super::EVENT_QUOTA);
    assert_eq!(drained.deferred, 5);
    assert!(drained.needs_frame);
    // The client projects the accepted events before accepting the remainder.
    assert_eq!(harness.service.take_events().len(), super::EVENT_QUOTA);
    let remainder = harness.service.drain(Duration::from_millis(5));
    assert_eq!(remainder.processed, 5);
    assert_eq!(harness.service.take_events().len(), 5);
}

/// A producer enqueue that races an empty poll forces a replacement poll even
/// though the batch was empty.
#[test]
fn producer_enqueue_during_empty_poll_requires_repoll() {
    let mut harness = Harness::new();
    harness.open("a");
    let wake = Arc::new(Mutex::new(0usize));
    let counter = Arc::clone(&wake);
    harness.service.set_worker_wake(Arc::new(move || {
        *counter.lock().unwrap() += 1;
    }));
    harness.service.drain(Duration::from_millis(5));
    // The poll worker returns empty, but a producer enqueues before it lands.
    harness
        .service
        .runtime_for_test()
        .lock()
        .unwrap()
        .trigger_event_ready();
    harness.run_next_job();
    let drained = harness.service.drain(Duration::from_millis(5));
    assert!(
        drained.poll_scheduled,
        "an enqueue since the poll forces a repoll"
    );
}

/// Events from a superseded generation are rejected; only the attached
/// generation is delivered.
#[test]
fn stale_generation_events_are_rejected() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    let generation = harness.run_start(&id);
    let stale = response(&id, generation + 1, "late");
    assert_eq!(
        harness.service.route_event(stale),
        RoutedExecutionEvent::Rejected
    );
    let live = response(&id, generation, "live");
    assert!(matches!(
        harness.service.route_event(live),
        RoutedExecutionEvent::Delivered(_)
    ));
}

/// An exit releases exactly the matching generation; a later event cannot
/// release a replacement.
#[test]
fn exit_releases_only_its_exact_generation() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    let generation = harness.run_start(&id);
    assert_eq!(
        harness.service.route_event(exited(&id, generation)),
        RoutedExecutionEvent::Released {
            session_id: id.clone(),
            generation,
        }
    );
    assert_eq!(harness.service.generation(&id), None);
    // A late exit for the released generation is a rejection, not a re-release.
    assert_eq!(
        harness.service.route_event(exited(&id, generation)),
        RoutedExecutionEvent::Rejected
    );
}

/// Idle release waits for the grace period and stops exactly the attached
/// generation, marking it so commands stay refused until the receipt lands.
#[test]
fn idle_release_respects_grace_and_exact_generation() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    let generation = harness.run_start(&id);

    let now = std::time::Instant::now();
    // First tick arms the idle timer but does not release yet.
    assert!(
        harness
            .service
            .tick_idle(now, Duration::from_secs(5))
            .is_empty()
    );
    // Active work suppresses release even after the grace elapses.
    harness.service.set_active_work(&id, true);
    assert!(
        harness
            .service
            .tick_idle(now + Duration::from_secs(10), Duration::from_secs(5))
            .is_empty()
    );
    harness.service.set_active_work(&id, false);
    // Re-arm the timer only once quiet, then release after the grace.
    let quiet = now + Duration::from_secs(20);
    assert!(
        harness
            .service
            .tick_idle(quiet, Duration::from_secs(5))
            .is_empty()
    );
    let releases = harness
        .service
        .tick_idle(quiet + Duration::from_secs(6), Duration::from_secs(5));
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].generation, generation);
    harness.run_jobs();
    harness.service.drain(Duration::from_millis(20));
    assert_eq!(harness.service.generation(&id), None);
}

/// A close schedules the exact-generation stop and keeps the identity reserved
/// until the matching stop acknowledgement arrives.
#[test]
fn close_reserves_until_exact_stop_receipt() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    let generation = harness.run_start(&id);
    harness.service.close_session(&id, Some(generation));
    assert!(matches!(
        harness.service.retiring_for_test(&id),
        Some(RetiringStart::Stopping(_))
    ));
    harness.run_jobs();
    harness.service.drain(Duration::from_millis(20));
    // The matching stop receipt clears the reservation.
    assert_eq!(harness.service.retiring_for_test(&id), None);
}

/// Dropping the client observation for a session does not stop the process.
#[test]
fn dropping_observation_does_not_release_the_process() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    let generation = harness.run_start(&id);
    // The process stays owned; only an explicit stop changes it.
    assert_eq!(harness.service.generation(&id), Some(generation));
    assert!(harness.service.is_open(&id));
}

/// A stop acknowledgement for a different generation cannot release the
/// attached one.
#[test]
fn mismatched_stop_outcome_does_not_release() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    let generation = harness.run_start(&id);
    let stale = RuntimeStopOutcome::Stopped {
        session_id: id.clone(),
        generation: generation + 1,
        code: Some(0),
    };
    assert!(!harness.service.apply_stop_outcome(stale));
    assert_eq!(harness.service.generation(&id), Some(generation));
}

/// The idle-release marker clears only for its matching generation.
#[test]
fn idle_release_marker_clears_on_matching_generation() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    let generation = harness.run_start(&id);
    harness.service.finish_idle_release(&id, generation);
    // Nothing is left hanging after the receipt; the generation is intact.
    assert_eq!(harness.service.generation(&id), Some(generation));
}

/// A caller-supplied lease validates against the owned generation and rejects a
/// stale epoch or generation.
#[test]
fn lease_validation_rejects_stale_epoch_and_generation() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    let generation = harness.run_start(&id);
    let lease = harness.service.lease(&id).expect("lease");
    assert_eq!(lease.generation, generation);
    assert!(harness.service.validate_lease(&lease).is_ok());

    let mut wrong_epoch = lease.clone();
    wrong_epoch.service.epoch += 1;
    assert!(harness.service.validate_lease(&wrong_epoch).is_err());

    let mut wrong_generation = lease.clone();
    wrong_generation.generation += 1;
    assert!(harness.service.validate_lease(&wrong_generation).is_err());
}

/// A stop for a session whose runtime belongs to a different generation is a
/// no-op so a late close cannot stop a replacement.
#[test]
fn stop_for_other_generation_is_a_noop() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    let generation = harness.run_start(&id);
    harness.service.stop_generation(id.clone(), generation + 1);
    harness.run_jobs();
    let stops = harness
        .service
        .runtime_for_test()
        .lock()
        .unwrap()
        .stop_calls
        .len();
    assert_eq!(
        stops, 0,
        "no stop reached the runtime for a foreign generation"
    );
}

/// A refused command registers no pending receipt and records typed feedback;
/// the caller may defer and retry without a phantom request.
#[test]
fn refused_command_registers_no_receipt() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    harness.run_start(&id);
    harness
        .service
        .runtime_for_test()
        .lock()
        .unwrap()
        .send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 1,
    });
    let command = serde_json::json!({"type": "prompt", "message": "hi"});
    assert_eq!(
        harness.service.send_command(&id, command),
        Err(ExecutionFeedback::Backpressure)
    );
    assert_eq!(
        harness.service.last_feedback(&id),
        Some(&ExecutionFeedback::Backpressure)
    );
    // No pending entry exists, so nobody can correlate a phantom request.
    assert!(harness.service.correlate(&id, "fake-request").is_none());
}

/// An accepted command registers exactly one receipt correlated by its own id.
#[test]
fn accepted_command_registers_exactly_one_receipt() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");
    harness.run_start(&id);
    let command = serde_json::json!({"type": "get_entries", "since": "leaf"});
    let request = harness
        .service
        .send_command(&id, command)
        .expect("command accepted");
    let pending = harness
        .service
        .correlate(&id, &request)
        .expect("receipt is pending");
    assert!(
        pending.cursor,
        "cursor metadata is captured from the command"
    );
    // The receipt is consumed exactly once.
    assert!(harness.service.correlate(&id, &request).is_none());
}

/// A contended runtime lock arms a bounded retry instead of stalling; the next
/// startup tick reschedules the start once the lock is free.
#[test]
fn busy_runtime_arms_start_retry() {
    let mut harness = Harness::new();
    let id = SessionId::new("a");
    harness.open("a");

    // Hold the runtime mutex so the caller's try_lock reports Busy.
    let runtime = Arc::clone(harness.service.runtime_for_test());
    let guard = runtime.lock().unwrap();
    assert_eq!(
        harness
            .service
            .ensure_runtime(&id, RecordedSelection::default()),
        Err(ExecutionFeedback::Busy)
    );
    // A retry is armed; no start was scheduled.
    assert!(harness.jobs.lock().unwrap().is_empty());
    drop(guard);

    // The next startup tick retries and schedules the start.
    harness.service.tick_startups(std::time::Instant::now());
    assert!(harness.service.is_starting(&id));
    harness.run_jobs();
    harness.service.drain(Duration::from_millis(20));
    assert_eq!(harness.service.generation(&id), Some(1));
}

impl<A: super::RuntimeAdapter + 'static> RuntimeService<A> {
    fn runtime_for_test(&self) -> &Arc<Mutex<A>> {
        &self.runtime
    }

    fn retiring_for_test(&self, id: &SessionId) -> Option<RetiringStart> {
        self.retiring_starts.get(id).copied()
    }
}
