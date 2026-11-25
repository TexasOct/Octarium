//! Exact close captures, stages and settlement queue.
use octarium_api::{ServiceId, WorkspaceKey};
use octarium_ui_surface::dock::tiling::LeafId;

use super::policy::ClosePrompt;
use crate::nsh::window::pane::{
    item::PaneItem,
    placement::{Placements, ResourceIdentity, ResourcePlacementId},
};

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ClosePhase {
    Confirming,
    Pending,
    Failed(String),
    /// The mutation may have run. Keep custody and prohibit another close.
    Unknown(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CloseRequest {
    pub(crate) id: u64,
    pub(crate) capture: CloseCapture,
    pub(crate) phase: ClosePhase,
    pub(crate) prompt: ClosePrompt,
    // Explicit prompts stay visible while settling. Direct requests only
    // present actual decisions or exceptional outcomes.
    show_progress: bool,
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct CloseQueue {
    next: u64,
    pub(crate) unavailable: bool,
    pub(crate) requests: Vec<CloseRequest>,
}

impl CloseQueue {
    #[cfg(test)]
    pub(crate) fn request(&mut self, capture: CloseCapture, prompt: ClosePrompt) -> Option<u64> {
        self.enqueue(capture, prompt, true)
    }

    pub(crate) fn foreground(&self, file_decisions: &[u64]) -> Option<&CloseRequest> {
        self.requests.iter().rev().find(|request| {
            request.show_progress
                || matches!(
                    request.phase,
                    ClosePhase::Failed(_) | ClosePhase::Unknown(_)
                )
                || file_decisions.contains(&request.id)
        })
    }

    pub(crate) fn enqueue(
        &mut self,
        capture: CloseCapture,
        prompt: ClosePrompt,
        show_progress: bool,
    ) -> Option<u64> {
        // A pending original is never replaced or replayed by a new click,
        // even when the queue is at capacity.
        if self.requests.iter().any(|r| r.capture.leaf == capture.leaf) {
            return None;
        }
        let Some(id) = self.next.checked_add(1).filter(|_| self.requests.len() < 8) else {
            self.unavailable = true;
            return None;
        };
        self.next = id;
        self.requests.push(CloseRequest {
            id,
            capture,
            phase: ClosePhase::Confirming,
            prompt,
            show_progress,
        });
        Some(id)
    }

    pub(crate) fn cancel(&mut self, id: u64) {
        self.requests.retain(|r| {
            r.id != id || matches!(r.phase, ClosePhase::Pending | ClosePhase::Unknown(_))
        });
    }

    pub(crate) fn cancel_pending(&mut self, id: u64, capture: &CloseCapture) -> bool {
        let Some(index) = self
            .requests
            .iter()
            .position(|r| r.id == id && &r.capture == capture && r.phase == ClosePhase::Pending)
        else {
            return false;
        };
        self.requests.remove(index);
        true
    }

    /// Exactly-once admission. Backend owner retains this capture/receipt even
    /// when the user navigates to another workspace. No mutation replay here.
    pub(crate) fn confirm(&mut self, id: u64) -> Option<CloseCapture> {
        let request = self
            .requests
            .iter_mut()
            .find(|r| r.id == id && r.phase == ClosePhase::Confirming)?;
        request.phase = ClosePhase::Pending;
        Some(request.capture.clone())
    }

    pub(crate) fn invalidate(&mut self, id: u64) {
        if let Some(r) = self
            .requests
            .iter_mut()
            .find(|r| r.id == id && r.phase == ClosePhase::Confirming)
        {
            // Empty reason uses the typed, localized unavailable explanation.
            r.phase = ClosePhase::Failed(String::new());
        }
    }

    pub(crate) fn fail(
        &mut self,
        id: u64,
        capture: &CloseCapture,
        error: String,
        unknown: bool,
    ) -> bool {
        let Some(r) = self.requests.iter_mut().find(|r| {
            r.id == id
                && &r.capture == capture
                && matches!(r.phase, ClosePhase::Pending | ClosePhase::Unknown(_))
        }) else {
            return false;
        };
        r.phase = if unknown {
            ClosePhase::Unknown(error)
        } else {
            ClosePhase::Failed(error)
        };
        true
    }

    pub(crate) fn resolve(&mut self, id: u64, capture: &CloseCapture) -> bool {
        let Some(index) = self.requests.iter().position(|r| {
            r.id == id
                && &r.capture == capture
                && matches!(r.phase, ClosePhase::Pending | ClosePhase::Unknown(_))
        }) else {
            return false;
        };
        self.requests.remove(index);
        true
    }
}

#[cfg(test)]
mod tests;
