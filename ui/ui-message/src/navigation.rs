//! Presentation-only viewport navigation state shared by the message owner and
//! the NSH reading surface. Row identities are namespaced projections, never
//! execution or history authority.

use crate::rows::RowId;

/// A scroll anchor inside one projected row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportAnchor {
    pub row: RowId,
    pub intra: f32,
}

/// One logical navigation request.
#[derive(Clone, Debug)]
pub enum Navigation {
    Viewport {
        anchor: ViewportAnchor,
        visible: Vec<RowId>,
    },
    Follow(bool),
    JumpLatest,
}

/// A navigation request fenced by its reading namespace and a monotonic
/// per-owner sequence.
#[derive(Clone, Debug)]
pub struct NavigationIntent {
    pub namespace: u64,
    /// Stale asynchronous measurements cannot win.
    pub sequence: u64,
    pub action: Navigation,
}

/// Published navigation state for one reading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavigationView {
    pub anchor: Option<ViewportAnchor>,
    pub following: bool,
    pub latest_revision: u64,
}

impl Default for NavigationView {
    fn default() -> Self {
        Self {
            anchor: None,
            following: true,
            latest_revision: 0,
        }
    }
}
