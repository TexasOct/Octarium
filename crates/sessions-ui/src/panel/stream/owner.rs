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
pub(in crate::panel) struct PaneGeometry {
    pub(in crate::panel) measured: Cell<Option<gpui_kit::Size<gpui_kit::Pixels>>>,
    pub(in crate::panel) composed: Cell<Option<gpui_kit::Size<gpui_kit::Pixels>>>,
    pub(in crate::panel) refresh_scheduled: Cell<bool>,
}

/// Receives each virtual display-row build, including repeated builds of the
/// same index. This observes layout work, not final pixel visibility. The panel
/// does not retain an event history; consumers choose how to collect events.
pub type RowRenderObserver = Rc<dyn Fn(usize)>;

/// Retained widgets, projection, and viewport bookkeeping; never a session model.
pub(in crate::panel) struct TranscriptState {
    pub(in crate::panel) scroller: Entity<scroller::TranscriptScrollerState>,
    pub(in crate::panel) presentation: Rc<RefCell<presentation::Presentation>>,
    pub(in crate::panel) activity_groups: Rc<RefCell<groups::ActivityGroups>>,
    pub(in crate::panel) detail_scrolls:
        Rc<RefCell<HashMap<presentation::DisplayKey, gpui_kit::ScrollHandle>>>,
    pub(in crate::panel) geometry: information::Geometry,
    pub(in crate::panel) mount_revision: u64,
    pub(in crate::panel) tracked_disclosures: HashSet<String>,
    pub(in crate::panel) migrated_legacy: bool,
    pub(in crate::panel) navigation_source: Option<(presentation::SourceKey, u64)>,
    pub(in crate::panel) frame_pending: bool,
    pub(in crate::panel) pane_geometry: Rc<PaneGeometry>,
    pub(in crate::panel) render_inputs_dirty: bool,
    pub(in crate::panel) synchronized_sources: Option<StoredRevision>,
    pub(in crate::panel) synchronized_stream: Option<StoredRevision>,
    pub(in crate::panel) synchronized_phase:
        Option<(ConversationPhase, bool, Option<std::time::Instant>)>,
    pub(in crate::panel) restore_request: Option<super::RestoreRequest>,
    pub(in crate::panel) verified_anchor: Option<(presentation::DisplayKey, gpui_kit::ListOffset)>,
    pub(in crate::panel) row_render_observer: Rc<RefCell<Option<RowRenderObserver>>>,
    #[cfg(test)]
    pub(in crate::panel) layout_renders: Rc<Cell<usize>>,
    #[cfg(any(test, feature = "test-support"))]
    pub(in crate::panel) rendered_rows: Rc<RefCell<Vec<usize>>>,
}
