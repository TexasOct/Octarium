//! Window workspace selection and reconnect admission.
use octarium_api::{ServiceId, WorkspaceKey};
use octarium_domain::workspace::ProjectId;
use octarium_sync::PoisonExt;

#[derive(Clone)]
pub(super) enum Creation {
    Registering {
        request: u64,
        service: ServiceId,
        project: ProjectId,
        receipt: crate::runtime::CreateWorkspaceResult,
    },
    Opening {
        request: u64,
        key: WorkspaceKey,
        dock: DockSelectionStamp,
    },
}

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
    pub(crate) fn workspace_creation_blocked(&self) -> Memo<bool> {
        let state = self.clone();
        computed(move || {
            state.connection.is_none()
                || state.workspace_creation.get().is_some()
                || state.navigation_blocked()
                || state.model.with(|model| {
                    !model.connected
                        || model.registry_request != Some(model.request)
                        || model.registry_service.is_none()
                        || model.projects.is_empty()
                })
        })
    }

    /// The global entry uses the active workspace's project when available.
    pub(crate) fn create_workspace(&self, project: Option<ProjectId>) -> bool {
        if self.workspace_creation_blocked().get_untracked() {
            return false;
        }
        let Some(connection) = &self.connection else {
            return false;
        };
        let Some((request, service, project)) = self.model.with_untracked(|model| {
            let project = project
                .or_else(|| {
                    model
                        .workspaces
                        .iter()
                        .find(|row| Some(&row.key) == model.selected.as_ref())
                        .map(|row| row.project_id.clone())
                })
                .or_else(|| model.projects.first().map(|row| row.id.clone()))?;
            model.projects.iter().any(|row| row.id == project).then(|| {
                (
                    model.request,
                    model.registry_service.clone().unwrap(),
                    project,
                )
            })
        }) else {
            return false;
        };

        match connection.create_workspace(request, service.clone(), project.clone()) {
            Ok(receipt) => {
                self.workspace_creation.set(Some(Creation::Registering {
                    request,
                    service,
                    project,
                    receipt,
                }));
                true
            }
            Err(error) => {
                self.model.update(|model| model.error = Some(error));
                false
            }
        }
    }

    pub(super) fn poll_workspace_creation(&self) {
        match self.workspace_creation.get_untracked() {
            Some(Creation::Registering {
                request,
                service,
                project,
                receipt,
            }) => {
                if !self
                    .model
                    .with_untracked(|model| model.matches_registry(request, &service))
                {
                    // A newer workspace selection/reconnect wins. A registered row
                    // remains in the daemon even if we no longer open it here.
                    self.workspace_creation.set(None);
                    return;
                }
                let Some(result) = receipt.lock_or_recover().take() else {
                    return;
                };
                self.workspace_creation.set(None);
                let result = result.and_then(|key| {
                    if self.navigation_blocked() {
                        return Ok(());
                    }
                    let connection = self.connection.as_ref().ok_or("Connection unavailable")?;
                    if let Some(checkpoint) = self.layout_checkpoint.borrow().as_ref() {
                        checkpoint();
                    }
                    let mut selection = self.workspace_selection.get_untracked();
                    let request =
                        connection.select_provisioned(key.clone(), request, service, project)?;
                    selection.record_admitted(request, key.clone());
                    self.present_workspace_selection(selection);
                    self.workspace_creation.set(Some(Creation::Opening {
                        request,
                        key,
                        dock: self.active_selection_revision(),
                    }));
                    Ok(())
                });
                if let Err(error) = result {
                    self.model.update(|model| model.error = Some(error));
                }
            }
            Some(Creation::Opening { request, key, dock }) => {
                let (current, observing, opening) = self.model.with_untracked(|model| {
                    (
                        model.request == request && model.selected.as_ref() == Some(&key),
                        model.status == Status::Observing && model.service.is_some(),
                        model.status == Status::OpeningWorkspace,
                    )
                });
                if !current || (!opening && !observing) {
                    self.workspace_creation.set(None);
                } else if observing
                    && let Some(unchanged) = self.provisioned_dock_ready(request, dock)
                {
                    self.workspace_creation.set(None);
                    if unchanged && !self.navigation_blocked() {
                        self.create_session();
                    }
                }
            }
            None => {}
        }
    }

    /// Open the standalone draft for retained shell fixtures.
    #[cfg(test)]
    pub(crate) fn open_draft(
        &self,
        project: Option<(
            u64,
            octarium_api::ServiceId,
            octarium_domain::workspace::ProjectId,
        )>,
    ) -> bool {
        if self.navigation_blocked() {
            return false;
        }
        self.page.set(Page::LocalDraft);
        self.draft_project.set(project);
        true
    }

    pub(crate) fn checkpoint_archive_layout(&self, key: &octarium_api::WorkspaceKey) {
        if self.selected_workspace.get_untracked().as_ref() == Some(key)
            && let Some(checkpoint) = self.layout_checkpoint.borrow().as_ref()
        {
            checkpoint();
        }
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
        // Publish the target and clear outgoing selections together so pane
        // projections never recompute against a half-switched workspace.
        batch(|| {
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

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use nsh_core::element::reactive::Runtime;
    use octarium_api::{BackendId, WorkspaceKey};
    use octarium_domain::{SessionId, workspace::WorkspaceId};

    use super::*;
    use crate::nsh::window::pane::projection::{Pane, PaneItem};

    #[test]
    fn admitted_workspace_switch_publishes_only_target_pane_items() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let workspace = |name| WorkspaceKey {
            backend: BackendId::parse("pane-test").unwrap(),
            workspace: WorkspaceId::parse(name).unwrap(),
        };
        let (outgoing, incoming) = (workspace("outgoing"), workspace("incoming"));
        let session = SessionKey {
            workspace: outgoing.clone(),
            session: SessionId::new("outgoing-session"),
        };
        let seen = Rc::new(RefCell::new(Vec::new()));
        let (owner, state) = create_root(|| {
            let state = ViewState::fixture_unavailable().for_leaf(0);
            state.model.update(|model| model.selected = Some(outgoing));
            state.selected.set(Some(session.clone()));
            state.placements.update(|placements| {
                let target = placements
                    .destinations
                    .entry((incoming.clone(), LeafId(0)))
                    .or_default();
                target.items = vec![PaneItem::Terminal(7)];
            });
            let items = Pane::new(&state).items();
            let seen = Rc::clone(&seen);
            effect(move || seen.borrow_mut().push(items.get()));
            state
        });
        assert_eq!(*seen.borrow(), vec![vec![PaneItem::Session(session)]]);
        seen.borrow_mut().clear();

        let mut selection = state.workspace_selection.get_untracked();
        selection.record_admitted(7, incoming.clone());
        state.present_workspace_selection(selection);

        assert_eq!(*seen.borrow(), vec![vec![PaneItem::Terminal(7)]]);
        assert!(state.selected.get_untracked().is_none());
        state.model.with_untracked(|model| {
            assert_eq!(model.selected.as_ref(), Some(&incoming));
            assert_eq!(model.request, 7);
            assert_eq!(model.status, Status::OpeningWorkspace);
        });
        owner.dispose();
    }
}
