//! Bounded forwarding across lazily started child hosts.
//!
//! Every child is a deterministic in-memory queue. Child record groups are
//! atomic, so quota accounting can be asserted exactly without a provider.
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use octarium_agent_protocol::{
    AgentCapabilities, AgentCatalog, AgentCatalogError, AgentEnvelope, AgentEvent, AgentFactory,
    AgentIdentity, AgentKey, AgentLaunchRequest, AgentProfile, AgentRegistration, AgentRuntimeHost,
    AgentStartError, AgentStartResult, AgentStatus, AgentStopOutcome, BoundedPoll,
    BoundedPollBatch, CapturedHistory, ExtensionReply, ModelCatalog, NativeSessionIdentity,
    NativeSessionRef, ObservationOrigin, Receipt, SavedOpening, SavedSession, SessionIntent,
    observation::ObservationProducer,
};
use octarium_domain::SessionId;

use crate::{
    AgentDirectory,
    test_support::{Fixture, fixture},
};

#[derive(Clone)]
struct Record {
    envelopes: Vec<AgentEnvelope>,
}

#[derive(Default)]
struct Trace {
    factories: AtomicUsize,
    bounded: Mutex<Vec<(String, usize)>>,
    statuses: Mutex<VecDeque<bool>>,
    ordinary: Mutex<Vec<String>>,
}

#[derive(Clone)]
struct FakeAgent {
    key: &'static str,
    supported: bool,
    multiplier: usize,
    records: Vec<Record>,
    trace: Arc<Trace>,
}

impl AgentProfile for FakeAgent {
    fn identity(&self) -> AgentIdentity {
        AgentIdentity {
            key: AgentKey::new(self.key),
            display_name: self.key.into(),
            version: Default::default(),
        }
    }

    fn capabilities(&self) -> AgentCapabilities {
        AgentCapabilities::none()
    }
}

impl AgentFactory for FakeAgent {
    fn host(&self) -> Box<dyn AgentRuntimeHost> {
        self.trace.factories.fetch_add(1, Ordering::SeqCst);
        Box::new(ScriptedHost {
            key: self.key,
            supported: self.supported,
            multiplier: self.multiplier,
            records: self.records.iter().cloned().collect(),
            trace: self.trace.clone(),
        })
    }
}

impl AgentCatalog for FakeAgent {
    fn storage_root(&self, workspace: &Path) -> Result<PathBuf, AgentCatalogError> {
        Ok(workspace.join(self.key))
    }

    fn saved_sessions(&self, _: &Path, _: &Path) -> Result<Vec<SavedSession>, AgentCatalogError> {
        Ok(Vec::new())
    }

    fn open_saved(
        &self,
        _: &Path,
        _: &SessionId,
        _: &NativeSessionRef,
    ) -> Result<SavedOpening, AgentCatalogError> {
        Err(AgentCatalogError::Unsupported)
    }

    fn model_catalog(&self, _: &Path) -> Result<ModelCatalog, AgentCatalogError> {
        Ok(ModelCatalog::default())
    }

    fn read_captured(
        &self,
        _: &Path,
        _: &SessionId,
        _: &NativeSessionRef,
        _: &[u8],
    ) -> Result<CapturedHistory, AgentCatalogError> {
        Err(AgentCatalogError::Unsupported)
    }
}

struct ScriptedHost {
    key: &'static str,
    supported: bool,
    multiplier: usize,
    records: VecDeque<Record>,
    trace: Arc<Trace>,
}

impl AgentRuntimeHost for ScriptedHost {
    fn status(&self, _: &SessionId) -> AgentStatus {
        AgentStatus::NotRunning
    }

    fn start(&mut self, request: AgentLaunchRequest) -> Result<AgentStartResult, AgentStartError> {
        Ok(AgentStartResult::new(
            1,
            NativeSessionIdentity::new(
                request.session.clone(),
                NativeSessionRef::opaque(self.key, &request.session.0),
            ),
        ))
    }

    fn send(
        &mut self,
        _: &SessionId,
        _: SessionIntent,
    ) -> Result<Receipt, octarium_agent_protocol::AgentCommandError> {
        Ok(Receipt::new(self.key))
    }

    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: ExtensionReply,
    ) -> Result<(), octarium_agent_protocol::AgentCommandError> {
        Ok(())
    }

    fn stop(&mut self, id: &SessionId, _: std::time::Duration) -> AgentStopOutcome {
        AgentStopOutcome::NotRunning {
            session_id: id.clone(),
        }
    }

    fn poll(&mut self) -> Vec<AgentEnvelope> {
        self.trace.ordinary.lock().unwrap().push(self.key.into());
        self.records
            .drain(..)
            .flat_map(|record| record.envelopes)
            .collect()
    }

    fn bounded_poll(&mut self) -> Option<&mut dyn BoundedPoll> {
        if self.supported { Some(self) } else { None }
    }
}

impl ScriptedHost {
    fn drain_records(&mut self, max_records: usize) -> Vec<AgentEnvelope> {
        let mut envelopes = Vec::new();
        for _ in 0..max_records {
            let Some(record) = self.records.pop_front() else {
                break;
            };
            envelopes.extend(record.envelopes);
        }
        envelopes
    }
}

impl BoundedPoll for ScriptedHost {
    fn max_envelopes_per_record(&self) -> usize {
        self.multiplier
    }

    fn poll(&mut self, max_records: usize) -> Vec<AgentEnvelope> {
        self.trace
            .bounded
            .lock()
            .unwrap()
            .push((self.key.into(), max_records));
        self.drain_records(max_records)
    }

    fn poll_with_status(&mut self, max_records: usize) -> BoundedPollBatch {
        if max_records == 0 {
            return BoundedPollBatch::default();
        }
        self.trace
            .bounded
            .lock()
            .unwrap()
            .push((self.key.into(), max_records));
        let explicit = self.trace.statuses.lock().unwrap().pop_front();
        let envelopes = self.drain_records(max_records);
        BoundedPollBatch {
            envelopes,
            drained: explicit.unwrap_or_else(|| self.records.is_empty()),
        }
    }
}

fn registry(agents: Vec<FakeAgent>) -> octarium_agent_protocol::AgentRegistry {
    let mut registry = octarium_agent_protocol::AgentRegistry::new();
    for agent in agents {
        let agent = Arc::new(agent);
        registry
            .register(AgentRegistration::new(agent.clone(), agent.clone()).with_catalog(agent))
            .unwrap();
    }
    registry
}

fn build_directory(f: &Fixture, agents: Vec<FakeAgent>) -> AgentDirectory {
    AgentDirectory::new(registry(agents), AgentKey::new("alpha"))
        .unwrap()
        .scoped(f.registry.clone(), f.workspace.clone())
}

fn single(
    producer: &ObservationProducer,
    session: &SessionId,
    generation: u64,
    text: &str,
) -> (Record, AgentEnvelope) {
    let envelope = AgentEnvelope {
        session_id: session.clone(),
        generation,
        observation: producer.observe(ObservationOrigin::Synthetic),
        kind: AgentEvent::Stderr(text.into()),
    };
    (
        Record {
            envelopes: vec![envelope.clone()],
        },
        envelope,
    )
}

fn pair(
    producer: &ObservationProducer,
    session: &SessionId,
    generation: u64,
    first: &str,
    second: &str,
) -> (Record, [AgentEnvelope; 2]) {
    let observation = producer.observe(ObservationOrigin::Synthetic);
    let first = AgentEnvelope {
        session_id: session.clone(),
        generation,
        observation: observation.clone(),
        kind: AgentEvent::Stderr(first.into()),
    };
    let second = AgentEnvelope {
        session_id: session.clone(),
        generation,
        observation,
        kind: AgentEvent::Stderr(second.into()),
    };
    (
        Record {
            envelopes: vec![first.clone(), second.clone()],
        },
        [first, second],
    )
}

fn start(
    host: &mut Box<dyn AgentRuntimeHost>,
    directory: &AgentDirectory,
    f: &Fixture,
    session: &SessionId,
    key: &str,
) {
    directory.bind_selected(session, Some(key)).unwrap();
    host.start(AgentLaunchRequest::new(session.clone(), f.root.clone()))
        .unwrap();
}

fn bounded(host: &mut Box<dyn AgentRuntimeHost>, quota: usize) -> Vec<AgentEnvelope> {
    host.bounded_poll()
        .expect("supported bounded port")
        .poll(quota)
}

fn bounded_calls(trace: &Trace) -> Vec<(String, usize)> {
    trace.bounded.lock().unwrap().clone()
}

fn ordinary_calls(trace: &Trace) -> Vec<String> {
    trace.ordinary.lock().unwrap().clone()
}

#[test]
fn empty_directory_supports_default_multiplier_without_constructing_hosts() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let directory = build_directory(
        &f,
        vec![FakeAgent {
            key: "alpha",
            supported: false,
            multiplier: 1,
            records: Vec::new(),
            trace: trace.clone(),
        }],
    );
    let mut host = directory.host();
    {
        let port = host.bounded_poll().expect("empty directory is supported");
        assert_eq!(port.max_envelopes_per_record(), 1);
        assert!(port.poll(0).is_empty());
        assert!(port.poll(4).is_empty());
    }
    assert_eq!(trace.factories.load(Ordering::SeqCst), 0);
    assert!(bounded_calls(&trace).is_empty());
    assert!(ordinary_calls(&trace).is_empty());

    let producer = ObservationProducer::default();
    let session = SessionId::new("alpha-session");
    let (record, envelope) = single(&producer, &session, 3, "alpha-1");
    let directory = build_directory(
        &f,
        vec![FakeAgent {
            key: "alpha",
            supported: false,
            multiplier: 1,
            records: vec![record],
            trace: trace.clone(),
        }],
    );
    let mut host = directory.host();
    start(&mut host, &directory, &f, &session, "alpha");
    assert_eq!(trace.factories.load(Ordering::SeqCst), 1);
    assert!(
        host.bounded_poll().is_none(),
        "an unsupported child makes the multiplexer unsupported"
    );
    assert!(bounded_calls(&trace).is_empty());
    assert!(
        ordinary_calls(&trace).is_empty(),
        "probing for bounded support must not drain the legacy poll"
    );
    assert_eq!(host.poll(), vec![envelope]);
}

#[test]
fn quotas_rotate_across_children_without_splitting_groups_or_redistributing() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let producer = ObservationProducer::default();
    let alpha_session = SessionId::new("alpha-session");
    let beta_session = SessionId::new("beta-session");

    let mut alpha_expected = Vec::new();
    let mut alpha_records = Vec::new();
    for (index, _) in (1..=5).enumerate() {
        let (record, envelope) = single(
            &producer,
            &alpha_session,
            7,
            &format!("alpha-{}", index + 1),
        );
        alpha_records.push(record);
        alpha_expected.push(envelope);
    }
    let (group, group_envelopes) = pair(&producer, &beta_session, 9, "beta-1a", "beta-1b");
    let mut beta_records = vec![group];
    let mut beta_expected = group_envelopes.to_vec();
    for index in 2..=5 {
        let (record, envelope) = single(&producer, &beta_session, 9, &format!("beta-{index}"));
        beta_records.push(record);
        beta_expected.push(envelope);
    }

    let directory = build_directory(
        &f,
        vec![
            FakeAgent {
                key: "alpha",
                supported: true,
                multiplier: 1,
                records: alpha_records,
                trace: trace.clone(),
            },
            FakeAgent {
                key: "beta",
                supported: true,
                multiplier: 2,
                records: beta_records,
                trace: trace.clone(),
            },
        ],
    );
    let mut host = directory.host();
    start(&mut host, &directory, &f, &alpha_session, "alpha");
    start(&mut host, &directory, &f, &beta_session, "beta");
    assert_eq!(
        host.bounded_poll()
            .expect("both children support bounded polling")
            .max_envelopes_per_record(),
        2,
        "the bound is the conservative maximum across children"
    );

    let first = bounded(&mut host, 1);
    assert_eq!(first, vec![alpha_expected[0].clone()]);
    let second = bounded(&mut host, 1);
    assert_eq!(
        second,
        group_envelopes.to_vec(),
        "the two-envelope group is returned whole"
    );
    let third = bounded(&mut host, 1);
    assert_eq!(third, vec![alpha_expected[1].clone()]);
    let fourth = bounded(&mut host, 1);
    assert_eq!(fourth, vec![beta_expected[2].clone()]);

    let before_zero = bounded_calls(&trace);
    {
        let port = host.bounded_poll().expect("still supported");
        assert!(port.poll(0).is_empty());
    }
    assert_eq!(
        bounded_calls(&trace),
        before_zero,
        "poll(0) reaches no child"
    );
    assert!(ordinary_calls(&trace).is_empty());

    let fifth = bounded(&mut host, 3);
    assert_eq!(
        fifth,
        vec![
            alpha_expected[2].clone(),
            alpha_expected[3].clone(),
            beta_expected[3].clone(),
        ]
    );
    assert!(fifth.len() <= 3 * 2);
    let sixth = bounded(&mut host, 3);
    assert_eq!(
        sixth,
        vec![
            beta_expected[4].clone(),
            beta_expected[5].clone(),
            alpha_expected[4].clone(),
        ],
        "the next call gives the extra quota to the opposite child"
    );
    assert!(sixth.len() <= 3 * 2);

    assert_eq!(
        bounded_calls(&trace),
        vec![
            ("alpha".into(), 1),
            ("beta".into(), 1),
            ("alpha".into(), 1),
            ("beta".into(), 1),
            ("alpha".into(), 2),
            ("beta".into(), 1),
            ("beta".into(), 2),
            ("alpha".into(), 1),
        ],
        "positive quotas are predetermined and exact"
    );
    let delivered: Vec<_> = [first, second, third, fourth, fifth, sixth]
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(
        delivered,
        vec![
            alpha_expected[0].clone(),
            group_envelopes[0].clone(),
            group_envelopes[1].clone(),
            alpha_expected[1].clone(),
            beta_expected[2].clone(),
            alpha_expected[2].clone(),
            alpha_expected[3].clone(),
            beta_expected[3].clone(),
            beta_expected[4].clone(),
            beta_expected[5].clone(),
            alpha_expected[4].clone(),
        ],
        "each child stays FIFO and every envelope is delivered exactly once"
    );
}

#[test]
fn stale_only_allowance_consumes_quota_without_polling_the_next_child() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let producer = ObservationProducer::default();
    let alpha_session = SessionId::new("alpha-session");
    let beta_session = SessionId::new("beta-session");
    let (second, second_envelope) = single(&producer, &alpha_session, 4, "alpha-2");
    let (other, other_envelope) = single(&producer, &beta_session, 4, "beta-1");
    let directory = build_directory(
        &f,
        vec![
            FakeAgent {
                key: "alpha",
                supported: true,
                multiplier: 1,
                records: vec![
                    Record {
                        envelopes: Vec::new(),
                    },
                    second,
                ],
                trace: trace.clone(),
            },
            FakeAgent {
                key: "beta",
                supported: true,
                multiplier: 1,
                records: vec![other],
                trace: trace.clone(),
            },
        ],
    );
    let mut host = directory.host();
    start(&mut host, &directory, &f, &alpha_session, "alpha");
    start(&mut host, &directory, &f, &beta_session, "beta");

    assert!(
        bounded(&mut host, 1).is_empty(),
        "a stale record consumes the whole allowance"
    );
    assert_eq!(
        bounded_calls(&trace),
        vec![("alpha".into(), 1)],
        "the unused envelope budget is never redistributed to beta"
    );

    assert_eq!(bounded(&mut host, 1), vec![other_envelope]);
    assert_eq!(
        bounded_calls(&trace),
        vec![("alpha".into(), 1), ("beta".into(), 1)],
        "the cursor reaches the other child on the next call"
    );

    assert_eq!(
        bounded(&mut host, 1),
        vec![second_envelope],
        "the stale allowance is not refunded or replayed"
    );
    assert!(ordinary_calls(&trace).is_empty());
}

fn assert_drained_by_session(
    drained: &[AgentEnvelope],
    session: &SessionId,
    expected: &[AgentEnvelope],
) {
    let actual: Vec<_> = drained
        .iter()
        .filter(|envelope| &envelope.session_id == session)
        .cloned()
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn any_unsupported_child_refuses_before_draining_any_child() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let producer = ObservationProducer::default();
    let alpha_session = SessionId::new("alpha-session");
    let beta_session = SessionId::new("beta-session");
    let (alpha_record, alpha_envelope) = single(&producer, &alpha_session, 2, "alpha-1");
    let (beta_first, beta_first_envelope) = single(&producer, &beta_session, 2, "beta-1");
    let (beta_second, beta_second_envelope) = single(&producer, &beta_session, 2, "beta-2");
    let directory = build_directory(
        &f,
        vec![
            FakeAgent {
                key: "alpha",
                supported: true,
                multiplier: 1,
                records: vec![alpha_record],
                trace: trace.clone(),
            },
            FakeAgent {
                key: "beta",
                supported: false,
                multiplier: 1,
                records: vec![beta_first, beta_second],
                trace: trace.clone(),
            },
        ],
    );
    let mut host = directory.host();
    start(&mut host, &directory, &f, &alpha_session, "alpha");
    start(&mut host, &directory, &f, &beta_session, "beta");

    assert!(host.bounded_poll().is_none());
    assert!(bounded_calls(&trace).is_empty());
    assert!(
        ordinary_calls(&trace).is_empty(),
        "refusal happens before either bounded or legacy drain"
    );

    let drained = host.poll();
    assert_drained_by_session(&drained, &alpha_session, &[alpha_envelope]);
    assert_drained_by_session(
        &drained,
        &beta_session,
        &[beta_first_envelope, beta_second_envelope],
    );
}

#[test]
fn zero_child_multiplier_is_unsupported_before_any_drain() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let producer = ObservationProducer::default();
    let alpha_session = SessionId::new("alpha-session");
    let gamma_session = SessionId::new("gamma-session");
    let (alpha_record, alpha_envelope) = single(&producer, &alpha_session, 5, "alpha-1");
    let (gamma_record, gamma_envelope) = single(&producer, &gamma_session, 5, "gamma-1");
    let directory = build_directory(
        &f,
        vec![
            FakeAgent {
                key: "alpha",
                supported: true,
                multiplier: 1,
                records: vec![alpha_record],
                trace: trace.clone(),
            },
            FakeAgent {
                key: "gamma",
                supported: true,
                multiplier: 0,
                records: vec![gamma_record],
                trace: trace.clone(),
            },
        ],
    );
    let mut host = directory.host();
    start(&mut host, &directory, &f, &alpha_session, "alpha");
    start(&mut host, &directory, &f, &gamma_session, "gamma");

    assert!(
        host.bounded_poll().is_none(),
        "a zero envelope bound cannot forward a positive source quota"
    );
    assert!(bounded_calls(&trace).is_empty());
    assert!(ordinary_calls(&trace).is_empty());

    let drained = host.poll();
    assert_drained_by_session(&drained, &alpha_session, &[alpha_envelope]);
    assert_drained_by_session(&drained, &gamma_session, &[gamma_envelope]);
}

#[test]
fn accessors_recapture_multiplier_and_availability_without_factory_effects() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let alpha_session = SessionId::new("alpha-session");
    let beta_session = SessionId::new("beta-session");
    let gamma_session = SessionId::new("gamma-session");
    let directory = build_directory(
        &f,
        vec![
            FakeAgent {
                key: "alpha",
                supported: true,
                multiplier: 1,
                records: Vec::new(),
                trace: trace.clone(),
            },
            FakeAgent {
                key: "beta",
                supported: true,
                multiplier: 2,
                records: Vec::new(),
                trace: trace.clone(),
            },
            FakeAgent {
                key: "gamma",
                supported: false,
                multiplier: 1,
                records: Vec::new(),
                trace: trace.clone(),
            },
        ],
    );
    let mut host = directory.host();
    start(&mut host, &directory, &f, &alpha_session, "alpha");
    {
        let port = host.bounded_poll().expect("one supported child");
        assert_eq!(port.max_envelopes_per_record(), 1);
        assert!(port.poll(0).is_empty());
    }
    assert_eq!(trace.factories.load(Ordering::SeqCst), 1);

    start(&mut host, &directory, &f, &beta_session, "beta");
    {
        let port = host.bounded_poll().expect("two supported children");
        assert_eq!(
            port.max_envelopes_per_record(),
            2,
            "a lifecycle addition changes the captured maximum"
        );
    }
    assert_eq!(trace.factories.load(Ordering::SeqCst), 2);

    start(&mut host, &directory, &f, &gamma_session, "gamma");
    assert!(
        host.bounded_poll().is_none(),
        "starting an unsupported child invalidates the available port"
    );
    assert_eq!(
        trace.factories.load(Ordering::SeqCst),
        3,
        "only lifecycle starts construct hosts"
    );
    assert!(bounded_calls(&trace).is_empty());
    assert!(ordinary_calls(&trace).is_empty());
}

#[test]
fn bounded_prefix_and_ordinary_drain_preserve_per_child_record_order() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let producer = ObservationProducer::default();
    let alpha_session = SessionId::new("alpha-session");
    let beta_session = SessionId::new("beta-session");

    let (alpha_first, alpha_first_envelope) = single(&producer, &alpha_session, 6, "alpha-1");
    let (alpha_second, alpha_second_envelope) = single(&producer, &alpha_session, 6, "alpha-2");
    let (alpha_third, alpha_third_envelope) = single(&producer, &alpha_session, 6, "alpha-3");
    let (beta_first, beta_first_envelope) = single(&producer, &beta_session, 6, "beta-1");
    let (beta_group, beta_group_envelopes) =
        pair(&producer, &beta_session, 6, "beta-2a", "beta-2b");
    let (beta_third, beta_third_envelope) = single(&producer, &beta_session, 6, "beta-3");
    let directory = build_directory(
        &f,
        vec![
            FakeAgent {
                key: "alpha",
                supported: true,
                multiplier: 1,
                records: vec![alpha_first, alpha_second, alpha_third],
                trace: trace.clone(),
            },
            FakeAgent {
                key: "beta",
                supported: true,
                multiplier: 2,
                records: vec![beta_first, beta_group, beta_third],
                trace: trace.clone(),
            },
        ],
    );
    let mut host = directory.host();
    start(&mut host, &directory, &f, &alpha_session, "alpha");
    start(&mut host, &directory, &f, &beta_session, "beta");

    let prefix = bounded(&mut host, 1);
    assert_eq!(prefix, vec![alpha_first_envelope.clone()]);
    let drained = host.poll();

    assert_drained_by_session(
        &[prefix.clone(), drained.clone()].concat(),
        &alpha_session,
        &[
            alpha_first_envelope,
            alpha_second_envelope,
            alpha_third_envelope,
        ],
    );
    let mut beta_expected = vec![beta_first_envelope];
    beta_expected.extend(beta_group_envelopes);
    beta_expected.push(beta_third_envelope);
    assert_drained_by_session(&drained, &beta_session, &beta_expected);
}

fn status(host: &mut Box<dyn AgentRuntimeHost>, quota: usize) -> BoundedPollBatch {
    host.bounded_poll()
        .expect("supported bounded port")
        .poll_with_status(quota)
}

#[test]
fn status_requires_every_positive_child_to_observe_exhaustion() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let alpha_session = SessionId::new("alpha-status");
    let beta_session = SessionId::new("beta-status");
    let directory = build_directory(
        &f,
        vec![
            FakeAgent {
                key: "alpha",
                supported: true,
                multiplier: 1,
                records: Vec::new(),
                trace: trace.clone(),
            },
            FakeAgent {
                key: "beta",
                supported: true,
                multiplier: 1,
                records: Vec::new(),
                trace: trace.clone(),
            },
        ],
    );
    let mut host = directory.host();
    start(&mut host, &directory, &f, &alpha_session, "alpha");
    start(&mut host, &directory, &f, &beta_session, "beta");

    let zero = status(&mut host, 0);
    assert!(zero.envelopes.is_empty());
    assert!(!zero.drained);
    assert!(bounded_calls(&trace).is_empty(), "zero reaches no child");

    assert!(
        status(&mut host, 2).drained,
        "both positive children drained"
    );
    trace.statuses.lock().unwrap().push_back(false);
    let explicit_false = status(&mut host, 2);
    assert!(explicit_false.envelopes.is_empty());
    assert!(
        !explicit_false.drained,
        "one child's explicit false wins even with empty output"
    );
}

#[test]
fn status_rejects_unqueried_children_and_does_not_cache_prior_proof() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let alpha_session = SessionId::new("alpha-quota");
    let beta_session = SessionId::new("beta-quota");
    let directory = build_directory(
        &f,
        vec![
            FakeAgent {
                key: "alpha",
                supported: true,
                multiplier: 1,
                records: Vec::new(),
                trace: trace.clone(),
            },
            FakeAgent {
                key: "beta",
                supported: true,
                multiplier: 1,
                records: Vec::new(),
                trace: trace.clone(),
            },
        ],
    );
    let mut host = directory.host();
    start(&mut host, &directory, &f, &alpha_session, "alpha");
    start(&mut host, &directory, &f, &beta_session, "beta");

    assert!(
        !status(&mut host, 1).drained,
        "an allowance that leaves a child unqueried cannot prove exhaustion"
    );
    assert!(
        status(&mut host, 2).drained,
        "the proof comes from this call, not the previous one"
    );
}

#[test]
fn status_positive_empty_directory_proves_exhaustion_without_hosts() {
    let f = fixture();
    let trace = Arc::new(Trace::default());
    let directory = build_directory(
        &f,
        vec![FakeAgent {
            key: "alpha",
            supported: false,
            multiplier: 1,
            records: Vec::new(),
            trace: trace.clone(),
        }],
    );
    let mut host = directory.host();
    assert!(status(&mut host, 3).drained);
    let zero = status(&mut host, 0);
    assert!(zero.envelopes.is_empty());
    assert!(!zero.drained);
    assert_eq!(trace.factories.load(Ordering::SeqCst), 0);
    assert!(bounded_calls(&trace).is_empty());
    assert!(ordinary_calls(&trace).is_empty());
}
