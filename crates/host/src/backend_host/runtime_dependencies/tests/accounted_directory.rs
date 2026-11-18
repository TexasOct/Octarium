//! The accounted directory admits its single-generation source, then refuses a
//! mixed-generation poll before either child source is consumed.

use std::{
    collections::VecDeque,
    num::NonZeroUsize,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use octarium_agent_protocol::{
    AccountedPoll, AccountedPollBatch, AgentCommandError, AgentDiagnostic, AgentEnvelope,
    AgentEvent, AgentFactory, AgentKey, AgentLaunchRequest, AgentObservation, AgentRegistration,
    AgentRegistry, AgentRuntimeHost, AgentStartError, AgentStartResult, AgentStatus,
    AgentStopOutcome, BoundedPoll, BoundedPollBatch, ExtensionReply, Receipt, SessionIntent,
};
use octarium_agents::test_support::{Fake, Trace, fixture};
use octarium_api::ServiceId;
use octarium_domain::{RuntimeState, SessionSummary};

use super::*;
use crate::{
    domain::SessionId,
    sessions::service::{BoundedPollFailure, RuntimeService, WorkerJob, WorkerSpawner},
};

type JobQueue = Arc<Mutex<VecDeque<WorkerJob>>>;

/// Every synthetic envelope charges this many source bytes.
const CHARGE: usize = 5;

/// One child source and the independent observations made against it.
#[derive(Default)]
struct Source {
    builds: usize,
    starts: usize,
    ordinary_calls: usize,
    count_calls: usize,
    accounted_args: Vec<(usize, usize)>,
    queue: VecDeque<AgentEnvelope>,
}

#[derive(Debug, Default, Clone, PartialEq)]
struct Snapshot {
    builds: usize,
    starts: usize,
    ordinary_calls: usize,
    count_calls: usize,
    accounted_args: Vec<(usize, usize)>,
    queue: Vec<AgentEnvelope>,
}

fn snapshot(source: &Arc<Mutex<Source>>) -> Snapshot {
    let source = source.lock().expect("source queue");
    Snapshot {
        builds: source.builds,
        starts: source.starts,
        ordinary_calls: source.ordinary_calls,
        count_calls: source.count_calls,
        accounted_args: source.accounted_args.clone(),
        queue: source.queue.iter().cloned().collect(),
    }
}

fn enqueue(source: &Arc<Mutex<Source>>, envelope: AgentEnvelope) {
    source
        .lock()
        .expect("source queue")
        .queue
        .push_back(envelope);
}

fn take_records(source: &mut Source, max_records: usize) -> Vec<AgentEnvelope> {
    let take = max_records.min(source.queue.len());
    source.queue.drain(..take).collect()
}

fn envelope(session: &SessionId, generation: u64, code: &str) -> AgentEnvelope {
    AgentEnvelope {
        session_id: session.clone(),
        generation,
        observation: AgentObservation::synthetic(),
        kind: AgentEvent::Diagnostic(AgentDiagnostic::Advisory {
            code: code.into(),
            detail: String::new(),
        }),
    }
}

fn summary(id: &SessionId, workspace_root: PathBuf) -> SessionSummary {
    SessionSummary {
        id: id.clone(),
        session_file: None,
        workspace_root,
        name: None,
        name_display: None,
        first_message: None,
        last_activity: 0,
        runtime_state: RuntimeState::Dormant,
        unread_activity: false,
    }
}

fn run_one(jobs: &JobQueue) -> bool {
    let job = jobs.lock().expect("job queue").pop_front();
    match job {
        Some(job) => {
            job();
            true
        }
        None => false,
    }
}

#[derive(Clone)]
struct Factory {
    source: Arc<Mutex<Source>>,
    generation: u64,
    accounted: bool,
}

struct Host {
    spec: Factory,
    running: Option<SessionId>,
}

impl AgentFactory for Factory {
    fn host(&self) -> Box<dyn AgentRuntimeHost> {
        self.source.lock().expect("source queue").builds += 1;
        Box::new(Host {
            spec: self.clone(),
            running: None,
        })
    }
}

impl AgentRuntimeHost for Host {
    fn status(&self, session: &SessionId) -> AgentStatus {
        if self
            .running
            .as_ref()
            .is_some_and(|running| running == session)
        {
            AgentStatus::Running {
                generation: self.spec.generation,
            }
        } else {
            AgentStatus::NotRunning
        }
    }

    fn start(&mut self, request: AgentLaunchRequest) -> Result<AgentStartResult, AgentStartError> {
        self.spec.source.lock().expect("source queue").starts += 1;
        self.running = Some(request.session.clone());
        Ok(AgentStartResult::new(
            self.spec.generation,
            crate::test_support::native_identity(&request),
        ))
    }

    fn send(
        &mut self,
        _session: &SessionId,
        _intent: SessionIntent,
    ) -> Result<Receipt, AgentCommandError> {
        unreachable!("the accounted directory scenario issues no command")
    }

    fn extension_response_typed(
        &mut self,
        _session: &SessionId,
        _reply: ExtensionReply,
    ) -> Result<(), AgentCommandError> {
        unreachable!("the accounted directory scenario issues no extension reply")
    }

    fn stop(&mut self, session: &SessionId, _timeout: Duration) -> AgentStopOutcome {
        self.running = None;
        AgentStopOutcome::NotRunning {
            session_id: session.clone(),
        }
    }

    fn poll(&mut self) -> Vec<AgentEnvelope> {
        let mut source = self.spec.source.lock().expect("source queue");
        source.ordinary_calls += 1;
        source.queue.drain(..).collect()
    }

    fn bounded_poll(&mut self) -> Option<&mut dyn BoundedPoll> {
        Some(self)
    }

    fn accounted_poll(&mut self) -> Option<&mut dyn AccountedPoll> {
        if self.spec.accounted {
            Some(self)
        } else {
            None
        }
    }
}

impl BoundedPoll for Host {
    fn max_envelopes_per_record(&self) -> usize {
        1
    }

    fn poll(&mut self, max_records: usize) -> Vec<AgentEnvelope> {
        self.poll_with_status(max_records).envelopes
    }

    fn poll_with_status(&mut self, max_records: usize) -> BoundedPollBatch {
        if max_records == 0 {
            return BoundedPollBatch::default();
        }
        let mut source = self.spec.source.lock().expect("source queue");
        source.count_calls += 1;
        let envelopes = take_records(&mut source, max_records);
        BoundedPollBatch {
            envelopes,
            drained: source.queue.is_empty(),
        }
    }
}

impl AccountedPoll for Host {
    fn max_envelopes_per_record(&self) -> usize {
        1
    }

    fn poll_accounted(
        &mut self,
        max_records: usize,
        max_source_bytes: usize,
    ) -> AccountedPollBatch {
        let mut source = self.spec.source.lock().expect("source queue");
        source.accounted_args.push((max_records, max_source_bytes));
        if max_records == 0 || max_source_bytes == 0 {
            return AccountedPollBatch::default();
        }
        let take = max_records
            .min(max_source_bytes / CHARGE)
            .min(source.queue.len());
        let envelopes = source.queue.drain(..take).collect();
        AccountedPollBatch {
            envelopes,
            examined_records: take,
            examined_source_bytes: take * CHARGE,
            drained: source.queue.is_empty(),
            contract_violation: false,
            refused_head_source_bytes: None,
        }
    }
}

#[test]
fn an_accounted_directory_refuses_a_mixed_generation_without_consuming_either_queue() {
    for reserved in [false, true] {
        scenario(reserved);
    }
}

fn scenario(reserved: bool) {
    let f = fixture();
    let first = SessionId::new("accounted-directory-first");
    let second = SessionId::new("accounted-directory-second");
    let first_source = Arc::new(Mutex::new(Source::default()));
    let second_source = Arc::new(Mutex::new(Source::default()));
    let first_factory = Factory {
        source: Arc::clone(&first_source),
        generation: 41,
        accounted: true,
    };
    let second_factory = Factory {
        source: Arc::clone(&second_source),
        generation: 57,
        accounted: false,
    };
    let first_fake = Arc::new(Fake {
        key: "first",
        saved: vec![],
        trace: Arc::new(Trace::default()),
    });
    let second_fake = Arc::new(Fake {
        key: "second",
        saved: vec![],
        trace: Arc::new(Trace::default()),
    });
    let mut registry = AgentRegistry::new();
    registry
        .register(
            AgentRegistration::new(first_fake.clone(), Arc::new(first_factory))
                .with_catalog(first_fake),
        )
        .unwrap();
    registry
        .register(
            AgentRegistration::new(second_fake.clone(), Arc::new(second_factory))
                .with_catalog(second_fake),
        )
        .unwrap();

    let mut dependencies =
        RuntimeDependencies::from_registry(registry, AgentKey::new("first")).unwrap();
    if reserved {
        dependencies = dependencies
            .with_reservations(crate::backend_host::execution::ExecutionReservations::default());
    }
    let dependencies = dependencies.scope_agents(f.registry.clone(), f.workspace.clone(), None);
    let directory = dependencies.agent_directory().expect("scoped directory");
    directory.bind_selected(&first, Some("first")).unwrap();
    directory.bind_selected(&second, Some("second")).unwrap();

    let service_id = ServiceId {
        backend: f.workspace.backend.clone(),
        epoch: 7,
    };
    let jobs: JobQueue = Arc::new(Mutex::new(VecDeque::new()));
    let mut service = RuntimeService::with_runtime(
        service_id.clone(),
        dependencies.scoped_runtime(service_id.clone()),
        WorkerSpawner::queued(Arc::clone(&jobs)),
        f.root.join("sessions"),
    );
    service
        .enable_accounted_poll(
            NonZeroUsize::new(4).unwrap(),
            NonZeroUsize::new(2).unwrap(),
            NonZeroUsize::new(64).unwrap(),
        )
        .unwrap();
    service
        .open(f.workspace.clone(), summary(&first, f.root.clone()))
        .unwrap();
    service
        .open(f.workspace.clone(), summary(&second, f.root.clone()))
        .unwrap();

    // One generation is admitted exactly once at the original allowances.
    service.ensure_runtime(&first, Default::default()).unwrap();
    assert!(run_one(&jobs), "reserved={reserved}: first start is queued");
    let first_sentinel = envelope(&first, 41, "first-sentinel");
    enqueue(&first_source, first_sentinel.clone());
    let scheduled = service.drain(Duration::ZERO);
    assert!(
        scheduled.poll_scheduled,
        "reserved={reserved}: the first start marks the accounted poll ready"
    );
    assert_eq!(jobs.lock().expect("job queue").len(), 1);
    assert!(run_one(&jobs));
    let admitted = service.drain(Duration::ZERO);
    assert!(admitted.received_events, "reserved={reserved}");
    assert_eq!(admitted.processed, 1, "reserved={reserved}");
    assert_eq!(admitted.deferred, 0, "reserved={reserved}");
    assert_eq!(
        service.test_retained_events().count(),
        1,
        "reserved={reserved}"
    );
    assert_eq!(service.bounded_poll_failure(), None);
    assert_eq!(service.take_events(), vec![first_sentinel]);
    assert_eq!(service.queued_events(), 0, "reserved={reserved}");
    let maintenance = service.drain(Duration::ZERO);
    assert!(!maintenance.poll_scheduled, "reserved={reserved}");
    assert!(jobs.lock().expect("job queue").is_empty());

    let first_baseline = snapshot(&first_source);
    let second_baseline = snapshot(&second_source);
    assert_eq!(first_baseline.builds, 1, "reserved={reserved}");
    assert_eq!(first_baseline.starts, 1, "reserved={reserved}");
    assert_eq!(first_baseline.ordinary_calls, 0, "reserved={reserved}");
    assert_eq!(first_baseline.count_calls, 0, "reserved={reserved}");
    assert_eq!(first_baseline.accounted_args, vec![(2, 64)]);
    assert!(first_baseline.queue.is_empty());
    assert_eq!(second_baseline.builds, 0, "reserved={reserved}");
    assert_eq!(second_baseline.starts, 0, "reserved={reserved}");
    assert_eq!(second_baseline.ordinary_calls, 0, "reserved={reserved}");
    assert_eq!(second_baseline.count_calls, 0, "reserved={reserved}");
    assert!(second_baseline.accounted_args.is_empty());
    assert!(second_baseline.queue.is_empty());

    // A second generation makes the directory source mixed; its poll must be
    // refused before either child queue can be touched.
    let first_a = envelope(&first, 41, "first-a");
    let first_b = envelope(&first, 41, "first-b");
    let second_a = envelope(&second, 57, "second-a");
    enqueue(&first_source, first_a.clone());
    enqueue(&first_source, first_b.clone());
    enqueue(&second_source, second_a.clone());
    service.ensure_runtime(&second, Default::default()).unwrap();
    assert!(
        run_one(&jobs),
        "reserved={reserved}: second start is queued"
    );
    assert_eq!(
        snapshot(&second_source).builds,
        1,
        "reserved={reserved}: the second host is built on its own start"
    );
    assert_eq!(snapshot(&second_source).starts, 1, "reserved={reserved}");
    assert!(service.receive_lifecycle(Duration::ZERO));
    let first_lease = service.lease(&first).expect("first lease");
    let second_lease = service.lease(&second).expect("second lease");
    assert_eq!(first_lease.generation, 41, "reserved={reserved}");
    assert_eq!(second_lease.generation, 57, "reserved={reserved}");
    assert!(jobs.lock().expect("job queue").is_empty());

    let scheduled = service.drain(Duration::ZERO);
    assert!(
        scheduled.poll_scheduled,
        "reserved={reserved}: the second start marks the mixed poll ready"
    );
    assert_eq!(jobs.lock().expect("job queue").len(), 1);
    assert!(run_one(&jobs));
    let refused = service.drain(Duration::ZERO);
    assert!(!refused.received_events, "reserved={reserved}");
    assert_eq!(refused.processed, 0, "reserved={reserved}");
    assert_eq!(refused.deferred, 0, "reserved={reserved}");
    assert!(!refused.poll_scheduled, "reserved={reserved}");
    assert_eq!(service.queued_events(), 0, "reserved={reserved}");
    assert_eq!(service.test_retained_events().count(), 0);
    assert_eq!(
        service.bounded_poll_failure(),
        Some(&BoundedPollFailure::Unsupported)
    );

    let first_after = snapshot(&first_source);
    assert_eq!(
        first_after.builds, first_baseline.builds,
        "reserved={reserved}"
    );
    assert_eq!(
        first_after.starts, first_baseline.starts,
        "reserved={reserved}"
    );
    assert_eq!(
        first_after.ordinary_calls, first_baseline.ordinary_calls,
        "reserved={reserved}"
    );
    assert_eq!(
        first_after.count_calls, first_baseline.count_calls,
        "reserved={reserved}"
    );
    assert_eq!(
        first_after.accounted_args, first_baseline.accounted_args,
        "reserved={reserved}: no second accounted execution"
    );
    assert_eq!(first_after.queue, vec![first_a, first_b]);
    let second_after = snapshot(&second_source);
    assert_eq!(
        second_after.builds,
        second_baseline.builds + 1,
        "reserved={reserved}"
    );
    assert_eq!(
        second_after.starts,
        second_baseline.starts + 1,
        "reserved={reserved}"
    );
    assert_eq!(
        second_after.ordinary_calls, second_baseline.ordinary_calls,
        "reserved={reserved}"
    );
    assert_eq!(
        second_after.count_calls, second_baseline.count_calls,
        "reserved={reserved}"
    );
    assert_eq!(
        second_after.accounted_args, second_baseline.accounted_args,
        "reserved={reserved}"
    );
    assert_eq!(second_after.queue, vec![second_a]);

    // The refusal is stable: no explicit or drained request can schedule work,
    // and neither lease, failure, queue nor fallback counter changes.
    for round in 0..3 {
        assert!(
            !service.request_poll(),
            "reserved={reserved}: the refusal blocks an explicit poll in round {round}"
        );
        assert!(
            jobs.lock().expect("job queue").is_empty(),
            "reserved={reserved}: round {round} queued a poll job"
        );
        let idle = service.drain(Duration::ZERO);
        assert!(
            !idle.poll_scheduled,
            "reserved={reserved}: round {round} scheduled a poll"
        );
        assert!(jobs.lock().expect("job queue").is_empty());
        assert_eq!(
            service.bounded_poll_failure(),
            Some(&BoundedPollFailure::Unsupported)
        );
        assert_eq!(service.lease(&first), Some(first_lease.clone()));
        assert_eq!(service.lease(&second), Some(second_lease.clone()));
        assert_eq!(service.test_retained_events().count(), 0);
    }
    assert_eq!(snapshot(&first_source), first_after, "reserved={reserved}");
    assert_eq!(
        snapshot(&second_source),
        second_after,
        "reserved={reserved}"
    );
}
