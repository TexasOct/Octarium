//! Retained transcript rendering, scroll position and saved-history demand.
mod paging;
mod preview;
pub use preview::captured_reading;
mod state;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, rc::Rc};

use nsh_core::{element::ScrollEvent, prelude::*};
use octarium_api::{ErrorCode, SessionKey};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ModernStyled, dimension, space};

pub use self::state::admitted_source;
use self::state::{retire_disclosures, set_follow};
use crate::{
    navigation::{
        MAX_VIEWPORT_ROWS, Navigation, NavigationView, PublishedProjection, ViewportAnchor,
        ViewportSample,
    },
    rows::TranscriptRow,
    view::{Disclosures, Reading, RowStyle, ViewCopy},
};

/// Exact reading identity: session, history generation and row scope.
pub type ReadingSource = (SessionKey, Option<u64>, Option<u64>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryLoad {
    Idle,
    Loading,
    Failed(ErrorCode),
}

impl HistoryLoad {
    pub fn is_loading(self) -> bool {
        matches!(self, Self::Loading)
    }
}

/// Published history fields used by the reader, independent of page custody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryReadStatus {
    pub load: HistoryLoad,
    pub stale: bool,
    pub cache_revision: u64,
    pub reader_revision: u64,
}

#[derive(Clone)]
pub struct HistoryPaging {
    pub status: Memo<Option<HistoryReadStatus>>,
    pub has_earlier: Memo<bool>,
    /// Dispatch generation admitted by the client. A stale demand is refused
    /// before enqueueing under a newer generation.
    pub request_generation: Memo<u64>,
    pub request: Rc<dyn Fn(u64) -> Result<(), ErrorCode>>,
}

pub struct PagingFeedback {
    pub status: Option<Memo<Option<HistoryReadStatus>>>,
    pub has_earlier: Option<Memo<bool>>,
    pub local_failure: Memo<bool>,
    pub at_start: ReadSignal<bool>,
    pub retry: Rc<dyn Fn()>,
    pub copy: ViewCopy,
}

#[derive(Clone)]
pub struct MessageNavigation {
    state: Memo<Option<NavigationView>>,
    projection: Memo<Option<PublishedProjection>>,
    generation: Signal<u64>,
    // JumpLatest advances this before issuing its command and scroll.
    local_jump: Signal<u64>,
    send: Rc<dyn Fn(Navigation)>,
}

impl MessageNavigation {
    pub fn new(
        state: Memo<Option<NavigationView>>,
        projection: Memo<Option<PublishedProjection>>,
        send: impl Fn(Navigation) + 'static,
    ) -> Self {
        Self {
            state,
            projection,
            generation: signal(0),
            local_jump: signal(0),
            send: Rc::new(send),
        }
    }
}

type ContentLayoutObserver = Rc<dyn Fn(&Bounds<Points>)>;

#[derive(Clone)]
pub struct TranscriptProbe {
    pub scroll: Rc<dyn Fn(&ScrollEvent)>,
    pub content_layout: ContentLayoutObserver,
    pub mount_row: Rc<dyn Fn()>,
}

fn dispatch_scroll<T>(probe: Option<&dyn Fn(&T)>, event: &T, product: impl FnOnce()) {
    if let Some(probe) = probe {
        // The diagnostic protocol owns the viewport while attached.
        probe(event);
    } else {
        product();
    }
}

/// Shared by successive sources in one retained reading column and its jump control.
#[derive(Clone, Copy)]
pub struct ReadingState {
    disclosures: Disclosures,
    namespaces: Signal<HashMap<SessionKey, u64>>,
    intents: Signal<HashMap<ReadingSource, bool>>,
    at_latest: Signal<bool>,
    transcript_ref: ElementRef,
    list_ref: ElementRef,
}

impl ReadingState {
    pub fn new(transcript_ref: ElementRef) -> Self {
        Self {
            disclosures: signal(HashMap::new()),
            namespaces: signal(HashMap::new()),
            intents: signal(HashMap::new()),
            at_latest: signal(true),
            transcript_ref,
            list_ref: element_ref(),
        }
    }

    pub fn retire_disclosures(self, key: &SessionKey, namespace: u64, rows: &[TranscriptRow]) {
        // A temporarily empty projection is not proof of source retirement.
        if rows.is_empty() {
            return;
        }
        let previous = self
            .namespaces
            .with_untracked(|known| known.get(key).copied());
        if previous != Some(namespace) {
            self.namespaces.update(|known| {
                known.insert(key.clone(), namespace);
            });
        }
        retire_disclosures(self.disclosures, rows, namespace, previous);
    }

    pub fn set_follow(self, source: ReadingSource, following: bool) {
        set_follow(self.intents, source, following);
    }
}

pub struct TranscriptContext {
    pub source: Memo<Option<ReadingSource>>,
    pub rows: Memo<Vec<TranscriptRow>>,
    pub reading: ReadingState,
    /// Pause automatic scroll and paging while a mounted reading is parked.
    pub active: Option<Memo<bool>>,
    pub paging: Option<HistoryPaging>,
    pub message_navigation: Option<MessageNavigation>,
    pub inset: Memo<f32>,
    pub copy: ViewCopy,
    pub probe: Option<TranscriptProbe>,
}

/// Scroll callbacks are owned by one complete source, independently of the
/// composer. Source replacement disposes queued callbacks on the old scroll.
pub fn transcript<Feedback: IntoElement>(
    captured: ReadingSource,
    context: TranscriptContext,
    feedback: impl FnOnce(PagingFeedback) -> Feedback,
) -> impl IntoElement {
    transcript_with_handoff(captured, context, None, feedback)
}

/// Restore a verified preview anchor once, only in the newly admitted reading.
pub fn transcript_with_handoff<Feedback: IntoElement>(
    captured: ReadingSource,
    context: TranscriptContext,
    handoff: Option<ViewportAnchor>,
    feedback: impl FnOnce(PagingFeedback) -> Feedback,
) -> impl IntoElement {
    let TranscriptContext {
        source,
        rows,
        reading,
        active,
        paging,
        message_navigation,
        inset,
        copy,
        probe,
    } = context;
    let active = active.unwrap_or_else(|| computed(|| true));
    let ReadingState {
        disclosures,
        intents,
        at_latest,
        transcript_ref,
        list_ref,
        ..
    } = reading;
    // A replacement source starts at its own reading position; the first scroll
    // event corrects this before it can hide a needed jump control.
    at_latest.set(true);
    let reading = Reading::new(rows);
    let last_offset = signal(Point::<Points>::default());
    let last_shape = signal(None);
    let scroll_paging = paging.clone();
    let feedback_paging = paging.clone();
    let at_start = signal(true);
    let navigation = message_navigation
        .as_ref()
        .map_or_else(|| signal(0_u64), |navigation| navigation.generation);
    let local_jump = message_navigation
        .as_ref()
        .map_or_else(|| signal(0_u64), |navigation| navigation.local_jump);
    let restoring_position = std::rc::Rc::new(std::cell::Cell::new(false));
    let follow_source = captured.clone();
    if let Some(saved) = message_navigation
        .as_ref()
        .and_then(|navigation| navigation.state.get_untracked())
    {
        set_follow(
            intents,
            captured.clone(),
            saved.following && handoff.is_none(),
        );
    }
    // New sources follow initially; returning to a paused source never silently
    // resumes. These are intents only, not a claim of restored reading geometry.
    let follow = computed(move || {
        intents.with(|states| states.get(&follow_source).copied().unwrap_or(true))
    });
    let scroll_source = captured.clone();
    let layout_source = captured.clone();
    let protocol_controls_scroll = probe.is_some();
    let scroll_probe = probe.as_ref().map(|probe| probe.scroll.clone());
    let layout_probe = probe.as_ref().map(|probe| probe.content_layout.clone());
    let row_probe = probe.map(|probe| probe.mount_row);
    let direction_revision = Rc::new(std::cell::Cell::new(0_u64));
    let restore_direction = direction_revision.clone();
    let burst = Rc::new(std::cell::RefCell::new(paging::UpwardBurst::default()));
    // Keep the page in custody until its rows and the viewport have settled.
    let prepend = signal(None::<paging::Prepend>);
    let prepend_id = std::cell::Cell::new(0_u64);
    let restoring_prepend = std::cell::Cell::new(None);
    let saw_loading = std::cell::Cell::new(None);
    let restore_source = captured.clone();
    let restore_paging = scroll_paging.clone();
    let restore_navigation = message_navigation.clone();
    let reading_owner = Owner::current();
    effect(move || {
        let Some(page) = prepend.get() else {
            return;
        };
        let Some(paging) = &restore_paging else {
            return;
        };
        let status = paging.status.get();
        if !active.get()
            || source.get().as_ref() != Some(&restore_source)
            || paging.request_generation.get() != page.fence.request
            || restore_navigation
                .as_ref()
                .map_or(0, |nav| nav.local_jump.get())
                != page.fence.local_jump_epoch
            || restore_navigation
                .as_ref()
                .and_then(|nav| nav.state.get())
                .map_or(0, |state| state.latest_revision)
                != page.fence.jump_epoch
            || status.as_ref().map(|status| status.reader_revision) != page.fence.reader_revision
        {
            prepend.set(None);
            return;
        }
        if status.is_some_and(|status| status.load.is_loading()) {
            saw_loading.set(Some(page.id));
            return;
        }
        let revision = status.as_ref().map_or(0, |status| status.cache_revision);
        if revision == page.fence.cache_revision {
            if saw_loading.get() == Some(page.id)
                || !paging.has_earlier.get()
                || (status.is_some_and(|status| matches!(status.load, HistoryLoad::Failed(_)))
                    && !page.retrying_failure)
            {
                prepend.set(None);
            }
            return;
        }
        if restoring_prepend.replace(Some(page.id)) == Some(page.id) {
            return;
        }
        let direction = restore_direction.clone();
        reading_owner.run(|| {
            spawn(async move {
                let _ = list_ref.measure_scroll_position().await;
                if prepend.get_untracked() != Some(page) {
                    return;
                }
                // The list already compensates nonzero offsets. At the hard
                // top restore the old row if the user hasn't scrolled away.
                if let Some(anchor) = page.anchor
                    && direction.get() == page.fence.direction_revision
                    && anchor.scroll_y <= 1.0
                    && last_offset.get_untracked().y.0 <= 1.0
                    && let Some(index) =
                        rows.with_untracked(|rows| rows.iter().position(|row| row.id == anchor.row))
                    && index > 0
                {
                    list_ref.scroll_to_index(
                        index as u32,
                        percentage(0.0),
                        px(-anchor.intra),
                        false,
                    );
                    let _ = list_ref.measure_scroll_position().await;
                }
                if prepend.get_untracked() == Some(page) {
                    prepend.set(None);
                }
            })
        });
    });
    let saved_navigation = message_navigation.clone();
    let saved_source = captured.clone();
    let restored = std::rc::Rc::new(std::cell::Cell::new(false));
    let latest_revision = std::rc::Rc::new(std::cell::Cell::new(
        saved_navigation
            .as_ref()
            .and_then(|navigation| navigation.state.get_untracked())
            .map_or(0, |state| state.latest_revision),
    ));
    let restoring = restoring_position.clone();
    let restore_attempt = signal(0_u64);
    let restore_user_generation = navigation.get_untracked();
    effect(move || {
        if !active.get() {
            return;
        }
        let _ = restore_attempt.get();
        let Some(saved) = saved_navigation
            .as_ref()
            .and_then(|navigation| navigation.state.get())
        else {
            return;
        };
        let current_keys = rows.with(|rows| rows.iter().map(|row| row.id).collect::<Vec<_>>());
        if current_keys.is_empty() {
            return;
        }
        let jump = saved.latest_revision > latest_revision.get();
        if (!jump && restored.get()) || restoring.replace(true) {
            return;
        }
        let source_id = saved_source.clone();
        if jump {
            prepend.set(None);
            set_follow(intents, source_id.clone(), true);
        }
        let generation = navigation.get_untracked();
        let restoring = restoring.clone();
        let restored = restored.clone();
        let latest_revision = latest_revision.clone();
        let saved_navigation = saved_navigation.clone();
        reading_owner.run(|| {
            spawn(async move {
                let _ = list_ref.measure_scroll_position().await;
                restoring.set(false);
                if !active.get_untracked() || source.get_untracked().as_ref() != Some(&source_id) {
                    return;
                }
                if navigation.get_untracked() != generation {
                    // A later JumpLatest still needs its own post-splice command;
                    // direct user navigation cancels only the old restoration.
                    if saved_navigation
                        .as_ref()
                        .and_then(|navigation| navigation.state.get_untracked())
                        .is_some_and(|next| next.latest_revision > saved.latest_revision)
                    {
                        restore_attempt.update(|attempt| *attempt = attempt.wrapping_add(1));
                    } else {
                        restored.set(true);
                    }
                    return;
                }
                if !jump && generation != restore_user_generation {
                    if saved_navigation
                        .as_ref()
                        .and_then(|navigation| navigation.state.get_untracked())
                        .is_some_and(|next| next.latest_revision > saved.latest_revision)
                    {
                        restore_attempt.update(|attempt| *attempt = attempt.wrapping_add(1));
                    } else {
                        restored.set(true);
                    }
                    return;
                }
                if !rows.with_untracked(|rows| rows.iter().map(|row| row.id).eq(current_keys)) {
                    restore_attempt.update(|attempt| *attempt = attempt.wrapping_add(1));
                    return;
                }
                if prepend.get_untracked().is_some() {
                    // The cache-revision effect owns this splice; its measured
                    // edge anchor is newer than the debounced navigation report.
                } else if !jump
                    && let Some(anchor) = handoff
                    && let Some(index) =
                        rows.with_untracked(|rows| rows.iter().position(|row| row.id == anchor.row))
                {
                    set_follow(intents, source_id, false);
                    restoring.set(true);
                    list_ref.scroll_to_index(
                        index as u32,
                        percentage(0.0),
                        px(-anchor.intra),
                        false,
                    );
                    latest_revision.set(saved.latest_revision);
                    restored.set(true);
                    // Programmatic relocation is not input to the pager.
                    let _ = list_ref.measure_scroll_position().await;
                    restoring.set(false);
                    if navigation.get_untracked() == generation
                        && active.get_untracked()
                        && let Some(navigation) = &saved_navigation
                    {
                        (navigation.send)(Navigation::Follow(false));
                    }
                } else if jump || saved.following {
                    set_follow(intents, source_id, true);
                    list_ref.scroll_to_end(false);
                    latest_revision.set(saved.latest_revision);
                    restored.set(true);
                } else if let Some(anchor) = saved.anchor
                    && let Some(index) =
                        rows.with_untracked(|rows| rows.iter().position(|row| row.id == anchor.row))
                {
                    list_ref.scroll_to_index(
                        index as u32,
                        percentage(0.0),
                        px(-anchor.intra),
                        false,
                    );
                    latest_revision.set(saved.latest_revision);
                    restored.set(true);
                }
            })
        });
    });
    // Report a logical row + intra-row offset, never a historical pixel offset.
    // Coalesce wheel/layout bursts and reject asynchronous results after a newer
    // navigation, source switch or JumpLatest.
    let viewable = signal(None::<(usize, usize)>);
    let reporting = std::rc::Rc::new(std::cell::Cell::new(false));
    let report_navigation = message_navigation.clone();
    let report_source = captured.clone();
    let report_viewport = Rc::new(move || {
        if !active.get_untracked()
            || protocol_controls_scroll
            || report_navigation.is_none()
            || reporting.replace(true)
        {
            return;
        }
        let reporting = reporting.clone();
        let report_navigation = report_navigation.clone();
        let report_source = report_source.clone();
        reading_owner.run(|| {
            spawn(async move {
                loop {
                    nsh_core::element::timer(std::time::Duration::from_millis(100)).await;
                    let Some((start, end)) = viewable.get_untracked().filter(|_| {
                        active.get_untracked()
                            && source.get_untracked().as_ref() == Some(&report_source)
                    }) else {
                        reporting.set(false);
                        return;
                    };
                    let Some(report_navigation) = report_navigation.as_ref() else {
                        reporting.set(false);
                        return;
                    };
                    let Some(projection) = report_navigation.projection.get_untracked() else {
                        reporting.set(false);
                        return;
                    };
                    let generation = navigation.get_untracked();
                    let jump = report_navigation.local_jump.get_untracked();
                    let following = follow.get_untracked();
                    let before = last_offset.get_untracked();
                    let shape = last_shape.get_untracked();
                    let current_keys = rows
                        .with_untracked(|rows| rows.iter().map(|row| row.id).collect::<Vec<_>>());
                    let measured_at = std::time::Instant::now();
                    let position = list_ref.measure_scroll_position().await;
                    if !active.get_untracked()
                        || source.get_untracked().as_ref() != Some(&report_source)
                    {
                        reporting.set(false);
                        return;
                    }
                    if report_navigation.projection.get_untracked().as_ref() != Some(&projection)
                        || report_navigation.local_jump.get_untracked() != jump
                        || follow.get_untracked() != following
                        || navigation.get_untracked() != generation
                        || last_offset.get_untracked() != before
                        || last_shape.get_untracked() != shape
                        || viewable.get_untracked() != Some((start, end))
                        || !rows.with_untracked(|rows| {
                            rows.iter()
                                .map(|row| row.id)
                                .eq(current_keys.iter().copied())
                        })
                    {
                        // The in-flight measurement coalesced the newer scroll
                        // or projection notification. Measure that state instead.
                        continue;
                    }
                    reporting.set(false);
                    let Some(position) = position else { return };
                    let Some(&row) = current_keys.get(position.index as usize) else {
                        return;
                    };
                    let Some(visible) = current_keys.get(start..=end) else {
                        return;
                    };
                    if visible.len() <= MAX_VIEWPORT_ROWS {
                        (report_navigation.send)(Navigation::Viewport {
                            sample: ViewportSample {
                                anchor: ViewportAnchor {
                                    row,
                                    intra: position.offset.0,
                                },
                                visible: visible.to_vec(),
                                following,
                            },
                            projection,
                            measured_at,
                        });
                    }
                    return;
                }
            })
        });
    });
    if let Some(navigation) = &message_navigation {
        let projection = navigation.projection;
        let report = report_viewport.clone();
        effect(move || {
            if active.get() && projection.get().is_some() && viewable.get().is_some() {
                report();
            }
        });
    }
    let demand_source = captured.clone();
    let demand_paging = scroll_paging.clone();
    let demand_navigation = message_navigation.clone();
    let demand_burst = burst.clone();
    let request_direction = direction_revision.clone();
    let measuring = std::rc::Rc::new(std::cell::Cell::new(false));
    // A refused admission never reaches the pager lane, so its retry surface
    // reads this scope instead of a load status. It names the generation, cache
    // revision and local JumpLatest epoch that refused: a later page, connection
    // or user jump makes it stale and dismisses the surface.
    let local_failure = signal(None::<paging::FailureScope>);
    let failure_paging = scroll_paging.clone();
    let failure_navigation = message_navigation.clone();
    let local_failed = computed(move || {
        let Some(stored) = local_failure.get() else {
            return false;
        };
        let Some(paging) = failure_paging.as_ref() else {
            return false;
        };
        let status = paging.status.get();
        stored
            == paging::FailureScope {
                request: paging.request_generation.get(),
                cache_revision: status.as_ref().map_or(0, |status| status.cache_revision),
                reader_revision: status.as_ref().map(|status| status.reader_revision),
                jump_epoch: failure_navigation
                    .as_ref()
                    .and_then(|navigation| navigation.state.get())
                    .map_or(0, |state| state.latest_revision),
                local_jump_epoch: local_jump.get(),
            }
    });
    let request: std::rc::Rc<dyn Fn(bool)> = std::rc::Rc::new(move |explicit_retry| {
        if !active.get_untracked() || prepend.get_untracked().is_some() {
            return;
        }
        // One measurement per source: overlapping wheel and offset callbacks,
        // including explicit retry, must not queue a second page demand.
        let Some(measurement) = paging::MeasurementGuard::acquire(measuring.clone()) else {
            return;
        };
        let Some(paging) = demand_paging.clone() else {
            return;
        };
        if source.get_untracked().as_ref() != Some(&demand_source)
            || !paging::can_request(
                paging.has_earlier.get_untracked(),
                paging.status.get_untracked().map(|status| status.load),
                explicit_retry,
            )
        {
            return;
        }
        let revision = paging
            .status
            .get_untracked()
            .map(|status| status.cache_revision)
            .unwrap_or(0);
        if !explicit_retry && !demand_burst.borrow().available() {
            return;
        }
        // Everything one demand is fenced by is snapshotted here, before the
        // measurement awaits: the published JumpLatest epoch, the local one the
        // jump button advances synchronously, the dispatch generation the
        // command must carry, and the cache revision the measurement names.
        let admission = paging::DemandFence {
            jump_epoch: demand_navigation
                .as_ref()
                .and_then(|navigation| navigation.state.get_untracked())
                .map_or(0, |state| state.latest_revision),
            local_jump_epoch: local_jump.get_untracked(),
            request: paging.request_generation.get_untracked(),
            cache_revision: revision,
            reader_revision: paging
                .status
                .get_untracked()
                .map(|status| status.reader_revision),
            direction_revision: request_direction.get(),
        };
        let scope = paging::FailureScope {
            request: admission.request,
            cache_revision: admission.cache_revision,
            reader_revision: admission.reader_revision,
            jump_epoch: admission.jump_epoch,
            local_jump_epoch: admission.local_jump_epoch,
        };
        // A refusal stays refused for its own scope; re-demanding it on every
        // wheel tick would just refill the mailbox. Explicit retry is the
        // reader's decision and bypasses this gate.
        if paging::locally_failed(local_failure.get_untracked(), scope, explicit_retry) {
            return;
        }
        let demand_navigation = demand_navigation.clone();
        let demand_source = demand_source.clone();
        let demand_direction = request_direction.clone();
        let demand_burst = demand_burst.clone();
        let id = prepend_id.get().wrapping_add(1);
        prepend_id.set(id);
        let retrying_failure = paging
            .status
            .get_untracked()
            .is_some_and(|status| matches!(status.load, HistoryLoad::Failed(_)));
        // The reading owner, not the admitting callback, owns the measurement.
        reading_owner.run(|| {
            spawn(async move {
                // Cleared on every exit, including this task's cancellation.
                let _measurement = measurement;
                // One admission retry: a mailbox that was full when the demand
                // was measured may have space by now.
                let mut attempts = 0_u32;
                // One fence test for this demand, reused at each asynchronous
                // boundary. The current optional status is read once per check
                // so its fences and eligibility come from one observation.
                let still_wanted = || {
                    if !active.get_untracked() {
                        return false;
                    }
                    let status = paging.status.get_untracked();
                    paging::demand_accepted(
                        admission,
                        paging::DemandFence {
                            jump_epoch: demand_navigation
                                .as_ref()
                                .and_then(|navigation| navigation.state.get_untracked())
                                .map_or(0, |state| state.latest_revision),
                            local_jump_epoch: local_jump.get_untracked(),
                            request: paging.request_generation.get_untracked(),
                            cache_revision: status
                                .as_ref()
                                .map_or(0, |status| status.cache_revision),
                            reader_revision: status.as_ref().map(|status| status.reader_revision),
                            direction_revision: demand_direction.get(),
                        },
                        source.get_untracked().as_ref() == Some(&demand_source),
                        explicit_retry,
                        at_start.get_untracked(),
                        paging.has_earlier.get_untracked(),
                        status.map(|status| status.load),
                    )
                };
                loop {
                    let mut before_y = last_offset.get_untracked().y.0;
                    let mut measured_ids = rows
                        .with_untracked(|rows| rows.iter().map(|row| row.id).collect::<Vec<_>>());
                    let mut remeasured = false;
                    let position = loop {
                        let position = list_ref.measure_scroll_position().await;
                        if !still_wanted() {
                            return;
                        }
                        // Reaching the hard top while the sample was pending leaves
                        // it naming a row from the old offset. Only the hard top
                        // lacks native splice compensation, so remeasure once; the
                        // next iteration retests every fence above.
                        let current_y = last_offset.get_untracked().y.0;
                        if paging::needs_remeasurement(before_y, current_y, remeasured) {
                            remeasured = true;
                            before_y = current_y;
                            measured_ids = rows.with_untracked(|rows| {
                                rows.iter().map(|row| row.id).collect::<Vec<_>>()
                            });
                            continue;
                        }
                        break position;
                    };
                    // The admission is attempted before the anchor, the follow
                    // mode or the burst gate move: a refused demand leaves all
                    // three exactly as the reader left them.
                    match (paging.request)(admission.request) {
                        Ok(()) => {}
                        Err(code) if paging::may_retry_admission(attempts, code) => {
                            attempts = attempts.saturating_add(1);
                            // 50 ms is only a delay, not a deadline: the mailbox
                            // may still be full. Recheck every fence after it,
                            // then remeasure while keeping this one guard.
                            nsh_core::element::timer(std::time::Duration::from_millis(50)).await;
                            if !still_wanted() {
                                return;
                            }
                            continue;
                        }
                        Err(_) => {
                            local_failure.set(Some(scope));
                            return;
                        }
                    }
                    let anchor = position
                        .filter(|_| (last_offset.get_untracked().y.0 - before_y).abs() <= 1.0)
                        .and_then(|position| {
                            rows.with_untracked(|rows| {
                                let index = position.index as usize;
                                let current = rows.iter().map(|row| row.id).collect::<Vec<_>>();
                                paging::anchor_row_preserved(&measured_ids, &current, index).then(
                                    || paging::EdgeAnchor {
                                        row: current[index],
                                        intra: position.offset.0,
                                        scroll_y: before_y,
                                    },
                                )
                            })
                        });
                    prepend.set(Some(paging::Prepend {
                        id,
                        fence: admission,
                        anchor,
                        retrying_failure,
                    }));
                    // The pause rides the accepted history command itself, so
                    // this action never enqueues a second command here.
                    set_follow(intents, demand_source.clone(), false);
                    demand_burst.borrow_mut().consume_current();
                    local_failure.set(None);
                    return;
                }
            })
        });
    });
    let prefetch = request.clone();
    let wheel_prefetch = request.clone();
    let wheel_source = captured.clone();
    let wheel_direction = direction_revision.clone();
    let wheel_burst = burst.clone();
    let wheel_navigation = message_navigation.clone();
    let scroll_reporting = report_viewport.clone();
    let scroll_navigation = message_navigation.clone();
    let scroll_direction = direction_revision.clone();
    let scroll_restoring = restoring_position;
    let stream = scroll()
        .scrollbar(true)
        .focusable(true)
        .element_ref(&transcript_ref)
        .on_wheel(move |event: &WheelEvent| {
            if protocol_controls_scroll
                || !active.get_untracked()
                || source.get_untracked().as_ref() != Some(&wheel_source)
            {
                return;
            }
            let delta = event.delta.xy().1;
            if delta > 0.0 {
                navigation.update(|generation| *generation = generation.wrapping_add(1));
                wheel_direction.set(wheel_direction.get().wrapping_add(1));
                wheel_burst.borrow_mut().reverse();
            } else if delta < 0.0 {
                if handoff.is_some() {
                    navigation.update(|generation| *generation = generation.wrapping_add(1));
                }
                // Wheel intent is available even when the first movement also
                // changes the list's measured extent. Do not pause an underflow
                // reader that can't actually move unless a page is admitted.
                let can_move_up = last_offset.get_untracked().y.0 > space::XS;
                if can_move_up && follow.get_untracked() {
                    set_follow(intents, wheel_source.clone(), false);
                    if let Some(navigation) = &wheel_navigation {
                        (navigation.send)(Navigation::Follow(false));
                    }
                }
                {
                    let mut burst = wheel_burst.borrow_mut();
                    burst.observe(std::time::Instant::now());
                    if prepend.get_untracked().is_some() {
                        burst.consume_current();
                    }
                }
                // Also works at offset zero when no Scroll callback is emitted.
                if at_start.get_untracked() {
                    wheel_prefetch(false);
                }
            }
        })
        .on_scroll(move |event: &nsh_core::element::ScrollEvent| {
            if source.get_untracked().as_ref() != Some(&scroll_source) {
                return;
            }
            dispatch_scroll(scroll_probe.as_deref(), event, || {
                let shape = (event.content_size, event.size, event.zoom_scale);
                let stable_geometry = last_shape.get_untracked() == Some(shape);
                last_shape.set(Some(shape));
                let old_offset = last_offset.get_untracked();
                if !active.get_untracked() {
                    last_offset.set(event.offset);
                    return;
                }
                // Until the accepted revision changes this is still the old list.
                // A scrollbar/key event during the fetch is genuine navigation;
                // only splice compensation after the new revision is synthetic.
                let pending = prepend.get_untracked();
                let before_splice = pending.is_some_and(|page| {
                    scroll_paging
                        .as_ref()
                        .and_then(|paging| paging.status.get_untracked())
                        .is_some_and(|status| status.cache_revision == page.fence.cache_revision)
                });
                let user_moved = stable_geometry
                    && old_offset != event.offset
                    && !scroll_restoring.get()
                    && (pending.is_none() || before_splice);
                if before_splice
                    && old_offset.y.0 > 1.
                    && event.offset.y.0 <= 1.
                    && let Some(mut page) = pending
                    && scroll_direction.get() == page.fence.direction_revision
                    && let Some(row) = rows.with_untracked(|rows| rows.first().map(|row| row.id))
                {
                    // At the outer hard edge the first list row starts below the
                    // reader's top inset. Preserve that row, not the row sampled
                    // farther down the list when prefetch was first admitted.
                    page.anchor = Some(paging::EdgeAnchor {
                        row,
                        intra: event.offset.y.0 - space::LG,
                        scroll_y: event.offset.y.0,
                    });
                    prepend.set(Some(page));
                }
                if user_moved {
                    // Also invalidate an old top anchor for keyboard/scrollbar
                    // navigation, even when the reader later returns to that offset.
                    navigation.update(|generation| *generation = generation.wrapping_add(1));
                }
                if user_moved && event.offset.y.0 > old_offset.y.0 {
                    // Downward movement is the only reading reversal that cancels
                    // an automatic demand; continued upward motion keeps its value.
                    scroll_direction.set(scroll_direction.get().wrapping_add(1));
                    burst.borrow_mut().reverse();
                }
                // A top approach is demand. Layout, page arrival and background
                // revisions alone must not drain every page of a large session.
                at_start.set(event.offset.y.0 <= (event.size.height.0 * 0.75).max(space::LG * 4.0));
                if user_moved && event.offset.y.0 < old_offset.y.0 {
                    burst.borrow_mut().observe(std::time::Instant::now());
                }
                if user_moved
                    && let Some(paging) = &scroll_paging
                    && paging::should_prefetch(
                        stable_geometry,
                        old_offset.y.0,
                        event.offset.y.0,
                        event.size.height.0,
                        paging.has_earlier.get_untracked(),
                        paging.status.get_untracked().map(|status| status.load),
                    )
                {
                    prefetch(false);
                }
                let remaining =
                    event.content_size.height.0 - event.size.height.0 - event.offset.y.0;
                if !scroll_restoring.get() {
                    // Actual geometry, updated on size-only events too: a fold or a
                    // new row can push the tail away without any scroll offset move.
                    at_latest.set(remaining <= space::XS);
                }
                // A layout-induced clamp can move the offset too. Keep follow
                // intent across geometry changes, and re-pin after a viewport
                // resize even if the content wrapper itself did not relayout.
                if !stable_geometry
                    && remaining > space::XS
                    && follow.get_untracked()
                    && prepend.get_untracked().is_none()
                    && !scroll_restoring.get()
                {
                    list_ref.scroll_to_end(false);
                }
                if old_offset != event.offset {
                    last_offset.set(event.offset);
                    if user_moved {
                        let was_following = follow.get_untracked();
                        let following = if event.offset.y.0 < old_offset.y.0 {
                            was_following && remaining <= space::XS
                        } else {
                            was_following || remaining <= space::XS
                        };
                        if following != was_following {
                            set_follow(intents, scroll_source.clone(), following);
                            if let Some(navigation) = &scroll_navigation {
                                (navigation.send)(Navigation::Follow(following));
                            }
                        }
                    }
                    scroll_reporting();
                }
            });
        })
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .on_layout(move |bounds: &Bounds<Points>| {
                    dispatch_scroll(layout_probe.as_deref(), bounds, || {
                        if active.get_untracked()
                            && source.get_untracked().as_ref() == Some(&layout_source)
                            && follow.get_untracked()
                            && prepend.get_untracked().is_none()
                        {
                            list_ref.scroll_to_end(false);
                        }
                    });
                })
                .px(move || px(inset.get()))
                // The composer's measure, not a second reading boundary: the
                // messages' left and right edges land on the surface's edges.
                .child(
                    view()
                        .flex_col()
                        .w_full()
                        .max_w(px(dimension::READING_MAX))
                        .mx(auto())
                        .min_w(px(0.0))
                        .px(px(dimension::READING_INSET_X))
                        .gap(px(space::LG))
                        .pt(px(space::LG))
                        .child(each(
                            move || {
                                if !rows.get().is_empty() {
                                    return Vec::new();
                                }
                                copy.with(|i18n| {
                                    let mut i18n = i18n.borrow_mut();
                                    vec![(
                                        i18n.tr(MessageId::SessionNoConversation, &[]),
                                        i18n.tr(MessageId::ConversationEmptyDetail, &[]),
                                    )]
                                })
                            },
                            |labels| labels.clone(),
                            move |labels, _| {
                                let (title, detail) = labels.get_untracked();
                                style::empty_state("message-square", &title, &detail)
                            },
                        ))
                        .child(
                            virtual_list(
                                move || rows.with(Vec::len),
                                move |position| {
                                    let bound = computed(move || {
                                        rows.with(|rows| rows.get(position.index()).cloned())
                                    });
                                    // A recycled cell position is not message identity:
                                    // callbacks and disclosure ownership rebind under RowId.
                                    let row_probe = row_probe.clone();
                                    each(
                                        move || bound.get().into_iter().collect::<Vec<_>>(),
                                        |row| row.id,
                                        move |row, _| {
                                            if let Some(probe) = &row_probe {
                                                probe();
                                            }
                                            reading.message_row(
                                                row,
                                                disclosures,
                                                RowStyle::Session,
                                                copy,
                                            )
                                        },
                                    )
                                },
                            )
                            .element_ref(&list_ref)
                            .on_viewable_items_change(
                                move |event: &nsh_core::element::ViewableItems| {
                                    viewable.set(event.viewable);
                                    report_viewport();
                                },
                            )
                            .keys(move || {
                                rows.with(|rows| rows.iter().map(|row| row.id).collect::<Vec<_>>())
                            })
                            // The floating reading controls hang over the end of
                            // the stream. A list footer is part of the list's own
                            // scroll extent, unlike parent padding, so the last row
                            // (including the work footer) can clear the controls.
                            .footer(view().h(px(dimension::COMPOSER_ACTION
                                + dimension::COMPOSER_WRAP_INSET_TOP
                                + space::XS)))
                            .viewport(ListViewport::Parent)
                            .estimated_item_size(px(180.0))
                            .row_gap(px(space::LG)),
                        ),
                ),
        );
    view()
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(stream)
        .child(feedback(PagingFeedback {
            status: feedback_paging.as_ref().map(|paging| paging.status),
            has_earlier: feedback_paging.as_ref().map(|paging| paging.has_earlier),
            local_failure: local_failed,
            at_start: at_start.read_only(),
            retry: Rc::new(move || request(true)),
            copy,
        }))
}

/// The composer places this action under its own retained host.
pub fn jump_latest(
    source: Memo<Option<ReadingSource>>,
    rows: Memo<Vec<TranscriptRow>>,
    reading: ReadingState,
    navigation: MessageNavigation,
    restore_failure: Memo<Option<crate::navigation::BookmarkFailure>>,
    copy: ViewCopy,
) -> impl IntoElement {
    let label = move || match restore_failure.get() {
        Some(crate::navigation::BookmarkFailure::TimedOut) => {
            MessageId::SessionRestoreTimedOutLatest
        }
        Some(crate::navigation::BookmarkFailure::Unresolved) => {
            MessageId::SessionRestoreFailedLatest
        }
        None => MessageId::SessionJumpLatest,
    };
    // The composer anchors this content-sized action on the shared reading
    // right edge; the transcript's final inset clears its floating hit region.
    style::label_action("arrow-down")
        .style_when(
            move || {
                restore_failure.get().is_none()
                    && (reading.at_latest.get() || rows.get().is_empty())
            },
            |s| s.hidden(),
        )
        .h(px(dimension::COMPOSER_ACTION))
        .min_h(px(dimension::COMPOSER_ACTION))
        // Shared small-control recipe, independently anchored from Agent.
        .px(px(dimension::COMPOSER_PICKER_INSET_X))
        .gap(px(dimension::COMPOSER_PICKER_GAP))
        .accessibility_label(move || {
            Some(copy.with(|i18n| i18n.borrow_mut().tr(label(), &[])).into())
        })
        .on_press(move || {
            let Some(source) = source.get_untracked() else {
                return;
            };
            // Advance the local jump epoch before changing follow or
            // scrolling: the restore and demand fences see the user's
            // jump immediately, without waiting for the command round-trip.
            (navigation.local_jump).update(|epoch| *epoch = epoch.wrapping_add(1));
            // Follow is a scroll policy, not a history rewrite: keep every
            // loaded row and its disclosure so jumping cannot fold anything.
            set_follow(reading.intents, source, true);
            // The scroll gesture that settles at the end would publish this
            // too, but an already-following intent would suppress it. Tell
            // the pager explicitly; following is not a history rewrite.
            (navigation.send)(Navigation::Follow(true));
            reading.list_ref.scroll_to_end(false);
        })
        .child(
            text(move || copy.with(|i18n| i18n.borrow_mut().tr(label(), &[]))).modern_secondary(),
        )
}
