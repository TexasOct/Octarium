//! Coalesced completion wake with no blocking receive or self-wake loop.
use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};
#[derive(Default)]
struct State {
    ready: bool,
    waiter: Option<Waker>,
}
#[derive(Clone, Default)]
pub(super) struct CompletionWake(Arc<Mutex<State>>);
impl CompletionWake {
    pub fn notify(&self) {
        let waiter = {
            let mut state = self.0.lock().expect("completion wake");
            state.ready = true;
            state.waiter.take()
        };
        if let Some(waiter) = waiter {
            waiter.wake();
        }
    }
    pub async fn wait(&self) {
        Wait(self.clone()).await
    }
}
struct Wait(CompletionWake);
impl Future for Wait {
    type Output = ();
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.0.0.lock().expect("completion wake");
        if state.ready {
            state.ready = false;
            Poll::Ready(())
        } else {
            state.waiter = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CompletionWake, Wait};
    use std::{
        future::Future,
        pin::Pin,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        task::{Context, Wake, Waker},
    };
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
}
