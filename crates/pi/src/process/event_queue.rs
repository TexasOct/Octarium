//! Bounded event transport shared by the Pi supervisor's producers.
//!
//! Replaces `std::sync::mpsc::sync_channel` on the event path so that:
//!
//! * a producer that finds the queue full **waits** and is woken the moment the consumer frees a
//!   slot, instead of retrying on a fixed 20 ms timer;
//! * a producer still abandons undeliverable output once the process is reaped (`wake_producers`
//!   releases the wait, the abort predicate decides), so no reader thread waits forever after a
//!   stop.
//!
//! The public shape mirrors `std::sync::mpsc` (`try_send`/`send`/`try_recv`
//! results), so the supervisor's contract does not change.

use std::{
    collections::VecDeque,
    fmt,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        mpsc::{SendError, TryRecvError, TrySendError},
    },
};

/// Bounded FIFO shared by every producer of one generation and its consumer.
pub(super) struct EventQueue<T> {
    state: Mutex<State<T>>,
    /// Signals producers when a slot frees or the queue closes.
    space: Condvar,
    ready: Condvar,
}

struct State<T> {
    items: VecDeque<T>,
    capacity: usize,
    closed: bool,
}

impl<T> EventQueue<T> {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            state: Mutex::new(State {
                items: VecDeque::with_capacity(capacity.min(64)),
                capacity,
                closed: false,
            }),
            space: Condvar::new(),
            ready: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Enqueue without blocking. Never invokes client code under the lock.
    pub(super) fn try_send(&self, item: T) -> Result<(), TrySendError<T>> {
        let mut state = self.lock();
        if state.closed {
            return Err(TrySendError::Disconnected(item));
        }
        if state.items.len() >= state.capacity {
            return Err(TrySendError::Full(item));
        }
        state.items.push_back(item);
        self.ready.notify_one();
        Ok(())
    }

    /// Enqueue once space exists, waiting on the queue rather than a timer.
    ///
    /// `abort` is re-evaluated every time the wait is released; returning `true`
    /// abandons the item, which the caller treats exactly like a closed queue.
    /// This is how a reaped process stops backpressure from pinning a reader.
    pub(super) fn send_blocking(
        &self,
        item: T,
        mut abort: impl FnMut(&T) -> bool,
    ) -> Result<(), SendError<T>> {
        let mut state = self.lock();
        loop {
            if state.closed {
                return Err(SendError(item));
            }
            if state.items.len() < state.capacity {
                state.items.push_back(item);
                self.ready.notify_one();
                return Ok(());
            }
            if abort(&item) {
                return Err(SendError(item));
            }
            state = self
                .space
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Dequeue without blocking. Frees one slot and releases one producer.
    pub(super) fn try_recv(&self) -> Result<T, TryRecvError> {
        let mut state = self.lock();
        let Some(item) = state.items.pop_front() else {
            return if state.closed {
                Err(TryRecvError::Disconnected)
            } else {
                Err(TryRecvError::Empty)
            };
        };
        drop(state);
        self.space.notify_one();
        Ok(item)
    }

    /// Release every waiting producer so it can re-evaluate its abort predicate.
    /// Called when a process is reaped and when the consumer goes away.
    pub(super) fn wake_producers(&self) {
        // The abort flag lives outside this queue. Serialize notification with
        // the predicate check and Condvar::wait's atomic unlock, or a reap can
        // notify between those operations and leave the producer asleep.
        let _state = self.lock();
        self.space.notify_all();
    }

    /// Close the queue and release blocked producers. Buffered items can still
    /// be drained by the consumer.
    pub(super) fn close(&self) {
        self.lock().closed = true;
        self.space.notify_all();
        self.ready.notify_all();
    }
}

/// Consumer half. One supervisor owns one receiver for all sessions.
pub(super) struct EventReceiver<T> {
    queue: Arc<EventQueue<T>>,
}

impl<T> EventReceiver<T> {
    pub(super) fn new(queue: Arc<EventQueue<T>>) -> Self {
        Self { queue }
    }

    pub(super) fn try_recv(&self) -> Result<T, TryRecvError> {
        self.queue.try_recv()
    }

    pub(super) fn recv_timeout(
        &self,
        timeout: std::time::Duration,
    ) -> Result<T, std::sync::mpsc::RecvTimeoutError> {
        let state = self.queue.lock();
        let (mut state, _) = self
            .queue
            .ready
            .wait_timeout_while(state, timeout, |state| {
                state.items.is_empty() && !state.closed
            })
            .unwrap_or_else(PoisonError::into_inner);
        let item = state.items.pop_front().ok_or(if state.closed {
            std::sync::mpsc::RecvTimeoutError::Disconnected
        } else {
            std::sync::mpsc::RecvTimeoutError::Timeout
        })?;
        drop(state);
        self.queue.space.notify_one();
        Ok(item)
    }
    pub(super) fn close(&self) {
        self.queue.close();
    }
}

impl<T> fmt::Debug for EventQueue<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventQueue").finish_non_exhaustive()
    }
}

impl<T> fmt::Debug for EventReceiver<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventReceiver").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
