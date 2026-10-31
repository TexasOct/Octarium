//! Causal producer-accounting controls; no adapter-native barrier is invented.
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc,
};

use super::*;
use crate::sessions::RuntimeAdapter;

#[test]
fn claimed_empty_poll_waits_for_original_guard_then_leaves_a_maintenance_turn() {
    let mut h = Harness::new();
    let state = Arc::clone(&h.service.producers);
    let wakes = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&wakes);
    h.service.worker_wake = Some(Arc::new(move || {
        assert!(
            state.lock().unwrap().running.is_empty(),
            "completion wake follows guard retirement"
        );
        observed.fetch_add(1, Ordering::SeqCst);
    }));
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let release_rx = Mutex::new(release_rx);
    h.service.poll_after_submit = Some(Arc::new(move || {
        entered_tx.send(()).unwrap();
        release_rx
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(2))
            .unwrap();
    }));
    assert!(h.service.request_poll());
    let job = h.jobs.lock().unwrap().pop_front().unwrap();
    let original = std::thread::spawn(job);
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(h.service.receive_poll_batch(), Some(false));
    assert!(h.service.producers.lock().unwrap().unclaimed.is_empty());
    assert!(!h.service.producers.lock().unwrap().running.is_empty());
    assert!(h.service.queue_drain_accounting_guard().is_none());
    for _ in 0..2 {
        let result = h.service.drain(Duration::from_millis(20));
        assert!(!result.poll_scheduled);
        assert!(h.jobs.lock().unwrap().is_empty());
    }
    release_tx.send(()).unwrap();
    original.join().unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    let maintenance = h.service.drain(Duration::from_millis(20));
    assert!(!maintenance.poll_scheduled);
    assert!(h.service.queue_drain_accounting_guard().is_some());
    assert!(h.jobs.lock().unwrap().is_empty());
    assert!(h.service.drain(Duration::from_millis(20)).poll_scheduled);
    assert_eq!(
        h.jobs.lock().unwrap().len(),
        1,
        "later polls remain possible"
    );
    h.run_next_job();
    h.service.drain(Duration::from_millis(20));
    assert!(h.service.queue_drain_accounting_guard().is_some());
}

#[test]
fn extracted_start_and_stop_results_keep_accounting_closed_until_applied() {
    let mut h = Harness::new();
    let id = SessionId::new("owned-lifecycle");
    h.open(&id.0);
    h.service
        .ensure_runtime(&id, RecordedSelection::default())
        .unwrap();
    assert!(h.run_next_job());
    let start = h.service.start_rx.try_recv().unwrap();
    assert!(h.service.claim_producer(start.id));
    h.service.deferred_starts.push_back(start.value);
    assert!(h.service.queue_drain_accounting_guard().is_none());
    h.service.receive_lifecycle(Duration::from_millis(20));
    assert!(h.service.queue_drain_accounting_guard().is_some());
    let generation = h.service.generation(&id).unwrap();
    h.service.stop_generation(id.clone(), generation);
    assert!(h.run_next_job());
    let stop = h.service.stop_rx.try_recv().unwrap();
    assert!(h.service.claim_producer(stop.id));
    h.service.deferred_stops.push_back(stop.value);
    assert!(h.service.queue_drain_accounting_guard().is_none());
    h.service.receive_lifecycle(Duration::from_millis(20));
    assert!(h.service.queue_drain_accounting_guard().is_some());
}

#[test]
fn retained_foreign_clear_proof_survives_a_drain_cleanup_attempt() {
    let mut h = Harness::new();
    let id = SessionId::new("captured-source");
    h.open(&id.0);
    let generation = h.run_start(&id);
    let lease = h.service.lease(&id).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let owner = admitted_queue_owner(&mut h, &lease, deadline);
    h.service.send_queue_phase(&lease, false, deadline).unwrap();
    let request = h.service.sessions[&id]
        .host
        .pending
        .iter()
        .find(|(_, receipt)| receipt.kind == "clear_queue")
        .unwrap()
        .0
        .clone();
    assert!(
        h.service
            .detach_queue_receipts(&lease, owner.id().clone(), deadline)
    );
    let crate::pi::protocol::DecodedRecord::Response(response) = crate::pi::protocol::decode_record(
        serde_json::json!({"type":"response","id":request,"command":"clear_queue","success":true,"data":{"steering":["foreign caption","foreign caption"],"followUp":[]}}),
    ) else {
        panic!("response fixture");
    };
    let response: minipi_agent_protocol::AgentResponse = response.into();
    let (operation, actual_lease, receipt) = h
        .service
        .take_detached_queue_response(&id, generation, &response)
        .unwrap();
    assert_eq!(operation, *owner.id());
    assert_eq!(actual_lease, lease);
    assert_eq!(receipt.deadline, deadline);
    let proof = h.service.queue_physical[0].captured[&request].clone();
    h.service.finish_queue_drain(owner.id(), &lease);
    assert_eq!(h.service.queue_physical.len(), 1);
    assert_eq!(h.service.queue_physical[0].captured[&request], proof);
    assert!(h.service.queue_physical[0].pending.contains_key(&request));
    assert!(
        h.service
            .take_detached_queue_response(&id, generation, &response)
            .is_none(),
        "a duplicate cannot replace captured original proof"
    );
    assert!(
        !h.service
            .test_runtime()
            .lock()
            .unwrap()
            .queue_custody()
            .expect("fixture custody")
            .drained(&id, generation),
        "the fixture has no native producer join proof"
    );
}

#[test]
fn unavailable_or_refused_custody_never_admits_a_destructive_queue_send() {
    for unavailable in [false, true] {
        let mut h = Harness::new();
        let id = SessionId::new("custody-refusal");
        h.open(&id.0);
        h.run_start(&id);
        let lease = h.service.lease(&id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let owner = admitted_queue_owner(&mut h, &lease, deadline);
        {
            let source = h.service.test_runtime();
            let mut runtime = source.lock().unwrap();
            runtime.custody_unavailable = unavailable;
            runtime.custody_refused = !unavailable;
        }
        let before = h
            .service
            .test_runtime()
            .lock()
            .unwrap()
            .ordinary_commands
            .len();
        let error = h
            .service
            .send_queue_phase(&lease, false, deadline)
            .unwrap_err();
        assert_eq!(error.code, minipi_api::ErrorCode::Backpressure);
        assert_eq!(
            h.service
                .test_runtime()
                .lock()
                .unwrap()
                .ordinary_commands
                .len(),
            before
        );
        assert!(h.service.queue_pinned_owners.is_empty());
        assert_eq!(h.service.sessions[&id].host.queue_control_deadline, None);
        assert!(
            h.service.sessions[&id]
                .host
                .pending
                .values()
                .all(|p| p.kind != "clear_queue")
        );
        assert_eq!(
            h.service.queue_owners,
            [(owner.id().clone(), lease.clone(), deadline)]
        );
        assert!(h.service.completed_queue_drains().is_empty());
        h.service.release_queue_owner(&lease, deadline);
        assert!(h.service.queue_owners.is_empty());
        assert!(h.service.queue_custody_releases.is_empty());
    }
}

#[test]
fn missing_port_never_proves_detached_drain_or_discards_an_owed_release() {
    let mut h = Harness::new();
    let id = SessionId::new("missing-custody-proof");
    h.open(&id.0);
    let generation = h.run_start(&id);
    h.run_jobs();
    h.service.drain(Duration::from_millis(20));
    assert!(h.service.take_events().is_empty());
    assert!(h.service.queue_drain_accounting_guard().is_some());
    let lease = h.service.lease(&id).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let owner = admitted_queue_owner(&mut h, &lease, deadline);
    h.service.send_queue_phase(&lease, false, deadline).unwrap();
    assert!(
        h.service
            .detach_queue_receipts(&lease, owner.id().clone(), deadline)
    );
    assert_eq!(
        h.service.queue_pinned_owners,
        [(owner.id().clone(), lease.clone())]
    );
    let pending = h.service.queue_physical[0].pending.clone();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending.values().next().unwrap().deadline, deadline);
    // Defensive absence after acceptance supplies no evidence, even when status
    // says NotRunning or exposes a newer generation. Neither is a join barrier.
    for replacement in [None, Some(generation + 1)] {
        let source = h.service.test_runtime();
        let mut runtime = source.lock().unwrap();
        runtime.custody_unavailable = true;
        runtime.running.remove(&id);
        if let Some(replacement) = replacement {
            runtime.running.insert(id.clone(), replacement);
        }
        drop(runtime);
        assert!(h.service.queue_drain_accounting_guard().is_some());
        assert!(h.service.completed_queue_drains().is_empty());
        assert_eq!(h.service.queue_physical.len(), 1);
        assert_eq!(h.service.queue_physical[0].pending.len(), pending.len());
        assert_eq!(
            h.service.queue_physical[0]
                .pending
                .values()
                .next()
                .unwrap()
                .deadline,
            deadline
        );
    }
    h.service.release_queue_owner(&lease, deadline);
    assert_eq!(
        h.service.queue_custody_releases.as_slice(),
        std::slice::from_ref(&lease)
    );
    h.service.retry_queue_custody_releases();
    assert_eq!(
        h.service.queue_custody_releases.as_slice(),
        std::slice::from_ref(&lease)
    );
    assert!(
        h.service
            .test_runtime()
            .lock()
            .unwrap()
            .custody_releases
            .is_empty()
    );
    h.service.test_runtime().lock().unwrap().custody_unavailable = false;
    h.service.retry_queue_custody_releases();
    assert!(h.service.queue_custody_releases.is_empty());
    assert_eq!(
        h.service.test_runtime().lock().unwrap().custody_releases,
        [(id, generation)]
    );
    assert_eq!(
        h.service.queue_physical.len(),
        1,
        "release is not completion"
    );
}
