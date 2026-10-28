//! FIFO admission and cancellation for attachment reads/validation/conversion.
//! A permit follows the synchronous worker, not its UI waiter: dropping a panel
//! cannot start extra decoders while a cancelled codec is still returning.
use std::{
    collections::VecDeque,
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    task::{Poll, Waker},
};

use gpui_kit::{Context, Task};

const MAX_IMPORTS: usize = 2;

#[derive(Clone)]
pub(super) struct Pool(Arc<Mutex<State>>);
struct State {
    active: usize,
    limit: usize,
    next: u64,
    waiting: VecDeque<(u64, Waker)>,
}

impl Pool {
    fn new(limit: usize) -> Self {
        assert!(limit > 0);
        Self(Arc::new(Mutex::new(State {
            active: 0,
            limit,
            next: 0,
            waiting: VecDeque::new(),
        })))
    }

    pub(super) fn shared() -> Self {
        static POOL: OnceLock<Pool> = OnceLock::new();
        POOL.get_or_init(|| Self::new(MAX_IMPORTS)).clone()
    }

    fn acquire(&self) -> Admission {
        Admission {
            pool: self.clone(),
            ticket: None,
        }
    }

    #[cfg(test)]
    pub(super) fn hold_capacity(&self) -> impl Drop {
        let mut held = Vec::new();
        let limit = self.0.lock().expect("admission").limit;
        for _ in 0..limit {
            let mut admission = self.acquire();
            let mut cx = std::task::Context::from_waker(Waker::noop());
            let Poll::Ready(permit) = Pin::new(&mut admission).poll(&mut cx) else {
                panic!("free test pool")
            };
            held.push(permit);
        }
        held
    }

    #[cfg(test)]
    pub(super) fn waiting_count(&self) -> usize {
        self.0.lock().expect("admission").waiting.len()
    }

    fn wake_available(&self) {
        // Wake outside the lock: executors are allowed to poll reentrantly.
        let wakes: Vec<_> = {
            let state = self.0.lock().expect("image import admission poisoned");
            state
                .waiting
                .iter()
                .take(state.limit - state.active)
                .map(|(_, wake)| wake.clone())
                .collect()
        };
        for wake in wakes {
            wake.wake();
        }
    }
}

struct Admission {
    pool: Pool,
    ticket: Option<u64>,
}
impl Future for Admission {
    type Output = Permit;

    fn poll(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Permit> {
        let pool = self.pool.clone();
        let mut state = pool.0.lock().expect("image import admission poisoned");
        let ticket = *self.ticket.get_or_insert_with(|| {
            state.next = state
                .next
                .checked_add(1)
                .expect("image import sequence exhausted");
            let ticket = state.next;
            state.waiting.push_back((ticket, cx.waker().clone()));
            ticket
        });
        if state.active < state.limit && state.waiting.front().is_some_and(|(id, _)| *id == ticket)
        {
            state.waiting.pop_front();
            state.active += 1;
            self.ticket = None;
            drop(state);
            pool.wake_available();
            Poll::Ready(Permit(pool))
        } else {
            let (_, wake) = state
                .waiting
                .iter_mut()
                .find(|(id, _)| *id == ticket)
                .expect("registered import");
            if !wake.will_wake(cx.waker()) {
                *wake = cx.waker().clone();
            }
            Poll::Pending
        }
    }
}
impl Drop for Admission {
    fn drop(&mut self) {
        if let Some(ticket) = self.ticket.take() {
            self.pool
                .0
                .lock()
                .expect("image import admission poisoned")
                .waiting
                .retain(|(id, _)| *id != ticket);
            self.pool.wake_available();
        }
    }
}
struct Permit(Pool);
impl Drop for Permit {
    fn drop(&mut self) {
        self.0
            .0
            .lock()
            .expect("image import admission poisoned")
            .active -= 1;
        self.0.wake_available();
    }
}

#[derive(Clone, Default)]
pub(super) struct Cancellation(Arc<AtomicBool>);
impl Cancellation {
    pub(super) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

pub(super) struct Work {
    cancellation: Cancellation,
    _task: Task<()>,
}
impl Work {
    pub(super) fn spawn<T: 'static, R: Send + 'static>(
        pool: Pool,
        cx: &mut Context<T>,
        work: impl FnOnce(&Cancellation) -> R + Send + 'static,
        complete: impl FnOnce(&mut T, R, &mut Context<T>) + 'static,
    ) -> Self {
        let cancellation = Cancellation::default();
        let cancelled = cancellation.clone();
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |weak, cx| {
            let permit = pool.acquire().await;
            let result = executor
                .spawn(async move {
                    let _permit = permit;
                    if cancelled.is_cancelled() {
                        return None;
                    }
                    let result = work(&cancelled);
                    (!cancelled.is_cancelled()).then_some(result)
                })
                .await;
            if let Some(result) = result {
                let _ = weak.update(cx, |owner, cx| complete(owner, result, cx));
            }
        });
        Self {
            cancellation,
            _task: task,
        }
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        self.cancellation.0.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests;
