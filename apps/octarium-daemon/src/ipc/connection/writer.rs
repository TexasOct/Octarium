//! One physical writer, with a small independent Pong reserve.
//!
//! Only Pong may overtake business FIFO. Scheduling is at complete-frame
//! boundaries, not a deadline on transport IO or synchronous request routing.
use std::collections::VecDeque;

use super::*;

const PONG_SLOTS: usize = 8;
// Accept even a negotiated ceiling-size opaque legacy probe. Normal client
// probes are 16 B; malformed/flooding peers cannot grow this queue unboundedly.
const PONG_BYTES: usize =
    Limits::CEILING.max_control_frame as usize + octarium_protocol::HEADER_BYTES;
const PONG_BURST: usize = 4;
const WRITER_POLL: Duration = Duration::from_millis(5);

#[derive(Default)]
struct Pongs {
    frames: VecDeque<Vec<u8>>,
    bytes: usize,
}

#[derive(Default)]
pub(super) struct PongQueue(Mutex<Pongs>);

impl PongQueue {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn push(&self, frame: Vec<u8>) -> std::result::Result<(), Vec<u8>> {
        let mut queue = self.0.lock_or_recover();
        if queue.frames.len() >= PONG_SLOTS || frame.len() > PONG_BYTES - queue.bytes {
            return Err(frame);
        }
        queue.bytes += frame.len();
        queue.frames.push_back(frame);
        Ok(())
    }

    pub(super) fn pop(&self) -> Option<Vec<u8>> {
        let mut queue = self.0.lock_or_recover();
        let frame = queue.frames.pop_front()?;
        queue.bytes -= frame.len();
        Some(frame)
    }
}

pub(super) fn writer_loop(
    mut lane: Box<dyn Transport>,
    receiver: mpsc::Receiver<Vec<u8>>,
    closed: Arc<AtomicBool>,
    shutdown: Arc<Mutex<Option<Box<dyn Transport>>>>,
    queued_bytes: Arc<AtomicUsize>,
    pongs: Arc<PongQueue>,
) {
    use mpsc::{RecvTimeoutError, TryRecvError};
    let mut burst = 0;
    while !closed.load(Ordering::Acquire) {
        let priority = if burst < PONG_BURST {
            pongs.pop()
        } else {
            None
        };
        let frame = if let Some(frame) = priority {
            burst += 1;
            frame
        } else {
            match receiver.try_recv() {
                Ok(frame) => {
                    queued_bytes.fetch_sub(frame.len(), Ordering::AcqRel);
                    burst = 0;
                    frame
                }
                Err(TryRecvError::Disconnected) => {
                    // Last producer left: drain admitted control frames, but
                    // never keep an orphaned polling thread alive.
                    let Some(frame) = pongs.pop() else {
                        return;
                    };
                    burst = 1;
                    frame
                }
                Err(TryRecvError::Empty) => {
                    if let Some(frame) = pongs.pop() {
                        // No business waiting: another bounded control burst
                        // is allowed, but new business gets the next fair turn.
                        burst = 1;
                        frame
                    } else {
                        match receiver.recv_timeout(WRITER_POLL) {
                            Ok(frame) => {
                                queued_bytes.fetch_sub(frame.len(), Ordering::AcqRel);
                                burst = 0;
                                frame
                            }
                            Err(RecvTimeoutError::Timeout) => continue,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                }
            }
        };
        if closed.load(Ordering::Acquire) {
            return;
        }
        if let Err(error) = lane.send(&frame) {
            // First terminal transition owns the durable reason. Accepted work
            // continues; an undelivered outcome is unknown to this peer.
            close_lane(
                &closed,
                &shutdown,
                CloseReason::WriteTransport,
                Some(&error),
            );
            return;
        }
    }
}
