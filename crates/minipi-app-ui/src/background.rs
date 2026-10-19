use std::future::poll_fn;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
#[cfg(test)]
use std::thread;

/// A worker posts at most one pending wake. The background executor waits for
/// it without occupying a thread, then the foreground schedules a GPUI frame.
pub struct SessionFrameWake {
    sender: SyncSender<()>,
    waiter: Arc<Mutex<Option<Waker>>>,
    // GPUI's headless scheduler refuses a runnable enqueued from an OS
    // worker. Tests forward only wake tokens already posted by a worker.
    #[cfg(test)]
    scheduler_thread: thread::ThreadId,
    #[cfg(test)]
    worker_wake_pending: std::sync::atomic::AtomicBool,
}

impl SessionFrameWake {
    /// Headless GPUI cannot enqueue a foreground task from an OS thread, so a
    /// test may hand one worker-posted wake to the test scheduler. A full slot
    /// still counts as a pending wake: the channel token the slot already holds
    /// reports the same coalesced wake.
    #[cfg(test)]
    pub fn deliver_worker_wake(&self) -> bool {
        if !self
            .worker_wake_pending
            .swap(false, std::sync::atomic::Ordering::AcqRel)
        {
            return false;
        }
        if let Some(waiter) = self.waiter.lock().unwrap().take() {
            waiter.wake();
        }
        true
    }

    pub fn send(&self) {
        #[cfg(test)]
        if thread::current().id() != self.scheduler_thread {
            self.worker_wake_pending
                .store(true, std::sync::atomic::Ordering::Release);
        }
        match self.sender.try_send(()) {
            Ok(()) => {
                #[cfg(test)]
                if thread::current().id() != self.scheduler_thread {
                    return;
                }
                if let Some(waiter) = self.waiter.lock().unwrap().take() {
                    waiter.wake();
                }
            }
            Err(TrySendError::Full(()) | TrySendError::Disconnected(())) => {}
        }
    }
}

pub struct SessionFrameReceiver {
    receiver: Receiver<()>,
    waiter: Arc<Mutex<Option<Waker>>>,
}

impl SessionFrameReceiver {
    pub async fn recv(&mut self) -> bool {
        poll_fn(move |cx| {
            match self.receiver.try_recv() {
                Ok(()) => return Poll::Ready(true),
                Err(TryRecvError::Disconnected) => return Poll::Ready(false),
                Err(TryRecvError::Empty) => {}
            }
            // Register first, then check again: a worker may send while the
            // receiver is being parked. The channel token is never lost.
            *self.waiter.lock().unwrap() = Some(cx.waker().clone());
            match self.receiver.try_recv() {
                Ok(()) => {
                    self.waiter.lock().unwrap().take();
                    Poll::Ready(true)
                }
                Err(TryRecvError::Disconnected) => Poll::Ready(false),
                Err(TryRecvError::Empty) => Poll::Pending,
            }
        })
        .await
    }
}

pub fn session_frame_channel() -> (Arc<SessionFrameWake>, SessionFrameReceiver) {
    let (sender, receiver) = mpsc::sync_channel(1);
    let waiter = Arc::new(Mutex::new(None));
    (
        Arc::new(SessionFrameWake {
            sender,
            waiter: Arc::clone(&waiter),
            #[cfg(test)]
            scheduler_thread: thread::current().id(),
            #[cfg(test)]
            worker_wake_pending: std::sync::atomic::AtomicBool::new(false),
        }),
        SessionFrameReceiver { receiver, waiter },
    )
}

#[cfg(test)]
mod tests {
    use super::session_frame_channel;
    #[test]
    fn channel_tokens_collapse_even_without_a_waiting_view() {
        let (wake, receiver) = session_frame_channel();
        for _ in 0..128 {
            wake.send();
        }
        assert_eq!(receiver.receiver.try_recv(), Ok(()));
        assert_eq!(
            receiver.receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        );
    }
}
