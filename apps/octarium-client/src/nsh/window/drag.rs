//! A drag moves placements, never native hosts or backend resources.
mod gesture;
pub(crate) use gesture::{Coordinator, overlay, tab};
use nsh_core::prelude::*;
use octarium_api::{ServiceId, WorkspaceKey};
use octarium_ui_files::editor::{ActivationTicket, Editor, EditorAction, EditorIntent};
use octarium_ui_surface::dock::tiling::{Edge, LeafId, Tiling};

use super::{
    ViewState,
    closing::queue::CloseQueue,
    pane::{
        item::PaneItem,
        placement::{CanonicalHost, Placements, ResourceIdentity, ResourcePlacementId},
        projection::Pane,
    },
};

#[derive(Clone, PartialEq)]
pub(crate) struct Capture {
    pub(crate) source: LeafId,
    pub(crate) item: Option<PaneItem>,
    resource: Option<ResourcePlacementId>,
    workspace: WorkspaceKey,
    request: u64,
    service: Option<ServiceId>,
    topology: Tiling,
    placements: Placements,
    closes: CloseQueue,
    selections: Vec<(Option<octarium_api::SessionKey>, bool, u64)>,
    observed: Vec<(PaneItem, ResourcePlacementId)>,
    file_authority: Option<(Editor, octarium_ui_files::browser::FilesScope)>,
    geometry: Option<gesture::Geometry>,
}

impl Capture {
    /// The preview and commit use the same off-side topology proposal.
    fn proposal(&self, target: LeafId, edge: Edge) -> Option<(Tiling, LeafId)> {
        let mut topology = self.topology.clone();
        let source_tabs = self
            .placements
            .destinations
            .get(&(self.workspace.clone(), self.source))?;
        let leaf = if self.item.is_some() && source_tabs.items.len() == 1 {
            // A singleton pane moves intact; it must not leave an empty source.
            if !topology.relocate(self.source, target, edge) {
                return None;
            }
            self.source
        } else if self.item.is_some() {
            topology.split_at(target, edge, octarium_domain::workspace::MAX_LAYOUT_NODES)?
        } else {
            if !topology.relocate(self.source, target, edge) {
                return None;
            }
            self.source
        };
        if let Some(geometry) = &self.geometry
            && !geometry.admits(&self.topology, &topology)
        {
            return None;
        }
        Some((topology, leaf))
    }

    pub(crate) fn can_drop(&self, target: LeafId, edge: Edge) -> bool {
        self.geometry.is_some() && self.proposal(target, edge).is_some()
    }
}

pub(super) struct Activation {
    capture: Capture,
    target: LeafId,
    edge: Option<Edge>,
    index: Option<usize>,
    editor: Editor,
    ticket: ActivationTicket,
}

impl ViewState {
    pub(crate) fn capture_tab_drag(&self, item: PaneItem) -> Option<Capture> {
        let resource = self.observed_drag_resource(&item)?;
        self.capture_drag(Some(item), Some(resource))
    }

    pub(crate) fn capture_pane_drag(&self) -> Option<Capture> {
        self.capture_drag(None, None)
    }

    fn capture_drag(
        &self,
        item: Option<PaneItem>,
        resource: Option<ResourcePlacementId>,
    ) -> Option<Capture> {
        if self.navigation_blocked() || !self.closes.with_untracked(|q| q.requests.is_empty()) {
            return None;
        }
        let topology = self.topology.get_untracked();
        if !topology.contains(self.leaf_id()) {
            return None;
        }
        let (workspace, request, service) = self
            .model
            .with_untracked(|m| Some((m.selected.clone()?, m.request, m.service.clone())))?;
        let placements = self.placements.get_untracked();
        if !placements
            .destinations
            .get(&(workspace.clone(), self.leaf_id()))
            .is_some_and(|tabs| !tabs.items.is_empty())
        {
            return None;
        }
        if let Some(item) = &item
            && (!Pane::new(self).items().get_untracked().contains(item)
                || placements.resources.get(resource.as_ref()?) != Some(&self.leaf_id()))
        {
            return None;
        }
        let observed = Pane::new(self)
            .items()
            .get_untracked()
            .into_iter()
            .filter_map(|item| {
                // Background restored tabs are logical only. Their order is
                // already fenced by the complete placements snapshot; they do
                // not need a native receipt to move an observed sibling.
                let resource = self.observed_drag_resource(&item)?;
                (placements.resources.get(&resource) == Some(&self.leaf_id()))
                    .then_some((item, resource))
            })
            .collect::<Vec<_>>();
        let file_authority = if observed
            .iter()
            .any(|(item, _)| matches!(item, PaneItem::File(_)))
        {
            let editor = self.file_editor(&workspace)?;
            let scope = editor.view().scope?;
            Some((editor, scope))
        } else {
            None
        };
        Some(Capture {
            source: self.leaf_id(),
            item,
            resource,
            workspace,
            request,
            service,
            topology,
            placements,
            closes: self.closes.get_untracked(),
            selections: self.drag_selections(),
            observed,
            file_authority,
            geometry: self.dock_drag.geometry(),
        })
    }

    fn drag_selections(&self) -> Vec<(Option<octarium_api::SessionKey>, bool, u64)> {
        self.leaves.with(|leaves| {
            leaves
                .iter()
                .map(|leaf| {
                    (
                        leaf.selected.get(),
                        leaf.session_surface.get(),
                        leaf.selection_revision.get(),
                    )
                })
                .collect()
        })
    }

    /// Also reactive: menu availability must reflect this same captured
    /// transaction, never silently recapture after a selection or layout change.
    pub(crate) fn drag_fresh(&self, capture: &Capture) -> bool {
        !self.navigation_blocked()
            && self.model.with(|m| {
                m.selected.as_ref() == Some(&capture.workspace)
                    && m.request == capture.request
                    && m.service == capture.service
            })
            && capture
                .file_authority
                .as_ref()
                .is_none_or(|(editor, scope)| {
                    self.file_editor(&capture.workspace).as_ref() == Some(editor)
                        && editor.view().scope.as_ref() == Some(scope)
                        && self
                            .model
                            .with(|model| model.files.scope.as_ref() == Some(scope))
                })
            && self.topology.get() == capture.topology
            && self.placements.get() == capture.placements
            && self.closes.get() == capture.closes
            && self.drag_selections() == capture.selections
            && capture
                .geometry
                .as_ref()
                .is_none_or(|geometry| self.dock_drag.geometry().as_ref() == Some(geometry))
            && capture.observed.iter().all(|(item, resource)| {
                self.for_leaf(capture.source.0)
                    .observed_drag_resource(item)
                    .as_ref()
                    == Some(resource)
            })
            && capture.item.as_ref().is_none_or(|item| {
                self.for_leaf(capture.source.0)
                    .observed_drag_resource(item)
                    .as_ref()
                    == capture.resource.as_ref()
            })
    }

    pub(crate) fn observed_drag_resource(&self, item: &PaneItem) -> Option<ResourcePlacementId> {
        self.model.with(|m| {
            let workspace = m.selected.clone()?;
            let identity = match item {
                PaneItem::Session(key) => {
                    if key.workspace != workspace {
                        return None;
                    }
                    let row = m.sessions.iter().find(|row| &row.key == key)?;
                    ResourceIdentity::Session {
                        authority_request: m.request,
                        key: key.clone(),
                        service: m.service.clone(),
                        incarnation: row.incarnation,
                        generation: row.generation,
                        revision: row.revision,
                    }
                }
                PaneItem::File(file) => {
                    let view = self.file_editor(&workspace)?.view();
                    let scope = view.scope.as_ref()?;
                    if scope.workspace != workspace
                        || scope.request != m.request
                        || m.files.scope.as_ref() != Some(scope)
                    {
                        return None;
                    }
                    let document = view.documents.iter().find(|d| &d.file == file)?;
                    ResourceIdentity::File {
                        file: file.clone(),
                        incarnation: document.incarnation,
                    }
                }
                PaneItem::Terminal(request) => ResourceIdentity::Terminal {
                    binding_request: *request,
                },
            };
            Some(ResourcePlacementId {
                workspace,
                identity,
            })
        })
    }

    /// Called by pointer and keyboard paths. No split is published before all
    /// fallible admission (including actor activation) has completed.
    pub(crate) fn drop_tab_at(
        &self,
        capture: &Capture,
        target: LeafId,
        edge: Edge,
    ) -> Option<LeafId> {
        self.drop_tab_to(capture, target, Some(edge), None)
    }

    pub(crate) fn drop_tab_to(
        &self,
        capture: &Capture,
        target: LeafId,
        edge: Option<Edge>,
        index: Option<usize>,
    ) -> Option<LeafId> {
        if !self.drag_fresh(capture)
            || !capture.topology.contains(target)
            || self.is_git_leaf(target)
        {
            return None;
        }
        if let Some(edge) = edge {
            capture.proposal(target, edge)?;
        } else if capture.item.is_none() {
            return None;
        }

        if let Some(PaneItem::File(file)) = &capture.item {
            let editor = self.file_editor(&capture.workspace)?;
            let view = editor.view();
            if view.active.as_ref() != Some(file) {
                let ResourceIdentity::File { incarnation, .. } =
                    &capture.resource.as_ref()?.identity
                else {
                    return None;
                };
                let ticket = editor
                    .activate_observed(EditorIntent {
                        scope: capture.file_authority.as_ref()?.1.clone(),
                        file: file.clone(),
                        incarnation: *incarnation,
                        action: EditorAction::Activate,
                    })
                    .ok()?;
                self.file_activating.set(true);
                *self.drag_activation.borrow_mut() = Some(Activation {
                    capture: capture.clone(),
                    target,
                    edge,
                    index,
                    editor,
                    ticket,
                });
                return None;
            }
        }
        self.commit_drag(capture, target, edge, index)
    }

    pub(super) fn poll_drag_activation(&self) {
        let Some(activation) = self.drag_activation.borrow_mut().take() else {
            return;
        };
        let Some(result) = activation.ticket.result() else {
            *self.drag_activation.borrow_mut() = Some(activation);
            return;
        };
        self.file_activating.set(false);
        match result {
            Ok(()) => {
                if let Some(PaneItem::File(file)) = &activation.capture.item
                    && activation.editor.view().active.as_ref() == Some(file)
                {
                    self.commit_drag(
                        &activation.capture,
                        activation.target,
                        activation.edge,
                        activation.index,
                    );
                }
            }
            Err(error) => self.model.update(|m| m.error = Some(error)),
        }
    }

    fn commit_drag(
        &self,
        capture: &Capture,
        target: LeafId,
        edge: Option<Edge>,
        index: Option<usize>,
    ) -> Option<LeafId> {
        if !self.drag_fresh(capture) {
            return None;
        }
        let (mut topology, next) = if let Some(edge) = edge {
            capture.proposal(target, edge)?
        } else {
            (capture.topology.clone(), target)
        };
        let Some(item) = capture.item.as_ref() else {
            self.cancel_file_preparation();
            self.topology.set(topology);
            return Some(capture.source);
        };
        // Allocation must agree with the permanently retained, monotonic registry.
        let allocated = !capture.topology.contains(next);
        if allocated && next.0 != self.leaves.with_untracked(Vec::len) {
            return None;
        }
        if edge.is_some() && next == capture.source {
            self.cancel_file_preparation();
            self.topology.set(topology);
            return Some(next);
        }
        let mut placements = capture.placements.clone();
        let source_selected = Pane::new(&self.for_leaf(capture.source.0))
            .selected()
            .get_untracked();
        let source = placements
            .destinations
            .get_mut(&(capture.workspace.clone(), capture.source))?;
        if !source.items.contains(item) {
            return None;
        }
        source.items.retain(|known| known != item);
        let moved_selection = source_selected.as_ref() == Some(item);
        if moved_selection {
            source.selected = source.items.last().cloned();
        } else if source.selected.as_ref() == Some(item) {
            source.selected = None;
        }
        let source_items = source.items.clone();
        let source_fallback = source.selected.clone();
        let destination = placements
            .destinations
            .entry((capture.workspace.clone(), next))
            .or_default();
        let mut insertion = index.unwrap_or(destination.items.len());
        if next == capture.source && index.is_some() {
            let old_index = capture
                .placements
                .destinations
                .get(&(capture.workspace.clone(), capture.source))?
                .items
                .iter()
                .position(|i| i == item)?;
            if old_index < insertion {
                insertion = insertion.saturating_sub(1);
            }
        }
        destination
            .items
            .insert(insertion.min(destination.items.len()), item.clone());
        destination.selected = Some(item.clone());
        let resource = capture.resource.clone()?;
        placements.resources.insert(resource.clone(), next);
        match item {
            PaneItem::File(_) => {
                placements.editor = Some(next);
                placements.canonical.insert(CanonicalHost::Editor, resource);
            }
            PaneItem::Terminal(_) => {
                placements.terminal = Some(next);
                placements
                    .canonical
                    .insert(CanonicalHost::Terminal, resource);
            }
            PaneItem::Session(_) => (),
        }
        if next != capture.source && source_items.is_empty() {
            topology.retire(capture.source)?;
            placements
                .destinations
                .remove(&(capture.workspace.clone(), capture.source));
        }
        topology.focus(next);
        self.cancel_file_preparation();
        if allocated {
            self.append_leaf(next);
        }
        let origin = self.for_leaf(capture.source.0);
        let destination = self.for_leaf(next.0);
        batch(|| {
            let removed_session = origin
                .selected
                .get_untracked()
                .as_ref()
                .is_some_and(|key| item == &PaneItem::Session(key.clone()));
            if moved_selection {
                if let Some(PaneItem::Session(key)) = &source_fallback {
                    origin.selected.set(Some(key.clone()));
                } else if removed_session {
                    origin
                        .selected
                        .set(source_items.iter().rev().find_map(|item| match item {
                            PaneItem::Session(key) => Some(key.clone()),
                            _ => None,
                        }));
                }
                origin
                    .session_surface
                    .set(matches!(source_fallback, Some(PaneItem::Session(_))));
            } else if removed_session {
                origin
                    .selected
                    .set(source_items.iter().rev().find_map(|item| match item {
                        PaneItem::Session(key) => Some(key.clone()),
                        _ => None,
                    }));
            }
            origin.selection_revision.update(|revision| *revision += 1);
            if let PaneItem::Session(key) = item {
                destination.selected.set(Some(key.clone()));
                destination.session_surface.set(true);
            } else {
                destination.session_surface.set(false);
            }
            destination
                .selection_revision
                .update(|revision| *revision += 1);
            self.placements.set(placements);
            self.topology.set(topology);
            if matches!(item, PaneItem::Terminal(_)) {
                // An explicit move/split activates the terminal. Finish before
                // this batch flushes: removing the source tab can dispose the
                // running drag listener's owner, invalidating new Pane memos.
                Pane::new(&destination).select(item.clone());
            }
        });
        // A settled placement can be checkpointed now; previews and refused editor moves never
        // reach here.
        if let Some(checkpoint) = self.layout_checkpoint.borrow().as_ref() {
            checkpoint();
        }
        Some(next)
    }
}

#[cfg(test)]
pub(in crate::nsh) mod tests;
