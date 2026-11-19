//! Bounded-poll forwarding through the actual reservation wrapper. The fixture
//! is a deterministic neutral adapter: these controls prove forwarding,
//! reservation parity and the zero guard, not physical Pi, reader or reap
//! behavior and not the B5 intake issue.
use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, Mutex},
};

use octarium_agent_protocol::{AccountedPoll, AgentEvent, AgentObservation, BoundedPoll};

use super::*;

struct Trace {
    status: RuntimeStatus,
    available: bool,
    max_envelopes: usize,
    starts: u64,
    status_calls: usize,
    bounded_acquires: usize,
    bounded_polls: usize,
    accounted_acquires: usize,
    accounted_polls: usize,
    ordinary_polls: usize,
    max_records: Vec<usize>,
    accounted_max_records: Vec<usize>,
    accounted_max_bytes: Vec<usize>,
    set_not_running_on_bounded: bool,
    drained: bool,
    frames: VecDeque<crate::runtime::RuntimeEvent>,
}

impl Trace {
    fn new(
        available: bool,
        max_envelopes: usize,
        frames: Vec<crate::runtime::RuntimeEvent>,
    ) -> Self {
        Self {
            status: RuntimeStatus::NotRunning,
            available,
            max_envelopes,
            starts: 0,
            status_calls: 0,
            bounded_acquires: 0,
            bounded_polls: 0,
            accounted_acquires: 0,
            accounted_polls: 0,
            ordinary_polls: 0,
            max_records: Vec::new(),
            accounted_max_records: Vec::new(),
            accounted_max_bytes: Vec::new(),
            set_not_running_on_bounded: false,
            drained: false,
            frames: frames.into(),
        }
    }
}

struct BoundedRuntime(Arc<Mutex<Trace>>);

impl BoundedRuntime {
    fn envelope(
        session: &SessionId,
        generation: u64,
        kind: AgentEvent,
    ) -> crate::runtime::RuntimeEvent {
        crate::runtime::RuntimeEvent {
            session_id: session.clone(),
            generation,
            observation: AgentObservation::synthetic(),
            kind,
        }
    }
}

impl RuntimeAdapter for BoundedRuntime {
    fn status(&self, _: &SessionId) -> RuntimeStatus {
        let mut trace = self.0.lock().unwrap();
        trace.status_calls += 1;
        trace.status
    }
    fn start(
        &mut self,
        request: octarium_agent_protocol::AgentLaunchRequest,
    ) -> std::result::Result<
        octarium_agent_protocol::AgentStartResult,
        octarium_agent_protocol::AgentStartError,
    > {
        let native = crate::test_support::native_identity(&request);
        let mut trace = self.0.lock().unwrap();
        trace.starts += 1;
        let generation = 40 + trace.starts;
        trace.status = RuntimeStatus::Running { generation };
        Ok(octarium_agent_protocol::AgentStartResult::new(
            generation, native,
        ))
    }
    fn send(
        &mut self,
        _: &SessionId,
        _: octarium_agent_protocol::SessionIntent,
    ) -> std::result::Result<octarium_agent_protocol::Receipt, RuntimeCommandError> {
        unreachable!("bounded forwarding does not send")
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: octarium_agent_protocol::ExtensionReply,
    ) -> std::result::Result<(), RuntimeCommandError> {
        unreachable!("bounded forwarding does not answer extensions")
    }
    fn stop(&mut self, _: &SessionId, _: Duration) -> RuntimeStopOutcome {
        unreachable!("bounded forwarding does not stop")
    }
    fn poll(&mut self) -> Vec<crate::runtime::RuntimeEvent> {
        let mut trace = self.0.lock().unwrap();
        trace.ordinary_polls += 1;
        trace.frames.drain(..).collect()
    }
    fn bounded_poll(&mut self) -> Option<&mut dyn BoundedPoll> {
        let available = {
            let mut trace = self.0.lock().unwrap();
            trace.bounded_acquires += 1;
            trace.available
        };
        if available { Some(self) } else { None }
    }
    fn accounted_poll(&mut self) -> Option<&mut dyn AccountedPoll> {
        let available = {
            let mut trace = self.0.lock().unwrap();
            trace.accounted_acquires += 1;
            trace.available
        };
        if available { Some(self) } else { None }
    }
}

impl BoundedPoll for BoundedRuntime {
    fn max_envelopes_per_record(&self) -> usize {
        self.0.lock().unwrap().max_envelopes
    }

    fn poll(&mut self, max_records: usize) -> Vec<crate::runtime::RuntimeEvent> {
        self.poll_with_status(max_records).envelopes
    }

    fn poll_with_status(
        &mut self,
        max_records: usize,
    ) -> octarium_agent_protocol::BoundedPollBatch {
        let mut trace = self.0.lock().unwrap();
        trace.bounded_polls += 1;
        trace.max_records.push(max_records);
        assert!(max_records > 0, "the wrapper owns the zero guard");
        if trace.set_not_running_on_bounded {
            trace.status = RuntimeStatus::NotRunning;
        }
        let take = max_records
            .saturating_mul(trace.max_envelopes)
            .min(trace.frames.len());
        octarium_agent_protocol::BoundedPollBatch {
            envelopes: trace.frames.drain(..take).collect(),
            drained: trace.drained,
        }
    }
}

impl AccountedPoll for BoundedRuntime {
    fn max_envelopes_per_record(&self) -> usize {
        self.0.lock().unwrap().max_envelopes
    }

    fn poll_accounted(
        &mut self,
        max_records: usize,
        max_source_bytes: usize,
    ) -> octarium_agent_protocol::AccountedPollBatch {
        let mut trace = self.0.lock().unwrap();
        trace.accounted_polls += 1;
        trace.accounted_max_records.push(max_records);
        trace.accounted_max_bytes.push(max_source_bytes);
        assert!(
            max_records > 0 && max_source_bytes > 0,
            "the wrapper owns the zero guard"
        );
        octarium_agent_protocol::AccountedPollBatch {
            envelopes: trace.frames.drain(..).collect(),
            examined_records: 1,
            examined_source_bytes: 9,
            drained: trace.drained,
            contract_violation: false,
            refused_head_source_bytes: None,
        }
    }
}

fn reserved(reservations: &ExecutionReservations, trace: Arc<Mutex<Trace>>) -> ReservedRuntime {
    let service =
        crate::backend::try_allocate_service_id(BackendId::parse("bounded-reservation").unwrap())
            .unwrap();
    ReservedRuntime::new(
        Box::new(BoundedRuntime(trace)),
        reservations.clone(),
        service,
    )
}

fn request(session: &SessionId, workspace: &Path) -> octarium_agent_protocol::AgentLaunchRequest {
    octarium_agent_protocol::AgentLaunchRequest {
        fresh_membership_epoch: None,
        session: session.clone(),
        workspace: workspace.to_path_buf(),
        storage_root: Some(workspace.to_path_buf()),
        resume: None,
        selection: RecordedSelection::default(),
    }
}

fn advisory(code: &str) -> AgentEvent {
    AgentEvent::Diagnostic(octarium_agent_protocol::AgentDiagnostic::Advisory {
        code: code.to_owned(),
        detail: String::new(),
    })
}

#[test]
fn positive_bounded_poll_returns_complete_groups_and_releases_like_ordinary_poll() {
    let directory = tempfile::tempdir().unwrap();
    let session = SessionId::new("bounded-release");
    let original = vec![
        BoundedRuntime::envelope(&session, 41, advisory("first")),
        BoundedRuntime::envelope(&session, 41, advisory("second")),
        BoundedRuntime::envelope(&session, 41, advisory("third")),
        BoundedRuntime::envelope(&session, 41, advisory("fourth")),
    ];
    let reservations = ExecutionReservations::default();
    let trace = Arc::new(Mutex::new(Trace::new(true, 2, original.clone())));
    let (mut first, mut second) = (
        reserved(&reservations, Arc::clone(&trace)),
        reserved(
            &reservations,
            Arc::new(Mutex::new(Trace::new(true, 2, vec![]))),
        ),
    );
    let generation = first
        .start(request(&session, directory.path()))
        .unwrap()
        .generation;
    assert_eq!(generation, 41);
    assert_eq!(
        reservations.0.lock().unwrap().claims.len(),
        1,
        "actual successful start created the claim"
    );
    assert_eq!(first.claims.len(), 1, "wrapper holds the claim before poll");
    assert!(second.start(request(&session, directory.path())).is_err());

    trace.lock().unwrap().set_not_running_on_bounded = true;
    let status_calls = trace.lock().unwrap().status_calls;
    {
        let port = first.bounded_poll().expect("supported bounded port");
        assert_eq!(port.max_envelopes_per_record(), 2);
        let returned = port.poll(2);
        assert_eq!(
            returned, original,
            "complete 2-envelope groups returned unchanged"
        );
    }
    {
        let trace = trace.lock().unwrap();
        assert_eq!(trace.max_records, vec![2], "same source-record quota");
        assert_eq!(trace.bounded_polls, 1);
        assert_eq!(trace.ordinary_polls, 0, "no fallback to unbounded poll");
        assert_eq!(
            trace.status_calls,
            status_calls + 1,
            "a positive bounded poll drains exactly once"
        );
        assert!(matches!(trace.status, RuntimeStatus::NotRunning));
    }
    assert!(
        reservations.0.lock().unwrap().claims.is_empty(),
        "positive bounded poll released the drained reservation once"
    );
    assert!(first.claims.is_empty());
    assert_eq!(
        second
            .start(request(&session, directory.path()))
            .unwrap()
            .generation,
        41,
        "a competing actual ReservedRuntime can start after release"
    );
}

#[test]
fn accessor_and_zero_poll_leave_a_not_running_claim_untouched_then_positive_releases() {
    let directory = tempfile::tempdir().unwrap();
    let session = SessionId::new("bounded-zero");
    let frames = vec![
        BoundedRuntime::envelope(&session, 41, advisory("first")),
        BoundedRuntime::envelope(&session, 41, advisory("second")),
        BoundedRuntime::envelope(&session, 41, advisory("third")),
    ];
    let reservations = ExecutionReservations::default();
    let trace = Arc::new(Mutex::new(Trace::new(true, 2, frames)));
    let mut runtime = reserved(&reservations, Arc::clone(&trace));
    runtime.start(request(&session, directory.path())).unwrap();
    // The source is already NotRunning while the wrapper still holds its claim.
    trace.lock().unwrap().status = RuntimeStatus::NotRunning;
    let status_calls = trace.lock().unwrap().status_calls;
    let ordinary_polls = trace.lock().unwrap().ordinary_polls;

    let port = runtime.bounded_poll().expect("supported bounded port");
    assert_eq!(port.max_envelopes_per_record(), 2);
    assert!(port.poll(0).is_empty());
    {
        let trace = trace.lock().unwrap();
        assert_eq!(
            trace.status_calls, status_calls,
            "accessor and zero poll never inspect status"
        );
        assert_eq!(
            trace.bounded_polls, 0,
            "zero poll never reached the inner port"
        );
        assert_eq!(trace.ordinary_polls, ordinary_polls);
        assert_eq!(trace.frames.len(), 3, "zero poll consumed no envelopes");
    }
    assert_eq!(
        reservations.0.lock().unwrap().claims.len(),
        1,
        "zero poll released no reservation"
    );
    assert_eq!(runtime.claims.len(), 1);

    let status_calls = trace.lock().unwrap().status_calls;
    let returned = runtime
        .bounded_poll()
        .expect("reacquired bounded port")
        .poll(1);
    assert_eq!(returned.len(), 2);
    assert_eq!(
        trace.lock().unwrap().status_calls,
        status_calls + 1,
        "the positive poll drains exactly once"
    );
    assert!(reservations.0.lock().unwrap().claims.is_empty());
    assert!(runtime.claims.is_empty());
}

#[test]
fn unsupported_and_zero_fanout_refuse_before_drain_or_claim_release() {
    for (available, max_envelopes) in [(false, 2), (true, 0)] {
        let directory = tempfile::tempdir().unwrap();
        let session = SessionId::new("bounded-refusal");
        let trace = Arc::new(Mutex::new(Trace::new(
            available,
            max_envelopes,
            vec![BoundedRuntime::envelope(&session, 41, advisory("unsent"))],
        )));
        let reservations = ExecutionReservations::default();
        let mut runtime = reserved(&reservations, Arc::clone(&trace));
        runtime.start(request(&session, directory.path())).unwrap();
        trace.lock().unwrap().status = RuntimeStatus::NotRunning;
        let status_calls = trace.lock().unwrap().status_calls;

        assert!(
            runtime.bounded_poll().is_none(),
            "absence and zero fanout both refuse the port"
        );
        let trace = trace.lock().unwrap();
        assert_eq!(trace.status_calls, status_calls);
        assert_eq!(trace.bounded_polls, 0);
        assert_eq!(trace.ordinary_polls, 0, "no unbounded fallback");
        assert_eq!(trace.frames.len(), 1);
        drop(trace);
        assert_eq!(
            reservations.0.lock().unwrap().claims.len(),
            1,
            "refusal performs no claim release or cleanup"
        );
        assert_eq!(runtime.claims.len(), 1);
    }
}

#[test]
fn lost_claim_and_stale_generation_do_not_hide_the_port_or_filter_envelopes() {
    let directory = tempfile::tempdir().unwrap();
    let session = SessionId::new("bounded-old-generation");
    let original = vec![
        BoundedRuntime::envelope(&session, 41, advisory("original-response")),
        BoundedRuntime::envelope(&session, 41, AgentEvent::Exited { code: Some(0) }),
    ];
    let reservations = ExecutionReservations::default();
    let trace = Arc::new(Mutex::new(Trace::new(true, 2, original.clone())));
    let mut runtime = reserved(&reservations, Arc::clone(&trace));
    runtime.start(request(&session, directory.path())).unwrap();
    let claim = runtime.claims.get(&session).expect("held claim").clone();
    reservations.release(&claim);
    trace.lock().unwrap().status = RuntimeStatus::Running { generation: 99 };

    let returned = runtime
        .bounded_poll()
        .expect("claim loss must not hide source availability")
        .poll(1);
    assert_eq!(
        returned, original,
        "older generation and lost claim do not swallow or filter envelopes"
    );
}

#[test]
fn explicit_status_is_forwarded_and_zero_never_touches_the_inner_port() {
    let directory = tempfile::tempdir().unwrap();
    let session = SessionId::new("bounded-status");
    let frames = vec![
        BoundedRuntime::envelope(&session, 41, advisory("first")),
        BoundedRuntime::envelope(&session, 41, advisory("second")),
    ];
    let reservations = ExecutionReservations::default();
    let trace = Arc::new(Mutex::new(Trace::new(true, 2, frames)));
    trace.lock().unwrap().drained = true;
    let mut runtime = reserved(&reservations, Arc::clone(&trace));
    runtime.start(request(&session, directory.path())).unwrap();
    trace.lock().unwrap().status = RuntimeStatus::NotRunning;
    let status_calls = trace.lock().unwrap().status_calls;

    {
        let port = runtime.bounded_poll().expect("supported bounded port");
        let zero = port.poll_with_status(0);
        assert!(zero.envelopes.is_empty());
        assert!(!zero.drained, "zero returns the conservative default");
    }
    {
        let trace = trace.lock().unwrap();
        assert_eq!(trace.status_calls, status_calls);
        assert_eq!(trace.bounded_polls, 0, "zero never reached the inner port");
    }
    assert_eq!(
        reservations.0.lock().unwrap().claims.len(),
        1,
        "zero released no reservation"
    );

    let batch = runtime
        .bounded_poll()
        .expect("reacquired bounded port")
        .poll_with_status(1);
    assert_eq!(batch.envelopes.len(), 2);
    assert!(batch.drained, "the inner explicit status is forwarded");
    assert_eq!(trace.lock().unwrap().status_calls, status_calls + 1);
    assert!(reservations.0.lock().unwrap().claims.is_empty());
    assert!(runtime.claims.is_empty());
}

#[test]
fn accounted_zero_guards_keep_claims_and_frames_then_positive_releases_once() {
    let directory = tempfile::tempdir().unwrap();
    let session = SessionId::new("accounted-release");
    let frames = vec![
        BoundedRuntime::envelope(&session, 41, advisory("first")),
        BoundedRuntime::envelope(&session, 41, advisory("second")),
    ];
    let reservations = ExecutionReservations::default();
    let trace = Arc::new(Mutex::new(Trace::new(true, 2, frames.clone())));
    let mut runtime = reserved(&reservations, Arc::clone(&trace));
    runtime.start(request(&session, directory.path())).unwrap();
    trace.lock().unwrap().status = RuntimeStatus::NotRunning;
    let status_calls = trace.lock().unwrap().status_calls;

    {
        let port = runtime.accounted_poll().expect("supported accounted port");
        assert_eq!(port.max_envelopes_per_record(), 2);
        for (max_records, max_source_bytes) in [(0, 9), (1, 0)] {
            let batch = port.poll_accounted(max_records, max_source_bytes);
            assert!(batch.envelopes.is_empty());
            assert_eq!(batch.examined_records, 0);
            assert_eq!(batch.examined_source_bytes, 0);
            assert!(!batch.drained);
            assert!(!batch.contract_violation);
        }
    }
    {
        let trace = trace.lock().unwrap();
        assert_eq!(
            trace.status_calls, status_calls,
            "zero guards never inspect status"
        );
        assert_eq!(
            trace.accounted_polls, 0,
            "zero guards never reach the inner accounted port"
        );
        assert_eq!(trace.bounded_polls, 0);
        assert_eq!(trace.ordinary_polls, 0);
        assert_eq!(trace.frames.len(), 2, "zero guards consumed no frames");
    }
    assert_eq!(
        reservations.0.lock().unwrap().claims.len(),
        1,
        "zero guards released no reservation"
    );
    assert_eq!(runtime.claims.len(), 1);

    let batch = runtime
        .accounted_poll()
        .expect("reacquired accounted port")
        .poll_accounted(1, 9);
    assert_eq!(
        batch.envelopes, frames,
        "the original ordered frames are forwarded unchanged"
    );
    assert_eq!(batch.examined_records, 1);
    assert_eq!(batch.examined_source_bytes, 9);
    assert!(!batch.drained, "the explicit drain marker is forwarded");
    assert!(!batch.contract_violation);
    {
        let trace = trace.lock().unwrap();
        assert_eq!(
            trace.accounted_max_records,
            vec![1],
            "exact record allowance"
        );
        assert_eq!(trace.accounted_max_bytes, vec![9], "exact byte allowance");
        assert_eq!(trace.ordinary_polls, 0, "no unbounded fallback");
        assert_eq!(trace.bounded_polls, 0, "the count-only port is untouched");
        assert_eq!(
            trace.bounded_acquires, 0,
            "the count-only accessor is never acquired"
        );
        assert_eq!(
            trace.status_calls,
            status_calls + 1,
            "one cleanup status call releases the stopped claim"
        );
    }
    assert!(reservations.0.lock().unwrap().claims.is_empty());
    assert!(runtime.claims.is_empty());
}
