//! Causal producer-accounting controls; no adapter-native barrier is invented.
use super::*;
use crate::sessions::RuntimeAdapter;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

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
            .queue_responses_drained(&id, generation),
        "the fixture has no native producer join proof"
    );
}
