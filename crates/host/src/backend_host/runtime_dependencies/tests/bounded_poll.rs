//! Bounded-port forwarding through the real boxed and reservation-wrapped
//! dependencies. The fixture isolates the neutral forwarding seam: it does not
//! claim physical Pi reader, reap, provider or daemon behavior, and it does not
//! prove the B5 intake issue.
use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, Mutex},
};

use octarium_agent_protocol::{AgentEvent, AgentObservation, BoundedPoll};

use super::*;

struct Trace {
    available: bool,
    max_envelopes: usize,
    bounded_acquires: usize,
    bounded_polls: usize,
    zero_polls: usize,
    ordinary_polls: usize,
    max_records: Vec<usize>,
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
            available,
            max_envelopes,
            bounded_acquires: 0,
            bounded_polls: 0,
            zero_polls: 0,
            ordinary_polls: 0,
            max_records: Vec::new(),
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

impl crate::sessions::RuntimeAdapter for BoundedRuntime {
    fn status(&self, _: &SessionId) -> RuntimeStatus {
        RuntimeStatus::NotRunning
    }
    fn start(
        &mut self,
        request: octarium_agent_protocol::AgentLaunchRequest,
    ) -> std::result::Result<
        octarium_agent_protocol::AgentStartResult,
        octarium_agent_protocol::AgentStartError,
    > {
        let native = crate::test_support::native_identity(&request);
        Ok(octarium_agent_protocol::AgentStartResult::new(41, native))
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
        if max_records == 0 {
            trace.zero_polls += 1;
            return octarium_agent_protocol::BoundedPollBatch::default();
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

fn dependencies(
    trace: &Arc<Mutex<Trace>>,
    constructions: &Arc<Mutex<usize>>,
) -> RuntimeDependencies {
    let source = Arc::clone(trace);
    let builds = Arc::clone(constructions);
    RuntimeDependencies::new(
        move || {
            *builds.lock().unwrap() += 1;
            Box::new(BoundedRuntime(Arc::clone(&source)))
        },
        Arc::new(|_| Err("unused offline reader".into())),
    )
}

fn request(session: &SessionId, workspace: &Path) -> octarium_agent_protocol::AgentLaunchRequest {
    octarium_agent_protocol::AgentLaunchRequest {
        session: session.clone(),
        workspace: workspace.to_path_buf(),
        storage_root: Some(workspace.to_path_buf()),
        resume: None,
        selection: RecordedSelection::default(),
    }
}

fn advisories(session: &SessionId, generation: u64) -> Vec<crate::runtime::RuntimeEvent> {
    ["first", "second", "third", "fourth", "fifth"]
        .into_iter()
        .map(|code| {
            BoundedRuntime::envelope(
                session,
                generation,
                AgentEvent::Diagnostic(octarium_agent_protocol::AgentDiagnostic::Advisory {
                    code: code.to_owned(),
                    detail: String::new(),
                }),
            )
        })
        .collect()
}

#[test]
fn boxed_adapter_forwards_some_multiplier_and_reacquires_capability_changes() {
    let session = SessionId::new("boxed-bounded");
    let original = advisories(&session, 41);
    let trace = Arc::new(Mutex::new(Trace::new(true, 2, original.clone())));
    let constructions = Arc::new(Mutex::new(0));
    let dependencies = dependencies(&trace, &constructions);
    assert_eq!(*constructions.lock().unwrap(), 0, "factory stays lazy");
    let mut runtime = dependencies.runtime();
    assert_eq!(*constructions.lock().unwrap(), 1);

    {
        let port = runtime.bounded_poll().expect("supported bounded port");
        assert_eq!(port.max_envelopes_per_record(), 2);
        assert_eq!(
            port.poll(2),
            original[..4].to_vec(),
            "the first quota is forwarded"
        );
        assert!(port.poll(0).is_empty(), "zero returns no envelopes");
    }
    {
        let trace = trace.lock().unwrap();
        assert_eq!(trace.max_records, vec![2, 0], "exact source-record quotas");
        assert_eq!(trace.bounded_polls, 2);
        assert_eq!(trace.zero_polls, 1);
        assert_eq!(trace.ordinary_polls, 0, "no unbounded fallback");
        assert_eq!(
            trace.frames.iter().cloned().collect::<Vec<_>>(),
            original[4..].to_vec()
        );
    }
    assert_eq!(
        *constructions.lock().unwrap(),
        1,
        "bounded forwarding constructs no host"
    );

    trace.lock().unwrap().available = false;
    assert!(
        runtime.bounded_poll().is_none(),
        "unsupported source propagates None"
    );
    {
        let trace = trace.lock().unwrap();
        assert_eq!(trace.bounded_polls, 2, "None performs no underlying poll");
        assert_eq!(trace.ordinary_polls, 0);
    }
    assert_eq!(*constructions.lock().unwrap(), 1);

    {
        let mut trace = trace.lock().unwrap();
        trace.available = true;
        trace.max_envelopes = 3;
    }
    let port = runtime.bounded_poll().expect("reacquired bounded port");
    assert_eq!(
        port.max_envelopes_per_record(),
        3,
        "reacquisition reflects the new multiplier"
    );
    assert_eq!(
        port.poll(1),
        original[4..].to_vec(),
        "remaining envelope returned on reacquire"
    );
}

#[test]
fn bounded_prefix_then_ordinary_poll_reproduces_the_original_sequence() {
    let directory = tempfile::tempdir().unwrap();
    let session = SessionId::new("bounded-prefix");
    let original = advisories(&session, 41);

    for reserved in [false, true] {
        let trace = Arc::new(Mutex::new(Trace::new(true, 2, original.clone())));
        let constructions = Arc::new(Mutex::new(0));
        let dependencies = if reserved {
            dependencies(&trace, &constructions)
                .with_reservations(crate::backend_host::execution::ExecutionReservations::default())
        } else {
            dependencies(&trace, &constructions)
        };
        let mut runtime = if reserved {
            let service = crate::backend::try_allocate_service_id(
                octarium_api::BackendId::parse("bounded-composition").unwrap(),
            )
            .unwrap();
            dependencies.scoped_runtime(service)
        } else {
            dependencies.runtime()
        };
        assert_eq!(
            runtime
                .start(request(&session, directory.path()))
                .unwrap()
                .generation,
            41
        );
        let prefix = runtime
            .bounded_poll()
            .expect("supported bounded port")
            .poll(2);
        assert_eq!(prefix, original[..4].to_vec());
        let zero = runtime
            .bounded_poll()
            .expect("reacquired bounded port")
            .poll(0);
        assert!(zero.is_empty(), "zero poll leaves the sequence untouched");
        let rest = runtime.poll();
        let combined: Vec<_> = prefix.into_iter().chain(zero).chain(rest).collect();
        assert_eq!(
            combined, original,
            "bounded prefix plus ordinary poll preserves every envelope and observation"
        );
        assert_eq!(trace.lock().unwrap().ordinary_polls, 1);
    }
}

#[test]
fn boxed_adapter_forwards_explicit_status_rather_than_output_shape() {
    let session = SessionId::new("boxed-status");
    let trace = Arc::new(Mutex::new(Trace::new(true, 2, advisories(&session, 41))));
    trace.lock().unwrap().drained = true;
    let constructions = Arc::new(Mutex::new(0));
    let mut runtime = dependencies(&trace, &constructions).runtime();

    let batch = runtime
        .bounded_poll()
        .expect("supported bounded port")
        .poll_with_status(1);
    assert_eq!(batch.envelopes.len(), 2);
    assert!(batch.drained, "true status crosses the boxed adapter");

    trace.lock().unwrap().drained = false;
    let batch = runtime
        .bounded_poll()
        .expect("supported bounded port")
        .poll_with_status(1);
    assert_eq!(batch.envelopes.len(), 2);
    assert!(
        !batch.drained,
        "a nonempty batch does not imply exhaustion proof"
    );
}
