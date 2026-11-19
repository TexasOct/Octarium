//! Production wrapper composition around a recording boundary. Injected inner
//! barrier answers establish forwarding, not native reader/reap acceptance.
//! Stage3 supervisor controls separately exercise the actual bounded sender,
//! reader thread, refcounts, old generation and join/drain implementation.
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Mutex,
};

use super::*;

mod accounted_directory;
#[cfg(unix)]
mod accounted_process;
mod bounded_poll;
mod cleanup;
use crate::pi::{
    process::{RuntimeEvent, RuntimeEventKind},
    protocol::decode_record,
};

#[derive(Default)]
struct Trace {
    generation: Option<u64>,
    starts: u64,
    issued: u64,
    pins: HashMap<(SessionId, u64), usize>,
    barriers: HashSet<(SessionId, u64)>,
    queries: Vec<(SessionId, u64)>,
    releases: Vec<(SessionId, u64)>,
    reservations: Vec<(SessionId, u64)>,
    effects: Vec<(SessionId, u64, String)>,
    frames: VecDeque<RuntimeEvent>,
}

struct Recording(Arc<Mutex<Trace>>);
impl octarium_agent_protocol::QueueCustody for Recording {
    fn reserve(&mut self, id: &SessionId, generation: u64) -> bool {
        let mut trace = self.0.lock().unwrap();
        trace.reservations.push((id.clone(), generation));
        if trace.generation != Some(generation) {
            return false;
        }
        *trace.pins.entry((id.clone(), generation)).or_default() += 1;
        true
    }
    fn drained(&mut self, id: &SessionId, generation: u64) -> bool {
        let mut trace = self.0.lock().unwrap();
        trace.queries.push((id.clone(), generation));
        trace.barriers.contains(&(id.clone(), generation))
    }
    fn release(&mut self, id: &SessionId, generation: u64) {
        let mut trace = self.0.lock().unwrap();
        trace.releases.push((id.clone(), generation));
        let key = (id.clone(), generation);
        if let Some(count) = trace.pins.get_mut(&key) {
            *count -= 1;
            if *count == 0 {
                trace.pins.remove(&key);
            }
        }
    }
}

impl RuntimeAdapter for Recording {
    fn queue_custody(&mut self) -> Option<&mut dyn octarium_agent_protocol::QueueCustody> {
        Some(self)
    }
    fn status(&self, _: &SessionId) -> RuntimeStatus {
        self.0
            .lock()
            .unwrap()
            .generation
            .map_or(RuntimeStatus::NotRunning, |generation| {
                RuntimeStatus::Running { generation }
            })
    }
    fn start(
        &mut self,
        _request: octarium_agent_protocol::AgentLaunchRequest,
    ) -> Result<octarium_agent_protocol::AgentStartResult, octarium_agent_protocol::AgentStartError>
    {
        let native = crate::test_support::native_identity(&_request);
        let mut trace = self.0.lock().unwrap();
        trace.starts += 1;
        let generation = trace.starts;
        trace.generation = Some(generation);
        Ok(octarium_agent_protocol::AgentStartResult::new(
            generation, native,
        ))
    }
    fn send(
        &mut self,
        id: &SessionId,
        command: octarium_agent_protocol::SessionIntent,
    ) -> Result<octarium_agent_protocol::Receipt, RuntimeCommandError> {
        let command = crate::pi::agent::commands::encode_intent(command)?;

        let mut trace = self.0.lock().unwrap();
        let generation = trace.generation.expect("started recording source");
        assert!(
            trace
                .pins
                .get(&(id.clone(), generation))
                .is_some_and(|count| *count > 0),
            "custody reached the source before destructive send"
        );
        trace.issued += 1;
        let issued = format!("recorded-{}", trace.issued);
        trace.effects.push((id.clone(), generation, issued.clone()));
        trace.frames.push_back(RuntimeEvent { observation: octarium_agent_protocol::AgentObservation::synthetic(),
session_id: id.clone(), generation, kind: RuntimeEventKind::Record(decode_record(serde_json::json!({"type":"response","id":issued,"command":command["type"],"success":true,"data":{"steering":[],"followUp":[]}}))) });
        Ok(octarium_agent_protocol::Receipt::new(issued))
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: octarium_agent_protocol::ExtensionReply,
    ) -> Result<(), RuntimeCommandError> {
        unreachable!("not an extension control")
    }
    fn stop(&mut self, id: &SessionId, _: Duration) -> RuntimeStopOutcome {
        let generation = self
            .0
            .lock()
            .unwrap()
            .generation
            .take()
            .expect("started recording source");
        RuntimeStopOutcome::Stopped {
            session_id: id.clone(),
            generation,
            code: Some(0),
        }
    }
    fn poll(&mut self) -> Vec<crate::runtime::RuntimeEvent> {
        let events: Vec<crate::pi::process::RuntimeEvent> =
            self.0.lock().unwrap().frames.drain(..).collect();
        events.into_iter().map(Into::into).collect()
    }
}

#[test]
fn scoped_boxed_and_reserved_compositions_forward_original_custody_after_claim_loss() {
    for reserved in [false, true] {
        let trace = Arc::new(Mutex::new(Trace::default()));
        let source = Arc::clone(&trace);
        let mut policy = RuntimeDependencies::new(
            move || Box::new(Recording(Arc::clone(&source))),
            Arc::new(|_| Err("unused offline reader".into())),
        );
        if reserved {
            policy =
                policy.with_reservations(super::super::execution::ExecutionReservations::default());
        }
        let service = crate::backend::try_allocate_service_id(
            octarium_api::BackendId::parse("composed-custody").unwrap(),
        )
        .unwrap();
        let mut runtime = policy.scoped_runtime(service);
        let directory = tempfile::tempdir().unwrap();
        let id = SessionId::new("owned-source");
        let original = runtime
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: directory.path().to_path_buf(),
                storage_root: Some(directory.path().to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation;
        assert!(
            !runtime
                .queue_custody()
                .expect("custody port")
                .reserve(&id, original + 1)
        );
        assert_eq!(
            trace.lock().unwrap().reservations.len(),
            if reserved { 0 } else { 1 },
            "reserved source guard precedes inner admission"
        );
        assert!(trace.lock().unwrap().pins.is_empty());
        assert!(
            runtime
                .queue_custody()
                .expect("custody port")
                .reserve(&id, original)
        );
        assert!(
            runtime
                .queue_custody()
                .expect("custody port")
                .reserve(&id, original)
        );
        let request = runtime
            .send(
                &id,
                crate::pi::agent::commands::intent_from_command(
                    serde_json::json!({"type":"clear_queue"}),
                )
                .unwrap(),
            )
            .map(|receipt| receipt.0)
            .unwrap();
        assert_eq!(
            trace.lock().unwrap().effects,
            vec![(id.clone(), original, request.clone())]
        );
        runtime.stop(&id, Duration::ZERO);
        if reserved {
            let before = trace.lock().unwrap().reservations.len();
            assert!(
                !runtime
                    .queue_custody()
                    .expect("custody port")
                    .reserve(&id, original)
            );
            assert_eq!(trace.lock().unwrap().reservations.len(), before);
            assert!(
                runtime
                    .send(
                        &id,
                        crate::pi::agent::commands::intent_from_command(
                            serde_json::json!({"type":"clear_queue"})
                        )
                        .unwrap()
                    )
                    .map(|receipt| receipt.0)
                    .is_err()
            );
            assert_eq!(trace.lock().unwrap().effects.len(), 1);
        }
        // ReservedRuntime has released its execution claim; source custody is
        // still independently reachable and neither status nor claim loss is a barrier.
        assert!(
            !runtime
                .queue_custody()
                .expect("custody port")
                .drained(&id, original)
        );
        runtime
            .queue_custody()
            .expect("custody port")
            .release(&id, original);
        assert_eq!(trace.lock().unwrap().pins[&(id.clone(), original)], 1);
        let replacement = runtime
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: directory.path().to_path_buf(),
                storage_root: Some(directory.path().to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation;
        assert_ne!(replacement, original);
        let frames = runtime.poll();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].generation, original);
        assert!(
            matches!(&frames[0].kind, crate::runtime::RuntimeEventKind::Response(response) if response.id.as_deref() == Some(request.as_str()) && response.command.as_deref() == Some("clear_queue"))
        );
        assert!(
            !runtime
                .queue_custody()
                .expect("custody port")
                .drained(&id, original)
        );
        // An explicitly supplied boundary answer, not a native completion.
        trace
            .lock()
            .unwrap()
            .barriers
            .insert((id.clone(), original));
        assert!(
            runtime
                .queue_custody()
                .expect("custody port")
                .drained(&id, original)
        );
        assert!(
            !runtime
                .queue_custody()
                .expect("custody port")
                .drained(&id, replacement)
        );
        runtime
            .queue_custody()
            .expect("custody port")
            .release(&id, original);
        let trace = trace.lock().unwrap();
        assert!(trace.pins.is_empty());
        assert_eq!(
            trace.releases,
            vec![(id.clone(), original), (id.clone(), original)]
        );
        assert!(trace.queries.contains(&(id.clone(), original)));
    }
}

struct Unsupported;
impl RuntimeAdapter for Unsupported {
    fn status(&self, _: &SessionId) -> RuntimeStatus {
        unreachable!("no status evidence in this default-method control")
    }
    fn start(
        &mut self,
        _request: octarium_agent_protocol::AgentLaunchRequest,
    ) -> Result<octarium_agent_protocol::AgentStartResult, octarium_agent_protocol::AgentStartError>
    {
        unreachable!("no physical source")
    }
    fn send(
        &mut self,
        _: &SessionId,
        _: octarium_agent_protocol::SessionIntent,
    ) -> Result<octarium_agent_protocol::Receipt, RuntimeCommandError> {
        unreachable!("custody must refuse before a send")
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: octarium_agent_protocol::ExtensionReply,
    ) -> Result<(), RuntimeCommandError> {
        unreachable!()
    }
    fn stop(&mut self, _: &SessionId, _: Duration) -> RuntimeStopOutcome {
        unreachable!()
    }
    fn poll(&mut self) -> Vec<crate::runtime::RuntimeEvent> {
        unreachable!()
    }
}

#[test]
fn boxed_and_reserved_unsupported_adapter_cannot_claim_custody_or_a_drain_barrier() {
    for reserved in [false, true] {
        let mut policy =
            RuntimeDependencies::new(|| Box::new(Unsupported), Arc::new(|_| Err("unused".into())));
        if reserved {
            policy =
                policy.with_reservations(super::super::execution::ExecutionReservations::default());
        }
        let service = crate::backend::try_allocate_service_id(
            octarium_api::BackendId::parse("absent-custody").unwrap(),
        )
        .unwrap();
        let mut runtime = policy.scoped_runtime(service);
        let id = SessionId::new("unowned-source");
        assert!(runtime.queue_custody().is_none());
        assert!(
            !runtime
                .queue_custody()
                .is_some_and(|port| port.reserve(&id, 1))
        );
        assert!(
            !runtime
                .queue_custody()
                .is_some_and(|port| port.drained(&id, 1))
        );
        if let Some(port) = runtime.queue_custody() {
            port.release(&id, 1);
        }
    }
}

#[cfg(unix)]
#[test]
fn native_supervisor_compositions_forward_custody_reservation_drain_and_release() {
    use std::{os::unix::fs::PermissionsExt as _, time::Instant};

    for reserved in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let script = directory.path().join("custody-runtime");
        // A real local pipe/process owner, with no Pi SDK, model or network.
        std::fs::write(
            &script,
            format!("#!/usr/bin/env python3\nimport sys,json\nfor line in sys.stdin:\n command=json.loads(line)\n if command['type']=='get_state': print(json.dumps({{'type':'response','id':command['id'],'success':True,'data':{{'sessionId':'native-custody','sessionFile':{}}}}}),flush=True)\n", serde_json::json!(directory.path().join("native.jsonl"))),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut policy = RuntimeDependencies::new(
            move || Box::new(crate::pi::process::RuntimeSupervisor::new(script.clone())),
            Arc::new(|_| Err("unused offline reader".into())),
        );
        if reserved {
            policy =
                policy.with_reservations(super::super::execution::ExecutionReservations::default());
        }
        let service = crate::backend::try_allocate_service_id(
            octarium_api::BackendId::parse("native-custody").unwrap(),
        )
        .unwrap();
        let mut runtime = policy.scoped_runtime(service);
        let id = SessionId::new("native-custody");
        let generation = runtime
            .start(octarium_agent_protocol::AgentLaunchRequest {
                fresh_membership_epoch: None,
                session: id.clone(),
                workspace: directory.path().to_path_buf(),
                storage_root: Some(directory.path().to_path_buf()),
                resume: None,
                selection: RecordedSelection::default(),
            })
            .unwrap()
            .generation;
        let wrong_generation = runtime
            .queue_custody()
            .expect("custody port")
            .reserve(&id, generation + 1);
        let first = runtime
            .queue_custody()
            .expect("custody port")
            .reserve(&id, generation);
        let second = runtime
            .queue_custody()
            .expect("custody port")
            .reserve(&id, generation);
        let live_drained = runtime
            .queue_custody()
            .expect("custody port")
            .drained(&id, generation);
        // Always settle the child before an assertion, including the red run.
        let outcome = runtime.stop(&id, Duration::from_secs(2));
        assert!(!wrong_generation);
        assert!(
            first && second,
            "reserved={reserved}: native adapter refused available custody"
        );
        assert!(!live_drained, "a running producer is not drain evidence");
        assert!(matches!(outcome, RuntimeStopOutcome::Stopped { .. }));

        let deadline = Instant::now() + Duration::from_secs(2);
        while !runtime
            .queue_custody()
            .expect("custody port")
            .drained(&id, generation)
            && Instant::now() < deadline
        {
            runtime.poll();
            std::thread::yield_now();
        }
        assert!(
            runtime
                .queue_custody()
                .expect("custody port")
                .drained(&id, generation),
            "native drain barrier must cross the adapter"
        );
        assert!(
            !runtime
                .queue_custody()
                .expect("custody port")
                .drained(&id, generation + 1)
        );
        runtime
            .queue_custody()
            .expect("custody port")
            .release(&id, generation);
        assert!(
            runtime
                .queue_custody()
                .expect("custody port")
                .drained(&id, generation),
            "one original pin remains"
        );
        runtime
            .queue_custody()
            .expect("custody port")
            .release(&id, generation);
        assert!(
            !runtime
                .queue_custody()
                .expect("custody port")
                .drained(&id, generation),
            "last release removes the native custody entry"
        );
    }
}

// Intentionally has no Pi codec, file layout or legacy hooks. This host accepts
// its own opaque references and returns an adapter-owned receipt unchanged.
#[derive(Default)]
struct CanonicalTrace {
    launches: Vec<octarium_agent_protocol::AgentLaunchRequest>,
    intents: Vec<(SessionId, octarium_agent_protocol::SessionIntent)>,
    replies: Vec<(SessionId, octarium_agent_protocol::ExtensionReply)>,
    children: Vec<(SessionId, octarium_agent_protocol::SubagentAction)>,
    child_discoveries: Vec<SessionId>,
}
struct CanonicalHost(Arc<Mutex<CanonicalTrace>>);
impl RuntimeAdapter for CanonicalHost {
    fn subagents(&mut self) -> Option<&mut dyn octarium_agent_protocol::SubagentObserver> {
        Some(self)
    }
    fn status(&self, session: &SessionId) -> RuntimeStatus {
        if self
            .0
            .lock()
            .unwrap()
            .launches
            .iter()
            .any(|r| &r.session == session)
        {
            RuntimeStatus::Running { generation: 91 }
        } else {
            RuntimeStatus::NotRunning
        }
    }
    fn start(
        &mut self,
        request: octarium_agent_protocol::AgentLaunchRequest,
    ) -> Result<octarium_agent_protocol::AgentStartResult, octarium_agent_protocol::AgentStartError>
    {
        let native = crate::test_support::native_identity(&request);
        self.0.lock().unwrap().launches.push(request);
        Ok(octarium_agent_protocol::AgentStartResult::new(91, native))
    }
    fn send(
        &mut self,
        session: &SessionId,
        intent: octarium_agent_protocol::SessionIntent,
    ) -> Result<octarium_agent_protocol::Receipt, RuntimeCommandError> {
        self.0
            .lock()
            .unwrap()
            .intents
            .push((session.clone(), intent));
        Ok(octarium_agent_protocol::Receipt::new(
            "memory:receipt/雪/opaque",
        ))
    }
    fn extension_response_typed(
        &mut self,
        session: &SessionId,
        reply: octarium_agent_protocol::ExtensionReply,
    ) -> Result<(), RuntimeCommandError> {
        self.0
            .lock()
            .unwrap()
            .replies
            .push((session.clone(), reply));
        Ok(())
    }
    fn stop(&mut self, session: &SessionId, _: Duration) -> RuntimeStopOutcome {
        RuntimeStopOutcome::NotRunning {
            session_id: session.clone(),
        }
    }
    fn poll(&mut self) -> Vec<crate::runtime::RuntimeEvent> {
        vec![]
    }
}

#[test]
fn canonical_overrides_survive_boxed_and_reserved_forwarding_without_pi_hooks() {
    use octarium_agent_protocol::{
        AgentLaunchRequest, ExtensionReply, NativeSessionRef, Receipt, SessionIntent,
        intent::ExtensionAnswer,
    };
    for reserved in [false, true] {
        let trace = Arc::new(Mutex::new(CanonicalTrace::default()));
        let captured = trace.clone();
        let mut policy = RuntimeDependencies::new(
            move || Box::new(CanonicalHost(captured.clone())),
            Arc::new(|_| Err("unused".into())),
        );
        if reserved {
            policy =
                policy.with_reservations(super::super::execution::ExecutionReservations::default());
        }
        let service = crate::backend::try_allocate_service_id(
            octarium_api::BackendId::parse("canonical-forwarding").unwrap(),
        )
        .unwrap();
        let mut host = policy.scoped_runtime(service);
        let directory = tempfile::tempdir().unwrap();
        let mut request =
            AgentLaunchRequest::new(SessionId::new("memory-session"), directory.path());
        request.resume = Some(NativeSessionRef::opaque("memory", "not/a/file:雪"));
        request.selection = RecordedSelection {
            model: Some(octarium_agent_protocol::ModelIdentity::new(
                "provider",
                "effective",
            )),
            preceding_model_change: Some(octarium_agent_protocol::ModelIdentity::new(
                "router", "virtual",
            )),
            thinking: Some(octarium_agent_protocol::ThinkingLevel::Unknown(
                "future".into(),
            )),
            has_messages: true,
        };
        if reserved {
            // This fixture captures Pi's catalog policy, which refuses foreign
            // locators before the independent canonical host receives a launch.
            let error = host.start(request.clone()).unwrap_err();
            assert!(
                matches!(error, octarium_agent_protocol::AgentStartError::InvalidResume { detail } if detail.contains("unsupported"))
            );
            assert!(trace.lock().unwrap().launches.is_empty());
            request.resume = None;
            // Keep the raw captured root, including its spelling, for the host.
            request.storage_root = Some(directory.path().join("raw/../storage"));
        }
        assert_eq!(host.start(request.clone()).unwrap().generation, 91);
        assert_eq!(trace.lock().unwrap().launches, [request.clone()]);
        let intent = SessionIntent::Compact {
            instructions: Some("preserve exact intent".into()),
        };
        assert_eq!(
            host.send(&request.session, intent.clone()).unwrap(),
            Receipt::new("memory:receipt/雪/opaque")
        );
        let reply = ExtensionReply {
            id: "dialog:opaque".into(),
            answer: ExtensionAnswer::Cancelled,
        };
        host.extension_response_typed(&request.session, reply.clone())
            .unwrap();
        let trace = trace.lock().unwrap();
        assert_eq!(trace.intents, [(request.session.clone(), intent)]);
        assert_eq!(trace.replies, [(request.session, reply)]);
    }
}

impl octarium_agent_protocol::SubagentObserver for CanonicalHost {
    fn validate(
        &mut self,
        _: &SessionId,
        _: &octarium_agent_protocol::SubagentAction,
    ) -> Result<(), RuntimeCommandError> {
        Ok(())
    }
    fn discover(
        &mut self,
        session: &SessionId,
    ) -> Result<octarium_agent_protocol::Receipt, RuntimeCommandError> {
        self.0
            .lock()
            .unwrap()
            .child_discoveries
            .push(session.clone());
        Ok(octarium_agent_protocol::Receipt::new("child:discovery"))
    }
    fn refresh(
        &mut self,
        session: &SessionId,
    ) -> Result<octarium_agent_protocol::Receipt, RuntimeCommandError> {
        self.child_action(session, octarium_agent_protocol::SubagentAction::Refresh)
    }
    fn inspect(
        &mut self,
        session: &SessionId,
        request: octarium_domain::session::subagents::SubagentInspectionRequest,
    ) -> Result<octarium_agent_protocol::Receipt, RuntimeCommandError> {
        self.child_action(
            session,
            octarium_agent_protocol::SubagentAction::Inspect(request),
        )
    }
    fn steer(
        &mut self,
        session: &SessionId,
        request: octarium_domain::session::subagents::observation::ObservationSteerRequest,
    ) -> Result<octarium_agent_protocol::Receipt, RuntimeCommandError> {
        self.child_action(
            session,
            octarium_agent_protocol::SubagentAction::Steer(request),
        )
    }
}
impl CanonicalHost {
    fn child_action(
        &mut self,
        session: &SessionId,
        action: octarium_agent_protocol::SubagentAction,
    ) -> Result<octarium_agent_protocol::Receipt, RuntimeCommandError> {
        self.0
            .lock()
            .unwrap()
            .children
            .push((session.clone(), action));
        Ok(octarium_agent_protocol::Receipt::new("child:exact-receipt"))
    }
}

#[test]
fn optional_child_port_composition_preserves_absence_claims_and_exact_requests() {
    use octarium_agent_protocol::{AgentLaunchRequest, Receipt, SubagentAction};
    use octarium_domain::session::subagents::{
        SubagentInspectionRequest,
        observation::{
            ObservationIdentity, ObservationInspectRequest, ObservationSteerRequest,
            ObservationTarget,
        },
    };
    for reserved in [false, true] {
        let absent =
            RuntimeDependencies::new(|| Box::new(Unsupported), Arc::new(|_| Err("unused".into())));
        let absent = if reserved {
            absent.with_reservations(super::super::execution::ExecutionReservations::default())
        } else {
            absent
        };
        let service = crate::backend::try_allocate_service_id(
            octarium_api::BackendId::parse("absent-subagents").unwrap(),
        )
        .unwrap();
        assert!(absent.scoped_runtime(service).subagents().is_none());
        let trace = Arc::new(Mutex::new(CanonicalTrace::default()));
        let captured = trace.clone();
        let policy = RuntimeDependencies::new(
            move || Box::new(CanonicalHost(captured.clone())),
            Arc::new(|_| Err("unused".into())),
        );
        let policy = if reserved {
            policy.with_reservations(super::super::execution::ExecutionReservations::default())
        } else {
            policy
        };
        let service = crate::backend::try_allocate_service_id(
            octarium_api::BackendId::parse("child-forwarding").unwrap(),
        )
        .unwrap();
        let mut host = policy.scoped_runtime(service);
        let directory = tempfile::tempdir().unwrap();
        let id = SessionId::new("child-owner");
        if reserved {
            assert!(matches!(
                host.subagents().unwrap().refresh(&id),
                Err(RuntimeCommandError::NotRunning { .. })
            ));
            assert!(trace.lock().unwrap().children.is_empty());
        }
        let mut launch = AgentLaunchRequest::new(id.clone(), directory.path());
        launch.storage_root = Some(directory.path().join("sessions"));
        host.start(launch).unwrap();
        let target = ObservationTarget {
            identity: ObservationIdentity {
                owner_session_uuid: id.0.clone(),
                provider_id: "another-agent".into(),
                run_id: "opaque run / 雪".into(),
                node_id: "nested:0".into(),
            },
            epoch: "exact-epoch".into(),
        };
        let observed = SubagentInspectionRequest::Observation(ObservationInspectRequest {
            request_id: "observed-original".into(),
            target: target.clone(),
            limit: 19,
        });
        let probe = ObservationSteerRequest {
            request_id: "uncertain-original".into(),
            target,
            message: String::new(),
            receipt_only: true,
        };
        let port = host.subagents().unwrap();
        assert_eq!(port.discover(&id).unwrap(), Receipt::new("child:discovery"));
        assert_eq!(
            port.inspect(&id, observed.clone()).unwrap(),
            Receipt::new("child:exact-receipt")
        );
        assert_eq!(
            port.steer(&id, probe.clone()).unwrap(),
            Receipt::new("child:exact-receipt")
        );
        assert_eq!(
            port.refresh(&id).unwrap(),
            Receipt::new("child:exact-receipt")
        );
        let trace = trace.lock().unwrap();
        assert_eq!(
            trace.child_discoveries.as_slice(),
            std::slice::from_ref(&id)
        );
        assert_eq!(
            trace.children,
            [
                SubagentAction::Inspect(observed),
                SubagentAction::Steer(probe),
                SubagentAction::Refresh
            ]
            .map(|action| (id.clone(), action))
        );
        assert!(
            trace.intents.is_empty(),
            "active children never become parent intents"
        );
    }
}
