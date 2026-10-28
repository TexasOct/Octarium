//! Production wrapper composition around a recording boundary. Injected inner
//! barrier answers establish forwarding, not native reader/reap acceptance.
//! Stage3 supervisor controls separately exercise the actual bounded sender,
//! reader thread, refcounts, old generation and join/drain implementation.
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Mutex,
};

use super::*;
use crate::pi::{
    protocol::{DecodedRecord, decode_record},
    runtime::RuntimeEventKind,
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
impl RuntimeAdapter for Recording {
    fn reserve_queue_response_custody(&mut self, id: &SessionId, generation: u64) -> bool {
        let mut trace = self.0.lock().unwrap();
        trace.reservations.push((id.clone(), generation));
        if trace.generation != Some(generation) {
            return false;
        }
        *trace.pins.entry((id.clone(), generation)).or_default() += 1;
        true
    }
    fn queue_responses_drained(&self, id: &SessionId, generation: u64) -> bool {
        let mut trace = self.0.lock().unwrap();
        trace.queries.push((id.clone(), generation));
        trace.barriers.contains(&(id.clone(), generation))
    }
    fn release_queue_response_custody(&mut self, id: &SessionId, generation: u64) {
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
    fn status(&self, _: &SessionId) -> RuntimeStatus {
        self.0
            .lock()
            .unwrap()
            .generation
            .map_or(RuntimeStatus::NotRunning, |generation| {
                RuntimeStatus::Running { generation }
            })
    }
    fn start_selected(
        &mut self,
        _: SessionId,
        _: &Path,
        _: &Path,
        _: Option<&Path>,
        _: &RecordedSelection,
    ) -> anyhow::Result<u64> {
        let mut trace = self.0.lock().unwrap();
        trace.starts += 1;
        let generation = trace.starts;
        trace.generation = Some(generation);
        Ok(generation)
    }
    fn send_command(
        &mut self,
        id: &SessionId,
        command: serde_json::Value,
    ) -> Result<String, RuntimeCommandError> {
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
        trace.frames.push_back(RuntimeEvent { observation: minipi_pi::instrumentation::RuntimeObservation::synthetic(),
session_id: id.clone(), generation, kind: RuntimeEventKind::Record(decode_record(serde_json::json!({"type":"response","id":issued,"command":command["type"],"success":true,"data":{"steering":[],"followUp":[]}}))) });
        Ok(issued)
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: ExtensionUiResponse,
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
    fn poll(&mut self) -> Vec<RuntimeEvent> {
        self.0.lock().unwrap().frames.drain(..).collect()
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
            minipi_api::BackendId::parse("composed-custody").unwrap(),
        )
        .unwrap();
        let mut runtime = policy.scoped_runtime(service);
        let directory = tempfile::tempdir().unwrap();
        let id = SessionId::new("owned-source");
        let original = runtime
            .start_selected(
                id.clone(),
                directory.path(),
                directory.path(),
                None,
                &RecordedSelection::default(),
            )
            .unwrap();
        assert!(!runtime.reserve_queue_response_custody(&id, original + 1));
        assert_eq!(
            trace.lock().unwrap().reservations.len(),
            if reserved { 0 } else { 1 },
            "reserved source guard precedes inner admission"
        );
        assert!(trace.lock().unwrap().pins.is_empty());
        assert!(runtime.reserve_queue_response_custody(&id, original));
        assert!(runtime.reserve_queue_response_custody(&id, original));
        let request = runtime
            .send_command(&id, serde_json::json!({"type":"clear_queue"}))
            .unwrap();
        assert_eq!(
            trace.lock().unwrap().effects,
            vec![(id.clone(), original, request.clone())]
        );
        runtime.stop(&id, Duration::ZERO);
        if reserved {
            let before = trace.lock().unwrap().reservations.len();
            assert!(!runtime.reserve_queue_response_custody(&id, original));
            assert_eq!(trace.lock().unwrap().reservations.len(), before);
            assert!(
                runtime
                    .send_command(&id, serde_json::json!({"type":"clear_queue"}))
                    .is_err()
            );
            assert_eq!(trace.lock().unwrap().effects.len(), 1);
        }
        // ReservedRuntime has released its execution claim; source custody is
        // still independently reachable and neither status nor claim loss is a barrier.
        assert!(!runtime.queue_responses_drained(&id, original));
        runtime.release_queue_response_custody(&id, original);
        assert_eq!(trace.lock().unwrap().pins[&(id.clone(), original)], 1);
        let replacement = runtime
            .start_selected(
                id.clone(),
                directory.path(),
                directory.path(),
                None,
                &RecordedSelection::default(),
            )
            .unwrap();
        assert_ne!(replacement, original);
        let frames = runtime.poll();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].generation, original);
        assert!(
            matches!(&frames[0].kind, RuntimeEventKind::Record(DecodedRecord::Response(response)) if response.id.as_deref() == Some(request.as_str()) && response.command.as_deref() == Some("clear_queue"))
        );
        assert!(!runtime.queue_responses_drained(&id, original));
        // An explicitly supplied boundary answer, not a native completion.
        trace
            .lock()
            .unwrap()
            .barriers
            .insert((id.clone(), original));
        assert!(runtime.queue_responses_drained(&id, original));
        assert!(!runtime.queue_responses_drained(&id, replacement));
        runtime.release_queue_response_custody(&id, original);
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
    fn start_selected(
        &mut self,
        _: SessionId,
        _: &Path,
        _: &Path,
        _: Option<&Path>,
        _: &RecordedSelection,
    ) -> anyhow::Result<u64> {
        unreachable!("no physical source")
    }
    fn send_command(
        &mut self,
        _: &SessionId,
        _: serde_json::Value,
    ) -> Result<String, RuntimeCommandError> {
        unreachable!("custody must refuse before a send")
    }
    fn extension_response_typed(
        &mut self,
        _: &SessionId,
        _: ExtensionUiResponse,
    ) -> Result<(), RuntimeCommandError> {
        unreachable!()
    }
    fn stop(&mut self, _: &SessionId, _: Duration) -> RuntimeStopOutcome {
        unreachable!()
    }
    fn poll(&mut self) -> Vec<RuntimeEvent> {
        unreachable!()
    }
}

#[test]
fn boxed_unsupported_adapter_cannot_claim_custody_or_a_drain_barrier() {
    let policy =
        RuntimeDependencies::new(|| Box::new(Unsupported), Arc::new(|_| Err("unused".into())));
    let mut runtime = policy.runtime();
    let id = SessionId::new("unowned-source");
    assert!(!runtime.reserve_queue_response_custody(&id, 1));
    assert!(!runtime.queue_responses_drained(&id, 1));
    runtime.release_queue_response_custody(&id, 1);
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
            "#!/bin/sh\nwhile IFS= read -r command; do :; done\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut policy = RuntimeDependencies::new(
            move || Box::new(RuntimeSupervisor::new(script.clone())),
            Arc::new(|_| Err("unused offline reader".into())),
        );
        if reserved {
            policy =
                policy.with_reservations(super::super::execution::ExecutionReservations::default());
        }
        let service = crate::backend::try_allocate_service_id(
            minipi_api::BackendId::parse("native-custody").unwrap(),
        )
        .unwrap();
        let mut runtime = policy.scoped_runtime(service);
        let id = SessionId::new("native-custody");
        let generation = runtime
            .start_selected(
                id.clone(),
                directory.path(),
                directory.path(),
                None,
                &RecordedSelection::default(),
            )
            .unwrap();
        let wrong_generation = runtime.reserve_queue_response_custody(&id, generation + 1);
        let first = runtime.reserve_queue_response_custody(&id, generation);
        let second = runtime.reserve_queue_response_custody(&id, generation);
        let live_drained = runtime.queue_responses_drained(&id, generation);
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
        while !runtime.queue_responses_drained(&id, generation) && Instant::now() < deadline {
            runtime.poll();
            std::thread::yield_now();
        }
        assert!(
            runtime.queue_responses_drained(&id, generation),
            "native drain barrier must cross the adapter"
        );
        assert!(!runtime.queue_responses_drained(&id, generation + 1));
        runtime.release_queue_response_custody(&id, generation);
        assert!(
            runtime.queue_responses_drained(&id, generation),
            "one original pin remains"
        );
        runtime.release_queue_response_custody(&id, generation);
        assert!(
            !runtime.queue_responses_drained(&id, generation),
            "last release removes the native custody entry"
        );
    }
}
