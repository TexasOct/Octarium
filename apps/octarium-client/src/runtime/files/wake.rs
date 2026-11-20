//! One coalesced publication hint for the window's Files task. The accepted
//! snapshot still travels through `Latest`, not through this notification.
use std::{
    future::poll_fn,
    sync::Mutex,
    task::{Poll, Waker},
};

use octarium_sync::PoisonExt;

#[derive(Default)]
pub(crate) struct FilesWake(Mutex<State>);

#[derive(Default)]
struct State {
    pending: bool,
    waiter: Option<Waker>,
}

impl FilesWake {
    pub fn notify(&self) {
        let waiter = {
            let mut state = self.0.lock_or_recover();
            state.pending = true;
            state.waiter.take()
        };
        if let Some(waiter) = waiter {
            waiter.wake();
        }
    }

    pub async fn notified(&self) {
        poll_fn(|cx| {
            let mut state = self.0.lock_or_recover();
            if std::mem::take(&mut state.pending) {
                state.waiter = None;
                Poll::Ready(())
            } else {
                match &mut state.waiter {
                    Some(waiter) => waiter.clone_from(cx.waker()),
                    None => state.waiter = Some(cx.waker().clone()),
                }
                Poll::Pending
            }
        })
        .await;
    }
}

#[cfg(test)]
mod tests {
    use std::{
        future::Future,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        task::{Context, Wake},
    };

    use super::*;

    #[test]
    fn publications_latch_before_listening_and_coalesce_while_waiting() {
        #[derive(Default)]
        struct Count(AtomicUsize);
        impl Wake for Count {
            fn wake(self: Arc<Self>) {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
        let count = Arc::new(Count::default());
        let waker = Waker::from(count.clone());
        let mut cx = Context::from_waker(&waker);
        let notice = FilesWake::default();
        notice.notify();
        notice.notify();
        assert_eq!(
            std::pin::pin!(notice.notified()).poll(&mut cx),
            Poll::Ready(())
        );
        let mut next = std::pin::pin!(notice.notified());
        assert_eq!(next.as_mut().poll(&mut cx), Poll::Pending);
        notice.notify();
        notice.notify();
        assert_eq!(count.0.load(Ordering::Relaxed), 1);
        assert_eq!(next.poll(&mut cx), Poll::Ready(()));
    }
}
