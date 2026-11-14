//! Window workspace selection and reconnect admission.
use super::*;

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
                Ok(()) => {
                    let request = selection.request();
                    let selected = selection.selected().cloned();
                    self.workspace_selection.set(selection);
                    self.clear_leaf_selections();
                    // This is only the native projection of the admitted target.
                    // Drop the old binding facts; admission is not observation.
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
                Err(error) => self.model.update(|model| model.error = Some(error)),
            }
        }
    }
}
