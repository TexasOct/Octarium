//! Exact close captures for this window and its custody queue.
//!
//! The queue itself is [`octarium_ui_surface::window::close`]: admission,
//! cancellation and settlement are window bookkeeping, not resource behavior.
use octarium_api::{ServiceId, WorkspaceKey};
use octarium_ui_surface::{dock::tiling::LeafId, window::close::CloseScope};

use crate::nsh::window::pane::{
    item::PaneItem,
    placement::{Placements, ResourceIdentity, ResourcePlacementId},
};

pub(crate) use octarium_ui_surface::window::close::ClosePhase;

pub(crate) type CloseQueue = octarium_ui_surface::window::close::CloseQueue<CloseCapture>;

impl Placements {
    /// Shared exact-leaf fence for fresh captures and later confirmation.
    pub(crate) fn owns_capture(&self, capture: &CloseCapture) -> bool {
        capture
            .background
            .iter()
            .all(|resource| self.resources.get(resource) == Some(&capture.leaf))
            && capture.resources.iter().all(|(_, identity)| {
                capture.workspace.as_ref().is_some_and(|workspace| {
                    self.resources.get(&ResourcePlacementId {
                        workspace: workspace.clone(),
                        identity: identity.clone(),
                    }) == Some(&capture.leaf)
                })
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CloseCapture {
    pub(crate) leaf: LeafId,
    pub(crate) workspace: Option<WorkspaceKey>,
    pub(crate) request: u64,
    pub(crate) service: Option<ServiceId>,
    pub(crate) resources: Vec<(PaneItem, ResourceIdentity)>,
    /// Whole-dock close also owns parked resources from other workspaces.
    /// Backend must independently prepare/revalidate these exact identities.
    pub(crate) background: Vec<ResourcePlacementId>,
    pub(crate) whole_leaf: bool,
}

impl CloseScope for CloseCapture {
    fn close_scope(&self) -> u64 {
        self.leaf.0 as u64
    }
}
