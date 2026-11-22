//! Bounded subscription delivery and original-lane unsubscribe custody.
use super::*;

/// One frame delivered to a subscription consumer.
#[derive(Clone, Debug)]
pub enum SubscriptionFrame {
    Event(WireSubscriptionEvent),
    Resync(WireResync),
    Closed(String),
}

struct SubscriptionQueueState {
    frames: VecDeque<SubscriptionFrame>,
    last_event_revision: u64,
    resync_barrier: Option<u64>,
    closed: bool,
}

pub(super) struct SubscriptionQueue {
    id: u64,
    state: Mutex<SubscriptionQueueState>,
    wake: Mutex<Option<std::thread::Thread>>,
}

impl SubscriptionQueue {
    pub(super) fn new(id: u64) -> Self {
        Self {
            id,
            wake: Mutex::new(None),
            state: Mutex::new(SubscriptionQueueState {
                frames: VecDeque::new(),
                last_event_revision: 0,
                resync_barrier: None,
                closed: false,
            }),
        }
    }

    pub(super) fn push(&self, frame: SubscriptionFrame) {
        self.push_frame(frame);
        if let Some(worker) = self.wake.lock_or_recover().as_ref() {
            worker.unpark();
        }
    }

    fn push_frame(&self, frame: SubscriptionFrame) {
        let mut state = self.state.lock_or_recover();
        if state.closed {
            return;
        }
        match frame {
            SubscriptionFrame::Event(event) => {
                state.last_event_revision = state.last_event_revision.max(event.revision);
                if state
                    .resync_barrier
                    .is_some_and(|revision| event.revision <= revision)
                {
                    return;
                }
                if state.frames.len() >= MAX_SUBSCRIPTION_EVENTS {
                    state.frames.clear();
                    let revision = state.last_event_revision;
                    state.resync_barrier = Some(revision);
                    state
                        .frames
                        .push_back(SubscriptionFrame::Resync(WireResync {
                            subscription: self.id,
                            revision,
                            reason: "the client buffer overflowed; resnapshot this subscription"
                                .to_owned(),
                        }));
                    // The event that overflowed the queue is represented by
                    // the resnapshot at or after this revision. Delivering it
                    // after the barrier would contradict the barrier.
                    return;
                }
                state.frames.push_back(SubscriptionFrame::Event(event));
            }
            SubscriptionFrame::Resync(resync) => {
                state.last_event_revision = state.last_event_revision.max(resync.revision);
                // Coalesce barriers rather than allowing repeated Resync frames
                // to grow the supposedly bounded queue. The newest snapshot
                // covers all earlier revisions, including queued events.
                let revision = state.last_event_revision;
                state.resync_barrier = Some(revision);
                state.frames.clear();
                state
                    .frames
                    .push_back(SubscriptionFrame::Resync(WireResync { revision, ..resync }));
            }
            SubscriptionFrame::Closed(reason) => {
                state.closed = true;
                state.frames.clear();
                state.resync_barrier = None;
                state.frames.push_back(SubscriptionFrame::Closed(reason));
            }
        }
    }

    #[cfg(test)]
    pub(super) fn received_revision(&self) -> u64 {
        self.state.lock_or_recover().last_event_revision
    }

    pub(super) fn pop(&self) -> Option<SubscriptionFrame> {
        let mut state = self.state.lock_or_recover();
        let frame = state.frames.pop_front();
        if matches!(frame, Some(SubscriptionFrame::Resync(_))) {
            state.resync_barrier = None;
        }
        frame
    }
}

/// A live server subscription whose events are demultiplexed by the reader.
pub struct RemoteSubscription {
    pub(super) client: Arc<RemoteClient>,
    pub(super) id: u64,
    pub(super) queue: Arc<SubscriptionQueue>,
    pub(super) stopped: AtomicBool,
}

impl RemoteSubscription {
    pub fn id(&self) -> u64 {
        self.id
    }

    #[cfg(all(test, unix, feature = "nsh"))]
    pub(in crate::ipc) fn received_revision(&self) -> u64 {
        self.queue.received_revision()
    }

    pub fn try_next(&self) -> Option<SubscriptionFrame> {
        self.queue.pop()
    }

    pub(crate) fn wake_current_thread(&self) {
        *self.queue.wake.lock_or_recover() = Some(std::thread::current());
    }

    /// Ask the daemon to stop the subscription and wait for its acknowledgement.
    pub fn unsubscribe(&mut self) -> Result<WireUnsubscribed, RemoteError> {
        self.stopped.store(true, Ordering::Release);
        self.client
            .control_lane
            .subscriptions
            .lock_or_recover()
            .remove(&self.id);
        self.client.unsubscribe(self.id)
    }

    pub(super) fn stop(&self) {
        if self.stopped.swap(true, Ordering::AcqRel) {
            return;
        }
        self.client
            .control_lane
            .subscriptions
            .lock_or_recover()
            .remove(&self.id);
        // Best effort: the server also drops the subscription when the
        // connection closes, so a lost acknowledgement cannot leak it forever.
        let _ = self.client.send_without_wait(
            OPERATION_UNSUBSCRIBE,
            serde_json::json!({ "schema": WIRE_SCHEMA_VERSION, "subscription": self.id }),
        );
    }
}

impl Drop for RemoteSubscription {
    fn drop(&mut self) {
        self.stop();
    }
}
