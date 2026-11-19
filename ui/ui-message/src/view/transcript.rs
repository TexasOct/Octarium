//! Retained transcript rendering, scroll position and saved-history demand.
mod paging;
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
    navigation::{Navigation, NavigationView, ViewportAnchor},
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
    generation: Signal<u64>,
    // JumpLatest advances this before issuing its command and scroll.
    local_jump: Signal<u64>,
    send: Rc<dyn Fn(Navigation)>,
}

impl MessageNavigation {
    pub fn new(state: Memo<Option<NavigationView>>, send: impl Fn(Navigation) + 'static) -> Self {
        Self {
            state,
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
    let TranscriptContext {
        source,
        rows,
        reading,
        paging,
        message_navigation,
        inset,
        copy,
        probe,
    } = context;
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
    let at_start = signal(false);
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
        set_follow(intents, captured.clone(), saved.following);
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
    // Parent-list splices compensate nonzero offsets. At the exact top there
    // is no native anchor: retain the old first visible row before page I/O.
    let edge_anchor = signal(None::<paging::EdgeAnchor>);
    let edge_request = std::rc::Rc::new(std::cell::Cell::new(0_u64));
    let restore_source = captured.clone();
    let restore_paging = scroll_paging.clone();
    let restore_navigation = message_navigation.clone();
    let reading_owner = Owner::current();
    effect(move || {
        let Some(anchor) = edge_anchor.get() else {
            return;
        };
        // The JumpLatest click advances its epoch before the command or the
        // splice, so drop the old anchor here instead of keeping it alive until
        // the page arrives.
        let local_jump_epoch = restore_navigation
            .as_ref()
            .map_or(0, |navigation| navigation.local_jump.get());
        if anchor.local_jump_epoch != local_jump_epoch {
            edge_anchor.set(None);
            return;
        }
        let status = restore_paging
            .as_ref()
            .and_then(|paging| paging.status.get());
        let Some(status) = status else { return };
        if status.load.is_loading() {
            return;
        }
        if matches!(status.load, HistoryLoad::Failed(_)) {
            // Explicit retry captures before Loading is published; the old
            // Failed observation must not immediately discard that new anchor.
            return;
        }
        if status.cache_revision == anchor.revision {
            return;
        }
        let restore_source = restore_source.clone();
        let restore_navigation = restore_navigation.clone();
        // Let the keyed splice finish before installing a measured index pin;
        // a pin issued before that splice would be cleared by list mutation.
        // The effect clears its own pending signal and reruns. Put the task
        // under the source owner, not the computation that is about to clean up.
        reading_owner.run(|| {
            spawn(async move {
                let _ = list_ref.measure_scroll_position().await;
                let local_jump_epoch = restore_navigation
                    .as_ref()
                    .map_or(0, |navigation| navigation.local_jump.get_untracked());
                let jumped = restore_navigation
                    .as_ref()
                    .and_then(|navigation| navigation.state.get_untracked())
                    .is_some_and(|state| state.latest_revision > anchor.latest_revision)
                    || local_jump_epoch != anchor.local_jump_epoch;
                if source.get_untracked().as_ref() != Some(&restore_source)
                    || jumped
                    || anchor.scroll_y > 1.0
                    || last_offset.get_untracked().y.0 > 1.0
                {
                    // A nonzero offset is already compensated by the parent
                    // list's native splice. Only the hard top has no native
                    // anchor, so only that case may install an index pin.
                    if edge_anchor
                        .get_untracked()
                        .is_some_and(|current| current.request == anchor.request)
                    {
                        edge_anchor.set(None);
                    }
                    return;
                }
                if let Some(index) =
                    rows.with_untracked(|rows| rows.iter().position(|row| row.id == anchor.row))
                    && index > 0
                {
                    list_ref.scroll_to_index(
                        index as u32,
                        percentage(0.0),
                        px(-anchor.intra),
                        false,
                    );
                }
                // A newer request may have adopted this anchor while the
                // splice was settling; leave it for that page's restore.
                if edge_anchor
                    .get_untracked()
                    .is_some_and(|current| current.request == anchor.request)
                {
                    edge_anchor.set(None);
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
            edge_anchor.set(None);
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
                if source.get_untracked().as_ref() != Some(&source_id) {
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
                if edge_anchor.get_untracked().is_some() {
                    // The cache-revision effect owns this splice; its measured
                    // edge anchor is newer than the debounced navigation report.
                } else if jump || saved.following {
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
    let report_viewport: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || {
        if protocol_controls_scroll || follow.get_untracked() || reporting.replace(true) {
            return;
        }
        let reporting = reporting.clone();
        let report_navigation = report_navigation.clone();
        let report_source = report_source.clone();
        let generation = navigation.get_untracked();
        let current_keys =
            rows.with_untracked(|rows| rows.iter().map(|row| row.id).collect::<Vec<_>>());
        reading_owner.run(|| {
            spawn(async move {
                nsh_core::element::timer(std::time::Duration::from_millis(100)).await;
                if navigation.get_untracked() != generation
                    || source.get_untracked().as_ref() != Some(&report_source)
                {
                    reporting.set(false);
                    return;
                }
                let before = last_offset.get_untracked();
                let position = list_ref.measure_scroll_position().await;
                reporting.set(false);
                if follow.get_untracked()
                    || source.get_untracked().as_ref() != Some(&report_source)
                    || navigation.get_untracked() != generation
                    || last_offset.get_untracked() != before
                    || !rows.with_untracked(|rows| rows.iter().map(|row| row.id).eq(current_keys))
                {
                    return;
                }
                let Some(position) = position else { return };
                let Some((row, visible)) = rows.with_untracked(|rows| {
                    let row = rows.get(position.index as usize)?.id;
                    let visible = viewable
                        .get_untracked()
                        .map(|(start, end)| {
                            rows.iter()
                                .skip(start)
                                .take(end.saturating_sub(start).saturating_add(1))
                                .map(|row| row.id)
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_else(|| vec![row]);
                    Some((row, visible))
                }) else {
                    return;
                };
                if let Some(navigation) = report_navigation {
                    (navigation.send)(Navigation::Viewport {
                        anchor: ViewportAnchor {
                            row,
                            intra: position.offset.0,
                        },
                        visible,
                    });
                }
            })
        });
    });
    let demand_source = captured.clone();
    let demand_paging = scroll_paging.clone();
    let demand_navigation = message_navigation.clone();
    let requested_at = std::rc::Rc::new(std::cell::Cell::new(None::<(std::time::Instant, u64)>));
    // Direction is its own revision: continued upward motion advances the
    // general navigation generation, but only a downward reversal may cancel
    // an automatic demand.
    let direction_revision = std::rc::Rc::new(std::cell::Cell::new(0_u64));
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
        // Wheel and offset callbacks can describe the same gesture before the
        // worker publishes Loading. The same cache revision inside the window
        // is still one gesture; a page that advances the revision is new
        // progress and lets the next upward gesture demand immediately. The
        // cooldown is stamped after an accepted send, so an attempt cancelled
        // by its measurement cannot silence the reader's next one.
        if !explicit_retry
            && paging::within_cooldown(requested_at.get(), std::time::Instant::now(), revision)
        {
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
        let demand_edge_request = edge_request.clone();
        let demand_requested_at = requested_at.clone();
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
                    let mut measured_revision = paging
                        .status
                        .get_untracked()
                        .map(|status| status.cache_revision)
                        .unwrap_or(0);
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
                            measured_revision = paging
                                .status
                                .get_untracked()
                                .map(|status| status.cache_revision)
                                .unwrap_or(0);
                            measured_ids = rows.with_untracked(|rows| {
                                rows.iter().map(|row| row.id).collect::<Vec<_>>()
                            });
                            continue;
                        }
                        break position;
                    };
                    // The admission is attempted before the anchor, the follow
                    // mode or the cooldown move: a refused demand leaves all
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
                    // An anchor from another JumpLatest epoch, published or
                    // local, names a row the new epoch may have replaced; do
                    // not restore it.
                    if edge_anchor.get_untracked().is_some_and(|anchor| {
                        anchor.latest_revision != admission.jump_epoch
                            || anchor.local_jump_epoch != admission.local_jump_epoch
                    }) {
                        edge_anchor.set(None);
                    }
                    // A valid demand sends even when the measurement cannot safely
                    // name a row. The earliest un-restored anchor wins across rapid
                    // page loads: it names the row the reader actually held before
                    // the first splice, and a later request adopts it for cleanup.
                    let request_id = demand_edge_request.get().wrapping_add(1);
                    let mut anchor = edge_anchor.get_untracked();
                    if let Some(anchor) = &mut anchor {
                        anchor.request = request_id;
                        demand_edge_request.set(request_id);
                    } else if let Some(position) = position
                        && (last_offset.get_untracked().y.0 - before_y).abs() <= 1.0
                        && paging
                            .status
                            .get_untracked()
                            .map(|status| status.cache_revision)
                            .unwrap_or(0)
                            == measured_revision
                        && let Some(row) = rows.with_untracked(|rows| {
                            let index = position.index as usize;
                            let current = rows.iter().map(|row| row.id).collect::<Vec<_>>();
                            paging::anchor_row_preserved(&measured_ids, &current, index)
                                .then(|| current[index])
                        })
                    {
                        demand_edge_request.set(request_id);
                        anchor = Some(paging::EdgeAnchor {
                            row,
                            intra: position.offset.0,
                            scroll_y: before_y,
                            revision: measured_revision,
                            latest_revision: admission.jump_epoch,
                            local_jump_epoch: admission.local_jump_epoch,
                            request: request_id,
                        });
                    }
                    if let Some(anchor) = anchor {
                        edge_anchor.set(Some(anchor));
                    }
                    // The pause rides the accepted history command itself, so
                    // this action never enqueues a second command here.
                    set_follow(intents, demand_source.clone(), false);
                    demand_requested_at.set(Some((std::time::Instant::now(), revision)));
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
    let scroll_reporting = report_viewport.clone();
    let scroll_navigation = message_navigation.clone();
    let scroll_direction = direction_revision.clone();
    let scroll_restoring = restoring_position;
    let stream = scroll()
        .scrollbar(true)
        .focusable(true)
        .element_ref(&transcript_ref)
        .on_wheel(move |event: &WheelEvent| {
            if event.delta.xy().1 > 0.0 {
                navigation.update(|generation| *generation = generation.wrapping_add(1));
                wheel_direction.set(wheel_direction.get().wrapping_add(1));
            }
            if !protocol_controls_scroll
                && source.get_untracked().as_ref() == Some(&wheel_source)
                && event.delta.xy().1 < 0.0
                && at_start.get_untracked()
            {
                // Also works at offset zero / without overflow, when folded
                // messages leave too little content to emit another Scroll.
                wheel_prefetch(false);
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
                if stable_geometry && old_offset != event.offset && !scroll_restoring.get() {
                    // Also invalidate an old top anchor for keyboard/scrollbar
                    // navigation, even when the reader later returns to that offset.
                    navigation.update(|generation| *generation = generation.wrapping_add(1));
                }
                if stable_geometry && event.offset.y.0 > old_offset.y.0 && !scroll_restoring.get() {
                    // Downward movement is the only reading reversal that cancels
                    // an automatic demand; continued upward motion keeps its value.
                    scroll_direction.set(scroll_direction.get().wrapping_add(1));
                }
                // A top approach is demand. Layout, page arrival and background
                // revisions alone must not drain every page of a large session.
                at_start.set(event.offset.y.0 <= (event.size.height.0 * 0.75).max(space::LG * 4.0));
                if let Some(paging) = &scroll_paging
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
                // Size-only events during content growth must not pause follow.
                if old_offset != event.offset {
                    let was_following = follow.get_untracked();
                    if !scroll_restoring.get() {
                        set_follow(
                            intents,
                            scroll_source.clone(),
                            remaining <= space::LG && event.offset.y.0 >= old_offset.y.0,
                        );
                    }
                    last_offset.set(event.offset);
                    if was_following != follow.get_untracked()
                        && let Some(navigation) = &scroll_navigation
                    {
                        (navigation.send)(Navigation::Follow(follow.get_untracked()));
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
                        if source.get_untracked().as_ref() == Some(&layout_source)
                            && follow.get_untracked()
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
    copy: ViewCopy,
) -> impl IntoElement {
    // The composer anchors this content-sized action on the shared reading
    // right edge; the transcript's final inset clears its floating hit region.
    style::label_action("arrow-down")
        .style_when(
            move || reading.at_latest.get() || rows.get().is_empty(),
            |s| s.hidden(),
        )
        .h(px(dimension::COMPOSER_ACTION))
        .min_h(px(dimension::COMPOSER_ACTION))
        // Shared small-control recipe, independently anchored from Agent.
        .px(px(dimension::COMPOSER_PICKER_INSET_X))
        .gap(px(dimension::COMPOSER_PICKER_GAP))
        .accessibility_label(move || {
            Some(
                copy.with(|i18n| i18n.borrow_mut().tr(MessageId::SessionJumpLatest, &[]))
                    .into(),
            )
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
            text(move || copy.with(|i18n| i18n.borrow_mut().tr(MessageId::SessionJumpLatest, &[])))
                .modern_secondary(),
        )
}
