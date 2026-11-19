use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Barrier,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};

use super::{DispatchRevocation, DispatchRevoked, RuntimeDispatchOwner};

#[test]
fn withdrawal_before_entry_consumes_the_original_without_invoking_it() {
    let (owner, permit) = RuntimeDispatchOwner::pair();
    assert_eq!(owner.revoke(), DispatchRevocation::Quiescent);
    assert_eq!(owner.revoke(), DispatchRevocation::Quiescent);
    let invoked = AtomicBool::new(false);
    assert_eq!(
        permit.commit(|| invoked.store(true, Ordering::Relaxed)),
        Err(DispatchRevoked)
    );
    assert!(!invoked.load(Ordering::Relaxed));
    assert_eq!(owner.revoke(), DispatchRevocation::Quiescent);
}

#[test]
fn commitment_returns_the_callback_result_without_rearming_a_refusal() {
    let (owner, permit) = RuntimeDispatchOwner::pair();
    let calls = AtomicUsize::new(0);
    let refusal: Result<(), &'static str> = Err("bounded transport refused");
    assert_eq!(
        permit.commit(|| {
            calls.fetch_add(1, Ordering::Relaxed);
            refusal
        }),
        Ok(refusal)
    );
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(owner.revoke(), DispatchRevocation::Quiescent);
}

#[test]
fn withdrawal_never_waits_for_an_already_committed_callback() {
    let (owner, permit) = RuntimeDispatchOwner::pair();
    let (entered_tx, entered_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::sync_channel(1);
    let (revoked_tx, revoked_rx) = mpsc::sync_channel(1);
    let published = Arc::new(AtomicUsize::new(0));
    let worker_published = published.clone();
    let worker = std::thread::spawn(move || {
        permit.commit(|| {
            entered_tx.send(()).unwrap();
            // Only a test callback blocks: production commitments must not wait.
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            worker_published.store(7, Ordering::Relaxed);
        })
    });
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let revoker = std::thread::spawn(move || {
        revoked_tx.send(owner.revoke()).unwrap();
        owner
    });
    let observed = revoked_rx.recv_timeout(Duration::from_secs(2));
    // Always release the test callback, including on a regression, before join.
    release_tx.send(()).unwrap();
    let owner = revoker.join().unwrap();
    assert_eq!(observed.unwrap(), DispatchRevocation::InFlight);
    assert_eq!(worker.join().unwrap(), Ok(()));
    assert_eq!(owner.revoke(), DispatchRevocation::Quiescent);
    assert_eq!(published.load(Ordering::Relaxed), 7);
}

#[test]
fn withdrawal_inside_the_callback_is_irreversible_and_does_not_deadlock() {
    let (owner, permit) = RuntimeDispatchOwner::pair();
    assert_eq!(
        permit.commit(|| {
            assert_eq!(owner.revoke(), DispatchRevocation::InFlight);
            assert_eq!(owner.revoke(), DispatchRevocation::InFlight);
            "original commitment"
        }),
        Ok("original commitment")
    );
    assert_eq!(owner.revoke(), DispatchRevocation::Quiescent);
}

#[test]
fn unwinding_a_callback_terminates_the_original_gate() {
    let (owner, permit) = RuntimeDispatchOwner::pair();
    assert!(
        catch_unwind(AssertUnwindSafe(|| {
            let _ = permit.commit(|| panic!("test commitment panic"));
        }))
        .is_err()
    );
    assert_eq!(owner.revoke(), DispatchRevocation::Quiescent);
}

#[test]
fn dropping_either_unused_half_withdraws_without_a_replacement() {
    let (owner, permit) = RuntimeDispatchOwner::pair();
    drop(owner);
    assert_eq!(
        permit.commit(|| panic!("owner was dropped")),
        Err(DispatchRevoked)
    );

    let (owner, permit) = RuntimeDispatchOwner::pair();
    drop(permit);
    assert_eq!(owner.revoke(), DispatchRevocation::Quiescent);
}

#[test]
fn old_allocations_cannot_cancel_or_revive_a_fresh_original() {
    let (old_owner, old_permit) = RuntimeDispatchOwner::pair();
    old_owner.revoke();
    let (new_owner, new_permit) = RuntimeDispatchOwner::pair();
    assert_eq!(
        old_permit.commit(|| panic!("old entry revived")),
        Err(DispatchRevoked)
    );
    assert_eq!(old_owner.revoke(), DispatchRevocation::Quiescent);
    assert_eq!(new_permit.commit(|| 23), Ok(23));
    assert_eq!(new_owner.revoke(), DispatchRevocation::Quiescent);
}

#[test]
fn concurrent_entry_and_withdrawal_have_only_one_legal_commitment() {
    for _ in 0..128 {
        let (owner, permit) = RuntimeDispatchOwner::pair();
        let barrier = Arc::new(Barrier::new(2));
        let calls = Arc::new(AtomicUsize::new(0));
        let worker_calls = calls.clone();
        let worker_barrier = barrier.clone();
        let worker = std::thread::spawn(move || {
            worker_barrier.wait();
            permit.commit(|| worker_calls.fetch_add(1, Ordering::Relaxed))
        });
        barrier.wait();
        let revoked = owner.revoke();
        let result = worker.join().unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), usize::from(result.is_ok()));
        if revoked == DispatchRevocation::InFlight {
            assert!(result.is_ok());
        }
        assert_eq!(owner.revoke(), DispatchRevocation::Quiescent);
    }
}
