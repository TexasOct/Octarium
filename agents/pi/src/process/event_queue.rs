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
//!
//! Besides the item count, every queued item carries an explicit byte charge so
//! one large record cannot occupy the shared receiver's residency budget behind
//! a bounded number of small diagnostics.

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
    space_wake: tokio::sync::watch::Sender<u64>,
    ready: Condvar,
}

struct State<T> {
    items: VecDeque<(T, usize, bool)>,
    history_capacity: usize,
    history_byte_capacity: usize,
    history_count: usize,
    history_bytes: usize,
    /// Sum of the charges of the resident items.
    bytes: usize,
    capacity: usize,
    byte_capacity: usize,
    closed: bool,
}

impl<T> State<T> {
    /// Remove the oldest item and debit exactly the charge it was admitted with.
    ///
    /// The charge travels with the item so a consumer that parks it elsewhere can
    /// keep the same residency accounting as the queue did.
    fn pop(&mut self) -> Option<(T, usize)> {
        let (item, bytes, reserved) = self.items.pop_front()?;
        self.debit(bytes, reserved);
        Some((item, bytes))
    }

    fn debit(&mut self, bytes: usize, reserved: bool) {
        self.bytes -= bytes;
        if reserved {
            self.history_count -= 1;
            self.history_bytes -= bytes;
        }
    }

    fn push(&mut self, item: T, bytes: usize, reserved: bool) {
        self.items.push_back((item, bytes, reserved));
        self.bytes += bytes;
        if reserved {
            self.history_count += 1;
            self.history_bytes += bytes;
        }
    }

    fn fits(&self, bytes: usize) -> bool {
        self.items.len() - self.history_count < self.capacity
            && bytes <= self.byte_capacity - (self.bytes - self.history_bytes)
    }

    fn fits_history_reserve(&self, bytes: usize) -> bool {
        self.history_count < self.history_capacity
            && bytes <= self.history_byte_capacity - self.history_bytes
    }
}

impl<T> EventQueue<T> {
    /// Pop the borrowed head only when `admit` accepts it under this lock.
    ///
    /// A refusal returns `None` and leaves the head, its charge and the suffix
    /// exactly as the producers left them.
    fn admit_front(
        state: &mut State<T>,
        admit: impl FnOnce(&T, usize) -> bool,
    ) -> Option<(T, usize)> {
        let (head, bytes, _) = state.items.front()?;
        if !admit(head, *bytes) {
            return None;
        }
        state.pop()
    }

    #[cfg(test)]
    pub(super) fn new(capacity: usize, byte_capacity: usize) -> Self {
        Self::with_history_reserve(capacity, byte_capacity, 0, 0)
    }

    pub(super) fn with_history_reserve(
        capacity: usize,
        byte_capacity: usize,
        history_capacity: usize,
        history_byte_capacity: usize,
    ) -> Self {
        assert!(byte_capacity.checked_add(history_byte_capacity).is_some());
        let (space_wake, _) = tokio::sync::watch::channel(0u64);
        Self {
            state: Mutex::new(State {
                items: VecDeque::with_capacity(capacity.min(64)),
                history_capacity,
                history_byte_capacity,
                history_count: 0,
                history_bytes: 0,
                bytes: 0,
                capacity,
                byte_capacity,
                closed: false,
            }),
            space: Condvar::new(),
            space_wake,
            ready: Condvar::new(),
        }
    }

    fn notify_space(&self) {
        self.space.notify_all();
        self.space_wake
            .send_modify(|seq| *seq = seq.wrapping_add(1));
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Enqueue without blocking. Never invokes client code under the lock.
    /// An item that cannot fit the byte budget is refused exactly like one that
    /// finds no free slot; `bytes` is the caller's measured source charge.
    pub(super) fn try_send(&self, item: T, bytes: usize) -> Result<(), TrySendError<T>> {
        let mut state = self.lock();
        if state.closed {
            return Err(TrySendError::Disconnected(item));
        }
        if !state.fits(bytes) {
            return Err(TrySendError::Full(item));
        }
        state.push(item, bytes, false);
        self.ready.notify_one();
        Ok(())
    }

    /// Enqueue once space exists, waiting on the queue rather than a timer.
    ///
    /// `abort` is re-evaluated every time the wait is released; returning `true`
    /// abandons the item, which the caller treats exactly like a closed queue.
    /// This is how a reaped process stops backpressure from pinning a reader.
    #[cfg(test)]
    pub(super) fn send_blocking(
        &self,
        item: T,
        bytes: usize,
        abort: impl FnMut(&T) -> bool,
    ) -> Result<(), SendError<T>> {
        self.send_blocking_with_history_reserve(item, bytes, false, abort)
    }

    /// Extra admission for a decoded history reply. It is appended to the same
    /// FIFO, so normal polling and same-session ordering are unchanged.
    #[cfg(any(not(unix), test))]
    pub(super) fn send_blocking_with_history_reserve(
        &self,
        item: T,
        bytes: usize,
        history_reply: bool,
        mut abort: impl FnMut(&T) -> bool,
    ) -> Result<(), SendError<T>> {
        let mut state = self.lock();
        loop {
            if state.closed {
                return Err(SendError(item));
            }
            // No pop can ever admit an item larger than the whole budget, so
            // waiting for space would never succeed.
            if bytes > state.byte_capacity {
                return Err(SendError(item));
            }
            let ordinary = state.fits(bytes);
            if ordinary || (history_reply && state.fits_history_reserve(bytes)) {
                state.push(item, bytes, !ordinary);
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

    #[cfg(unix)]
    pub(super) async fn send_async_with_history_reserve(
        &self,
        item: T,
        bytes: usize,
        history_reply: bool,
        mut abort: impl FnMut(&T) -> bool,
    ) -> Result<(), SendError<T>> {
        let mut space_rx = self.space_wake.subscribe();
        loop {
            space_rx.borrow_and_update();
            {
                let mut state = self.lock();
                if state.closed {
                    return Err(SendError(item));
                }
                if bytes > state.byte_capacity {
                    return Err(SendError(item));
                }
                let ordinary = state.fits(bytes);
                if ordinary || (history_reply && state.fits_history_reserve(bytes)) {
                    state.push(item, bytes, !ordinary);
                    self.ready.notify_one();
                    return Ok(());
                }
                if abort(&item) {
                    return Err(SendError(item));
                }
            }
            if space_rx.changed().await.is_err() {
                return Err(SendError(item));
            }
        }
    }

    /// Dequeue without blocking. Frees one slot and releases every producer.
    ///
    /// A wake can select a producer whose larger item still cannot fit while a
    /// smaller one could, so the freed space is announced to all of them; each
    /// re-evaluates its own charge under the lock.
    ///
    /// Retained for the queue's direct tests; the supervisor drains through the
    /// charged admission path instead.
    #[cfg(test)]
    pub(super) fn try_recv(&self) -> Result<T, TryRecvError> {
        let mut state = self.lock();
        let Some((item, _bytes)) = state.pop() else {
            return if state.closed {
                Err(TryRecvError::Disconnected)
            } else {
                Err(TryRecvError::Empty)
            };
        };
        drop(state);
        self.notify_space();
        Ok(item)
    }

    /// Dequeue without blocking only when `admit` accepts the borrowed head.
    ///
    /// `admit` inspects only the head and the charge it was admitted with; it
    /// must be a bounded, non-reentrant comparison that never waits, scans the
    /// queue, copies the payload or calls back into external code. A refusal
    /// returns `Ok(None)` and changes neither the head, its suffix, the count,
    /// the byte residency nor the producers' notification.
    pub(super) fn try_recv_if(
        &self,
        admit: impl FnOnce(&T, usize) -> bool,
    ) -> Result<Option<(T, usize)>, TryRecvError> {
        let mut state = self.lock();
        if state.items.is_empty() {
            return if state.closed {
                Err(TryRecvError::Disconnected)
            } else {
                Err(TryRecvError::Empty)
            };
        }
        let admitted = Self::admit_front(&mut state, admit);
        drop(state);
        if admitted.is_some() {
            self.notify_space();
        }
        Ok(admitted)
    }

    /// Test-only scalar residency view; no payload is copied or exposed.
    #[cfg(test)]
    pub(crate) fn queued_bytes(&self) -> usize {
        self.lock().bytes
    }

    /// Release every waiting producer so it can re-evaluate its abort predicate.
    /// Called when a process is reaped and when the consumer goes away.
    pub(super) fn wake_producers(&self) {
        // The abort flag lives outside this queue. Serialize notification with
        // the predicate check and wait's atomic release, or a reap can notify
        // between those operations and leave the producer asleep.
        let _state = self.lock();
        self.notify_space();
    }

    /// Close the queue and release blocked producers. Buffered items can still
    /// be drained by the consumer.
    pub(super) fn close(&self) {
        self.lock().closed = true;
        self.notify_space();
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

    /// Test-only unbounded receive, the counterpart of [`Self::try_recv_if`]
    /// without an admission decision.
    #[cfg(test)]
    pub(super) fn try_recv(&self) -> Result<T, TryRecvError> {
        self.queue.try_recv()
    }

    /// The nonblocking counterpart of [`Self::recv_timeout_if`]: decide about
    /// the borrowed head without waiting, and keep it in place on a refusal.
    pub(super) fn try_recv_if(
        &self,
        admit: impl FnOnce(&T, usize) -> bool,
    ) -> Result<Option<(T, usize)>, TryRecvError> {
        self.queue.try_recv_if(admit)
    }

    /// Inspect only the first record in one lane of the bounded resident queue.
    /// An earlier record in that lane fences the reply.
    pub(super) fn take_first_in_lane(
        &self,
        same_lane: impl Fn(&T) -> bool,
        admit: impl FnOnce(&T, usize) -> bool,
    ) -> Option<T> {
        let mut state = self.queue.state.try_lock().ok()?;
        let index = state
            .items
            .iter()
            .position(|(item, _, _)| same_lane(item))?;
        let (item, bytes, _) = &state.items[index];
        if !admit(item, *bytes) {
            return None;
        }
        let (item, bytes, reserved) = state.items.remove(index)?;
        state.debit(bytes, reserved);
        drop(state);
        self.queue.notify_space();
        Some(item)
    }

    /// Wait up to `timeout` for a receivable head, then decide while locked.
    ///
    /// The returned tuple carries the item with the charge it was admitted under,
    /// unchanged from the producer's measurement. `admit` inspects only the
    /// borrowed head and that charge; it must be a bounded, non-reentrant
    /// comparison that never waits, scans the queue, copies the payload or calls
    /// back into external code. A refusal returns `Ok(None)` and leaves the head,
    /// its suffix, the count, the byte residency and the producers' notification
    /// untouched, so an unadmitted head is still exactly the same pending receive.
    pub(super) fn recv_timeout_if(
        &self,
        timeout: std::time::Duration,
        admit: impl FnOnce(&T, usize) -> bool,
    ) -> Result<Option<(T, usize)>, std::sync::mpsc::RecvTimeoutError> {
        let state = self.queue.lock();
        let (mut state, _) = self
            .queue
            .ready
            .wait_timeout_while(state, timeout, |state| {
                state.items.is_empty() && !state.closed
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.items.is_empty() {
            return if state.closed {
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
            } else {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            };
        }
        let admitted = EventQueue::admit_front(&mut state, admit);
        drop(state);
        if admitted.is_some() {
            self.queue.notify_space();
        }
        Ok(admitted)
    }

    #[cfg(test)]
    pub(crate) fn queued_bytes(&self) -> usize {
        self.queue.queued_bytes()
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
