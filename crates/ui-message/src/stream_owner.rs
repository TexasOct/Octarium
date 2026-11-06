//! Retained stream presentation state. Session commands and drafts stay with the host.
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

use gpui_kit::Entity;

use super::{groups, information, presentation, scroller};
use crate::{domain::ConversationPhase, transcript_input::StoredRevision};

/// Pane measurements are shared with prepaint probes without re-entering the host.
/// A pane can resize while its window stays fixed; one follow-up refresh composes
/// the retained stream against its actual bounds.
#[derive(Default)]
#[non_exhaustive]
pub struct PaneGeometry {
    pub measured: Cell<Option<gpui_kit::Size<gpui_kit::Pixels>>>,
    pub composed: Cell<Option<gpui_kit::Size<gpui_kit::Pixels>>>,
    pub refresh_scheduled: Cell<bool>,
    pub(crate) reading_limits: Cell<Option<(gpui_kit::Pixels, gpui_kit::Pixels)>>,
}

/// Receives each virtual display-row build, including repeated builds of the
/// same index. This observes layout work, not final pixel visibility. The panel
/// does not retain an event history; consumers choose how to collect events.
pub type RowRenderObserver = Rc<dyn Fn(usize)>;

/// Inputs that can make deferred pairing safe without changing source data.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct PairingLayout {
    navigation: u64,
    viewport: gpui_kit::Bounds<gpui_kit::Pixels>,
    offset: (usize, gpui_kit::Pixels),
    following: bool,
    revision: u64,
    mount: u64,
    invalidation: u64,
}

/// Retained widgets, projection, and viewport bookkeeping; never a session model.
#[non_exhaustive]
pub struct TranscriptState {
    pub scroller: Entity<scroller::TranscriptScrollerState>,
    pub presentation: Rc<RefCell<presentation::Presentation>>,
    pub activity_groups: Rc<RefCell<groups::ActivityGroups>>,
    pub detail_scrolls: Rc<RefCell<HashMap<presentation::DisplayKey, gpui_kit::ScrollHandle>>>,
    pub geometry: information::Geometry,
    pub mount_revision: u64,
    pub tracked_disclosures: HashSet<String>,
    pub migrated_legacy: bool,
    pub navigation_source: Option<(presentation::SourceKey, u64)>,
    pub frame_pending: bool,
    pub(crate) pairing_layout_pending: bool,
    pub(crate) checked_pairing_layout: Option<PairingLayout>,
    pairing_invalidation: u64,
    layout_metrics: Option<(gpui_kit::Pixels, f32, gpui_kit::SharedString)>,
    #[cfg(any(test, feature = "test-support"))]
    pub scheduled_frames: usize,
    pub pane_geometry: Rc<PaneGeometry>,
    pub render_inputs_dirty: bool,
    pub synchronized_sources: Option<StoredRevision>,
    pub synchronized_stream: Option<StoredRevision>,
    pub synchronized_phase: Option<(ConversationPhase, bool, Option<std::time::Instant>)>,
    pub(crate) synchronized_timer_active: Option<bool>,
    pub restore_request: Option<super::RestoreRequest>,
    /// Reading position captured when rebuildable caches were discarded, applied
    /// once the projection has been rebuilt (`reclaim_derived`).
    cold_anchor: Option<(gpui_kit::ListOffset, bool)>,
    pub verified_anchor: Option<(presentation::DisplayKey, gpui_kit::ListOffset)>,
    pub row_render_observer: Rc<RefCell<Option<RowRenderObserver>>>,
    #[cfg(any(test, feature = "test-support"))]
    pub layout_renders: Rc<Cell<usize>>,
    #[cfg(any(test, feature = "test-support"))]
    pub rendered_rows: Rc<RefCell<Vec<usize>>>,
}

impl TranscriptState {
    /// Discard every presentation cache that can be rebuilt from the retained
    /// snapshot, keeping only the reading position for the next rebuild.
    ///
    /// Inactive panels use this so a long history stops holding projected rows,
    /// prepared payloads, reading documents and per-disclosure scroll handles.
    /// Disclosure state, drafts and the shared snapshot are untouched: expansion
    /// lives with the session resource and rows are recomputed deterministically
    /// from the same source revision.
    pub fn reclaim_derived(&mut self, cx: &mut gpui_kit::App) -> bool {
        let scroller = self.scroller.read(cx);
        let anchor = (scroller.logical_scroll_top(), scroller.is_following_tail());
        let released = !self.presentation.borrow().rows.is_empty()
            || !self.activity_groups.borrow().rows.is_empty();
        *self.presentation.borrow_mut() = presentation::Presentation::default();
        *self.activity_groups.borrow_mut() = groups::ActivityGroups::default();
        self.detail_scrolls.borrow_mut().clear();
        self.geometry.borrow_mut().clear();
        // The virtual list must forget rows with their projection, otherwise the
        // next splice would append a second copy of the same history.
        self.scroller.update(cx, |state, cx| {
            let count = state.item_count();
            if count > 0 {
                state.splice(0..count, 0, cx);
            }
        });
        self.synchronized_sources = None;
        self.synchronized_stream = None;
        self.synchronized_phase = None;
        self.synchronized_timer_active = None;
        self.checked_pairing_layout = None;
        self.pairing_layout_pending = false;
        self.restore_request = None;
        self.verified_anchor = None;
        if released {
            self.cold_anchor = Some(anchor);
        }
        released
    }

    /// True while a reclaimed panel is waiting to rebuild on reactivation.
    /// Hosts skip projection work for such a panel instead of immediately
    /// rebuilding the caches the reclaim just released.
    pub fn is_cold_reclaimed(&self) -> bool {
        self.cold_anchor.is_some()
    }

    /// Re-apply the position captured by `reclaim_derived`, once rows exist.
    /// Returns whether a stored position was consumed.
    pub fn restore_cold_anchor(&mut self, cx: &mut gpui_kit::App) -> bool {
        if self.activity_groups.borrow().rows.is_empty() {
            return false;
        }
        let Some((offset, following)) = self.cold_anchor.take() else {
            return false;
        };
        self.scroller.update(cx, |state, cx| {
            if following {
                state.scroll_to_end(cx);
            } else {
                let mut offset = offset;
                offset.item_ix = offset.item_ix.min(state.item_count().saturating_sub(1));
                state.scroll_to(offset, cx);
            }
        });
        true
    }

    /// Invalidate only layout-dependent pairing eligibility, never the candidates.
    pub fn invalidate_pairing_layout(&mut self) {
        self.pairing_invalidation = self.pairing_invalidation.wrapping_add(1);
        self.pairing_layout_pending = true;
    }

    /// Typography/display scaling may change while the pane width stays fixed.
    pub fn note_layout_metrics(&mut self, window: &gpui_kit::Window, cx: &gpui_kit::App) {
        let metrics = (
            window.rem_size(),
            window.scale_factor(),
            octarium_ui_theme::fonts::reading_family(cx),
        );
        if self.layout_metrics.as_ref() != Some(&metrics) {
            if self.layout_metrics.is_some() {
                // Same-width typography changes must not union fresh section
                // bounds with probes from the previous font/scale.
                self.mount_revision = self.mount_revision.wrapping_add(1);
                self.geometry.borrow_mut().clear();
            }
            self.layout_metrics = Some(metrics);
            self.invalidate_pairing_layout();
        }
    }

    pub(crate) fn pairing_layout(&self, cx: &gpui_kit::App) -> PairingLayout {
        let scroller = self.scroller.read(cx);
        let offset = scroller.logical_scroll_top();
        PairingLayout {
            navigation: scroller.navigation(),
            viewport: scroller.viewport_bounds(),
            offset: (offset.item_ix, offset.offset_in_item),
            following: scroller.is_following_tail(),
            revision: self.activity_groups.borrow().revision,
            mount: self.mount_revision,
            invalidation: self.pairing_invalidation,
        }
    }

    /// Pending is intent; only new inputs or an unconsumed layout pass need work.
    pub fn pairing_needs_sync(&self, cx: &gpui_kit::App) -> bool {
        self.presentation.borrow().pending
            && (self.pairing_layout_pending
                || self.checked_pairing_layout != Some(self.pairing_layout(cx)))
    }

    /// Reserves the host's next-frame callback once and returns its validity key.
    pub fn begin_frame(&mut self, active: bool, cx: &gpui_kit::App) -> Option<(u64, u64)> {
        let restore_ready = self.restore_request.as_ref().is_some_and(|request| {
            let scroller = self.scroller.read(cx);
            let revision = self.activity_groups.borrow().revision;
            let navigation = scroller.navigation();
            request.geometry_retries > 0
                || request.revision != revision
                || request.navigation != navigation
                || self
                    .geometry
                    .borrow()
                    .get(&request.key)
                    .is_some_and(|geometry| {
                        geometry.stamp
                            == (information::FrameStamp {
                                revision,
                                navigation,
                                mount: self.mount_revision,
                            })
                            && geometry.expanded == request.expanded
                            && geometry.bounds.size.height > gpui_kit::px(0.)
                            && (geometry.bounds.size.width - scroller.reading_column().width())
                                .abs()
                                < gpui_kit::px(1.)
                    })
        });
        if !active || self.frame_pending || (!self.pairing_needs_sync(cx) && !restore_ready) {
            return None;
        }
        self.frame_pending = true;
        #[cfg(any(test, feature = "test-support"))]
        {
            self.scheduled_frames += 1;
        }
        Some((
            self.activity_groups.borrow().revision,
            self.scroller.read(cx).navigation(),
        ))
    }

    pub fn new(
        scroller: Entity<scroller::TranscriptScrollerState>,
        presentation: Rc<RefCell<presentation::Presentation>>,
        activity_groups: Rc<RefCell<groups::ActivityGroups>>,
    ) -> Self {
        Self {
            scroller,
            presentation,
            activity_groups,
            detail_scrolls: Rc::default(),
            geometry: Rc::default(),
            mount_revision: 0,
            tracked_disclosures: HashSet::new(),
            migrated_legacy: false,
            navigation_source: None,
            frame_pending: false,
            pairing_layout_pending: false,
            checked_pairing_layout: None,
            pairing_invalidation: 0,
            layout_metrics: None,
            #[cfg(any(test, feature = "test-support"))]
            scheduled_frames: 0,
            pane_geometry: Rc::default(),
            render_inputs_dirty: true,
            synchronized_sources: None,
            synchronized_stream: None,
            synchronized_phase: None,
            synchronized_timer_active: None,
            restore_request: None,
            cold_anchor: None,
            verified_anchor: None,
            row_render_observer: Rc::default(),
            #[cfg(any(test, feature = "test-support"))]
            layout_renders: Rc::default(),
            #[cfg(any(test, feature = "test-support"))]
            rendered_rows: Rc::default(),
        }
    }
}
