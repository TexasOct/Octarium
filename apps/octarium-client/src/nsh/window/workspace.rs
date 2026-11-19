//! Window workspace selection and reconnect admission.
use octarium_api::ServiceId;

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::nsh) struct DockSelectionStamp {
    focus: u64,
    leaf: LeafId,
    selection: u64,
    session_surface: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct LayoutReady {
    pub(super) request: u64,
    pub(super) before: DockSelectionStamp,
    pub(super) after: DockSelectionStamp,
    pub(super) focus_pending: bool,
}

impl ViewState {
    /// App owns the selected workspace; the model supplies its current label.
    /// An admitted target can be shown while its observation is still opening.
    pub(crate) fn workspace(&self) -> Memo<Option<WorkspaceRow>> {
        let selection = self.workspace_selection;
        let model = self.model;
        computed(move || {
            let selected = selection.with(|selection| selection.selected().cloned());
            model.with(|model| {
                model
                    .workspaces
                    .iter()
                    .find(|row| selected.as_ref() == Some(&row.key))
                    .cloned()
            })
        })
    }
    pub(crate) fn reconnect(&self) {
        if self.navigation_blocked() {
            return;
        }
        if let Some(connection) = &self.connection {
            let mut selection = self.workspace_selection.get_untracked();
            match selection.reconnect(connection.as_ref()) {
                Ok(()) => {
                    let request = selection.request();
                    self.workspace_selection.set(selection);
                    // Navigation ends every leaf's wait without replaying requests.
                    self.clear_leaf_selections();
                    self.model.set(Model::connecting(request));
                }
                Err(error) => self.model.update(|model| model.error = Some(error)),
            }
        }
    }
    pub(super) fn clear_leaf_selections(&self) {
        self.cancel_file_preparation();
        for leaf in self.leaves.get_untracked() {
            leaf.selection_revision.update(|revision| *revision += 1);
            leaf.selected.set(None);
            leaf.session_surface.set(true);
            leaf.session_awaiting.set(None);
            leaf.agent_awaiting.set(None);
            leaf.agent_selection.set(agent::Selection::default());
        }
    }
    /// Ask for a project folder with the system panel and hand it to the
    /// worker, which validates and registers it with the daemon. Cancelling
    /// the panel does nothing. `title` and `button` are the panel's localized
    /// copy.
    pub(crate) fn add_project(&self, title: String, button: String) {
        if self.navigation_blocked() {
            return;
        }
        let Some(connection) = self.connection.clone() else {
            return;
        };
        let model = self.model;
        spawn(async move {
            let picked = nsh_core::element::pick_paths(
                nsh_core::file_dialog::OpenDialog::folders()
                    .title(title)
                    .button_label(button),
            )
            .await;
            let result = match picked {
                Ok(Some(paths)) => match paths.into_iter().next() {
                    Some(root) => connection.add_project(root),
                    None => Ok(()),
                },
                // Cancelled.
                Ok(None) => Ok(()),
                Err(error) => Err(format!("The folder panel failed: {error}")),
            };
            if let Err(error) = result {
                model.update(|model| model.error = Some(error));
            }
        });
    }
    /// Explicit navigation from the always-available Draft action.
    pub(crate) fn open_draft(&self) -> bool {
        if self.navigation_blocked() {
            return false;
        }
        self.page.set(Page::LocalDraft);
        true
    }

    pub(crate) fn select_workspace(&self, key: octarium_api::WorkspaceKey) {
        if self.navigation_blocked() {
            return;
        }
        if let Some(checkpoint) = self.layout_checkpoint.borrow().as_ref() {
            checkpoint();
        }
        if let Some(connection) = &self.connection {
            let mut selection = self.workspace_selection.get_untracked();
            match selection.select_workspace(connection.as_ref(), key) {
                Ok(()) => self.present_workspace_selection(selection),
                Err(error) => self.model.update(|model| model.error = Some(error)),
            }
        }
    }

    pub(in crate::nsh) fn open_provisioned_workspace(
        &self,
        key: octarium_api::WorkspaceKey,
        project: &octarium_domain::workspace::ProjectId,
        request: u64,
        service: &ServiceId,
    ) -> Option<u64> {
        if self.page.get_untracked() != Page::LocalDraft
            || self.navigation_blocked()
            || !self.model.with_untracked(|model| {
                model.matches_registry(request, service)
                    && model
                        .workspaces
                        .iter()
                        .any(|row| row.key == key && &row.project_id == project)
            })
        {
            return None;
        }
        if let Some(checkpoint) = self.layout_checkpoint.borrow().as_ref() {
            checkpoint();
        }
        let mut selection = self.workspace_selection.get_untracked();
        if selection.request() != request {
            return None;
        }
        let admitted = self
            .connection
            .as_ref()?
            .select_provisioned(key.clone(), request, service.clone(), project.clone())
            .ok()?;
        selection.record_admitted(admitted, key);
        self.present_workspace_selection(selection);
        Some(admitted)
    }

    fn present_workspace_selection(&self, selection: WorkspaceSelection) {
        let request = selection.request();
        let selected = selection.selected().cloned();
        self.workspace_selection.set(selection);
        self.page.set(Page::Workspace);
        self.clear_leaf_selections();
        // Drop the old binding facts. Admission is not observation.
        self.model.update(|model| {
            model.request = request;
            model.selected = selected;
            model.service = None;
            model.registry_request = None;
            model.sessions.clear();
            model.error = None;
            model.status = Status::OpeningWorkspace;
        });
    }

    pub(in crate::nsh) fn active_selection_revision(&self) -> DockSelectionStamp {
        let owner = self.active();
        DockSelectionStamp {
            focus: self.topology.with_untracked(|tree| tree.focus_revision()),
            leaf: owner.leaf_id(),
            selection: owner.selection_revision.get_untracked(),
            session_surface: owner.session_surface.get_untracked(),
        }
    }

    /// Wait for topology restoration before selecting content. Only the exact
    /// restore transition may change the captured dock selection.
    pub(in crate::nsh) fn provisioned_dock_ready(
        &self,
        request: u64,
        captured: DockSelectionStamp,
    ) -> Option<bool> {
        let current = self.active_selection_revision();
        if self.layout_checkpoint.borrow().is_none() {
            return Some(current == captured);
        }
        match self.layout_ready.get_untracked() {
            Some(ready) if ready.request == request => {
                if ready.before != captured || ready.after != current {
                    Some(false)
                } else {
                    (!ready.focus_pending).then_some(true)
                }
            }
            _ if current != captured => Some(false),
            _ => None,
        }
    }
}
