use std::{
    sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context as TaskContext, Wake},
};

use gpui_kit::{AppContext as _, TestAppContext};

use super::*;

#[derive(Default)]
struct WakeCounter(AtomicUsize);
impl Wake for WakeCounter {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}
fn poll(admission: &mut Admission) -> Poll<Permit> {
    let waker = Waker::from(Arc::new(WakeCounter::default()));
    Pin::new(admission).poll(&mut TaskContext::from_waker(&waker))
}
fn acquire(pool: &Pool) -> Permit {
    let Poll::Ready(permit) = poll(&mut pool.acquire()) else {
        panic!("available permit")
    };
    permit
}

#[test]
fn admission_is_fifo_bounded_and_cancelled_waiters_do_not_block_successors() {
    let pool = Pool::new(2);
    let first = acquire(&pool);
    let second = acquire(&pool);
    let mut cancelled = pool.acquire();
    let mut next = pool.acquire();
    let wake = Arc::new(WakeCounter::default());
    let waker = Waker::from(wake.clone());
    assert!(
        Pin::new(&mut cancelled)
            .poll(&mut TaskContext::from_waker(&waker))
            .is_pending()
    );
    assert!(poll(&mut next).is_pending());
    drop(first);
    assert!(
        wake.0.load(Ordering::Relaxed) > 0,
        "releasing capacity wakes the first waiter"
    );
    assert!(
        Pin::new(&mut next)
            .poll(&mut TaskContext::from_waker(&waker))
            .is_pending(),
        "later work cannot overtake the FIFO head"
    );
    let before = wake.0.load(Ordering::Relaxed);
    drop(cancelled);
    assert!(
        wake.0.load(Ordering::Relaxed) > before,
        "removing the head wakes its successor"
    );
    let Poll::Ready(next) = poll(&mut next) else {
        panic!("cancelled head must wake successor")
    };
    assert_eq!(pool.0.lock().unwrap().active, 2);
    drop(next);
    drop(second);
    let state = pool.0.lock().unwrap();
    assert_eq!(state.active, 0);
    assert!(state.waiting.is_empty());
}

#[test]
fn cancelling_a_running_import_does_not_release_its_worker_permit_early() {
    let pool = Pool::new(1);
    let permit = acquire(&pool);
    let cancellation = Cancellation::default();
    let signal = cancellation.clone();
    let entered = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let started = entered.clone();
    let finished = release.clone();
    let worker = std::thread::spawn(move || {
        let _permit = permit;
        started.wait();
        finished.wait();
        assert!(cancellation.is_cancelled());
    });
    entered.wait();
    signal.cancel();
    let mut next = pool.acquire();
    assert!(
        poll(&mut next).is_pending(),
        "cancelled codec still owns admission until it returns"
    );
    release.wait();
    worker.join().unwrap();
    assert!(poll(&mut next).is_ready());
    assert_eq!(pool.0.lock().unwrap().active, 0);
}

#[derive(Default)]
struct Owner {
    work: Option<Work>,
    completed: bool,
}

#[gpui_kit::test]
fn removing_waiting_work_or_dropping_owner_releases_source_and_cancels_delivery(
    cx: &mut TestAppContext,
) {
    for drop_owner in [false, true] {
        let pool = Pool::new(1);
        let permit = acquire(&pool);
        let source = Arc::new(vec![0_u8; 1024]);
        let weak = Arc::downgrade(&source);
        let entered = Arc::new(AtomicUsize::new(0));
        let count = entered.clone();
        let owner = cx.new(|cx| Owner {
            work: Some(Work::spawn(
                pool.clone(),
                cx,
                move |_| {
                    count.fetch_add(1, Ordering::Relaxed);
                    source.len()
                },
                |owner: &mut Owner, _, _| owner.completed = true,
            )),
            completed: false,
        });
        cx.run_until_parked();
        assert_eq!(pool.0.lock().unwrap().waiting.len(), 1);
        assert!(weak.upgrade().is_some());
        if drop_owner {
            cx.update(|_| drop(owner));
        } else {
            owner.update(cx, |owner, _| owner.work = None);
            assert!(!owner.read_with(cx, |owner, _| owner.completed));
        }
        cx.run_until_parked();
        assert!(weak.upgrade().is_none());
        assert!(pool.0.lock().unwrap().waiting.is_empty());
        drop(permit);
        cx.run_until_parked();
        assert_eq!(entered.load(Ordering::Relaxed), 0);
    }
}

#[gpui_kit::test]
fn shared_pool_runs_successful_work_and_releases_failed_work(cx: &mut TestAppContext) {
    let pool = Pool::new(2);
    let a = cx.new(|cx| Owner {
        work: Some(Work::spawn(
            pool.clone(),
            cx,
            |_| Ok::<_, ()>(7),
            |owner: &mut Owner, result, _| {
                owner.completed = result == Ok(7);
                owner.work = None; // Production completion may remove its own job.
            },
        )),
        completed: false,
    });
    let b = cx.new(|cx| Owner {
        work: Some(Work::spawn(
            pool.clone(),
            cx,
            |_| Err::<(), _>("invalid"),
            |owner: &mut Owner, result, _| owner.completed = result.is_err(),
        )),
        completed: false,
    });
    cx.run_until_parked();
    assert!(a.read_with(cx, |owner, _| owner.completed));
    assert!(b.read_with(cx, |owner, _| owner.completed));
    assert_eq!(pool.0.lock().unwrap().active, 0);
    assert!(pool.0.lock().unwrap().waiting.is_empty());
}
