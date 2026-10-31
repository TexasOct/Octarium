use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

use minipi_agent_protocol::QueueCustody as _;
use serde_json::{Value, json};
mod daily_identity;

use super::{
    super::event_queue::EventQueue, EventSender, ExitReport, FORCED_STOP_TIMEOUT, ProcessControl,
    RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeHandle, RuntimeStopOutcome,
    RuntimeSupervisor, RuntimeWorker, count_stderr_records, send_until_reaped,
};
use crate::{
    domain::SessionId,
    pi::{
        process::lifecycle::RuntimeStopResult,
        protocol::{DecodedRecord, RpcResponse},
    },
};

/// A runtime backed by a bounded command channel with no process behind it.
fn channel_runtime(generation: u64, capacity: usize) -> (RuntimeHandle, Receiver<Value>) {
    let (command_tx, command_rx) = mpsc::sync_channel(capacity);
    let (control_tx, _control_rx) = mpsc::channel::<ProcessControl>();
    let (_done_tx, done_rx) = mpsc::channel::<ExitReport>();
    let events = RuntimeSupervisor::new("pi").event_tx.clone();
    let handle = RuntimeHandle {
        generation,
        events,
        command_capacity: capacity,
        command_tx,
        control_tx,
        worker: RuntimeWorker {
            done_rx,
            report: None,
            reaped: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            dropped_output: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            handle: None,
            readers: Vec::new(),
            writer: None,
        },
    };
    (handle, command_rx)
}

fn supervisor_with_runtime(
    generation: u64,
    capacity: usize,
) -> (RuntimeSupervisor, SessionId, Receiver<Value>) {
    let mut supervisor = RuntimeSupervisor::new("pi");
    let session = SessionId::new("a");
    let (handle, command_rx) = channel_runtime(generation, capacity);
    supervisor.runtimes.insert(session.clone(), handle);
    (supervisor, session, command_rx)
}

fn response_record(id: &str) -> RuntimeEventKind {
    RuntimeEventKind::Record(DecodedRecord::Response(RpcResponse {
        id: Some(id.to_owned()),
        command: Some("prompt".into()),
        success: true,
        data: None,
        error: None,
        raw: json!({"type":"response"}),
    }))
}

#[test]
fn retained_old_response_crosses_replacement_only_after_actual_reader_delivery_and_join() {
    // Channel-backed producer control, not an OS-process/reap claim. IDs
    // still come from the production supervisor's transport admission.
    let (mut supervisor, session, old_commands) = supervisor_with_runtime(1, 2);
    assert!(supervisor.reserve(&session, 1));
    let foreign = SessionId::new("foreign-custody");
    assert!(!supervisor.reserve(&foreign, 1));
    assert!(!supervisor.drained(&foreign, 1));
    minipi_agent_protocol::QueueCustody::release(&mut supervisor, &foreign, 1);
    let request = supervisor
        .send_command(&session, json!({"type":"prompt","message":"old"}))
        .unwrap();
    old_commands.recv_timeout(Duration::from_secs(1)).unwrap();
    let old_event = RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: session.clone(),
        generation: 1,
        kind: response_record(&request),
    };
    let expected = old_event.clone();
    let producer = supervisor.event_tx.clone();
    let (release_tx, release_rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        release_rx.recv().unwrap();
        producer.try_send(old_event).unwrap();
    });
    let mut old = supervisor.runtimes.remove(&session).unwrap();
    old.worker.reaped.store(true, Ordering::Release);
    old.worker.readers.push(reader);
    old.worker.report = Some(ExitReport::Exited { code: Some(0) });
    supervisor.stopping.insert(session.clone(), old.into());
    let (replacement, replacement_commands) = channel_runtime(2, 2);
    supervisor.runtimes.insert(session.clone(), replacement);
    let replacement_request = supervisor
        .send_command(&session, json!({"type":"prompt","message":"new"}))
        .unwrap();
    replacement_commands
        .recv_timeout(Duration::from_secs(1))
        .unwrap();
    assert!(supervisor.poll().is_empty());
    assert!(!supervisor.drained(&session, 1));
    assert!(!supervisor.drained(&session, 2));
    release_tx.send(()).unwrap();
    let until = Instant::now() + Duration::from_secs(1);
    let mut observed = Vec::new();
    while !supervisor.drained(&session, 1) && Instant::now() < until {
        observed.extend(supervisor.poll());
        std::thread::yield_now();
    }
    assert_eq!(observed, vec![expected]);
    assert!(supervisor.drained(&session, 1));
    assert!(!supervisor.drained(&foreign, 1));
    minipi_agent_protocol::QueueCustody::release(&mut supervisor, &foreign, 1);
    assert!(supervisor.drained(&session, 1));
    assert_eq!(
        supervisor.pending_command(&session, &replacement_request),
        Some("prompt")
    );
    assert!(supervisor.poll().is_empty());
    minipi_agent_protocol::QueueCustody::release(&mut supervisor, &session, 1);
    assert!(!supervisor.drained(&session, 1));
}

#[test]
fn protected_response_backpressures_a_full_queue_after_reap_without_a_side_queue() {
    let (mut supervisor, session, commands) = supervisor_with_runtime(1, 1);
    assert!(supervisor.reserve(&session, 1));
    assert!(supervisor.reserve(&session, 1));
    let request = supervisor
        .send_command(&session, json!({"type":"prompt","message":"owned"}))
        .unwrap();
    commands.recv_timeout(Duration::from_secs(1)).unwrap();
    while supervisor
        .event_tx
        .try_send(stderr_event(&session, 1, "full"))
        .is_ok()
    {}
    let sender = supervisor.event_tx.clone();
    let event = RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: session.clone(),
        generation: 1,
        kind: response_record(&request),
    };
    let expected = event.clone();
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        started_tx.send(()).unwrap();
        done_tx
            .send(send_until_reaped(&sender, &AtomicBool::new(true), event))
            .unwrap();
    });
    started_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(done_rx.try_recv(), Err(TryRecvError::Empty));
    minipi_agent_protocol::QueueCustody::release(&mut supervisor, &session, 1);
    assert!(
        supervisor.event_tx.protects_generation(&session, 1),
        "second owner must retain the reader pin"
    );
    let mut observed = supervisor.poll();
    assert!(done_rx.recv_timeout(Duration::from_secs(1)).unwrap());
    reader.join().unwrap();
    observed.extend(supervisor.poll());
    assert_eq!(
        observed.iter().filter(|event| **event == expected).count(),
        1
    );
    assert!(
        !supervisor.drained(&session, 1),
        "a live runtime is not a join/drain barrier"
    );
    minipi_agent_protocol::QueueCustody::release(&mut supervisor, &session, 1);
    assert!(!supervisor.event_tx.protects_generation(&session, 1));
}

fn stderr_event(session: &SessionId, generation: u64, line: &str) -> RuntimeEvent {
    RuntimeEvent {
        observation: minipi_agent_protocol::AgentObservation::synthetic(),
        session_id: session.clone(),
        generation,
        kind: RuntimeEventKind::Stderr(line.to_owned()),
    }
}

fn coalescing_wake(supervisor: &mut RuntimeSupervisor) -> Receiver<()> {
    let (wake_tx, wake_rx) = mpsc::sync_channel(1);
    supervisor.set_event_ready_wake(Some(Arc::new(move || {
        let _ = wake_tx.try_send(());
    })));
    wake_rx
}

#[test]
fn a_late_event_wakes_after_a_confirmed_empty_poll_without_a_new_request() {
    let (mut supervisor, session, _commands) = supervisor_with_runtime(1, 1);
    let wake_rx = coalescing_wake(&mut supervisor);
    assert!(supervisor.poll().is_empty());

    let producer = supervisor.event_tx.clone();
    let expected = stderr_event(&session, 1, "late");
    let producer_event = expected.clone();
    std::thread::spawn(move || producer.try_send(producer_event).unwrap())
        .join()
        .unwrap();
    wake_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(supervisor.poll(), vec![expected]);
}

#[test]
fn callback_runs_only_after_the_event_is_receivable() {
    let session = SessionId::new("a");
    let queue = Arc::new(EventQueue::new(1));
    let expected = stderr_event(&session, 1, "queued");
    let observed = expected.clone();
    let probe = Arc::clone(&queue);
    let sender = EventSender {
        producer: Default::default(),
        logger: None,
        emission_receipts: None,
        producer_owner_alive: Arc::new(AtomicBool::new(true)),
        queue_response_pins: Default::default(),
        queue: Arc::clone(&queue),
        wake: Arc::new(std::sync::Mutex::new(Some(Arc::new(move || {
            assert_eq!(probe.try_recv(), Ok(observed.clone()));
        })))),
    };
    sender.try_send(expected).unwrap();
}

#[test]
fn every_successful_send_invokes_the_wake_but_a_capacity_one_receiver_coalesces() {
    let (mut supervisor, session, _commands) = supervisor_with_runtime(1, 1);
    let callback_count = Arc::new(AtomicUsize::new(0));
    let (wake_tx, wake_rx) = mpsc::sync_channel(1);
    let count = Arc::clone(&callback_count);
    supervisor.set_event_ready_wake(Some(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
        let _ = wake_tx.try_send(());
    })));
    supervisor
        .event_tx
        .send(stderr_event(&session, 1, "first"))
        .unwrap();
    supervisor
        .event_tx
        .try_send(stderr_event(&session, 1, "second"))
        .unwrap();
    assert_eq!(callback_count.load(Ordering::SeqCst), 2);
    assert_eq!(wake_rx.try_recv(), Ok(()));
    assert_eq!(wake_rx.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(supervisor.poll().len(), 2);
}

#[test]
fn failed_enqueue_does_not_wake_and_retry_wakes_only_after_delivery() {
    let (mut supervisor, session, _commands) = supervisor_with_runtime(1, 1);
    let wake_rx = coalescing_wake(&mut supervisor);
    for index in 0..super::CHANNEL_CAPACITY {
        supervisor
            .event_tx
            .try_send(stderr_event(&session, 1, &index.to_string()))
            .unwrap();
    }
    assert_eq!(wake_rx.try_recv(), Ok(()));
    assert_eq!(wake_rx.try_recv(), Err(TryRecvError::Empty));
    let unsent = match supervisor
        .event_tx
        .try_send(stderr_event(&session, 1, "retry"))
    {
        Err(error) => match *error {
            std::sync::mpsc::TrySendError::Full(event) => event,
            error => panic!("expected full queue, got {error:?}"),
        },
        result => panic!("expected full queue, got {result:?}"),
    };
    assert_eq!(wake_rx.try_recv(), Err(TryRecvError::Empty));
    let reaped = Arc::new(AtomicBool::new(false));
    let sender = supervisor.event_tx.clone();
    let reaped_for_reader = Arc::clone(&reaped);
    let reader = std::thread::spawn(move || send_until_reaped(&sender, &reaped_for_reader, unsent));
    assert_eq!(wake_rx.try_recv(), Err(TryRecvError::Empty));
    // A single freed slot permits the reader's retry; no other poll request
    // or maintenance tick is needed to notify this delivery.
    supervisor.event_rx.try_recv().unwrap();
    assert!(reader.join().unwrap());
    assert_eq!(wake_rx.recv_timeout(Duration::from_secs(1)), Ok(()));
    assert_eq!(wake_rx.try_recv(), Err(TryRecvError::Empty));
    reaped.store(true, Ordering::Release);
}

#[test]
fn disconnected_sender_and_removed_or_replaced_wakes_are_safe() {
    let mut supervisor = RuntimeSupervisor::new("pi");
    let session = SessionId::new("a");
    let first = coalescing_wake(&mut supervisor);
    let producer = supervisor.event_tx.clone();
    supervisor.set_event_ready_wake(None);
    producer
        .try_send(stderr_event(&session, 1, "no wake"))
        .unwrap();
    assert_eq!(first.try_recv(), Err(TryRecvError::Disconnected));
    let second = coalescing_wake(&mut supervisor);
    producer
        .try_send(stderr_event(&session, 1, "new wake"))
        .unwrap();
    assert_eq!(second.try_recv(), Ok(()));
    assert_eq!(supervisor.poll().len(), 0); // No live generation.

    let closed = Arc::new(EventQueue::new(1));
    closed.close();
    let disconnected = EventSender {
        producer: Default::default(),
        logger: None,
        emission_receipts: None,
        producer_owner_alive: Arc::new(AtomicBool::new(true)),
        queue_response_pins: Default::default(),
        queue: closed,
        wake: Arc::clone(&supervisor.event_tx.wake),
    };
    assert!(
        disconnected
            .try_send(stderr_event(&session, 1, "dropped"))
            .is_err()
    );
    assert_eq!(second.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn full_event_queue_counts_all_buffered_stderr_records_after_reap() {
    let supervisor = RuntimeSupervisor::new("pi");
    let sender = supervisor.event_tx.clone();
    let _receiver = &supervisor.event_rx;
    let session_id = SessionId::new("stderr-count");
    for index in 0..super::CHANNEL_CAPACITY {
        sender
            .try_send(stderr_event(&session_id, 1, &index.to_string()))
            .unwrap();
    }
    let reaped = std::sync::atomic::AtomicBool::new(true);
    let delivered = send_until_reaped(
        &sender,
        &reaped,
        RuntimeEvent {
            observation: minipi_agent_protocol::AgentObservation::synthetic(),
            session_id,
            generation: 1,
            kind: RuntimeEventKind::Stderr("first".into()),
        },
    );
    assert!(!delivered);
    assert_eq!(1 + count_stderr_records(b"second\nthird\ntrailing"), 4);
    assert_eq!(count_stderr_records(b"second\nthird\n"), 2);
}

#[test]
fn pending_commands_are_scoped_to_the_owning_session() {
    let mut supervisor = RuntimeSupervisor::new("pi");
    let a = SessionId::new("a");
    let b = SessionId::new("b");
    let (a_handle, a_rx) = channel_runtime(1, 2);
    let (b_handle, _b_rx) = channel_runtime(1, 2);
    supervisor.runtimes.insert(a.clone(), a_handle);
    supervisor.runtimes.insert(b.clone(), b_handle);

    let request_id = supervisor
        .send_command(&a, json!({"type":"prompt","message":"hello"}))
        .unwrap();
    assert_eq!(supervisor.pending_command(&a, &request_id), Some("prompt"));
    assert_eq!(supervisor.pending_command(&b, &request_id), None);
    let sent = a_rx.recv().unwrap();
    assert_eq!(sent["message"], "hello");
}

#[test]
fn request_ids_stay_unique_across_sessions() {
    let mut supervisor = RuntimeSupervisor::new("pi");
    let a = SessionId::new("a");
    let b = SessionId::new("b");
    let (a_handle, a_rx) = channel_runtime(1, 2);
    let (b_handle, b_rx) = channel_runtime(1, 2);
    supervisor.runtimes.insert(a.clone(), a_handle);
    supervisor.runtimes.insert(b.clone(), b_handle);

    let a_id = supervisor
        .send_command(&a, json!({"type":"prompt","message":"a"}))
        .unwrap();
    let b_id = supervisor
        .send_command(&b, json!({"type":"prompt","message":"b"}))
        .unwrap();
    assert_ne!(a_id, b_id);
    assert_eq!(supervisor.pending_command(&a, &a_id), Some("prompt"));
    assert_eq!(supervisor.pending_command(&b, &a_id), None);
    assert_eq!(supervisor.pending_command(&b, &b_id), Some("prompt"));
    assert_eq!(a_rx.recv().unwrap()["id"], json!(a_id));
    assert_eq!(b_rx.recv().unwrap()["id"], json!(b_id));
}

#[test]
fn typed_requests_preserve_ids_delivery_and_pending_semantics() {
    use crate::protocol::{PiCommand, PiRequest};
    let (mut supervisor, session, command_rx) = supervisor_with_runtime(1, 1);
    let id = supervisor
        .send_command(&session, serde_json::to_value(PiCommand::GetState).unwrap())
        .unwrap();
    assert_eq!(id, "gui-1");
    assert_eq!(
        command_rx.recv().unwrap(),
        json!({"type":"get_state","id":"gui-1"})
    );
    assert_eq!(supervisor.pending_command(&session, &id), Some("get_state"));
    let request = PiRequest {
        id: Some("chosen".into()),
        command: PiCommand::Abort,
    };
    assert_eq!(
        supervisor
            .send_command(&session, serde_json::to_value(request).unwrap())
            .unwrap(),
        "chosen"
    );
    let error = supervisor
        .send_command(
            &session,
            serde_json::to_value(PiCommand::ClearQueue).unwrap(),
        )
        .unwrap_err();
    assert!(error.is_backpressure());
    assert_eq!(supervisor.pending.len(), 2);
    assert_eq!(
        command_rx.recv().unwrap(),
        json!({"type":"abort","id":"chosen"})
    );
    assert_eq!(
        supervisor.pending_command(&session, "chosen"),
        Some("abort")
    );
    assert_eq!(
        supervisor
            .send_command(
                &session,
                serde_json::to_value(PiCommand::ClearQueue).unwrap()
            )
            .unwrap(),
        "gui-4"
    );
}

#[test]
fn a_full_command_queue_reports_backpressure_without_registering_pending() {
    let (mut supervisor, session, command_rx) = supervisor_with_runtime(1, 1);

    let first = supervisor
        .send_command(&session, json!({"type":"prompt","message":"first"}))
        .unwrap();
    assert_eq!(supervisor.pending_command(&session, &first), Some("prompt"));
    assert_eq!(supervisor.pending.len(), 1);

    let error = supervisor
        .send_command(&session, json!({"type":"prompt","message":"second"}))
        .unwrap_err();
    assert!(error.is_backpressure());
    assert_eq!(
        error,
        RuntimeCommandError::Backpressure {
            session_id: session.clone(),
            capacity: 1,
        }
    );
    // The dropped command must not leave a phantom request behind.
    assert_eq!(supervisor.pending.len(), 1);

    assert_eq!(command_rx.recv().unwrap()["message"], "first");
    assert!(matches!(command_rx.try_recv(), Err(TryRecvError::Empty)));
}

#[test]
fn a_disconnected_command_queue_reports_disconnected_without_registering_pending() {
    let (mut supervisor, session, command_rx) = supervisor_with_runtime(1, 2);
    drop(command_rx);

    let error = supervisor
        .send_command(&session, json!({"type":"abort"}))
        .unwrap_err();
    assert!(error.is_disconnected());
    assert_eq!(error.session_id(), Some(&session));
    assert!(supervisor.pending.is_empty());

    assert!(matches!(error, RuntimeCommandError::Disconnected { .. }));
}

#[test]
fn commands_for_unknown_sessions_report_not_running() {
    let mut supervisor = RuntimeSupervisor::new("pi");
    let session = SessionId::new("missing");

    let error = supervisor
        .send_command(&session, json!({"type":"abort"}))
        .unwrap_err();
    assert!(error.is_not_running());
    assert!(error.session_id().is_some_and(|id| id == &session));
    assert!(supervisor.pending.is_empty());
}

#[test]
fn a_non_object_command_is_rejected_without_touching_the_queue() {
    let (mut supervisor, session, command_rx) = supervisor_with_runtime(1, 2);

    let error = supervisor
        .send_command(&session, json!("not-an-object"))
        .unwrap_err();
    assert_eq!(error, RuntimeCommandError::InvalidCommand);
    assert!(error.session_id().is_none());
    assert!(supervisor.pending.is_empty());
    assert!(matches!(command_rx.try_recv(), Err(TryRecvError::Empty)));
}

#[test]
fn responses_resolve_pending_requests_for_the_live_generation_only() {
    let (mut supervisor, session, _command_rx) = supervisor_with_runtime(2, 2);
    let request_id = supervisor
        .send_command(&session, json!({"type":"prompt","message":"hello"}))
        .unwrap();

    supervisor
        .event_tx
        .send(RuntimeEvent {
            observation: minipi_agent_protocol::AgentObservation::synthetic(),
            session_id: session.clone(),
            generation: 1,
            kind: response_record(&request_id),
        })
        .unwrap();
    assert!(supervisor.poll().is_empty());
    assert_eq!(
        supervisor.pending_command(&session, &request_id),
        Some("prompt")
    );

    supervisor
        .event_tx
        .send(RuntimeEvent {
            observation: minipi_agent_protocol::AgentObservation::synthetic(),
            session_id: session.clone(),
            generation: 2,
            kind: response_record(&request_id),
        })
        .unwrap();
    assert_eq!(supervisor.poll().len(), 1);
    assert!(supervisor.pending.is_empty());
}

#[test]
fn stale_generation_events_are_dropped() {
    let (mut supervisor, session, _command_rx) = supervisor_with_runtime(2, 1);
    let wake_rx = coalescing_wake(&mut supervisor);
    supervisor
        .event_tx
        .send(RuntimeEvent {
            observation: minipi_agent_protocol::AgentObservation::synthetic(),
            session_id: session,
            generation: 1,
            kind: RuntimeEventKind::Exited { code: Some(1) },
        })
        .unwrap();
    assert_eq!(wake_rx.try_recv(), Ok(()));
    assert!(supervisor.poll().is_empty());
    assert_eq!(supervisor.runtimes.len(), 1);
}

#[test]
fn releasing_a_session_clears_its_pending_requests() {
    let (mut supervisor, session, _command_rx) = supervisor_with_runtime(1, 1);
    supervisor
        .send_command(&session, json!({"type":"prompt","message":"hello"}))
        .unwrap();
    assert_eq!(supervisor.pending.len(), 1);

    supervisor.release(&session);
    assert!(!supervisor.is_running(&session));
    assert!(supervisor.pending.is_empty());
    assert_eq!(
        supervisor.stop(&session, Duration::from_millis(10)),
        RuntimeStopOutcome::TimedOut {
            session_id: session.clone(),
            generation: 1
        }
    );
    assert_eq!(
        supervisor
            .stop(&session, Duration::from_millis(10))
            .result(),
        RuntimeStopResult::TimedOut
    );
}

/// Fake Pi processes, so shutdown behavior is exercised against a real child.
#[cfg(unix)]
mod fake_process {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        time::{Duration, Instant},
    };

    use crate::{domain::SessionId, pi::process::RuntimeSupervisor};

    /// Script name inside the per-test temporary directory.
    const SCRIPT_NAME: &str = "fake-pi.sh";

    /// Marker the graceful fake leaves behind once it exits on its own.
    const MARKER_NAME: &str = "fake-pi-exited";
    const READY_NAME: &str = "fake-pi-ready";

    /// A fake Pi that drains stdin and reports the orderly shutdown.
    ///
    /// The path and the EOF drain use shell built-ins only, so nothing is
    /// spawned between the closed input and the exit marker. An external
    /// `cat` or `dirname` can be scheduled past the graceful window on a
    /// loaded machine, which forces a kill before the marker is written.
    pub fn graceful_script(directory: &Path) -> PathBuf {
        write_script(
            directory,
            "#!/bin/sh\ndir=${0%/*}\nprintf '%s' \"$$\" > \"$dir/fake-pi-pid\"\nprintf ready > \"$dir/fake-pi-ready\"\nwhile IFS= read -r line; do :; done\nprintf done > \"$dir/fake-pi-exited\"\n",
        )
    }

    /// First Pi exits while a descendant keeps the stream pipes open.
    /// Subsequent starts stay alive until the supervisor stops them.
    pub fn inherited_pipes_script(directory: &Path) -> PathBuf {
        write_script(
            directory,
            "#!/bin/sh\ndir=$(dirname \"$0\")\nif [ ! -f \"$dir/first-started\" ]; then\n  printf '%s' \"$$\" > \"$dir/first-pid\"\n  printf ready > \"$dir/first-started\"\n  sleep 2 &\n  printf '%s' \"$!\" > \"$dir/descendant-pid\"\n  exit 0\nfi\nprintf '%s' \"$$\" > \"$dir/replacement-pid\"\nexec sleep 30\n",
        )
    }

    /// Wait until the test fills the event queue, then produce a record.
    pub fn queued_record_script(directory: &Path) -> PathBuf {
        write_script(
            directory,
            "#!/bin/sh\ndir=$(dirname \"$0\")\nprintf ready > \"$dir/ready\"\nwhile [ ! -f \"$dir/continue\" ]; do sleep 0.01; done\nprintf '%s\\n' '{\"type\":\"response\",\"id\":\"queued-record\",\"command\":\"get_state\",\"success\":true}'\n",
        )
    }

    pub fn queued_stdout_script(
        directory: &Path,
        trailing_newline: bool,
        incomplete_tail: bool,
    ) -> PathBuf {
        let ending = if trailing_newline { "\\n" } else { "" };
        let tail = if incomplete_tail {
            "{\"type\":\"response\",\"id\":"
        } else {
            "{\"type\":\"response\",\"id\":\"last\",\"command\":\"get_state\",\"success\":true}"
        };
        write_script(
            directory,
            &format!(
                "#!/bin/sh\ndir=${{0%/*}}\nprintf ready > \"$dir/ready\"\nwhile [ ! -f \"$dir/continue\" ]; do sleep 0.01; done\nprintf '%s\\n' '{{\"type\":\"response\",\"id\":\"first\",\"command\":\"get_state\",\"success\":true}}'\nprintf '%s{ending}' '{tail}'\n"
            ),
        )
    }

    /// Keep the streams idle until the test has observed an empty poll.
    pub fn delayed_record_script(directory: &Path) -> PathBuf {
        write_script(
            directory,
            "#!/bin/sh\ndir=${0%/*}\nprintf ready > \"$dir/ready\"\nwhile [ ! -f \"$dir/continue\" ]; do sleep 0.01; done\nprintf '%s\\n' '{\"type\":\"response\",\"id\":\"late-record\",\"command\":\"get_state\",\"success\":true}'\n",
        )
    }

    /// Every generation leaves a pipe holder that the test kills later.
    pub fn repeated_held_pipes_script(directory: &Path) -> PathBuf {
        write_script(
            directory,
            "#!/bin/sh\ndir=$(dirname \"$0\")\nsleep 120 &\nprintf '%s\\n' \"$!\" >> \"$dir/descendant-pids\"\nexit 0\n",
        )
    }

    /// Produce a partial stderr line across an idle nonblocking read.
    pub fn partial_stderr_script(directory: &Path) -> PathBuf {
        write_script(
            directory,
            "#!/bin/sh\ndir=$(dirname \"$0\")\nprintf 'first-' >&2\nwhile [ ! -f \"$dir/continue\" ]; do sleep 0.01; done\nprintf 'second\\nlast-part' >&2\n",
        )
    }

    /// Wait for the test to fill the event queue, then emit stderr records.
    pub fn queued_stderr_script(directory: &Path) -> PathBuf {
        write_script(
            directory,
            "#!/bin/sh\ndir=$(dirname \"$0\")\nprintf ready > \"$dir/fake-pi-ready\"\nwhile [ ! -f \"$dir/continue\" ]; do sleep 0.01; done\nprintf 'first\\nsecond\\nthird\\ntrailing' >&2\n",
        )
    }

    /// Exit immediately without a pipe-inheriting descendant.
    pub fn immediate_script(directory: &Path) -> PathBuf {
        write_script(directory, "#!/bin/sh\nexit 0\n")
    }

    /// Leave a descendant holding both pipes until the test releases it.
    pub fn held_pipes_script(directory: &Path) -> PathBuf {
        write_script(
            directory,
            "#!/bin/sh\ndir=$(dirname \"$0\")\nif [ ! -f \"$dir/first-started\" ]; then\n  sleep 120 &\n  printf '%s' \"$!\" > \"$dir/descendant-pid\"\n  printf ready > \"$dir/first-started\"\n  exit 0\nfi\nexec sleep 120\n",
        )
    }

    /// A fake Pi that never reads stdin and never exits on its own.
    pub fn stubborn_script(directory: &Path) -> PathBuf {
        write_script(
            directory,
            "#!/bin/sh\nprintf '%s' \"$$\" > \"$(dirname \"$0\")/fake-pi-pid\"\nexec sleep 30\n",
        )
    }

    pub fn pid(directory: &Path) -> u32 {
        let path = directory.join("fake-pi-pid");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(pid) = fs::read_to_string(&path)
                && let Ok(pid) = pid.parse()
            {
                return pid;
            }
            assert!(
                Instant::now() < deadline,
                "fake process did not write its PID"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn alive(pid: u32) -> bool {
        // A reaped child no longer has a PID in the kernel table.
        unsafe { libc::kill(pid as i32, 0) == 0 }
    }

    pub fn marker_path(directory: &Path) -> PathBuf {
        directory.join(MARKER_NAME)
    }

    pub fn ready_path(directory: &Path) -> PathBuf {
        directory.join(READY_NAME)
    }

    /// Explain a missing exit marker with test-only supervisor state:
    /// whether the child is still alive, whether it was reaped, and
    /// whether its I/O threads and command writer have finished.
    pub fn marker_diagnostic(
        supervisor: &RuntimeSupervisor,
        session: &SessionId,
        directory: &Path,
    ) -> String {
        let pid = fs::read_to_string(directory.join("fake-pi-pid"))
            .ok()
            .and_then(|raw| raw.trim().parse::<u32>().ok());
        let process = match pid {
            Some(pid) => format!("pid={pid} alive={}", alive(pid)),
            None => "pid=missing".to_owned(),
        };
        let worker = supervisor
            .runtimes
            .get(session)
            .map(|handle| worker_state(&handle.worker))
            .or_else(|| {
                supervisor
                    .stopping
                    .get(session)
                    .map(|handle| worker_state(&handle.worker))
            })
            .unwrap_or_else(|| "worker=absent".to_owned());
        format!("{process} {worker}")
    }

    fn worker_state(worker: &super::super::RuntimeWorker) -> String {
        let writer_finished = worker
            .writer
            .as_ref()
            .is_none_or(|writer| writer.is_finished());
        format!(
            "reaped={} io_finished={} writer_finished={}",
            worker.reaped.load(std::sync::atomic::Ordering::Acquire),
            worker.io_finished(),
            writer_finished,
        )
    }

    fn write_script(directory: &Path, body: &str) -> PathBuf {
        let path = directory.join(SCRIPT_NAME);
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// Wait for the fake process to report that it exited on its own.
    pub fn wait_for_marker(directory: &Path, timeout: Duration) -> bool {
        wait_for_marker_path(&marker_path(directory), timeout)
    }

    pub fn wait_for_marker_path(path: &Path, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if path.exists() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn wait_for_pid(path: &Path, timeout: Duration) -> Option<u32> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(pid) = std::fs::read_to_string(path)
                .ok()
                .and_then(|text| text.trim().parse::<u32>().ok())
                .filter(|pid| *pid > 0)
            {
                return Some(pid);
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    /// Start a fake runtime, using the temporary directory as workspace and
    /// session root.
    pub fn start(supervisor: &mut RuntimeSupervisor, directory: &Path, session: &SessionId) -> u64 {
        supervisor
            .start(session.clone(), directory, directory, None)
            .unwrap()
    }
}

#[cfg(unix)]
#[test]
fn an_image_prompt_enables_large_records_in_the_real_pipe_reader() {
    use std::os::unix::fs::PermissionsExt as _;
    for resumed in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let script = directory.path().join("image-pi");
        std::fs::write(&script, "#!/bin/sh\nIFS= read -r command\nprintf '%s' '{\"type\":\"message_start\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"image\",\"mimeType\":\"image/png\",\"data\":\"'\ndd if=/dev/zero bs=1048576 count=17 2>/dev/null | LC_ALL=C tr '\\000' a\nprintf '%s\\n' '\"}]}}'\nwhile IFS= read -r command; do :; done\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut supervisor = RuntimeSupervisor::new(script);
        let session = SessionId::new("large-image-reader");
        let session_file = directory.path().join("restored.jsonl");
        std::fs::write(
            &session_file,
            format!(
                "{}\n",
                json!({"type":"session", "version":3,"id":session.0,"cwd":directory.path()})
            ),
        )
        .unwrap();
        let generation = supervisor
            .start(
                session.clone(),
                directory.path(),
                directory.path(),
                resumed.then_some(session_file.as_path()),
            )
            .unwrap();
        let command = if resumed {
            json!({"type":"get_messages"})
        } else {
            json!({"type":"prompt", "message":"", "images":[{"type":"image", "mimeType":"image/png", "data":"YWJj"}]})
        };
        supervisor.send_command(&session, command).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut received = false;
        while Instant::now() < deadline && !received {
            for event in supervisor.poll() {
                assert_eq!(event.generation, generation);
                if let RuntimeEventKind::Record(DecodedRecord::Event(event)) = event.kind
                    && let crate::pi::protocol::PiEvent::MessageStart { message } = event.as_ref()
                {
                    assert_eq!(
                        message.raw["content"][0]["data"].as_str().unwrap().len(),
                        17 * 1024 * 1024
                    );
                    received = true;
                }
            }
            if !received {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let outcome = supervisor.stop(&session, Duration::from_secs(5));
        assert!(received, "large image response was not received");
        assert!(matches!(
            outcome,
            RuntimeStopOutcome::Stopped { code: Some(0), .. }
        ));
    }
    assert!(!super::command_has_images(
        &json!({"type":"prompt", "message":"plain"})
    ));
    assert!(!super::command_has_images(
        &json!({"type":"prompt", "images":[]})
    ));
    assert!(!super::command_has_images(
        &json!({"type":"get_state", "images":[{}]})
    ));
}

#[cfg(unix)]
#[test]
fn selected_startup_passes_separate_arguments_before_the_first_prompt() {
    use std::os::unix::fs::PermissionsExt as _;
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("selected-pi");
    std::fs::write(&script, "#!/bin/sh\nprintf '%s\\n' \"$@\" > argv\nIFS= read -r first\nprintf '%s\\n' \"$first\" > first-prompt\ncat > /dev/null\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut supervisor = RuntimeSupervisor::new(script);
    let id = SessionId::new("selected");
    let selection = crate::pi::history::saved::RecordedSelection {
        model: Some(crate::pi::protocol::ModelIdentity {
            provider: "fixture provider".into(),
            id: "model with spaces/$literal".into(),
        }),
        thinking: Some(crate::pi::protocol::ThinkingLevel::Max),
        ..Default::default()
    };
    supervisor
        .start_selected(
            id.clone(),
            directory.path(),
            directory.path(),
            None,
            &selection,
        )
        .unwrap();
    supervisor
        .send_command(&id, json!({"type":"prompt","message":"first"}))
        .unwrap();
    let first = directory.path().join("first-prompt");
    assert!(fake_process::wait_for_marker_path(
        &first,
        Duration::from_secs(5)
    ));
    assert!(matches!(
        supervisor.stop(&id, Duration::from_secs(5)),
        RuntimeStopOutcome::Stopped { code: Some(0), .. }
    ));
    let argv = std::fs::read_to_string(directory.path().join("argv")).unwrap();
    let args = argv.lines().collect::<Vec<_>>();
    assert_eq!(
        &args[args.len() - 6..],
        [
            "--provider",
            "fixture provider",
            "--model",
            "model with spaces/$literal",
            "--thinking",
            "max"
        ]
    );
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(first).unwrap()).unwrap()["message"],
        "first"
    );
}

#[cfg(unix)]
#[test]
fn session_file_identity_is_checked_before_spawning_pi() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::graceful_script(directory.path());
    let file = directory.path().join("history.jsonl");
    let requested = SessionId::new("requested");
    let mut supervisor = RuntimeSupervisor::new(&script);

    std::fs::write(
        &file,
        format!(
            "{{\"type\":\"session\",\"id\":\"other\",\"cwd\":{}}}\n",
            json!(directory.path().to_str().unwrap())
        ),
    )
    .unwrap();
    let error = supervisor
        .start(
            requested.clone(),
            directory.path(),
            directory.path(),
            Some(&file),
        )
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("other does not match requested session requested")
    );
    assert!(!fake_process::ready_path(directory.path()).exists());
    assert!(supervisor.generations.is_empty());

    std::fs::write(&file, "{\"type\":\"message\"}\n").unwrap();
    let error = supervisor
        .start(
            requested.clone(),
            directory.path(),
            directory.path(),
            Some(&file),
        )
        .unwrap_err();
    assert!(error.to_string().contains("no valid session identity"));
    assert!(!fake_process::ready_path(directory.path()).exists());

    std::fs::remove_file(&file).unwrap();
    let error = supervisor
        .start(
            requested.clone(),
            directory.path(),
            directory.path(),
            Some(&file),
        )
        .unwrap_err();
    assert!(error.to_string().contains("failed to read Pi session"));
    assert!(!fake_process::ready_path(directory.path()).exists());

    std::fs::write(
        &file,
        format!(
            "{{\"type\":\"session\",\"id\":\"requested\",\"cwd\":{}}}\n",
            json!(directory.path().to_str().unwrap())
        ),
    )
    .unwrap();
    assert_eq!(
        supervisor
            .start(
                requested.clone(),
                directory.path(),
                directory.path(),
                Some(&file)
            )
            .unwrap(),
        1
    );
    assert!(fake_process::wait_for_marker_path(
        &fake_process::ready_path(directory.path()),
        Duration::from_secs(5)
    ));
    let _ = supervisor.stop(&requested, Duration::from_secs(2));
}

#[cfg(unix)]
#[test]
fn a_pi_reader_wakes_after_empty_poll_when_its_record_arrives_later() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::delayed_record_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script);
    let session = SessionId::new("late-reader");
    let generation = fake_process::start(&mut supervisor, directory.path(), &session);
    assert!(fake_process::wait_for_marker_path(
        &directory.path().join("ready"),
        Duration::from_secs(5)
    ));
    let wake_rx = coalescing_wake(&mut supervisor);
    assert!(supervisor.poll().is_empty());
    std::fs::write(directory.path().join("continue"), "go").unwrap();
    wake_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(supervisor.poll().iter().any(|event| {
        event.session_id == session
            && event.generation == generation
            && matches!(
                &event.kind,
                RuntimeEventKind::Record(DecodedRecord::Response(response))
                    if response.id.as_deref() == Some("late-record")
            )
    }));
    let _ = supervisor.stop(&session, Duration::from_secs(2));
}

#[cfg(unix)]
#[test]
fn release_closes_input_so_the_process_exits_without_blocking() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::graceful_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script.as_path());
    let session = SessionId::new("a");
    fake_process::start(&mut supervisor, directory.path(), &session);
    assert!(fake_process::wait_for_marker_path(
        &fake_process::ready_path(directory.path()),
        Duration::from_secs(5)
    ));
    assert!(supervisor.is_running(&session));

    let started = Instant::now();
    supervisor.release(&session);
    assert!(started.elapsed() < Duration::from_millis(250));
    assert!(!supervisor.is_running(&session));

    assert!(
        fake_process::wait_for_marker(directory.path(), Duration::from_millis(2_000)),
        "a released runtime must exit once its command input closes: {}",
        fake_process::marker_diagnostic(&supervisor, &session, directory.path())
    );
}

#[cfg(unix)]
#[test]
fn stop_closes_input_and_reports_a_graceful_exit() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::graceful_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script.as_path());
    let session = SessionId::new("a");
    let generation = fake_process::start(&mut supervisor, directory.path(), &session);
    assert!(fake_process::wait_for_marker_path(
        &fake_process::ready_path(directory.path()),
        Duration::from_secs(5)
    ));

    match supervisor.stop(&session, Duration::from_secs(5)) {
        RuntimeStopOutcome::Stopped {
            generation: actual,
            code,
            ..
        } => {
            assert_eq!(actual, generation);
            assert_eq!(code, Some(0));
        }
        other => panic!("expected a graceful stop, got {other:?}"),
    }
    assert!(
        fake_process::marker_path(directory.path()).exists(),
        "closing stdin must let Pi dispose its runtime and exit"
    );
    assert!(!supervisor.is_running(&session));
    assert_eq!(
        supervisor.stop(&session, Duration::from_millis(50)),
        RuntimeStopOutcome::NotRunning {
            session_id: session
        }
    );
}

#[cfg(unix)]
#[test]
fn stop_forces_a_kill_when_the_process_ignores_closed_input() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::stubborn_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script.as_path());
    let session = SessionId::new("a");
    fake_process::start(&mut supervisor, directory.path(), &session);

    let started = Instant::now();
    match supervisor.stop(&session, Duration::from_millis(150)) {
        RuntimeStopOutcome::Forced { code, .. } => {
            assert!(code.is_none(), "a killed process reports no exit code");
        }
        other => panic!("expected a forced stop, got {other:?}"),
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(150),
        "the graceful window must elapse before the kill: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(150) + FORCED_STOP_TIMEOUT,
        "the forced stop must stay bounded: {elapsed:?}"
    );
    assert!(!supervisor.is_running(&session));
    assert!(!fake_process::marker_path(directory.path()).exists());
}

#[cfg(unix)]
#[test]
fn stop_completes_with_an_undrained_full_event_queue() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::graceful_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script.as_path());
    let session = SessionId::new("a");
    fake_process::start(&mut supervisor, directory.path(), &session);
    assert!(fake_process::wait_for_marker_path(
        &fake_process::ready_path(directory.path()),
        Duration::from_secs(5)
    ));
    let pid = fake_process::pid(directory.path());
    assert!(fake_process::alive(pid));
    // Fill command input as well as the UI event stream. The child must
    // consume all accepted input before observing EOF and writing done.
    for index in 0..super::CHANNEL_CAPACITY {
        let _ = supervisor.send_command(
            &session,
            json!({"type":"prompt", "message":format!("load-{index}")}),
        );
    }
    for index in 0..super::CHANNEL_CAPACITY {
        supervisor
            .event_tx
            .try_send(RuntimeEvent {
                observation: minipi_agent_protocol::AgentObservation::synthetic(),
                session_id: session.clone(),
                generation: 1,
                kind: RuntimeEventKind::Stderr(format!("preexisting-{index}")),
            })
            .unwrap();
    }
    assert!(matches!(
        supervisor.stop(&session, Duration::from_secs(5)),
        RuntimeStopOutcome::Stopped { code: Some(0), .. }
    ));
    assert!(fake_process::marker_path(directory.path()).exists());
    assert!(
        !fake_process::alive(pid),
        "full-load stop must reap the child"
    );
    for index in 0..super::CHANNEL_CAPACITY {
        let event = supervisor.event_rx.try_recv().unwrap();
        assert_eq!(
            event.kind,
            RuntimeEventKind::Stderr(format!("preexisting-{index}"))
        );
    }
    assert!(
        supervisor
            .start(session.clone(), directory.path(), directory.path(), None)
            .is_ok()
    );
    supervisor.release(&session);
}

#[cfg(unix)]
#[test]
fn restarting_after_release_bumps_the_generation() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::graceful_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script.as_path());
    let session = SessionId::new("a");

    let first = fake_process::start(&mut supervisor, directory.path(), &session);
    assert_eq!(
        fake_process::start(&mut supervisor, directory.path(), &session),
        first,
        "a live runtime must not be replaced"
    );
    assert!(fake_process::wait_for_marker_path(
        &fake_process::ready_path(directory.path()),
        Duration::from_secs(5)
    ));
    let old_pid = fake_process::pid(directory.path());

    supervisor.release(&session);
    assert!(!supervisor.is_running(&session));
    assert_eq!(
        supervisor
            .send_command(&session, json!({"type":"prompt"}))
            .unwrap_err(),
        RuntimeCommandError::Stopping {
            session_id: session.clone()
        }
    );
    let error = supervisor
        .start(session.clone(), directory.path(), directory.path(), None)
        .unwrap_err();
    assert_eq!(
        error.downcast_ref::<super::RuntimeStartError>(),
        Some(&super::RuntimeStartError::Stopping {
            session_id: session.clone(),
            generation: first,
        })
    );
    assert!(fake_process::alive(old_pid));
    assert!(
        fake_process::wait_for_marker(directory.path(), Duration::from_secs(5)),
        "the released runtime must leave its exit marker: {}",
        fake_process::marker_diagnostic(&supervisor, &session, directory.path())
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while !matches!(
        supervisor.status(&session),
        super::RuntimeStatus::NotRunning
    ) {
        supervisor.poll();
        assert!(
            Instant::now() < deadline,
            "old process was not confirmed reaped"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !fake_process::alive(old_pid),
        "old PID must be gone before restart"
    );
    let second = fake_process::start(&mut supervisor, directory.path(), &session);
    assert_eq!(second, first + 1);
    assert!(supervisor.is_running(&session));
}

#[cfg(unix)]
#[test]
fn full_queue_counts_buffered_stderr_records_and_orders_exit() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::queued_stderr_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script);
    let session = SessionId::new("queued-stderr");
    let generation = fake_process::start(&mut supervisor, directory.path(), &session);
    assert!(fake_process::wait_for_marker_path(
        &fake_process::ready_path(directory.path()),
        Duration::from_secs(5)
    ));
    for index in 0..super::CHANNEL_CAPACITY {
        supervisor
            .event_tx
            .try_send(RuntimeEvent {
                observation: minipi_agent_protocol::AgentObservation::synthetic(),
                session_id: SessionId::new(format!("filler-{index}")),
                generation: 1,
                kind: RuntimeEventKind::Stderr("occupied".into()),
            })
            .unwrap();
    }
    std::fs::write(directory.path().join("continue"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !supervisor.runtimes.get(&session).is_some_and(|runtime| {
        runtime.worker.finished_without_consuming() && runtime.worker.io_finished()
    }) {
        assert!(
            Instant::now() < deadline,
            "Pi and its readers were not reaped"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut session_events = Vec::new();
    while !session_events
        .iter()
        .any(|event: &RuntimeEvent| matches!(event.kind, RuntimeEventKind::Exited { .. }))
    {
        session_events.extend(
            supervisor
                .poll()
                .into_iter()
                .filter(|event| event.session_id == session && event.generation == generation),
        );
        assert!(Instant::now() < deadline, "exit was not delivered");
        if !session_events
            .iter()
            .any(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
        {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let exit_index = session_events
        .iter()
        .position(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
        .unwrap();
    let truncation_index = session_events.iter().position(|event| matches!(
        &event.kind,
        RuntimeEventKind::Stderr(message)
            if message.contains("at least ")
                && message.contains("already-read records or diagnostics could not be delivered")
    ));
    assert!(truncation_index.is_some_and(|index| index < exit_index));
    assert!(matches!(
        &session_events[truncation_index.unwrap()].kind,
        RuntimeEventKind::Stderr(message)
            if message
                .split("at least ")
                .nth(1)
                .and_then(|count| count.split_whitespace().next())
                .and_then(|count| count.parse::<usize>().ok())
                .is_some_and(|count| count > 0)
    ));
    assert!(matches!(
        session_events[exit_index].kind,
        RuntimeEventKind::Exited { code: Some(0) }
    ));
}

#[cfg(unix)]
fn stdout_exit_events(
    trailing_newline: bool,
    incomplete_tail: bool,
    fill_queue: bool,
) -> Vec<RuntimeEventKind> {
    let directory = tempfile::tempdir().unwrap();
    let script =
        fake_process::queued_stdout_script(directory.path(), trailing_newline, incomplete_tail);
    let logs = tempfile::tempdir().unwrap();
    let guard = minipi_logging::start(
        minipi_logging::LoggingOptions::new()
            .with_directory(logs.path())
            .unwrap()
            .with_stderr(false),
    )
    .unwrap();
    let logger = guard.logger();
    let log_directory = logger.directory().unwrap().to_path_buf();
    let mut supervisor = RuntimeSupervisor::new(script);
    supervisor.set_logger(Some(logger.clone()));
    let session = SessionId::new("stdout-tail");
    let generation = fake_process::start(&mut supervisor, directory.path(), &session);
    assert!(fake_process::wait_for_marker_path(
        &directory.path().join("ready"),
        Duration::from_secs(5)
    ));
    if fill_queue {
        for index in 0..super::CHANNEL_CAPACITY {
            supervisor
                .event_tx
                .try_send(stderr_event(
                    &SessionId::new(format!("filler-{index}")),
                    1,
                    "occupied",
                ))
                .unwrap();
        }
    }
    std::fs::write(directory.path().join("continue"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    if fill_queue {
        // Do not make space until the process and its blocked reader have
        // finished; otherwise the test would not exercise the lost tail.
        while !supervisor.runtimes.get(&session).is_some_and(|runtime| {
            runtime.worker.finished_without_consuming() && runtime.worker.io_finished()
        }) {
            assert!(Instant::now() < deadline, "stdout reader did not finish");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let mut events = Vec::new();
    while !events
        .iter()
        .any(|event: &RuntimeEventKind| matches!(event, RuntimeEventKind::Exited { .. }))
    {
        events.extend(
            supervisor
                .poll()
                .into_iter()
                .filter(|event| event.session_id == session && event.generation == generation)
                .map(|event| event.kind),
        );
        assert!(Instant::now() < deadline, "stdout exit was not delivered");
        if !events
            .iter()
            .any(|event| matches!(event, RuntimeEventKind::Exited { .. }))
        {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert!(guard.shutdown(Duration::from_millis(500)).is_completed());
    let mut truncation = Vec::new();
    let mut invalid_tail = Vec::new();
    for entry in std::fs::read_dir(log_directory).unwrap().flatten() {
        if entry.path().extension().is_some_and(|e| e == "jsonl") {
            for line in std::fs::read_to_string(entry.path()).unwrap().lines() {
                let record: Value = serde_json::from_str(line).unwrap();
                if record["event"] == "runtime.protocol.invalid" {
                    invalid_tail.push(record.clone());
                }
                if record["event"] == "runtime.output.truncated" {
                    truncation.push(record);
                }
            }
        }
    }
    // Full-queue reap can drop bytes before decoding; only decoded invalid EOF
    // owns protocol evidence. No-queue-loss route proves the exact tail size.
    if !fill_queue {
        assert_eq!(invalid_tail.len(), usize::from(incomplete_tail));
    }
    if !invalid_tail.is_empty() {
        assert_eq!(invalid_tail[0]["fields"]["kind"], "unterminated");
        assert_eq!(invalid_tail[0]["fields"]["count"], 1);
        assert_eq!(
            invalid_tail[0]["fields"]["size_bytes"],
            b"{\"type\":\"response\",\"id\":".len()
        );
    }
    let expected_dropped = if fill_queue {
        2
    } else {
        usize::from(incomplete_tail)
    };
    assert_eq!(truncation.len(), usize::from(expected_dropped > 0));
    if expected_dropped > 0 {
        assert_eq!(truncation[0]["fields"]["phase"], "reap");
        assert_eq!(truncation[0]["fields"]["dropped_count"], expected_dropped);
        assert_eq!(
            truncation[0]["context"],
            serde_json::to_value(
                supervisor
                    .event_tx
                    .producer
                    .context(&logger, &session.0, generation)
            )
            .unwrap()
        );
    }
    events
}

#[cfg(unix)]
fn assert_stdout_truncation(events: &[RuntimeEventKind], expected_count: usize) {
    assert_eq!(events.len(), 2, "only truncation and exit are deliverable");
    assert!(matches!(
        &events[0],
        RuntimeEventKind::Stderr(message)
            if message.contains(&format!("at least {expected_count} "))
                && message.contains("buffered stdout tails")
    ));
    assert!(matches!(
        events[1],
        RuntimeEventKind::Exited { code: Some(0) }
    ));
}

#[cfg(unix)]
#[test]
fn full_queue_counts_complete_record_and_incomplete_stdout_tail() {
    // The final unterminated JSON object must be counted, not emitted.
    let events = stdout_exit_events(false, true, true);
    assert_stdout_truncation(&events, 2);
}

#[cfg(unix)]
#[test]
fn full_queue_counts_every_complete_stdout_frame() {
    let events = stdout_exit_events(true, false, true);
    assert_stdout_truncation(&events, 2);
}

#[cfg(unix)]
#[test]
fn graceful_exit_delivers_each_complete_stdout_frame_once_without_truncation() {
    let events = stdout_exit_events(true, false, false);
    let ids: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            RuntimeEventKind::Record(DecodedRecord::Response(response)) => response.id.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(ids, ["first", "last"]);
    assert_eq!(events.len(), 3, "no unexpected diagnostic or duplicate");
    assert!(matches!(
        events[2],
        RuntimeEventKind::Exited { code: Some(0) }
    ));
}

#[cfg(unix)]
#[test]
fn graceful_exit_without_final_lf_delivers_valid_tail_once() {
    let events = stdout_exit_events(false, false, false);
    let ids: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            RuntimeEventKind::Record(DecodedRecord::Response(response)) => response.id.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(ids, ["first", "last"]);
    assert_eq!(events.len(), 3);
    assert!(matches!(
        events[2],
        RuntimeEventKind::Exited { code: Some(0) }
    ));
}

#[cfg(unix)]
#[test]
fn incomplete_tail_never_becomes_a_malformed_runtime_event() {
    let events = stdout_exit_events(false, true, false);
    assert_eq!(events.len(), 3);
    assert!(matches!(
        &events[0],
        RuntimeEventKind::Record(DecodedRecord::Response(response))
            if response.id.as_deref() == Some("first")
    ));
    assert!(matches!(
        &events[1],
        RuntimeEventKind::Stderr(message) if message.contains("at least 1 ")
    ));
    assert!(matches!(
        events[2],
        RuntimeEventKind::Exited { code: Some(0) }
    ));
}

#[cfg(unix)]
#[test]
fn inherited_streams_cannot_reserve_a_reaped_session() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::inherited_pipes_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script.as_path());
    let session = SessionId::new("inherited-pipes");
    let first = fake_process::start(&mut supervisor, directory.path(), &session);
    let descendant_path = directory.path().join("descendant-pid");
    assert!(fake_process::wait_for_marker_path(
        &descendant_path,
        Duration::from_secs(5)
    ));
    let old_pid: u32 = std::fs::read_to_string(directory.path().join("first-pid"))
        .unwrap()
        .parse()
        .unwrap();
    let descendant: u32 = std::fs::read_to_string(descendant_path)
        .unwrap()
        .parse()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut delivered = Vec::new();
    while !supervisor
        .runtimes
        .get(&session)
        .is_some_and(|runtime| runtime.worker.finished_without_consuming())
    {
        delivered.extend(supervisor.poll());
        assert!(Instant::now() < deadline, "Pi was not reaped");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!fake_process::alive(old_pid));
    assert!(fake_process::alive(descendant), "pipes must still be open");
    let drain_deadline = Instant::now() + Duration::from_secs(5);
    while !delivered
        .iter()
        .any(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
    {
        delivered.extend(supervisor.poll());
        assert!(
            Instant::now() < drain_deadline,
            "exit not delivered after pipe drain"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(delivered.iter().any(|event| {
        event.generation == first
            && matches!(event.kind, RuntimeEventKind::Exited { code: Some(0) })
    }));
    assert_eq!(
        supervisor.status(&session),
        super::RuntimeStatus::NotRunning
    );
    assert!(!supervisor.stopping.contains_key(&session));

    let second = fake_process::start(&mut supervisor, directory.path(), &session);
    assert_eq!(second, first + 1);
    assert!(supervisor.is_running(&session));
    let request_id = supervisor
        .send_command(
            &session,
            json!({"type":"prompt","message":"new generation"}),
        )
        .unwrap();
    assert_eq!(
        supervisor.pending_command(&session, &request_id),
        Some("prompt")
    );

    let events = supervisor.poll();
    assert!(events.iter().all(|event| event.generation == second));
    assert!(supervisor.is_running(&session));
    assert_eq!(
        supervisor.pending_command(&session, &request_id),
        Some("prompt")
    );
    // A delayed stream event from the old generation cannot retire the replacement.
    supervisor
        .event_tx
        .try_send(RuntimeEvent {
            observation: minipi_agent_protocol::AgentObservation::synthetic(),
            session_id: session.clone(),
            generation: first,
            kind: RuntimeEventKind::Stderr("late old output".into()),
        })
        .unwrap();
    assert!(supervisor.poll().is_empty());
    assert!(supervisor.is_running(&session));
    supervisor.release(&session);
}

#[cfg(unix)]
#[test]
fn inherited_pipes_beyond_the_old_drain_window_do_not_accumulate_threads() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::held_pipes_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script);
    let session = SessionId::new("held-pipes");
    let first = fake_process::start(&mut supervisor, directory.path(), &session);
    let descendant_path = directory.path().join("descendant-pid");
    let descendant = fake_process::wait_for_pid(&descendant_path, Duration::from_secs(5))
        .expect("complete valid descendant PID") as i32;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut delivered = Vec::new();
    while !delivered
        .iter()
        .any(|event: &RuntimeEvent| matches!(event.kind, RuntimeEventKind::Exited { .. }))
    {
        delivered.extend(supervisor.poll());
        assert!(
            Instant::now() < deadline,
            "inherited pipes prevented cleanup"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(fake_process::alive(descendant as u32));
    assert!(supervisor.stopping.is_empty());
    assert!(supervisor.runtimes.is_empty());
    assert!(supervisor.completions.is_empty());
    let second = fake_process::start(&mut supervisor, directory.path(), &session);
    assert_eq!(second, first + 1);
    let _ = supervisor.stop(&session, Duration::from_millis(30));
    unsafe { libc::kill(descendant, libc::SIGKILL) };
}

#[cfg(unix)]
#[test]
fn repeated_inherited_pipes_leave_no_cleanup_threads_or_reservations() {
    struct Descendants(std::path::PathBuf);
    impl Drop for Descendants {
        fn drop(&mut self) {
            if let Ok(pids) = std::fs::read_to_string(&self.0) {
                for pid in pids.lines().filter_map(|line| line.parse::<i32>().ok()) {
                    unsafe { libc::kill(pid, libc::SIGKILL) };
                }
            }
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let _descendants = Descendants(directory.path().join("descendant-pids"));
    let script = fake_process::repeated_held_pipes_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script);
    let session = SessionId::new("repeated-held-pipes");
    let deadline = Instant::now() + Duration::from_secs(10);
    for expected in 1..=16 {
        let generation = loop {
            match supervisor.start(session.clone(), directory.path(), directory.path(), None) {
                Ok(generation) => break generation,
                Err(error)
                    if error.downcast_ref::<super::RuntimeStartError>()
                        == Some(&super::RuntimeStartError::Stopping {
                            session_id: session.clone(),
                            generation: expected - 1,
                        }) =>
                {
                    std::thread::sleep(Duration::from_millis(2))
                }
                Err(error) => panic!("unexpected restart error: {error}"),
            }
            assert!(Instant::now() < deadline);
        };
        assert_eq!(generation, expected);
        while supervisor.completions.get(&session).is_none_or(|events| {
            events
                .last()
                .is_none_or(|event| event.generation != generation)
        }) {
            supervisor.retire_exited(&session);
            supervisor.reap_stopping();
            assert!(Instant::now() < deadline, "pipe holder stalled cleanup");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(supervisor.runtimes.is_empty());
        assert!(supervisor.stopping.is_empty());
        assert_eq!(supervisor.completions.len(), 1);
    }
    let pids = std::fs::read_to_string(directory.path().join("descendant-pids")).unwrap();
    assert_eq!(pids.lines().count(), 16);
    assert!(
        pids.lines()
            .all(|line| fake_process::alive(line.parse().unwrap()))
    );
    assert_eq!(
        supervisor
            .poll()
            .iter()
            .filter(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
            .count(),
        1
    );
}

#[cfg(unix)]
#[test]
fn stderr_partial_lines_survive_would_block_and_flush_on_reap() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::partial_stderr_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script);
    let session = SessionId::new("partial-stderr");
    let generation = fake_process::start(&mut supervisor, directory.path(), &session);
    std::thread::sleep(Duration::from_millis(80));
    std::fs::write(directory.path().join("continue"), "go").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut events = Vec::new();
    while !events
        .iter()
        .any(|event: &RuntimeEvent| matches!(event.kind, RuntimeEventKind::Exited { .. }))
    {
        events.extend(supervisor.poll());
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let stderr: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.kind {
            RuntimeEventKind::Stderr(line) => Some((event.generation, line.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        stderr,
        vec![(generation, "first-second"), (generation, "last-part")]
    );
}

#[test]
fn capacity_rejects_new_sessions_without_losing_owed_exits() {
    let mut supervisor = RuntimeSupervisor::new("pi");
    for index in 0..super::MAX_RUNTIME_SLOTS {
        let session = SessionId::new(format!("session-{index}"));
        supervisor.completions.insert(
            session.clone(),
            vec![RuntimeEvent {
                observation: minipi_agent_protocol::AgentObservation::synthetic(),
                session_id: session,
                generation: 1,
                kind: RuntimeEventKind::Exited { code: Some(0) },
            }],
        );
    }
    let new_session = SessionId::new("unrelated");
    let error = supervisor
        .start(
            new_session,
            std::path::Path::new("."),
            std::path::Path::new("."),
            None,
        )
        .unwrap_err();
    assert_eq!(
        error.downcast_ref::<super::RuntimeStartError>(),
        Some(&super::RuntimeStartError::Capacity {
            capacity: super::MAX_RUNTIME_SLOTS
        })
    );
    assert_eq!(supervisor.completions.len(), super::MAX_RUNTIME_SLOTS);
    assert_eq!(supervisor.poll().len(), super::MAX_RUNTIME_SLOTS);
}

#[cfg(unix)]
#[test]
fn restart_without_poll_coalesces_only_superseded_exits() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::immediate_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script);
    let session = SessionId::new("restarted");
    let other = SessionId::new("other");
    let other_gen = fake_process::start(&mut supervisor, directory.path(), &other);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        supervisor.retire_exited(&other);
        supervisor.reap_stopping();
        if supervisor.completions.contains_key(&other) {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    for expected in 1..=300 {
        let generation = loop {
            match supervisor.start(session.clone(), directory.path(), directory.path(), None) {
                Ok(generation) => break generation,
                Err(error)
                    if error.downcast_ref::<super::RuntimeStartError>()
                        == Some(&super::RuntimeStartError::Stopping {
                            session_id: session.clone(),
                            generation: expected - 1,
                        }) =>
                {
                    std::thread::sleep(Duration::from_millis(2))
                }
                Err(error) => panic!("unexpected start failure: {error}"),
            }
            assert!(Instant::now() < deadline, "cleanup did not finish");
        };
        assert_eq!(generation, expected);
        loop {
            supervisor.retire_exited(&session);
            supervisor.reap_stopping();
            if supervisor.completions.contains_key(&session) {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(supervisor.completions.len(), 2);
        assert_eq!(
            supervisor.completions[&session].last().unwrap().generation,
            expected
        );
    }
    let events = supervisor.poll();
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
            .count(),
        2
    );
    assert!(
        events
            .iter()
            .any(|event| event.session_id == session && event.generation == 300)
    );
    assert!(
        events
            .iter()
            .any(|event| event.session_id == other && event.generation == other_gen)
    );
}

#[cfg(unix)]
#[test]
fn reaped_reader_waiting_on_full_queue_preserves_record_and_exit() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::queued_record_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script);
    let session = SessionId::new("blocked-reader");
    let generation = fake_process::start(&mut supervisor, directory.path(), &session);
    let (reader_release_tx, reader_release_rx) = std::sync::mpsc::channel::<()>();
    let readers = &mut supervisor
        .runtimes
        .get_mut(&session)
        .unwrap()
        .worker
        .readers;
    let reader = readers.remove(0);
    // Hold one completion slot through the restart assertions even if the
    // real reader finishes after reap by reporting a discarded tail.
    readers.insert(
        0,
        std::thread::spawn(move || {
            let outcome = reader.join();
            // Dropping the sender on test panic also releases this wait.
            let _ = reader_release_rx.recv();
            match outcome {
                Ok(outcome) => outcome,
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }),
    );
    assert!(fake_process::wait_for_marker_path(
        &directory.path().join("ready"),
        Duration::from_secs(5)
    ));
    for index in 0..super::CHANNEL_CAPACITY {
        supervisor
            .event_tx
            .try_send(RuntimeEvent {
                observation: minipi_agent_protocol::AgentObservation::synthetic(),
                session_id: session.clone(),
                generation,
                kind: RuntimeEventKind::Stderr(format!("queued-{index}")),
            })
            .unwrap();
    }
    std::fs::write(directory.path().join("continue"), "go").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !supervisor.runtimes[&session]
        .worker
        .finished_without_consuming()
    {
        assert!(Instant::now() < deadline, "child was not reaped");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(matches!(
        supervisor.status(&session),
        super::RuntimeStatus::Stopping { .. }
    ));
    assert!(
        supervisor
            .start(session.clone(), directory.path(), directory.path(), None)
            .is_err()
    );
    for _ in 0..300 {
        let error = supervisor
            .start(session.clone(), directory.path(), directory.path(), None)
            .unwrap_err();
        assert_eq!(
            error.downcast_ref::<super::RuntimeStartError>(),
            Some(&super::RuntimeStartError::Stopping {
                session_id: session.clone(),
                generation,
            })
        );
    }
    assert_eq!(supervisor.runtimes.len(), 1);
    assert!(supervisor.stopping.is_empty());
    assert_eq!(supervisor.runtimes[&session].worker.readers.len(), 2);
    reader_release_tx.send(()).unwrap();
    let mut delivered = supervisor.poll();
    while !delivered
        .iter()
        .any(|event| matches!(event.kind, RuntimeEventKind::Exited { .. }))
    {
        delivered.extend(supervisor.poll());
        assert!(Instant::now() < deadline, "reader did not drain after poll");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(delivered.len() > super::CHANNEL_CAPACITY);
    let truncation = delivered.iter().find_map(|event| match &event.kind {
        RuntimeEventKind::Stderr(message) if message.contains("truncated after process exit") => {
            message
                .split_whitespace()
                .find_map(|word| word.parse::<usize>().ok())
        }
        _ => None,
    });
    // The producer may have completed delivery just before reap, or its
    // record may be in the explicitly reported discarded tail.
    assert!(
        truncation.is_none_or(|count| count > 0),
        "truncation diagnostics must report a positive record count"
    );
    assert!(
        delivered.iter().any(|event| matches!(
            &event.kind,
            RuntimeEventKind::Record(DecodedRecord::Response(response))
                if response.id.as_deref() == Some("queued-record")
        )) || truncation.is_some()
    );
    assert!(matches!(
        delivered.last().unwrap().kind,
        RuntimeEventKind::Exited { code: Some(0) }
    ));
    assert!(supervisor.stopping.is_empty());
    let replacement = fake_process::start(&mut supervisor, directory.path(), &session);
    assert_eq!(replacement, generation + 1);
    supervisor.release(&session);
}

#[cfg(unix)]
#[test]
fn full_queue_after_reap_reserves_reader_until_records_are_delivered() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::immediate_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script);
    let session = SessionId::new("full-exit");
    let first = fake_process::start(&mut supervisor, directory.path(), &session);
    for index in 0..super::CHANNEL_CAPACITY {
        supervisor
            .event_tx
            .try_send(RuntimeEvent {
                observation: minipi_agent_protocol::AgentObservation::synthetic(),
                session_id: session.clone(),
                generation: first,
                kind: RuntimeEventKind::Stderr(format!("queued-{index}")),
            })
            .unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while !supervisor.runtimes[&session]
        .worker
        .finished_without_consuming()
    {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    // The reader may finish between two try_recv calls in the first poll.
    // Wait for the exit, then verify the entire ordered sequence; neither
    // an early 257th item nor a delayed one may be lost.
    let mut events = Vec::new();
    while !events
        .iter()
        .any(|event: &RuntimeEvent| matches!(event.kind, RuntimeEventKind::Exited { .. }))
    {
        events.extend(supervisor.poll());
        assert!(Instant::now() < deadline, "exit not delivered");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(events.len(), super::CHANNEL_CAPACITY + 1);
    for (index, event) in events.iter().take(super::CHANNEL_CAPACITY).enumerate() {
        assert_eq!(
            event.kind,
            RuntimeEventKind::Stderr(format!("queued-{index}"))
        );
    }
    assert_eq!(
        events.last().unwrap().kind,
        RuntimeEventKind::Exited { code: Some(0) }
    );
}

#[cfg(unix)]
#[test]
fn observation_errors_and_failed_kills_never_report_an_unconfirmed_exit() {
    use std::{collections::VecDeque, io, os::unix::process::ExitStatusExt, process::ExitStatus};

    struct FaultyProcess {
        observations: VecDeque<io::Result<Option<ExitStatus>>>,
        kills: usize,
    }
    impl super::ProcessObservation for FaultyProcess {
        fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
            self.observations
                .pop_front()
                .expect("unexpected observation")
        }
        fn kill(&mut self) -> io::Result<()> {
            self.kills += 1;
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "injected kill failure",
            ))
        }
    }
    let mut child = FaultyProcess {
        observations: VecDeque::from([
            Err(io::Error::other("injected observation failure")),
            Ok(None),
            Ok(Some(ExitStatus::from_raw(0))),
        ]),
        kills: 0,
    };
    let (_tx, rx) = mpsc::channel();
    assert_eq!(
        super::run_process_worker(&mut child, &rx),
        ExitReport::Killed { code: Some(0) }
    );
    assert_eq!(child.kills, 2);
}

#[cfg(unix)]
#[test]
fn release_reserves_a_real_pid_until_reap() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::stubborn_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script.as_path());
    let session = SessionId::new("reserved-release");
    let first = fake_process::start(&mut supervisor, directory.path(), &session);
    let pid = fake_process::pid(directory.path());
    assert!(fake_process::alive(pid));
    supervisor.release(&session);
    assert_eq!(
        supervisor.status(&session),
        super::RuntimeStatus::Stopping { generation: first }
    );
    let error = supervisor
        .start(session.clone(), directory.path(), directory.path(), None)
        .unwrap_err();
    assert_eq!(
        error.downcast_ref::<super::RuntimeStartError>(),
        Some(&super::RuntimeStartError::Stopping {
            session_id: session.clone(),
            generation: first
        })
    );
    assert!(
        fake_process::alive(pid),
        "a rejected restart must leave the original PID alive"
    );
    assert!(matches!(
        supervisor.stop(&session, Duration::from_millis(100)),
        RuntimeStopOutcome::Forced { .. }
    ));
    assert!(!fake_process::alive(pid), "stop must reap the old child");
    assert_eq!(
        fake_process::start(&mut supervisor, directory.path(), &session),
        first + 1
    );
    supervisor.release(&session);
}

#[cfg(unix)]
#[test]
fn timed_out_stop_reserves_a_real_pid_until_reap() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::stubborn_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script.as_path());
    let session = SessionId::new("reserved-timeout");
    let first = fake_process::start(&mut supervisor, directory.path(), &session);
    let pid = fake_process::pid(directory.path());
    let worker = &mut supervisor.runtimes.get_mut(&session).unwrap().worker;
    let (done_tx, done_rx) = mpsc::channel();
    let original_done_rx = std::mem::replace(&mut worker.done_rx, done_rx);
    let started = Instant::now();
    assert_eq!(
        supervisor.stop(&session, Duration::ZERO),
        RuntimeStopOutcome::TimedOut {
            session_id: session.clone(),
            generation: first
        }
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(fake_process::alive(pid) || supervisor.stopping.contains_key(&session));
    if fake_process::alive(pid) {
        assert_eq!(
            supervisor.status(&session),
            super::RuntimeStatus::Stopping { generation: first }
        );
        assert!(
            supervisor
                .start(session.clone(), directory.path(), directory.path(), None)
                .is_err()
        );
        assert_eq!(
            supervisor
                .send_command(&session, json!({"type":"prompt"}))
                .unwrap_err(),
            RuntimeCommandError::Stopping {
                session_id: session.clone()
            }
        );
    }
    // Restore the worker's real acknowledgement so the owner can be retired.
    if let Some(stopping) = supervisor.stopping.get_mut(&session) {
        stopping.worker.done_rx = original_done_rx;
        drop(done_tx);
        let outcome = supervisor.stop(&session, Duration::from_secs(5));
        assert!(matches!(
            outcome,
            RuntimeStopOutcome::Forced { .. } | RuntimeStopOutcome::Stopped { .. }
        ));
    }
    assert!(!fake_process::alive(pid));
    assert_eq!(
        fake_process::start(&mut supervisor, directory.path(), &session),
        first + 1
    );
    supervisor.release(&session);
}

#[test]
fn timed_out_stop_keeps_the_process_reserved_until_confirmed_exit() {
    let (mut supervisor, session, _command_rx) = supervisor_with_runtime(1, 1);
    let start = Instant::now();
    assert_eq!(
        supervisor.stop(&session, Duration::ZERO),
        RuntimeStopOutcome::TimedOut {
            session_id: session.clone(),
            generation: 1,
        }
    );
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(!supervisor.is_running(&session));
    assert!(
        supervisor
            .start(
                session.clone(),
                std::path::Path::new("."),
                std::path::Path::new("."),
                None
            )
            .is_err()
    );
    assert_eq!(
        supervisor
            .send_command(&session, json!({"type":"prompt"}))
            .unwrap_err(),
        RuntimeCommandError::Stopping {
            session_id: session
        }
    );
}

#[cfg(unix)]
#[test]
fn late_exit_events_from_a_released_generation_do_not_touch_the_replacement() {
    let directory = tempfile::tempdir().unwrap();
    let script = fake_process::graceful_script(directory.path());
    let mut supervisor = RuntimeSupervisor::new(script.as_path());
    let session = SessionId::new("a");

    let first = fake_process::start(&mut supervisor, directory.path(), &session);
    assert!(fake_process::wait_for_marker_path(
        &fake_process::ready_path(directory.path()),
        Duration::from_secs(5)
    ));
    supervisor.release(&session);
    assert!(matches!(
        supervisor.stop(&session, Duration::from_secs(5)),
        RuntimeStopOutcome::Stopped { .. }
    ));
    let second = fake_process::start(&mut supervisor, directory.path(), &session);
    assert_ne!(first, second);

    supervisor
        .event_tx
        .send(RuntimeEvent {
            observation: minipi_agent_protocol::AgentObservation::synthetic(),
            session_id: session.clone(),
            generation: first,
            kind: RuntimeEventKind::Exited { code: Some(0) },
        })
        .unwrap();
    assert!(supervisor.poll().is_empty());
    assert!(supervisor.is_running(&session));

    supervisor.release(&session);
}

mod capture_verifier;
#[cfg(unix)]
mod stderr;

#[test]
fn pid_marker_waits_for_content_not_just_open_file() {
    let directory = tempfile::tempdir().unwrap();
    let marker = directory.path().join("pid");
    std::fs::write(&marker, "").unwrap();
    let path = marker.clone();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(25));
        std::fs::write(path, "123").unwrap();
    });
    assert_eq!(
        fake_process::wait_for_pid(&marker, Duration::from_secs(1)),
        Some(123)
    );
    writer.join().unwrap();
    std::fs::write(&marker, "not-pid").unwrap();
    assert_eq!(
        fake_process::wait_for_pid(&marker, Duration::from_millis(10)),
        None
    );
}

#[cfg(unix)]
#[test]
fn logged_raw_frames_and_cached_launch_versions_are_safe_actual_process_facts() {
    for attempt in 0..3 {
        if raw_frames_fresh_suite(attempt) {
            return;
        }
    }
    panic!("three fresh wire suites did not provide complete positive evidence");
}
#[cfg(unix)]
fn raw_frames_fresh_suite(attempt: usize) -> bool {
    use std::os::unix::fs::PermissionsExt;
    for versions in [
        None,
        Some(("v22.1.0", "1.4.2")),
        Some(("PRIVATE_INVALID_VERSION", "\u{1b}[31mPRIVATE_VERSION")),
    ] {
        for oversized_frame in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let logs = tempfile::tempdir().unwrap();
            let script = directory.path().join("PRIVATE_EXECUTABLE");
            std::fs::write(
                &script,
                if oversized_frame {
                    "#!/bin/sh\nhead -c 16777217 /dev/zero | tr '\\000' 'x'\nprintf '\\n'\n"
                } else {
                    "#!/bin/sh\nprintf '\\377PRIVATE_FRAME\\n'\n"
                },
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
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
            let log_directory = logger.directory().unwrap().to_path_buf();
            let health_before = logger.health();
            let mut supervisor = RuntimeSupervisor::new(&script);
            let (send, emissions) = mpsc::sync_channel(8);
            let receipts = Arc::new(super::EmissionReceipts {
                send,
                overflow: AtomicBool::new(false),
            });
            supervisor.event_tx.emission_receipts = Some(receipts.clone());
            if let Some((node, pi)) = versions {
                let launcher = directory.path().join("PRIVATE_NODE");
                std::fs::write(
                    &launcher,
                    "#!/bin/sh\nif [ \"$1\" = --import ]; then shift 2; fi\nexec /bin/sh \"$@\"\n",
                )
                .unwrap();
                std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755))
                    .unwrap();
                supervisor.shared_runtime = true;
                supervisor.resolved_runtime = Some(crate::runtime_resolution::ResolvedRuntime {
                    node: launcher,
                    package: directory.path().into(),
                    entrypoint: script.clone(),
                    node_version: node.into(),
                    pi_version: pi.into(),
                    pi_ai_version: "PRIVATE_UNUSED".into(),
                });
            }
            supervisor.set_logger(Some(logger.clone()));
            let session = SessionId::new("PRIVATE_SESSION");
            fake_process::start(&mut supervisor, directory.path(), &session);
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut malformed = false;
            let mut exited = false;
            while !exited {
                for event in supervisor.poll() {
                    match event.kind {
                        RuntimeEventKind::MalformedRecord { line, .. } => {
                            assert_eq!(line, "\u{fffd}PRIVATE_FRAME");
                            malformed = true;
                        }
                        RuntimeEventKind::Exited { .. } => exited = true,
                        _ => {}
                    }
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(malformed, !oversized_frame);
            let health_after = logger.health();
            assert_eq!(health_after.invalid_fields(), 0);
            let shutdown = guard.shutdown(Duration::from_millis(500));
            assert!(shutdown.is_completed());
            assert!(!receipts.overflow.load(Ordering::Acquire));
            let emissions: Vec<_> = emissions.try_iter().collect();
            assert_eq!(emissions.len(), 2);
            let emission_evidence:Vec<_>=emissions.iter().map(|(event,context,outcome)|serde_json::json!({"event":event,"context":context,"outcome":format!("{outcome:?}")})).collect();
            let mut records = Vec::new();
            for entry in std::fs::read_dir(&log_directory).unwrap().flatten() {
                if entry
                    .path()
                    .extension()
                    .is_some_and(|e| e == "jsonl" || e == "log")
                {
                    let text = std::fs::read_to_string(entry.path()).unwrap();
                    assert!(!text.contains("PRIVATE"));
                    if entry.path().extension().unwrap() == "jsonl" {
                        records.extend(
                            text.lines()
                                .map(|line| serde_json::from_str::<Value>(line).unwrap()),
                        );
                    }
                }
            }
            let artifacts = std::path::Path::new(
                "/tmp/minipi-logging-instrumentation-dispatch/rework-r5-B/wire-attempts",
            );
            let artifact_run = artifacts.join(logger.run_id());
            let artifacts = artifact_run.as_path();
            std::fs::create_dir_all(artifacts).unwrap();
            let name = format!(
                "attempt-{attempt}-{}-{}",
                if versions.is_none() {
                    "absent"
                } else if versions == Some(("v22.1.0", "1.4.2")) {
                    "valid"
                } else {
                    "invalid"
                },
                if oversized_frame {
                    "oversized"
                } else {
                    "malformed"
                }
            );
            std::fs::write(artifacts.join(format!("{name}.json")),serde_json::to_vec_pretty(&serde_json::json!({"healthBefore":health_before,"healthAfter":health_after,"finalHealth":shutdown.health(),"records":records,"emissions":emission_evidence,"generation":supervisor.generations[&session]})).unwrap()).unwrap();
            for entry in std::fs::read_dir(&log_directory).unwrap().flatten() {
                if entry.file_type().unwrap().is_file() {
                    std::fs::copy(
                        entry.path(),
                        artifacts.join(format!("{name}-{}", entry.file_name().to_string_lossy())),
                    )
                    .unwrap();
                }
            }
            if !capture_verifier::verify_wire_capture(
                &records,
                &emissions,
                versions,
                oversized_frame,
                &serde_json::to_value(shutdown.health()).unwrap(),
            ) {
                return false;
            }
        }
    }
    let tail = stdout_exit_events(false, true, true);
    assert_stdout_truncation(&tail, 2);
    true
}

#[cfg(unix)]
#[test]
fn shared_node_launch_uses_only_public_extension_without_source_injection() {
    use std::{os::unix::fs::PermissionsExt as _, path::Path};
    let directory = tempfile::tempdir().unwrap();
    let node = directory.path().join("node with spaces");
    let entry = directory.path().join("sdk entry.js");
    std::fs::write(
        &node,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > launch-argv\ncat > /dev/null\n",
    )
    .unwrap();
    std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut supervisor = RuntimeSupervisor::new(&node);
    supervisor.shared_runtime = true;
    supervisor.resolved_runtime = Some(crate::runtime_resolution::ResolvedRuntime {
        node: node.clone(),
        package: directory.path().into(),
        entrypoint: entry.clone(),
        node_version: "v24.18.0".into(),
        pi_version: "1.4.0".into(),
        pi_ai_version: "1.4.0".into(),
    });
    let id = SessionId::new("observer-argv");
    fake_process::start(&mut supervisor, directory.path(), &id);
    let path = directory.path().join("launch-argv");
    assert!(fake_process::wait_for_marker_path(
        &path,
        Duration::from_secs(5)
    ));
    let argv = std::fs::read_to_string(path).unwrap();
    let args: Vec<_> = argv.lines().collect();
    assert_eq!(Path::new(args[0]), entry);
    assert!(!args.contains(&"--import"));
    assert!(args.windows(2).any(|pair| {
        pair[0] == "--extension"
            && Path::new(pair[1]) == supervisor.liveness_bridge.as_ref().unwrap().path()
    }));
    assert!(args.windows(2).any(|pair| pair == ["--mode", "rpc"]));
    assert!(args.contains(&"--extension"));
    assert!(matches!(
        supervisor.stop(&id, Duration::from_secs(5)),
        RuntimeStopOutcome::Stopped { .. }
    ));
}
