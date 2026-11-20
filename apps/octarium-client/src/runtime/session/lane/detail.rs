use std::{
    collections::{HashMap, VecDeque},
    future::poll_fn,
    num::NonZeroUsize,
    sync::Arc,
    task::{Poll, Waker},
};

use octarium_api::SessionKey;
use octarium_sync::PoisonExt;

use super::{LaneGeneration, SessionLane, SessionView, VersionedDetail, park, wake};

pub(crate) enum DetailFrame<V, P> {
    Baseline {
        revision: u64,
        value: V,
    },
    Patch {
        base_revision: u64,
        revision: u64,
        patch: P,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ResyncReason {
    Overflow,
    UnexpectedBaseline,
    RevisionMismatch,
    InvalidPatch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DetailStatus {
    Dormant,
    AwaitingBaseline,
    Live,
    ResyncRequired(ResyncReason),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum IngressError {
    StaleGeneration,
    ResyncRequired(ResyncReason),
}

pub(super) struct Ingress<V, P> {
    capacity: usize,
    generation: Option<LaneGeneration>,
    status: DetailStatus,
    detail: Option<VersionedDetail<V>>,
    queued: VecDeque<DetailFrame<V, P>>,
    driver: Option<Waker>,
    revision: u64,
    next_watch: u64,
    watches: HashMap<u64, Option<Waker>>,
}

impl<V, P> Ingress<V, P> {
    pub(super) fn new(capacity: NonZeroUsize) -> Self {
        Self {
            capacity: capacity.get(),
            generation: None,
            status: DetailStatus::Dormant,
            detail: None,
            queued: VecDeque::new(),
            driver: None,
            revision: 0,
            next_watch: 0,
            watches: HashMap::new(),
        }
    }

    pub(super) fn view(&self, key: &SessionKey) -> SessionView<V> {
        SessionView {
            key: key.clone(),
            generation: self.generation,
            status: self.status,
            detail: self.detail.as_ref().map(|detail| VersionedDetail {
                revision: detail.revision,
                value: detail.value.clone(),
            }),
        }
    }

    pub(super) fn view_version(&self) -> u64 {
        self.revision
    }

    pub(super) fn register_watch(&mut self) -> u64 {
        let id = self.next_watch;
        self.next_watch = id.checked_add(1).expect("session watch IDs exhausted");
        self.watches.insert(id, None);
        id
    }

    pub(super) fn remove_watch(&mut self, id: u64) {
        self.watches.remove(&id);
    }

    pub(super) fn park_watch(&mut self, id: u64, waker: &Waker) {
        park(
            self.watches.get_mut(&id).expect("registered session watch"),
            waker,
        );
    }

    fn changed(&mut self) -> Vec<Waker> {
        self.revision = self
            .revision
            .checked_add(1)
            .expect("session view versions exhausted");
        self.watches.values_mut().filter_map(Option::take).collect()
    }

    fn receiving(&self, generation: LaneGeneration) -> Result<(), IngressError> {
        if self.generation != Some(generation) {
            return Err(IngressError::StaleGeneration);
        }
        if let DetailStatus::ResyncRequired(reason) = self.status {
            return Err(IngressError::ResyncRequired(reason));
        }
        Ok(())
    }

    /// Retire data and invoke wakers outside the lane mutex.
    fn clear(&mut self, status: DetailStatus) -> Invalidation<V, P> {
        self.status = status;
        let mut wakers = self.changed();
        wakers.extend(self.driver.take());
        Invalidation {
            wakers,
            _queued: std::mem::take(&mut self.queued),
            _detail: self.detail.take(),
        }
    }
}

struct Invalidation<V, P> {
    wakers: Vec<Waker>,
    _queued: VecDeque<DetailFrame<V, P>>,
    _detail: Option<VersionedDetail<V>>,
}

impl<V, P, C, R> SessionLane<V, P, C, R> {
    /// Register before Open. The adapter owns detail demand and drops or
    /// invalidates this driver before re-opening after resync/reconnect.
    pub(crate) fn attach_detail(self: &Arc<Self>) -> Option<DetailDriver<V, P, C, R>> {
        let generation;
        let wakers;
        {
            let mut ingress = self.ingress.lock_or_recover();
            if ingress.generation.is_some() {
                return None;
            }
            generation = self.new_generation();
            ingress.generation = Some(generation);
            ingress.status = DetailStatus::AwaitingBaseline;
            wakers = ingress.changed();
        }
        wake(wakers);
        Some(DetailDriver {
            lane: self.clone(),
            generation,
        })
    }

    /// Non-waiting shared reader endpoint. The adapter demuxes subscription
    /// IDs to the lane and generation captured at registration, not at read.
    pub(crate) fn offer_detail(
        &self,
        generation: LaneGeneration,
        frame: DetailFrame<V, P>,
    ) -> Result<(), IngressError> {
        let overflow = {
            let mut ingress = self.ingress.lock_or_recover();
            ingress.receiving(generation)?;
            if ingress.queued.len() < ingress.capacity {
                ingress.queued.push_back(frame);
                let driver = ingress.driver.take();
                drop(ingress);
                wake(driver);
                return Ok(());
            }
            ingress.clear(DetailStatus::ResyncRequired(ResyncReason::Overflow))
        };
        wake(overflow.wakers);
        Err(IngressError::ResyncRequired(ResyncReason::Overflow))
    }

    /// Scoped withdrawal/revocation; never closes the daemon's session or
    /// cancels a command. A delayed unsubscribe cannot detach a replacement.
    pub(crate) fn detach_detail(&self, generation: LaneGeneration) {
        let retired = {
            let mut ingress = self.ingress.lock_or_recover();
            if ingress.generation != Some(generation) {
                return;
            }
            ingress.generation = None;
            ingress.clear(DetailStatus::Dormant)
        };
        wake(retired.wakers);
    }
}

/// Sole detail consumer. Run separately from the egress driver. Applying a
/// patch may take work, but it holds neither the ingress nor egress lock.
pub(crate) struct DetailDriver<V, P, C, R> {
    lane: Arc<SessionLane<V, P, C, R>>,
    generation: LaneGeneration,
}

impl<V, P, C, R> DetailDriver<V, P, C, R> {
    pub(crate) fn generation(&self) -> LaneGeneration {
        self.generation
    }

    /// Consume one frame. An error terminates this observation, not the lane.
    pub(crate) async fn apply_next(
        &mut self,
        apply: impl FnOnce(&V, P) -> Result<V, ()>,
    ) -> Result<(), IngressError> {
        let (frame, base) = poll_fn(|cx| {
            let mut ingress = self.lane.ingress.lock_or_recover();
            ingress.receiving(self.generation)?;
            if let Some(frame) = ingress.queued.pop_front() {
                let base = ingress
                    .detail
                    .as_ref()
                    .map(|detail| (detail.revision, detail.value.clone()));
                return Poll::Ready(Ok((frame, base)));
            }
            park(&mut ingress.driver, cx.waker());
            Poll::Pending
        })
        .await?;
        let next = match (frame, base) {
            (DetailFrame::Baseline { revision, value }, None) => Ok((revision, value)),
            (DetailFrame::Baseline { .. }, Some(_)) => Err(ResyncReason::UnexpectedBaseline),
            (
                DetailFrame::Patch {
                    base_revision,
                    revision,
                    patch,
                },
                Some((current, value)),
            ) if current == base_revision && revision > current => apply(&value, patch)
                .map(|value| (revision, value))
                .map_err(|()| ResyncReason::InvalidPatch),
            (DetailFrame::Patch { .. }, _) => Err(ResyncReason::RevisionMismatch),
        };
        let mut ingress = self.lane.ingress.lock_or_recover();
        // Withdrawal or overflow can race with patch application. Do not
        // publish its late result even if the replacement has the same cursor.
        ingress.receiving(self.generation)?;
        match next {
            Ok((revision, value)) => {
                let previous = ingress.detail.replace(VersionedDetail {
                    revision,
                    value: Arc::new(value),
                });
                ingress.status = DetailStatus::Live;
                let wakers = ingress.changed();
                drop(ingress);
                wake(wakers);
                drop(previous);
                Ok(())
            }
            Err(reason) => {
                let retired = ingress.clear(DetailStatus::ResyncRequired(reason));
                drop(ingress);
                wake(retired.wakers);
                Err(IngressError::ResyncRequired(reason))
            }
        }
    }
}

impl<V, P, C, R> Drop for DetailDriver<V, P, C, R> {
    fn drop(&mut self) {
        self.lane.detach_detail(self.generation);
    }
}
