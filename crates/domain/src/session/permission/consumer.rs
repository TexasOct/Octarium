//! A responding client explicitly holds interest. Event subscription and focus
//! are not permission-response authority. A lost interest epoch never revives.
use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

#[derive(Clone, Default, Debug)]
pub struct PermissionConsumer {
    state: Arc<Mutex<State>>,
}
#[derive(Default, Debug)]
struct State {
    count: usize,
    epoch: u64,
    next_waiter: u64,
    waiters: HashMap<u64, Waker>,
}
/// Keep on the shared responding controller, not each visible tab or subscription.
pub struct PermissionConsumerGuard {
    consumer: PermissionConsumer,
}
impl PermissionConsumer {
    pub fn acquire(&self) -> PermissionConsumerGuard {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.count = state
            .count
            .checked_add(1)
            .expect("permission consumer count exhausted");
        if state.count == 1 {
            state.epoch = state
                .epoch
                .checked_add(1)
                .expect("permission consumer epoch exhausted");
        }
        PermissionConsumerGuard {
            consumer: self.clone(),
        }
    }
    /// The epoch is nonzero only while an explicit responding owner exists.
    pub fn current(&self) -> Option<u64> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.count > 0).then_some(state.epoch)
    }
    /// Linearize a short decision enqueue with withdrawal. The closure must not
    /// block or call back into this consumer.
    pub fn with_current<T>(&self, epoch: u64, action: impl FnOnce() -> T) -> Option<T> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.count > 0 && state.epoch == epoch).then(action)
    }
    pub fn revoked(&self, epoch: u64) -> impl Future<Output = ()> + Send + '_ {
        Revoked {
            consumer: self,
            epoch,
            waiter: None,
        }
    }
}
impl Drop for PermissionConsumerGuard {
    fn drop(&mut self) {
        let waiters = {
            let mut state = self
                .consumer
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            state.count -= 1;
            if state.count != 0 {
                return;
            }
            state.epoch = state
                .epoch
                .checked_add(1)
                .expect("permission consumer epoch exhausted");
            std::mem::take(&mut state.waiters)
        };
        for waker in waiters.into_values() {
            waker.wake();
        }
    }
}
struct Revoked<'a> {
    consumer: &'a PermissionConsumer,
    epoch: u64,
    waiter: Option<u64>,
}
impl Future for Revoked<'_> {
    type Output = ();
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let this = self.get_mut();
        let mut state = this
            .consumer
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if state.count == 0 || state.epoch != this.epoch {
            return Poll::Ready(());
        }
        let id = *this.waiter.get_or_insert_with(|| {
            state.next_waiter = state
                .next_waiter
                .checked_add(1)
                .expect("permission waiter sequence exhausted");
            state.next_waiter
        });
        state.waiters.insert(id, cx.waker().clone());
        Poll::Pending
    }
}
impl Drop for Revoked<'_> {
    fn drop(&mut self) {
        if let Some(id) = self.waiter {
            self.consumer
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .waiters
                .remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interest_is_shared_and_an_old_epoch_does_not_revive() {
        let consumer = PermissionConsumer::default();
        assert_eq!(consumer.current(), None);
        let a = consumer.acquire();
        let epoch = consumer.current().unwrap();
        let b = consumer.acquire();
        drop(a);
        assert_eq!(consumer.current(), Some(epoch));
        drop(b);
        assert_eq!(consumer.current(), None);
        let _new = consumer.acquire();
        assert_ne!(consumer.current(), Some(epoch));
        let mut future = std::pin::pin!(consumer.revoked(epoch));
        assert!(matches!(
            future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop())),
            Poll::Ready(())
        ));
    }
}
