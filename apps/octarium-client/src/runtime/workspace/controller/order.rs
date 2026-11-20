//! Project-local order reduction. This has no daemon mutation effect.

use octarium_api::{BackendId, WorkspaceKey, snapshots::RegistryVersion};
use octarium_domain::workspace::WorkspaceDefinition;

use super::{ProjectScope, Refusal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grouping {
    ByProject,
    ByStatus,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MoveWithinProject {
    pub project: ProjectScope,
    pub moved: WorkspaceKey,
    pub before: Option<WorkspaceKey>,
    pub expected_order_revision: u64,
}

/// Borrowed Store/registry inputs, scoped to the backend and target project.
/// `visible` is the currently visible and active registry projection, already
/// in stable append order. `ordered` can still contain invisible members.
pub(crate) struct OrderView<'a> {
    pub grouping: Grouping,
    pub project: &'a ProjectScope,
    pub registry_backend: &'a BackendId,
    pub registry_version: &'a RegistryVersion,
    pub visible: &'a [WorkspaceDefinition],
    pub revision: u64,
    pub ordered: &'a [WorkspaceKey],
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ApplyOrder {
    pub intent: MoveWithinProject,
    pub registry_version: RegistryVersion,
    pub ordered: Vec<WorkspaceKey>,
}

impl MoveWithinProject {
    pub(crate) fn plan(self, view: &OrderView<'_>) -> Result<ApplyOrder, Refusal> {
        let ordered = self.reduce(view)?;
        Ok(ApplyOrder {
            intent: self,
            registry_version: view.registry_version.clone(),
            ordered,
        })
    }

    fn reduce(&self, view: &OrderView<'_>) -> Result<Vec<WorkspaceKey>, Refusal> {
        if view.project != &self.project || view.registry_backend != &self.project.backend {
            return Err(Refusal::WrongScope);
        }
        if view.grouping != Grouping::ByProject || self.expected_order_revision != view.revision {
            return Err(Refusal::Stale);
        }
        for key in std::iter::once(&self.moved).chain(self.before.as_ref()) {
            if key.backend != self.project.backend {
                return Err(Refusal::WrongScope);
            }
            match view.visible.iter().find(|row| row.id == key.workspace) {
                Some(row) if row.project_id == self.project.project => (),
                Some(_) => return Err(Refusal::WrongScope),
                None => return Err(Refusal::Stale),
            }
        }
        let mut ordered = view.ordered.to_vec();
        for row in view
            .visible
            .iter()
            .filter(|row| row.project_id == self.project.project)
        {
            let key = WorkspaceKey {
                backend: self.project.backend.clone(),
                workspace: row.id.clone(),
            };
            if !ordered.contains(&key) {
                ordered.push(key);
            }
        }
        if self.before.as_ref() != Some(&self.moved) {
            let from = ordered
                .iter()
                .position(|key| key == &self.moved)
                .ok_or(Refusal::Stale)?;
            let moved = ordered.remove(from);
            let to = match &self.before {
                Some(anchor) => ordered
                    .iter()
                    .position(|key| key == anchor)
                    .ok_or(Refusal::Stale)?,
                None => ordered.len(),
            };
            ordered.insert(to, moved);
        }
        Ok(ordered)
    }
}

impl ApplyOrder {
    /// Recheck while accepting the project-local Store CAS, not after an
    /// asynchronous disk acknowledgement. A refusal tells the caller to refresh.
    pub(crate) fn validate_at_commit(&self, view: &OrderView<'_>) -> Result<(), Refusal> {
        if &self.registry_version != view.registry_version
            || self.intent.reduce(view)? != self.ordered
        {
            return Err(Refusal::Stale);
        }
        Ok(())
    }
}
