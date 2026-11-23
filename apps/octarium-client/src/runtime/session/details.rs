//! Window demand and per-session detail streams. Only the worker opens streams;
//! the UI publishes a replaceable set and never owns an IPC handle.
use std::num::NonZeroU64;

use octarium_api::observe::{CloseReason, Status as DetailStatus};
use octarium_sync::PoisonExt;

use crate::{
    RemoteError, SessionDetail,
    ipc::remote::RemoteReceipt,
    runtime::{
        viewport_cache::{Excerpt, Preview},
        *,
    },
};

const VERIFY_BUDGET: Duration = Duration::from_millis(80);
const PREVIEW_MOUNT_BUDGET: Duration = Duration::from_millis(160);
const PREVIEW_LIFETIME: Duration = Duration::from_secs(1);

#[derive(Clone, PartialEq, Eq)]
pub struct Demand {
    request: u64,
    service: ServiceId,
    visible: HashMap<SessionKey, Instant>,
    inspector: Option<SessionKey>,
}

impl Demand {
    pub(super) fn viewport_visible(
        &self,
        request: u64,
        service: Option<&ServiceId>,
        key: &SessionKey,
        measured_at: Instant,
    ) -> bool {
        self.request == request
            && service == Some(&self.service)
            && self
                .visible
                .get(key)
                .is_some_and(|since| measured_at > *since)
    }

    pub(super) fn visible_keys(
        &self,
        request: u64,
        service: Option<&ServiceId>,
    ) -> Vec<SessionKey> {
        if self.request != request || service != Some(&self.service) {
            return Vec::new();
        }
        self.visible.keys().cloned().collect()
    }

    fn replace(
        previous: Option<&Self>,
        request: u64,
        service: ServiceId,
        visible: HashSet<SessionKey>,
        inspector: Option<SessionKey>,
        now: Instant,
    ) -> Self {
        // Preserve the start of an uninterrupted visible interval, but give
        // a hide/reveal (even with Inspector holding the stream) a new start.
        let previous = previous.filter(|old| old.request == request && old.service == service);
        let visible = visible
            .into_iter()
            .map(|key| {
                let since = previous
                    .and_then(|old| old.visible.get(&key))
                    .copied()
                    .unwrap_or(now);
                (key, since)
            })
            .collect();
        Self {
            request,
            service,
            visible,
            inspector,
        }
    }
}

pub type DemandSlot = Arc<Mutex<Option<Demand>>>;

#[derive(Default)]
pub(in crate::runtime) struct Details(HashMap<SessionKey, Lane>);

#[derive(Default)]
struct Lane {
    stream: Option<SessionDetail>,
    retry_at: Option<Instant>,
    failures: u32,
    projected: bool,
    attempted_preview: Option<Instant>,
    checking: Option<Verification>,
    shown: Option<Shown>,
}

struct Verification {
    receipt: RemoteReceipt,
    entry: Arc<Excerpt>,
    deadline: Instant,
    since: Instant,
    control: Arc<SessionSnapshot>,
}

struct Shown {
    preview: Preview,
    at: Instant,
    control: Arc<SessionSnapshot>,
}

impl Shown {
    fn current(
        &self,
        since: Option<Instant>,
        control: &Arc<SessionSnapshot>,
        now: Instant,
    ) -> bool {
        since == Some(self.preview.since)
            && same_preview_control(&self.control, control)
            && now.duration_since(self.at) < PREVIEW_LIFETIME
    }
}

impl Lane {
    pub(in crate::runtime) fn with_stream(stream: SessionDetail) -> Self {
        Self {
            stream: Some(stream),
            ..Self::default()
        }
    }

    fn preview_deadline(&self) -> Option<Instant> {
        self.checking
            .as_ref()
            .map(|check| check.deadline)
            .or_else(|| {
                self.shown
                    .as_ref()
                    .filter(|shown| !shown.preview.mounted.load(Ordering::Acquire))
                    .map(|shown| shown.at + PREVIEW_MOUNT_BUDGET)
            })
    }

    fn stage_preview(
        &mut self,
        workspace: &RemoteWorkspace,
        key: &SessionKey,
        since: Option<Instant>,
        control: &Arc<SessionSnapshot>,
        cache: &viewport_cache::Cache,
        now: Instant,
        has_reading: bool,
    ) -> bool {
        let Some(since) = since.filter(|_| !has_reading) else {
            self.checking = None;
            return false;
        };
        if let Some(check) = self.checking.take() {
            if check.since != since || !same_preview_control(&check.control, control) {
                return false;
            }
            match workspace.poll_viewport_verification(&check.receipt) {
                Ok(None) if now < check.deadline => {
                    self.checking = Some(check);
                    return true;
                }
                Ok(None) => return false,
                Ok(Some(true)) if workspace.viewport_connection_live() => {
                    self.shown = Some(Shown {
                        preview: Preview {
                            entry: check.entry,
                            since,
                            verified_at: now,
                            mounted: Default::default(),
                        },
                        at: now,
                        control: control.clone(),
                    });
                    return true;
                }
                _ => return false,
            }
        }
        if self.attempted_preview != Some(since) {
            self.attempted_preview = Some(since);
            if let Some(entry) = cache.get(key)
                && let Ok(Some(receipt)) = workspace.start_viewport_verification(key, &entry.source)
            {
                self.checking = Some(Verification {
                    receipt,
                    entry,
                    deadline: now + VERIFY_BUDGET,
                    since,
                    control: control.clone(),
                });
                return true;
            }
        }
        self.shown.as_ref().is_some_and(|shown| {
            !shown.preview.mounted.load(Ordering::Acquire)
                && now.duration_since(shown.at) < PREVIEW_MOUNT_BUDGET
        })
    }
}

impl Lane {
    fn retry(&mut self, now: Instant) {
        self.failures = self.failures.saturating_add(1);
        self.retry_at =
            Some(now + Duration::from_millis(25 << self.failures.saturating_sub(1).min(5)));
    }

    fn fail(&mut self, now: Instant) {
        self.stream = None;
        self.projected = false;
        self.retry(now);
    }
}

impl Details {
    pub(in crate::runtime) fn contains(&self, key: &SessionKey) -> bool {
        self.0.contains_key(key)
    }

    pub(in crate::runtime) fn preopen_stream(&mut self, key: SessionKey, stream: SessionDetail) {
        self.0.insert(key, Lane::with_stream(stream));
    }

    pub(in crate::runtime) fn clear(&mut self) {
        self.0.clear();
    }

    pub(in crate::runtime) fn next_deadline(&self) -> Option<Instant> {
        self.0
            .values()
            .filter_map(|lane| {
                let preview = lane.preview_deadline();
                let retry = lane.stream.is_none().then_some(lane.retry_at).flatten();
                match (preview, retry) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                }
            })
            .min()
    }
}

impl Connection {
    #[cfg(test)]
    pub(crate) fn set_fixture_visible(
        &self,
        request: u64,
        service: &ServiceId,
        key: &SessionKey,
    ) -> Instant {
        self.set_reading_demand(
            request,
            Some(service.clone()),
            HashSet::from([key.clone()]),
            None,
        );
        self.reading_demand
            .lock_or_recover()
            .as_ref()
            .unwrap()
            .visible[key]
    }

    pub(crate) fn preview_is_current(
        &self,
        request: u64,
        key: &SessionKey,
        preview: &Preview,
    ) -> bool {
        self.request.load(Ordering::Acquire) == request
            && !self.stop.load(Ordering::Acquire)
            && preview.verified_at.elapsed() < PREVIEW_LIFETIME
            && self
                .reading_demand
                .lock_or_recover()
                .as_ref()
                .is_some_and(|demand| {
                    demand.request == request
                        && demand.service == preview.entry.source.service
                        && demand.visible.get(key) == Some(&preview.since)
                })
    }

    pub(crate) fn set_reading_demand(
        &self,
        request: u64,
        service: Option<ServiceId>,
        visible: HashSet<SessionKey>,
        inspector: Option<SessionKey>,
    ) {
        if self.request.load(Ordering::Acquire) != request || self.stop.load(Ordering::Acquire) {
            return;
        }
        let mut slot = self.reading_demand.lock_or_recover();
        let next = service.map(|service| {
            Demand::replace(
                slot.as_ref(),
                request,
                service,
                visible,
                inspector,
                Instant::now(),
            )
        });
        if *slot != next {
            *slot = next;
            drop(slot);
            self.wake_worker();
        }
    }
}

impl Worker {
    pub(in crate::runtime) fn poll_details(&mut self) -> bool {
        let Some(observation) = &mut self.observation else {
            return false;
        };
        let now = Instant::now();
        let demand = self
            .reading_demand
            .lock_or_recover()
            .clone()
            .filter(|demand| {
                demand.request == self.model.request
                    && demand.request == self.request.load(Ordering::Acquire)
                    && self.model.service.as_ref() == Some(&demand.service)
                    && observation.service == demand.service
            });
        if demand.is_some() {
            observation.pending_hints.clear();
        }
        let originals = if self.model.request == self.request.load(Ordering::Acquire)
            && self.model.service.as_ref() == Some(&observation.service)
        {
            self.session
                .inspection_demands(self.model.request, &observation.service, now)
        } else {
            Default::default()
        };
        let mut keys = demand.as_ref().map_or_else(
            || observation.pending_hints.clone(),
            |demand| {
                let mut keys: HashSet<_> = demand.visible.keys().cloned().collect();
                keys.extend(demand.inspector.clone());
                keys
            },
        );
        keys.extend(originals);
        let wanted = |key: &SessionKey| {
            keys.contains(key)
                && key.workspace == *observation.workspace.key()
                && self.snapshots.contains_key(key)
        };
        let mut changed = false;
        let mut previews = viewport_cache::Previews::new();
        let mut handoffs = Vec::new();
        let visible = |key: &SessionKey| demand.as_ref()?.visible.get(key).copied();
        let old_handoffs = self.model.viewport_handoffs.len();
        self.model
            .viewport_handoffs
            .retain(|key, handoff| visible(key) == Some(handoff.since) && wanted(key));
        changed |= old_handoffs != self.model.viewport_handoffs.len();
        observation.details.0.retain(|key, _| {
            let keep = wanted(key);
            if !keep {
                changed |= self.inbox.update_detail_reading(key.clone(), None);
            }
            keep
        });
        for key in keys.iter().filter(|key| wanted(key)) {
            let lane = observation.details.0.entry(key.clone()).or_default();
            let control = &self.snapshots[key];
            let since = visible(key);
            if lane.shown.as_ref().is_some_and(|shown| {
                !shown.current(since, control, now)
                    || !observation.workspace.viewport_connection_live()
            }) {
                lane.shown = None;
            }
            if lane.stream.is_none() && lane.retry_at.is_none_or(|retry| now >= retry) {
                // Same window size as the former aggregate reading. Reopen
                // generates a new identity and never replays a command.
                match observation.workspace.observe_session_detail_woken(
                    key.clone(),
                    NonZeroU64::new(300).unwrap(),
                    self.tasks.waker(),
                ) {
                    Ok(stream) => {
                        lane.stream = Some(stream);
                    }
                    Err(_) => {
                        lane.shown = None;
                        lane.fail(now);
                    }
                }
            }
            let mut has_live_detail = lane.projected;
            if let Some(stream) = &mut lane.stream {
                stream.register_waker(self.tasks.waker());
                let update = stream.poll().map(|view| view.is_some());
                let status = stream.status();
                if update.is_err()
                    || matches!(
                        status,
                        DetailStatus::Closed(_) | DetailStatus::ResyncRequired(_)
                    )
                {
                    if matches!(
                        status,
                        DetailStatus::Closed(CloseReason::Revoked | CloseReason::Released)
                    ) || matches!(&update, Err(RemoteError::Operation(error)) if error.code == ErrorCode::Denied)
                    {
                        self.inbox.forget_detail_reading(key);
                        changed = true;
                    } else {
                        changed |= self.inbox.update_detail_reading(key.clone(), None);
                    }
                    // Revocation terminates this stream, not future admission of the key.
                    lane.shown = None;
                    lane.checking = None;
                    self.model.viewport_handoffs.remove(key);
                    lane.fail(now);
                    continue;
                }
                let detail = stream
                    .snapshot()
                    .filter(|view| same_opening(&self.snapshots[key], view));
                has_live_detail = detail.is_some();
                match detail {
                    Some(view) if !lane.projected || matches!(update, Ok(true)) => {
                        lane.failures = 0;
                        lane.projected = true;
                        lane.checking = None;
                        if let Some(shown) = lane.shown.take() {
                            handoffs.push((key.clone(), shown.preview));
                        }
                        changed |= self.inbox.update_detail_with_viewport_source(
                            key.clone(),
                            Some(Arc::new(view.clone())),
                            stream.viewport_source(),
                        );
                    }
                    None if lane.projected => {
                        lane.projected = false;
                        self.model.viewport_handoffs.remove(key);
                        changed |= self.inbox.update_detail_reading(key.clone(), None);
                    }
                    _ => {}
                }
            }
            if !has_live_detail {
                let has_preview_candidate = self.viewport_cache.get(key).is_some()
                    && self.bookmarks.matches_preview(key, &self.viewport_cache)
                    && !self
                        .model
                        .sessions
                        .iter()
                        .any(|row| row.key == *key && !row.transcript.is_empty());
                let _ = lane.stage_preview(
                    &observation.workspace,
                    key,
                    since,
                    control,
                    &self.viewport_cache,
                    now,
                    !has_preview_candidate,
                );
                if let Some(check) = &lane.checking {
                    check.receipt.register_waker(self.tasks.waker());
                }
            }
            if let Some(shown) = &lane.shown {
                previews.insert(key.clone(), shown.preview.clone());
            }
        }
        // Fence replies again after polling the transport. Nothing from a
        // previous visible interval may be published under this request.
        let gate = self.reading_demand.lock_or_recover();
        let current = |key: &SessionKey, preview: &Preview| {
            self.request.load(Ordering::Acquire) == self.model.request
                && gate.as_ref().is_some_and(|demand| {
                    demand.request == self.model.request
                        && demand.service == observation.service
                        && demand.visible.get(key) == Some(&preview.since)
                })
        };
        previews.retain(|key, preview| current(key, preview));
        let previous = std::mem::replace(&mut self.model.viewport_previews, previews);
        changed |= previous != self.model.viewport_previews;
        // A handoff is eligible only if a preview was published previously.
        // The view additionally requires that its own pane actually mounted it.
        for (key, preview) in handoffs {
            if current(&key, &preview) && previous.get(&key) == Some(&preview) {
                self.viewport_handoffs.insert(key, preview);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests;

// The aggregate may see an opening transition before or after the detail lane.
// Never admit history requests against the losing side of that transition.
fn same_preview_control(before: &SessionSnapshot, next: &SessionSnapshot) -> bool {
    before.key == next.key
        && before.revision == next.revision
        && before.summary == next.summary
        && same_opening(before, next)
}

fn same_opening(current: &SessionSnapshot, detail: &SessionSnapshot) -> bool {
    current.opening.as_ref().map(|opening| opening.incarnation)
        == detail.opening.as_ref().map(|opening| opening.incarnation)
        && current.summary.session_file == detail.summary.session_file
        && current.generation == detail.generation
}
