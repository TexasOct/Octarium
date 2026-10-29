use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Wake, Waker},
};

use super::{CompletionWake, Wait};
struct Counter(AtomicUsize);
impl Wake for Counter {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}
#[test]
fn pending_wait_does_not_spin_and_notifications_coalesce() {
    let signal = CompletionWake::default();
    let counter = Arc::new(Counter(AtomicUsize::new(0)));
    let waker = Waker::from(counter.clone());
    let mut cx = Context::from_waker(&waker);
    let mut wait = Wait(signal.clone());
    assert!(Pin::new(&mut wait).poll(&mut cx).is_pending());
    assert_eq!(counter.0.load(Ordering::SeqCst), 0);
    signal.notify();
    signal.notify();
    assert_eq!(counter.0.load(Ordering::SeqCst), 1);
    assert!(Pin::new(&mut wait).poll(&mut cx).is_ready());
    assert!(Pin::new(&mut wait).poll(&mut cx).is_pending());
}
