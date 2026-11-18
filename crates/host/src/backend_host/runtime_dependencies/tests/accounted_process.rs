//! A real child process proves the accounted byte ceiling crosses the native
//! supervisor boundary: the head record is refused whole, then re-enabled with
//! exactly its charged source bytes, and its fanout is retained as one pair.

use std::{
    collections::VecDeque,
    num::NonZeroUsize,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use octarium_agent_protocol::AgentEvent;
use octarium_api::WorkspaceKey;
use octarium_domain::{
    RuntimeState, SessionSummary, session::event::SessionEvent, workspace::WorkspaceId,
};

use super::*;
use crate::sessions::service::{
    BoundedPollFailure, RoutedExecutionEvent, RuntimeService, WorkerJob, WorkerSpawner,
};

type JobQueue = Arc<Mutex<VecDeque<WorkerJob>>>;

/// One static ASCII record whose CRLF line charge is `len() - 1`.
const TOOL_START_LINE: &str = concat!(
    r#"{"type":"tool_execution_start","toolCallId":"tool-accounted","toolName":"read","#,
    r#""args":{"path":"/tmp/accounted","padding":"#,
    r#""0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"#,
    r#"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"#,
    r#""}}"#,
);

#[test]
fn a_real_child_refuses_the_charged_head_then_delivers_it_as_one_preserved_pair() {
    for reserved in [false, true] {
        accounted_process(reserved);
    }
}

fn accounted_process(reserved: bool) {
    use std::os::unix::fs::PermissionsExt as _;

    let root = tempfile::tempdir().unwrap();
    let script_path = root.path().join("accounted-runtime");
    let tool_record = format!("{TOOL_START_LINE}\r\n");
    let charge = tool_record.len() - 1;
    let id = SessionId::new("accounted-process");
    let session_file = root.path().join("native.jsonl");
    let script = r#"#!/usr/bin/env python3
import sys, json
command = json.loads(sys.stdin.readline())
assert command['type'] == 'get_state'
sys.stdout.buffer.write(__TOOL_START__.encode('ascii'))
sys.stdout.buffer.write(b'\r\n')
sys.stdout.buffer.write(b'{"type":"agent_start"}\n')
sys.stdout.buffer.flush()
reply = {'type': 'response', 'id': command['id'], 'success': True, 'data': {'sessionId': __SESSION_ID__, 'sessionFile': __SESSION_FILE__}}
sys.stdout.buffer.write(json.dumps(reply).encode('ascii'))
sys.stdout.buffer.write(b'\n')
sys.stdout.buffer.flush()
for _ in sys.stdin: pass
"#
    .replace("__TOOL_START__", &serde_json::to_string(TOOL_START_LINE).unwrap())
    .replace("__SESSION_ID__", &serde_json::to_string(&id.0).unwrap())
    .replace(
        "__SESSION_FILE__",
        &serde_json::to_string(&session_file).unwrap(),
    );
    std::fs::write(&script_path, script).unwrap();
    std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755)).unwrap();

    let mut policy = RuntimeDependencies::new(
        move || {
            Box::new(crate::pi::process::RuntimeSupervisor::new(
                script_path.clone(),
            ))
        },
        Arc::new(|_| Err("unused offline reader".into())),
    );
    if reserved {
        policy = policy
            .with_reservations(crate::backend_host::execution::ExecutionReservations::default());
    }
    let service_id = octarium_api::ServiceId {
        backend: octarium_api::BackendId::parse("accounted-process").unwrap(),
        epoch: 7,
    };
    let jobs: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
    let mut service = RuntimeService::with_runtime(
        service_id.clone(),
        policy.scoped_runtime(service_id.clone()),
        WorkerSpawner::queued(Arc::clone(&jobs)),
        root.path().join("sessions"),
    );
    let capacity = NonZeroUsize::new(4).unwrap();
    let records = NonZeroUsize::new(2).unwrap();
    service
        .enable_accounted_poll(capacity, records, NonZeroUsize::new(charge - 1).unwrap())
        .expect("byte-short allowance configured before the session");

    let workspace = WorkspaceKey {
        backend: service_id.backend.clone(),
        workspace: WorkspaceId::parse("accounted-process").unwrap(),
    };
    let summary = SessionSummary {
        id: id.clone(),
        session_file: None,
        workspace_root: root.path().to_path_buf(),
        name: None,
        name_display: None,
        first_message: None,
        last_activity: 0,
        runtime_state: RuntimeState::Dormant,
        unread_activity: false,
    };
    service.open(workspace, summary).unwrap();
    service.ensure_runtime(&id, Default::default()).unwrap();

    // The native start waits for the correlated identity reply before returning,
    // so the two earlier records are already deferred when this phase begins.
    run_jobs(&jobs);
    let scheduled = service.drain(Duration::from_millis(50));
    assert!(scheduled.poll_scheduled, "reserved={reserved}");
    run_jobs(&jobs);
    let refused = service.drain(Duration::from_millis(50));
    assert!(!refused.received_events, "reserved={reserved}");
    assert_eq!(refused.processed, 0, "reserved={reserved}");
    assert_eq!(service.queued_events(), 0, "reserved={reserved}");
    assert_eq!(
        service.bounded_poll_failure(),
        Some(&BoundedPollFailure::AccountedOversizedHead {
            limit: charge - 1,
            required_source_bytes: charge,
        }),
        "reserved={reserved}: the whole head cannot fit this configuration"
    );
    assert!(
        !refused.needs_frame,
        "reserved={reserved}: the latched failure leaves no maintenance frame"
    );
    assert!(
        !refused.poll_scheduled,
        "the claim owns the maintenance turn"
    );
    assert!(
        !service.request_poll(),
        "reserved={reserved}: the latched failure cannot retry without reconfiguration"
    );
    assert!(
        jobs.lock().unwrap().is_empty(),
        "reserved={reserved}: no retry job is scheduled after maintenance"
    );

    service
        .enable_accounted_poll(capacity, records, NonZeroUsize::new(charge).unwrap())
        .expect("exact byte allowance re-enabled after the maintenance turn");
    assert_eq!(service.bounded_poll_failure(), None);
    let lease = service.lease(&id).expect("attached generation");

    for _ in 0..24 {
        if service.drain(Duration::from_millis(50)).received_events {
            break;
        }
        run_jobs(&jobs);
    }
    let pair: Vec<_> = service.test_retained_events().cloned().collect();
    assert_eq!(
        pair.len(),
        2,
        "reserved={reserved}: one ToolStart fans into exactly one pair"
    );
    assert!(
        pair.iter()
            .all(|event| event.session_id == id && event.generation == lease.generation)
    );
    assert!(
        pair[0].observation.is_stdout() && pair[1].observation.is_stdout(),
        "reserved={reserved}: both pair events retain the stdout observation"
    );
    assert_eq!(
        pair[0].observation, pair[1].observation,
        "reserved={reserved}: the fanout shares the source observation"
    );
    assert!(
        matches!(
            pair[0].kind,
            AgentEvent::Session(SessionEvent::ToolStart { .. })
        ),
        "reserved={reserved}: ToolStart is first"
    );
    assert!(
        matches!(
            pair[1].kind,
            AgentEvent::Session(SessionEvent::ToolPresentationUpdated { .. })
        ),
        "reserved={reserved}: ToolPresentationUpdated follows"
    );

    assert!(
        service
            .try_take_event(|_| Err("refuse the retained head"))
            .is_err(),
        "reserved={reserved}"
    );
    assert!(
        !service.request_poll(),
        "reserved={reserved}: retained originals block a second poll"
    );
    assert_eq!(
        service.test_retained_events().cloned().collect::<Vec<_>>(),
        pair,
        "reserved={reserved}: a refused admission keeps originals unchanged"
    );
    for event in service.take_events() {
        assert!(
            matches!(
                service.route_event(event),
                RoutedExecutionEvent::Delivered(_)
            ),
            "reserved={reserved}: the retained pair routes in order"
        );
    }

    for _ in 0..24 {
        if service.drain(Duration::from_millis(50)).received_events {
            break;
        }
        run_jobs(&jobs);
    }
    let second: Vec<_> = service.take_events();
    assert_eq!(
        second.len(),
        1,
        "reserved={reserved}: exactly the remaining AgentStart"
    );
    assert_eq!(
        second[0].kind,
        AgentEvent::Session(SessionEvent::AgentStart),
        "reserved={reserved}: the original AgentStart crosses unchanged"
    );
    assert!(
        second[0].observation.is_stdout(),
        "reserved={reserved}: AgentStart keeps its stdout observation"
    );
    assert_ne!(
        second[0].observation, pair[0].observation,
        "reserved={reserved}: the second receipt has its own observation"
    );
    assert!(matches!(
        service.route_event(second[0].clone()),
        RoutedExecutionEvent::Delivered(_)
    ));

    service.drain(Duration::from_millis(50));
    assert_eq!(service.queued_events(), 0, "reserved={reserved}");
    assert_eq!(
        service.test_retained_events().count(),
        0,
        "reserved={reserved}: no duplicate or retained receipt"
    );
    let settled_at = Instant::now();
    service
        .note_settled(&lease, settled_at)
        .expect("routed receipts leave no semantic work");
    assert!(
        service.settled_idle_candidate(&id, settled_at + Duration::from_millis(1), Duration::ZERO),
        "reserved={reserved}: the accounted session reached idle"
    );

    service.stop_generation(id.clone(), lease.generation);
    for _ in 0..24 {
        let drain = service.drain(Duration::from_millis(50));
        assert_eq!(
            service.queued_events(),
            0,
            "explicit Pi stop uses the lifecycle receipt"
        );
        if !drain.needs_frame && !drain.poll_scheduled && jobs.lock().unwrap().is_empty() {
            break;
        }
        run_jobs(&jobs);
    }
    assert_eq!(
        service.generation(&id),
        None,
        "reserved={reserved}: the real child's generation detached"
    );
    assert!(service.lease(&id).is_none(), "reserved={reserved}");
    assert_eq!(
        service.test_observe_stop(&lease).unwrap().result,
        Some(Ok(()))
    );
    assert_eq!(service.bounded_poll_failure(), None);
    assert!(jobs.lock().unwrap().is_empty(), "reserved={reserved}");
}

fn run_jobs(jobs: &JobQueue) {
    loop {
        let Some(job) = jobs.lock().unwrap().pop_front() else {
            break;
        };
        job();
    }
}
