use std::{
    future::{Future, poll_fn},
    num::NonZeroUsize,
    pin::pin,
    sync::{Arc, Barrier, mpsc},
    task::{Context, Poll, Wake, Waker},
    thread,
    time::{Duration, Instant},
};

use octarium_api::{BackendId, SessionKey, WorkspaceKey};
use octarium_domain::{SessionId, workspace::WorkspaceId};
use octarium_protocol::{Epoch, RequestId};

use super::{
    SessionDirectory,
    command::{ReceiptError, SubmitError},
    detail::{DetailFrame, DetailStatus, IngressError, ResyncReason},
};

const TIMEOUT: Duration = Duration::from_secs(5);
const EPOCH: Epoch = Epoch(1);
type Directory = SessionDirectory<i32, i32, &'static str, &'static str>;

fn directory(ingress: usize, egress: usize) -> Directory {
    Directory::new(
        NonZeroUsize::new(ingress).unwrap(),
        NonZeroUsize::new(egress).unwrap(),
    )
}

fn key(name: &str) -> SessionKey {
    SessionKey {
        workspace: WorkspaceKey {
            backend: BackendId::parse("backend").unwrap(),
            workspace: WorkspaceId::parse("workspace").unwrap(),
        },
        session: SessionId::new(name),
    }
}

fn request(sequence: u64) -> RequestId {
    RequestId::new("backend", EPOCH, sequence)
}

fn patch(base_revision: u64, revision: u64, patch: i32) -> DetailFrame<i32, i32> {
    DetailFrame::Patch {
        base_revision,
        revision,
        patch,
    }
}

fn add(base: &i32, patch: i32) -> Result<i32, ()> {
    base.checked_add(patch).ok_or(())
}

struct Unpark(thread::Thread);
impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

// Run only the test's local future; no runtime or sleeps are needed.
fn run<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut Context::from_waker(&waker)) {
            return output;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "future did not complete");
        thread::park_timeout(remaining);
    }
}

fn pending<F: Future>(future: F) {
    assert!(
        pin!(future)
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
}

#[test]
fn blocked_a_receipt_does_not_block_a_detail_or_b_io() {
    let directory = directory(2, 2);
    let a = directory.lane(key("a"));
    let b = directory.lane(key("b"));
    let a_command = a.attach_commands(EPOCH).unwrap();
    let b_command = b.attach_commands(EPOCH).unwrap();
    let mut a_detail = a.attach_detail().unwrap();
    let mut b_detail = b.attach_detail().unwrap();
    let mut a_watch = a.watch();
    assert_eq!(
        run(a_watch.changed()).status,
        DetailStatus::AwaitingBaseline
    );
    let a_first = a_command.submit(request(1), "first").unwrap();
    let a_second = a_command.submit(request(2), "second").unwrap();
    assert!(matches!(
        a_command.submit(request(3), "overflow"),
        Err(SubmitError::Busy)
    ));

    let release = Arc::new(Barrier::new(2));
    let (blocked, acknowledged_block) = mpsc::channel();
    let writer = thread::spawn({
        let release = release.clone();
        move || {
            assert_eq!(run(a_command.next_command()), Some((request(1), "first")));
            pending(a_command.next_command());
            assert!(!a_command.complete(&request(2), "not active"));
            blocked.send(()).unwrap();
            release.wait();
            assert!(a_command.complete(&request(1), "first done"));
            assert_eq!(run(a_command.next_command()), Some((request(2), "second")));
            assert!(a_command.complete(&request(2), "second done"));
        }
    });
    acknowledged_block.recv_timeout(TIMEOUT).unwrap();

    let b_receipt = b_command.submit(request(4), "b command").unwrap();
    assert_eq!(
        run(b_command.next_command()),
        Some((request(4), "b command"))
    );
    assert!(b_command.complete(b_receipt.id(), "b done"));
    assert_eq!(run(b_receipt), Ok("b done"));

    for (lane, driver, value) in [(&a, &mut a_detail, 1), (&b, &mut b_detail, 10)] {
        lane.offer_detail(
            driver.generation(),
            DetailFrame::Baseline { revision: 3, value },
        )
        .unwrap();
        lane.offer_detail(driver.generation(), patch(3, 42, 2))
            .unwrap();
        run(driver.apply_next(add)).unwrap();
        run(driver.apply_next(add)).unwrap();
    }
    let view = run(a_watch.changed());
    assert_eq!(view.key, key("a"));
    assert_eq!(view.generation, Some(a_detail.generation()));
    let detail = view.detail.unwrap();
    assert_eq!(detail.revision, 42);
    assert_eq!(*detail.value, 3);
    assert_eq!(*b.view().detail.unwrap().value, 12);

    // Register the actual async receipt waiter before allowing the writer to
    // complete; a missing wake cannot pass this test via a fresh poll.
    let mut first = pin!(a_first);
    let mut released = false;
    assert_eq!(
        run(poll_fn(|cx| {
            let result = first.as_mut().poll(cx);
            if !released {
                assert!(result.is_pending());
                released = true;
                release.wait();
            }
            result
        })),
        Ok("first done")
    );
    assert_eq!(run(a_second), Ok("second done"));
    writer.join().unwrap();
}

#[test]
fn detail_overflow_and_revision_mismatch_resync_only_that_generation() {
    let directory = directory(1, 1);
    let a = directory.lane(key("a"));
    let b = directory.lane(key("b"));
    let mut a_driver = a.attach_detail().unwrap();
    let mut b_driver = b.attach_detail().unwrap();
    let old = a_driver.generation();
    a.offer_detail(
        old,
        DetailFrame::Baseline {
            revision: 1,
            value: 7,
        },
    )
    .unwrap();
    assert_eq!(
        a.offer_detail(old, patch(1, 2, 1)),
        Err(IngressError::ResyncRequired(ResyncReason::Overflow))
    );
    assert_eq!(
        run(a_driver.apply_next(add)),
        Err(IngressError::ResyncRequired(ResyncReason::Overflow))
    );
    assert_eq!(
        a.view().status,
        DetailStatus::ResyncRequired(ResyncReason::Overflow)
    );
    assert!(a.view().detail.is_none());

    b.offer_detail(
        b_driver.generation(),
        DetailFrame::Baseline {
            revision: 1,
            value: 9,
        },
    )
    .unwrap();
    run(b_driver.apply_next(add)).unwrap();
    drop(a_driver);
    let mut a_driver = a.attach_detail().unwrap();
    let current = a_driver.generation();
    assert_eq!(
        a.offer_detail(old, patch(1, 2, 1)),
        Err(IngressError::StaleGeneration)
    );
    a.offer_detail(
        current,
        DetailFrame::Baseline {
            revision: 5,
            value: 10,
        },
    )
    .unwrap();
    run(a_driver.apply_next(add)).unwrap();
    a.offer_detail(current, patch(1, 6, 100)).unwrap();
    assert_eq!(
        run(a_driver.apply_next(|_, _| panic!("wrong base reached the patch applier"))),
        Err(IngressError::ResyncRequired(ResyncReason::RevisionMismatch))
    );
    assert_eq!(
        a.view().status,
        DetailStatus::ResyncRequired(ResyncReason::RevisionMismatch)
    );
    assert!(a.view().detail.is_none());
    assert_eq!(b.view().status, DetailStatus::Live);
    assert_eq!(*b.view().detail.unwrap().value, 9);
}

#[test]
fn generation_replacement_rejects_late_projection_and_old_driver_drop() {
    let directory = directory(2, 1);
    let lane = directory.lane(key("a"));
    let mut old = lane.attach_detail().unwrap();
    let generation = old.generation();
    lane.offer_detail(
        generation,
        DetailFrame::Baseline {
            revision: 1,
            value: 1,
        },
    )
    .unwrap();
    run(old.apply_next(add)).unwrap();
    lane.offer_detail(generation, patch(1, 2, 2)).unwrap();

    let barrier = Arc::new(Barrier::new(2));
    let (applying, wait_applying) = mpsc::channel();
    let projector = thread::spawn({
        let barrier = barrier.clone();
        move || {
            assert_eq!(
                run(old.apply_next(|base, patch| {
                    applying.send(()).unwrap();
                    barrier.wait();
                    add(base, patch)
                })),
                Err(IngressError::StaleGeneration)
            );
            // Dropping the old driver cannot withdraw the replacement.
        }
    });
    wait_applying.recv_timeout(TIMEOUT).unwrap();
    lane.detach_detail(generation);
    assert_eq!(lane.view().status, DetailStatus::Dormant);
    let mut replacement = lane.attach_detail().unwrap();
    let current = replacement.generation();
    lane.offer_detail(
        current,
        DetailFrame::Baseline {
            revision: 2,
            value: 999,
        },
    )
    .unwrap();
    run(replacement.apply_next(add)).unwrap();
    barrier.wait();
    projector.join().unwrap();
    let view = lane.view();
    assert_eq!(view.generation, Some(current));
    assert_eq!(*view.detail.unwrap().value, 999);
}

#[test]
fn disconnect_resolves_accepted_commands_without_replay_and_pins_lane() {
    let directory = directory(1, 2);
    let key = key("a");
    assert!(directory.get(&key).is_none());
    let lane = directory.lane(key.clone());
    assert!(Arc::ptr_eq(&lane, &directory.lane(key.clone())));
    let mut other_scope = key.clone();
    other_scope.workspace.backend = BackendId::parse("other").unwrap();
    assert!(!Arc::ptr_eq(&lane, &directory.lane(other_scope)));

    let detail = lane.attach_detail().unwrap();
    let old_detail = detail.generation();
    let watch = lane.watch();
    let commands = lane.attach_commands(EPOCH).unwrap();
    let active = commands.submit(request(1), "active").unwrap();
    let queued = commands.submit(request(2), "queued").unwrap();
    assert_eq!(run(commands.next_command()), Some((request(1), "active")));
    drop(detail);
    drop(lane);
    assert!(!directory.evict_idle(&key));
    drop(watch);
    assert!(!directory.evict_idle(&key));
    commands.disconnect();
    assert_eq!(active.id(), &request(1));
    assert_eq!(run(active), Err(ReceiptError::OutcomeUnknown));
    assert_eq!(run(queued), Err(ReceiptError::NotSent));
    assert_eq!(run(commands.next_command()), None);

    let retained = directory.get(&key).unwrap();
    let replacement = retained.attach_commands(EPOCH).unwrap();
    pending(replacement.next_command());
    assert!(matches!(
        replacement.submit(request(1), "replay"),
        Err(SubmitError::InvalidRequest)
    ));
    let receipt = replacement.submit(request(3), "new command").unwrap();
    assert_eq!(
        run(replacement.next_command()),
        Some((request(3), "new command"))
    );
    assert!(!commands.complete(&request(3), "stale driver"));
    assert!(replacement.complete(receipt.id(), "done"));
    assert_eq!(run(receipt), Ok("done"));
    drop(commands);
    drop(replacement);
    let weak = Arc::downgrade(&retained);
    drop(retained);
    assert!(directory.evict_idle(&key));
    assert!(directory.get(&key).is_none());
    assert!(weak.upgrade().is_none());

    let recreated = directory.lane(key);
    let new_detail = recreated.attach_detail().unwrap();
    assert_ne!(old_detail, new_detail.generation());
    assert_eq!(
        recreated.offer_detail(old_detail, patch(1, 2, 1)),
        Err(IngressError::StaleGeneration)
    );
}

#[test]
fn passive_watches_get_async_notices_of_committed_detail_and_withdrawal() {
    let directory = directory(1, 1);
    let lane = directory.lane(key("a"));
    let mut first = lane.watch();
    let mut second = lane.watch();
    assert_eq!(run(first.changed()).status, DetailStatus::Dormant);
    assert_eq!(run(second.changed()).status, DetailStatus::Dormant);
    let mut driver = lane.attach_detail().unwrap();
    assert_eq!(run(first.changed()).status, DetailStatus::AwaitingBaseline);
    assert_eq!(run(second.changed()).status, DetailStatus::AwaitingBaseline);
    let generation = driver.generation();
    let (registered, ready) = mpsc::channel();
    let observer = thread::spawn(move || {
        let mut update = pin!(first.changed());
        run(poll_fn(|cx| {
            let result = update.as_mut().poll(cx);
            if result.is_pending() {
                let _ = registered.send(());
            }
            result
        }))
    });
    ready.recv_timeout(TIMEOUT).unwrap();
    lane.offer_detail(
        generation,
        DetailFrame::Baseline {
            revision: 0,
            value: 7,
        },
    )
    .unwrap();
    run(driver.apply_next(add)).unwrap();
    let view = observer.join().unwrap();
    assert_eq!(view.status, DetailStatus::Live);
    assert_eq!(*view.detail.unwrap().value, 7);
    drop(driver);
    let view = run(second.changed());
    assert_eq!(view.status, DetailStatus::Dormant);
    assert!(view.detail.is_none());
}
