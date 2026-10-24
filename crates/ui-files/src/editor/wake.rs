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
mod tests;
