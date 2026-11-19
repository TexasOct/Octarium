//! History demand follows upward reading intent; its feedback never occupies a
//! message row or changes the list's measured prepend anchor.
use nsh_core::{element::timer, prelude::*};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, shape, space};

use super::HistoryPaging;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct EdgeAnchor {
    pub row: octarium_ui_message::rows::RowId,
    pub intra: f32,
    pub scroll_y: f32,
    pub revision: u64,
    /// JumpLatest epoch observed when the request was issued. A newer epoch,
    /// local or published, invalidates the anchor without relying on wheel
    /// generation counters.
    pub latest_revision: u64,
    /// Client-local JumpLatest epoch observed with `latest_revision`. The click
    /// is visible here before the paused follow command round-trips.
    pub local_jump_epoch: u64,
    /// Latest request that adopted this anchor. A restore from an older page
    /// must not clear an anchor that a newer in-flight request still needs.
    pub request: u64,
}

/// The row at the measured index must still be the row the reader held when
/// measurement began. An unrelated tail append or layout change keeps the
/// anchor valid; a replaced row at that index invalidates it.
pub(super) fn anchor_row_preserved<T: PartialEq>(
    measured: &[T],
    current: &[T],
    index: usize,
) -> bool {
    measured
        .get(index)
        .is_some_and(|row| current.get(index) == Some(row))
}

pub(super) fn loading(load: crate::HistoryLoad) -> bool {
    matches!(
        load,
        crate::HistoryLoad::LoadingTail | crate::HistoryLoad::LoadingOlder
    )
}

pub(super) fn can_request(
    has_earlier: bool,
    load: Option<crate::HistoryLoad>,
    explicit_retry: bool,
) -> bool {
    has_earlier
        && !load.is_some_and(|load| {
            loading(load) || (!explicit_retry && matches!(load, crate::HistoryLoad::Failed(_)))
        })
}

/// Wheel and offset callbacks can describe one gesture before the worker
/// publishes Loading. The same cache revision inside the window is that one
/// gesture, while a page that advances the revision is new progress and may
/// demand immediately. Explicit retry bypasses this check at the call site.
pub(super) fn within_cooldown(
    previous: Option<(std::time::Instant, u64)>,
    now: std::time::Instant,
    revision: u64,
) -> bool {
    previous.is_some_and(|(stamped_at, stamped_revision)| {
        stamped_revision == revision
            && now.duration_since(stamped_at) < std::time::Duration::from_millis(250)
    })
}

/// Frozen intent for one admitted history demand. Source, both history
/// revisions, the published and local JumpLatest epochs, the dispatch
/// generation and the cache revision fence every demand; a downward reading
/// reversal fences automatic demand while continued upward motion keeps the
/// same revision.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct DemandFence {
    pub jump_epoch: u64,
    pub local_jump_epoch: u64,
    pub request: u64,
    pub cache_revision: u64,
    /// Opening incarnation the status was published under. A reopen of the
    /// same cache makes an admitted demand stale even when its rows survive.
    pub reader_revision: Option<u64>,
    pub direction_revision: u64,
}

/// What one refused admission belongs to: this dispatch generation, cache
/// revision and both JumpLatest epochs. The retry surface is only current while
/// all of them still match, so a later page, connection or user jump dismisses
/// it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct FailureScope {
    pub request: u64,
    pub cache_revision: u64,
    pub reader_revision: Option<u64>,
    pub jump_epoch: u64,
    pub local_jump_epoch: u64,
}

/// A refused automatic demand stays refused for its scope: retrying it on every
/// wheel tick would just refill the mailbox. The reader's explicit retry is not
/// an automatic demand and always passes.
pub(super) fn locally_failed(
    stored: Option<FailureScope>,
    current: FailureScope,
    explicit_retry: bool,
) -> bool {
    !explicit_retry && stored == Some(current)
}

/// Exactly one admission retry is kept for a full mailbox: the wait is short
/// and the reader is at the edge, so one fresh resend is worth it. Every other
/// refusal, and a second full mailbox, is final for this demand.
pub(super) fn may_retry_admission(attempts: u32, code: octarium_api::ErrorCode) -> bool {
    attempts == 0 && code == octarium_api::ErrorCode::QueueFull
}

/// Whether a demand admitted before its measurement is still what the reader
/// wants. Source identity, both history revisions, both JumpLatest epochs and
/// the dispatch generation fence every demand. Paging eligibility and the
/// near-edge position are re-read because a page, failure or exhaustion may
/// have arrived meanwhile. Explicit retry bypasses only the directional, edge
/// and local failure checks, never the fences.
pub(super) fn demand_accepted(
    admitted: DemandFence,
    current: DemandFence,
    same_source: bool,
    explicit_retry: bool,
    at_start: bool,
    has_earlier: bool,
    load: Option<crate::HistoryLoad>,
) -> bool {
    same_source
        && admitted.jump_epoch == current.jump_epoch
        && admitted.local_jump_epoch == current.local_jump_epoch
        && admitted.request == current.request
        && admitted.cache_revision == current.cache_revision
        && admitted.reader_revision == current.reader_revision
        && can_request(has_earlier, load, explicit_retry)
        && (explicit_retry
            || (at_start && admitted.direction_revision == current.direction_revision))
}

/// A sample taken while the reader was still moving can name a row from the
/// old offset. Reaching the hard top is the one case without native splice
/// compensation, so allow one remeasurement there and no more.
pub(super) fn needs_remeasurement(before_y: f32, current_y: f32, remeasured: bool) -> bool {
    !remeasured && current_y <= 1.0 && (current_y - before_y).abs() > 1.0
}

/// One admitted demand per source may be measuring. Dropping the guard is the
/// only clear path, so a cancelled or failed attempt cannot keep the next
/// demand out.
pub(super) struct MeasurementGuard {
    measuring: std::rc::Rc<std::cell::Cell<bool>>,
}

impl MeasurementGuard {
    pub(super) fn acquire(measuring: std::rc::Rc<std::cell::Cell<bool>>) -> Option<Self> {
        if measuring.replace(true) {
            None
        } else {
            Some(Self { measuring })
        }
    }
}

impl Drop for MeasurementGuard {
    fn drop(&mut self) {
        self.measuring.set(false);
    }
}

/// Start before the reader reaches the hard edge, without treating size-only
/// callbacks (including a completed prepend) as another request.
pub(super) fn should_prefetch(
    stable_geometry: bool,
    previous_y: f32,
    y: f32,
    viewport_height: f32,
    has_earlier: bool,
    load: Option<crate::HistoryLoad>,
) -> bool {
    stable_geometry
        && y < previous_y
        && y <= (viewport_height * 0.75).max(space::LG * 4.0)
        && has_earlier
        && !load.is_some_and(|load| loading(load) || matches!(load, crate::HistoryLoad::Failed(_)))
}

pub(super) fn feedback(
    paging: Option<HistoryPaging>,
    local_failure: Memo<bool>,
    at_start: Signal<bool>,
    retry: std::rc::Rc<dyn Fn()>,
    copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let status = paging.as_ref().map(|paging| paging.status);
    let has_earlier = paging.as_ref().map(|paging| paging.has_earlier);
    let pending = computed(move || {
        at_start.get()
            && status
                .and_then(|status| status.get())
                .is_some_and(|status| loading(status.load))
    });
    // This overlay is a sibling of the scroll, not part of its extent. Fast
    // reads have no visual loading flash. Ending a request disposes its delay.
    view()
        .absolute()
        .pointer_events(PointerEvents::BoxNone)
        .top(px(space::SM))
        .left(px(0.0))
        .right(px(0.0))
        .flex_row()
        .justify_center()
        .child(when(
            move || pending.get(),
            move || {
                let visible = signal(false);
                spawn(async move {
                    timer(std::time::Duration::from_millis(300)).await;
                    visible.set(true);
                });
                when(
                    move || visible.get(),
                    move || {
                        view()
                            .p(px(space::SM))
                            .pointer_events(PointerEvents::None)
                            .rounded_full()
                            .bg(style::color(ColorRole::Raised))
                            .accessible(true)
                            .role(AccessibilityRole::Progressbar)
                            .label(move || {
                                copy.with(|i18n| {
                                    i18n.borrow_mut().tr(MessageId::SessionHistoryLoading, &[])
                                })
                            })
                            .child(
                                style::icon("loader-circle")
                                    .w(px(dimension::TOOL_ICON))
                                    .h(px(dimension::TOOL_ICON))
                                    .text_color(style::color(ColorRole::Muted))
                                    .style_when(|| !reduce_motion(), |s| s.animate_spin())
                                    .accessibility_elements_hidden(true),
                            )
                    },
                )
            },
        ))
        // Failure is actionable, but does not auto-retry on every wheel tick.
        // A refused admission never reaches the pager's load status, so the
        // local failure scope stands in for it without touching the lane.
        .child(when(
            move || {
                at_start.get()
                    && has_earlier.is_some_and(|has_earlier| has_earlier.get())
                    && !pending.get()
                    && (local_failure.get()
                        || status
                            .and_then(|status| status.get())
                            .is_some_and(|status| {
                                matches!(status.load, crate::HistoryLoad::Failed(_))
                            }))
            },
            move || {
                let retry = retry.clone();
                style::label_action("refresh-cw")
                    .bg(style::color(ColorRole::Raised))
                    .rounded(px(shape::CONTROL))
                    .on_press(move || retry())
                    .child(
                        text(move || {
                            copy.with(|i18n| {
                                let message = match status.and_then(|status| status.get()) {
                                    Some(status)
                                        if status.load
                                            == crate::HistoryLoad::Failed(
                                                octarium_api::ErrorCode::Backpressure,
                                            ) =>
                                    {
                                        MessageId::SessionHistoryWindowFull
                                    }
                                    Some(status) if status.stale => {
                                        MessageId::SessionHistoryResetRequired
                                    }
                                    _ => MessageId::SessionHistoryFailed,
                                };
                                i18n.borrow_mut().tr(message, &[])
                            })
                        })
                        .modern_secondary(),
                    )
            },
        ))
}

#[cfg(test)]
mod tests;
