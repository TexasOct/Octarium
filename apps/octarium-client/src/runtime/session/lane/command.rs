use std::{
    collections::VecDeque,
    future::{Future, poll_fn},
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

use octarium_protocol::{Epoch, RequestId};
use octarium_sync::PoisonExt;

use super::{LaneGeneration, SessionLane, park, wake};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SubmitError {
    Offline,
    Busy,
    InvalidRequest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReceiptError {
    NotSent,
    /// The adapter took custody. Resolve against the original RequestId.
    OutcomeUnknown,
}

type ResultOf<R> = Result<R, ReceiptError>;
type Reply<R> = Arc<Mutex<(Option<ResultOf<R>>, Option<Waker>)>>;

/// Dropping a waiter is not cancellation. The driver still drains the command.
pub(crate) struct CommandReceipt<R> {
    id: RequestId,
    reply: Reply<R>,
}

impl<R> CommandReceipt<R> {
    pub(crate) fn id(&self) -> &RequestId {
        &self.id
    }
}

impl<R> Future for CommandReceipt<R> {
    type Output = ResultOf<R>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut reply = self.reply.lock_or_recover();
        match reply.0.take() {
            Some(result) => Poll::Ready(result),
            None => {
                park(&mut reply.1, cx.waker());
                Poll::Pending
            }
        }
    }
}

struct Pending<C, R> {
    id: RequestId,
    command: C,
    reply: Reply<R>,
}

pub(super) struct Egress<C, R> {
    capacity: usize,
    binding: Option<(LaneGeneration, Epoch)>,
    last_sequence: Option<(Epoch, u64)>,
    queued: VecDeque<Pending<C, R>>,
    active: Option<(RequestId, Reply<R>)>,
    driver: Option<Waker>,
}

impl<C, R> Egress<C, R> {
    pub(super) fn new(capacity: std::num::NonZeroUsize) -> Self {
        Self {
            capacity: capacity.get(),
            binding: None,
            last_sequence: None,
            queued: VecDeque::new(),
            active: None,
            driver: None,
        }
    }
}

impl<V, P, C, R> SessionLane<V, P, C, R> {
    /// The authorized transport owns one egress driver until disconnect.
    /// There is no dependency on a live detail subscription.
    pub(crate) fn attach_commands(
        self: &Arc<Self>,
        epoch: Epoch,
    ) -> Option<CommandDriver<V, P, C, R>> {
        let mut egress = self.egress.lock_or_recover();
        if egress.binding.is_some() {
            return None;
        }
        let generation = self.new_generation();
        egress.binding = Some((generation, epoch));
        Some(CommandDriver {
            lane: self.clone(),
            generation,
        })
    }
}

/// Exact connection binding. Retain independently of all detail consumers;
/// replacing/dropping it never sends an accepted command again.
pub(crate) struct CommandDriver<V, P, C, R> {
    lane: Arc<SessionLane<V, P, C, R>>,
    generation: LaneGeneration,
}

impl<V, P, C, R> CommandDriver<V, P, C, R> {
    /// IDs come from the transport's shared per-epoch allocator. Submit each
    /// lane's reservations in increasing sequence order, without reuse.
    pub(crate) fn submit(
        &self,
        id: RequestId,
        command: C,
    ) -> Result<CommandReceipt<R>, SubmitError> {
        let driver;
        let receipt;
        {
            let mut egress = self.lane.egress.lock_or_recover();
            let Some((generation, epoch)) = egress.binding else {
                return Err(SubmitError::Offline);
            };
            if generation != self.generation {
                return Err(SubmitError::Offline);
            }
            if id.epoch != epoch
                || id.backend != self.lane.key().workspace.backend.as_str()
                || egress
                    .last_sequence
                    .is_some_and(|(previous_epoch, n)| epoch == previous_epoch && id.sequence <= n)
            {
                return Err(SubmitError::InvalidRequest);
            }
            if egress.queued.len() + usize::from(egress.active.is_some()) >= egress.capacity {
                return Err(SubmitError::Busy);
            }
            egress.last_sequence = Some((epoch, id.sequence));
            let reply = Reply::default();
            receipt = CommandReceipt {
                id: id.clone(),
                reply: reply.clone(),
            };
            egress.queued.push_back(Pending { id, command, reply });
            driver = egress.driver.take();
        }
        wake(driver);
        Ok(receipt)
    }

    /// The sole transport writer polls this endpoint. Taking a command is the
    /// handoff boundary: after this point even a failed send may have reached
    /// the peer. The next command waits for the current exact result.
    pub(crate) async fn next_command(&self) -> Option<(RequestId, C)> {
        poll_fn(|cx| {
            let mut egress = self.lane.egress.lock_or_recover();
            if !egress
                .binding
                .is_some_and(|(generation, _)| generation == self.generation)
            {
                return Poll::Ready(None);
            }
            if egress.active.is_none()
                && let Some(pending) = egress.queued.pop_front()
            {
                egress.active = Some((pending.id.clone(), pending.reply));
                return Poll::Ready(Some((pending.id, pending.command)));
            }
            park(&mut egress.driver, cx.waker());
            Poll::Pending
        })
        .await
    }

    /// Called by request-ID demultiplexing. A late result from a detached
    /// driver, or a result for any other request, cannot advance this FIFO.
    pub(crate) fn complete(&self, id: &RequestId, result: R) -> bool {
        let (driver, waiter) = {
            let mut egress = self.lane.egress.lock_or_recover();
            if !egress
                .binding
                .is_some_and(|(generation, _)| generation == self.generation)
                || !egress
                    .active
                    .as_ref()
                    .is_some_and(|(active, _)| active == id)
            {
                return false;
            }
            let (_, reply) = egress.active.take().expect("matched active request");
            (egress.driver.take(), resolve(&reply, Ok(result)))
        };
        wake(waiter);
        wake(driver);
        true
    }

    pub(crate) fn disconnect(&self) {
        let (driver, active, queued) = {
            let mut egress = self.lane.egress.lock_or_recover();
            if !egress
                .binding
                .is_some_and(|(generation, _)| generation == self.generation)
            {
                return;
            }
            egress.binding = None;
            (
                egress.driver.take(),
                egress.active.take(),
                std::mem::take(&mut egress.queued),
            )
        };
        if let Some((_, reply)) = active {
            wake(resolve(&reply, Err(ReceiptError::OutcomeUnknown)));
        }
        for pending in queued {
            wake(resolve(&pending.reply, Err(ReceiptError::NotSent)));
        }
        wake(driver);
    }
}

impl<V, P, C, R> Drop for CommandDriver<V, P, C, R> {
    fn drop(&mut self) {
        self.disconnect();
    }
}

fn resolve<R>(reply: &Reply<R>, result: ResultOf<R>) -> Option<Waker> {
    let mut reply = reply.lock_or_recover();
    reply.0 = Some(result);
    reply.1.take()
}
