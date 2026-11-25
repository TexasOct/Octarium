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
use octarium_ui_message::{
    navigation::{
        BookmarkFailure, MAX_VIEWPORT_ROWS, Navigation, NavigationView, PublishedProjection,
        ViewportAnchor, ViewportSample,
    },
    rows::{RowId, TranscriptRow},
    view::{Disclosures, Reading, RowStyle, TranscriptScrollAnchor, ViewCopy},
};
use octarium_ui_theme::style::{self, ColorRole, dimension, space};

pub use self::state::admitted_source;
use self::state::{retire_disclosures, set_follow};

/// Exact reading identity: session, history generation and row scope.
pub type ReadingSource = (SessionKey, Option<u64>, Option<u64>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryLoad {
    Idle,
    Loading,
    LoadingNewer,
    Failed(ErrorCode),
}

impl HistoryLoad {
    pub fn is_loading(self) -> bool {
        matches!(self, Self::Loading | Self::LoadingNewer)
    }

    pub fn is_loading_earlier(self) -> bool {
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
    pub has_newer: Memo<bool>,
    /// RowId of the `SessionHistoryGap` row when newer history has been
    /// evicted from the sliding window.
    pub gap_row: Memo<Option<RowId>>,
    /// Dispatch generation admitted by the client. A stale demand is refused
    /// before enqueueing under a newer generation.
    pub request_generation: Memo<u64>,
    pub request: Rc<dyn Fn(u64) -> Result<(), ErrorCode>>,
    pub request_newer: Rc<dyn Fn(u64) -> Result<(), ErrorCode>>,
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

struct ScrollRestoreGuard(Rc<std::cell::Cell<u32>>);

impl ScrollRestoreGuard {
    fn enter(depth: Rc<std::cell::Cell<u32>>) -> Self {
        depth.set(depth.get().saturating_add(1));
        Self(depth)
    }
}

impl Drop for ScrollRestoreGuard {
    fn drop(&mut self) {
        self.0.set(self.0.get().saturating_sub(1));
    }
}

#[derive(Clone, Default)]
struct ScrollPhaseState {
    coasting: Rc<std::cell::Cell<bool>>,
    gesture: Rc<std::cell::Cell<u64>>,
}

impl ScrollPhaseState {
    fn drag_start(&self) {
        self.gesture.set(self.gesture.get().wrapping_add(1));
        self.coasting.set(false);
    }

    fn is_coasting(&self) -> bool {
        self.coasting.get()
    }

    fn interrupted(&self) {
        self.coasting.set(false);
    }
}

/// NSH already keeps the first surviving keyed row at its old inset. Only
/// intervene if that failed, if we need to clear overscroll, or if an old
/// fling would keep scrolling into the newly available range. Leave an
/// ongoing drag alone when the splice landed: the pointer still owns it.
fn prepend_correction(
    first_retained: usize,
    arrival_y: f32,
    post: Option<(usize, f32)>,
    coasting: bool,
) -> Option<(usize, f32)> {
    let at_top = paging::at_top_edge(arrival_y);
    let target = post.filter(|(index, _)| *index >= first_retained);
    if at_top {
        // At the old hard top we know the exact row/inset even if the
        // platform reported a negative offset during a rubber-band.
        let expected = (first_retained, paging::top_edge_intra(arrival_y));
        return (coasting
            || arrival_y < 0.0
            || target.is_none_or(|(index, intra)| {
                index != expected.0 || (intra - expected.1).abs() > 1.0
            }))
        .then_some(expected);
    }
    match target {
        Some(position) => coasting.then_some(position),
        None => Some((first_retained, paging::top_edge_intra(0.0))),
    }
}

async fn pin_to_index(
    list_ref: ElementRef,
    index: usize,
    intra: f32,
    still_valid: impl Fn() -> bool,
) {
    // Unmeasured rows above `index` fall back to `estimated_item_size`, so a
    // single `scroll_to_index` can land away from `index` when a large or
    // variable-height page arrives. Re-pin until the measured scroll position
    // matches `(index, intra)` or stops advancing.
    const MAX_PASSES: usize = 24;
    let mut prev = None;
    for _ in 0..MAX_PASSES {
        if !still_valid() {
            return;
        }
        list_ref.scroll_to_index(index as u32, percentage(0.0), px(-intra), false);
        let pos = list_ref.measure_scroll_position().await;
        if !still_valid() {
            return;
        }
        if let Some(pos) = pos
            && pos.index as usize == index
            && (pos.offset.0 - intra).abs() <= 1.0
        {
            break;
        }
        if pos.is_none() || prev == pos {
            break;
        }
        prev = pos;
    }
}

/// Shared by successive sources in one retained reading column and its jump control.
#[derive(Clone, Copy)]
pub struct ReadingState {
    disclosures: Disclosures,
    namespaces: Signal<HashMap<SessionKey, u64>>,
    intents: Signal<HashMap<ReadingSource, bool>>,
    at_latest: Signal<bool>,
    list_ref: ElementRef,
}

impl ReadingState {
    pub fn new(transcript_ref: ElementRef) -> Self {
        Self {
            disclosures: signal(HashMap::new()),
            namespaces: signal(HashMap::new()),
            intents: signal(HashMap::new()),
            at_latest: signal(true),
            list_ref: transcript_ref,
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

    pub fn list_ref(self) -> ElementRef {
        self.list_ref.clone()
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
    transcript_inner(captured, context, handoff, false, feedback)
}

/// Restore a verified preview anchor and automatically load earlier history when
/// folded tail items do not fill a single viewport height.
pub fn transcript_with_handoff_autofill<Feedback: IntoElement>(
    captured: ReadingSource,
    context: TranscriptContext,
    handoff: Option<ViewportAnchor>,
    feedback: impl FnOnce(PagingFeedback) -> Feedback,
) -> impl IntoElement {
    transcript_inner(captured, context, handoff, true, feedback)
}

fn transcript_inner<Feedback: IntoElement>(
    captured: ReadingSource,
    context: TranscriptContext,
    handoff: Option<ViewportAnchor>,
    autofill_underflow: bool,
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
        list_ref,
        ..
    } = reading;
    // A replacement source starts at its own reading position; the first scroll
    // event corrects this before it can hide a needed jump control.
    at_latest.set(true);
    let reading = Reading::new(rows);
    let last_offset = signal(Point::<Points>::default());
    let last_geometry = signal(None::<paging::ScrollGeometry>);
    let disclosure_scroll_hold = signal(0_u64);
    let scroll_paging = paging.clone();
    let feedback_paging = paging.clone();
    let at_start = signal(true);
    let at_newer_edge = signal(false);
    let navigation = message_navigation
        .as_ref()
        .map_or_else(|| signal(0_u64), |navigation| navigation.generation);
    let local_jump = message_navigation
        .as_ref()
        .map_or_else(|| signal(0_u64), |navigation| navigation.local_jump);
    let restoring_position = std::rc::Rc::new(std::cell::Cell::new(false));
    let programmatic_scroll = Rc::new(std::cell::Cell::new(0_u32));
    let auto_tail_pending = Rc::new(std::cell::Cell::new(false));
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
    let downward_direction = Rc::new(std::cell::Cell::new(0_u64));
    let restore_downward = downward_direction.clone();
    let burst = Rc::new(std::cell::RefCell::new(paging::UpwardBurst::default()));
    let downward_burst = Rc::new(std::cell::RefCell::new(paging::UpwardBurst::default()));
    let scroll_phase = ScrollPhaseState::default();
    // Keep the page in custody until its rows and the viewport have settled.
    let prepend = signal(None::<paging::Prepend>);
    let prepend_id = Rc::new(std::cell::Cell::new(0_u64));
    let restoring_prepend = std::cell::Cell::new(None);
    let saw_loading = Rc::new(std::cell::Cell::new(None));
    let effect_saw_loading = saw_loading.clone();
    let restore_source = captured.clone();
    let restore_paging = scroll_paging.clone();
    let restore_navigation = message_navigation.clone();
    let restore_programmatic = programmatic_scroll.clone();
    let restore_burst = burst.clone();
    let restore_downward_burst = downward_burst.clone();
    let restore_phase = scroll_phase.clone();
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
            effect_saw_loading.set(Some(page.id));
            return;
        }
        let revision = status.as_ref().map_or(0, |status| status.cache_revision);
        let has_direction = match page.direction {
            paging::PageDirection::Earlier => paging.has_earlier.get(),
            paging::PageDirection::Newer => paging.has_newer.get(),
        };
        if revision == page.fence.cache_revision {
            if effect_saw_loading.get() == Some(page.id)
                || !has_direction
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
        let arrival_y = last_offset.get_untracked().y.0;
        let gesture = restore_phase.gesture.get();
        let nav_gen = navigation.get_untracked();
        let downward = restore_downward.clone();
        let restore_programmatic = restore_programmatic.clone();
        let restore_burst = restore_burst.clone();
        let restore_downward_burst = restore_downward_burst.clone();
        let restore_phase = restore_phase.clone();
        let restore_source = restore_source.clone();
        reading_owner.run(|| {
            spawn(async move {
                let post = list_ref.measure_scroll_position().await;
                if prepend.get_untracked() != Some(page) {
                    return;
                }
                let same_position = || {
                    active.get_untracked()
                        && source.get_untracked().as_ref() == Some(&restore_source)
                        && !follow.get_untracked()
                        && local_jump.get_untracked() == page.fence.local_jump_epoch
                        && navigation.get_untracked() == nav_gen
                        && restore_phase.gesture.get() == gesture
                };
                if page.direction == paging::PageDirection::Earlier
                    && same_position()
                    && let Some(first_row) = page.first_row
                    && let Some(index) =
                        rows.with_untracked(|rows| paging::resolve_anchor_index(rows, first_row))
                    && index > 0
                    && let Some((index, intra)) = prepend_correction(
                        index,
                        arrival_y,
                        post.map(|pos| (pos.index as usize, pos.offset.0)),
                        restore_phase.is_coasting(),
                    )
                {
                    let _guard = ScrollRestoreGuard::enter(restore_programmatic.clone());
                    restore_phase.interrupted();
                    // The absolute command interrupts momentum. NSH pins this
                    // index itself as estimated sizes become real measurements.
                    list_ref.scroll_to_index(index as u32, percentage(0.0), px(-intra), false);
                    let _ = list_ref.measure_scroll_position().await;
                }
                if page.direction == paging::PageDirection::Newer
                    && same_position()
                    && downward.get() == page.fence.direction_revision
                    && let Some(anchor) = page.anchor
                    && let Some((index, replaced_id)) = rows.with_untracked(|rows| {
                        let index = paging::resolve_anchor_index(rows, anchor)?;
                        let replaced = rows.get(index).is_none_or(|row| row.id != anchor.row);
                        Some((index, replaced))
                    })
                    && replaced_id
                    && post.is_none_or(|pos| (pos.index as usize).abs_diff(index) > 1)
                {
                    let _guard = ScrollRestoreGuard::enter(restore_programmatic);
                    restore_phase.interrupted();
                    pin_to_index(list_ref, index, anchor.intra, || {
                        same_position()
                            && prepend.get_untracked() == Some(page)
                            && downward.get() == page.fence.direction_revision
                    })
                    .await;
                }
                if prepend.get_untracked() == Some(page) {
                    // Re-arm once the settled viewport is outside the trigger
                    // edge and not still coasting on the previous fling.
                    match page.direction {
                        paging::PageDirection::Earlier
                            if !restore_phase.is_coasting() && !at_start.get_untracked() =>
                        {
                            restore_burst.borrow_mut().leave_edge();
                        }
                        paging::PageDirection::Newer
                            if !restore_phase.is_coasting() && !at_newer_edge.get_untracked() =>
                        {
                            restore_downward_burst.borrow_mut().leave_edge();
                        }
                        _ => {}
                    }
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
    let saved_restored = restored.clone();
    let restoring = restoring_position;
    let saved_programmatic = programmatic_scroll.clone();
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
        let saved_programmatic = saved_programmatic.clone();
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
                    if !jump {
                        latest_revision.set(saved.latest_revision);
                        restored.set(true);
                    }
                } else if !jump
                    && let Some(anchor) = handoff
                    && let Some(index) =
                        rows.with_untracked(|rows| rows.iter().position(|row| row.id == anchor.row))
                {
                    set_follow(intents, source_id.clone(), false);
                    restoring.set(true);
                    let _programmatic = ScrollRestoreGuard::enter(saved_programmatic);
                    latest_revision.set(saved.latest_revision);
                    restored.set(true);
                    pin_to_index(list_ref, index, anchor.intra, || {
                        active.get_untracked()
                            && source.get_untracked().as_ref() == Some(&source_id)
                            && navigation.get_untracked() == generation
                    })
                    .await;
                    restoring.set(false);
                    if navigation.get_untracked() == generation
                        && active.get_untracked()
                        && let Some(navigation) = &saved_navigation
                    {
                        (navigation.send)(Navigation::Follow(false));
                    }
                } else if jump || saved.following {
                    set_follow(intents, source_id, true);
                    let _programmatic = ScrollRestoreGuard::enter(saved_programmatic);
                    list_ref.scroll_to_end(false);
                    latest_revision.set(saved.latest_revision);
                    restored.set(true);
                    let _ = list_ref.measure_scroll_position().await;
                } else if let Some(anchor) = saved.anchor
                    && let Some(index) =
                        rows.with_untracked(|rows| rows.iter().position(|row| row.id == anchor.row))
                {
                    let _programmatic = ScrollRestoreGuard::enter(saved_programmatic);
                    latest_revision.set(saved.latest_revision);
                    restored.set(true);
                    pin_to_index(list_ref, index, anchor.intra, || {
                        active.get_untracked()
                            && source.get_untracked().as_ref() == Some(&source_id)
                            && navigation.get_untracked() == generation
                    })
                    .await;
                }
            })
        });
    });
    // Report a logical row + intra-row offset, never a historical pixel offset.
    // Coalesce wheel/layout bursts and reject asynchronous results after a newer
    // navigation, source switch or JumpLatest.
    let viewable = signal(None::<(usize, usize)>);
    // Protect the reader's global session position on *any* prepend of older
    // rows — including when prefetch didn't trigger before hitting top, a page
    // arrived from a background reload/retry, or a request fence rotated in
    // flight. Always anchors against the reader's actual arrival-time offset.
    let prev_first_row = std::cell::RefCell::new(None::<paging::EdgeAnchor>);
    let untracked_prepend_epoch = Rc::new(std::cell::Cell::new(0_u64));
    let guard_source = captured.clone();
    let guard_programmatic = programmatic_scroll.clone();
    let guard_restored = saved_restored.clone();
    let guard_navigation = message_navigation.clone();
    let guard_phase = scroll_phase.clone();
    effect(move || {
        let (first_now, shifted_to) = rows.with(|rows| {
            let current_y = last_offset.get_untracked().y.0;
            let first = paging::edge_anchor_at(
                rows,
                0,
                paging::top_edge_intra(current_y),
                current_y.max(0.0),
            );
            let shifted = prev_first_row.borrow().and_then(|previous| {
                let index = paging::resolve_anchor_index(rows, previous)?;
                (index > 0).then_some(previous)
            });
            (first, shifted)
        });
        *prev_first_row.borrow_mut() = first_now;
        let Some(previous_first) = shifted_to else {
            return;
        };
        let has_pending_bookmark = !guard_restored.get()
            && guard_navigation
                .as_ref()
                .and_then(|nav| nav.state.get_untracked())
                .is_some_and(|state| state.anchor.is_some());
        if protocol_controls_scroll
            || !active.get_untracked()
            || source.get_untracked().as_ref() != Some(&guard_source)
            || follow.get_untracked()
            || prepend.get_untracked().is_some()
            || has_pending_bookmark
        {
            return;
        }
        let arrival_y = last_offset.get_untracked().y.0;
        let gesture = guard_phase.gesture.get();
        let nav_gen = navigation.get_untracked();
        let jump_epoch = local_jump.get_untracked();
        let epoch = untracked_prepend_epoch.get().wrapping_add(1);
        untracked_prepend_epoch.set(epoch);
        let guard_epoch = untracked_prepend_epoch.clone();
        let guard_source = guard_source.clone();
        let guard_programmatic = guard_programmatic.clone();
        let guard_phase = guard_phase.clone();
        reading_owner.run(|| {
            spawn(async move {
                let post = {
                    let _splice_guard = ScrollRestoreGuard::enter(guard_programmatic.clone());
                    list_ref.measure_scroll_position().await
                };
                let still_valid = || {
                    active.get_untracked()
                        && source.get_untracked().as_ref() == Some(&guard_source)
                        && !follow.get_untracked()
                        && prepend.get_untracked().is_none()
                        && local_jump.get_untracked() == jump_epoch
                        && navigation.get_untracked() == nav_gen
                        && guard_epoch.get() == epoch
                        && guard_phase.gesture.get() == gesture
                };
                if !still_valid() {
                    return;
                }
                let Some(index) =
                    rows.with_untracked(|rows| paging::resolve_anchor_index(rows, previous_first))
                else {
                    return;
                };
                if index == 0 {
                    return;
                }
                if let Some((index, intra)) = prepend_correction(
                    index,
                    arrival_y,
                    post.map(|pos| (pos.index as usize, pos.offset.0)),
                    guard_phase.is_coasting(),
                ) {
                    let _guard = ScrollRestoreGuard::enter(guard_programmatic);
                    guard_phase.interrupted();
                    list_ref.scroll_to_index(index as u32, percentage(0.0), px(-intra), false);
                    let _ = list_ref.measure_scroll_position().await;
                }
            })
        });
    });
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
                    let geometry = last_geometry.get_untracked();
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
                        || last_geometry.get_untracked() != geometry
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
    let request_prepend_id = prepend_id.clone();
    let measuring = std::rc::Rc::new(std::cell::Cell::new(false));
    let newer_measuring = measuring.clone();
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
    let admit_earlier: std::rc::Rc<dyn Fn(bool, bool)> = {
        const MAX_UNDERFLOW_PAGES: u8 = 3;
        let underflow_pages = Rc::new(std::cell::Cell::new(0_u8));
        let underflow_restored = saved_restored.clone();
        let underflow_navigation = demand_navigation.clone();
        std::rc::Rc::new(move |explicit_retry, underflow_fill| {
            if !active.get_untracked() || prepend.get_untracked().is_some() {
                return;
            }
            if underflow_fill {
                if !autofill_underflow
                    || protocol_controls_scroll
                    || underflow_pages.get() >= MAX_UNDERFLOW_PAGES
                {
                    return;
                }
                let has_pending_bookmark = !underflow_restored.get()
                    && underflow_navigation
                        .as_ref()
                        .and_then(|nav| nav.state.get_untracked())
                        .is_some_and(|state| state.anchor.is_some());
                if has_pending_bookmark {
                    return;
                }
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
            if !explicit_retry && !underflow_fill && !demand_burst.borrow().available() {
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
            let id = request_prepend_id.get().wrapping_add(1);
            request_prepend_id.set(id);
            let retrying_failure = paging
                .status
                .get_untracked()
                .is_some_and(|status| matches!(status.load, HistoryLoad::Failed(_)));
            let commit = {
                let demand_source = demand_source.clone();
                let demand_burst = demand_burst.clone();
                let underflow_pages = underflow_pages.clone();
                move || {
                    let current_y = last_offset.get_untracked().y.0;
                    let (anchor, first_row) = rows.with_untracked(|rows| {
                        let first = paging::edge_anchor_at(
                            rows,
                            0,
                            paging::top_edge_intra(current_y),
                            current_y.max(0.0),
                        );
                        let anchor =
                            paging::visible_edge_anchor(rows, viewable.get_untracked(), current_y);
                        (anchor, first)
                    });
                    prepend.set(Some(paging::Prepend {
                        id,
                        direction: paging::PageDirection::Earlier,
                        fence: admission,
                        anchor,
                        first_row,
                        retrying_failure,
                    }));
                    if underflow_fill {
                        underflow_pages.set(underflow_pages.get().saturating_add(1));
                    } else {
                        // The pause rides the accepted history command itself, so
                        // this action never enqueues a second command here.
                        navigation.update(|generation| *generation = generation.wrapping_add(1));
                        set_follow(intents, demand_source.clone(), false);
                        demand_burst.borrow_mut().consume_current();
                    }
                    local_failure.set(None);
                }
            };
            match (paging.request)(admission.request) {
                Ok(()) => {
                    commit();
                    if retrying_failure {
                        let retry_prepend = prepend;
                        let retry_saw_loading = saw_loading.clone();
                        reading_owner.run(|| {
                            spawn(async move {
                                nsh_core::element::timer(std::time::Duration::from_millis(500))
                                    .await;
                                if retry_prepend
                                    .get_untracked()
                                    .is_some_and(|page| page.id == id)
                                    && retry_saw_loading.get() != Some(id)
                                {
                                    retry_prepend.set(None);
                                }
                            })
                        });
                    }
                    return;
                }
                Err(code) if paging::may_retry_admission(0, code) => {}
                Err(_) => {
                    local_failure.set(Some(scope));
                    return;
                }
            }
            let demand_navigation = demand_navigation.clone();
            let demand_source = demand_source.clone();
            let demand_direction = request_direction.clone();
            // One admission retry for a momentarily full local mailbox.
            reading_owner.run(|| {
                spawn(async move {
                    let _measurement = measurement;
                    nsh_core::element::timer(std::time::Duration::from_millis(50)).await;
                    if !active.get_untracked() {
                        return;
                    }
                    let status = paging.status.get_untracked();
                    if !paging::demand_accepted(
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
                            reader_revision: status
                                .as_ref()
                                .map(|status| status.reader_revision),
                            direction_revision: demand_direction.get(),
                        },
                        source.get_untracked().as_ref() == Some(&demand_source),
                        explicit_retry || underflow_fill,
                        at_start.get_untracked(),
                        paging.has_earlier.get_untracked(),
                        status.map(|status| status.load),
                    ) {
                        return;
                    }
                    match (paging.request)(admission.request) {
                        Ok(()) => commit(),
                        Err(_) => local_failure.set(Some(scope)),
                    }
                })
            });
        })
    };
    let request: std::rc::Rc<dyn Fn(bool)> = {
        let admit = admit_earlier.clone();
        std::rc::Rc::new(move |explicit_retry| admit(explicit_retry, false))
    };
    let underflow_prefetch: std::rc::Rc<dyn Fn()> = {
        let admit = admit_earlier;
        std::rc::Rc::new(move || admit(false, true))
    };
    if autofill_underflow
        && !protocol_controls_scroll
        && let Some(paging) = &scroll_paging
    {
        let has_earlier = paging.has_earlier;
        let status = paging.status;
        let fill = underflow_prefetch.clone();
        effect(move || {
            let _ = status.get();
            let _ = prepend.get();
            let _ = rows.with(|rows| rows.len());
            if active.get()
                && has_earlier.get()
                && let Some(geometry) = last_geometry.get()
                && geometry.viewport.height.0 > 0.0
                && geometry.content.height.0 + space::XS < geometry.viewport.height.0
            {
                fill();
            }
        });
    }
    let newer_source = captured.clone();
    let newer_paging = scroll_paging.clone();
    let newer_navigation = message_navigation.clone();
    let newer_burst = downward_burst.clone();
    let newer_direction = downward_direction.clone();
    let newer_prepend_id = prepend_id;
    let request_newer: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || {
        if !active.get_untracked() || prepend.get_untracked().is_some() {
            return;
        }
        let Some(measurement) = paging::MeasurementGuard::acquire(newer_measuring.clone()) else {
            return;
        };
        let Some(paging) = newer_paging.clone() else {
            return;
        };
        if source.get_untracked().as_ref() != Some(&newer_source)
            || !paging::can_request(
                paging.has_newer.get_untracked(),
                paging.status.get_untracked().map(|status| status.load),
                false,
            )
        {
            return;
        }
        if !newer_burst.borrow().available() {
            return;
        }
        let revision = paging
            .status
            .get_untracked()
            .map(|status| status.cache_revision)
            .unwrap_or(0);
        let admission = paging::DemandFence {
            jump_epoch: newer_navigation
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
            direction_revision: newer_direction.get(),
        };
        let id = newer_prepend_id.get().wrapping_add(1);
        newer_prepend_id.set(id);
        let commit = {
            let newer_source = newer_source.clone();
            let newer_burst = newer_burst.clone();
            move || {
                let current_y = last_offset.get_untracked().y.0;
                let anchor = rows.with_untracked(|rows| {
                    paging::visible_edge_anchor(rows, viewable.get_untracked(), current_y)
                });
                prepend.set(Some(paging::Prepend {
                    id,
                    direction: paging::PageDirection::Newer,
                    fence: admission,
                    anchor,
                    first_row: None,
                    retrying_failure: false,
                }));
                set_follow(intents, newer_source.clone(), false);
                newer_burst.borrow_mut().consume_current();
            }
        };
        match (paging.request_newer)(admission.request) {
            Ok(()) => {
                commit();
                return;
            }
            Err(code) if paging::may_retry_admission(0, code) => {}
            Err(_) => return,
        }
        let newer_navigation = newer_navigation.clone();
        let newer_source = newer_source.clone();
        let newer_direction = newer_direction.clone();
        reading_owner.run(|| {
            spawn(async move {
                let _measurement = measurement;
                nsh_core::element::timer(std::time::Duration::from_millis(50)).await;
                if !active.get_untracked() {
                    return;
                }
                let status = paging.status.get_untracked();
                if !paging::demand_accepted(
                    admission,
                    paging::DemandFence {
                        jump_epoch: newer_navigation
                            .as_ref()
                            .and_then(|navigation| navigation.state.get_untracked())
                            .map_or(0, |state| state.latest_revision),
                        local_jump_epoch: local_jump.get_untracked(),
                        request: paging.request_generation.get_untracked(),
                        cache_revision: status.as_ref().map_or(0, |status| status.cache_revision),
                        reader_revision: status.as_ref().map(|status| status.reader_revision),
                        direction_revision: newer_direction.get(),
                    },
                    source.get_untracked().as_ref() == Some(&newer_source),
                    false,
                    at_newer_edge.get_untracked(),
                    paging.has_newer.get_untracked(),
                    status.map(|status| status.load),
                ) {
                    return;
                }
                if (paging.request_newer)(admission.request).is_ok() {
                    commit();
                }
            })
        });
    });
    let prefetch = request.clone();
    let prefetch_newer = request_newer.clone();
    let wheel_prefetch = request.clone();
    let wheel_prefetch_newer = request_newer;
    let load_more_prefetch = request.clone();
    let load_more_source = captured.clone();
    let load_more_burst = burst.clone();
    let wheel_source = captured.clone();
    let wheel_direction = direction_revision.clone();
    let wheel_downward_direction = downward_direction.clone();
    let wheel_burst = burst.clone();
    let wheel_downward_burst = downward_burst.clone();
    let wheel_navigation = message_navigation.clone();
    let scroll_reporting = report_viewport.clone();
    let scroll_navigation = message_navigation.clone();
    let scroll_direction = direction_revision;
    let scroll_downward_direction = downward_direction;
    let scroll_burst = burst.clone();
    let scroll_downward_burst = downward_burst.clone();
    let momentum_end_burst = burst.clone();
    let momentum_end_downward_burst = downward_burst.clone();
    let scroll_end_burst = burst;
    let scroll_end_downward_burst = downward_burst;
    let scroll_programmatic = programmatic_scroll;
    let scroll_auto_tail = auto_tail_pending.clone();
    let layout_auto_tail = auto_tail_pending;
    let wheel_restored = saved_restored;
    let viewable_paging = scroll_paging.clone();
    let initial_following = follow.get_untracked() && handoff.is_none();
    let active_tail = layout_auto_tail.clone();
    let active_source = captured.clone();
    let anchor_list_ref = list_ref.clone();
    provide_context(TranscriptScrollAnchor {
        list_ref: anchor_list_ref,
        at_bottom_with_surplus: std::rc::Rc::new(move || {
            let offset_y = last_offset.get_untracked().y.0;
            if offset_y <= space::XS {
                return false;
            }
            if at_latest.get_untracked() {
                return true;
            }
            last_geometry.get_untracked().is_some_and(|geometry| {
                geometry.content.height.0 - geometry.viewport.height.0 - offset_y <= space::MD
            })
        }),
        on_disclosure_opened: std::rc::Rc::new(move || {
            let generation = disclosure_scroll_hold.get_untracked().wrapping_add(1).max(1);
            disclosure_scroll_hold.set(generation);
            spawn(async move {
                nsh_core::element::timer(std::time::Duration::from_millis(300)).await;
                if disclosure_scroll_hold.get_untracked() == generation {
                    disclosure_scroll_hold.set(0);
                }
            });
        }),
    });
    effect(move || {
        if active.get()
            && !protocol_controls_scroll
            && source.get_untracked().as_ref() == Some(&active_source)
            && follow.get_untracked()
            && disclosure_scroll_hold.get_untracked() == 0
            && prepend.get_untracked().is_none()
            && !rows.with_untracked(Vec::is_empty)
        {
            active_tail.set(true);
            list_ref.scroll_to_end(false);
        }
    });
    let stream = virtual_list(
        move || rows.with(Vec::len),
        move |position| {
            let bound = computed(move || rows.with(|rows| rows.get(position.index()).cloned()));
            // Each cell spans the full scroll viewport width so the scrollbar
            // stays on the pane's right edge while the message column centers
            // inside the reading measure.
            let row_probe = row_probe.clone();
            view()
                .w_full()
                .min_w(px(0.0))
                .px(move || px(inset.get()))
                .child(
                    view()
                        .flex_col()
                        .w_full()
                        .max_w(px(dimension::READING_MAX))
                        .mx(auto())
                        .min_w(px(0.0))
                        .px(px(dimension::READING_INSET_X))
                        .child(each(
                            move || bound.get().into_iter().collect::<Vec<_>>(),
                            |row| row.id,
                            move |row, _| {
                                // A recycled cell position is not message identity:
                                // callbacks and disclosure ownership rebind under RowId.
                                if let Some(probe) = &row_probe {
                                    probe();
                                }
                                reading.message_row(row, disclosures, RowStyle::Session, copy)
                            },
                        )),
                )
        },
    )
    .flex_1()
    .min_h(px(0.0))
    .min_w(px(0.0))
    .scrollbar(true)
    .focusable(true)
    .element_ref(&list_ref)
    .keys(move || rows.with(|rows| rows.iter().map(|row| row.id).collect::<Vec<_>>()))
    .content_padding_top(px(space::LG))
    .row_gap(px(space::LG))
    .estimated_item_size(px(180.0))
    .empty(
        view()
            .w_full()
            .min_w(px(0.0))
            .px(move || px(inset.get()))
            .child(
                view()
                    .flex_col()
                    .w_full()
                    .max_w(px(dimension::READING_MAX))
                    .mx(auto())
                    .min_w(px(0.0))
                    .px(px(dimension::READING_INSET_X))
                    .child(each(
                        move || {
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
                    )),
            ),
    )
    // The floating reading controls hang over the end of the stream. A list
    // footer is part of the list's own scroll extent, unlike parent padding,
    // so the last row (including the work footer) can clear the controls.
    .footer(view().h(px(dimension::COMPOSER_ACTION
        + dimension::COMPOSER_WRAP_INSET_TOP
        + space::XS)))
    // Registering `on_load_more_at_start` on an own-viewport virtual list opts
    // into NSH's native top-of-list splice anchoring (`visible_anchor`) even at
    // offset <= 0, eliminating top-edge jumps across prepends and fast scrolls.
    // The callback itself still respects user upward burst intent so mounts and
    // page arrivals never auto-drain a large session.
    .load_more_at_start_threshold(0.75)
    .on_load_more_at_start(move || {
        if !protocol_controls_scroll
            && active.get_untracked()
            && source.get_untracked().as_ref() == Some(&load_more_source)
            && load_more_burst.borrow().available()
        {
            load_more_prefetch(false);
        }
    })
    .on_layout(move |bounds: &Bounds<Points>| {
        dispatch_scroll(layout_probe.as_deref(), bounds, || {
            if active.get_untracked()
                && source.get_untracked().as_ref() == Some(&layout_source)
                && follow.get_untracked()
                && disclosure_scroll_hold.get_untracked() == 0
                && prepend.get_untracked().is_none()
            {
                layout_auto_tail.set(true);
                list_ref.scroll_to_end(false);
            }
        });
    })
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
            {
                let mut burst = wheel_downward_burst.borrow_mut();
                burst.observe(std::time::Instant::now());
                if prepend.get_untracked().is_some() {
                    burst.consume_current();
                }
            }
            if at_newer_edge.get_untracked() {
                wheel_prefetch_newer();
            }
        } else if delta < 0.0 {
            if handoff.is_some() || !wheel_restored.get() {
                navigation.update(|generation| *generation = generation.wrapping_add(1));
            }
            wheel_downward_direction.set(wheel_downward_direction.get().wrapping_add(1));
            wheel_downward_burst.borrow_mut().reverse();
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
            let geometry = paging::ScrollGeometry {
                content: event.content_size,
                viewport: event.size,
                zoom_scale: event.zoom_scale,
            };
            let prev_geometry = last_geometry.get_untracked();
            let same_geometry = prev_geometry == Some(geometry);
            last_geometry.set(Some(geometry));
            let old_offset = last_offset.get_untracked();
            last_offset.set(event.offset);
            if !active.get_untracked() {
                if event.size.height.0 > 0.0 {
                    at_start
                        .set(event.offset.y.0 <= (event.size.height.0 * 0.75).max(space::LG * 4.0));
                }
                return;
            }
            let remaining = event.content_size.height.0 - event.size.height.0 - event.offset.y.0;
            let auto_tail_landed = scroll_auto_tail.get()
                && follow.get_untracked()
                && remaining <= space::XS
                && event.offset.y.0 >= old_offset.y.0;
            if auto_tail_landed || event.offset.y.0 < old_offset.y.0 {
                scroll_auto_tail.set(false);
            }
            // Until the accepted revision changes this is still the old list.
            // A fast flick, scrollbar drag or key scroll through unmeasured
            // rows is genuine navigation even while `content_size` adjusts;
            // pure above-viewport `ScrollBy` compensation and bottom clamps
            // are filtered out by `is_user_scroll_move`.
            let pending = prepend.get_untracked();
            let before_splice = pending.is_some_and(|page| {
                scroll_paging
                    .as_ref()
                    .and_then(|paging| paging.status.get_untracked())
                    .is_some_and(|status| status.cache_revision == page.fence.cache_revision)
            });
            let user_moved = paging::is_user_scroll_move(
                prev_geometry,
                geometry,
                old_offset.y.0,
                event.offset.y.0,
            ) && !auto_tail_landed
                && scroll_programmatic.get() == 0
                && (pending.is_none() || before_splice);
            if user_moved {
                // Invalidate an old top anchor for keyboard/scrollbar
                // navigation, even when the reader later returns to that offset.
                navigation.update(|generation| *generation = generation.wrapping_add(1));
            }
            if user_moved && paging::is_downward_reversal(old_offset.y.0, event.offset.y.0) {
                // Downward movement into positive content offset cancels an
                // automatic upward demand; negative rubber-band rebound does not.
                scroll_direction.set(scroll_direction.get().wrapping_add(1));
                scroll_burst.borrow_mut().reverse();
                scroll_downward_burst
                    .borrow_mut()
                    .observe(std::time::Instant::now());
            }
            // A top approach is demand. Layout, page arrival and background
            // revisions alone must not drain every page of a large session.
            let was_at_start = at_start.get_untracked();
            let now_at_start =
                event.offset.y.0 <= (event.size.height.0 * 0.75).max(space::LG * 4.0);
            at_start.set(now_at_start);
            if user_moved && was_at_start && !now_at_start {
                scroll_burst.borrow_mut().leave_edge();
            }
            if user_moved && event.offset.y.0 < old_offset.y.0 {
                scroll_downward_direction.set(scroll_downward_direction.get().wrapping_add(1));
                scroll_downward_burst.borrow_mut().reverse();
                scroll_burst.borrow_mut().observe(std::time::Instant::now());
            }
            if user_moved
                && let Some(paging) = &scroll_paging
                && paging::should_prefetch(
                    true,
                    old_offset.y.0,
                    event.offset.y.0,
                    event.size.height.0,
                    paging.has_earlier.get_untracked(),
                    paging.status.get_untracked().map(|status| status.load),
                )
            {
                prefetch(false);
            }
            let gap_index = scroll_paging
                .as_ref()
                .and_then(|paging| paging.gap_row.get_untracked())
                .and_then(|gap| {
                    rows.with_untracked(|rows| rows.iter().position(|row| row.id == gap))
                });
            let near_newer = paging::near_newer_edge(
                viewable.get_untracked(),
                gap_index,
                remaining,
                event.size.height.0,
            );
            let was_near_newer = at_newer_edge.get_untracked();
            at_newer_edge.set(near_newer);
            if user_moved && was_near_newer && !near_newer {
                scroll_downward_burst.borrow_mut().leave_edge();
            }
            if user_moved
                && !follow.get_untracked()
                && let Some(paging) = &scroll_paging
                && paging::should_prefetch_newer(
                    true,
                    old_offset.y.0,
                    event.offset.y.0,
                    near_newer,
                    paging.has_newer.get_untracked(),
                    paging.status.get_untracked().map(|status| status.load),
                )
            {
                prefetch_newer();
            }
            if scroll_programmatic.get() == 0 {
                // Actual geometry, updated on size-only events too: a fold or a
                // new row can push the tail away without any scroll offset move.
                at_latest.set(remaining <= space::XS);
            }
            if disclosure_scroll_hold.get_untracked() != 0 {
                if user_moved {
                    disclosure_scroll_hold.set(0);
                } else if remaining > space::XS && follow.get_untracked() {
                    set_follow(intents, scroll_source.clone(), false);
                    if let Some(navigation) = &scroll_navigation {
                        (navigation.send)(Navigation::Follow(false));
                    }
                }
            } else if !same_geometry
                && remaining > space::XS
                && follow.get_untracked()
                && !user_moved
                && prepend.get_untracked().is_none()
                && scroll_programmatic.get() == 0
            {
                // Keep follow intent across non-disclosure content growth and viewport resizes.
                scroll_auto_tail.set(true);
                list_ref.scroll_to_end(false);
            }
            if old_offset != event.offset {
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
    .on_viewable_items_change(move |event: &nsh_core::element::ViewableItems| {
        viewable.set(event.viewable);
        if let Some(paging) = &viewable_paging {
            let gap_index = paging.gap_row.get_untracked().and_then(|gap| {
                rows.with_untracked(|rows| rows.iter().position(|row| row.id == gap))
            });
            if let Some(geometry) = last_geometry.get_untracked() {
                let remaining = geometry.content.height.0
                    - geometry.viewport.height.0
                    - last_offset.get_untracked().y.0;
                let near_newer = paging::near_newer_edge(
                    event.viewable,
                    gap_index,
                    remaining,
                    geometry.viewport.height.0,
                );
                let was_near_newer = at_newer_edge.get_untracked();
                at_newer_edge.set(near_newer);
                if was_near_newer && !near_newer {
                    // Leave-edge re-arming is handled on scroll as well.
                }
            }
        }
        report_viewport();
    })
    .on_scroll_drag_start({
        let phase = scroll_phase.clone();
        move |_: &Point<Points>| phase.drag_start()
    })
    .on_scroll_drag_end({
        let phase = scroll_phase.clone();
        // AppKit may wait for OS momentum after the fingers lift; GPUI
        // starts its glide (or reports ScrollEnd) through NSH's shared core.
        move |_: &Point<Points>| phase.coasting.set(true)
    })
    .on_momentum_start({
        let phase = scroll_phase.clone();
        move |_: &Point<Points>| phase.coasting.set(true)
    })
    .on_momentum_end({
        let phase = scroll_phase.clone();
        move |_: &Point<Points>| {
            phase.interrupted();
            if !at_start.get_untracked() {
                momentum_end_burst.borrow_mut().leave_edge();
            }
            if !at_newer_edge.get_untracked() {
                momentum_end_downward_burst.borrow_mut().leave_edge();
            }
        }
    })
    .on_scroll_end({
        let phase = scroll_phase;
        move |_: &Point<Points>| {
            phase.interrupted();
            if !at_start.get_untracked() {
                scroll_end_burst.borrow_mut().leave_edge();
            }
            if !at_newer_edge.get_untracked() {
                scroll_end_downward_burst.borrow_mut().leave_edge();
            }
        }
    });
    let stream = if protocol_controls_scroll {
        stream
    } else {
        let stream = stream.follow_end(px(space::XS));
        if initial_following {
            stream.initial_scroll_at_end()
        } else {
            stream
        }
    };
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
    _restore_failure: Memo<Option<BookmarkFailure>>,
    copy: ViewCopy,
) -> impl IntoElement {
    let label = || MessageId::SessionJumpLatest;
    // The composer anchors this compact circular action on the shared reading
    // right edge; the transcript's final inset clears its floating hit region.
    nsh_base::button()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .style_when(
            move || reading.at_latest.get() || rows.get().is_empty(),
            |s| s.hidden(),
        )
        .w(px(dimension::COMPOSER_ACTION))
        .h(px(dimension::COMPOSER_ACTION))
        .rounded_full()
        .bg(style::color(ColorRole::Overlay))
        .border(px(dimension::BORDER))
        .border_color(style::color(ColorRole::Border))
        .text_color(style::color(ColorRole::Accent))
        .hover(|s| s.bg(style::color(ColorRole::Chrome)))
        .active(|s| s.bg(style::color(ColorRole::Raised)))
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
            style::icon("arrow-down")
                .w(px(dimension::COMPOSER_ACTION_ICON))
                .h(px(dimension::COMPOSER_ACTION_ICON))
                .text_color(style::color(ColorRole::Accent))
                .accessibility_elements_hidden(true),
        )
}
