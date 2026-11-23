//! Shared execution budget for synchronous steps of async observation tasks.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use octarium_api::events::Wake;
use octarium_protocol::ChunkTarget;
use octarium_wire::error::{WireBackendError, WireErrorCode};
use tokio::sync::{Notify, Semaphore};

use crate::ipc::control::writer::{CloseReason, PreparedPayload, RESULT_DELIVERY_TIMEOUT, Writer};

pub(crate) const STREAM_STEP_THREADS: usize = 4;
static STEPS: Semaphore = Semaphore::const_new(STREAM_STEP_THREADS);

/// Acquire before submitting to Tokio's blocking pool. A step must finish or
/// return a retry; never put a subscription loop or an idle wait in here.
pub(super) async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let permit = STEPS
        .acquire()
        .await
        .expect("stream semaphore is never closed");
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        job()
    })
    .await
    .map_err(|error| eprintln!("subscription step failed: {error}"))
    .ok()
}

pub(super) fn callback(notify: &Arc<Notify>) -> Wake {
    let notify = notify.clone();
    Arc::new(move || notify.notify_one())
}

/// One waiter per Notify: notifications coalesce, including between an empty
/// source check and this wait. A timer is only for deadlines and sources that
/// do not publish all relevant topology/lease changes yet.
pub(super) async fn wait(
    stop: &AtomicBool,
    writer: &Writer,
    notify: &Notify,
    retry: Option<Duration>,
) -> bool {
    if stop.load(Ordering::Acquire) || writer.is_closed() {
        return false;
    }
    tokio::select! {
        () = writer.terminated() => return false,
        () = notify.notified() => {},
        () = async {
            if let Some(delay) = retry {
                tokio::time::sleep(delay).await;
            } else {
                std::future::pending::<()>().await;
            }
        } => {},
    }
    !stop.load(Ordering::Acquire) && !writer.is_closed()
}

/// Delivery waits own one pending frame, but no blocking permit. The caller
/// revalidates its subscription and scope on each nonblocking queue attempt.
/// An attempt may move the frame out only on success, or return it for retry.
pub(super) struct Delivery<'a> {
    pub writer: &'a Writer,
    pub stop: &'a AtomicBool,
    pub wake: &'a Notify,
}

impl Delivery<'_> {
    pub async fn frame(
        &self,
        frame: Vec<u8>,
        timeout: Duration,
        mut attempt: impl FnMut(&mut Option<Vec<u8>>) -> Result<(), WireBackendError>,
    ) -> Result<(), WireBackendError> {
        let deadline = tokio::time::Instant::now() + timeout;
        let mut pending = Some(frame);
        loop {
            if self.stop.load(Ordering::Acquire) || self.writer.is_closed() {
                return Err(WireBackendError::new(
                    WireErrorCode::NotOpen,
                    "observation closed",
                ));
            }
            match attempt(&mut pending) {
                Ok(()) if pending.is_none() => return Ok(()),
                Ok(()) => {}
                Err(error) if error.code == WireErrorCode::Busy => {}
                Err(error) => return Err(error),
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(WireBackendError::new(
                    WireErrorCode::Backpressure,
                    "observation frame could not be queued",
                ));
            }
            if !wait(
                self.stop,
                self.writer,
                self.wake,
                Some(remaining.min(Duration::from_millis(2))),
            )
            .await
            {
                return Err(WireBackendError::new(
                    WireErrorCode::NotOpen,
                    "observation closed",
                ));
            }
        }
    }

    pub async fn event(
        &self,
        id: u64,
        payload: PreparedPayload,
        frame_wait: Duration,
        chunk_failure: ChunkFailure,
        mut attempt: impl FnMut(&mut Option<Vec<u8>>) -> Result<(), WireBackendError>,
    ) -> Result<(), WireBackendError> {
        match payload {
            PreparedPayload::Frame(frame) => self.frame(frame, frame_wait, attempt).await,
            PreparedPayload::Chunked(bytes) => {
                let target = ChunkTarget::Event(id);
                let (timeout, close) = match chunk_failure {
                    ChunkFailure::Resync => (frame_wait, false),
                    ChunkFailure::CloseLane => (RESULT_DELIVERY_TIMEOUT, true),
                };
                for frame in self.writer.event_fragments(&target, &bytes)? {
                    let result = match frame {
                        Ok(frame) => self.frame(frame, timeout, &mut attempt).await,
                        Err(error) => Err(error),
                    };
                    if let Err(error) = result {
                        if close && error.code != WireErrorCode::NotOpen {
                            self.writer.close(CloseReason::PeerStoppedReading);
                        }
                        return Err(error);
                    }
                    tokio::task::consume_budget().await;
                }
                Ok(())
            }
        }
    }
}

pub(super) enum ChunkFailure {
    /// The stream can discard a partial event via a stream-local barrier.
    Resync,
    /// Keep the existing policy of closing the lane on partial delivery loss.
    CloseLane,
}

pub(super) fn queue(writer: &Writer, pending: &mut Option<Vec<u8>>) {
    *pending = writer
        .try_enqueue_guarded_or_return(pending.take().expect("pending frame"))
        .err();
}

#[cfg(test)]
mod tests;
