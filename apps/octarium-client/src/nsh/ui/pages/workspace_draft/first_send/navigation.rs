//! One-shot presentation of a settled first prompt's destination.
use std::time::Instant;

use octarium_api::workspace::drafts::WorkspaceDraftAcceptance;

use super::*;
use crate::nsh::window::DockSelectionStamp;

#[derive(Clone)]
pub(super) struct Intent {
    pub scope: Scope,
    pub operation: WorkspaceProvisioningId,
    pub edit_revision: u64,
    pub overlay: Option<u64>,
    pub foreground: Option<u64>,
}

impl Intent {
    pub(super) fn destination(&self, report: &ProvisioningReport) -> Option<Destination> {
        let acceptance = report.acceptance.as_ref()?;
        if !matches!(report.outcome, Ok(WorkspaceExecutionOutcome::Accepted(_)))
            || report.operation != self.operation
            || acceptance.operation != self.operation
            || acceptance.destination.workspace.backend != self.scope.1.backend
        {
            return None;
        }
        Some(Destination {
            intent: self.clone(),
            acceptance: acceptance.clone(),
            project: report.project.clone(),
            phase: Phase::Registry,
            deadline: Instant::now() + Duration::from_secs(5),
        })
    }
}

pub(super) struct Destination {
    intent: Intent,
    acceptance: WorkspaceDraftAcceptance,
    project: ProjectId,
    phase: Phase,
    deadline: Instant,
}

enum Phase {
    Registry,
    Workspace {
        request: u64,
        selection: DockSelectionStamp,
    },
}

impl Destination {
    /// True when admission was attempted or the original intent ended.
    pub(super) fn poll(
        &mut self,
        state: &ViewState,
        save: SaveFeedback,
        occlusion: Option<Occlusion>,
    ) -> bool {
        if Instant::now() >= self.deadline
            || save.revision.get_untracked() != self.intent.edit_revision
            || state.navigation_blocked()
            || occlusion.is_some_and(Occlusion::blocked)
            || occlusion.and_then(Occlusion::acquisition) != self.intent.overlay
            || !state.tab_foreground.get_untracked()
            || self.intent.foreground != Some(state.tab_foreground_revision.get_untracked())
        {
            return true;
        }
        let page = state.page.get_untracked();
        let key = &self.acceptance.destination;
        let (original_request, service) = &self.intent.scope;
        match self.phase {
            Phase::Registry => {
                if page != Page::LocalDraft
                    || state.model.with_untracked(scope).as_ref() != Some(&self.intent.scope)
                {
                    return true;
                }
                if !state.model.with_untracked(|model| {
                    model
                        .workspaces
                        .iter()
                        .any(|row| row.key == key.workspace && row.project_id == self.project)
                }) {
                    return false;
                }
                let Some(request) = state.open_provisioned_workspace(
                    key.workspace.clone(),
                    &self.project,
                    *original_request,
                    service,
                ) else {
                    return true;
                };
                self.phase = Phase::Workspace {
                    request,
                    selection: state.active_selection_revision(),
                };
                self.deadline = Instant::now() + Duration::from_secs(5);
                false
            }
            Phase::Workspace { request, selection } => {
                if page != Page::Workspace {
                    return true;
                }
                let (opening, listed) = state.model.with_untracked(|model| {
                    if model.request != request || model.selected.as_ref() != Some(&key.workspace) {
                        return (false, false);
                    }
                    if matches!(
                        model.status,
                        crate::nsh::window::model::Status::OpeningWorkspace
                    ) {
                        return (true, false);
                    }
                    let listed = model.connected
                        && model.registry_service.as_ref() == Some(service)
                        && model.service.as_ref().is_some_and(|workspace| {
                            workspace.backend == key.workspace.backend
                                && workspace.epoch == self.acceptance.service_epoch
                        })
                        && model.sessions.iter().any(|row| {
                            row.key == *key
                                && row.incarnation == Some(self.acceptance.opening_incarnation)
                                && row.generation == Some(self.acceptance.generation)
                        });
                    (false, listed)
                });
                if opening {
                    return false;
                }
                if !listed {
                    return true;
                }
                match state.provisioned_dock_ready(request, selection) {
                    None => false,
                    Some(false) => true,
                    Some(true) => {
                        state.select_session(key.clone());
                        true
                    }
                }
            }
        }
    }
}
