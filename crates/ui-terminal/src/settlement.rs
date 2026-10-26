//! Physical launch ownership independent of the view that displays it.
use std::{
    sync::{Arc, Condvar, Mutex},
    time::Instant,
};

use crate::runtime::TerminalRuntime;

struct State<R> {
    result: Option<Result<Arc<R>, String>>,
    closing: bool,
    waiter: Option<std::task::Waker>,
}
pub struct StartSettlement<R: TerminalRuntime>(Arc<(Mutex<State<R>>, Condvar)>);
impl<R: TerminalRuntime> Clone for StartSettlement<R> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<R: TerminalRuntime> StartSettlement<R> {
    pub(crate) fn closing(&self) -> bool {
        self.0.0.lock().unwrap().closing
    }
    /// Physical completion is independent of launch/shutdown success.
    pub fn cleanup_finished(&self) -> bool {
        let result = self.0.0.lock().unwrap().result.clone();
        match result {
            Some(Ok(runtime)) => runtime.cleanup_finished(),
            Some(Err(_)) => true,
            None => false,
        }
    }
    pub(crate) fn pending() -> Self {
        Self(Arc::new((
            Mutex::new(State {
                result: None,
                closing: false,
                waiter: None,
            }),
            Condvar::new(),
        )))
    }
    pub(crate) fn complete(&self, result: Result<Arc<R>, String>) {
        let mut state = self.0.0.lock().unwrap();
        if state.closing
            && let Ok(runtime) = &result
        {
            runtime.request_shutdown();
        }
        state.result = Some(result);
        if let Some(waiter) = state.waiter.take() {
            waiter.wake();
        }
        self.0.1.notify_all();
    }
    pub(crate) async fn result(&self) -> Result<Arc<R>, String> {
        std::future::poll_fn(|cx| {
            let mut state = self.0.0.lock().unwrap();
            if let Some(result) = &state.result {
                std::task::Poll::Ready(result.clone())
            } else {
                state.waiter = Some(cx.waker().clone());
                std::task::Poll::Pending
            }
        })
        .await
    }
    pub fn request_close(&self) {
        let mut state = self.0.0.lock().unwrap();
        if !state.closing {
            state.closing = true;
            if let Some(Ok(runtime)) = &state.result {
                runtime.request_shutdown();
            }
        }
    }
    /// Blocking worker-only join; timeout retains the original pending result.
    /// A launch error is returned verbatim; success requires actual runtime cleanup.
    pub fn shutdown_until(&self, deadline: Instant) -> Result<(), String> {
        self.request_close();
        let mut state = self.0.0.lock().unwrap();
        while state.result.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("terminal launch still pending at deadline".into());
            }
            state = self.0.1.wait_timeout(state, remaining).unwrap().0;
        }
        let result = state.result.as_ref().unwrap().clone();
        drop(state);
        result?.shutdown_until(deadline)
    }
}
