//! Retained stream presentation state. Session commands and drafts stay with the host.
use super::{groups, information, presentation, scroller};
use crate::domain::ConversationPhase;
use crate::transcript_input::StoredRevision;
use gpui_kit::Entity;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

/// Pane measurements are shared with prepaint probes without re-entering the host.
/// A pane can resize while its window stays fixed; one follow-up refresh composes
/// the retained stream against its actual bounds.
#[derive(Default)]
#[non_exhaustive]
pub struct PaneGeometry {
    pub measured: Cell<Option<gpui_kit::Size<gpui_kit::Pixels>>>,
    pub composed: Cell<Option<gpui_kit::Size<gpui_kit::Pixels>>>,
    pub refresh_scheduled: Cell<bool>,
}

/// Receives each virtual display-row build, including repeated builds of the
/// same index. This observes layout work, not final pixel visibility. The panel
/// does not retain an event history; consumers choose how to collect events.
pub type RowRenderObserver = Rc<dyn Fn(usize)>;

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
    pub pane_geometry: Rc<PaneGeometry>,
    pub render_inputs_dirty: bool,
    pub synchronized_sources: Option<StoredRevision>,
    pub synchronized_stream: Option<StoredRevision>,
    pub synchronized_phase: Option<(ConversationPhase, bool, Option<std::time::Instant>)>,
    pub restore_request: Option<super::RestoreRequest>,
    pub verified_anchor: Option<(presentation::DisplayKey, gpui_kit::ListOffset)>,
    pub row_render_observer: Rc<RefCell<Option<RowRenderObserver>>>,
    #[cfg(any(test, feature = "test-support"))]
    pub layout_renders: Rc<Cell<usize>>,
    #[cfg(any(test, feature = "test-support"))]
    pub rendered_rows: Rc<RefCell<Vec<usize>>>,
}

impl TranscriptState {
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
            pane_geometry: Rc::default(),
            render_inputs_dirty: true,
            synchronized_sources: None,
            synchronized_stream: None,
            synchronized_phase: None,
            restore_request: None,
            verified_anchor: None,
            row_render_observer: Rc::default(),
            #[cfg(any(test, feature = "test-support"))]
            layout_renders: Rc::default(),
            #[cfg(any(test, feature = "test-support"))]
            rendered_rows: Rc::default(),
        }
    }
}
