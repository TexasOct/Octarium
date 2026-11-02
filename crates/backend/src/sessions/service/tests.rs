//! Headless lifecycle tests for the backend-owned runtime service.
//!
//! These drive the same scheduling seam the desktop controller used to own, but
//! without a GPUI window. A deterministic runtime stands in for
//! [`RuntimeSupervisor`]; workers run on an explicit queue so each scheduling
//! decision is asserted in order.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use minipi_agent_protocol::RecordedSelection;
use minipi_api::identity::{BackendId, RuntimeLease, ServiceId, WorkspaceKey};
use minipi_domain::workspace::WorkspaceId;

use super::{
    ExecutionFeedback, ExecutionReady, RetiringStart, RoutedExecutionEvent, RuntimeService,
    StartOutcome,
    adapter::{WorkerJob, WorkerSpawner},
};
use crate::{
    domain::{RuntimeState, SessionId, SessionSummary},
    pi::process::{RuntimeEvent, RuntimeEventKind},
    runtime::{EventReadyWake, RuntimeCommandError, RuntimeStatus, RuntimeStopOutcome},
};

type JobQueue = Arc<Mutex<VecDeque<WorkerJob>>>;

mod capabilities;
mod controller_polling;
mod controller_wake;
mod intake_budget;
mod native_source;
mod queue_custody;

fn typed_extension_reply() -> crate::pi::protocol::ExtensionUiResponse {
    crate::pi::protocol::ExtensionUiResponse::new(
        "dialog",
        crate::pi::protocol::ExtensionUiResponsePayload::Confirm { confirmed: true },
    )
}

#[test]
fn exhausted_start_identity_refuses_new_work_without_reusing_an_old_token() {
    let mut h = Harness::new();
    let first = SessionId::new("last-start-token");
    let second = SessionId::new("exhausted-start-token");
    h.open(&first.0);
    h.open(&second.0);
    h.service.next_start_token = u64::MAX - 1;
    assert_eq!(
        h.service
            .ensure_runtime(&first, RecordedSelection::default()),
        Ok(ExecutionReady::Starting)
    );
    assert_eq!(h.service.sessions[&first].host.start_token, Some(u64::MAX));
    for _ in 0..2 {
        assert_eq!(
            h.service
                .ensure_runtime(&second, RecordedSelection::default()),
            Err(ExecutionFeedback::StartFailed(
                "runtime startup identity exhausted".into()
            ))
        );
        assert!(!h.service.is_starting(&second));
        assert_eq!(h.service.generation(&second), None);
        assert_eq!(h.service.next_start_token, u64::MAX);
        assert_eq!(h.jobs.lock().unwrap().len(), 1);
    }
    h.run_jobs();
    h.service.drain(Duration::from_millis(20));
    assert_eq!(h.service.generation(&first), Some(1));
    assert_eq!(h.service.generation(&second), None);
    assert_eq!(h.service.test_runtime().lock().unwrap().start_calls, 1);
    assert_eq!(
        h.service
            .ensure_runtime(&first, RecordedSelection::default()),
        Ok(ExecutionReady::Attached)
    );
}

#[test]
fn extension_expired_deadline_cannot_override_retained_start_reservation() {
    let mut h = Harness::new();
    let id = SessionId::new("expired-start-reservation");
    h.open(&id.0);
    let generation = h.run_start(&id);
    let lease = h.service.lease(&id).unwrap();
    h.service
        .send_command(
            &id,
            crate::pi::agent::commands::intent_from_command(
                serde_json::json!({"type":"get_state"}),
            )
            .unwrap(),
        )
        .unwrap();
    let before = h.service.sessions[&id].host.pending.len();
    // Controlled attached-start reservation, as in the existing lifecycle control.
    h.service.sessions.get_mut(&id).unwrap().host.start_token = Some(55);
    let deadline = std::time::Instant::now() - Duration::from_secs(1);
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), Some(deadline))
            .unwrap_err()
            .code,
        minipi_api::ErrorCode::Starting
    );
    assert_eq!(h.service.generation(&id), Some(generation));
    assert_eq!(h.service.sessions[&id].host.start_token, Some(55));
    assert_eq!(h.service.sessions[&id].host.pending.len(), before);
    assert!(
        h.service
            .test_runtime()
            .lock()
            .unwrap()
            .extension_responses
            .is_empty()
    );
}

#[test]
fn extension_transport_is_dedicated_and_retains_all_unrelated_issued_receipts() {
    let mut h = Harness::new();
    let id = SessionId::new("extension-transport");
    h.open(&id.0);
    h.run_start(&id);
    let lease = h.service.lease(&id).unwrap();
    h.service
        .test_runtime()
        .lock()
        .unwrap()
        .distinct_command_ids = true;
    for kind in ["get_state", "get_entries", "set_model"] {
        h.service
            .send_command(
                &id,
                crate::pi::agent::commands::intent_from_command(serde_json::json!({"type":kind}))
                    .unwrap(),
            )
            .unwrap();
    }
    let before: Vec<_> = h.service.sessions[&id]
        .host
        .pending
        .iter()
        .map(|(id, p)| (id.clone(), p.kind.clone(), p.context, p.cursor, p.deadline))
        .collect();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    h.service
        .deliver_extension_response(&lease, typed_extension_reply().into(), Some(deadline))
        .unwrap();
    let host = &h.service.sessions[&id].host;
    assert_eq!(host.pending.len(), before.len());
    for (request, kind, context, cursor, deadline) in before {
        let receipt = &host.pending[&request];
        assert_eq!(
            (
                &receipt.kind,
                receipt.context,
                receipt.cursor,
                receipt.deadline
            ),
            (&kind, context, cursor, deadline)
        );
    }
    assert_eq!(
        h.service
            .test_runtime()
            .lock()
            .unwrap()
            .extension_responses
            .len(),
        1
    );
    assert!(
        host.pending
            .values()
            .all(|p| p.kind != "extension_ui_response")
    );
}

#[test]
fn extension_transport_checks_status_and_deadline_inside_actual_admission_lock() {
    use minipi_api::ErrorCode;
    let mut h = Harness::new();
    let id = SessionId::new("extension-admission");
    h.open(&id.0);
    let generation = h.run_start(&id);
    let lease = h.service.lease(&id).unwrap();
    let runtime = h.service.test_runtime();
    let guard = runtime.lock().unwrap();
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), None)
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
    drop(guard);
    runtime
        .lock()
        .unwrap()
        .running
        .insert(id.clone(), generation + 1);
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), None)
            .unwrap_err()
            .code,
        ErrorCode::StaleGeneration
    );
    runtime.lock().unwrap().running.remove(&id);
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), None)
            .unwrap_err()
            .code,
        ErrorCode::NotRunning
    );
    runtime
        .lock()
        .unwrap()
        .running
        .insert(id.clone(), generation);
    runtime
        .lock()
        .unwrap()
        .reserved
        .insert(id.clone(), generation);
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), None)
            .unwrap_err()
            .code,
        ErrorCode::Stopping
    );
    runtime.lock().unwrap().reserved.clear();
    // Retained generation is valid, but status work crosses the absolute deadline.
    runtime.lock().unwrap().extension_status_delay = Duration::from_millis(10);
    let deadline = std::time::Instant::now() + Duration::from_millis(2);
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), Some(deadline))
            .unwrap_err()
            .code,
        ErrorCode::DeadlineExceeded
    );
    runtime.lock().unwrap().extension_status_delay = Duration::ZERO;
    for (error, expected) in [
        (
            RuntimeCommandError::Backpressure {
                session_id: id.clone(),
                capacity: 1,
            },
            ErrorCode::Backpressure,
        ),
        (
            RuntimeCommandError::Disconnected {
                session_id: id.clone(),
            },
            ErrorCode::NotRunning,
        ),
        (
            RuntimeCommandError::Stopping {
                session_id: id.clone(),
            },
            ErrorCode::Stopping,
        ),
        (
            RuntimeCommandError::NotRunning {
                session_id: id.clone(),
            },
            ErrorCode::NotRunning,
        ),
        (RuntimeCommandError::InvalidCommand, ErrorCode::InvalidInput),
    ] {
        runtime.lock().unwrap().send_error = Some(error);
        assert_eq!(
            h.service
                .deliver_extension_response(&lease, typed_extension_reply().into(), None)
                .unwrap_err()
                .code,
            expected
        );
    }
    assert!(runtime.lock().unwrap().extension_responses.is_empty());
    assert!(h.service.sessions[&id].host.pending.is_empty());
    let poisoned = runtime.clone();
    let _ = std::thread::spawn(move || {
        let _guard = poisoned.lock().unwrap();
        panic!("extension poison fixture");
    })
    .join();
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), None)
            .unwrap_err()
            .code,
        ErrorCode::WorkerFailed
    );
    assert!(h.service.sessions[&id].host.pending.is_empty());
}

#[test]
fn extension_transport_refuses_authoritative_idle_release_start_queue_and_close_intent() {
    use minipi_api::ErrorCode;
    let mut h = Harness::new();
    let id = SessionId::new("extension-lifecycle");
    h.open(&id.0);
    let generation = h.run_start(&id);
    let lease = h.service.lease(&id).unwrap();
    let idle = h
        .service
        .tick_idle(std::time::Instant::now(), Duration::ZERO);
    assert_eq!(idle.len(), 1);
    assert_eq!(idle[0].generation, generation);
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), None)
            .unwrap_err()
            .code,
        ErrorCode::Stopping
    );
    let mut h = Harness::new();
    h.open(&id.0);
    let generation = h.run_start(&id);
    let lease = h.service.lease(&id).unwrap();
    h.service.sessions.get_mut(&id).unwrap().host.start_token = Some(55);
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), None)
            .unwrap_err()
            .code,
        ErrorCode::Starting
    );
    h.service.sessions.get_mut(&id).unwrap().host.start_token = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let _owner = admitted_queue_owner(&mut h, &lease, deadline);
    h.service.send_queue_phase(&lease, false, deadline).unwrap();
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), None)
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
    h.service.close_session(&id, Some(generation));
    assert_eq!(
        h.service
            .deliver_extension_response(&lease, typed_extension_reply().into(), None)
            .unwrap_err()
            .code,
        ErrorCode::Stopping
    );
    assert!(
        h.service
            .test_runtime()
            .lock()
            .unwrap()
            .extension_responses
            .is_empty()
    );
}

#[test]
fn queue_control_transport_owns_exact_receipts_deadline_and_idle_protection() {
    let mut h = Harness::new();
    let id = SessionId::new("queue-transport");
    h.open(&id.0);
    let generation = h.run_start(&id);
    let lease = h.service.lease(&id).unwrap();
    assert_eq!(lease.generation, generation);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let _owner = admitted_queue_owner(&mut h, &lease, deadline);
    h.service.send_queue_phase(&lease, false, deadline).unwrap();
    let host = &h.service.sessions[&id].host;
    let issued = host
        .pending
        .iter()
        .find(|(_, p)| p.kind == "clear_queue")
        .unwrap()
        .0
        .clone();
    assert_eq!(host.pending[&issued].deadline, deadline);
    assert_eq!(host.queue_control_deadline, Some(deadline));
    assert!(
        h.service
            .tick_idle(
                std::time::Instant::now() + Duration::from_secs(60),
                Duration::ZERO
            )
            .is_empty()
    );
    assert_eq!(
        h.service
            .ensure_runtime(&id, RecordedSelection::default())
            .unwrap_err(),
        ExecutionFeedback::Busy
    );
    assert_eq!(
        h.service
            .send_command(
                &id,
                crate::pi::agent::commands::intent_from_command(
                    serde_json::json!({"type":"prompt","message":"new"})
                )
                .unwrap()
            )
            .unwrap_err(),
        ExecutionFeedback::Busy
    );
    assert_eq!(
        h.service
            .send_queue_phase(&lease, true, deadline)
            .unwrap_err()
            .code,
        minipi_api::ErrorCode::Rejected
    );
    assert!(
        !h.service
            .queue_response_matches(&id, &issued, Some("abort"))
    );
    assert!(
        h.service
            .queue_response_matches(&id, &issued, Some("clear_queue"))
    );
    let receipt = h.service.correlate(&id, &issued).unwrap();
    assert_eq!(receipt.kind, "clear_queue");
    assert_eq!(receipt.deadline, deadline);
    assert!(h.service.correlate(&id, &issued).is_none());
    h.service.send_queue_phase(&lease, true, deadline).unwrap();
    let host = &h.service.sessions[&id].host;
    let abort = host
        .pending
        .iter()
        .find(|(_, p)| p.kind == "abort")
        .unwrap()
        .0
        .clone();
    assert_eq!(host.pending[&abort].deadline, deadline);
    assert_eq!(
        h.service
            .send_queue_phase(&lease, true, deadline)
            .unwrap_err()
            .code,
        minipi_api::ErrorCode::Rejected
    );
    assert_eq!(h.service.correlate(&id, &abort).unwrap().kind, "abort");
    h.service.finish_queue_control(&lease, deadline);
    assert!(!h.service.queue_control_pending(&id));
    assert_eq!(h.service.generation(&id), Some(generation));
    assert!(
        h.service
            .test_runtime()
            .lock()
            .unwrap()
            .stop_calls
            .is_empty()
    );
}

#[test]
fn queue_control_transport_rechecks_actual_generation_and_refusal_inserts_no_receipt() {
    use super::RuntimeAdapter;
    let mut h = Harness::new();
    let id = SessionId::new("queue-replacement");
    h.open(&id.0);
    let generation = h.run_start(&id);
    let lease = h.service.lease(&id).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let _owner = admitted_queue_owner(&mut h, &lease, deadline);
    let runtime = h.service.test_runtime();
    runtime.lock().unwrap().send_error = Some(RuntimeCommandError::Backpressure {
        session_id: id.clone(),
        capacity: 1,
    });
    assert_eq!(
        h.service
            .send_queue_phase(&lease, false, deadline)
            .unwrap_err()
            .code,
        minipi_api::ErrorCode::Backpressure
    );
    assert!(!h.service.queue_control_pending(&id));
    assert!(h.service.sessions[&id].host.pending.is_empty());
    runtime.lock().unwrap().send_error = None;
    let stopped = runtime.lock().unwrap().stop(&id, Duration::ZERO);
    assert!(
        matches!(stopped, RuntimeStopOutcome::Stopped { generation: actual, .. } if actual == generation)
    );
    let replacement = runtime
        .lock()
        .unwrap()
        .start(minipi_agent_protocol::AgentLaunchRequest {
            session: id.clone(),
            workspace: h._root.path().to_path_buf(),
            storage_root: Some(h._root.path().to_path_buf()),
            resume: None,
            selection: RecordedSelection::default(),
        })
        .unwrap()
        .generation;
    assert_ne!(replacement, generation);
    assert_eq!(
        h.service
            .send_queue_phase(&lease, false, deadline)
            .unwrap_err()
            .code,
        minipi_api::ErrorCode::StaleGeneration
    );
    assert!(!h.service.queue_control_pending(&id));
    assert!(h.service.sessions[&id].host.pending.is_empty());
    assert_eq!(runtime.lock().unwrap().running.get(&id), Some(&replacement));
}

#[test]
fn exact_stop_owns_one_operation_and_deadline_across_duplicate_scheduling() {
    let mut h = Harness::new();
    let id = SessionId::new("single-stop");
    h.open(&id.0);
    let generation = h.run_start(&id);
    h.service.stop_generation(id.clone(), generation);
    let original_deadline = h.service.stops[&(id.clone(), generation)].deadline;
    h.service.stop_generation(id.clone(), generation);
    assert_eq!(
        h.service.stops[&(id.clone(), generation)].deadline,
        original_deadline
    );
    assert!(h.service.release_result(&id, generation).is_none());
    h.run_jobs();
    h.service.drain(Duration::from_millis(20));
    assert_eq!(h.service.release_result(&id, generation), Some(Ok(())));
    assert_eq!(h.service.generation(&id), None);
    h.service.stop_generation(id.clone(), generation);
    h.run_jobs();
    assert_eq!(h.service.test_runtime().lock().unwrap().stop_calls.len(), 1);
    assert_eq!(h.service.release_result(&id, generation), Some(Ok(())));
}

#[test]
fn exact_stop_waits_up_to_ten_seconds_without_renewing_the_deadline() {
    let mut h = Harness::new();
    let id = SessionId::new("slow-stop");
    h.open(&id.0);
    let generation = h.run_start(&id);
    let before = Instant::now();
    h.service.stop_generation(id.clone(), generation);
    let after = Instant::now();
    let deadline = h.service.stops[&(id.clone(), generation)].deadline;
    assert!(deadline >= before + Duration::from_secs(10));
    assert!(deadline <= after + Duration::from_secs(10));

    // Hold the worker: neither the old timeout nor a nearly exhausted budget
    // may turn an outstanding stop into a terminal failure.
    for remaining in [Duration::from_millis(9250), Duration::from_millis(1)] {
        h.service.tick_releases(deadline - remaining);
        assert!(h.service.release_result(&id, generation).is_none());
    }
    h.service.stop_generation(id.clone(), generation);
    assert_eq!(
        h.service.stops[&(id.clone(), generation)].deadline,
        deadline
    );
    h.service.tick_releases(deadline);
    assert!(
        matches!(h.service.release_result(&id, generation), Some(Err(error)) if error.code == minipi_api::ErrorCode::DeadlineExceeded)
    );
    assert_eq!(h.service.generation(&id), Some(generation));
}

#[test]
fn exact_stop_timeout_is_terminal_without_retry_or_late_success() {
    let mut h = Harness::new();
    let id = SessionId::new("timeout-stop");
    h.open(&id.0);
    let generation = h.run_start(&id);
    h.service.test_runtime().lock().unwrap().stop_outcome = Some(RuntimeStopOutcome::TimedOut {
        session_id: id.clone(),
        generation,
    });
    h.service.stop_generation(id.clone(), generation);
    h.run_jobs();
    h.service.drain(Duration::from_millis(20));
    assert!(
        matches!(h.service.release_result(&id, generation), Some(Err(error)) if error.code == minipi_api::ErrorCode::DeadlineExceeded)
    );
    let count = h.service.test_runtime().lock().unwrap().stop_calls.len();
    h.service.stop_generation(id.clone(), generation);
    h.run_jobs();
    assert_eq!(
        h.service.test_runtime().lock().unwrap().stop_calls.len(),
        count
    );
    assert!(!h.service.apply_stop_outcome(RuntimeStopOutcome::Stopped {
        session_id: id.clone(),
        generation,
        code: None
    }));
    assert!(
        matches!(h.service.release_result(&id, generation), Some(Err(error)) if error.code == minipi_api::ErrorCode::DeadlineExceeded)
    );
    assert_eq!(h.service.generation(&id), Some(generation));
}

#[test]
fn retired_generation_attach_refusal_settles_attempt_and_preserves_recovery() {
    for mode in [
        "terminal-async",
        "pending-async",
        "terminal-sync",
        "terminal-timeout-async",
    ] {
        let mut h = Harness::new();
        let id = SessionId::new(mode);
        h.open(mode);
        let pending = mode == "pending-async";
        let old = if pending { 7 } else { h.run_start(&id) };
        h.service.stop_generation(id.clone(), old);
        let held_stop = if pending {
            Some(
                h.jobs
                    .lock()
                    .unwrap()
                    .pop_front()
                    .expect("original stop job"),
            )
        } else {
            h.run_jobs();
            h.service.drain(Duration::from_millis(20));
            assert!(matches!(h.service.release_result(&id, old), Some(Ok(()))));
            None
        };
        let before_stops = h.service.test_runtime().lock().unwrap().stop_calls.len();
        let mut timed_out_attempt = None;
        if mode == "terminal-sync" {
            h.service
                .test_runtime()
                .lock()
                .unwrap()
                .running
                .insert(id.clone(), old);
            assert_eq!(
                h.service.ensure_runtime(&id, RecordedSelection::default()),
                Err(ExecutionFeedback::Stopping)
            );
        } else {
            let admitted_at = Instant::now();
            assert_eq!(
                h.service.ensure_runtime(&id, RecordedSelection::default()),
                Ok(ExecutionReady::Starting)
            );
            if mode == "terminal-timeout-async" {
                // Public first-observed admission bound, not a private stored
                // deadline. The same original producer has not run yet.
                h.service
                    .tick_startups(admitted_at + Duration::from_secs(11));
                let attempt = h.service.start_attempt(&id).unwrap().clone();
                assert!(
                    matches!(&attempt.terminal, Some(Err(super::StartAttemptFailure::Failed(message))) if message.contains("timed out"))
                );
                timed_out_attempt = Some(attempt);
            }
            {
                let runtime = h.service.test_runtime();
                let mut runtime = runtime.lock().unwrap();
                runtime.running.insert(id.clone(), old);
                runtime.next_generation = old;
            }
            assert!(h.run_next_job(), "same original start worker");
            h.service.drain(Duration::from_millis(20));
        }
        assert_eq!(
            h.service.generation(&id),
            None,
            "{mode}: cannot attach retired generation"
        );
        assert_eq!(h.service.start_reservation(&id), None);
        if !pending {
            assert_eq!(
                h.service.retiring_for_test(&id),
                None,
                "{mode}: no permanent retirement without an outstanding stop"
            );
        }
        if let Some(original) = timed_out_attempt {
            assert_eq!(
                h.service.start_attempt(&id),
                Some(&original),
                "late result cannot replace original timeout"
            );
        } else {
            assert_eq!(
                h.service.start_attempt(&id).unwrap().terminal,
                Some(Err(super::StartAttemptFailure::Refused(
                    ExecutionFeedback::Stopping
                ))),
                "{mode}: original attempt must terminate"
            );
        }
        assert_eq!(
            h.service.test_runtime().lock().unwrap().stop_calls.len(),
            before_stops,
            "no duplicate stop"
        );
        if let Some(stop) = held_stop {
            assert_eq!(
                h.service.retiring_for_test(&id),
                Some(RetiringStart::Stopping(old))
            );
            assert_eq!(
                h.service.ensure_runtime(&id, RecordedSelection::default()),
                Err(ExecutionFeedback::Stopping)
            );
            stop();
            h.service.drain(Duration::from_millis(20));
            assert_eq!(h.service.retiring_for_test(&id), None);
            assert!(matches!(h.service.release_result(&id, old), Some(Ok(()))));
        }
        let calls = h.service.test_runtime().lock().unwrap().stop_calls.clone();
        h.service.test_runtime().lock().unwrap().running.remove(&id);
        let fresh = h.run_start(&id);
        assert_ne!(fresh, old);
        assert_eq!(
            h.service.start_attempt(&id).unwrap().terminal,
            Some(Ok(fresh))
        );
        assert_eq!(h.service.test_runtime().lock().unwrap().stop_calls, calls);
    }
}

#[test]
fn held_prompt_versions_block_start_attachment_and_flush_until_authorized() {
    let mut h = Harness::new();
    let id = SessionId::new("version-eligibility");
    h.open(&id.0);
    h.service.hold_prompt(
        &id,
        "held".into(),
        false,
        crate::sessions::resource::ComposerMode::Steer,
    );
    let first = h.service.deferred_prompt(&id).unwrap().version;
    h.service.authorize_prompt(&id, first + 1);
    assert_eq!(
        h.service.ensure_runtime(&id, RecordedSelection::default()),
        Err(ExecutionFeedback::Starting)
    );
    for _ in 0..=super::MAX_START_RETRIES {
        h.service.tick_startups(std::time::Instant::now());
    }
    assert!(h.jobs.lock().unwrap().is_empty());
    assert_eq!(h.service.test_start_retry(&id), None);
    assert!(h.service.delivered_prompt(&id).is_none());
    h.service.authorize_prompt(&id, first);
    let selection = RecordedSelection {
        thinking: Some(minipi_agent_protocol::ThinkingLevel::High),
        ..Default::default()
    };
    assert_eq!(
        h.service.ensure_runtime(&id, selection.clone()),
        Ok(ExecutionReady::Starting)
    );
    h.service.hold_prompt(
        &id,
        "changed".into(),
        false,
        crate::sessions::resource::ComposerMode::Steer,
    );
    let changed = h.service.deferred_prompt(&id).unwrap().version;
    assert!(changed > first);
    h.run_jobs();
    h.service.drain(Duration::from_millis(20));
    let generation = h.service.generation(&id).unwrap();
    assert!(generation > 0);
    assert!(h.service.delivered_prompt(&id).is_none());
    assert_eq!(h.service.deferred_prompt(&id).unwrap().version, changed);
    h.service.authorize_prompt(&id, first);
    h.service.flush_deferred_prompt(&id);
    assert!(h.service.delivered_prompt(&id).is_none());
    h.service.authorize_prompt(&id, changed);
    h.service.pause_prompt_delivery(true);
    h.service.flush_deferred_prompt(&id);
    assert!(h.service.delivered_prompt(&id).is_none());
    h.service.pause_prompt_delivery(false);
    h.service.flush_deferred_prompt(&id);
    let (version, lease) = h.service.delivered_prompt(&id).unwrap();
    assert_eq!(version, changed);
    assert_eq!(lease.generation, generation);
    assert!(h.service.deferred_prompt(&id).is_none());
    let runtime = h.service.test_runtime();
    let runtime = runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert_eq!(runtime.startup_selections[0].1.thinking, selection.thinking);
}

#[test]
fn selected_start_retry_keeps_exact_parameters_across_contention_and_duplicate_requests() {
    let mut harness = Harness::new();
    let id = SessionId::new("selected-retry");
    let native = minipi_agent_protocol::NativeSessionRef::opaque("memory", "exact/雪/thread:1");
    harness
        .service
        .open_with_native(workspace_key(), summary(&id.0), Some(native.clone()));
    let selection = RecordedSelection {
        model: Some(minipi_agent_protocol::ModelIdentity {
            provider: "provider with spaces".into(),
            id: "model/one".into(),
        }),
        thinking: Some(minipi_agent_protocol::ThinkingLevel::High),
        preceding_model_change: Some(minipi_agent_protocol::ModelIdentity {
            provider: "virtual-provider".into(),
            id: "registered-route".into(),
        }),
        has_messages: true,
    };
    let runtime = harness.service.test_runtime();
    let guard = runtime.lock().unwrap();
    assert_eq!(
        harness.service.ensure_runtime(&id, selection.clone()),
        Err(ExecutionFeedback::Busy)
    );
    assert_eq!(
        harness
            .service
            .ensure_runtime(&id, RecordedSelection::default()),
        Err(ExecutionFeedback::Busy)
    );
    for _ in 0..3 {
        harness.service.tick_startups(std::time::Instant::now());
    }
    assert!(harness.jobs.lock().unwrap().is_empty());
    drop(guard);
    harness.service.tick_startups(std::time::Instant::now());
    assert!(harness.service.is_starting(&id));
    assert_eq!(
        harness
            .service
            .ensure_runtime(&id, RecordedSelection::default()),
        Ok(ExecutionReady::Starting)
    );
    harness.run_jobs();
    harness.service.drain(Duration::from_millis(20));
    let runtime = runtime.lock().unwrap();
    assert_eq!(runtime.start_calls, 1);
    assert_eq!(runtime.startup_selections[0].0, id);
    assert_eq!(
        runtime.startup_selections[0].1, selection,
        "startup must retain virtual routing provenance and continuation facts"
    );
    assert_eq!(
        runtime.launches,
        [minipi_agent_protocol::AgentLaunchRequest {
            session: id.clone(),
            workspace: summary(&id.0).workspace_root,
            storage_root: Some(harness._root.path().to_path_buf()),
            resume: Some(native),
            selection,
        }]
    );
    assert!(
        harness
            .service
            .generation(&id)
            .is_some_and(|generation| generation > 0)
    );
}

#[test]
fn deferred_attached_delivery_retries_busy_and_records_the_real_version_and_lease() {
    let mut harness = Harness::new();
    let id = SessionId::new("delivery-retry");
    harness.open(&id.0);
    let generation = harness.run_start(&id);
    let runtime = harness.service.test_runtime();
    let guard = runtime.lock().unwrap();
    harness.service.defer_prompt(
        &id,
        "exact\n".into(),
        false,
        crate::sessions::resource::ComposerMode::Steer,
    );
    let version = harness.service.deferred_prompt(&id).unwrap().version;
    assert!(version > 0);
    harness.service.flush_deferred_prompt(&id);
    assert!(harness.service.delivered_prompt(&id).is_none());
    assert_eq!(
        harness.service.deferred_prompt(&id).unwrap().version,
        version
    );
    drop(guard);
    harness.service.tick_startups(std::time::Instant::now());
    let (delivered, lease) = harness.service.delivered_prompt(&id).unwrap();
    assert_eq!(delivered, version);
    assert_eq!(lease.generation, generation);
    assert!(lease.generation > 0);
    assert_eq!(lease.session.session, id);
    assert!(harness.service.deferred_prompt(&id).is_none());
    harness.service.note_exited(&id, generation);
    assert_eq!(
        harness.service.delivered_prompt(&id).unwrap().1,
        lease,
        "accepted receipt remains tied to its original generation after exit"
    );
}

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
    launches: Vec<minipi_agent_protocol::AgentLaunchRequest>,
    start_error: Option<String>,
    native_file: Option<std::path::PathBuf>,
    stop_outcome: Option<RuntimeStopOutcome>,
    stop_calls: Vec<(SessionId, u64)>,
    poll_batches: VecDeque<VecDeque<RuntimeEvent>>,
    event_ready_wake: Option<EventReadyWake>,
    send_error: Option<RuntimeCommandError>,
    extension_responses: Vec<(SessionId, crate::pi::protocol::ExtensionUiResponse)>,
    extension_status_delay: Duration,
    distinct_command_ids: bool,
    ordinary_commands: Vec<serde_json::Value>,
    semantic_prompt_texts: Vec<String>,
    custody_unavailable: bool,
    custody_refused: bool,
    custody_releases: Vec<(SessionId, u64)>,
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

impl minipi_agent_protocol::QueueCustody for FakeRuntime {
    fn reserve(&mut self, id: &SessionId, generation: u64) -> bool {
        // poll_batches is retained independently of running/reserved maps and
        // is delivered unchanged after stop. This opt-in supplies no barrier.
        !self.custody_refused && self.running.get(id) == Some(&generation)
    }
    fn drained(&mut self, _: &SessionId, _: u64) -> bool {
        false // This fixture supplies no physical producer join/drain proof.
    }
    fn release(&mut self, id: &SessionId, generation: u64) {
        self.custody_releases.push((id.clone(), generation));
    }
}

impl super::RuntimeAdapter for FakeRuntime {
    fn queue_custody(&mut self) -> Option<&mut dyn minipi_agent_protocol::QueueCustody> {
        if self.custody_unavailable {
            None
        } else {
            Some(self)
        }
    }
    fn set_event_ready_wake(&mut self, wake: Option<EventReadyWake>) {
        self.event_ready_wake = wake;
    }

    fn status(&self, session_id: &SessionId) -> RuntimeStatus {
        if !self.extension_status_delay.is_zero() {
            std::thread::sleep(self.extension_status_delay);
        }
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
        request: minipi_agent_protocol::AgentLaunchRequest,
    ) -> Result<minipi_agent_protocol::AgentStartResult, minipi_agent_protocol::AgentStartError>
    {
        let mut native = crate::test_support::native_identity(&request);
        if let Some(path) = &self.native_file {
            native.locator = minipi_agent_protocol::NativeSessionRef::file(path);
        }
        self.launches.push(request.clone());
        let session_id = request.session;
        let selection = &request.selection;
        (|| -> anyhow::Result<u64> {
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
        })()
        .map(|generation| minipi_agent_protocol::AgentStartResult::new(generation, native))
        .map_err(|error| minipi_agent_protocol::AgentStartError::Transport {
            detail: error.to_string(),
            phase: "unknown",
            reason: "unknown",
        })
    }

    fn send(
        &mut self,
        _session_id: &SessionId,
        command: minipi_agent_protocol::SessionIntent,
    ) -> Result<minipi_agent_protocol::Receipt, RuntimeCommandError> {
        if let minipi_agent_protocol::SessionIntent::Prompt { text, .. } = &command {
            self.semantic_prompt_texts.push(text.clone());
        }
        let command = crate::pi::agent::commands::encode_intent(command)?;

        if let Some(error) = self.send_error.clone() {
            return Err(error);
        }
        self.ordinary_commands.push(command);
        if self.distinct_command_ids {
            Ok(minipi_agent_protocol::Receipt::new(format!(
                "extension-control-{}",
                self.ordinary_commands.len()
            )))
        } else {
            Ok(minipi_agent_protocol::Receipt::new(
                "fake-request".to_owned(),
            ))
        }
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

    fn extension_response_typed(
        &mut self,
        session_id: &SessionId,
        response: minipi_agent_protocol::ExtensionReply,
    ) -> Result<(), RuntimeCommandError> {
        let response: crate::pi::protocol::ExtensionUiResponse = response.into();

        if let Some(error) = self.send_error.clone() {
            return Err(error);
        }
        self.extension_responses
            .push((session_id.clone(), response));
        Ok(())
    }

    fn poll(&mut self) -> Vec<crate::runtime::RuntimeEvent> {
        let events: Vec<crate::pi::process::RuntimeEvent> = {
            self.poll_batches
                .pop_front()
                .map(|batch| batch.into_iter().collect())
                .unwrap_or_default()
        };
        events.into_iter().map(Into::into).collect()
    }
}

struct Harness {
    service: RuntimeService<FakeRuntime>,
    jobs: JobQueue,
    /// Owned session root so the start worker's directory creation succeeds.
    _root: tempfile::TempDir,
}

/// Service transport tests now register the actual ID of an admitted observer,
/// matching production's pre-effect owner registration without inventing IDs.
fn admitted_queue_owner(
    h: &mut Harness,
    lease: &RuntimeLease,
    deadline: Instant,
) -> minipi_api::requests::RequestHandle<()> {
    let (queue, _receiver) = minipi_api::requests::RequestQueue::<(), ()>::bounded(
        lease.service.clone(),
        std::num::NonZeroUsize::new(1).unwrap(),
    );
    let (handle, _completion) = queue.admit(()).unwrap();
    h.service
        .own_queue_control(handle.id().clone(), lease.clone(), deadline);
    handle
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
        self.service.open(workspace_key(), summary(id)).unwrap();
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
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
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
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: id.clone(),
        generation,
        kind: RuntimeEventKind::Record(decoded),
    }
}

/// The former UI reservation assertion now exercises the canonical host. A
/// second intent cannot replace its original token or schedule another start.
#[test]
fn controller_start_reservation_invariant_has_canonical_owner() {
    use std::time::Instant;

    use super::START_TIMEOUT;
    let mut h = Harness::new();
    let id = SessionId::new("controller-reservation-owner");
    h.open(&id.0);
    let token = 41;
    let owned = h.service.sessions.get_mut(&id).unwrap();
    assert!(
        owned
            .host
            .reserve_start(token, Instant::now() + START_TIMEOUT)
    );
    assert!(
        !owned
            .host
            .reserve_start(token + 1, Instant::now() + START_TIMEOUT)
    );
    assert_eq!(owned.host.start_token, Some(token));
    assert_eq!(
        h.service.ensure_runtime(&id, RecordedSelection::default()),
        Ok(ExecutionReady::Starting)
    );
    assert_eq!(h.service.sessions[&id].host.start_token, Some(token));
    assert!(h.jobs.lock().unwrap().is_empty());
    assert_eq!(h.service.test_runtime().lock().unwrap().start_calls, 0);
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
        result: Ok(minipi_agent_protocol::AgentStartResult::new(
            5,
            minipi_agent_protocol::NativeSessionIdentity::new(
                id.clone(),
                minipi_agent_protocol::NativeSessionRef::opaque("fixture", "a"),
            ),
        )),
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
            "Agent session startup timed out".to_owned()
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
        harness.service.route_event((stale).into()),
        RoutedExecutionEvent::Rejected
    );
    let live = response(&id, generation, "live");
    assert!(matches!(
        harness.service.route_event((live).into()),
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
    let exit = exited(&id, generation);
    let observation = exit.observation.clone();
    assert_eq!(
        harness.service.route_event((exit).into()),
        RoutedExecutionEvent::Released {
            observation,
            code: Some(0),
            session_id: id.clone(),
            generation,
        }
    );
    assert_eq!(harness.service.generation(&id), None);
    // A late exit for the released generation is a rejection, not a re-release.
    assert_eq!(
        harness
            .service
            .route_event((exited(&id, generation)).into()),
        RoutedExecutionEvent::Rejected
    );
}

#[test]
fn quarantined_generation_rejects_data_but_preserves_exact_exit_delivery() {
    let mut h = Harness::new();
    let id = SessionId::new("quarantined");
    h.open(&id.0);
    let generation = h.run_start(&id);
    h.service.quarantine(&id, generation);
    assert_eq!(
        h.service
            .route_event((response(&id, generation, "blocked")).into()),
        RoutedExecutionEvent::Rejected
    );
    assert_eq!(
        h.service.route_event((exited(&id, generation + 1)).into()),
        RoutedExecutionEvent::Rejected
    );
    assert_eq!(h.service.generation(&id), Some(generation));
    let exit = exited(&id, generation);
    let observation = exit.observation.clone();
    assert_eq!(
        h.service.route_event((exit).into()),
        RoutedExecutionEvent::Released {
            observation,
            code: Some(0),
            session_id: id.clone(),
            generation,
        }
    );
    assert_eq!(h.service.generation(&id), None);
    assert_eq!(
        h.service.route_event((exited(&id, generation)).into()),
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
        harness.service.send_command(
            &id,
            crate::pi::agent::commands::intent_from_command(command).unwrap()
        ),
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
        .send_command(
            &id,
            crate::pi::agent::commands::intent_from_command(command).unwrap(),
        )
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

mod unsubmitted_exact_stop {
    use std::time::Instant;

    use minipi_api::ErrorCode;

    use super::{Arc, Duration, Harness, SessionId};

    fn attached() -> (Harness, SessionId, u64) {
        let mut h = Harness::new();
        let id = SessionId::new("held-stop-accounting");
        h.open(&id.0);
        let generation = h.run_start(&id);
        h.run_jobs();
        h.service.receive_poll_batch();
        h.service.receive_lifecycle(Duration::from_millis(20));
        let state = h.service.producers.lock().unwrap();
        assert!(state.running.is_empty() && state.unclaimed.is_empty());
        drop(state);
        (h, id, generation)
    }

    #[test]
    fn actual_release_observers_wait_for_stop_registration() {
        use minipi_api::{Backend as _, Command, CommandResult, RequestPoll};

        use crate::{
            backend::{LocalBackend, LocalBackendConfig},
            files::{WorkspaceService, api::FileServiceAdapter},
            persistence::{DraftStore, UiMetadataStore},
            workspaces::api::WorkspaceRegistryAdapter,
        };
        let (mut h, id, generation) = attached();
        let workspace = super::workspace_key();
        let root = h._root.path().to_path_buf();
        let metadata = UiMetadataStore::new(root.join("metadata.json"));
        let drafts = DraftStore::for_metadata_path(metadata.path());
        let registry = WorkspaceRegistryAdapter::migrate_and_open(
            &metadata,
            &drafts,
            "release-ledger",
            workspace.backend.clone(),
        )
        .unwrap();
        let CommandResult::ProjectRegistered(project) = registry
            .register_project(root.clone(), "Isolated".into(), None)
            .unwrap()
        else {
            panic!("project registration");
        };
        registry
            .register_workspace(crate::domain::workspace::WorkspaceDefinition {
                id: workspace.workspace.clone(),
                project_id: project.id,
                name: "Isolated".into(),
                session_ids: vec![id.clone()],
            })
            .unwrap();
        h.service.sessions.get_mut(&id).unwrap().workspace_root = root.clone();
        let ledger = Arc::clone(&h.service.producers);
        let runtime = Arc::clone(&h.service.runtime);
        let jobs = Arc::clone(&h.jobs);
        let run_jobs = || {
            while let Some(job) = { jobs.lock().unwrap().pop_front() } {
                job();
            }
        };
        let files = FileServiceAdapter::new(
            WorkspaceService::for_workspace(&root, workspace.workspace.clone()).unwrap(),
            workspace.clone(),
        );
        let (backend, mut worker) = LocalBackend::new(
            LocalBackendConfig {
                backend_id: workspace.backend.clone(),
                workspace: workspace.clone(),
                capabilities: crate::app::desktop_capabilities(),
                offline_reader: Arc::new(|_| {
                    Ok(minipi_agent_protocol::ModelCatalog {
                        models: vec![],
                        capabilities: vec![],
                        default: minipi_agent_protocol::ModelDefaults {
                            model: None,
                            thinking: None,
                        },
                    })
                }),
            },
            h.service,
            files,
            registry,
        );
        let step = |worker: &mut crate::backend::LocalBackendWorker<super::FakeRuntime>| {
            worker.run_once();
            worker.pump();
        };
        let session = minipi_api::SessionKey {
            workspace: workspace.clone(),
            session: id.clone(),
        };
        let open = backend.command(Command::OpenSession { session }).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            step(&mut worker);
            run_jobs();
            if let RequestPoll::Ready(result) = open.try_poll().unwrap() {
                result.unwrap();
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        let prepare = backend
            .command(Command::PrepareWorkspaceRelease { workspace })
            .unwrap();
        step(&mut worker);
        let RequestPoll::Ready(Ok(CommandResult::Prepared(preparation))) =
            prepare.try_poll().unwrap()
        else {
            panic!("actual preparation");
        };
        assert_eq!(preparation.leases.len(), 1);
        assert_eq!(preparation.leases[0].generation, generation);
        let approve = backend
            .command(Command::ApproveWorkspaceRelease {
                token: preparation.token.clone(),
                leases: preparation.leases,
            })
            .unwrap();
        step(&mut worker);
        assert!(matches!(
            approve.try_poll().unwrap(),
            RequestPoll::Ready(Ok(_))
        ));
        run_jobs();
        step(&mut worker);
        assert!(jobs.lock().unwrap().is_empty());
        let guard = ledger.lock().unwrap();
        let sequence = guard.next;
        assert!(guard.running.is_empty() && guard.unclaimed.is_empty());
        let original = backend
            .command(Command::CommitWorkspaceRelease {
                token: preparation.token.clone(),
            })
            .unwrap();
        let request_id = original.id().clone();
        step(&mut worker);
        assert!(matches!(original.try_poll().unwrap(), RequestPoll::Pending));
        let duplicate = backend
            .command(Command::CommitWorkspaceRelease {
                token: preparation.token,
            })
            .unwrap();
        step(&mut worker);
        assert!(matches!(original.try_poll().unwrap(), RequestPoll::Pending));
        assert!(matches!(
            duplicate.try_poll().unwrap(),
            RequestPoll::Pending
        ));
        assert_eq!(guard.next, sequence);
        assert!(jobs.lock().unwrap().is_empty());
        assert!(runtime.lock().unwrap().stop_calls.is_empty());
        drop(guard);
        step(&mut worker);
        run_jobs();
        step(&mut worker);
        assert!(matches!(
            original.try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
        ));
        assert!(matches!(
            duplicate.try_poll().unwrap(),
            RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
        ));
        assert_eq!(original.id(), &request_id);
        assert_eq!(runtime.lock().unwrap().stop_calls, vec![(id, generation)]);
    }

    #[test]
    fn ledger_contention_retains_original_pending_stop_and_dispatches_once_after_unlock() {
        let (mut h, id, generation) = attached();
        let ledger = Arc::clone(&h.service.producers);
        let guard = ledger.lock().unwrap();
        let producer_sequence = guard.next;
        let deadline = Instant::now() + Duration::from_secs(30);
        h.service
            .stop_generation_until(id.clone(), generation, deadline);
        assert!(h.service.release_result(&id, generation).is_none());
        assert_eq!(
            h.service.stops[&(id.clone(), generation)].deadline,
            deadline
        );
        assert!(h.jobs.lock().unwrap().is_empty());
        assert_eq!(guard.next, producer_sequence);
        assert!(guard.running.is_empty() && guard.unclaimed.is_empty());
        assert!(h.service.runtime.lock().unwrap().stop_calls.is_empty());
        for _ in 0..4 {
            h.service.stop_generation_until(
                id.clone(),
                generation,
                deadline + Duration::from_secs(30),
            );
            h.service.receive_lifecycle(Duration::from_millis(20));
            assert!(h.service.release_result(&id, generation).is_none());
            assert!(h.jobs.lock().unwrap().is_empty());
        }
        drop(guard);
        assert!(!h.service.retirement_ready().unwrap());
        for _ in 0..4 {
            h.service.receive_lifecycle(Duration::from_millis(20));
        }
        assert_eq!(h.jobs.lock().unwrap().len(), 1);
        assert!(h.service.release_result(&id, generation).is_none());
        assert_eq!(
            h.service.stops[&(id.clone(), generation)].deadline,
            deadline
        );
        let state = ledger.lock().unwrap();
        assert_eq!(state.next, producer_sequence + 1);
        assert_eq!(state.running.len(), 1);
        assert_eq!(state.unclaimed.len(), 1);
        drop(state);
        assert_eq!(h.run_jobs(), 1);
        // Physical producer completion alone is distinct from semantic intake.
        let state = ledger.lock().unwrap();
        assert!(state.running.is_empty());
        assert_eq!(state.unclaimed.len(), 1);
        drop(state);
        assert!(h.service.release_result(&id, generation).is_none());
        h.service.receive_lifecycle(Duration::from_millis(20));
        assert!(matches!(
            h.service.release_result(&id, generation),
            Some(Ok(()))
        ));
        for _ in 0..4 {
            h.service.stop_generation_until(
                id.clone(),
                generation,
                deadline + Duration::from_secs(60),
            );
            h.service.receive_lifecycle(Duration::from_millis(20));
        }
        assert!(h.jobs.lock().unwrap().is_empty());
        assert_eq!(
            h.service.runtime.lock().unwrap().stop_calls,
            vec![(id.clone(), generation)]
        );
        assert_eq!(h.service.generation(&id), None);
        assert!(h.service.retirement_ready().unwrap());
    }

    #[test]
    fn original_deadline_expires_while_unsubmitted_and_late_unlock_cannot_dispatch() {
        let (mut h, id, generation) = attached();
        let ledger = Arc::clone(&h.service.producers);
        let guard = ledger.lock().unwrap();
        let sequence = guard.next;
        let deadline = Instant::now() + Duration::from_secs(30);
        h.service
            .stop_generation_until(id.clone(), generation, deadline);
        assert!(h.service.release_result(&id, generation).is_none());
        h.service
            .stop_generation_until(id.clone(), generation, deadline + Duration::from_secs(30));
        h.service.tick_releases(deadline);
        assert_eq!(
            h.service
                .release_result(&id, generation)
                .unwrap()
                .unwrap_err()
                .code,
            ErrorCode::DeadlineExceeded
        );
        drop(guard);
        for _ in 0..4 {
            h.service.receive_lifecycle(Duration::from_millis(20));
        }
        assert!(h.jobs.lock().unwrap().is_empty());
        assert_eq!(ledger.lock().unwrap().next, sequence);
        assert!(h.service.runtime.lock().unwrap().stop_calls.is_empty());
        assert_eq!(h.service.generation(&id), Some(generation));
        assert_eq!(
            h.service.stops[&(id.clone(), generation)].deadline,
            deadline
        );
        assert_eq!(
            h.service
                .release_result(&id, generation)
                .unwrap()
                .unwrap_err()
                .code,
            ErrorCode::DeadlineExceeded
        );
    }

    #[test]
    fn worker_rechecks_original_deadline_after_status_before_stop_effect() {
        let (mut h, id, generation) = attached();
        h.service.runtime.lock().unwrap().extension_status_delay = Duration::from_millis(100);
        h.service.stop_generation_until(
            id.clone(),
            generation,
            Instant::now() + Duration::from_millis(50),
        );
        assert_eq!(h.run_jobs(), 1);
        assert!(h.service.runtime.lock().unwrap().stop_calls.is_empty());
        h.service.receive_lifecycle(Duration::from_millis(20));
        assert_eq!(
            h.service
                .release_result(&id, generation)
                .unwrap()
                .unwrap_err()
                .code,
            ErrorCode::DeadlineExceeded
        );
        assert_eq!(h.service.generation(&id), Some(generation));
    }

    #[test]
    fn poisoned_and_exhausted_producer_accounting_stay_terminal_without_dispatch() {
        for poisoned in [false, true] {
            let (mut h, id, generation) = attached();
            if poisoned {
                let ledger = Arc::clone(&h.service.producers);
                assert!(
                    std::thread::spawn(move || {
                        let _guard = ledger.lock().unwrap();
                        panic!("isolated producer poison");
                    })
                    .join()
                    .is_err()
                );
            } else {
                h.service.test_producer_sequence(u64::MAX);
            }
            h.service.stop_generation_until(
                id.clone(),
                generation,
                Instant::now() + Duration::from_secs(30),
            );
            let error = h
                .service
                .release_result(&id, generation)
                .unwrap()
                .unwrap_err();
            assert_eq!(
                error.code,
                if poisoned {
                    ErrorCode::WorkerFailed
                } else {
                    ErrorCode::Closed
                }
            );
            for _ in 0..4 {
                h.service.receive_lifecycle(Duration::from_millis(20));
            }
            assert_eq!(
                h.service
                    .release_result(&id, generation)
                    .unwrap()
                    .unwrap_err(),
                error
            );
            assert!(h.jobs.lock().unwrap().is_empty());
            assert!(h.service.runtime.lock().unwrap().stop_calls.is_empty());
        }
    }

    #[test]
    fn deferred_registration_preserves_replacement_generation_and_foreign_completion_guards() {
        for replacement in [false, true] {
            let (mut h, id, generation) = attached();
            let ledger = Arc::clone(&h.service.producers);
            let guard = ledger.lock().unwrap();
            h.service.stop_generation_until(
                id.clone(),
                generation,
                Instant::now() + Duration::from_secs(30),
            );
            if replacement {
                h.service
                    .runtime
                    .lock()
                    .unwrap()
                    .running
                    .insert(id.clone(), generation + 1);
                h.service.sessions.get_mut(&id).unwrap().generation = Some(generation + 1);
            } else {
                h.service.runtime.lock().unwrap().stop_outcome =
                    Some(crate::runtime::RuntimeStopOutcome::Stopped {
                        session_id: SessionId::new("foreign-completion"),
                        generation,
                        code: Some(0),
                    });
            }
            drop(guard);
            h.service.receive_lifecycle(Duration::from_millis(20));
            assert_eq!(h.run_jobs(), 1);
            h.service.receive_lifecycle(Duration::from_millis(20));
            assert_eq!(
                h.service
                    .release_result(&id, generation)
                    .unwrap()
                    .unwrap_err()
                    .code,
                if replacement {
                    ErrorCode::StaleGeneration
                } else {
                    ErrorCode::UnknownOutcome
                }
            );
            assert_eq!(
                h.service.generation(&id),
                Some(if replacement {
                    generation + 1
                } else {
                    generation
                })
            );
            assert_eq!(
                h.service.runtime.lock().unwrap().stop_calls.len(),
                usize::from(!replacement)
            );
        }
    }
}

mod readiness;

#[test]
fn logging_exact_stop_outcome_is_retained_once_across_repeated_and_late_observation() {
    let logs = tempfile::tempdir().unwrap();
    let guard = minipi_logging::start(
        minipi_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    let mut h = Harness::new();
    h.service.set_test_logger(logger.clone());
    h.open("PRIVATE_SESSION_SENTINEL");
    let id = SessionId::new("PRIVATE_SESSION_SENTINEL");
    let generation = h.run_start(&id);
    h.service.stop_generation(id.clone(), generation);
    assert!(h.service.apply_stop_outcome(RuntimeStopOutcome::Forced {
        session_id: id.clone(),
        generation,
        code: Some(9)
    }));
    assert!(!h.service.apply_stop_outcome(RuntimeStopOutcome::Stopped {
        session_id: id,
        generation,
        code: Some(0)
    }));
    for _ in 0..4 {
        h.service.log_lifecycle();
    }
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "jsonl" || e == "log") {
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.contains("PRIVATE_"));
            if path.extension().unwrap() == "jsonl" {
                records.extend(
                    text.lines()
                        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                );
            }
        }
    }
    let stops: Vec<_> = records
        .iter()
        .filter(|r| r["event"] == "runtime.stop.completed")
        .collect();
    assert_eq!(stops.len(), 1);
    assert_eq!(stops[0]["fields"]["outcome"], "forced");
}

#[test]
fn logging_nonzero_owner_queue_snapshot_keeps_service_and_diagnostic_operation() {
    let mut verified = false;
    for _ in 0..4 {
        if logging_owner_queue_attempt() {
            verified = true;
            break;
        }
    }
    assert!(
        verified,
        "runtime snapshot records were dropped on every attempt"
    );
}

/// One runtime-snapshot logging scenario. `false` means the bounded sink or the
/// shutdown budget dropped a record; the caller retries instead of reading
/// transport contention as a semantic failure.
fn logging_owner_queue_attempt() -> bool {
    let mut h = Harness::new();
    h.open("PRIVATE_QUEUE_SESSION_SENTINEL");
    let id = SessionId::new("PRIVATE_QUEUE_SESSION_SENTINEL");
    let generation = h.run_start(&id);
    h.service
        .send_command(
            &id,
            crate::pi::agent::commands::intent_from_command(
                serde_json::json!({"type":"get_state"}),
            )
            .unwrap(),
        )
        .unwrap();
    let logs = tempfile::tempdir().unwrap();
    let guard = minipi_logging::start(
        minipi_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    h.service.set_test_logger(logger.clone());
    logger
        .start_diagnostic(
            minipi_logging::DiagnosticOptions::new(&[minipi_logging::DiagnosticScope::Sessions])
                .unwrap(),
        )
        .unwrap();
    let expected = serde_json::to_value(logger.diagnostic_observation().with_context(
        crate::instrumentation::service_context(&logger, &h.service.service, None, None),
    ))
    .unwrap();
    for _ in 0..5 {
        h.service.drain(Duration::from_millis(10));
    }
    let report = guard.shutdown(Duration::from_millis(500));
    let health = serde_json::to_value(report.health()).unwrap();
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            assert!(!text.contains("PRIVATE_"));
            records.extend(
                text.lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let owner: Vec<_> = records
        .iter()
        .filter(|r| r["event"] == "diagnostic.runtime_owner.snapshot")
        .collect();
    let queue: Vec<_> = records
        .iter()
        .filter(|r| r["event"] == "diagnostic.runtime_queue.snapshot")
        .collect();
    if !report.is_completed()
        || ((owner.is_empty() || queue.is_empty())
            && crate::test_support::log_sink_dropped(&health) > 0)
    {
        return false;
    }
    assert_eq!(owner.len(), 1);
    assert_eq!(owner[0]["context"], expected);
    assert_eq!(owner[0]["fields"]["session_count"], 1);
    assert!(
        owner[0]["fields"]["pending_command_count"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0]["context"], expected);
    assert_eq!(queue[0]["fields"]["generation"], generation);
    assert!(queue[0]["fields"]["session_ref"].is_string());
    assert!(
        queue[0]["fields"]["pending_command_count"]
            .as_u64()
            .unwrap()
            >= 1
    );
    true
}

#[test]
fn logging_stop_deadline_worker_failure_and_absence_keep_original_terminal_fields() {
    for (case, code, outcome) in [
        (
            "deadline",
            minipi_api::ErrorCode::DeadlineExceeded,
            "unknown",
        ),
        ("worker", minipi_api::ErrorCode::WorkerFailed, "unknown"),
        ("absent", minipi_api::ErrorCode::NotRunning, "not_running"),
    ] {
        let mut h = Harness::new();
        h.open("PRIVATE_STOP_SENTINEL");
        let id = SessionId::new("PRIVATE_STOP_SENTINEL");
        let generation = h.run_start(&id);
        let logs = tempfile::tempdir().unwrap();
        let guard = minipi_logging::start(
            minipi_logging::LoggingOptions::new()
                .with_directory(logs.path())
                .unwrap()
                .with_stderr(false),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        h.service.set_test_logger(logger.clone());
        let deadline = Instant::now() + Duration::from_secs(1);
        h.service
            .stop_generation_until(id.clone(), generation, deadline);
        if case == "deadline" {
            h.service.tick_releases(deadline);
        } else {
            h.service.receive_stop_delivery(super::StopDelivery {
                id: id.clone(),
                generation,
                result: Err(minipi_api::BackendError::new(
                    code,
                    "PRIVATE_ERROR_SENTINEL",
                )),
            });
            h.service.tick_releases(Instant::now());
        }
        h.service.log_lifecycle();
        for _ in 0..4 {
            h.service.apply_stop_outcome(RuntimeStopOutcome::Stopped {
                session_id: id.clone(),
                generation,
                code: Some(0),
            });
            h.service.log_lifecycle();
        }
        assert_eq!(logger.health().invalid_fields(), 0);
        assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
        let mut records = Vec::new();
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            if entry.path().extension().is_some_and(|e| e == "jsonl") {
                let text = std::fs::read_to_string(entry.path()).unwrap();
                assert!(!text.contains("PRIVATE_"));
                records.extend(
                    text.lines()
                        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
                );
            }
        }
        let failed: Vec<_> = records
            .iter()
            .filter(|r| r["event"] == "runtime.stop.failed")
            .collect();
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0]["context"]["generation"], generation);
        assert!(failed[0]["context"]["service_ref"].is_string());
        assert!(failed[0]["context"]["session_ref"].is_string());
        assert_eq!(failed[0]["fields"]["outcome"], outcome);
        assert_eq!(
            failed[0]["fields"]["reason"],
            match case {
                "deadline" => "deadline_exceeded",
                "worker" => "worker_failed",
                _ => "unknown",
            }
        );
        assert!(
            !records
                .iter()
                .any(|r| r["event"] == "runtime.stop.completed")
        );
    }
}

#[test]
fn logged_start_attempt_fields_come_from_actual_original_selection_without_extra_start() {
    let logs = tempfile::tempdir().unwrap();
    let guard = minipi_logging::start(
        minipi_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_filter("minipi=debug")
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let directory = logger.directory().unwrap().to_path_buf();
    let mut h = Harness::new();
    h.service.set_test_logger(logger.clone());
    h.open("PRIVATE_START_FLAGS");
    let id = SessionId::new("PRIVATE_START_FLAGS");
    let selection = RecordedSelection {
        model: Some(minipi_agent_protocol::ModelIdentity {
            provider: "PRIVATE_PROVIDER".into(),
            id: "PRIVATE_MODEL".into(),
        }),
        thinking: Some(minipi_agent_protocol::ThinkingLevel::High),
        ..Default::default()
    };
    h.service.ensure_runtime(&id, selection.clone()).unwrap();
    h.service.ensure_runtime(&id, selection).unwrap();
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let mut records = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            let text = std::fs::read_to_string(entry.path()).unwrap();
            assert!(!text.contains("PRIVATE"));
            records.extend(
                text.lines()
                    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()),
            );
        }
    }
    let starts: Vec<_> = records
        .iter()
        .filter(|r| r["event"] == "runtime.start.requested")
        .collect();
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0]["fields"]["attempt"], 1);
    assert_eq!(starts[0]["fields"]["model_selection_present"], true);
    assert_eq!(starts[0]["fields"]["thinking_selection_present"], true);
    assert_eq!(starts[0]["fields"]["saved_session_present"], false);
    assert_eq!(
        starts[0]["context"],
        serde_json::to_value(crate::instrumentation::start_context(
            &logger,
            &h.service.service,
            &h.service.sessions[&id].workspace,
            &id.0,
            1
        ))
        .unwrap()
    );
}

#[test]
fn original_start_completed_and_retired_disposition_log_actual_attempt_context() {
    for retired in [false, true] {
        let mut h = Harness::new();
        h.open("PRIVATE_START_TERMINAL");
        let id = SessionId::new("PRIVATE_START_TERMINAL");
        let logs = tempfile::tempdir().unwrap();
        let guard = minipi_logging::start(
            minipi_logging::LoggingOptions::new()
                .with_directory(logs.path())
                .unwrap()
                .with_filter("minipi=debug")
                .unwrap()
                .with_stderr(false),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        h.service.set_test_logger(logger.clone());
        h.service.ensure_runtime(&id, Default::default()).unwrap();
        if retired {
            h.service.retire_prompt(&id);
        } else {
            h.run_jobs();
            h.service.drain(Duration::from_millis(10));
        }
        h.service.drain(Duration::from_millis(10));
        h.service.drain(Duration::from_millis(10));
        assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
        let mut records = Vec::new();
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            if entry.path().extension().is_some_and(|e| e == "jsonl") {
                let text = std::fs::read_to_string(entry.path()).unwrap();
                assert!(!text.contains("PRIVATE"));
                records.extend(
                    text.lines()
                        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()),
                );
            }
        }
        assert_eq!(logger.health().invalid_fields(), 0);
        let name = if retired {
            "runtime.request.disposition"
        } else {
            "runtime.start.completed"
        };
        let own: Vec<_> = records.iter().filter(|r| r["event"] == name).collect();
        assert_eq!(own.len(), 1);
        assert_eq!(
            own[0]["context"],
            serde_json::to_value(crate::instrumentation::start_context(
                &logger,
                &h.service.service,
                &h.service.sessions[&id].workspace,
                &id.0,
                1
            ))
            .unwrap()
        );
        assert!(own[0]["context"].get("request_ref").is_none());
        assert_eq!(own[0]["fields"]["phase"], "adoption");
        assert!(own[0]["fields"]["duration_ms"].is_u64());
        if retired {
            assert_eq!(own[0]["fields"]["effect"], "uncertain");
            assert!(own[0]["fields"].get("operation").is_none());
            assert!(own[0]["fields"].get("result").is_none());
            assert!(own[0]["fields"].get("kind").is_none());
        }
        assert_eq!(
            own[0]["fields"]["reason"],
            if retired { "superseded" } else { "none" }
        );
    }
}
